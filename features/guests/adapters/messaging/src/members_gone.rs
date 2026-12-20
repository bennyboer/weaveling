use async_trait::async_trait;
use eventsourcing::AccountId;
use guests_core::{GuestsCore, ProjectLink};
use inbox::EffectHandler;
use members_contract::{LEFT, MembersEventDTO, REMOVED};
use messaging::{Failure, Message};

/// Withdraws the links a member shared in a project once they left it or were removed from it, as the members tell it.
/// The links are withdrawn in transactions of their own, outside the one the inbox notes the message in,
/// as SQLite lets only one write at a time; withdrawing them again changes nothing.
pub struct WithdrawLinksOfMembersGoneListener {
    guests: GuestsCore,
}

impl WithdrawLinksOfMembersGoneListener {
    pub fn new(guests: GuestsCore) -> Self {
        Self { guests }
    }
}

#[async_trait]
impl EffectHandler for WithdrawLinksOfMembersGoneListener {
    const NAME: &'static str = "guests-withdraw-links-of-members-gone";
    const LISTENS_TO: &'static [&'static str] = &[LEFT, REMOVED];
    const WHEN_REFUSED: &'static str = "A member left a project, or was removed from it, but the guests feature was not told. The links they shared to its reading copies still let guests join.";

    async fn take_in(&self, message: &Message) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<MembersEventDTO>(message)?;
        let account = match told.event.body {
            MembersEventDTO::Left { account } | MembersEventDTO::Removed { account } => account,
            _ => return Err("this tells of no member who left or was removed".into()),
        };

        Ok(self
            .guests
            .withdraw_invitations_issued_by(
                &AccountId::from(account),
                &ProjectLink::from(told.aggregate.id.as_str()),
            )
            .await?)
    }
}
