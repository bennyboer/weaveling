use std::collections::BTreeSet;

use authorizing::Act;
use email::EmailAddress;
use eventsourcing::{AccountId, Agent, AggregateId};
use ids::Uuid;
use limits::{Admission, TriesLimit};
use speech::Language;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::error::GuestsError;
use crate::guest::{GuestCommand, Joiner, Joining, Through};
use crate::guest_name::GuestName;
use crate::guests::GuestsCore;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::{GuestInvitation, GuestInvitationCommand, Meant};
use crate::known_project_guest::Consent;
use crate::secrets::{AccessToken, GuestSessionToken, LinkToken, PasswordDigest};
use crate::subject::{KnownSubject, ProjectLink, Subject};

/// How many wrong passwords a link forgives before each further try waits, doubling up to an hour.
/// The right one clears the count, so a group joining through one link is never held back by those who got it right.
pub const PASSWORD_TRIES: TriesLimit = TriesLimit::free(5);

/// What tries at a password are counted under, for each invitation.
const GUESSING_PASSWORDS: &str = "guessing-invitation-passwords";

/// What the ids of the guests that accounts are on subjects are drawn from, together with the account and the subject.
const ACCOUNTS_ON_SUBJECTS: Uuid = Uuid::from_u128(0x6f1c_2b7e_43a5_4d0e_9b8a_5e2f_c1d4_7a39);

/// Joining as a guest, as asked: under a name, perhaps with an address and what they consent to with it,
/// and the password the link asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinAsked {
    pub name: String,
    pub email: Option<String>,
    pub password: Option<String>,
    pub consents: BTreeSet<Consent>,
    /// The language the guest's mails are to go out in; kept only with an address, English where none is given.
    pub language: Option<Language>,
}

/// A guest who joined: what is open to them now, their access token, told them this once as their own link,
/// whether it was mailed to them as well, and the token of the session begun for them.
#[derive(Debug)]
pub struct Joined {
    pub guest: GuestId,
    pub subject: Subject,
    pub subject_name: String,
    pub access_token: AccessToken,
    pub mailed: bool,
    pub session: GuestSessionToken,
}

/// What joining as an account led to: the subject now open to it, and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinedAsAccount {
    pub subject: Subject,
    pub subject_name: String,
}

/// What a link leads to, as whoever follows it is told before joining.
/// Who shares it and what is shared are told only where it lets someone in, as a link may have been passed on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvitedTo {
    /// The account following it is a member of the project, and reads the subject there; nothing to join.
    AlreadyMember {
        project: ProjectLink,
        subject: Subject,
    },
    Open {
        /// The name of whoever issued it; none once their account is gone.
        shared_by: Option<String>,
        subject_name: String,
        open_until: Option<OffsetDateTime>,
        asks_password: bool,
        /// The address the link was made for, told to whoever holds it to join with;
        /// none for a link passed on by hand.
        email: Option<EmailAddress>,
        /// Whether it was made for an account, which alone may join through it, as itself.
        for_account: bool,
    },
    /// As many joined as it lets in.
    Full,
    /// What it leads to is closed.
    Closed,
}

impl GuestsCore {
    /// What the link ending with the token leads to, for whoever follows it, signed in or not:
    /// a member of the project is told so first, as the subject is theirs to read anyway.
    /// A link withdrawn, deleted or never made leads nowhere, and is not there;
    /// nor is one made for an account to any other account, which learns nothing of it.
    pub async fn invited_to(
        &self,
        token: &str,
        following: Option<&Agent>,
    ) -> Result<InvitedTo, GuestsError> {
        let invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .filter(|invitation| invitation.stands() && invitation.deleted_at.is_none())
            .ok_or(GuestsError::InvitationNotThere)?;
        if let Some(Agent::Account(account)) = following
            && self.is_member(account, &invitation.project).await?
        {
            return Ok(InvitedTo::AlreadyMember {
                project: invitation.project,
                subject: invitation.subject,
            });
        }
        if let (Meant::ForAccount(meant), Some(Agent::Account(account))) =
            (&invitation.meant, following)
            && meant != account
        {
            return Err(GuestsError::InvitationNotThere);
        }
        let known_subject = self
            .reading_copies
            .known(&invitation.subject)
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        if !known_subject.is_open_at(self.clock.now()) {
            return Ok(InvitedTo::Closed);
        }
        if invitation.is_full() {
            return Ok(InvitedTo::Full);
        }
        let shared_by = match &invitation.issued_by {
            Some(account) => self.accounts.names.name_of(account).await?,
            None => None,
        };

        Ok(InvitedTo::Open {
            shared_by,
            subject_name: self
                .reading_copies
                .name_of(None, &invitation.subject)
                .await?
                .unwrap_or_default(),
            open_until: known_subject.open_until,
            asks_password: invitation.asks_password,
            for_account: matches!(invitation.meant, Meant::ForAccount(_)),
            email: match invitation.meant {
                Meant::ForAddress(email) => Some(email),
                Meant::ForAnyone { .. } | Meant::ForAccount(_) => None,
            },
        })
    }

