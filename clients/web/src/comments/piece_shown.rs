use std::time::Duration;

use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use time::OffsetDateTime;

use crate::comments::model::{Comment, ReadingCopyPlace, Visibility};
use crate::readings::model::Work;
use crate::shared::browser::moment;
use crate::shared::components::dialog;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// Who sees a comment: every reader of its copy, the members of the project,
/// where it is a guest's own, the guest and the authors, or its writer alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SeenBy {
    TheReaders,
    TheMembers,
    YouAndTheAuthors,
    OnlyMe,
}

impl SeenBy {
    pub(crate) fn of(piece: &Comment) -> Self {
        match (piece.visibility, piece.by_a_guest && piece.by_you) {
            (Visibility::Readers, _) => Self::TheReaders,
            (Visibility::Private, _) => Self::OnlyMe,
            (Visibility::Members, true) => Self::YouAndTheAuthors,
            (Visibility::Members, false) => Self::TheMembers,
        }
    }

    pub(crate) fn said(self) -> &'static str {
        match self {
            Self::TheReaders => "comments-seen-by-readers",
            Self::TheMembers => "comments-seen-by-members",
            Self::YouAndTheAuthors => "comments-seen-by-you-and-the-authors",
            Self::OnlyMe => "comments-seen-by-only-me",
        }
    }

    /// What it is called in a class and in a picker's value.
    pub(crate) fn called(self) -> &'static str {
        match self {
            Self::TheReaders => "readers",
            Self::TheMembers => "members",
            Self::YouAndTheAuthors => "you-and-the-authors",
            Self::OnlyMe => "only-me",
        }
    }

    /// Who sees a comment, as it is called; nobody named where it is called nothing known.
    pub(crate) fn read(called: &str) -> Option<Self> {
        [
            Self::TheReaders,
            Self::TheMembers,
            Self::YouAndTheAuthors,
            Self::OnlyMe,
        ]
        .into_iter()
        .find(|seen| seen.called() == called)
    }
}

/// The badge naming who sees a comment, beside who wrote it or on a draft.
pub(crate) fn seen_mark(seen: SeenBy) -> impl IntoView {
    html::span()
        .class(format!("seen-mark {}", seen.called()))
        .attr("title", speech::said("comments-seen-by"))
        .child(speech::said(seen.said()))
}

/// Who wrote a comment, as the column names them: you, their name, or a member where it is not known.
/// Whoever wrote a piece, as comments name them; a piece erased names nobody, saying it was deleted.
pub(crate) fn writer_of(piece: &Comment) -> String {
    match piece.erased {
        true => speech::say("comments-erased-writer"),
        false => named(piece.by_you, piece.written_by.as_ref()),
    }
}

/// Whoever wrote something, as comments name them: you, their name, or a former member where it is not known any more.
pub(crate) fn named(by_you: bool, written_by: Option<&String>) -> String {
    match (written_by, by_you) {
        (_, true) => speech::say("comments-you"),
        (Some(name), false) => name.clone(),
        (None, false) => speech::say("comments-by-a-former-member"),
    }
}

/// How long a link copied says so, its icon a check.
const COPIED_FOR: Duration = Duration::from_secs(2);

/// What leads to a piece's own page: an icon opening it, where it is not open already,
/// and one copying its address to share it, a check for a moment once copied.
pub(crate) fn piece_links(page: String, opening: bool) -> impl IntoView + use<> {
    let copied = RwSignal::new(None::<bool>);
    let address = format!("{}{page}", window().location().origin().unwrap_or_default());

    html::span().class("piece-links").child((
        opening.then(|| {
            html::a()
                .class("piece-link")
                .href(page)
                .attr("aria-label", speech::said("comments-open-page"))
                .attr("title", speech::said("comments-open-page"))
                .child(icons::mark(Icon::OpenPage))
        }),
        html::button()
            .r#type("button")
            .class("piece-link")
            .class(("copied", move || copied.get() == Some(true)))
            .attr("aria-label", speech::said("comments-copy-link"))
            .attr("title", speech::said("comments-copy-link"))
            .on(ev::click, move |_| {
                let address = address.clone();
                leptos::task::spawn_local(async move {
                    let written = window().navigator().clipboard().write_text(&address);
                    copied.set(Some(
                        wasm_bindgen_futures::JsFuture::from(written).await.is_ok(),
                    ));
                    _ = set_timeout(move || _ = copied.try_set(None), COPIED_FOR);
                });
            })
            .child((
                move || match copied.get() {
                    Some(true) => icons::mark(Icon::Copied).into_any(),
                    _ => icons::mark(Icon::Link).into_any(),
                },
                html::span()
                    .class("visually-hidden")
                    .attr("aria-live", "polite")
                    .child(move || match copied.get() {
                        Some(true) => speech::say("copy-done"),
                        Some(false) => speech::say("copy-refused"),
                        None => String::new(),
                    }),
            )),
    ))
}

