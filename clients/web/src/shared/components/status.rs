use leptos::prelude::*;
use leptos::{IntoView, html};

/// A region whose message screen readers tell as it appears.
/// The region is on the page before its message, as one drawn together with its message is often not heard,
/// and it takes no room of its own, so what it shows sits where it would sit without it.
pub fn status(shown: impl IntoView + 'static) -> impl IntoView {
    html::div().class("live-status").role("status").child(shown)
}
