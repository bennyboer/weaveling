use std::sync::Arc;

use access::AccessAuthorizer;
use accounts_support::{AccountNames, KnownAccounts};
use authorizing::{Act, Authorizer, Verdict};
use blocks_support::{KeepsBlocks, KnownBlocks};
use clock::Clock;
use email::{AddressDigest, AddressKey};
use eventsourcing::{
    AccountId, Agent, AggregateId, EventSourcingService, EventStore, ServiceError, Standing,
    Version,
};
use throttling::Throttles;
use time::{Duration, OffsetDateTime};
use transacting::{Transaction, Transactions};

use crate::catalog::{
    GuestCatalog, GuestInvitationCatalog, GuestInvitationSummary, GuestSummary,
    KnownProjectGuestCatalog, KnownProjects, SubjectCatalog,
};
use crate::error::GuestsError;
use crate::guest::{GUEST_KIND, Guest, GuestCommand, GuestEvent, GuestRefused};
use crate::guest_session::GuestSessions;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::{
    GuestInvitation, GuestInvitationCommand, GuestInvitationEvent, GuestInvitationRefused, Issuing,
    KIND, Meant, Purpose, SharedAs,
};
use crate::known_project_guest::{KnownProjectGuest, KnownProjectGuestEvent};
use crate::mailing::GuestMailing;
use crate::pending::PendingGuestInvitations;
use crate::secrets::{InvitationPassword, LinkToken};
use crate::subject::{KnownSubject, ProjectLink, Subject};

/// How long an invitation that ended, withdrawn or its subject closed, is kept before it is deleted.
pub const ENDED_KEPT_FOR: Duration = Duration::days(30);

/// How long an invitation deleted is kept before it is forgotten whole.
pub const DELETED_KEPT_FOR: Duration = Duration::days(30);

/// How long a known guest without a guest left is kept after they were last contacted.
pub const UNCONTACTED_KEPT_FOR: Duration = Duration::days(90);

/// How long a guest stays shut out before it is no longer undone as a mistake, and settles.
pub const SHUT_OUT_SETTLES_AFTER: Duration = Duration::days(7);

/// An invitation as it is asked for: what it is for, how many may join through it at most, and the password it asks, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationAsked {
    pub purpose: String,
    pub at_most: Option<u32>,
    pub password: Option<String>,
}

/// What guests keeps of its own: the events of invitations, guests and known guests,
/// its lists of invitations, subjects, guests, known project guests and pending invitations,
/// its sessions, and the transactions they are written in.
pub struct GuestStores {
    pub invitation_store: Arc<dyn EventStore<GuestInvitationEvent>>,
    pub guest_store: Arc<dyn EventStore<GuestEvent>>,
    pub known_project_guest_store: Arc<dyn EventStore<KnownProjectGuestEvent>>,
    pub invitations: Arc<dyn GuestInvitationCatalog>,
    pub subjects: Arc<dyn SubjectCatalog>,
    pub guests: Arc<dyn GuestCatalog>,
    pub known_project_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub pending: Arc<dyn PendingGuestInvitations>,
    pub sessions: Arc<dyn GuestSessions>,
    pub transactions: Arc<dyn Transactions>,
}

/// What guests keeps from other features' messages: account names, project names, access and kept blocks.
pub struct Remembered {
    pub accounts: AccountParts,
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
    /// The blocks the guests keep: only those of an address that blocks every mail from the instance,
    /// so that it is not mailed a guest's own link.
    pub blocks: Arc<dyn KnownBlocks>,
}

/// What guests keeps of the accounts: how it is written, and the names it reads.
#[derive(Clone)]
pub struct AccountParts {
    pub kept: Arc<dyn KnownAccounts>,
    pub names: Arc<dyn AccountNames>,
}

impl AccountParts {
    /// One store of what is kept of the accounts, handed over as each part guests reads.
    pub fn of<T: KnownAccounts + AccountNames + 'static>(store: Arc<T>) -> Self {
        Self {
            kept: store.clone(),
            names: store,
        }
    }
}

/// What decides who may do what, and how often: the authorizer, the throttles, and the key addresses are digested with.
pub struct Guards {
    pub authorizer: Arc<dyn Authorizer>,
    pub throttles: Arc<dyn Throttles>,
    pub address_key: AddressKey,
}

