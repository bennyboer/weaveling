/// Defines a feature's listener that hears who was let in to which subject from outside its project, as a guest,
/// and shut out again: joined and let back in, or shut out, each at the version of the guest that told it.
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
            const LISTENS_TO: &'static [&'static str] =
                &[$crate::JOINED, $crate::SHUT_OUT, $crate::LET_BACK_IN];
            const WHEN_REFUSED: &'static str = $when_refused;

            async fn take_in(
                &self,
                transaction: &mut transacting::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let told = eventpublishing::published_in::<$crate::GuestEventDTO>(message)?;
                let version = told.aggregate.version;
                let guest_id = told.aggregate.id;
                let as_guest = |account: Option<String>| match account {
                    Some(account) => {
                        eventsourcing::Agent::Account(eventsourcing::AccountId::from(account))
                    }
                    None => eventsourcing::Agent::Guest(eventsourcing::GuestId::from(guest_id)),
                };
                let (subject, guest, let_in) = match told.event.body {
                    $crate::GuestEventDTO::Joined { subject, who, .. } => {
                        let account = match who {
                            $crate::JoinerDTO::Account { account } => Some(account),
                            $crate::JoinerDTO::Named { .. } => None,
                        };
                        (subject, as_guest(account), true)
                    }
                    $crate::GuestEventDTO::LetBackIn { subject, account } => {
                        (subject, as_guest(account), true)
                    }
                    $crate::GuestEventDTO::ShutOut { subject, account } => {
                        (subject, as_guest(account), false)
                    }
                    _ => return Err("this tells of no guest let in or out".into()),
                };
                let subject = guest_access::Subject::new(subject.kind(), subject.id());

                Ok(match let_in {
                    true => {
                        guest_access::HearsGuestAccess::let_guest_in(
                            &self.hearing,
                            Some(transaction),
                            &guest,
                            &subject,
                            version,
                        )
                        .await?
                    }
                    false => {
                        guest_access::HearsGuestAccess::shut_guest_out(
                            &self.hearing,
                            Some(transaction),
                            &guest,
                            &subject,
                            version,
                        )
                        .await?
                    }
                })
            }
        }
    };
}
