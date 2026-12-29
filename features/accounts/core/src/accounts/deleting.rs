use eventsourcing::{Agent, AggregateId, Version};
use time::OffsetDateTime;
use transactions::Transaction;

use super::{AccountsCore, SignedIn};
use crate::account::{AccountCommand, KIND};
use crate::catalog::InProject;
use crate::deletion::{DeletionAskedBy, KEPT_BEFORE_DELETION, PendingDeletion};
use crate::error::AccountsError;
use crate::id::AccountId;
use crate::secrets::Dismissal;
use crate::session::{SessionToken, Stage};

/// A deletion as it is asked for: until when the account is kept, who asked,
/// and whether its comments are to be deleted with it.
struct Asking {
    until: OffsetDateTime,
    by: DeletionAskedBy,
    delete_comments: bool,
}

impl AccountsCore {
    /// Asks for one's own account to be deleted, which needs the account's password.
    ///
    /// The account is kept until the returned date, so its holder can still decide to keep it.
    /// Every session of the account ends at once.
    /// An operator stops being an operator, but the last operator cannot ask for deletion.
    /// If the deletion was already asked for, the first request stands.
    /// Where the holder asks for it, their comments are deleted with the account, kept until then.
    pub async fn ask_deletion(
        &self,
        account: &AccountId,
        password: &str,
        delete_comments: bool,
    ) -> Result<PendingDeletion, AccountsError> {
        self.assert_password_fits(account, password).await?;
        self.assert_nothing_to_hand_over(account).await?;
        let until = self.clock.now() + KEPT_BEFORE_DELETION;

        let pending = transactions::retrying!(&*self.transactions, |transaction| {
            self.deletion_asked_in(
                transaction,
                account,
                None,
                Asking {
                    until,
                    by: DeletionAskedBy::Holder,
                    delete_comments,
                },
                &account.acting(),
            )
            .await
        })?;
        self.check_sessions();

        Ok(pending)
    }