/// What is asked before a comment given is deleted: whether yours goes for good,
/// or, as an owner deletes someone else's, whether theirs does, naming them.
pub(crate) fn deleting_asked_of(piece: &Comment) -> String {
    match (piece.by_you, piece.erased) {
        (true, _) => speech::say("comments-delete-yours-asked"),
        (false, true) => speech::say("comments-delete-erased-asked"),
        (false, false) => speech::say_with(
            "comments-delete-theirs-asked",
            &[("who", writer_of(piece).into())],
        ),
    }
}

/// The way to delete comments given, by whoever wrote it or by an owner of the project: a small trash can.
/// It asks first, as once deleted it is gone for everyone.
pub(crate) fn deleting_given(
    asked: &str,
    labelled: &'static str,
    deleting: Action<(), ()>,
) -> impl IntoView + use<> {
    let asked = StoredValue::new(asked.to_owned());
    let asking = RwSignal::new(false);

    (
        html::button()
            .r#type("button")
            .class("delete-given")
            .attr("aria-label", speech::said(labelled))
            .attr("title", speech::said(labelled))
            .disabled(move || deleting.pending().get())
            .on(ev::click, move |_| asking.set(true))
            .child(icons::mark(Icon::Trash)),
        move || {
            asking.get().then(|| {
                view! { <Portal>{deleting_asked(asked.get_value(), deleting, asking)}</Portal> }
            })
        },
    )
}

/// The way to put a comment given into the project's trash, by whoever wrote it or by an owner of the project:
/// a small trash can. It asks nothing, as a toast tells it went and undoes it.
pub(crate) fn trashing_given(
    labelled: &'static str,
    deleting: Action<(), ()>,
) -> impl IntoView + use<> {
    html::button()
        .r#type("button")
        .class("delete-given")
        .attr("aria-label", speech::said(labelled))
        .attr("title", speech::said(labelled))
        .disabled(move || deleting.pending().get())
        .on(ev::click, move |_| _ = deleting.dispatch(()))
        .child(icons::mark(Icon::Trash))
}

/// Asks before comments given are deleted.
fn deleting_asked(
    asked: String,
    deleting: Action<(), ()>,
    asking: RwSignal<bool>,
) -> impl IntoView {
    let close = move || asking.set(false);

    dialog::modal(
        Signal::derive(move || asked.clone()),
        "delete-comments",
        close,
        (
            html::p().child(speech::said("comments-delete-theirs-fate")),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| close())
                    .child(speech::said("comments-delete-keep")),
                html::button()
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| {
                        close();
                        deleting.dispatch(());
                    })
                    .child(speech::said("comments-delete-for-good")),
            )),
        ),
    )
}

/// How long a piece marked done or not done stays where it is, so its check is seen drawn in, before it fades out,
/// and how long it takes to fade before it moves to where it is shown now.
pub(crate) const SETTLED_BEFORE_LEAVING: Duration = Duration::from_millis(650);
pub(crate) const LEAVING_FOR: Duration = Duration::from_millis(250);

