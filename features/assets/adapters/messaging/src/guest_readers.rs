use assets_core::{AssetsCore, ReadingCopyLink};
use async_trait::async_trait;
use eventsourcing::GuestId;
use guests_contract::{GuestEventDTO, JOINED, JoinerDTO, SubjectDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use transacting::Transaction;

/// Keeps which reading copy each guest joined.
pub struct RememberGuestReadersListener {
    assets: AssetsCore,
}

impl RememberGuestReadersListener {
    pub fn new(assets: AssetsCore) -> Self {
        Self { assets }
    }
}

#[async_trait]
impl KeptHandler for RememberGuestReadersListener {
    const NAME: &'static str = "assets-remember-guest-readers";
    const LISTENS_TO: &'static [&'static str] = &[JOINED];
    const WHEN_REFUSED: &'static str = "A guest who joined a reading copy did not reach the assets feature. They see none of its images.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest = GuestId::from(told.aggregate.id);

        match told.event.body {
            // TODO G7d: an account that joined is shown the copy's assets as itself.
            GuestEventDTO::Joined {
                who: JoinerDTO::Account { .. },
                ..
            } => Ok(()),
            GuestEventDTO::Joined {
                subject: SubjectDTO::ReadingCopy(copy),
                who: JoinerDTO::Named { .. },
                ..
            } => Ok(self
                .assets
                .guest_joined(
                    Some(transaction),
                    &guest,
                    &ReadingCopyLink::from(copy.as_str()),
                )
                .await?),
            _ => Err("this tells no guest who joined".into()),
        }
    }
}
