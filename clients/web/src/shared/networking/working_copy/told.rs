use serde::de::DeserializeOwned;

use crate::shared::networking::working_copy::Versioned;
use live_contract::FrameDTO;

/// Applies a reported change to what is held, if it is the very next version and can be understood.
/// Returns `None` if it cannot be applied, and the aggregate must then be read again.
pub fn told_next<A: Versioned, E: DeserializeOwned>(
    held: A,
    told: FrameDTO,
    taken_in: impl FnOnce(A, E) -> Option<A>,
) -> Option<A> {
    (told.version == held.version() + 1)
        .then(|| serde_json::from_value::<E>(told.event).ok())
        .flatten()
        .and_then(|event| taken_in(held, event))
}

/// What a change reported by the server does to one item of a list.
/// It is worked out from the item as currently held, if it is held at all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told<A> {
    Changed(A),
    Gone,
    Unchanged,
}

/// A change to one item of a list, as the server reported it, its event read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heard<K, E> {
    pub of: K,
    pub version: u64,
    pub at: Option<String>,
    pub event: E,
}

/// Works out what a reported change does to one item of a list.
/// A change to an item already held at that version or later leaves it unchanged.
/// A change to a held item that is not its very next version cannot be told about, nor can a change
/// about no item or one whose event cannot be read; the list must then be read again.
/// What the change does otherwise, to the item held or to none, is what `changed_by` says.
pub fn told_about<K: From<String>, A: Versioned, E: DeserializeOwned>(
    held: Option<&A>,
    told: FrameDTO,
    changed_by: impl FnOnce(Option<&A>, Heard<K, E>) -> Option<Told<A>>,
) -> Option<Told<A>> {
    let heard = Heard {
        of: K::from(told.of?),
        version: told.version,
        at: told.at,
        event: serde_json::from_value::<E>(told.event).ok()?,
    };
    if let Some(held) = held {
        if heard.version <= held.version() {
            return Some(Told::Unchanged);
        }
        if heard.version != held.version() + 1 {
            return None;
        }
    }

    changed_by(held, heard)
}
