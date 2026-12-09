use email::EmailAddress;
use eventsourcing::{Agent, AggregateId};
use guests_contract::MOST_ADDRESSES_AT_ONCE;

use crate::catalog::GuestInvitationSummary;
use crate::error::GuestsError;
use crate::guests::GuestsCore;
use crate::id::GuestInvitationId;
use crate::invitation::{GuestInvitation, GuestInvitationCommand, Issuing, Meant, SharedAs};
use crate::invitation_mail::{Link, Shared};
use crate::secrets::{InvitationPassword, LinkToken};
use crate::subject::Subject;

/// An invitation an address was given, and whether its link was mailed to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invited {
    pub invitation: GuestInvitationSummary,
    pub mailed: bool,
}

/// Where an address invited finds its link: one of its own that still works, kept, or one issued now.
enum Found {
    Kept(GuestInvitationSummary),
    Issued(GuestInvitationId),
}

/// What inviting addresses comes to before anything is issued: where each address finds its link,
/// in the order given, and the invitations to issue for those without one.
struct Plan {
    found: Vec<Found>,
    issuing: Vec<(GuestInvitationId, Issuing)>,
}

impl GuestsCore {
    /// Invites each address to a subject that is still open, for an owner or an author of its project:
    /// a link of its own that one person joins through, every one asking the same password if one is given.
    /// An address whose link still works, neither withdrawn nor joined through yet, keeps that link,
    /// and no second one is made for it; the others are issued together, in one transaction.
    /// The links are answered in the order the addresses were given, an address given twice once.
    /// Once they are issued, each is mailed to its address, a link kept mailed again;
    /// a mail that does not go out refuses nothing, and is answered as not mailed.
    pub async fn invite_addresses(
        &self,
        subject: &Subject,
        emails: &[String],
        password: Option<&str>,
        agent: &Agent,
    ) -> Result<Vec<Invited>, GuestsError> {
        let addresses = crate::inviting::addresses_of(emails)?;
        let password = password.map(InvitationPassword::new).transpose()?;
        let known = self.subject_open_to_invite(subject, agent).await?;
        let password = match password {
            Some(password) => Some(password.digested().await),
            None => None,
        };
        let listed = self.invitations.invitations_on(subject).await?;
        let shared_as = SharedAs {
            name: self.subject_name(subject).await?,
            open_until: known.open_until,
        };
        let plan = crate::inviting::planned(addresses, &listed, |meant| {
            (
                GuestInvitationId::generate(self.clock.now()),
                Issuing {
                    subject: subject.clone(),
                    project: known.project.clone(),
                    issued_by: crate::guests::issued_by(agent),
                    meant,
                    token: LinkToken::drawn(),
                    password: password.clone(),
                    shared_as: shared_as.clone(),
                },
            )
        });
        let issued = self.issued_together(&plan.issuing, agent).await?;
        for kept in plan.kept() {
            self.shared_again(&kept, &shared_as, agent).await?;
        }

        let shared = self.shared_as_mailed(subject, &known, agent).await?;

        Ok(self.mailed_each(&shared, plan.answered(issued)).await)
    }

    /// Mails an invitation's link again to the address it is meant for, for an owner or an author of its project,
    /// while it still lets its person in; answers whether the mail went out.
    pub async fn mail_again(&self, invitation: &str, agent: &Agent) -> Result<bool, GuestsError> {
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
        let email = crate::inviting::address_still_waiting(&found.state)?;
        let known = self.known_subject(&issued.subject).await?;
        let shared = self
            .shared_as_mailed(&issued.subject, &known, agent)
            .await?;
        self.shared_again(
            &id,
            &SharedAs {
                name: shared.subject_name.clone(),
                open_until: known.open_until,
            },
            agent,
        )
        .await?;
        let link = Link {
            token: &issued.token,
            asks_password: issued.password.is_some(),
        };

        Ok(self.invitation_mailed(email, link, &shared).await)
    }

    /// Mails each invitation to the address it is meant for, one after the other, and tells which went out.
    async fn mailed_each(
        &self,
        shared: &Shared,
        invitations: Vec<GuestInvitationSummary>,
    ) -> Vec<Invited> {
        let mut invited = Vec::with_capacity(invitations.len());
        for invitation in invitations {
            let mailed = match &invitation.meant {
                Meant::ForAddress(email) => {
                    let link = Link {
                        token: &invitation.token,
                        asks_password: invitation.asks_password,
                    };
                    self.invitation_mailed(email, link, shared).await
                }
                Meant::ForAnyone { .. } => false,
            };
            invited.push(Invited { invitation, mailed });
        }

        invited
    }

