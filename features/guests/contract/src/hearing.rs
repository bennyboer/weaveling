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
                let in_context =
                    || -> Result<($crate::SubjectDTO, Option<String>), messaging::Failure> {
                        let subject = told
                            .context
                            .get($crate::context::SUBJECT)
                            .ok_or("a guest's event tells no subject in its context")?
                            .parse::<$crate::SubjectDTO>()
                            .map_err(|_| "a guest's event tells a subject of no known kind")?;

                        Ok((subject, told.context.get($crate::context::ACCOUNT).cloned()))
                    };
                let (subject, guest, let_in) = match &told.event.body {
                    $crate::GuestEventDTO::Joined { subject, who, .. } => {
                        let account = match who {
                            $crate::JoinerDTO::Account { account } => Some(account.clone()),
                            $crate::JoinerDTO::Named { .. } => None,
                        };
                        (subject.clone(), as_guest(account), true)
                    }
                    $crate::GuestEventDTO::LetBackIn => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), true)
                    }
                    $crate::GuestEventDTO::ShutOut => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), false)
                    }
                    _ => return Err("this tells of no guest let in or shut out".into()),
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
