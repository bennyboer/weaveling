use std::collections::BTreeSet;

use email::EmailAddress;
use eventsourcing::{Agent, AggregateId};
use limits::{RateLimit, TriesLimit};
use speech::Language;

use crate::catalog::GuestInvitationSummary;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};
use crate::invitation::{
    GuestInvitation, GuestInvitationCommand, InvitedKnownGuest, Issuing, Meant, SharedAs,
};
use crate::known_project_guest::KnownAs;
use crate::pending::{Invitees, PendingInvitationId};
use crate::secrets::{ForgetToken, InvitationPassword, LinkToken, PasswordDigest};
use crate::subject::ProjectLink;
use crate::subject::Subject;

/// Where someone invited finds their link: one of their own that still works, kept, or one issued now.
enum Found {
    Kept(Box<GuestInvitationSummary>),
    Issued(GuestInvitationId),
}

/// A known guest picked to be invited: at the address they are known by, or as their account;
/// whom they were picked as, and the language they joined with.
struct Picked {
    meant: Meant,
    invited: InvitedKnownGuest,
    language: Option<Language>,
}

/// What inviting people comes to before anything is issued: where each one finds their link,
/// in the order given, and the invitations to issue for those without one.
struct Plan {
    found: Vec<Found>,
    issuing: Vec<(GuestInvitationId, Issuing)>,
}

impl GuestsCore {
    /// Invites each person to a subject that is still open, for an owner or an author of its project:
    /// a link of their own that only they join through, every one asking the same password if one is given.
    /// Someone whose link still works, neither withdrawn nor joined through yet, keeps that link,
    /// and no second one is made for them; the others are issued together, in one transaction.
    /// The links are answered in the order the addresses were given, an address given twice once.
    /// A link kept is shared with its address again; whoever is told of it, and how, is not the guests' to decide.
    /// Each new link's mails go out in the language given; a link kept keeps the language it was made in.
    /// The known guests picked, by their ids, are invited after those typed: at the addresses they are known by,
    /// each told in the language they joined with, or as their accounts, which alone may join through their links;
    /// an invitation made for one keeps whom it was made for, and whether its address may be told,
    /// as only an address the owners or authors invited themselves may.
    /// One who is not a known guest of the subject's project who may be reached is refused as not known.
    /// A subject not heard of yet, as a copy made a moment ago may not be, keeps the people invited to it,
    /// to be invited as the account that asked once it is heard of; whatever would refuse them then drops them.
    pub async fn invite_people(
        &self,
        subject: &Subject,
        emails: &[String],
        known: &[String],
        password: Option<&str>,
        language: Language,
        agent: &Agent,
    ) -> Result<InvitedPeople, GuestsError> {
        crate::inviting::assert_not_more_given_than_may_be_invited(emails.len() + known.len())?;
        let typed = crate::inviting::to_addresses(emails)?;
        let password = password.map(InvitationPassword::new).transpose()?;
        if self.reading_copies.known(subject).await?.is_none() {
            crate::inviting::assert_may_be_invited_at_once(typed.len() + known.len())?;
            let invitees = Invitees {
                emails: typed,
                known: known.to_vec(),
                password: crate::inviting::digested(password).await,
                language,
            };
            self.invite_once_heard_of(subject, invitees, agent).await?;
            return Ok(InvitedPeople::Pending);
        }
        self.subject_open_to_invite(subject, agent).await?;
        let invitees = Invitees {
            emails: typed,
            known: known.to_vec(),
            password: crate::inviting::digested(password).await,
            language,
        };

        Ok(InvitedPeople::Issued(
            self.invite(subject, &invitees, agent, None).await?,
        ))
    }