    /// Records that an invitation was shared again with whom it is meant for, telling what it shares as it is now.
    async fn shared_again(
        &self,
        invitation: &GuestInvitationId,
        shared_as: &SharedAs,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let key = AggregateId::from(invitation);

        transacting::retrying!(&*self.transactions, |transaction| {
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
    async fn issued_together(
        &self,
        issuing: &[(GuestInvitationId, Issuing)],
        agent: &Agent,
    ) -> Result<Vec<GuestInvitationSummary>, GuestsError> {
        transacting::retrying!(&*self.transactions, |transaction| {
            let mut issued = Vec::with_capacity(issuing.len());
            for (id, issuing) in issuing {
                let key = AggregateId::from(id);
                self.invitation_events
                    .begin(
                        transaction,
                        &key,
                        GuestInvitationCommand::Issue(issuing.clone()),
                        agent,
                    )
                    .await?;
                let latest = self
                    .invitation_events
                    .latest_within(transaction, &key)
                    .await?;
                issued.push(GuestInvitationSummary::of(
                    *id,
                    latest.version,
                    &latest.state,
                ));
            }

            Ok::<_, GuestsError>(issued)
        })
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
                Found::Kept(kept) => Some(kept),
                Found::Issued(id) => issued
                    .iter()
                    .position(|made| made.id == id)
                    .map(|at| issued.swap_remove(at)),
            })
            .collect()
    }
}

/// Where each address finds its link: the one listed for it that still works, or a new one,
/// made as `issuing` makes an invitation meant for it.
fn planned(
    addresses: Vec<EmailAddress>,
    listed: &[GuestInvitationSummary],
    issuing: impl Fn(Meant) -> (GuestInvitationId, Issuing),
) -> Plan {
    let mut plan = Plan {
        found: Vec::with_capacity(addresses.len()),
        issuing: Vec::new(),
    };
    for email in addresses {
        let meant = Meant::ForAddress(email);
        match crate::inviting::still_working_for(listed, &meant) {
            Some(kept) => plan.found.push(Found::Kept(kept.clone())),
            None => {
                let (id, issued) = issuing(meant);
                plan.found.push(Found::Issued(id));
                plan.issuing.push((id, issued));
            }
        }
    }

    plan
}

/// The addresses to invite, each one an email address, an address given twice kept once in the order first given;
/// refused where none is given, or more than may be invited at once.
fn addresses_of(emails: &[String]) -> Result<Vec<EmailAddress>, GuestsError> {
    let mut addresses: Vec<EmailAddress> = Vec::with_capacity(emails.len());
    for email in emails {
        let address = EmailAddress::new(email)?;
        if !addresses.contains(&address) {
            addresses.push(address);
        }
    }
    if addresses.is_empty() {
        return Err(GuestsError::NobodyMayJoin);
    }
    if addresses.len() > MOST_ADDRESSES_AT_ONCE {
        return Err(GuestsError::TooManyAddresses {
            max: MOST_ADDRESSES_AT_ONCE,
            actual: addresses.len(),
        });
    }

    Ok(addresses)
}

/// The address an invitation is meant for, while it still lets its person in; refused for one meant for anyone,
/// one withdrawn, and one its person joined through already.
fn address_still_waiting(invitation: &GuestInvitation) -> Result<&EmailAddress, GuestsError> {
    let Meant::ForAddress(email) = &invitation.issued().meant else {
        return Err(GuestsError::NotForAnAddress);
    };
    if !invitation.stands() {
        return Err(GuestsError::InvitationNotThere);
    }
    if invitation.is_full() {
        return Err(GuestsError::InvitationFull);
    }

    Ok(email)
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
            meant,
            token: LinkToken::drawn(),
            password: None,
            shared_as: SharedAs {
                name: "Draft".to_owned(),
                open_until: None,
            },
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
            meant: Meant::ForAddress(address("lena@example.org")),
            token: LinkToken::drawn(),
            joined,
            asks_password: false,
            issued_at: clock::at(at),
            withdrawn_at: withdrawn.then(|| clock::at(at + 10)),
            deleted_at: None,
        }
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
        let plan = planned(
            vec![
                address("tomas@example.net"),
                address("lena@example.org"),
                address("priya@example.org"),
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
        let addresses = addresses_of(&given(&[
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
    fn addresses_are_refused_when_none_is_given_one_is_none_or_too_many_are_given() {
        // expect: nobody to invite is refused
        assert!(matches!(addresses_of(&[]), Err(GuestsError::NobodyMayJoin)));
        // and: something that is no address is refused
        assert!(matches!(
            addresses_of(&given(&["lena@example.org", "jonas@example"])),
            Err(GuestsError::InvalidEmail(_))
        ));
        // and: one more than may be invited at once is refused, as many as may are not
        let many = |count: usize| {
            (0..count)
                .map(|n| format!("reader{n}@example.org"))
                .collect::<Vec<_>>()
        };
        assert!(matches!(
            addresses_of(&many(MOST_ADDRESSES_AT_ONCE + 1)),
            Err(GuestsError::TooManyAddresses { max, actual })
                if max == MOST_ADDRESSES_AT_ONCE && actual == MOST_ADDRESSES_AT_ONCE + 1
        ));
        assert!(addresses_of(&many(MOST_ADDRESSES_AT_ONCE)).is_ok());
    }
}