#[derive(Clone)]
pub struct GuestsCore {
    pub(crate) invitation_store: Arc<dyn EventStore<GuestInvitationEvent>>,
    pub(crate) invitation_events: Arc<EventSourcingService<GuestInvitation>>,
    pub(crate) guest_store: Arc<dyn EventStore<GuestEvent>>,
    pub(crate) guest_events: Arc<EventSourcingService<Guest>>,
    pub(crate) known_project_guest_store: Arc<dyn EventStore<KnownProjectGuestEvent>>,
    pub(crate) known_project_guest_events: Arc<EventSourcingService<KnownProjectGuest>>,
    pub(crate) invitations: Arc<dyn GuestInvitationCatalog>,
    pub(crate) subjects: Arc<dyn SubjectCatalog>,
    pub(crate) accounts: AccountParts,
    pub(crate) projects: Arc<dyn KnownProjects>,
    pub(crate) guests: Arc<dyn GuestCatalog>,
    pub(crate) known_project_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub(crate) sessions: Arc<dyn GuestSessions>,
    pub(crate) transactions: Arc<dyn Transactions>,
    pub(crate) access: AccessAuthorizer,
    pub(crate) authorizer: Arc<dyn Authorizer>,
    pub(crate) throttles: Arc<dyn Throttles>,
    pub(crate) blocks: Arc<dyn KnownBlocks>,
    pub(crate) pending: Arc<dyn PendingGuestInvitations>,
    pub(crate) mailing: Option<GuestMailing>,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) address_key: AddressKey,
}

impl GuestsCore {
    pub fn new(
        stores: GuestStores,
        remembered: Remembered,
        guards: Guards,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let GuestStores {
            invitation_store,
            guest_store,
            known_project_guest_store,
            invitations,
            subjects,
            guests,
            known_project_guests,
            pending,
            sessions,
            transactions,
        } = stores;
        let Remembered {
            accounts,
            projects,
            access,
            blocks,
        } = remembered;
        let Guards {
            authorizer,
            throttles,
            address_key,
        } = guards;

        Self {
            invitation_events: Arc::new(EventSourcingService::new(
                invitation_store.clone(),
                clock.clone(),
            )),
            guest_events: Arc::new(EventSourcingService::new(
                guest_store.clone(),
                clock.clone(),
            )),
            known_project_guest_events: Arc::new(EventSourcingService::new(
                known_project_guest_store.clone(),
                clock.clone(),
            )),
            known_project_guest_store,
            guest_store,
            invitation_store,
            invitations,
            subjects,
            accounts,
            projects,
            guests,
            known_project_guests,
            sessions,
            transactions,
            access,
            authorizer,
            throttles,
            blocks,
            pending,
            mailing: None,
            clock,
            address_key,
        }
    }

