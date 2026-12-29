use std::sync::Arc;

use clock::Clock;
use tombstones::ForgetOldTombstones;
use transactions::Transactions;

use crate::{EffectHandler, HeardMessages, Inbox, Inboxed, InboxedEffect, KeptHandler};

#[derive(Clone)]
pub struct Hearing {
    transactions: Arc<dyn Transactions>,
    inbox: Arc<dyn Inbox>,
}

impl Hearing {
    pub fn new(transactions: Arc<dyn Transactions>, inbox: Arc<dyn Inbox>) -> Self {
        Self {
            transactions,
            inbox,
        }
    }

    pub fn inboxed<H: KeptHandler>(&self, handler: H) -> Inboxed<H> {
        Inboxed::new(handler, self.transactions.clone(), self.inbox.clone())
    }

    pub fn inboxed_effect<H: EffectHandler>(&self, handler: H) -> InboxedEffect<H> {
        InboxedEffect::new(handler, self.transactions.clone(), self.inbox.clone())
    }

    pub fn forgetting(&self, named: &'static str, clock: Arc<dyn Clock>) -> ForgetOldTombstones {
        ForgetOldTombstones::of(
            named,
            HeardMessages::of(self.inbox.clone(), self.transactions.clone()),
            |heard: HeardMessages, before, at_most| async move {
                heard.forget_heard_before(before, at_most).await
            },
            clock,
        )
    }
}