    /// Invites the people to a subject that is still open, for an owner or an author of its project,
    /// as `invite_people` tells; one waiting for the subject is let go of in the same transaction,
    /// and nobody is invited where it was let go of already.
    pub(crate) async fn invite(
        &self,
        subject: &Subject,
        invitees: &Invitees,
        agent: &Agent,
        pending: Option<&PendingInvitationId>,
    ) -> Result<Vec<GuestInvitationSummary>, GuestsError> {
        let typed = &invitees.emails;
        let open = self.subject_open_to_invite(subject, agent).await?;
        let issuer_membership_version =
            self.issuer_membership_version(agent, &open.project).await?;
        let picked = self
            .known_guests_picked(&open.project, &invitees.known)
            .await?;
        let mut meant: Vec<Meant> = typed.iter().cloned().map(Meant::ForAddress).collect();
        for each in &picked {
            if !meant.contains(&each.meant) {
                meant.push(each.meant.clone());
            }
        }
        crate::inviting::assert_may_be_invited_at_once(meant.len())?;
        self.assert_may_invite(&meant, agent).await?;
        let listed = self.invitations.invitations_on(None, subject).await?;
        let shared_as = SharedAs {
            name: self.subject_name(subject).await?,
            open_until: open.open_until,
        };
        let plan = crate::inviting::to_plan(meant.clone(), &listed, |meant| {
            let id = GuestInvitationId::generate(self.clock.now());
            let picked = picked.iter().find(|each| each.meant == meant);
            let typed_too = match &meant {
                Meant::ForAddress(email) => typed.contains(email),
                Meant::ForAnyone { .. } | Meant::ForAccount(_) => false,
            };
            let for_account = matches!(meant, Meant::ForAccount(_));

            (
                id,
                Issuing {
                    subject: subject.clone(),
                    project: open.project.clone(),
                    issued_by: crate::guests::issued_by(agent),
                    issuer_membership_version,
                    meant,
                    token: LinkToken::drawn(),
                    forget_token: (!for_account).then(|| ForgetToken::drawn(id)),
                    password: invitees.password.clone(),
                    shared_as: shared_as.clone(),
                    language: (!for_account).then(|| {
                        picked
                            .and_then(|each| each.language)
                            .unwrap_or(invitees.language)
                    }),
                    known: picked.map(|each| InvitedKnownGuest {
                        known: each.invited.known,
                        address_told: each.invited.address_told || typed_too,
                    }),
                },
            )
        });
        crate::guests::OPEN_INVITATIONS_PER_SUBJECT
            .assert_room_for(plan.issuing.len(), crate::guests::standing(&listed))?;
        let Some(issued) = self.issue_together(&plan.issuing, agent, pending).await? else {
            return Ok(Vec::new());
        };
        for kept in plan.kept() {
            self.share_again(&kept, &shared_as, agent).await?;
        }
        self.count_invited(&meant, agent).await?;

        Ok(plan.answered(issued))
    }

    /// The known guests picked, by their ids, as they are invited: at the address they are known by,
    /// or as their account, whose address is never known here.
    /// Each must be a known guest of the project who may be reached; else it is refused as not known.
    async fn known_guests_picked(
        &self,
        project: &ProjectLink,
        known: &[String],
    ) -> Result<Vec<Picked>, GuestsError> {
        let mut picked = Vec::with_capacity(known.len());
        for id in known {
            let id = id
                .parse::<KnownProjectGuestId>()
                .map_err(|_| GuestsError::NotKnownToProject)?;
            let standing = self
                .known_project_guest(&id)
                .await?
                .filter(|standing| standing.project() == project && standing.is_reachable())
                .ok_or(GuestsError::NotKnownToProject)?;
            picked.push(match standing.who() {
                KnownAs::Address(email) => Picked {
                    meant: Meant::ForAddress(email.clone()),
                    invited: InvitedKnownGuest {
                        known: id,
                        address_told: standing.invited_address() == Some(email),
                    },
                    language: self.language_joined_with(standing.guests()).await?,
                },
                KnownAs::Account(account) => Picked {
                    meant: Meant::ForAccount(account.clone()),
                    invited: InvitedKnownGuest {
                        known: id,
                        address_told: false,
                    },
                    language: None,
                },
            });
        }

        Ok(picked)
    }