    /// The invitations to a subject, for an owner or an author of its project, the newest first, those withdrawn last.
    pub async fn invitations_on(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<Vec<GuestInvitationSummary>, GuestsError> {
        let known = self.known_subject(subject).await?;
        self.assert_owner_or_author_of_project(agent, &known.project, GuestsError::SubjectNotThere)
            .await?;

        Ok(self.invitations.invitations_on(None, subject).await?)
    }

    /// Issues an invitation to a subject that is still open, for an owner or an author of its project;
    /// its link's token is drawn, and its password kept only as a digest.
    pub async fn issue(
        &self,
        subject: &Subject,
        asked: InvitationAsked,
        agent: &Agent,
    ) -> Result<GuestInvitationSummary, GuestsError> {
        let purpose = Purpose::new(&asked.purpose)?;
        assert_someone_may_join(asked.at_most)?;
        let password = asked
            .password
            .as_deref()
            .map(InvitationPassword::new)
            .transpose()?;
        let known = self.subject_open_to_invite(subject, agent).await?;
        let issuer_membership_version = self
            .issuer_membership_version(agent, &known.project)
            .await?;
        let password = match password {
            Some(password) => Some(password.digested().await),
            None => None,
        };
        let id = GuestInvitationId::generate(self.clock.now());
        let shared_as = SharedAs {
            name: self.subject_name(subject).await?,
            open_until: known.open_until,
        };
        let issuing = Issuing {
            subject: subject.clone(),
            project: known.project,
            issued_by: crate::guests::issued_by(agent),
            issuer_membership_version,
            meant: Meant::ForAnyone {
                purpose,
                at_most: asked.at_most,
            },
            token: LinkToken::drawn(),
            forget_token: None,
            password,
            shared_as,
            language: None,
            known: None,
        };

        let issued = transacting::retrying!(&*self.transactions, |transaction| {
            let key = AggregateId::from(&id);
            self.invitation_events
                .begin(
                    transaction,
                    &key,
                    GuestInvitationCommand::Issue(Box::new(issuing.clone())),
                    agent,
                )
                .await?;

            Ok::<_, GuestsError>(
                self.invitation_events
                    .latest(Some(&mut *transaction), &key)
                    .await?,
            )
        })?;

        Ok(GuestInvitationSummary::of(
            id,
            issued.version,
            &issued.state,
        ))
    }

    /// Withdraws an invitation for good, for an owner or an author of its project; withdrawn already, nothing changes.
    pub async fn withdraw(&self, invitation: &str, agent: &Agent) -> Result<(), GuestsError> {
        let id: GuestInvitationId = invitation
            .parse()
            .map_err(|_| GuestsError::InvitationNotThere)?;
        let key = AggregateId::from(&id);
        let found = self.existing_invitation(&key).await?;
        self.assert_owner_or_author_of_project(
            agent,
            &found.state.issued().project,
            GuestsError::InvitationNotThere,
        )
        .await?;

        transacting::retrying!(&*self.transactions, |transaction| {
            self.invitation_events
                .execute(transaction, &key, GuestInvitationCommand::Withdraw, agent)
                .await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// Withdraws, as the system, the invitations an account issued in a project before it left at a version
    /// of the members, each in a transaction of its own; one withdrawn or deleted in the meantime changes nothing.
    /// Those it issued after joining again are left alone, however late the leaving is heard.
    /// Its guests keep what they gave, and those who joined stay; only nobody else joins through them.
    pub async fn withdraw_invitations_issued_by(
        &self,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
    ) -> Result<(), GuestsError> {
        let standing = transacting::retrying!(&*self.transactions, |transaction| {
            self.invitations
                .remember_member_gone(
                    transaction,
                    account,
                    project,
                    leaving_version,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, GuestsError>(
                self.invitations
                    .standing_issued_before_leaving(
                        Some(transaction),
                        account,
                        project,
                        leaving_version,
                    )
                    .await?,
            )
        })?;
        for invitation in standing {
            let key = AggregateId::from(&invitation);
            transacting::retrying!(&*self.transactions, |transaction| {
                self.invitation_events
                    .execute(
                        transaction,
                        &key,
                        GuestInvitationCommand::Withdraw,
                        &Agent::System,
                    )
                    .await?;

                Ok::<_, GuestsError>(())
            })?;
        }

        Ok(())
    }

    /// Keeps a subject as its own feature told it at a version: its project, and until when it is open.
    pub async fn remember_subject(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
        known: &KnownSubject,
        version: u64,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.subjects
                .keep(transaction, subject, known, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps the name a subject was given at a version, as its own feature told it.
    pub async fn remember_subject_name(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
        name: &str,
        version: u64,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.subjects
                .keep_name(transaction, subject, name, version)
                .await?;

            Ok(())
        })
    }

    /// Keeps the name a project goes by, as the projects told it at a version of the project,
    /// so an account finds what was shared with it by the name of the work.
    pub async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        name: &str,
        version: u64,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .remember(transaction, project, name, version)
                .await?;

            Ok(())
        })
    }

    /// Forgets a deleted project's name, so a late name does not bring it back.
    pub async fn forget_project_name(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.projects.forget(transaction, project, at).await?;

            Ok(())
        })
    }

