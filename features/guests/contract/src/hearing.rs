/// Defines a feature's listener that hears who was let in to which subject from outside its project, as a guest,
/// shut out again, and forgotten: joined and let back in, or shut out, each at the version of the guest that told it
/// and the time it was told, or forgotten whole at a time.
/// The listener passes this to the feature's core through `guests_support::HearsGuestAccess`.
/// A guest without an account is let in as themselves (`Agent::Guest`), an account that joined as itself as the account.
///
/// The feature's messaging crate must depend on `guests-support`, `async-trait`, `eventpublishing`, `eventsourcing`,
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
            const LISTENS_TO: &'static [&'static str] = &[
                $crate::JOINED,
                $crate::SHUT_OUT,
                $crate::LET_BACK_IN,
                $crate::FORGOTTEN,
            ];
            const WHEN_REFUSED: &'static str = $when_refused;

            async fn take_in(
                &self,
                transaction: &mut transacting::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                enum Word {
                    LetIn,
                    ShutOut,
                    Forgotten,
                }

                let told = eventpublishing::published_in::<$crate::GuestEventDTO>(message)?;
                let version = told.aggregate.version;
                let told_at = message.occurred_at;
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
                let (subject, guest, word) = match &told.event.body {
                    $crate::GuestEventDTO::Joined { subject, who, .. } => {
                        let account = match who {
                            $crate::JoinerDTO::Account { account } => Some(account.clone()),
                            $crate::JoinerDTO::Named { .. } => None,
                        };
                        (subject.clone(), as_guest(account), Word::LetIn)
                    }
                    $crate::GuestEventDTO::LetBackIn => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::LetIn)
                    }
                    $crate::GuestEventDTO::ShutOut => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::ShutOut)
                    }
                    $crate::GuestEventDTO::Forgotten { .. } => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::Forgotten)
                    }
                    _ => return Err("this tells of no guest let in, shut out or forgotten".into()),
                };
                let subject = guests_support::Subject::new(subject.kind(), subject.id());

                Ok(match word {
                    Word::LetIn => {
                        guests_support::HearsGuestAccess::let_guest_in(
                            &self.hearing,
                            Some(transaction),
                            &guest,
                            &subject,
                            version,
                            told_at,
                        )
                        .await?
                    }
                    Word::ShutOut => {
                        guests_support::HearsGuestAccess::shut_guest_out(
                            &self.hearing,
                            Some(transaction),
                            &guest,
                            &subject,
                            version,
                            told_at,
                        )
                        .await?
                    }
                    Word::Forgotten => {
                        guests_support::HearsGuestAccess::forget_guest(
                            &self.hearing,
                            Some(transaction),
                            &guest,
                            &subject,
                            told_at,
                        )
                        .await?
                    }
                })
            }
        }
    };
}