    /// The language the newest of these guests joined with, where one left it.
    async fn language_joined_with(
        &self,
        guests: &BTreeSet<GuestId>,
    ) -> Result<Option<Language>, GuestsError> {
        for guest in guests.iter().rev() {
            if let Some(standing) = self
                .guest_events
                .latest_if_any(None, &AggregateId::from(guest))
                .await?
                && let Some(language) = standing.state.joined().language
            {
                return Ok(Some(language));
            }
        }

        Ok(None)
    }

    /// Shares an invitation's link again with the address it is meant for, for an owner or an author of its project,
    /// while it still lets its person in, telling what it shares as it is now.
    pub async fn mail_again(&self, invitation: &str, agent: &Agent) -> Result<(), GuestsError> {
        let id: GuestInvitationId = invitation
            .parse()
            .map_err(|_| GuestsError::InvitationNotThere)?;
        let found = self.existing_invitation(&AggregateId::from(&id)).await?;
        let issued = found.state.issued();
        self.assert_owner_or_author_of_project(
            agent,
            &issued.project,
            GuestsError::InvitationNotThere,
        )
        .await?;
        crate::inviting::assert_waiting_for_its_person(&found.state)?;
        self.assert_may_invite(std::slice::from_ref(&issued.meant), agent)
            .await?;
        let known = self.known_subject(&issued.subject).await?;

        self.share_again(
            &id,
            &SharedAs {
                name: self.subject_name(&issued.subject).await?,
                open_until: known.open_until,
            },
            agent,
        )
        .await?;
        self.count_invited(std::slice::from_ref(&issued.meant), agent)
            .await
    }

    /// Holds back people about to be invited, or told of their invitation again, when asked too often:
    /// an address after a few times, each further time waiting, doubling up to an hour,
    /// and an account inviting past its people of the hour until the next hour.
    /// Either holds back everyone asked for together, and nothing is counted until they are invited.
    /// The mails these cause are sent by the notifications, so this is where they are held back.
    async fn assert_may_invite(&self, meant: &[Meant], agent: &Agent) -> Result<(), GuestsError> {
        let now = self.clock.now();
        for each in meant {
            if let Meant::ForAddress(email) = each
                && let Some(wait) = self
                    .throttles
                    .tries(INVITING, email.as_str())
                    .await?
                    .and_then(|tries| tries.wait_before_next(self.tries.inviting_an_address, now))
            {
                return Err(GuestsError::TriesHeldBack { wait });
            }
        }
        if let Agent::Account(account) = agent {
            let (this_stretch, left) =
                limits::stretch_of(&account.to_string(), now, self.inviting_allowed.per);
            let invited = self
                .throttles
                .tries(INVITING_BY, &this_stretch)
                .await?
                .filter(|tries| !tries.is_forgotten(now))
                .map_or(0, |tries| tries.counted);
            let asked = u32::try_from(meant.len()).unwrap_or(u32::MAX);
            if invited.saturating_add(asked) > self.inviting_allowed.most {
                return Err(GuestsError::TriesHeldBack { wait: left });
            }
        }

        Ok(())
    }

    /// Counts each person invited, or told of their invitation again, once they are.
    async fn count_invited(&self, meant: &[Meant], agent: &Agent) -> Result<(), GuestsError> {
        let now = self.clock.now();
        for each in meant {
            if let Meant::ForAddress(email) = each {
                self.throttles
                    .count_try(INVITING, email.as_str(), now)
                    .await?;
            }
            if let Agent::Account(account) = agent {
                let (this_stretch, _) =
                    limits::stretch_of(&account.to_string(), now, self.inviting_allowed.per);
                self.throttles
                    .count_try(INVITING_BY, &this_stretch, now)
                    .await?;
            }
        }

        Ok(())
    }

