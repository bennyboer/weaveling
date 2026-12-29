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
use limits::{Limit, RateLimit, Throttles, TriesLimit};
use projects_support::{KnownProjects, ProjectNames};
use readings_support::HearsReadingCopies;
use time::{Duration, OffsetDateTime};
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::catalog::{
    GuestCatalog, GuestInvitationCatalog, GuestInvitationSummary, GuestSummary,
    KnownProjectGuestCatalog,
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
use crate::reading_copies::ReadingCopyParts;
use crate::secrets::{InvitationPassword, LinkToken};
use crate::subject::{KnownSubject, ProjectLink, Subject};

/// The guest invitations still open onto one subject, a project or a reading copy.
pub const OPEN_INVITATIONS_PER_SUBJECT: Limit = Limit::of("open invitations", 200);

/// How long an invitation that ended, withdrawn or its subject closed, is kept before it is deleted.
pub const ENDED_KEPT_FOR: Duration = Duration::days(30);

/// How long an invitation deleted is kept before it is forgotten whole.
pub const DELETED_KEPT_FOR: Duration = Duration::days(30);

/// How long a known guest without a guest left is kept after they were last contacted.
pub const UNCONTACTED_KEPT_FOR: Duration = Duration::days(90);

/// How long a guest without an account is kept after their last request,
/// and an invitation that nobody joined through is kept after it was issued.
pub const INACTIVE_KEPT_FOR: Duration = Duration::days(90);

/// How long a guest stays shut out before it is no longer undone as a mistake, and settles.
pub const SHUT_OUT_SETTLES_AFTER: Duration = Duration::days(7);

/// How many tries each guard of the guests lets in free before each further one waits.
/// The operator may set how many are free, in `[limits.tries]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuestTries {
    /// One address invited, or its invitation shared again.
    pub inviting_an_address: TriesLimit,
    /// Wrong passwords given for one link.
    pub passwords: TriesLimit,
    /// Own links mailed to one address on joining.
    pub mailing_joined_links: TriesLimit,
    /// Own links sent to one address again.
    pub mailing_own_links_again: TriesLimit,
}

/// The tries the guests let in free unless the operator says otherwise.
pub const GUEST_TRIES: GuestTries = GuestTries {
    inviting_an_address: crate::inviting::INVITING_AN_ADDRESS,
    passwords: crate::joining::PASSWORD_TRIES,
    mailing_joined_links: crate::mailing::JOINED_LINKS_MAILED,
    mailing_own_links_again: crate::own_link_again::OWN_LINKS_AGAIN,
};

/// An invitation as it is asked for: what it is for, how many may join through it at most, and the password it asks, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitationAsked {
    pub purpose: String,
    pub at_most: Option<u32>,
    pub password: Option<String>,
}

/// What guests keeps of its own: the events of invitations, guests and known guests,
/// its lists of invitations, guests, known project guests and pending invitations,
/// its sessions, the tombstones it lays, and the transactions they are written in.
pub struct GuestStores {
    pub invitation_store: Arc<dyn EventStore<GuestInvitationEvent>>,
    pub guest_store: Arc<dyn EventStore<GuestEvent>>,
    pub known_project_guest_store: Arc<dyn EventStore<KnownProjectGuestEvent>>,
    pub invitations: Arc<dyn GuestInvitationCatalog>,
    pub guests: Arc<dyn GuestCatalog>,
    pub known_project_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub pending: Arc<dyn PendingGuestInvitations>,
    pub sessions: Arc<dyn GuestSessions>,
    pub tombstones: Arc<dyn Tombstones>,
    pub transactions: Arc<dyn Transactions>,
}

