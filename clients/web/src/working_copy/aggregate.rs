use std::future::Future;
use std::rc::Rc;

use leptos::prelude::*;
use leptos::task;
use serde::de::DeserializeOwned;

use crate::http::ApiError;
use crate::live::Subscription;
use crate::working_copy::landed::{Lander, Landing};
use crate::working_copy::{Answer, Failing, Intent, Landed, Versioned};
use live_contract::FrameDTO;

const TRIES_AGAINST_NEWER: u8 = 3;

type Sending<A, I> = Rc<dyn Fn(A, I) -> Answer<A>>;
type Reading<A> = Rc<dyn Fn() -> Answer<A>>;
type Noticing<A> = Rc<dyn Fn(&A, &A, &mut dyn FnMut())>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadingAgain {
    Not,
    OnItsWay,
    OnceMore,
}

/// What the author works on.
///
/// It is the aggregate as the server last confirmed it, with the author's own intents laid over it until each one is answered.
/// Intents are sent one at a time, in the order they were made.
/// Each one is based on the version it was made on, and it is refused if another author changed the aggregate in between.
/// An intent that is still waiting is merged with the next one where possible.
/// So a held key sends only the final state, not every step.
pub struct WorkingCopy<A: Send + Sync + 'static, I: Send + Sync + 'static> {
    confirmed: RwSignal<Option<A>>,
    pending: RwSignal<Vec<I>>,
    sending: RwSignal<bool>,
    awaited: StoredValue<Vec<Option<Lander>>, LocalStorage>,
    send: StoredValue<Sending<A, I>, LocalStorage>,
    read: StoredValue<Reading<A>, LocalStorage>,
    failed: StoredValue<Failing, LocalStorage>,
    reading_again: StoredValue<ReadingAgain>,
    noticing: StoredValue<Option<Noticing<A>>, LocalStorage>,
    told_meanwhile: StoredValue<bool>,
}

impl<A: Send + Sync + 'static, I: Send + Sync + 'static> Clone for WorkingCopy<A, I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A: Send + Sync + 'static, I: Send + Sync + 'static> Copy for WorkingCopy<A, I> {}

impl<A: Versioned, I: Intent<A>> WorkingCopy<A, I> {
    /// `send` carries out one intent on the version it is given.
    /// `read` fetches the whole aggregate.
    /// `failed` is called with the refusal of an intent that nobody waits on, and with a failed reading.
    pub fn new<Sent, Read>(
        send: impl Fn(A, I) -> Sent + 'static,
        read: impl Fn() -> Read + 'static,
        failed: impl Fn(ApiError) + 'static,
    ) -> Self
    where
        Sent: Future<Output = Result<A, ApiError>> + 'static,
        Read: Future<Output = Result<A, ApiError>> + 'static,
    {
        let send: Sending<A, I> = Rc::new(move |on, intent| Box::pin(send(on, intent)));
        let read: Reading<A> = Rc::new(move || Box::pin(read()));
        let failed: Failing = Rc::new(failed);

        Self {
            confirmed: RwSignal::new(None),
            pending: RwSignal::new(Vec::new()),
            sending: RwSignal::new(false),
            awaited: StoredValue::new_local(Vec::new()),
            send: StoredValue::new_local(send),
            read: StoredValue::new_local(read),
            failed: StoredValue::new_local(failed),
            reading_again: StoredValue::new(ReadingAgain::Not),
            noticing: StoredValue::new_local(None),
            told_meanwhile: StoredValue::new(false),
        }
    }

    /// Calls `noticed` for every change by other authors that is taken in, whether reported by the server or read.
    ///
    /// `noticed` gets the state before, the state after, and a function that does the actual taking in.
    /// `noticed` can wrap that function, for example to keep the cursor in place.
    /// Answers to the author's own intents never call `noticed`.
    /// A reported change could be the author's own, so changes reported while any of the author's intents are unanswered are held back.
    /// The aggregate is read again once all of them are answered.
    pub fn noticing_others(self, noticed: impl Fn(&A, &A, &mut dyn FnMut()) + 'static) {
        let noticed: Noticing<A> = Rc::new(noticed);
        _ = self.noticing.try_set_value(Some(noticed));
    }

    /// The aggregate as the author sees it.
    /// It is the confirmed state with every unanswered intent of the author laid over it.
    pub fn shown(self) -> Option<A> {
        self.confirmed.get().map(|mut shown| {
            self.pending.with(|pending| {
                for intent in pending {
                    intent.lay_over(&mut shown);
                }
            });

            shown
        })
    }

    pub fn confirmed(self) -> Option<A> {
        self.confirmed.get()
    }