    /// Records that an invitation was shared again with whom it is meant for, telling what it shares as it is now.
    async fn share_again(
        &self,
        invitation: &GuestInvitationId,
        shared_as: &SharedAs,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(invitation);

        transactions::retrying!(&*self.transactions, |transaction| {
            self.invitation_events
                .execute(
                    transaction,
                    &key,
                    GuestInvitationCommand::ShareAgain(shared_as.clone()),
                    agent,
                )
                .await?;

            Ok::<_, GuestsError>(())
        })
    }

    /// Issues the invitations in one transaction, and answers each as it stands once issued.
    /// The invitation waiting for them, if any, is let go of in it; where it was let go of already, nothing is issued.
    async fn issue_together(
        &self,
        issuing: &[(GuestInvitationId, Issuing)],
        agent: &Agent,
        pending: Option<&PendingInvitationId>,
    ) -> Result<Option<Vec<GuestInvitationSummary>>, GuestsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            if let Some(pending) = pending
                && !self.pending.forget(transaction, pending).await?
            {
                return Ok(None);
            }
            let mut issued = Vec::with_capacity(issuing.len());
            for (id, issuing) in issuing {
                let key = AggregateId::from(id);
                self.invitation_events
                    .begin(
                        transaction,
                        &key,
                        GuestInvitationCommand::Issue(Box::new(issuing.clone())),
                        agent,
                    )
                    .await?;
                let latest = self
                    .invitation_events
                    .latest(Some(&mut *transaction), &key)
                    .await?;
                issued.push(GuestInvitationSummary::of(
                    *id,
                    latest.version,
                    &latest.state,
                ));
            }

            Ok::<_, GuestsError>(Some(issued))
        })
    }
}

/// What inviting people came to: their links, issued or kept for them; or, for a subject not heard of yet,
/// the people kept to be invited once it is.
#[derive(Debug)]
pub enum InvitedPeople {
    Issued(Vec<GuestInvitationSummary>),
    Pending,
}

/// The password digested, if one is given.
async fn digested(password: Option<InvitationPassword>) -> Option<PasswordDigest> {
    match password {
        Some(password) => Some(password.digested().await),
        None => None,
    }
}

impl Plan {
    /// The links addresses kept, still working, to be shared with them again.
    fn kept(&self) -> Vec<GuestInvitationId> {
        self.found
            .iter()
            .filter_map(|found| match found {
                Found::Kept(kept) => Some(kept.id),
                Found::Issued(_) => None,
            })
            .collect()
    }

    /// Every address's link in the order given: the one it kept, or the one issued for it.
    fn answered(self, mut issued: Vec<GuestInvitationSummary>) -> Vec<GuestInvitationSummary> {
        self.found
            .into_iter()
            .filter_map(|found| match found {
                Found::Kept(kept) => Some(*kept),
                Found::Issued(id) => issued
                    .iter()
                    .position(|made| made.id == id)
                    .map(|at| issued.swap_remove(at)),
            })
            .collect()
    }
}

/// Where each address or account finds its link: the one listed for it that still works, or a new one,
/// made as `issuing` makes an invitation meant for it.
fn to_plan(
    meant: Vec<Meant>,
    listed: &[GuestInvitationSummary],
    issuing: impl Fn(Meant) -> (GuestInvitationId, Issuing),
) -> Plan {
    let mut plan = Plan {
        found: Vec::with_capacity(meant.len()),
        issuing: Vec::new(),
    };
    for meant in meant {
        match crate::inviting::still_working_for(listed, &meant) {
            Some(kept) => plan.found.push(Found::Kept(Box::new(kept.clone()))),
            None => {
                let (id, issued) = issuing(meant);
                plan.found.push(Found::Issued(id));
                plan.issuing.push((id, issued));
            }
        }
    }

    plan
}

/// The addresses typed to invite, each one an email address, an address given twice kept once in the order first given.
fn to_addresses(emails: &[String]) -> Result<Vec<EmailAddress>, GuestsError> {
    let mut addresses: Vec<EmailAddress> = Vec::with_capacity(emails.len());
    for email in emails {
        let address = EmailAddress::new(email)?;
        if !addresses.contains(&address) {
            addresses.push(address);
        }
    }

    Ok(addresses)
}