/// Whether a comment given is done: a circle that marks it so, and back, for whoever may mark it,
/// and a quiet check for anyone else once it is.
/// Marked done just now, its check is drawn in and grows a little before it settles.
pub(crate) fn done_mark(
    done: bool,
    shown_done: RwSignal<bool>,
    marking_done: Action<bool, ()>,
    marking: Signal<bool>,
) -> impl IntoView {
    move || match marking.get() {
        true => html::button()
            .r#type("button")
            .class("done-toggle")
            .class(("drawing", move || shown_done.get() && !done))
            .attr("aria-pressed", move || shown_done.get().to_string())
            .attr("aria-label", speech::said("comments-mark-done"))
            .attr(
                "title",
                speech::said(if done {
                    "comments-mark-not-done-title"
                } else {
                    "comments-mark-done-title"
                }),
            )
            .attr("aria-busy", move || (shown_done.get() != done).to_string())
            .on(ev::click, move |_| {
                if shown_done.get_untracked() == done {
                    marking_done.dispatch(!done);
                }
            })
            .child(check())
            .into_any(),
        false => done
            .then(|| {
                html::span().class("done-mark").child((
                    check(),
                    html::span().child(speech::said("comments-marked-done")),
                ))
            })
            .into_any(),
    }
}

/// A check in a circle, its stroke drawn in by the stylesheet.
fn check() -> impl IntoView {
    view! {
        <svg class="check" viewBox="0 0 24 24" aria-hidden="true">
            <circle cx="12" cy="12" r="9" />
            <path d="m8 12.5 3 3 5-6" />
        </svg>
    }
}

/// Who gave a comment and when it was submitted, and whether it was edited since.
pub(crate) fn who(piece: &Comment) -> impl IntoView + use<> {
    crate::comments::piece_shown::who_wrote(Byline {
        writer: (!piece.erased).then(|| writer_of(piece)),
        marked: marked(piece),
        at: piece.submitted_at.unwrap_or(piece.written_at),
        edited: piece.edited,
        page: None,
    })
}

/// Who gave a comment and when, the time leading to the piece's own page, so it can be linked to.
pub(crate) fn who_leading_to(piece: &Comment, page: String) -> impl IntoView + use<> {
    crate::comments::piece_shown::who_wrote(Byline {
        writer: (!piece.erased).then(|| writer_of(piece)),
        marked: marked(piece),
        at: piece.submitted_at.unwrap_or(piece.written_at),
        edited: piece.edited,
        page: Some(page),
    })
}

/// How a writer is marked beside their name: as a guest, unless it is you, and who sees what they wrote,
/// where that is told.
#[derive(Clone, Copy, Default)]
pub(crate) struct Marked {
    pub a_guest: bool,
    pub seen: Option<SeenBy>,
}

fn marked(piece: &Comment) -> Marked {
    Marked {
        a_guest: piece.by_a_guest && !piece.by_you,
        seen: Some(SeenBy::of(piece)),
    }
}

/// Who wrote something and when, as it stands above what they wrote.
pub(crate) struct Byline {
    /// Whoever wrote it, by name; none where it was erased.
    pub writer: Option<String>,
    pub marked: Marked,
    pub at: OffsetDateTime,
    pub edited: bool,
    /// The page of its own the time leads to, where there is one.
    pub page: Option<String>,
}

/// Who wrote something, marked where they are a guest and with who sees it, and when, and whether it was edited since;
/// the time leads to a page of its own where there is one.
/// Something erased has no writer left: it says it was deleted, its initial left empty.
pub(crate) fn who_wrote(byline: Byline) -> impl IntoView + use<> {
    let Byline {
        writer,
        marked,
        at,
        edited,
        page,
    } = byline;
    let erased = writer.is_none();
    let initial = writer
        .as_deref()
        .and_then(|writer| writer.chars().next())
        .map(String::from)
        .unwrap_or_default();
    let writer = writer.unwrap_or_else(|| speech::say("comments-erased-writer"));
    let when = match page {
        Some(page) => html::a()
            .class("on-its-page")
            .href(page)
            .attr("title", speech::said("comments-on-its-page"))
            .child(moment::human_time(at))
            .into_any(),
        None => moment::human_time(at).into_any(),
    };

    html::div().class("who").class(("erased", erased)).child((
        html::span()
            .class("initial")
            .attr("aria-hidden", "true")
            .child(initial),
        html::b().child(writer),
        marked.a_guest.then(|| {
            html::span()
                .class("guest-mark")
                .child(speech::said("comments-guest"))
        }),
        marked.seen.map(seen_mark),
        html::small().child((
            when,
            edited.then(|| (" \u{b7} ", speech::said("comments-edited"))),
        )),
    ))
}

