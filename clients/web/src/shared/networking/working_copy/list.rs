use std::future::Future;
use std::rc::Rc;

use leptos::prelude::*;
use serde::de::DeserializeOwned;

use crate::shared::networking::asking;
use crate::shared::networking::asking::Asking;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::working_copy::{
    Answer, Failing, Heard, Intent, Landed, Told, Versioned, WorkingCopy,
};
use live_contract::FrameDTO;

/// What the list must contain after a reported change, before a new reading of the list is used.
/// It is either an item at that version or newer, or an item that is gone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Awaited<K> {
    Held { id: K, at_least: u64 },
    Gone(K),
}

impl<K: PartialEq> Awaited<K> {
    pub fn holds<A: Versioned>(&self, listed: &[(K, A)]) -> bool {
        match self {
            Self::Held { id, at_least } => listed
                .iter()
                .any(|(held, item)| held == id && item.version() >= *at_least),
            Self::Gone(id) => listed.iter().all(|(held, _)| held != id),
        }
    }
}

type SendingTo<K, A, I> = Rc<dyn Fn(K, A, I) -> Answer<A>>;
type ReadingOne<K, A> = Rc<dyn Fn(K) -> Answer<A>>;
type Copies<K, A, I> = Vec<(K, WorkingCopy<A, I>, Owner)>;

/// A list of aggregates, each kept in its own `WorkingCopy`.
/// Examples are the ideas of a project or the projects of an account.
///
/// Every item has its own version, its own intents and its own sending order.
/// So a change to one item never waits for a change to another.
/// The list itself is what was last read, and each item is shown with the author's intents laid over it.
pub struct WorkingCopies<
    K: Send + Sync + 'static,
    A: Send + Sync + 'static,
    I: Send + Sync + 'static,
> {
    copies: StoredValue<Copies<K, A, I>, LocalStorage>,
    listed: RwSignal<Vec<K>>,
    has_been_read: RwSignal<bool>,
    asking: Asking,
    owner: StoredValue<Owner, LocalStorage>,
    send: StoredValue<SendingTo<K, A, I>, LocalStorage>,
    read: StoredValue<ReadingOne<K, A>, LocalStorage>,
    failed: StoredValue<Failing, LocalStorage>,
}