    /// Forgets a subject that is gone, and deletes the invitations to it, as the system: their links lead nowhere any more.
    /// They are forgotten whole once they were deleted long enough ago.
    pub async fn forget_subject(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let invitations = self
                .invitations
                .invitations_on(Some(&mut *transaction), subject)
                .await?;
            for invitation in &invitations {
                self.invitation_events
                    .execute(
                        transaction,
                        &AggregateId::from(&invitation.id),
                        GuestInvitationCommand::Delete,
                        &Agent::System,
                    )
                    .await?;
            }
            self.subjects.forget(transaction, subject, at).await?;

            Ok(())
        })
    }

    /// Deletes, as the system, no more invitations than asked that ended long enough ago:
    /// withdrawn, or to a subject that closed. It answers how many it deleted.
    pub async fn delete_ended(&self, at_most: usize) -> Result<usize, GuestsError> {
        let before = self.clock.now() - ENDED_KEPT_FOR;
        let mut ended = self.invitations.withdrawn_before(before, at_most).await?;
        for subject in self.subjects.closed_before(before).await? {
            if ended.len() >= at_most {
                break;
            }
            ended.extend(
                self.invitations
                    .invitations_on(None, &subject)
                    .await?
                    .into_iter()
                    .map(|invitation| invitation.id),
            );
        }
        ended.truncate(at_most);
        for invitation in &ended {
            transacting::retrying!(&*self.transactions, |transaction| {
                self.invitation_events
                    .execute(
                        transaction,
                        &AggregateId::from(invitation),
                        GuestInvitationCommand::Delete,
                        &Agent::System,
                    )
                    .await?;

                Ok::<_, GuestsError>(())
            })?;
        }

        Ok(ended.len())
    }

    /// Settles, as the system, no more shut-outs than asked that stood long enough not to be undone as a mistake,
    /// the longest first. It answers how many it settled.
    pub async fn settle_shut_outs(&self, at_most: usize) -> Result<usize, GuestsError> {
        let due = self
            .guests
            .shut_out_unsettled_before(self.clock.now() - SHUT_OUT_SETTLES_AFTER, at_most)
            .await?;
        for guest in &due {
            transacting::retrying!(&*self.transactions, |transaction| {
                self.guest_events
                    .execute(
                        transaction,
                        &AggregateId::from(guest),
                        GuestCommand::SettleShutOut,
                        &Agent::System,
                    )
                    .await?;

                Ok::<_, GuestsError>(())
            })?;
        }

        Ok(due.len())
    }

    /// Forgets whole, events and list alike, no more invitations than asked that were deleted long enough ago.
    /// It answers how many it forgot.
    pub async fn forget_deleted(&self, at_most: usize) -> Result<usize, GuestsError> {
        let due = self
            .invitations
            .deleted_before(self.clock.now() - DELETED_KEPT_FOR, at_most)
            .await?;
        for invitation in &due {
            for guest in self.guests.joined_through(invitation).await? {
                self.forget_guest(&guest, false).await?;
            }
            transacting::retrying!(&*self.transactions, |transaction| {
                self.forget_invitation_whole(transaction, invitation).await
            })?;
        }

        Ok(due.len())
    }

    /// Deletes an invitation, as the system, and forgets it whole at once, in a transaction of its own.
    /// Given a digest, it first tells that the address it was meant for prevents its project from inviting it again.
    /// One forgotten already changes nothing.
    pub(crate) async fn forget_invitation(
        &self,
        invitation: &GuestInvitationId,
        prevented_by: Option<&AddressDigest>,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(invitation);

        transacting::retrying!(&*self.transactions, |transaction| {
            if let Some(digest) = prevented_by {
                let Some(_) = self
                    .invitation_events
                    .execute_if_any(
                        transaction,
                        &key,
                        GuestInvitationCommand::PreventInvitingAgain(digest.clone()),
                        &Agent::System,
                    )
                    .await?
                else {
                    return Ok(());
                };
            }
            let Some(_) = self
                .invitation_events
                .execute_if_any(
                    transaction,
                    &key,
                    GuestInvitationCommand::Delete,
                    &Agent::System,
                )
                .await?
            else {
                return Ok(());
            };
            self.forget_invitation_whole(transaction, invitation).await
        })
    }

    /// Forgets an invitation's events and its row in the list, within the transaction,
    /// a tombstone keeping a late word from listing it again.
    async fn forget_invitation_whole(
        &self,
        transaction: &mut Transaction,
        invitation: &GuestInvitationId,
    ) -> Result<(), GuestsError> {
        self.invitation_store
            .forget(transaction, &AggregateId::from(invitation), KIND)
            .await
            .map_err(ServiceError::<GuestInvitationRefused>::Store)?;
        self.invitations
            .forget(transaction, invitation, self.clock.now())
            .await?;

        Ok(())
    }

    /// Forgets a guest whole, in a transaction of its own, as the system: `guest.forgotten` goes out, for whoever
    /// keeps anything of them to let it go; then their events, what was published of them already, their sessions
    /// and their row in the list go too, a tombstone keeping a late word from listing them again.
    /// The project knows them no more, and whom it knew them as goes with the last of their guests.
    /// Where they asked for their comments to be deleted, `guest.forgotten` says so.
    pub(crate) async fn forget_guest(
        &self,
        guest: &GuestId,
        delete_comments: bool,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(guest);

        transacting::retrying!(&*self.transactions, |transaction| {
            let joined = self
                .guest_events
                .latest(Some(&mut *transaction), &key)
                .await?
                .state
                .joined()
                .clone();
            self.make_guest_unknown(transaction, *guest, &joined.project, &joined.who)
                .await?;
            self.guest_events
                .execute(
                    transaction,
                    &key,
                    GuestCommand::Forget { delete_comments },
                    &Agent::System,
                )
                .await?;
            self.guest_store
                .forget(transaction, &key, GUEST_KIND)
                .await
                .map_err(ServiceError::<GuestRefused>::Store)?;
            self.sessions.end_those_of(transaction, guest, None).await?;
            self.guests
                .forget(transaction, guest, self.clock.now())
                .await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of invitations and guests forgotten, of members and subjects gone, of accounts deleted,
    /// of projects deleted and of blocks forgotten.
    /// It answers how many it forgot.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let invitations = self
                .invitations
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let members_gone = self
                .invitations
                .forget_members_gone_before(transaction, before, at_most)
                .await?;
            let subjects = self
                .subjects
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let names = self
                .accounts
                .kept
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let projects = self
                .projects
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let guests = self
                .guests
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let known_project_guests = self
                .known_project_guests
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            let blocks = self
                .blocks
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, GuestsError>(
                invitations
                    + members_gone
                    + subjects
                    + names
                    + projects
                    + guests
                    + known_project_guests
                    + blocks,
            )
        })
    }

    /// An invitation as it stands; one never issued, or deleted, is not there.
    pub(crate) async fn existing_invitation(
        &self,
        key: &AggregateId,
    ) -> Result<Standing<GuestInvitation>, GuestsError> {
        let found = self.invitation_events.latest(None, key).await?;
        if found.state.is_deleted() {
            return Err(GuestsError::InvitationNotThere);
        }

        Ok(found)
    }

    /// What is known of a subject; one never heard of, or gone, is not there.
    pub(crate) async fn known_subject(
        &self,
        subject: &Subject,
    ) -> Result<KnownSubject, GuestsError> {
        self.subjects
            .known(subject)
            .await?
            .ok_or(GuestsError::SubjectNotThere)
    }

    /// Ensures the agent is an owner or an author of the project, who alone invite guests to its subjects.
    /// Whoever may not even read the project is told what `not_there` says, so nothing is learnt of it.
    pub(crate) async fn assert_owner_or_author_of_project(
        &self,
        agent: &Agent,
        project: &ProjectLink,
        not_there: GuestsError,
    ) -> Result<(), GuestsError> {
        match self
            .authorizer
            .verdict(None, agent, Act::Write, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(GuestsError::InvitationsForAuthors),
            Verdict::NotThere => Err(not_there),
        }
    }

    /// What is known of a subject the agent may invite guests to now: one still open, of a project they own or write.
    pub(crate) async fn subject_open_to_invite(
        &self,
        subject: &Subject,
        agent: &Agent,
    ) -> Result<KnownSubject, GuestsError> {
        let known = self.known_subject(subject).await?;
        self.assert_owner_or_author_of_project(agent, &known.project, GuestsError::SubjectNotThere)
            .await?;
        self.assert_still_open(&known)?;

        Ok(known)
    }

    /// Ensures the subject is still open, as nobody would join it through a new invitation otherwise.
    fn assert_still_open(&self, known: &KnownSubject) -> Result<(), GuestsError> {
        if !known.is_open_at(self.clock.now()) {
            return Err(GuestsError::SubjectClosed);
        }

        Ok(())
    }

    /// Keeps an invitation in the list of the invitations to its subject, read back as it stands now;
    /// one forgotten already is not brought back.
    /// One whose issuer left the project after issuing it is withdrawn first,
    /// as their leaving was heard before the invitation was listed.
    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        id: &GuestInvitationId,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let key = AggregateId::from(id);
            let Some(mut standing) = self
                .invitation_events
                .latest_if_any(Some(&mut *transaction), &key)
                .await?
            else {
                return Ok(());
            };
            if self
                .issuer_left_after_issuing(transaction, &standing.state)
                .await?
            {
                self.invitation_events
                    .execute(
                        transaction,
                        &key,
                        GuestInvitationCommand::Withdraw,
                        &Agent::System,
                    )
                    .await?;
                standing = self
                    .invitation_events
                    .latest(Some(&mut *transaction), &key)
                    .await?;
            }
            self.invitations
                .remember(
                    transaction,
                    &GuestInvitationSummary::of(*id, standing.version, &standing.state),
                )
                .await?;

            Ok(())
        })
    }

    /// Whether an invitation's issuer left the project after issuing it.
    async fn issuer_left_after_issuing(
        &self,
        transaction: &mut Transaction,
        invitation: &GuestInvitation,
    ) -> Result<bool, GuestsError> {
        let issued = invitation.issued();
        let Some(issuer) = issued.issued_by.as_ref() else {
            return Ok(false);
        };
        let Some(leaving_version) = self
            .invitations
            .leaving_version_of(Some(transaction), issuer, &issued.project)
            .await?
        else {
            return Ok(false);
        };

        Ok(issued
            .issuer_membership_version
            .is_none_or(|version| version < leaving_version))
    }

    /// Keeps a guest in the list of the guests who joined, read back as they stand now,
    /// so they are found when they come back; one forgotten already is not brought back.
    pub async fn catalogue_guest(
        &self,
        within: Option<&mut Transaction>,
        id: &GuestId,
    ) -> Result<(), GuestsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            let Some(standing) = self
                .guest_events
                .latest_if_any(Some(&mut *transaction), &AggregateId::from(id))
                .await?
            else {
                return Ok(());
            };
            self.guests
                .remember(
                    transaction,
                    &GuestSummary::of(*id, standing.version, &standing.state),
                )
                .await?;

            Ok(())
        })
    }
}

