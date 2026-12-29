/// Defines a feature's listener that hears who was let in to which subject from outside its project, as a guest,
/// shut out again, and forgotten: joined and let back in, or shut out, each at the version of the guest that told it
/// and the time it was told, or forgotten whole at a time.
/// The listener passes this to the feature's core through `HearsGuestAccess`.
/// A guest without an account is let in as themselves (`Agent::Guest`), an account that joined as itself as the account.
///
/// The feature's messaging crate must depend on `guests-support`, `async-trait`, `eventpublishing`, `eventsourcing`,
/// `inbox`, `messaging` and `transactions`, because the listener's code uses them.
/// It hears the guests' contract, which `guests-support` brings along.
#[macro_export]
macro_rules! guest_access_listener {
    ($listener:ident, $core:ty, $name:literal) => {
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
                $crate::contract::JOINED,
                $crate::contract::SHUT_OUT,
                $crate::contract::LET_BACK_IN,
                $crate::contract::FORGOTTEN,
            ];

            async fn take_in(
                &self,
                transaction: &mut transactions::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                enum Word {
                    LetIn,
                    ShutOut,
                    Forgotten,
                }

                let told = eventpublishing::published_in::<$crate::contract::GuestEventDTO>(message)?;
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
                    || -> Result<($crate::contract::SubjectDTO, Option<String>), messaging::Failure> {
                        let subject = told
                            .context
                            .get($crate::contract::context::SUBJECT)
                            .ok_or("a guest's event tells no subject in its context")?
                            .parse::<$crate::contract::SubjectDTO>()
                            .map_err(|_| "a guest's event tells a subject of no known kind")?;

                        Ok((subject, told.context.get($crate::contract::context::ACCOUNT).cloned()))
                    };
                let (subject, guest, word) = match &told.event.body {
                    $crate::contract::GuestEventDTO::Joined { subject, who, .. } => {
                        let account = match who {
                            $crate::contract::JoinerDTO::Account { account } => Some(account.clone()),
                            $crate::contract::JoinerDTO::Named { .. } => None,
                        };
                        (subject.clone(), as_guest(account), Word::LetIn)
                    }
                    $crate::contract::GuestEventDTO::LetBackIn => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::LetIn)
                    }
                    $crate::contract::GuestEventDTO::ShutOut => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::ShutOut)
                    }
                    $crate::contract::GuestEventDTO::Forgotten { .. } => {
                        let (subject, account) = in_context()?;
                        (subject, as_guest(account), Word::Forgotten)
                    }
                    _ => return Err("this tells of no guest let in, shut out or forgotten".into()),
                };
                let subject = $crate::Subject::new(subject.kind(), subject.id());

                Ok(match word {
                    Word::LetIn => {
                        $crate::HearsGuestAccess::let_guest_in(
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
                        $crate::HearsGuestAccess::shut_guest_out(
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
                        $crate::HearsGuestAccess::forget_guest(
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
