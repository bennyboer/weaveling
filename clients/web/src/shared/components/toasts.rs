use std::sync::Arc;
use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};

use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// How long an info toast stays once told, or once the pointer or the focus leaves it.
const TOLD_FOR: Duration = Duration::from_secs(8);
/// The most toasts shown at once.
const AT_MOST: usize = 2;

/// What a toast tells, which its icon shows and which decides whether it goes away by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Something that happened, told in passing. It goes away by itself after a while.
    Info,
    /// Something that needs looking at. It stays until it is looked at or dismissed.
    Urgent,
    /// A newer version of Weaveling that a reload brings. It stays until it is put off for later.
    Update,
}

/// What a toast or its button says, in the language read now.
pub type Said = Arc<dyn Fn() -> String + Send + Sync>;

/// A button of a toast that does what it tells of, beside the one that dismisses it.
#[derive(Clone)]
pub struct Answer {
    pub label: Said,
    pub chosen: Arc<dyn Fn() + Send + Sync>,
}

/// A toast that was raised, so that whoever raised it can take it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Raised(u64);

#[derive(Clone)]
struct Toast {
    raised: Raised,
    kind: Kind,
    saying: Said,
    answers: Vec<Answer>,
}

/// The toasts at the foot of the page, the newest last, at most two at once.
/// A new info toast takes the place of the one before it, and of the oldest toast once two are shown.
/// An info toast goes away on its own after a while, though not while the pointer rests on it
/// or the focus is in it, so it can be read to the end.
#[derive(Clone, Copy)]
pub struct Toasts {
    shown: RwSignal<Vec<Toast>>,
    raised: StoredValue<u64>,
    held: RwSignal<Option<Raised>>,
    waited: StoredValue<u64>,
}

impl Toasts {
    pub fn none() -> Self {
        Self {
            shown: RwSignal::new(Vec::new()),
            raised: StoredValue::new(0),
            held: RwSignal::new(None),
            waited: StoredValue::new(0),
        }
    }

    /// Tells something in passing, as an info toast.
    pub fn tell(self, saying: String) {
        self.tell_answerable(Arc::new(move || saying.clone()), Vec::new());
    }

    /// Tells something in passing that may still be acted on, as an info toast with its buttons,
    /// the last of them the one most likely chosen.
    pub fn tell_answerable(self, saying: Said, answers: Vec<Answer>) {
        let raised = self.raise(Kind::Info, saying, answers);
        self.fading(raised);
    }

    /// Shows a toast that stays until it is dismissed or taken back.
    pub fn raise(self, kind: Kind, saying: Said, answers: Vec<Answer>) -> Raised {
        self.raised.update_value(|raised| *raised += 1);
        let raised = Raised(self.raised.get_value());
        self.shown.update(|shown| {
            if kind == Kind::Info {
                shown.retain(|toast| toast.kind != Kind::Info);
            }
            shown.push(Toast {
                raised,
                kind,
                saying,
                answers,
            });
            while shown.len() > AT_MOST {
                let oldest = shown
                    .iter()
                    .position(|toast| toast.kind == Kind::Info)
                    .unwrap_or(0);
                shown.remove(oldest);
            }
        });

        raised
    }

    /// Takes a toast away, if it is still shown.
    pub fn take_back(self, raised: Raised) {
        _ = self
            .shown
            .try_update(|shown| shown.retain(|toast| toast.raised != raised));
    }

    fn hold(self, raised: Raised) {
        self.held.set(Some(raised));
    }

    fn let_go(self, raised: Raised) {
        self.held.set(None);
        self.fading(raised);
    }

    /// Lets an info toast go after a while, unless it is held then.
    /// Each time it is told or let go of, it waits anew, so only the last wait takes it away.
    fn fading(self, raised: Raised) {
        self.waited.update_value(|waited| *waited += 1);
        let waiting = self.waited.get_value();
        _ = set_timeout(
            move || {
                let last = self.waited.try_get_value() == Some(waiting);
                let held = self.held.try_get_untracked().flatten() == Some(raised);
                if last && !held {
                    self.take_back(raised);
                }
            },
            TOLD_FOR,
        );
    }
}

/// The toasts, drawn once at the foot of the page, told to screen readers as they appear.
pub fn toasts() -> impl IntoView {
    let toasts = expect_context::<Toasts>();

    crate::shared::components::status::status(html::div().class("toasts").child(view! {
        <For each=move || toasts.shown.get() key=|toast| toast.raised let:toast>
            {crate::shared::components::toasts::toast(toasts, toast)}
        </For>
    }))
}

