use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::http::{ApiError, Particular, Refusal};
use crate::size;
use crate::speech;
use crate::speech::Speech;

/// What was refused last, as under a form or above a list: told when something fails,
/// shown until it is cleared, as when something is asked anew.
#[derive(Clone, Copy)]
pub struct Refused(RwSignal<Option<ApiError>>);

impl Default for Refused {
    fn default() -> Self {
        Self::new()
    }
}

impl Refused {
    pub fn new() -> Self {
        Self(RwSignal::new(None))
    }

    /// Tells what failed, in place of what failed before; a part already gone is left alone.
    pub fn tell(self, failure: ApiError) {
        _ = self.0.try_set(Some(failure));
    }

    /// Clears what failed, so nothing shows; nothing is told where nothing failed.
    pub fn clear(self) {
        if self.0.with_untracked(Option::is_some) {
            _ = self.0.try_set(None);
        }
    }

    /// Whether something failed and is not cleared yet.
    pub fn any(self) -> bool {
        self.0.with(Option::is_some)
    }

    /// Whether what failed is a refusal of that kind, for a part that says so in its own words.
    pub fn is(self, kind: &str) -> bool {
        self.0.with(|failed| {
            failed
                .as_ref()
                .is_some_and(|failed| crate::http::refused_as(failed, kind))
        })
    }

    /// What failed, for a part that answers some failures in its own way.
    pub fn failure(self) -> Option<ApiError> {
        self.0.get()
    }

    /// What failed, told as a problem while it is there.
    pub fn shown(self) -> impl IntoView {
        move || self.0.get().map(crate::problem::problem)
    }

    /// What failed, told as a problem that may be dismissed.
    pub fn shown_to_dismiss(self) -> impl IntoView {
        move || {
            self.0
                .get()
                .map(|failure| crate::problem::problem_to_dismiss(failure, move || self.clear()))
        }
    }
}

pub fn problem(failure: ApiError) -> impl IntoView {
    html::p()
        .class("problem")
        .role("alert")
        .child(told(failure))
}

pub fn problem_to_dismiss(
    failure: ApiError,
    dismiss: impl Fn() + Send + Sync + 'static,
) -> impl IntoView {
    html::p().class("problem").role("alert").child((
        told(failure),
        html::button()
            .r#type("button")
            .class("dismiss")
            .attr("aria-label", speech::said("problem-dismiss"))
            .on(ev::click, move |_| dismiss())
            .child("\u{00d7}"),
    ))
}

fn told(failure: ApiError) -> impl Fn() -> String + Send + Sync + 'static {
    let speech = expect_context::<Speech>();

    move || worded(&failure, speech)
}

/// Words a failure in the language spoken, for places that show it as plain text.
pub fn worded(failure: &ApiError, speech: Speech) -> String {
    match failure {
        ApiError::Rejected(refusal) => refused(refusal, speech),
        ApiError::NotFound(subject) => about("problem-not-found", subject, speech),
        ApiError::Outdated(subject) => about("problem-outdated", subject, speech),
        ApiError::Overtaken => speech.say("problem-overtaken"),
        ApiError::Offline => speech.say("problem-offline"),
        ApiError::Unexpected => speech.say("problem-unexpected"),
    }
}

fn about(message: &str, subject: &'static str, speech: Speech) -> String {
    let mut args = FluentArgs::new();
    args.set("subject", subject);

    speech.say_with_args(message, &args)
}

/// The particulars of a refusal that are sizes in bytes, so they are told as sizes.
const SIZES: [(&str, &[&str]); 1] = [(assets_contract::refused::LIMIT_REACHED, &["most", "used"])];

fn is_a_size(kind: Option<&str>, name: &str) -> bool {
    SIZES
        .iter()
        .any(|(refusal, sizes)| Some(*refusal) == kind && sizes.contains(&name))
}

fn refused(refusal: &Refusal, speech: Speech) -> String {
    let message = refusal
        .kind
        .as_ref()
        .map(|kind| format!("refused-{kind}"))
        .filter(|message| speech.knows(message));
    let Some(message) = message else {
        return refusal.detail.clone();
    };
    let mut args = FluentArgs::new();
    for (name, particular) in &refusal.particulars {
        match particular {
            Particular::Count(count) => {
                if is_a_size(refusal.kind.as_deref(), name) {
                    args.set(
                        name.clone(),
                        size::told(u64::try_from(*count).unwrap_or(0), speech.language()),
                    );
                    continue;
                }

                args.set(name.clone(), *count);
            }
            Particular::Text(text) => args.set(name.clone(), text.clone()),
            Particular::Texts(texts) => args.set(name.clone(), texts.join(", ")),
        }
    }

    speech.say_with_args(&message, &args)
}