    /// Whether any of the author's intents is still being sent or waiting to be sent.
    /// Buttons use this to show as busy, and saving waits for it.
    pub fn unanswered(self) -> bool {
        self.pending.with(|pending| !pending.is_empty())
    }

    pub fn confirmed_untracked(self) -> Option<A> {
        self.confirmed.get_untracked()
    }

    pub fn intend(self, intent: I) {
        let awaited_last = self
            .awaited
            .with_value(|awaited| awaited.last().is_some_and(Option::is_some));
        let merged = self.pending.with_untracked(|pending| {
            let waiting_last = pending.len() > usize::from(self.sending.get_untracked());

            (waiting_last && !awaited_last)
                .then(|| pending.last().and_then(|last| intent.merged_after(last)))
                .flatten()
        });

        match merged {
            Some(merged) => self.pending.update(|pending| {
                if let Some(last) = pending.last_mut() {
                    *last = merged;
                }
            }),
            None => self.queue(intent, None),
        }
        self.send_next();
    }

    /// Queues an intent like `intend` does, and returns a future for its answer.
    ///
    /// The future resolves once the server accepted the intent, or with the reason it was refused.
    /// If it was refused because another change got in first, the aggregate is read again before the answer is given.
    /// This intent is never merged, because the caller waits for this exact one.
    /// A refusal is reported only to the caller.
    pub fn intended(self, intent: I) -> Landed {
        let landing = Rc::new(Landing::default());
        self.queue(intent, Some(landing.clone()));
        self.send_next();

        Landed(landing)
    }

    fn queue(self, intent: I, landing: Option<Rc<Landing>>) {
        self.pending.update(|pending| pending.push(intent));
        self.awaited
            .update_value(|awaited| awaited.push(landing.map(Lander)));
    }

    /// Takes in the aggregate at a version reported by the server.
    /// An older or repeated version changes nothing.
    pub fn take_in(self, told: A) {
        let Some(newer) = self.confirmed.try_with_untracked(|held| {
            held.as_ref()
                .is_none_or(|held| told.version() > held.version())
        }) else {
            return;
        };

        if newer {
            _ = self.confirmed.try_set(Some(told));
        }
        self.send_next();
    }

    /// Reads the whole aggregate again.
    /// This is used, for example, when a reported change cannot be applied to what is held.
    ///
    /// At most one reading is in progress at a time.
    /// If it is asked for again meanwhile, exactly one more reading follows, no matter how often it was asked for.
    pub fn read_again(self) {
        match self.reading_again.try_get_value() {
            Some(ReadingAgain::Not) => {}
            Some(_) => {
                _ = self.reading_again.try_set_value(ReadingAgain::OnceMore);
                return;
            }
            None => return,
        }
        let Some(read) = self.read.try_get_value() else {
            return;
        };
        self.reading_again.set_value(ReadingAgain::OnItsWay);

        task::spawn_local(async move {
            loop {
                match read().await {
                    Ok(read) => self.take_in_from_others(read),
                    Err(failure) => self.fail(failure),
                }
                let once_more = self
                    .reading_again
                    .try_update_value(|reading| {
                        let once_more = *reading == ReadingAgain::OnceMore;
                        *reading = match once_more {
                            true => ReadingAgain::OnItsWay,
                            false => ReadingAgain::Not,
                        };
                        once_more
                    })
                    .unwrap_or(false);
                if !once_more {
                    break;
                }
            }
        });
    }

    fn take_in_from_others(self, newer: A) {
        let held = self.confirmed.try_get_untracked().flatten();
        let noticed = self.noticing.try_get_value().flatten();
        if let (Some(held), Some(noticed)) = (held, noticed)
            && newer.version() > held.version()
        {
            let after = newer.clone();
            noticed(&held, &after, &mut || self.take_in(newer.clone()));
            return;
        }

        self.take_in(newer);
    }

    fn held_back(self) -> bool {
        let noticing = self
            .noticing
            .try_with_value(Option::is_some)
            .unwrap_or(false);
        let unanswered = self
            .pending
            .try_with_untracked(|pending| !pending.is_empty())
            .unwrap_or(false);
        if noticing && unanswered {
            _ = self.told_meanwhile.try_set_value(true);
        }

        noticing && unanswered
    }

    /// Handles a change reported by the server.
    ///
    /// An older or repeated version changes nothing.
    /// The next version is applied to what is held, using `taken_in`.
    /// In any other case, such as a skipped version or a change that cannot be understood, the aggregate is read again.
    pub fn heard<E: DeserializeOwned>(
        self,
        told: FrameDTO,
        taken_in: impl FnOnce(A, E) -> Option<A>,
    ) {
        let Some(Some(held)) = self.confirmed.try_get_untracked() else {
            return;
        };
        if told.version <= held.version() || self.held_back() {
            return;
        }
        match crate::working_copy::told::told_next(held, told, taken_in) {
            Some(next) => self.take_in_from_others(next),
            None => self.read_again(),
        }
    }