impl<K: Send + Sync + 'static, A: Send + Sync + 'static, I: Send + Sync + 'static> Clone
    for WorkingCopies<K, A, I>
{
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Send + Sync + 'static, A: Send + Sync + 'static, I: Send + Sync + 'static> Copy
    for WorkingCopies<K, A, I>
{
}

impl<K, A, I> WorkingCopies<K, A, I>
where
    K: Clone + PartialEq + Send + Sync + 'static,
    A: Versioned,
    I: Intent<A>,
{
    /// `send` carries out one intent on the item it names, at the version it is given.
    /// `read` fetches one whole item.
    ///
    /// Like every signal, the list belongs to the reactive owner that is current when it is made.
    /// The working copies it keeps belong to that owner too.
    pub fn new<Sent, Read>(
        send: impl Fn(K, A, I) -> Sent + 'static,
        read: impl Fn(K) -> Read + 'static,
        failed: impl Fn(ApiError) + 'static,
    ) -> Self
    where
        Sent: Future<Output = Result<A, ApiError>> + 'static,
        Read: Future<Output = Result<A, ApiError>> + 'static,
    {
        let send: SendingTo<K, A, I> =
            Rc::new(move |about, on, intent| Box::pin(send(about, on, intent)));
        let read: ReadingOne<K, A> = Rc::new(move |about| Box::pin(read(about)));
        let failed: Failing = Rc::new(failed);

        Self {
            copies: StoredValue::new_local(Vec::new()),
            listed: RwSignal::new(Vec::new()),
            has_been_read: RwSignal::new(false),
            asking: Asking::new(),
            owner: StoredValue::new_local(Owner::current().unwrap_or_default()),
            send: StoredValue::new_local(send),
            read: StoredValue::new_local(read),
            failed: StoredValue::new_local(failed),
        }
    }

    /// Takes in the list as it was read.
    ///
    /// An item that is still listed takes in its newer version.
    /// A new item gets its own working copy.
    /// An item that is no longer listed is dropped, together with any intents it still had.
    pub fn take_in_all(self, listed: Vec<(K, A)>) {
        let keys: Vec<K> = listed.iter().map(|(about, _)| about.clone()).collect();
        let gone: Vec<Owner> = self
            .copies
            .try_update_value(|copies| {
                let mut gone = Vec::new();
                copies.retain(|(about, _, owner)| {
                    let kept = keys.contains(about);
                    if !kept {
                        gone.push(owner.clone());
                    }
                    kept
                });
                gone
            })
            .unwrap_or_default();
        for owner in gone {
            owner.cleanup();
        }
        for (about, told) in listed {
            self.copy_of(&about).take_in(told);
        }
        _ = self.listed.try_set(keys);
        _ = self.has_been_read.try_set(true);
    }

    /// Reads the whole list and takes it in like `take_in_all` does.
    /// Returns the error if the list could not be read.
    ///
    /// If the list is read again before the answer came, only the newest reading is taken in.
    /// If a reading does not yet contain what was `awaited`, it is repeated a few times first.
    /// This is because a catalog can lag a moment behind what the server reported.
    pub fn read_all<Read>(
        self,
        read: impl Fn() -> Read + 'static,
        awaited: Option<Awaited<K>>,
    ) -> impl Future<Output = Result<(), ApiError>> + 'static
    where
        Read: Future<Output = Result<Vec<(K, A)>, ApiError>> + 'static,
    {
        let asked = self.asking.next();

        async move {
            let answer = asking::until_it_holds(
                read,
                |answer: &Result<Vec<(K, A)>, ApiError>| match (answer, &awaited) {
                    (Ok(listed), Some(awaited)) => awaited.holds(listed),
                    _ => true,
                },
                asking::paused,
            )
            .await;
            if self.asking.is_latest(asked) {
                self.take_in_all(answer?);
            }

            Ok(())
        }
    }

    /// Takes in one item at a version reported by the server, like `take_in_all` would.
    /// A new item is added to the end of the list.
    pub fn take_in(self, about: K, told: A) {
        self.copy_of(&about).take_in(told);
        _ = self.listed.try_update(|listed| {
            if !listed.contains(&about) {
                listed.push(about);
            }
        });
    }

    /// Takes in a change to one item reported by the server: the item changed, dropped, or left as it is.
    /// What the change does to the item is what `changed_by` says, as `told_about` works it out.
    /// The changes to an item held are put back in the order of their versions first, as `InOrder` does.
    /// While the list was never read, or where the change cannot be told about, `read_again` is called instead.
    pub fn heard<E: DeserializeOwned>(
        self,
        told: FrameDTO,
        changed_by: impl Fn(Option<&A>, Heard<K, E>) -> Option<Told<A>> + Copy + 'static,
        read_again: impl Fn() + 'static,
    ) where
        K: From<String>,
    {
        if !untrack(|| self.is_read()) {
            return read_again();
        }
        let Some(about) = told.of.clone().map(K::from) else {
            return read_again();
        };
        let held = self
            .held(&about)
            .zip(self.confirmed_one(&about).map(|held| held.version()));
        let Some((copy, version)) = held else {
            if !self.told_about_one(&about, told, changed_by) {
                read_again();
            }
            return;
        };
        if told.version > version + 1 && serde_json::from_value::<E>(told.event.clone()).is_err() {
            return read_again();
        }

        let version_held = {
            let about = about.clone();
            move || self.confirmed_one(&about).map(|held| held.version())
        };
        let next = move |told: FrameDTO| self.told_about_one(&about, told, changed_by);
        copy.in_order().heard(told, version_held, next, read_again);
    }

    /// Takes in what a change does to one item, and tells whether it could be told about.
    fn told_about_one<E: DeserializeOwned>(
        self,
        about: &K,
        told: FrameDTO,
        changed_by: impl FnOnce(Option<&A>, Heard<K, E>) -> Option<Told<A>>,
    ) -> bool
    where
        K: From<String>,
    {
        let held = self.confirmed_one(about);
        match crate::shared::networking::working_copy::told::told_about(
            held.as_ref(),
            told,
            changed_by,
        ) {
            Some(Told::Changed(item)) => self.take_in(about.clone(), item),
            Some(Told::Gone) => self.forget(about),
            Some(Told::Unchanged) => {}
            None => return false,
        }

        true
    }

    /// Reads one whole item and takes it in, and keeps it from now on.
    ///
    /// If the item is dropped before the answer comes, it is not added back and a failure is not reported.
    /// Overlapping reads need no ordering, because the item only takes in newer versions.
    pub fn read_again(
        self,
        about: &K,
    ) -> impl Future<Output = Result<(), ApiError>> + use<K, A, I> {
        self.copy_of(about);
        let read = self.read.try_get_value();
        let about = about.clone();

        async move {
            let found = read.ok_or(ApiError::Unexpected)?(about.clone()).await;
            if self.held(&about).is_some() {
                self.take_in(about, found?);
            }

            Ok(())
        }
    }

    /// Reports a failure the same way as the refusal of an intent that nobody waits on.
    /// This is used, for example, when the list could not be read.
    pub fn fail(self, failure: ApiError) {
        if let Some(failed) = self.failed.try_get_value() {
            failed(failure);
        }
    }

    /// Drops one item, for example when it was deleted.
    pub fn forget(self, about: &K) {
        let gone = self
            .copies
            .try_update_value(|copies| {
                let at = copies.iter().position(|(held, _, _)| held == about)?;
                Some(copies.remove(at).2)
            })
            .flatten();
        if let Some(owner) = gone {
            owner.cleanup();
        }
        _ = self
            .listed
            .try_update(|listed| listed.retain(|held| held != about));
    }

    pub fn intend(self, about: &K, intent: I) {
        if let Some(copy) = self.held(about) {
            copy.intend(intent);
        }
    }

    /// Queues an intent like the item's own `intended` does.
    /// If the item is not held, the intent is refused at once.
    pub fn intended(self, about: &K, intent: I) -> Landed {
        match self.held(about) {
            Some(copy) => copy.intended(intent),
            None => Landed::refused(ApiError::Unexpected),
        }
    }

    /// Sends an intent that ends an item, such as a withdrawal, a dismissal or a trashing.
    /// Drops the item once the server accepted it, and returns whether it was accepted.
    ///
    /// It is ignored while the item is not listed or a change to it is still unanswered.
    /// So a second press never sends it twice.
    /// A refusal is reported like that of an intent nobody waits on, unless the item was dropped meanwhile.
    pub fn ending(self, about: &K, intent: I) -> impl Future<Output = bool> + use<K, A, I> {
        let landing = untrack(|| self.is_listed(about) && !self.unanswered_on(about))
            .then(|| self.intended(about, intent));
        let failed = self.failed.try_get_value();
        let about = about.clone();

        async move {
            let Some(landing) = landing else {
                return false;
            };
            match landing.await {
                Ok(()) => {
                    self.forget(&about);
                    true
                }
                Err(failure) => {
                    if let Some(failed) = failed.filter(|_| self.held(&about).is_some()) {
                        failed(failure);
                    }
                    false
                }
            }
        }
    }

    /// Every item listed, as the author sees it.
    pub fn shown(self) -> Vec<A> {
        self.listed
            .get()
            .iter()
            .filter_map(|about| self.held(about)?.shown())
            .collect()
    }

    pub fn shown_one(self, about: &K) -> Option<A> {
        self.listed.track();
        self.held(about)?.shown()
    }

    pub fn confirmed_one(self, about: &K) -> Option<A> {
        self.held(about)?.confirmed_untracked()
    }

    /// Whether the list has been read at least once.
    /// This tells a list that is still loading apart from an empty one.
    pub fn is_read(self) -> bool {
        self.has_been_read.try_get().unwrap_or(false)
    }

    pub fn unanswered_on(self, about: &K) -> bool {
        self.listed.track();
        self.held(about).is_some_and(|copy| copy.unanswered())
    }

    pub fn is_listed(self, about: &K) -> bool {
        self.listed.with(|listed| listed.contains(about))
    }

    fn held(self, about: &K) -> Option<WorkingCopy<A, I>> {
        self.copies
            .try_with_value(|copies| {
                copies
                    .iter()
                    .find(|(held, _, _)| held == about)
                    .map(|(_, copy, _)| *copy)
            })
            .flatten()
    }

    fn copy_of(self, about: &K) -> WorkingCopy<A, I> {
        if let Some(copy) = self.held(about) {
            return copy;
        }
        let (Some(send), Some(read), Some(failed), Some(owner)) = (
            self.send.try_get_value(),
            self.read.try_get_value(),
            self.failed.try_get_value(),
            self.owner.try_get_value(),
        ) else {
            return self.orphan();
        };
        let own = owner.child();
        let (sent_about, read_about) = (about.clone(), about.clone());
        let copy = own.with(|| {
            WorkingCopy::new(
                move |on, intent| send(sent_about.clone(), on, intent),
                move || read(read_about.clone()),
                move |failure| failed(failure),
            )
        });
        self.copies
            .update_value(|copies| copies.push((about.clone(), copy, own)));

        copy
    }

    fn orphan(self) -> WorkingCopy<A, I> {
        WorkingCopy::new(
            |_, _| async { Err(ApiError::Unexpected) },
            || async { Err(ApiError::Unexpected) },
            |_| {},
        )
    }
}