pub(crate) fn what_about(place: &ReadingCopyPlace, work: RwSignal<Option<Work>>) -> AnyView {
    match place {
        ReadingCopyPlace::Passage { quote, .. } => {
            let whole = quote.clone();
            let shortened = shortened(quote);

            html::span()
                .class("quote")
                .attr("title", move || {
                    speech::say_with("comments-quote", &[("quote", whole.as_str().into())])
                })
                .child(move || {
                    speech::say_with("comments-quote", &[("quote", shortened.as_str().into())])
                })
                .into_any()
        }
        ReadingCopyPlace::Section(section) => {
            let section = section.clone();
            let title = move || {
                work.with(|held| {
                    held.iter()
                        .flat_map(|held| &held.sections)
                        .find(|outlined| outlined.section == section)
                        .map(|outlined| outlined.title.clone())
                })
                .unwrap_or_default()
            };

            html::span()
                .class("on")
                .child(move || {
                    speech::say_with("comments-on-section", &[("section", title().into())])
                })
                .into_any()
        }
        ReadingCopyPlace::Scene(scene) => {
            let scene = scene.clone();
            let title = move || {
                work.with(|held| {
                    held.iter()
                        .flat_map(|held| &held.sections)
                        .find(|outlined| outlined.scenes.contains(&scene))
                        .map(|outlined| outlined.title.clone())
                })
                .unwrap_or_default()
            };

            html::span()
                .class("on")
                .child(move || {
                    speech::say_with("comments-on-scene", &[("section", title().into())])
                })
                .into_any()
        }
        ReadingCopyPlace::Whole => html::span()
            .class("on")
            .child(speech::said("comments-on-whole"))
            .into_any(),
    }
}

/// How long a quoted passage may be before it is shortened to its beginning and its end.
const QUOTED_WHOLE_UP_TO: usize = 160;
const QUOTED_FROM_ITS_START: usize = 100;
const QUOTED_FROM_ITS_END: usize = 40;

/// A passage as its comments quotes it: whole if it is short, else its beginning and its end with an ellipsis between,
/// each cut at a word, so it still says where it begins and where it ends.
pub(crate) fn shortened(quote: &str) -> String {
    let chars: Vec<char> = quote.chars().collect();
    if chars.len() <= QUOTED_WHOLE_UP_TO {
        return quote.to_owned();
    }
    let start: String = chars[..QUOTED_FROM_ITS_START].iter().collect();
    let end: String = chars[chars.len() - QUOTED_FROM_ITS_END..].iter().collect();
    let start = start
        .rsplit_once(char::is_whitespace)
        .map_or(start.as_str(), |(words, _)| words)
        .trim_end();
    let end = end
        .split_once(char::is_whitespace)
        .map_or(end.as_str(), |(_, words)| words)
        .trim_start();

    format!("{start} \u{2026} {end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_passage_is_quoted_whole() {
        // expect: a passage of a few words is quoted as it is
        assert_eq!(shortened("The boats came in"), "The boats came in");
    }

    #[test]
    fn a_long_passage_is_quoted_by_its_beginning_and_its_end_cut_at_words() {
        // given: a passage far longer than is quoted whole
        let passage = "word ".repeat(60) + "and the last words here.";

        // when: it is quoted
        let quoted = shortened(passage.trim());

        // then: it keeps its beginning and its end, whole words only, an ellipsis between
        assert!(quoted.starts_with("word word"), "{quoted}");
        assert!(quoted.ends_with("and the last words here."), "{quoted}");
        assert!(quoted.contains(" \u{2026} "), "{quoted}");
        assert!(
            !quoted.contains("wor \u{2026}") && !quoted.contains("\u{2026} ord"),
            "{quoted}"
        );
        assert!(quoted.chars().count() < 150, "{quoted}");
    }
}