    /// Subscribes to the server's changes of the aggregate, starting when it is first confirmed.
    /// The subscription is on `topic`, for the name and id that `about` returns.
    /// Each change is handled like `heard` handles it.
    pub fn following<E: DeserializeOwned>(
        self,
        topic: &'static str,
        about: impl Fn(&A) -> (&'static str, String) + 'static,
        taken_in: impl Fn(A, E) -> Option<A> + Copy + 'static,
    ) {
        let following = StoredValue::new_local(None::<Subscription>);
        Effect::new(move || {
            let Some((named, id)) = self.confirmed.with(|held| held.as_ref().map(&about)) else {
                return;
            };
            if following.with_value(Option::is_some) {
                return;
            }
            following.set_value(Some(Subscription::start(
                topic,
                &[(named, id.as_str())],
                move |told| self.heard(told, taken_in),
                || {},
            )));
        });
    }

    fn send_next(self) {
        if self.sending.get_untracked() {
            return;
        }
        let Some(on) = self.confirmed.get_untracked() else {
            return;
        };
        let Some(intent) = self
            .pending
            .with_untracked(|pending| pending.first().cloned())
        else {
            return;
        };
        let (Some(send), Some(read)) = (self.send.try_get_value(), self.read.try_get_value())
        else {
            return;
        };
        self.sending.set(true);

        task::spawn_local(async move {
            let answered = self.sent(on, intent, send, read.clone()).await;
            let landed = self.taken_in_from(answered, read).await;
            self.answered(landed);
            _ = self.sending.try_set(false);
            if self.sending.try_get_untracked().is_some() {
                self.send_next();
                self.read_what_was_held_back();
            }
        });
    }

    /// Sends one intent, and where another change got in first, reads the aggregate again and
    /// sends it once more on what was read, a few times at most.
    async fn sent(
        self,
        mut on: A,
        intent: I,
        send: Sending<A, I>,
        read: Reading<A>,
    ) -> Result<A, ApiError> {
        let mut tries = 0;
        loop {
            intent.still_fits(&on)?;
            match send(on, intent.clone()).await {
                Err(ApiError::Outdated(subject)) => {
                    if tries + 1 >= TRIES_AGAINST_NEWER {
                        return Err(ApiError::Outdated(subject));
                    }

                    tries += 1;
                    let newer = read().await?;
                    self.take_in_quietly(newer.clone());
                    on = newer;
                }
                answered => return answered,
            }
        }
    }

    /// Takes in what an intent was answered with; where it was overtaken, the aggregate is read again.
    async fn taken_in_from(
        self,
        answered: Result<A, ApiError>,
        read: Reading<A>,
    ) -> Result<(), ApiError> {
        match answered {
            Ok(answer) => {
                self.take_in_quietly(answer);
                Ok(())
            }
            Err(ApiError::Overtaken) => {
                match read().await {
                    Ok(newer) => self.take_in_quietly(newer),
                    Err(failure) => self.fail(failure),
                }
                Err(ApiError::Overtaken)
            }
            Err(failure) => Err(failure),
        }
    }

    /// Drops the intent answered from the queue, and tells whoever waits on it how it landed;
    /// a refusal nobody waits on is reported.
    fn answered(self, landed: Result<(), ApiError>) {
        _ = self.pending.try_update(|pending| {
            if !pending.is_empty() {
                pending.remove(0);
            }
        });
        let landing = self
            .awaited
            .try_update_value(|awaited| (!awaited.is_empty()).then(|| awaited.remove(0)))
            .flatten()
            .flatten();
        match (&landing, landed) {
            (Some(Lander(landing)), landed) => landing.land(landed),
            (None, Err(failure)) => self.fail(failure),
            (None, Ok(())) => {}
        }
    }

    fn read_what_was_held_back(self) {
        let answered = self
            .pending
            .try_with_untracked(Vec::is_empty)
            .unwrap_or(false);
        if answered
            && self
                .told_meanwhile
                .try_update_value(std::mem::take)
                .unwrap_or(false)
        {
            self.read_again();
        }
    }

    fn take_in_quietly(self, told: A) {
        _ = self.confirmed.try_update(|held| {
            if held
                .as_ref()
                .is_none_or(|held| told.version() > held.version())
            {
                *held = Some(told);
            }
        });
    }

    fn fail(self, failure: ApiError) {
        if let Some(failed) = self.failed.try_get_value() {
            failed(failure);
        }
    }
}