    /// Marks another account for deletion, as an operator.
    /// The account is kept for the same thirty days.
    /// Only an operator can call this deletion off.
    pub async fn mark_for_deletion(
        &self,
        by: &AccountId,
        account: &AccountId,
        expected: Option<Version>,
    ) -> Result<PendingDeletion, AccountsError> {
        self.assert_nothing_to_hand_over(account).await?;
        let until = self.clock.now() + KEPT_BEFORE_DELETION;

        let pending = transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.assert_still_operating(transaction, by).await?;
                self.deletion_asked_in(
                    transaction,
                    account,
                    expected,
                    Asking {
                        until,
                        by: DeletionAskedBy::Operator,
                        delete_comments: false,
                    },
                    &by.acting(),
                )
                .await
            }
        )?;
        self.check_sessions();

        Ok(pending)
    }

    /// Keeps one's own account after all, if its holder asked for the deletion.
    ///
    /// It is called from the session that signing in opened while the deletion was pending.
    /// That session continues signed in, under a new token.
    /// The operator role, given up when the deletion was asked for, does not come back.
    pub async fn keep_account(
        &self,
        pending: &SessionToken,
    ) -> Result<(SessionToken, SignedIn), AccountsError> {
        let Some(signed_in) = self
            .signed_in(pending)
            .await?
            .filter(|signed_in| signed_in.session.stage == Stage::DeletionPending)
        else {
            return Err(AccountsError::NoDeletionPending);
        };
        let account = signed_in.session.account;

        let opened = transactions::retrying!(&*self.transactions, |transaction| {
            self.carry_out_in(
                transaction,
                &account,
                None,
                AccountCommand::CallOffDeletion {
                    by: DeletionAskedBy::Holder,
                },
                &account.acting(),
            )
            .await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &account.to_string())
                .await?;
            self.sessions.end(transaction, &pending.digest()).await?;
            let holder = self.get(Some(&mut *transaction), &account).await?.state;

            self.open_session_within(
                transaction,
                account,
                holder,
                Stage::SignedIn,
                self.clock.now(),
            )
            .await
        })?;
        self.check_sessions();

        Ok(opened)
    }

    /// Keeps an account whose deletion was asked for, as an operator, no matter who asked.
    pub async fn keep_account_of(
        &self,
        by: &AccountId,
        account: &AccountId,
        expected: Option<Version>,
    ) -> Result<(), AccountsError> {
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.assert_still_operating(transaction, by).await?;
                self.carry_out_in(
                    transaction,
                    account,
                    expected,
                    AccountCommand::CallOffDeletion {
                        by: DeletionAskedBy::Operator,
                    },
                    &by.acting(),
                )
                .await?;

                Ok::<_, AccountsError>(
                    self.trash
                        .take_out(transaction, KIND.as_str(), &account.to_string())
                        .await
                        .map(|_| ())?,
                )
            }
        )
    }

    /// Remembers what an account is in a project, as the project's members report it.
    /// It is none if the account is no longer in the project.
    /// Nothing is remembered for an account that was deleted.
    /// Its holdings were forgotten with it, and a word heard late must not bring one back.
    pub async fn remember_holding(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        account: &AccountId,
        version: Version,
        held: Option<InProject>,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(account))
                .await?
                .is_some_and(|standing| standing.state.is_gone())
            {
                return Ok(());
            }
            self.catalog
                .remember_holding(
                    transaction,
                    project,
                    account,
                    version,
                    held,
                    self.clock.now(),
                )
                .await?;

            Ok(())
        })
    }

    /// Remembers that a project's members were disbanded.
    /// The members report this once the project is deleted.
    pub async fn remember_disbanded(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        version: Version,
    ) -> Result<(), AccountsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_disbanded(transaction, project, version, self.clock.now())
                .await?;

            Ok(())
        })
    }

    /// Forgets the tombstones of disbanded and deleted projects, removed members and retired invitation tickets,
    /// laid before the given time.
    /// They only guard against late messages about those projects and members.
    /// Once no such message can be retried anymore, they are no longer needed.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let tickets = self
                .invitation_tickets
                .forget_tombstones_of_tickets_retired_before(transaction, before, at_most)
                .await?;

            Ok::<_, AccountsError>(forgotten + laid + tickets)
        })
    }

    /// Forgets sessions and codes that expired before the given time, at most `at_most` of each,
    /// and key ceremonies and used sign-ins by passkey that began before it.
    /// Returns how many sessions, how many codes, and how many ceremonies and sign-ins were forgotten.
    pub async fn forget_run_out_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<(u64, u64, u64), AccountsError> {
        let sessions = self
            .sessions
            .forget_sessions_run_out_before(before, at_most)
            .await?;
        let codes = self
            .verifications
            .forget_codes_run_out_before(before, at_most)
            .await?;
        let ceremonies = self
            .ceremonies_under_way
            .forget_ceremonies_begun_before(before, at_most)
            .await?;

        Ok((sessions, codes, ceremonies))
    }

    /// Refuses while the account still owns projects it must hand over first.
    /// Projects in the trash are left out.
    async fn assert_nothing_to_hand_over(&self, account: &AccountId) -> Result<(), AccountsError> {
        let mut due = self.catalog.projects_to_hand_over(account).await?;
        let asked: Vec<&str> = due.iter().map(String::as_str).collect();
        let trashed = self.projects.trash.in_the_trash_among(None, &asked).await?;
        due.retain(|project| !trashed.contains(project));
        if due.is_empty() {
            Ok(())
        } else {
            Err(AccountsError::ProjectsToHandOver(due))
        }
    }

    async fn deletion_asked_in(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        expected: Option<Version>,
        asking: Asking,
        agent: &Agent,
    ) -> Result<PendingDeletion, AccountsError> {
        let Asking {
            until,
            by: asked_by,
            delete_comments,
        } = asking;
        if let Some(pending) = self.get(None, account).await?.state.pending_deletion() {
            return Ok(pending);
        }
        if self.operators.dismiss(transaction, account).await? == Dismissal::LastOne {
            return Err(AccountsError::LastOperator);
        }

        self.carry_out_in(
            transaction,
            account,
            expected,
            AccountCommand::AskDeletion {
                until,
                by: asked_by,
                delete_comments,
            },
            agent,
        )
        .await?;

        self.trash
            .put_into(transaction, KIND.as_str(), &account.to_string(), until)
            .await?;

        Ok(PendingDeletion { until, asked_by })
    }

    /// Deletes an account for good, once its thirty days are over.
    pub async fn sweep(&self, account: &AccountId) -> Result<(), AccountsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let aggregate = AggregateId::from(account);
            let email = self
                .events
                .latest(Some(&mut *transaction), &aggregate)
                .await?
                .state
                .email()
                .clone();
            self.carry_out_in(
                transaction,
                account,
                None,
                AccountCommand::Delete,
                &Agent::System,
            )
            .await?;
            self.events
                .compact(transaction, &aggregate, &Agent::System)
                .await?;
            self.events
                .forget_published(transaction, &aggregate)
                .await?;
            self.email_addresses
                .release(transaction, &email, account)
                .await?;
            self.passwords
                .forget_password_of(transaction, account)
                .await?;
            self.sessions
                .end_every_session_of(transaction, account)
                .await?;
            self.verifications
                .forget_codes_of(transaction, account)
                .await?;
            self.second_factors
                .forget_second_factors_of(transaction, account)
                .await?;
            self.key_credentials
                .forget_credentials_of(transaction, account)
                .await?;
            self.trash
                .take_out(transaction, KIND.as_str(), &account.to_string())
                .await?;

            Ok::<_, AccountsError>(())
        })
    }
}
