use std::sync::Arc;

use async_trait::async_trait;
use messaging::{Listener, ListenerName, Message, NotHandled, Subscription};

use crate::walking::RebuildStores;
use crate::{CHANGED, Failed, ListRebuildDTO, RestatedCopy, Standing};

/// How often the end of a copy's rebuild is tried again, when the run changed meanwhile.
const TRIES: u8 = 3;

/// Ends the rebuild of a feature's copies, once their owner told everything again.
///
/// It hears how every list's rebuild changed, and looks only at the restatements its copies wait for.
/// A restatement that finished, and started no earlier than the copy asked, ends the copy's rebuild.
/// One that started before the copy asked, or still runs, changes nothing.
pub struct FinishRestatedCopiesListener {
    named: &'static str,
    feature: &'static str,
    copies: Vec<Arc<dyn RestatedCopy>>,
    stores: RebuildStores,
}

impl FinishRestatedCopiesListener {
    pub(crate) fn of(
        named: &'static str,
        feature: &'static str,
        copies: Vec<Arc<dyn RestatedCopy>>,
        stores: RebuildStores,
    ) -> Self {
        Self {
            named,
            feature,
            copies,
            stores,
        }
    }

    async fn finish(&self, message: &Message) -> Result<(), Failed> {
        let restatement = crate::list_rebuild_in(message)?;
        if restatement.standing != Standing::UpToDate {
            return Ok(());
        }
        for copy in &self.copies {
            let waits_for_it =
                copy.owner() == restatement.feature && copy.restatement() == restatement.list;
            if waits_for_it {
                self.finish_copy(copy.as_ref(), &restatement).await?;
            }
        }

        Ok(())
    }

    async fn finish_copy(
        &self,
        copy: &dyn RestatedCopy,
        restatement: &ListRebuildDTO,
    ) -> Result<(), Failed> {
        for _ in 0..TRIES {
            let mut held = self
                .stores
                .held(copy.named(), &[], self.feature, copy.shape())
                .await?;
            let waiting = matches!(held.run.rebuild.standing, Standing::Waiting { .. });
            let covers_it = restatement.started_at >= held.run.rebuild.started_at;
            if !waiting || !covers_it {
                return Ok(());
            }
            held.run.restated(restatement, self.stores.clock.now());
            if self.stores.keep(&mut held, true).await? {
                return Ok(());
            }
        }

        Err("the copy changed each time its rebuild was to end".into())
    }
}

#[async_trait]
impl Listener for FinishRestatedCopiesListener {
    fn named(&self) -> ListenerName {
        ListenerName::parse(self.named).expect("a listener's name is written at compile time")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        vec![Subscription::parse(CHANGED).expect("a plain pattern")]
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        self.finish(message).await.map_err(|because| NotHandled {
            listener: self.named(),
            routing: message.routing.clone(),
            because,
        })
    }
}