impl KeepsBlocks for GuestsCore {
    type Refused = GuestsError;

    fn blocks(&self) -> &dyn KnownBlocks {
        &*self.blocks
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}

/// The account an invitation is issued by, so whoever follows its link is told who shares it; none for anyone else.
impl GuestsCore {
    /// The version of the project's members the agent's membership was last told at, where it is an account.
    pub(crate) async fn issuer_membership_version(
        &self,
        agent: &Agent,
        project: &ProjectLink,
    ) -> Result<Option<Version>, GuestsError> {
        Ok(match agent {
            Agent::Account(account) => {
                self.access
                    .membership_version_of(project.as_str(), account)
                    .await?
            }
            Agent::Local | Agent::System | Agent::Guest(_) => None,
        })
    }
}

pub(crate) fn issued_by(agent: &Agent) -> Option<AccountId> {
    match agent {
        Agent::Account(account) => Some(account.clone()),
        Agent::Local | Agent::System | Agent::Guest(_) => None,
    }
}

/// Ensures the guest is let in; one shut out is told so, until they are let back in.
pub(crate) fn assert_not_shut_out(guest: &Guest) -> Result<(), GuestsError> {
    if guest.is_shut_out() {
        return Err(GuestsError::ShutOut);
    }

    Ok(())
}

/// Ensures a limit lets someone join: at least one, or none for anyone.
fn assert_someone_may_join(at_most: Option<u32>) -> Result<(), GuestsError> {
    if at_most == Some(0) {
        return Err(GuestsError::NobodyMayJoin);
    }

    Ok(())
}
