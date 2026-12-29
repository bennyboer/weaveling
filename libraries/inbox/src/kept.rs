use std::sync::Arc;

use async_trait::async_trait;
use messaging::{Failure, Listener, ListenerName, Message, NotHandled, Subscription};
use transactions::{Transaction, Transactions};

use crate::{Failed, Inbox};

#[async_trait]
pub trait KeptHandler: Send + Sync {
    const NAME: &'static str;
    const LISTENS_TO: &'static [&'static str];

    /// Whether messages that waited together are taken in together, by one `take_in_all` in one transaction.
    /// Meant for state messages, of which a later one of the same thing makes the earlier ones needless.
    const TAKES_IN_TOGETHER: bool = false;

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure>;

    /// Takes in the messages not heard before among those that waited together, in their order.
    /// Each is taken in on its own, unless the handler leaves out what it does not need.
    async fn take_in_all(
        &self,
        transaction: &mut Transaction,
        messages: &[&Message],
    ) -> Result<(), Failure> {
        for message in messages {
            self.take_in(transaction, message).await?;
        }

        Ok(())
    }
}

#[async_trait]
pub trait EffectHandler: Send + Sync {
    const NAME: &'static str;
    const LISTENS_TO: &'static [&'static str];

    async fn take_in(&self, message: &Message) -> Result<(), Failure>;
}

pub struct Inboxed<H> {
    pub(crate) handler: H,
    transactions: Arc<dyn Transactions>,
    inbox: Arc<dyn Inbox>,
}

impl<H: KeptHandler> Inboxed<H> {
    pub fn new(handler: H, transactions: Arc<dyn Transactions>, inbox: Arc<dyn Inbox>) -> Self {
        Self {
            handler,
            transactions,
            inbox,
        }
    }

    async fn hear(&self, listener: &ListenerName, message: &Message) -> Result<(), Failure> {
        transactions::retrying!(&*self.transactions, |transaction| {
            if self
                .inbox
                .heard_before(transaction, listener, message.id)
                .await
                .map_err(Failed::from)?
            {
                return Ok(());
            }
            self.handler
                .take_in(transaction, message)
                .await
                .map_err(Failed)
        })
        .map_err(|unheard| unheard.0)
    }

    async fn hear_all(&self, listener: &ListenerName, messages: &[Message]) -> Result<(), Failure> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let mut unheard = Vec::with_capacity(messages.len());
            for message in messages {
                if !self
                    .inbox
                    .heard_before(transaction, listener, message.id)
                    .await
                    .map_err(Failed::from)?
                {
                    unheard.push(message);
                }
            }
            self.handler
                .take_in_all(transaction, &unheard)
                .await
                .map_err(Failed)
        })
        .map_err(|unheard| unheard.0)
    }

    async fn each_on_its_own(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        let mut answered = Vec::with_capacity(messages.len());
        for message in messages {
            answered.push(self.handle(message).await);
        }

        answered
    }
}

#[async_trait]
impl<H: KeptHandler> Listener for Inboxed<H> {
    fn named(&self) -> ListenerName {
        ListenerName::parse(H::NAME).expect("a handler's name is written at compile time")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        H::LISTENS_TO
            .iter()
            .map(|pattern| {
                Subscription::parse(pattern)
                    .expect("a handler's patterns are written at compile time")
            })
            .collect()
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        let listener = self.named();

        self.hear(&listener, message)
            .await
            .map_err(|because| NotHandled {
                listener,
                routing: message.routing.clone(),
                because,
            })
    }

    /// With a handler that takes in together, the messages are taken in in one transaction.
    /// Should that fail, each is taken in on its own, so one message that cannot be taken in
    /// holds up only itself.
    async fn handle_all(&self, messages: &[Message]) -> Vec<Result<(), NotHandled>> {
        if !H::TAKES_IN_TOGETHER || messages.len() < 2 {
            return self.each_on_its_own(messages).await;
        }
        let listener = self.named();
        match self.hear_all(&listener, messages).await {
            Ok(()) => messages.iter().map(|_| Ok(())).collect(),
            Err(why) => {
                tracing::warn!(%listener, error = %why, "messages could not be taken in together, so each is taken in on its own");

                self.each_on_its_own(messages).await
            }
        }
    }
}

pub struct InboxedEffect<H> {
    pub(crate) handler: H,
    transactions: Arc<dyn Transactions>,
    inbox: Arc<dyn Inbox>,
}

impl<H: EffectHandler> InboxedEffect<H> {
    pub fn new(handler: H, transactions: Arc<dyn Transactions>, inbox: Arc<dyn Inbox>) -> Self {
        Self {
            handler,
            transactions,
            inbox,
        }
    }

    async fn hear(&self, listener: &ListenerName, message: &Message) -> Result<(), Failure> {
        let heard = transactions::retrying!(&*self.transactions, |asking| {
            Ok::<_, Failed>(self.inbox.was_heard(asking, listener, message.id).await?)
        })
        .map_err(|unheard| unheard.0)?;
        if heard {
            return Ok(());
        }
        self.handler.take_in(message).await?;

        transactions::retrying!(&*self.transactions, |noting| {
            Ok::<_, Failed>(
                self.inbox
                    .heard_before(noting, listener, message.id)
                    .await?,
            )
        })
        .map(|_| ())
        .map_err(|unheard| unheard.0)
    }
}

#[async_trait]
impl<H: EffectHandler> Listener for InboxedEffect<H> {
    fn named(&self) -> ListenerName {
        ListenerName::parse(H::NAME).expect("a handler's name is written at compile time")
    }

    fn listens_to(&self) -> Vec<Subscription> {
        H::LISTENS_TO
            .iter()
            .map(|pattern| {
                Subscription::parse(pattern)
                    .expect("a handler's patterns are written at compile time")
            })
            .collect()
    }

    fn holds_a_connection_while_handling(&self) -> bool {
        false
    }

    async fn handle(&self, message: &Message) -> Result<(), NotHandled> {
        let listener = self.named();

        self.hear(&listener, message)
            .await
            .map_err(|because| NotHandled {
                listener,
                routing: message.routing.clone(),
                because,
            })
    }
}
