use std::error::Error;

use async_trait::async_trait;
use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use thiserror::Error;
use time::OffsetDateTime;
use transacting::Transaction;

use crate::guest::Through;
use crate::guest::{Guest, Joiner};
use crate::guest_name::GuestName;
use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};
use crate::invitation::{GuestInvitation, InvitedKnownGuest, Meant};
use crate::known_project_guest::{KnownAs, KnownProjectGuest};
use crate::secrets::{AccessTokenDigest, LinkToken};
use crate::subject::{KnownSubject, ProjectLink, Subject};

/// An invitation as the invitations to its subject are listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestInvitationSummary {
    pub id: GuestInvitationId,
    pub version: Version,
    pub subject: Subject,
    pub project: ProjectLink,
    pub issued_by: Option<AccountId>,
    /// The version of the project's members the issuer's membership was last told at when it was issued.
    pub issuer_membership_version: Option<Version>,
    pub meant: Meant,
    pub token: LinkToken,
    /// How many joined through it.
    pub joined: u32,
    pub asks_password: bool,
    pub issued_at: OffsetDateTime,
    pub withdrawn_at: Option<OffsetDateTime>,
    /// When it was deleted, with what it invites to; it is not listed then, and forgotten whole a while later.
    pub deleted_at: Option<OffsetDateTime>,
    /// The known guest it was made for, where one was picked, and whether its address may be told.
    pub known: Option<InvitedKnownGuest>,
}

/// A guest as the guests who joined are listed: through which invitation, to what, and who joined;
/// a guest without an account is found by the digest of their access token when they come back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestSummary {
    pub id: GuestId,
    pub version: Version,
    pub invitation: GuestInvitationId,
    pub subject: Subject,
    pub project: ProjectLink,
    pub through: Through,
    pub who: Joiner,
    pub joined_at: OffsetDateTime,
    /// When they were shut out; none while they are let in.
    pub shut_out_at: Option<OffsetDateTime>,
    /// Whether their shut-out stood long enough not to be undone as a mistake.
    pub shut_out_settled: bool,
}

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the guests' lists could not be reached")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

impl CatalogError {
    /// The lists could not be reached, for the reason given.
    pub fn backend(failure: impl Error + Send + Sync + 'static) -> Self {
        Self::Backend(Box::new(failure))
    }
}

/// A known guest as the owners and authors find them: whom the project knows,
/// whether they can be reached again, and when they were last contacted.
/// Also the name they last gave, none for an account, the copies they joined, and the address last invited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownProjectGuestSummary {
    pub id: KnownProjectGuestId,
    pub version: Version,
    pub project: ProjectLink,
    pub who: KnownAs,
    pub name: Option<GuestName>,
    pub subjects: Vec<Subject>,
    pub invited_address: Option<EmailAddress>,
    /// Whether a guest they joined as is left.
    pub with_guests: bool,
    pub reachable: bool,
    pub last_contacted_at: OffsetDateTime,
}

impl KnownProjectGuestSummary {
    pub fn of(id: KnownProjectGuestId, version: Version, known: &KnownProjectGuest) -> Self {
        Self {
            id,
            version,
            project: known.project().clone(),
            who: known.who().clone(),
            name: known.name().cloned(),
            subjects: known.subjects().to_vec(),
            invited_address: known.invited_address().cloned(),
            with_guests: !known.guests().is_empty(),
            reachable: known.is_reachable(),
            last_contacted_at: known.last_contacted_at(),
        }
    }
}

/// The guests each project knows, kept by `catalogue-known-project-guest` as their events leave them.
/// A tombstone keeps when one was forgotten, so what was heard of them before is not listed again,
/// while they are listed anew once they join again after it.
/// Personal data: `known_project_guests` keeps the address a known guest left, or their account's id,
/// the name they last gave, and the address the owners or authors last invited.
/// `known_project_guest_tombstones` keeps only ids and times.
/// Kept so that the owners and authors find whom they may invite again.
/// Cleaned up: a row goes once its known guest is forgotten.
/// That is when the last guest they joined as is forgotten and they cannot be reached,
/// or when the owners forget them.
/// `forget-old-guests-tombstones` forgets the tombstone later.
#[async_trait]
pub trait KnownProjectGuestCatalog: Send + Sync {
    /// Keeps a known guest as they stand at a version, unless a newer version is kept already,
    /// or they were forgotten after they were last contacted.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &KnownProjectGuestSummary,
    ) -> Result<(), CatalogError>;

    /// Forgets a known guest, laying a tombstone at a time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        known: &KnownProjectGuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the tombstones laid before a time, the oldest first and no more than asked;
    /// it answers how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// The known guests of a project who can be reached again, the longest not contacted first.
    async fn reachable_in(
        &self,
        project: &ProjectLink,
    ) -> Result<Vec<KnownProjectGuestSummary>, CatalogError>;

    /// The known guests without a guest left, last contacted before a time,
    /// the longest not contacted first and no more than asked.
    async fn guestless_contacted_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<Vec<KnownProjectGuestId>, CatalogError>;
}