fn toast(toasts: Toasts, toast: Toast) -> impl IntoView {
    let Toast {
        raised,
        kind,
        saying,
        answers,
    } = toast;
    let (class, icon) = match kind {
        Kind::Info => ("toast info", Icon::Info),
        Kind::Urgent => ("toast urgent", Icon::Flash),
        Kind::Update => ("toast update", Icon::Reload),
    };
    let fades = kind == Kind::Info;
    let hold = move || {
        if fades {
            toasts.hold(raised);
        }
    };
    let let_go = move || {
        if fades {
            toasts.let_go(raised);
        }
    };

    html::div()
        .class(class)
        .on(ev::pointerenter, move |_| hold())
        .on(ev::pointerleave, move |_| let_go())
        .on(ev::focusin, move |_| hold())
        .on(ev::focusout, move |_| let_go())
        .child((
            icons::mark(icon),
            html::span().class("saying").child(move || saying()),
            crate::shared::components::toasts::answers(toasts, raised, kind, answers),
        ))
}

/// The buttons of a toast: those that do what it tells of, if any, the last of them marked
/// as the one most likely chosen, and the one that puts it away.
/// An update is put off for later, by a button that says so; any other toast is dismissed.
fn answers(toasts: Toasts, raised: Raised, kind: Kind, answers: Vec<Answer>) -> impl IntoView {
    let later = kind == Kind::Update;
    let last = answers.len().saturating_sub(1);

    html::div().class("answers").child((
        later.then(|| {
            html::button()
                .r#type("button")
                .class("later")
                .on(ev::click, move |_| toasts.take_back(raised))
                .child(speech::said("toast-later"))
        }),
        answers
            .into_iter()
            .enumerate()
            .map(|(at, answer)| {
                html::button()
                    .r#type("button")
                    .class("answer")
                    .class(("primary", at == last))
                    .on(ev::click, move |_| {
                        toasts.take_back(raised);
                        (answer.chosen)();
                    })
                    .child(move || (answer.label)())
            })
            .collect::<Vec<_>>(),
        (!later).then(|| {
            html::button()
                .r#type("button")
                .class("dismiss")
                .attr("aria-label", speech::said("problem-dismiss"))
                .attr("title", speech::said("problem-dismiss"))
                .on(ev::click, move |_| toasts.take_back(raised))
                .child(icons::mark(Icon::Remove))
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sayings(toasts: Toasts) -> Vec<String> {
        toasts
            .shown
            .get_untracked()
            .iter()
            .map(|toast| (toast.saying)())
            .collect()
    }

    fn info(toasts: Toasts, saying: &str) -> Raised {
        let saying = saying.to_owned();
        toasts.raise(Kind::Info, Arc::new(move || saying.clone()), Vec::new())
    }

    fn urgent(toasts: Toasts, saying: &str) -> Raised {
        let saying = saying.to_owned();
        toasts.raise(Kind::Urgent, Arc::new(move || saying.clone()), Vec::new())
    }

    #[test]
    fn a_new_info_toast_takes_the_place_of_the_one_before() {
        // given: an info toast shown
        let owner = Owner::new();
        owner.set();
        let toasts = Toasts::none();
        info(toasts, "joined");

        // when: another is told
        info(toasts, "left");

        // then: only the new one shows
        assert_eq!(sayings(toasts), ["left"]);
    }

    #[test]
    fn an_urgent_toast_stays_under_a_new_info_toast_and_never_more_than_two_show() {
        // given: an urgent toast, and an info toast under it
        let owner = Owner::new();
        owner.set();
        let toasts = Toasts::none();
        urgent(toasts, "refused");
        info(toasts, "joined");

        // when: a second urgent toast is raised
        urgent(toasts, "refused again");

        // then: the info toast gives way, and both urgent ones show, the newest last
        assert_eq!(sayings(toasts), ["refused", "refused again"]);

        // when: a third is raised
        urgent(toasts, "refused a third time");

        // then: the oldest gives way
        assert_eq!(sayings(toasts), ["refused again", "refused a third time"]);
    }

    #[test]
    fn a_toast_taken_back_goes_and_the_others_stay() {
        // given: an urgent toast and an info toast
        let owner = Owner::new();
        owner.set();
        let toasts = Toasts::none();
        let refused = urgent(toasts, "refused");
        info(toasts, "joined");

        // when: the urgent one is taken back, and then again
        toasts.take_back(refused);
        toasts.take_back(refused);

        // then: the info toast still shows
        assert_eq!(sayings(toasts), ["joined"]);
    }
}