/// How many people one account may invite in each stretch of time, unless the operator says
/// otherwise, so an account taken over mails no number of strangers.
pub const INVITING_GUESTS_ALLOWED: RateLimit = RateLimit::hourly(20);

/// How often one address may be invited, or have its invitation shared again,
/// before each further time waits, doubling up to an hour.
pub(crate) const INVITING_AN_ADDRESS: TriesLimit = TriesLimit::free(3);

/// What invitations are counted under, for each address.
const INVITING: &str = "inviting-guests";

/// What invitations are counted under, for each account inviting and hour.
const INVITING_BY: &str = "inviting-guests-by";

/// How many people may be invited at once, addresses typed and known guests picked together.
pub const MOST_PEOPLE_AT_ONCE: usize = 20;

/// Refuses more people given than may be invited at once, an address given twice counted twice,
/// before any of them is read, so a long list costs nothing.
fn assert_not_more_given_than_may_be_invited(given: usize) -> Result<(), GuestsError> {
    if given > MOST_PEOPLE_AT_ONCE {
        return Err(GuestsError::TooManyPeople {
            max: MOST_PEOPLE_AT_ONCE,
            actual: given,
        });
    }

    Ok(())
}

/// Refuses inviting nobody, or more at once than may be invited.
fn assert_may_be_invited_at_once(count: usize) -> Result<(), GuestsError> {
    if count == 0 {
        return Err(GuestsError::NobodyMayJoin);
    }
    if count > MOST_PEOPLE_AT_ONCE {
        return Err(GuestsError::TooManyPeople {
            max: MOST_PEOPLE_AT_ONCE,
            actual: count,
        });
    }

    Ok(())
}

/// Holds while an invitation is meant for an address and still lets its person in; refused for one meant for anyone,
/// one withdrawn, and one its person joined through already.
fn assert_waiting_for_its_person(invitation: &GuestInvitation) -> Result<(), GuestsError> {
    let Meant::ForAddress(_) = &invitation.issued().meant else {
        return Err(GuestsError::NotForAnAddress);
    };
    if !invitation.stands() {
        return Err(GuestsError::InvitationNotThere);
    }
    if invitation.is_full() {
        return Err(GuestsError::InvitationFull);
    }

    Ok(())
}

