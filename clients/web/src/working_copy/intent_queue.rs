use std::collections::VecDeque;

/// An intent waiting in the queue, with whoever waits for its answer, if anyone does.
struct Queued<I, W> {
    intent: I,
    waiter: Option<W>,
}

/// The author's intents that are not answered yet, in the order they were made.
/// The first one is being sent, or is the next to be sent.
/// `W` is whoever waits for the answer to an intent; an intent someone waits for is never merged.
pub(super) struct IntentQueue<I, W> {
    queued: VecDeque<Queued<I, W>>,
    sending: bool,
}

impl<I: Clone, W> IntentQueue<I, W> {
    pub(super) fn new() -> Self {
        Self {
            queued: VecDeque::new(),
            sending: false,
        }
    }

    /// The intents not answered yet, in the order they were made.
    pub(super) fn intents(&self) -> impl Iterator<Item = &I> {
        self.queued.iter().map(|queued| &queued.intent)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.queued.is_empty()
    }

    /// Queues an intent, or merges it into the last one where that one is still waiting,
    /// nobody waits for its answer, and `merged_after` makes one of the two.
    pub(super) fn intend(&mut self, intent: I, merged_after: impl FnOnce(&I, &I) -> Option<I>) {
        let waiting = self.queued.len() > usize::from(self.sending);
        let merged = self
            .queued
            .back_mut()
            .filter(|last| waiting && last.waiter.is_none())
            .and_then(|last| merged_after(&intent, &last.intent).map(|merged| (last, merged)));
        match merged {
            Some((last, merged)) => last.intent = merged,
            None => self.queued.push_back(Queued {
                intent,
                waiter: None,
            }),
        }
    }

    /// Queues an intent that someone waits for, never merged with another.
    pub(super) fn awaited(&mut self, intent: I, waiter: W) {
        self.queued.push_back(Queued {
            intent,
            waiter: Some(waiter),
        });
    }

    /// The intent to send now, if one waits and none is being sent; it counts as being sent.
    pub(super) fn next(&mut self) -> Option<I> {
        if self.sending {
            return None;
        }
        let next = self.queued.front().map(|queued| queued.intent.clone());
        self.sending = next.is_some();

        next
    }

    /// Takes the intent sent off the queue, once it is answered, and hands back whoever waits for it.
    pub(super) fn answered(&mut self) -> Option<W> {
        self.sending = false;

        self.queued.pop_front().and_then(|queued| queued.waiter)
    }
}