    /// Lets someone without an account join through the link ending with the token, as a guest under the name
    /// they give: while the link works, its subject is open and it is not full, and with the password it asks.
    /// A link made for an account lets in that account alone, so to a guest it is not there.
    pub async fn join_as_guest(
        &self,
        token: &str,
        asked: JoinAsked,
    ) -> Result<Joined, GuestsError> {
        let (name, email) = guest_as_asked(&asked)?;
        let (id, invitation) = self.joinable_invitation(token).await?;
        let issued = invitation.issued();
        assert_not_meant_for_an_account(&issued.meant)?;
        if let Some(digest) = &issued.password {
            self.assert_password_fits(&id, digest, asked.password.as_deref())
                .await?;
        }
        let guest = GuestId::generate(self.clock.now());
        let access_token = AccessToken::drawn();
        let language = email.as_ref().map(|_| asked.language.unwrap_or_default());
        let session = self
            .let_join(
                &id,
                guest,
                Joining {
                    invitation: id,
                    subject: issued.subject.clone(),
                    project: issued.project.clone(),
                    through: Through::of(&issued.meant),
                    who: Joiner::Named {
                        name,
                        email: email.clone(),
                        access_token: access_token.digest(),
                    },
                    language,
                },
                &asked.consents,
            )
            .await?;
        let subject_name = self
            .reading_copies
            .name_of(None, &issued.subject)
            .await?
            .unwrap_or_default();
        let mailed = match &email {
            Some(to) => {
                self.own_link_mailed(
                    to,
                    &access_token,
                    &subject_name,
                    language.unwrap_or_default(),
                )
                .await
            }
            None => false,
        };

        Ok(Joined {
            guest,
            subject: issued.subject.clone(),
            subject_name,
            access_token,
            mailed,
            session,
        })
    }

    /// Lets an account outside the project join through the link ending with the token, as itself:
    /// while the link works, its subject is open and it is not full, and with the password it asks.
    /// An account that joined the subject already is in, and joining again changes nothing, whatever the link,
    /// unless it was shut out;
    /// a member of the project joins nothing, as the subject is theirs to read anyway.
    /// A link made for an account lets in that account alone; to any other it is not there.
    pub async fn join_as_account(
        &self,
        token: &str,
        account: &AccountId,
        password: Option<&str>,
    ) -> Result<JoinedAsAccount, GuestsError> {
        let listed_invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .filter(|invitation| invitation.stands() && invitation.deleted_at.is_none())
            .filter(|invitation| match &invitation.meant {
                Meant::ForAccount(meant) => meant == account,
                Meant::ForAnyone { .. } | Meant::ForAddress(_) => true,
            })
            .ok_or(GuestsError::InvitationNotThere)?;
        self.assert_not_member(account, &listed_invitation.project)
            .await?;
        let guest = guest_of_account(account, &listed_invitation.subject);
        if self.has_joined(None, &guest).await? {
            crate::guests::assert_not_shut_out(&self.existing_guest(&guest).await?)?;
        }
        if !self.has_joined(None, &guest).await? {
            let (id, invitation) = self.joinable_invitation(token).await?;
            let issued = invitation.issued();
            if let Some(digest) = &issued.password {
                self.assert_password_fits(&id, digest, password).await?;
            }
            let joining = Joining {
                invitation: id,
                subject: issued.subject.clone(),
                project: issued.project.clone(),
                through: Through::of(&issued.meant),
                who: Joiner::Account(account.clone()),
                language: None,
            };
            let acting = Agent::Account(account.clone());
            transactions::retrying!(&*self.transactions, |transaction| {
                if self.has_joined(Some(&mut *transaction), &guest).await? {
                    return Ok(());
                }

                self.admit(
                    transaction,
                    &id,
                    guest,
                    joining.clone(),
                    &BTreeSet::new(),
                    &acting,
                )
                .await
            })?;
        }
        let subject_name = self
            .reading_copies
            .name_of(None, &listed_invitation.subject)
            .await?
            .unwrap_or_default();

        Ok(JoinedAsAccount {
            subject: listed_invitation.subject,
            subject_name,
        })
    }

