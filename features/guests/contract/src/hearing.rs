/// Defines a feature's listener that hears who was let in to which subject from outside its project, as a guest.
/// The listener passes this to the feature's core through `guest_access::HearsGuestAccess`.
/// A guest without an account is let in as themselves (`Agent::Guest`), an account that joined as itself as the account.
///
/// The feature's messaging crate must depend on `guest-access`, `async-trait`, `eventpublishing`, `eventsourcing`,
/// `inbox`, `messaging` and `transacting`, because the listener's code uses them.
#[macro_export]
macro_rules! guest_access_listener {
    ($listener:ident, $core:ty, $name:literal, $when_refused:literal) => {
        pub struct $listener {
            hearing: $core,
        }

        impl $listener {
            pub fn new(hearing: $core) -> Self {
                Self { hearing }
            }
        }

        #[async_trait::async_trait]
        impl inbox::KeptHandler for $listener {
            const NAME: &'static str = $name;
            const LISTENS_TO: &'static [&'static str] = &[$crate::JOINED];
            const WHEN_REFUSED: &'static str = $when_refused;

            async fn take_in(
                &self,
                transaction: &mut transacting::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let told = eventpublishing::published_in::<$crate::GuestEventDTO>(message)?;
                let $crate::GuestEventDTO::Joined { subject, who, .. } = told.event.body else {
                    return Err("this tells no guest who joined".into());
                };
                let guest = match who {
                    $crate::JoinerDTO::Named { .. } => {
                        eventsourcing::Agent::Guest(eventsourcing::GuestId::from(told.aggregate.id))
                    }
                    $crate::JoinerDTO::Account { account } => {
                        eventsourcing::Agent::Account(eventsourcing::AccountId::from(account))
                    }
                };

                Ok(guest_access::HearsGuestAccess::let_guest_in(
                    &self.hearing,
                    Some(transaction),
                    &guest,
                    &guest_access::Subject::new(subject.kind(), subject.id()),
                )
                .await?)
            }
        }
    };
}