/// The invitation listed for whom it is meant that still lets its person in: neither withdrawn nor joined through.
fn still_working_for<'a>(
    listed: &'a [GuestInvitationSummary],
    meant: &Meant,
) -> Option<&'a GuestInvitationSummary> {
    listed
        .iter()
        .find(|held| held.meant == *meant && held.stands() && !held.is_full())
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, Version};

    use super::*;
    use crate::subject::{ProjectLink, ReadingCopyLink};

    fn given(emails: &[&str]) -> Vec<String> {
        emails.iter().map(|email| (*email).to_owned()).collect()
    }

    fn address(email: &str) -> EmailAddress {
        EmailAddress::new(email).expect("an address is fine")
    }

    fn issuing(meant: Meant) -> Issuing {
        Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            issuer_membership_version: Some(Version::of(1)),
            meant,
            token: LinkToken::drawn(),
            forget_token: None,
            password: None,
            shared_as: SharedAs {
                name: "Draft".to_owned(),
                open_until: None,
            },
            language: None,
            known: None,
        }
    }

    /// An invitation listed for lena at a time, joined through by so many, perhaps withdrawn.
    fn listed_for_lena(at: i64, joined: u32, withdrawn: bool) -> GuestInvitationSummary {
        GuestInvitationSummary {
            id: GuestInvitationId::generate(clock::at(at)),
            version: Version::of(1),
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            issuer_membership_version: Some(Version::of(1)),
            meant: Meant::ForAddress(address("lena@example.org")),
            token: LinkToken::drawn(),
            joined,
            asks_password: false,
            issued_at: clock::at(at),
            withdrawn_at: withdrawn.then(|| clock::at(at + 10)),
            deleted_at: None,
            known: None,
        }
    }

    #[test]
    fn only_invitations_still_letting_someone_in_are_counted_as_standing() {
        // given: lena's link withdrawn, one she joined through, and one still working
        let listed = [
            listed_for_lena(1_000, 0, true),
            listed_for_lena(2_000, 1, false),
            listed_for_lena(3_000, 0, false),
        ];

        // expect: only the one still working stands
        assert_eq!(crate::guests::standing(&listed), 1);
    }

    #[test]
    fn an_address_keeps_its_link_while_it_works_and_the_others_are_issued_in_the_order_given() {
        // given: lena's link withdrawn, one she joined through, and one still working
        let working = listed_for_lena(3_000, 0, false);
        let listed = [
            listed_for_lena(1_000, 0, true),
            listed_for_lena(2_000, 1, false),
            working.clone(),
        ];

        // when: tomas, lena and priya are invited
        let plan = to_plan(
            vec![
                Meant::ForAddress(address("tomas@example.net")),
                Meant::ForAddress(address("lena@example.org")),
                Meant::ForAddress(address("priya@example.org")),
            ],
            &listed,
            |meant| {
                (
                    GuestInvitationId::generate(clock::at(4_000)),
                    issuing(meant),
                )
            },
        );

        // then: tomas and priya are to be issued a link, in that order
        assert_eq!(
            plan.issuing
                .iter()
                .map(|(_, issuing)| issuing.meant.named())
                .collect::<Vec<_>>(),
            ["tomas@example.net", "priya@example.org"]
        );
        // and: once they are issued, lena keeps her working link between them
        let issued: Vec<_> = plan
            .issuing
            .iter()
            .map(|(id, issuing)| GuestInvitationSummary {
                id: *id,
                meant: issuing.meant.clone(),
                ..listed_for_lena(4_000, 0, false)
            })
            .collect();
        let answered = plan.answered(issued.into_iter().rev().collect());
        assert_eq!(
            answered
                .iter()
                .map(|invitation| invitation.meant.named())
                .collect::<Vec<_>>(),
            ["tomas@example.net", "lena@example.org", "priya@example.org"]
        );
        assert_eq!(answered[1], working);
    }

    #[test]
    fn addresses_are_kept_once_each_in_the_order_given() {
        // given: lena's address given twice, once in capitals, between two others
        let addresses = to_addresses(&given(&[
            "lena@example.org",
            "tomas@example.net",
            "LENA@Example.org",
            "priya@example.org",
        ]))
        .expect("the addresses are fine");

        // expect: each is kept once, as first given
        assert_eq!(
            addresses
                .iter()
                .map(EmailAddress::as_str)
                .collect::<Vec<_>>(),
            ["lena@example.org", "tomas@example.net", "priya@example.org"]
        );
    }

    #[test]
    fn something_that_is_no_address_is_refused() {
        // expect: an address among them that is none refuses them all
        assert!(matches!(
            to_addresses(&given(&["lena@example.org", "jonas@example"])),
            Err(GuestsError::InvalidEmail(_))
        ));
    }

    #[test]
    fn inviting_nobody_or_more_than_may_be_invited_at_once_is_refused() {
        // expect: nobody to invite is refused
        assert!(matches!(
            assert_may_be_invited_at_once(0),
            Err(GuestsError::NobodyMayJoin)
        ));
        // and: one more than may be invited at once is refused, as many as may are not
        assert!(matches!(
            assert_may_be_invited_at_once(MOST_PEOPLE_AT_ONCE + 1),
            Err(GuestsError::TooManyPeople { max, actual })
                if max == MOST_PEOPLE_AT_ONCE && actual == MOST_PEOPLE_AT_ONCE + 1
        ));
        assert!(assert_may_be_invited_at_once(MOST_PEOPLE_AT_ONCE).is_ok());
    }
}