    /// Ensures the account is no member of the project, in whatever role, as the subject is theirs to read anyway.
    async fn assert_not_member(
        &self,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<(), GuestsError> {
        if self.is_member(account, project).await? {
            return Err(GuestsError::AlreadyMember);
        }

        Ok(())
    }

    /// Whether the account is a member of the project, in whatever role.
    async fn is_member(
        &self,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Result<bool, GuestsError> {
        Ok(self
            .authorizer
            .may(
                None,
                &Agent::Account(account.clone()),
                Act::Read,
                project.as_str(),
            )
            .await?)
    }

    /// Whether the guest began, having joined.
    async fn has_joined(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
    ) -> Result<bool, GuestsError> {
        Ok(self
            .guest_events
            .latest_if_any(within, &AggregateId::from(guest))
            .await?
            .is_some())
    }

    /// The invitation whose link ends with the token, as it stands, while someone may still join through it:
    /// it works, its subject is open, and it is not full.
    async fn joinable_invitation(
        &self,
        token: &str,
    ) -> Result<(GuestInvitationId, GuestInvitation), GuestsError> {
        let listed_invitation = self
            .invitations
            .with_token(&LinkToken::kept(token.to_owned()))
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        let invitation = self
            .existing_invitation(&AggregateId::from(&listed_invitation.id))
            .await?
            .state;
        assert_still_standing(&invitation)?;
        let known_subject = self
            .reading_copies
            .known(&invitation.issued().subject)
            .await?
            .ok_or(GuestsError::InvitationNotThere)?;
        self.assert_subject_open(&known_subject)?;
        assert_not_full(&invitation)?;

        Ok((listed_invitation.id, invitation))
    }

    /// Ensures the subject is still open, as nobody joins it once it closed.
    fn assert_subject_open(&self, known: &KnownSubject) -> Result<(), GuestsError> {
        if !known.is_open_at(self.clock.now()) {
            return Err(GuestsError::SubjectClosed);
        }

        Ok(())
    }

    /// Counts the guest on the invitation, begins them, and begins a session for them,
    /// in one transaction, so no more join than it lets in; it answers the session's token.
    async fn let_join(
        &self,
        invitation: &GuestInvitationId,
        guest: GuestId,
        joining: Joining,
        consents: &BTreeSet<Consent>,
    ) -> Result<GuestSessionToken, GuestsError> {
        let acting = guest.acting();

        transactions::retrying!(&*self.transactions, |transaction| {
            self.admit(
                transaction,
                invitation,
                guest,
                joining.clone(),
                consents,
                &acting,
            )
            .await?;

            self.begin_session(transaction, guest).await
        })
    }

    /// Counts the guest on the invitation, makes them known to the project with what they consent to,
    /// and begins them, within the transaction.
    async fn admit(
        &self,
        transaction: &mut Transaction,
        invitation: &GuestInvitationId,
        guest: GuestId,
        joining: Joining,
        consents: &BTreeSet<Consent>,
        acting: &Agent,
    ) -> Result<(), GuestsError> {
        self.invitation_events
            .execute(
                transaction,
                &AggregateId::from(invitation),
                GuestInvitationCommand::Admit(guest),
                acting,
            )
            .await?;
        self.make_guest_known(transaction, guest, &joining, consents, acting)
            .await?;
        self.guest_events
            .begin(
                transaction,
                &AggregateId::from(&guest),
                GuestCommand::Join(joining),
                acting,
            )
            .await?;

        Ok(())
    }

    /// Ensures the password given is the one the invitation asks. Each try is counted for the invitation before it is checked,
    /// so tries sent at once get no more guesses than tries sent one by one; once too many were tried,
    /// nothing is checked until the wait is over. The right one clears the count.
    async fn assert_password_fits(
        &self,
        invitation: &GuestInvitationId,
        digest: &PasswordDigest,
        given: Option<&str>,
    ) -> Result<(), GuestsError> {
        let about = invitation.to_string();
        if let Admission::Wait(wait) = self
            .throttles
            .admit(
                GUESSING_PASSWORDS,
                &about,
                self.tries.passwords,
                self.clock.now(),
            )
            .await?
        {
            return Err(GuestsError::TriesHeldBack { wait });
        }
        if !digest.admits_aside(given.unwrap_or_default()).await {
            return Err(GuestsError::PasswordWrong);
        }
        self.throttles.clear(GUESSING_PASSWORDS, &about).await?;

        Ok(())
    }
}

/// Ensures an invitation's link is not made for an account, which lets in that account alone.
fn assert_not_meant_for_an_account(meant: &Meant) -> Result<(), GuestsError> {
    if let Meant::ForAccount(_) = meant {
        return Err(GuestsError::InvitationNotThere);
    }

    Ok(())
}

/// Ensures an invitation still stands, as one withdrawn or deleted lets nobody in.
fn assert_still_standing(invitation: &GuestInvitation) -> Result<(), GuestsError> {
    if !invitation.stands() {
        return Err(GuestsError::InvitationNotThere);
    }

    Ok(())
}

/// Ensures an invitation still lets someone in, as one full lets in nobody more.
fn assert_not_full(invitation: &GuestInvitation) -> Result<(), GuestsError> {
    if invitation.is_full() {
        return Err(GuestsError::InvitationFull);
    }

    Ok(())
}

/// The name and the address a guest asked to join with, checked; an address left blank is none.
fn guest_as_asked(asked: &JoinAsked) -> Result<(GuestName, Option<EmailAddress>), GuestsError> {
    let name = GuestName::new(&asked.name)?;
    let email = asked
        .email
        .as_deref()
        .filter(|given| !given.trim().is_empty())
        .map(EmailAddress::new)
        .transpose()?;

    Ok((name, email))
}

/// The guest an account is on a subject: the same however often it joins, so it joins once.
fn guest_of_account(account: &AccountId, subject: &Subject) -> GuestId {
    let on = match subject {
        Subject::ReadingCopy(copy) => format!("reading_copy:{copy}"),
    };

    GuestId::from(Uuid::new_v5(
        &ACCOUNTS_ON_SUBJECTS,
        format!("{account} {on}").as_bytes(),
    ))
}
