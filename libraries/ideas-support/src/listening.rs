/// Defines a feature's listener that hears which project each idea was captured in.
/// The listener passes this to the feature's core through `HearsIdeaProjects`.
/// Any other event of an idea is passed by.
///
/// The feature's messaging crate must depend on `ideas-support`, `async-trait`, `eventpublishing`, `inbox`,
/// `messaging` and `transactions`, because the listener's code uses them.
/// It hears the ideas' contract, which `ideas-support` brings along.
#[macro_export]
macro_rules! projects_of_ideas_listener {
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
            const LISTENS_TO: &'static [&'static str] = &[$crate::contract::CAPTURED];

            async fn take_in(
                &self,
                transaction: &mut transactions::Transaction,
                message: &messaging::Message,
            ) -> Result<(), messaging::Failure> {
                let captured =
                    eventpublishing::published_in::<$crate::contract::IdeaEventDTO>(message)?;
                let $crate::contract::IdeaEventDTO::Captured { project, .. } = captured.event.body
                else {
                    return Ok(());
                };

                Ok($crate::HearsIdeaProjects::remember_idea_project(
                    &self.hearing,
                    Some(transaction),
                    &captured.aggregate.id,
                    &project,
                )
                .await?)
            }
        }
    };
}