/// The invitations to each subject, kept as their events leave them.
/// Personal data: `guest_invitations` keeps the address an invitation is meant for.
/// It also keeps the account that issued it, and what it is for.
/// `guest_invitation_tombstones` keeps only ids and times.
/// `members_gone` keeps the accounts that left a project, with the version of the members they left at.
/// Kept so that invitations are listed, and found by their link.
/// A member gone is kept so that a link they issued before leaving is withdrawn,
/// even when it is listed only after they left.
/// Cleaned up: `forget-deleted-guest-invitations` forgets an invitation's row.
/// That is 30 days after the invitation was deleted.
/// `forget-old-guests-tombstones` forgets its tombstone later, and a member gone too.
#[async_trait]
pub trait GuestInvitationCatalog: Send + Sync {
    /// Keeps an invitation as it stands at a version, unless a newer version is kept already.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestInvitationSummary,
    ) -> Result<(), CatalogError>;

    /// The invitations to a subject not deleted, the newest first, those withdrawn after all that still work.
    async fn invitations_on(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Vec<GuestInvitationSummary>, CatalogError>;

    /// The invitation whose link ends with the token, whatever became of it.
    async fn with_token(
        &self,
        token: &LinkToken,
    ) -> Result<Option<GuestInvitationSummary>, CatalogError>;

    /// The invitations an account issued in a project before it left at a version of the members,
    /// that still stand, neither withdrawn nor deleted. One issued while its membership was told at that version
    /// or a higher one was issued after joining again; one that told no membership counts as issued before.
    async fn standing_issued_before_leaving(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
    ) -> Result<Vec<GuestInvitationId>, CatalogError>;

    /// Keeps that an account left a project at a version of the members, at a time,
    /// unless it is kept already as leaving at that version or a higher one.
    async fn remember_member_gone(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: Version,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// The version of the members an account last left a project at, while it is kept.
    async fn leaving_version_of(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<Option<Version>, CatalogError>;

    /// Forgets the members gone kept before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_members_gone_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// Some of the invitations withdrawn before a time and not deleted yet, no more than asked, to be deleted.
    async fn withdrawn_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError>;

    /// Some of the invitations deleted before a time, no more than asked, to be forgotten whole.
    async fn deleted_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestInvitationId>, CatalogError>;

    /// Forgets an invitation deleted long enough ago, laying a tombstone at a time,
    /// so it is not listed again, however late it is told.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        id: &GuestInvitationId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the tombstones laid before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}

/// The guests who joined, kept as their events leave them, with a tombstone for each one forgotten.
/// The tombstone keeps when they were forgotten: a guest who joined before that is not listed again, however late
/// they are told, while one who joined after, as an account joining the same subject again does under the same id,
/// is listed anew.
/// Personal data: `guests` keeps a guest's name and address, or their account's id.
/// It also keeps their access token's digest, and the address their invitation was meant for.
/// `guest_tombstones` keeps only ids and times.
/// Kept so that guests are listed, and found again when they come back.
/// Cleaned up: `forget-deleted-guest-invitations` forgets a guest with their invitation.
/// That is 30 days after the invitation was deleted.
/// `forget-old-guests-tombstones` forgets their tombstone later.
/// Deleting an account does not reach a guest who joined as that account.
#[async_trait]
pub trait GuestCatalog: Send + Sync {
    /// Keeps a guest as they stand at a version, unless a newer version is kept already.
    /// No two guests are kept with the same access token.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        summary: &GuestSummary,
    ) -> Result<(), CatalogError>;

    /// The guest whose access token has the digest; none if nobody's has.
    async fn with_access_token(
        &self,
        digest: &AccessTokenDigest,
    ) -> Result<Option<GuestSummary>, CatalogError>;

    /// The guest who joined through the invitation with the address, the latest to join if several did;
    /// none if nobody did.
    async fn joined_with(
        &self,
        invitation: &GuestInvitationId,
        email: &EmailAddress,
    ) -> Result<Option<GuestSummary>, CatalogError>;

    /// The guests an account is, one for each subject it joined as itself, the latest joined first.
    async fn joined_by(&self, account: &AccountId) -> Result<Vec<GuestSummary>, CatalogError>;

    /// Whoever joined a subject, with an account or without, the first to join first.
    async fn guests_on(&self, subject: &Subject) -> Result<Vec<GuestSummary>, CatalogError>;

    /// The guests who joined through an invitation, to be forgotten with it.
    async fn joined_through(
        &self,
        invitation: &GuestInvitationId,
    ) -> Result<Vec<GuestId>, CatalogError>;

    /// Forgets a guest, laying a tombstone at a time, so they are not listed again as they joined before it;
    /// forgotten again later, the tombstone tells the later time.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        guest: &GuestId,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the tombstones laid before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// No more than asked of the guests shut out before a time whose shut-out has not settled yet, the longest shut out first.
    async fn shut_out_unsettled_before(
        &self,
        before: OffsetDateTime,
        at_most: usize,
    ) -> Result<Vec<GuestId>, CatalogError>;
}

/// What the guests feature knows of the subjects it heard of: each one's project, and until when it is open.
/// Personal data: none.
/// `subjects` keeps each reading copy's project and when it closes.
/// `subject_names` keeps its name. `subject_tombstones` keeps only ids and times.
/// Kept so that invitations know what they share, and until when.
/// Cleaned up: `guests-remember-reading-copies` forgets a reading copy once it is deleted.
/// It lays a tombstone, which `forget-old-guests-tombstones` forgets later.
#[async_trait]
pub trait SubjectCatalog: Send + Sync {
    /// Keeps a subject as a message told it at a version, unless a newer one was kept or it is gone.
    async fn keep(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        known: &KnownSubject,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Forgets a subject that is gone, so a late message does not bring it back.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    async fn known(&self, subject: &Subject) -> Result<Option<KnownSubject>, CatalogError>;

    /// Keeps the name a subject was given at a version, unless a newer name was kept or it is gone.
    /// Its name is told apart from when it is open, as each may be told late without the other.
    async fn keep_name(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// The name a subject was last given; none if it was never heard of, or is gone.
    async fn name_of(
        &self,
        within: Option<&mut Transaction>,
        subject: &Subject,
    ) -> Result<Option<String>, CatalogError>;

    /// The subjects known to have closed before a time, so the invitations to them have ended.
    async fn closed_before(&self, before: OffsetDateTime) -> Result<Vec<Subject>, CatalogError>;

    /// Forgets the tombstones of subjects gone before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;
}

/// The names projects go by, as the projects told them, so an account finds a subject shared with it by the name of
/// the work it is of. A name told at an older version of the project than the one kept changes nothing;
/// a deleted project's name is forgotten, and its tombstone keeps a late name from bringing it back.
/// Personal data: none. `project_names` keeps each project's name.
/// `project_name_tombstones` keeps only ids and times.
/// Kept so that an account finds what was shared with it by the work's name.
/// Cleaned up: `guests-remember-project-names` forgets a name once its project is deleted.
/// `forget-old-guests-tombstones` forgets the tombstone later.
#[async_trait]
pub trait KnownProjects: Send + Sync {
    /// Keeps the name a project goes by from a version of it on, unless a newer one is kept or it was deleted.
    async fn remember(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        name: &str,
        version: u64,
    ) -> Result<(), CatalogError>;

    /// Forgets a deleted project's name, and lays a tombstone at `at`.
    async fn forget(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError>;

    /// Forgets the tombstones laid before a time, the oldest first and no more than asked; it answers how many.
    async fn forget_tombstones_laid_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError>;

    /// The name a project goes by; none if it was never heard of, or was deleted.
    async fn name_of(&self, project: &ProjectLink) -> Result<Option<String>, CatalogError>;
}

impl GuestInvitationSummary {
    pub fn of(id: GuestInvitationId, version: Version, invitation: &GuestInvitation) -> Self {
        let issued = invitation.issued();

        Self {
            id,
            version,
            subject: issued.subject.clone(),
            project: issued.project.clone(),
            issued_by: issued.issued_by.clone(),
            issuer_membership_version: issued.issuer_membership_version,
            meant: issued.meant.clone(),
            token: issued.token.clone(),
            joined: invitation.joined(),
            asks_password: issued.password.is_some(),
            issued_at: invitation.issued_at(),
            withdrawn_at: invitation.withdrawn_at(),
            deleted_at: invitation.deleted_at(),
            known: issued.known.clone(),
        }
    }

    /// Whether the invitation still stands: not withdrawn. One deleted is no longer listed.
    pub fn stands(&self) -> bool {
        self.withdrawn_at.is_none()
    }

    /// Whether as many joined through it as it lets in.
    pub fn is_full(&self) -> bool {
        self.meant
            .at_most()
            .is_some_and(|at_most| self.joined >= at_most)
    }
}

impl GuestSummary {
    pub fn of(id: GuestId, version: Version, guest: &Guest) -> Self {
        let joined = guest.joined();

        Self {
            id,
            version,
            invitation: joined.invitation,
            subject: joined.subject.clone(),
            project: joined.project.clone(),
            through: joined.through.clone(),
            who: joined.who.clone(),
            joined_at: guest.joined_at(),
            shut_out_at: guest.shut_out_at(),
            shut_out_settled: guest.is_shut_out_settled(),
        }
    }
}