/// What guests keeps from other features' messages: account names, project names, reading copies, access and kept blocks.
pub struct Remembered {
    pub accounts: AccountParts,
    pub projects: ProjectParts,
    pub reading_copies: ReadingCopyParts,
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

/// What guests keeps of the projects: how it is written, and the names it reads.
#[derive(Clone)]
pub struct ProjectParts {
    pub kept: Arc<dyn KnownProjects>,
    pub names: Arc<dyn ProjectNames>,
}

impl ProjectParts {
    /// One store of what is kept of the projects, handed over as each part guests reads.
    pub fn of<T: KnownProjects + ProjectNames + 'static>(store: Arc<T>) -> Self {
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
    pub(crate) reading_copies: ReadingCopyParts,
    pub(crate) accounts: AccountParts,
    pub(crate) projects: ProjectParts,
    pub(crate) guests: Arc<dyn GuestCatalog>,
    pub(crate) known_project_guests: Arc<dyn KnownProjectGuestCatalog>,
    pub(crate) sessions: Arc<dyn GuestSessions>,
    pub(crate) tombstones: Arc<dyn Tombstones>,
    pub(crate) transactions: Arc<dyn Transactions>,
    pub(crate) access: AccessAuthorizer,
    pub(crate) authorizer: Arc<dyn Authorizer>,
    pub(crate) throttles: Arc<dyn Throttles>,
    pub(crate) blocks: Arc<dyn KnownBlocks>,
    pub(crate) pending: Arc<dyn PendingGuestInvitations>,
    pub(crate) mailing: Option<GuestMailing>,
    pub(crate) inviting_allowed: RateLimit,
    pub(crate) tries: GuestTries,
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
            guests,
            known_project_guests,
            pending,
            sessions,
            tombstones,
            transactions,
        } = stores;
        let Remembered {
            accounts,
            projects,
            reading_copies,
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
            reading_copies,
            accounts,
            projects,
            guests,
            known_project_guests,
            sessions,
            tombstones,
            transactions,
            access,
            authorizer,
            throttles,
            blocks,
            pending,
            mailing: None,
            inviting_allowed: crate::inviting::INVITING_GUESTS_ALLOWED,
            tries: GUEST_TRIES,
            clock,
            address_key,
        }
    }

    /// Lets one account invite so many people in each stretch of time at most, by address or as
    /// an account, counted with every invitation shared again.
    pub fn limiting_invitations(self, allowed: RateLimit) -> Self {
        Self {
            inviting_allowed: allowed,
            ..self
        }
    }

    /// Lets in as many tries free at what the guests guard as told, before each further one waits.
    pub fn limiting_tries(self, tries: GuestTries) -> Self {
        Self { tries, ..self }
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
        let listed = self.invitations.invitations_on(None, subject).await?;
        OPEN_INVITATIONS_PER_SUBJECT.assert_room_for(1, crate::guests::standing(&listed))?;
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

        let issued = transactions::retrying!(&*self.transactions, |transaction| {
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

        transactions::retrying!(&*self.transactions, |transaction| {
            self.invitation_events
                .execute(transaction, &key, GuestInvitationCommand::Withdraw, agent)
                .await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// Withdraws, as the system, the invitations an account issued in a project before it left at a version
    /// of the members, in the transaction that keeps the leaving; one withdrawn or deleted already changes nothing.
    /// Those it issued after joining again are left alone, however late the leaving is heard.
    /// Its guests keep what they gave, and those who joined stay; only nobody else joins through them.
    pub(crate) async fn withdraw_invitations_issued_before_leaving(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
    ) -> Result<(), GuestsError> {
        for invitation in self
            .invitations
            .standing_issued_before_leaving(
                Some(&mut *transaction),
                account,
                project,
                leaving_version,
            )
            .await?
        {
            self.invitation_events
                .execute(
                    transaction,
                    &AggregateId::from(&invitation),
                    GuestInvitationCommand::Withdraw,
                    &Agent::System,
                )
                .await?;
        }

        Ok(())
    }

    /// Forgets a subject that is gone, and deletes the invitations to it, as the system: their links lead nowhere any more.
    /// They are forgotten whole once they were deleted long enough ago.
    pub async fn forget_subject(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), GuestsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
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
            self.forget_reading_copy(
                Some(transaction),
                crate::reading_copies::copy_of(subject),
                at,
            )
            .await?;

            Ok(())
        })
    }

    /// Deletes, as the system, no more invitations than asked that ended long enough ago:
    /// withdrawn, or to a subject that closed. It answers how many it deleted.
    pub async fn delete_ended(&self, at_most: usize) -> Result<usize, GuestsError> {
        let before = self.clock.now() - ENDED_KEPT_FOR;
        let mut ended = self.invitations.withdrawn_before(before, at_most).await?;
        for subject in self.reading_copies.closed_before(before).await? {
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
            transactions::retrying!(&*self.transactions, |transaction| {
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
            transactions::retrying!(&*self.transactions, |transaction| {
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
            transactions::retrying!(&*self.transactions, |transaction| {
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

        transactions::retrying!(&*self.transactions, |transaction| {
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
        transactions::retrying!(&*self.transactions, |transaction| {
            self.forget_guest_within(transaction, guest, delete_comments)
                .await
        })
    }

    /// Forgets a guest whole as `forget_guest` does, within the transaction given.
    pub(crate) async fn forget_guest_within(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        delete_comments: bool,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(guest);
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

        Ok(())
    }

    /// Forgets, in batches, the tombstones laid long enough ago that no message about them can still arrive:
    /// those of invitations, guests and known guests forgotten, of subjects gone, of accounts deleted,
    /// of projects deleted and of blocks forgotten, which lie among the feature's own tombstones,
    /// and those of members who left, which are kept apart.
    /// It answers how many it forgot.
    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, GuestsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, GuestsError>(laid + access)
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
        self.reading_copies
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
        transactions::joining!(&*self.transactions, within, |transaction| {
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
            .access
            .leaving_version_of(Some(transaction), issued.project.as_str(), issuer)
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
        transactions::joining!(&*self.transactions, within, |transaction| {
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

/// How many of the invitations listed still let someone in: neither withdrawn nor used up by as many
/// as they let join.
pub(crate) fn standing(listed: &[GuestInvitationSummary]) -> usize {
    listed
        .iter()
        .filter(|invitation| invitation.withdrawn_at.is_none())
        .filter(|invitation| {
            invitation
                .meant
                .at_most()
                .is_none_or(|at_most| invitation.joined < at_most)
        })
        .count()
}

/// Ensures a limit lets someone join: at least one, or none for anyone, and no more than one link may let in.
fn assert_someone_may_join(at_most: Option<u32>) -> Result<(), GuestsError> {
    if at_most == Some(0) {
        return Err(GuestsError::NobodyMayJoin);
    }
    if let Some(at_most) = at_most {
        crate::invitation::JOINING_BY_ONE_LINK.assert_room_for(at_most as usize, 0)?;
    }

    Ok(())
}
