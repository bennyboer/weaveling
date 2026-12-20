use std::sync::atomic::{AtomicUsize, Ordering};

use crate::shared::networking::problem::Refused;

/// How many ids were given out, so each is its own.
static GIVEN: AtomicUsize = AtomicUsize::new(0);

/// A new id no other element on the page has, beginning with what it is for,
/// for a part drawn more than once that names its own elements, as a field names its hint.
pub fn fresh_id(what: &str) -> String {
    format!("{what}-{}", GIVEN.fetch_add(1, Ordering::Relaxed))
}

/// A new id for a hint, which its field names in `aria-describedby`, so a screen reader reads the hint with the field.
pub fn hint_id() -> String {
    crate::shared::components::forms::fresh_id("hint")
}

/// What a field's `aria-invalid` says: `true` while a refusal of one of these kinds is told, as each names the field.
pub fn invalid_when(
    refused: Refused,
    kinds: &'static [&'static str],
) -> impl Fn() -> Option<&'static str> + Copy + Send + Sync + 'static {
    move || kinds.iter().any(|kind| refused.is(kind)).then_some("true")
}
