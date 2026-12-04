use eventsourcing::GuestId;
use guests_contract::{GuestEventDTO, JOINED, JoinerDTO, SubjectDTO};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use readings_core::ReadingsCore;
use transacting::Transaction;

pub struct LetGuestsReadListener {
    readings: ReadingsCore,
}

impl LetGuestsReadListener {
    pub fn new(readings: ReadingsCore) -> Self {
        Self { readings }
    }
}

#[async_trait::async_trait]
impl KeptHandler for LetGuestsReadListener {
    const NAME: &'static str = "readings-let-guests-read";
    const LISTENS_TO: &'static [&'static str] = &[JOINED];
    const WHEN_REFUSED: &'static str = "A guest who joined did not reach the readings feature. They cannot read the reading copy they joined.";

    /// Lets a guest who joined read the reading copy they joined.
    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<GuestEventDTO>(message)?;
        let guest = GuestId::from(told.aggregate.id);

        match told.event.body {
            // TODO G7c: an account that joined reads as itself.
            GuestEventDTO::Joined {
                who: JoinerDTO::Account { .. },
                ..
            } => Ok(()),
            GuestEventDTO::Joined {
                subject: SubjectDTO::ReadingCopy(copy),
                who: JoinerDTO::Named { .. },
                ..
            } => Ok(self
                .readings
                .guest_joined(Some(transaction), &guest, &copy)
                .await?),
            _ => Err("this tells no guest who joined".into()),
        }
    }
}
