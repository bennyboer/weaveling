use std::collections::BTreeSet;

use email::{AddressDigest, EmailAddress};
use eventsourcing::{Agent, AggregateId};

use crate::error::GuestsError;
use crate::guest::{Joining, Through};
use crate::guests::GuestsCore;
use crate::id::{GuestId, GuestInvitationId, KnownProjectGuestId};
use crate::invitation::{Issuing, Meant};
use crate::known_project_guest::KnownAs;
use crate::secrets::ForgetToken;

impl GuestsCore {
    /// Forgets a guest as they asked, leaving the project as a guest.
    /// Every guest they joined its copies as is forgotten, with their sessions, names and addresses.
    /// The invitations made for their address go, and whom the project knows them as, consents included.
    /// A guest who left no address is known by nothing else, so they alone are forgotten.
    /// Where they ask for it, their comments are to be deleted too, as each guest forgotten tells.
    pub async fn forget_me(
        &self,
        guest: &GuestId,
        joined: &Joining,
        delete_comments: bool,
    ) -> Result<(), GuestsError> {
        let known = crate::known_project_guests::known_as(&joined.who)
            .map(|who| KnownProjectGuestId::of(&joined.project, &who));
        let mut guests = BTreeSet::from([*guest]);
        if let Some(known) = &known
            && let Some(standing) = self.known_project_guest(known).await?
        {
            guests.extend(standing.guests().iter().copied());
        }

        self.forget_entirely(known.as_slice(), &guests, &guest.acting(), delete_comments)
            .await
    }

    /// Forgets whoever a guest invitation mail was meant for, by the token in its link, as if they had asked.
    /// The invitation and its address go, with whoever joined through it and whom the project knows them as.
    /// A token that leads to no invitation made for an address is not there.
    /// Where they ask the project to be kept from inviting their address again,
    /// the invitation tells so before it goes, by the address's digest alone.
    /// Where they ask for it, their comments are to be deleted too, as each guest forgotten tells.
    pub async fn forget_by_invitation_token(
        &self,
        token: &str,
        prevent_from_being_invited_again: bool,
        delete_comments: bool,
    ) -> Result<(), GuestsError> {
        let given = ForgetToken::given(token).ok_or(GuestsError::InvitationNotThere)?;
        let invitation = *given.invitation();
        let issued = self.issued_invitation(&invitation).await?;
        let email = address_forgotten_by(&issued, &given)?;

        let mut known = vec![KnownProjectGuestId::of(
            &issued.project,
            &KnownAs::Address(email.clone()),
        )];
        let mut guests = BTreeSet::new();
        for guest in self.guests.joined_through(&invitation).await? {
            guests.insert(guest);
            if let Ok(standing) = self
                .guest_events
                .latest(None, &AggregateId::from(&guest))
                .await
                && let Some(who) =
                    crate::known_project_guests::known_as(&standing.state.joined().who)
            {
                known.push(KnownProjectGuestId::of(&issued.project, &who));
            }
        }
        known.sort();
        known.dedup();
        for each in &known {
            if let Some(standing) = self.known_project_guest(each).await? {
                guests.extend(standing.guests().iter().copied());
            }
        }

        self.forget_entirely(&known, &guests, &Agent::System, delete_comments)
            .await?;
        let prevented_by =
            prevent_from_being_invited_again.then(|| AddressDigest::of(email, &self.address_key));
        self.forget_invitation(&invitation, prevented_by.as_ref())
            .await
    }

    /// Forgets a known guest entirely, for an owner or an author of their project, as if they had asked:
    /// every guest they joined as, the invitations made for their address, and whom the project knows them as.
    /// Someone never known, or who may not see the project, is not there.
    pub async fn forget_known_guest_entirely(
        &self,
        known: &str,
        agent: &Agent,
    ) -> Result<(), GuestsError> {
        let id = known
            .parse::<KnownProjectGuestId>()
            .map_err(|_| GuestsError::NotKnownToProject)?;
        let standing = self
            .known_project_guest(&id)
            .await?
            .ok_or(GuestsError::NotKnownToProject)?;
        self.assert_owner_or_author_of_project(
            agent,
            standing.project(),
            GuestsError::NotKnownToProject,
        )
        .await?;

        self.forget_entirely(&[id], standing.guests(), agent, false)
            .await
    }

    /// Forgets the guests, then the invitations made for an address that they came through,
    /// then the known guests, each in a transaction of its own; each guest forgotten tells whether their comments
    /// are to be deleted too.
    async fn forget_entirely(
        &self,
        known: &[KnownProjectGuestId],
        guests: &BTreeSet<GuestId>,
        agent: &Agent,
        delete_comments: bool,
    ) -> Result<(), GuestsError> {
        let mut invitations = Vec::new();
        for guest in guests {
            let Some(standing) = self
                .guest_events
                .latest_if_any(None, &AggregateId::from(guest))
                .await?
            else {
                continue;
            };
            let joined = standing.state.joined();
            if let Through::Address(_) = joined.through {
                invitations.push(joined.invitation);
            }
        }

        for guest in guests {
            self.forget_guest(guest, delete_comments).await?;
        }
        for invitation in &invitations {
            self.forget_invitation(invitation, None).await?;
        }
        for each in known {
            self.forget_known_project_guest(each, agent).await?;
        }

        Ok(())
    }

    /// What an invitation was issued as; one never issued, or forgotten, is not there.
    async fn issued_invitation(
        &self,
        invitation: &GuestInvitationId,
    ) -> Result<Issuing, GuestsError> {
        self.invitation_events
            .latest_if_any(None, &AggregateId::from(invitation))
            .await?
            .map(|standing| standing.state.issued().clone())
            .ok_or(GuestsError::InvitationNotThere)
    }
}

/// The address an invitation was meant for, where the token given is the one it keeps for forgetting it;
/// an invitation for anyone else, or another token, is not there.
fn address_forgotten_by<'a>(
    issued: &'a Issuing,
    given: &ForgetToken,
) -> Result<&'a EmailAddress, GuestsError> {
    let (Some(kept), Meant::ForAddress(email)) = (&issued.forget_token, &issued.meant) else {
        return Err(GuestsError::InvitationNotThere);
    };
    if kept != given {
        return Err(GuestsError::InvitationNotThere);
    }

    Ok(email)
}
