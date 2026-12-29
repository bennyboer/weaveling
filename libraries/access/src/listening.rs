/// Defines a feature's listener that hears who is a member of which project, in which role.
/// The listener passes this to the feature's core through `HearsAccess`.
/// It handles these events: founded, joined, role changed, left, removed and disbanded.
/// An abandoning, which follows the removal of the last member, changes nobody's membership.
///
/// The feature's messaging crate must depend on `access`, `async-trait`, `eventpublishing`, `eventsourcing`, `inbox`, `messaging` and `transactions`, because the listener's code uses them.
#[macro_export]
macro_rules! roles_listener {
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
                $crate::contracts::members::FOUNDED,
                $crate::contracts::members::JOINED,
                $crate::contracts::members::ROLE_CHANGED,
                $crate::contracts::members::LEFT,
                $crate::contracts::members::REMOVED,
                $crate::contracts::members::DISBANDED,
            ];

            async fn take_in(
                &self,
                transaction: &mut transactions::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let role_named = |named: &str| -> Result<$crate::Role, messaging::Failure> {
                    match named {
                        $crate::contracts::members::role::OWNER => Ok($crate::Role::Owner),
                        $crate::contracts::members::role::AUTHOR => Ok($crate::Role::Author),
                        $crate::contracts::members::role::READER => Ok($crate::Role::Reader),
                        _ => Err("the members name a role there is none of".into()),
                    }
                };
                let told = eventpublishing::published_in::<
                    $crate::contracts::members::MembersEventDTO,
                >(message)?;
                let project = told.aggregate.id;
                let version = eventsourcing::Version::of(told.aggregate.version);
                let (account, role) = match told.event.body {
                    $crate::contracts::members::MembersEventDTO::Founded { owner } => {
                        (owner, Some($crate::Role::Owner))
                    }
                    $crate::contracts::members::MembersEventDTO::Joined { account, role } => {
                        (account, Some(role_named(&role)?))
                    }
                    $crate::contracts::members::MembersEventDTO::RoleChanged { account, to } => {
                        (account, Some(role_named(&to)?))
                    }
                    $crate::contracts::members::MembersEventDTO::Left { account }
                    | $crate::contracts::members::MembersEventDTO::Removed { account } => {
                        (account, None)
                    }
                    $crate::contracts::members::MembersEventDTO::Abandoned => return Ok(()),
                    $crate::contracts::members::MembersEventDTO::Disbanded => {
                        return Ok($crate::HearsAccess::remember_disbanded(
                            &self.hearing,
                            Some(transaction),
                            &project,
                            version,
                        )
                        .await?);
                    }
                };

                Ok($crate::HearsAccess::remember_role(
                    &self.hearing,
                    Some(transaction),
                    &project,
                    &eventsourcing::AccountId::from(account),
                    version,
                    role,
                )
                .await?)
            }
        }
    };
}

/// Defines a feature's listener that hears which projects stand: started, put in the trash, restored, and deleted.
/// The listener passes this to the feature's core through `HearsAccess`:
/// a project started as out of the trash, so the feature has heard of it, and a project deleted as disbanded.
/// Where there are no accounts, this is all that says whether a project may be worked on.
///
/// The feature's messaging crate must depend on `access`, `async-trait`, `eventpublishing`, `eventsourcing`, `inbox`, `messaging` and `transactions`, because the listener's code uses them.
/// It hears the projects' contract, which `access` brings along.
#[macro_export]
macro_rules! standing_listener {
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
                $crate::contracts::projects::STARTED,
                $crate::contracts::projects::TRASHED,
                $crate::contracts::projects::RESTORED,
                $crate::contracts::projects::DELETED,
            ];

            async fn take_in(
                &self,
                transaction: &mut transactions::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let told = eventpublishing::published_in::<
                    $crate::contracts::projects::ProjectEventDTO,
                >(message)?;
                let project = &told.aggregate.id;
                let version = eventsourcing::Version::of(told.aggregate.version);
                let in_the_trash = match told.event.body {
                    $crate::contracts::projects::ProjectEventDTO::Started { .. }
                    | $crate::contracts::projects::ProjectEventDTO::Restored => false,
                    $crate::contracts::projects::ProjectEventDTO::Trashed { .. } => true,
                    $crate::contracts::projects::ProjectEventDTO::Deleted => {
                        return Ok($crate::HearsAccess::remember_disbanded(
                            &self.hearing,
                            Some(transaction),
                            project,
                            version,
                        )
                        .await?);
                    }
                    _ => {
                        return Err(
                            "this tells neither a starting, a trashing, a restoring nor a deleting"
                                .into(),
                        );
                    }
                };

                Ok($crate::HearsAccess::remember_trash(
                    &self.hearing,
                    Some(transaction),
                    project,
                    version,
                    in_the_trash,
                )
                .await?)
            }
        }
    };
}

/// Defines a feature's listener for the events that change who runs the instance.
///
/// The listener hears when an account becomes an operator, stops being one, or is deleted.
/// It passes each change to the feature's core through `HearsOperators`.
/// The listener's code uses `access`, `async-trait`, `eventpublishing`, `eventsourcing`, `inbox`, `messaging` and `transactions`.
/// So the feature's messaging crate must depend on these crates.
#[macro_export]
macro_rules! operators_listener {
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
                $crate::contracts::accounts::BECAME_OPERATOR,
                $crate::contracts::accounts::STOPPED_BEING_OPERATOR,
                $crate::contracts::accounts::DELETED,
            ];

            async fn take_in(
                &self,
                transaction: &mut transactions::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let told = eventpublishing::published_in::<
                    $crate::contracts::accounts::AccountEventDTO,
                >(message)?;
                let operator = match told.event.body {
                    $crate::contracts::accounts::AccountEventDTO::BecameOperator => true,
                    $crate::contracts::accounts::AccountEventDTO::StoppedBeingOperator
                    | $crate::contracts::accounts::AccountEventDTO::Deleted { .. } => false,
                    _ => return Err("this tells nothing of who runs the instance".into()),
                };

                Ok($crate::HearsOperators::remember_operator(
                    &self.hearing,
                    Some(transaction),
                    &eventsourcing::AccountId::from(told.aggregate.id),
                    eventsourcing::Version::of(told.aggregate.version),
                    operator,
                )
                .await?)
            }
        }
    };
}
