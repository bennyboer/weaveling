use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::NavigateOptions;
use leptos_router::hooks;
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::act::{Act, Here};
use crate::dialog;
use crate::guests;
use crate::guests::model::GuestInvitation;
use crate::guests::service as guests_service;
use crate::icons;
use crate::icons::Icon;
use crate::members::roles::Roles;
use crate::moment;
use crate::problem::Refused;
use crate::readings::left_off::Progress;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::readings::service;
use crate::readings::share_dialog;
use crate::readings::sharing;
use crate::readings::sharing::Extending;
use crate::readings::switcher;
use crate::route;
use crate::speech;

const MENU: &str = "copy-tools";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    Rename,
    Extend,
    Delete,
}

/// Sharing a copy by links, for an owner or an author: a button that opens the copy's links.
pub fn share_button(chosen: RwSignal<Option<ListedReadingCopy>>) -> impl IntoView {
    let sharing = RwSignal::new(false);
    let done = move || sharing.set(false);

    (
        html::button()
            .r#type("button")
            .class("share-copy")
            .on(ev::click, move |_| sharing.set(true))
            .child((
                icons::mark(Icon::Share),
                html::span().child(speech::said("links-open")),
            )),
        move || {
            sharing.get().then(|| {
                chosen
                    .get_untracked()
                    .map(|copy| guests::links::links_dialog(copy.id, copy.name, done))
            })
        },
    )
}

/// What a copy's menu needs to change the copy, where whoever reads it may: its project, the copy and the list it lies in.
#[derive(Clone, Copy)]
pub struct Changing {
    pub slug: StoredValue<String>,
    pub chosen: RwSignal<Option<ListedReadingCopy>>,
    pub copies: LocalResource<Vec<ListedReadingCopy>>,
}

impl Changing {
    /// The reading copy chosen, if it is known yet.
    fn reading_copy(self) -> Option<ReadingCopyId> {
        self.chosen
            .with_untracked(|held| held.as_ref().map(|copy| copy.id.clone()))
    }

    /// The copy as it now stands takes the place of the one held, and the list is read again.
    fn changed(self, reading_copy: ListedReadingCopy) {
        _ = self.chosen.try_set(Some(reading_copy));
        self.copies.refetch();
    }
}

/// The copy's menu, for every reader: marking it read, or not read again; and, for whoever made it or an owner,
/// renaming it, extending its times or deleting it.
pub fn copy_tools(progress: Progress, changing: Option<Changing>) -> impl IntoView {
    CopyTools::of(progress, changing).view()
}

/// The copy's menu, as `copy_tools` tells: whether it is open, and which of its dialogs is asked for.
#[derive(Clone, Copy)]
struct CopyTools {
    progress: Progress,
    changing: Option<Changing>,
    open: RwSignal<bool>,
    asking: RwSignal<Option<Asking>>,
    button: NodeRef<html::Button>,
    may_change: Memo<bool>,
}

impl CopyTools {
    fn of(progress: Progress, changing: Option<Changing>) -> Self {
        let chosen = changing.map(|changing| changing.chosen);

        Self {
            progress,
            changing,
            open: RwSignal::new(false),
            asking: RwSignal::new(None),
            button: NodeRef::new(),
            may_change: Memo::new(move |_| {
                chosen.is_some_and(|chosen| {
                    chosen.with(|held| held.as_ref().is_some_and(|copy| copy.may_change))
                })
            }),
        }
    }

    /// Closes the menu, and gives the focus back to its button.
    fn close(self) {
        self.open.set(false);
        if let Some(button) = self.button.get_untracked() {
            _ = button.focus();
        }
    }

    /// Closes the menu, and opens one of its dialogs.
    fn ask(self, what: Asking) {
        self.open.set(false);
        self.asking.set(Some(what));
    }

    /// Marks the copy read, or not read again where it was read to the end.
    fn turn_read(self) {
        self.open.set(false);
        self.progress.turn_read();
    }

    fn view(self) -> impl IntoView {
        let holder: NodeRef<html::Div> = NodeRef::new();
        switcher::closed_when_clicked_away(holder, self.open);

        html::div().class("copy-tools").node_ref(holder).child((
            html::button()
                .node_ref(self.button)
                .r#type("button")
                .class("tools-button")
                .attr("aria-label", speech::said("copy-tools"))
                .attr("title", speech::said("copy-tools"))
                .attr("aria-haspopup", "menu")
                .attr("aria-controls", MENU)
                .attr("aria-expanded", move || self.open.get().to_string())
                .on(ev::click, move |_| {
                    self.open.update(|shown| *shown = !*shown)
                })
                .child(icons::mark(Icon::More)),
            move || self.open.get().then(|| self.menu()),
            move || self.dialog(),
        ))
    }

    fn menu(self) -> impl IntoView {
        html::div()
            .id(MENU)
            .class("tools-menu")
            .role("menu")
            .on(ev::keydown, move |pressed| {
                if pressed.key() == "Escape" {
                    self.close();
                }
            })
            .child((
                html::button()
                    .r#type("button")
                    .role("menuitem")
                    .on(ev::click, move |_| self.turn_read())
                    .child(move || {
                        speech::say(if self.progress.read_to_the_end() {
                            "copy-mark-not-read"
                        } else {
                            "copy-mark-read"
                        })
                    }),
                move || self.may_change.get().then(|| self.changes()),
            ))
    }

    /// What whoever made the copy or an owner may change of it.
    fn changes(self) -> impl IntoView {
        (
            html::hr(),
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::click, move |_| self.ask(Asking::Rename))
                .child(speech::said("copy-rename")),
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::click, move |_| self.ask(Asking::Extend))
                .child(speech::said("copy-extend")),
            html::button()
                .r#type("button")
                .role("menuitem")
                .class("danger")
                .on(ev::click, move |_| self.ask(Asking::Delete))
                .child(speech::said("copy-delete")),
        )
    }

    /// The dialog asked for, if any.
    fn dialog(self) -> Option<AnyView> {
        let asked = self.asking.get()?;
        let changing = self.changing?;
        let asking = self.asking;

        Some(match asked {
            Asking::Rename => untrack(|| Renaming::of(changing, asking)).view().into_any(),
            Asking::Extend => untrack(|| Extension::of(changing, asking))
                .view()
                .into_any(),
            Asking::Delete => untrack(|| Deletion::of(changing, asking)).view().into_any(),
        })
    }
}

/// What a copy's empty column says to an owner or an author, while nobody is invited to it and no guest joined:
/// that nobody reads it yet, that remarks can be left for its readers before it is shared, and a way to share it,
/// as its menu has. Once anyone could read it, or for anyone else, only that nothing is said about it yet.
pub fn nothing_said_yet(
    slug: String,
    copy: ReadingCopyId,
    chosen: RwSignal<Option<ListedReadingCopy>>,
) -> impl IntoView {
    NothingSaidYet::on(slug, copy, chosen).view()
}

/// A copy's empty column, as `nothing_said_yet` tells: whether nobody reads the copy yet, and whether its links are open.
#[derive(Clone, Copy)]
struct NothingSaidYet {
    chosen: RwSignal<Option<ListedReadingCopy>>,
    /// Whether nobody reads the copy yet, as nobody is invited and no guest joined, told to whoever may share it.
    nobody_reads: LocalResource<bool>,
    sharing: RwSignal<bool>,
}

impl NothingSaidYet {
    fn on(
        slug: String,
        reading_copy: ReadingCopyId,
        chosen: RwSignal<Option<ListedReadingCopy>>,
    ) -> Self {
        let roles = expect_context::<Roles>();
        let reading_copy = StoredValue::new(reading_copy);

        Self {
            chosen,
            nobody_reads: LocalResource::new(move || {
                let reading_copy = reading_copy.get_value();
                let shares = roles.may_share_by_link(&slug);

                async move {
                    if !shares {
                        return false;
                    }
                    let invited = guests_service::invitations_to(&reading_copy)
                        .await
                        .map(|listed| listed.iter().any(GuestInvitation::stands));
                    let joined = guests_service::guests_on(&reading_copy)
                        .await
                        .map(|joined| !joined.is_empty());

                    matches!((invited, joined), (Ok(false), Ok(false)))
                }
            }),
            sharing: RwSignal::new(false),
        }
    }

    /// The links are closed: whether anyone reads the copy now is asked again.
    fn shared(self) {
        self.sharing.set(false);
        self.nobody_reads.refetch();
    }

    fn view(self) -> impl IntoView {
        move || match self.nobody_reads.get() {
            Some(true) => self.nobody_reads_yet().into_any(),
            _ => html::p()
                .class("nothing-yet")
                .child(speech::said("feedback-nothing-yet"))
                .into_any(),
        }
    }

    fn nobody_reads_yet(self) -> impl IntoView {
        html::section().class("nobody-reads").child((
            html::h3().child(speech::said("feedback-nobody-reads")),
            html::p().child(speech::said("feedback-nobody-reads-remarks")),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| self.sharing.set(true))
                .child(speech::said("links-open")),
            move || {
                self.sharing
                    .get()
                    .then(|| self.chosen.get_untracked().map(|copy| self.links(copy)))
            },
        ))
    }

    fn links(self, reading_copy: ListedReadingCopy) -> impl IntoView {
        let reading_copy = StoredValue::new(reading_copy);

        view! {
            <Portal>
                {move || {
                    reading_copy
                        .with_value(|reading_copy| {
                            guests::links::links_dialog(
                                reading_copy.id.clone(),
                                reading_copy.name.clone(),
                                move || self.shared(),
                            )
                        })
                }}
            </Portal>
        }
    }
}

/// The dialog a copy is renamed in.
#[derive(Clone, Copy)]
struct Renaming {
    asking: RwSignal<Option<Asking>>,
    name: RwSignal<String>,
    failed: Refused,
    renaming: Act,
}

impl Renaming {
    fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let name = RwSignal::new(
            changing
                .chosen
                .with_untracked(|held| held.as_ref().map(|copy| copy.name.clone()))
                .unwrap_or_default(),
        );
        let failed = Refused::new();

        Self {
            asking,
            name,
            failed,
            renaming: Act::new(move |(), here: Here| {
                let reading_copy = changing.reading_copy();
                let named = name.get_untracked();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::rename_copy(&reading_copy, named.trim()).await {
                        Ok(renamed) => {
                            if here.still() {
                                changing.changed(renamed);
                                asking.set(None);
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    fn unnamed(self) -> bool {
        self.name.with(|named| named.trim().is_empty())
    }

    fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-rename-title")),
            "copy-rename",
            close,
            (
                html::label().class("field").child((
                    html::span()
                        .class("label")
                        .child(speech::said("share-name")),
                    html::input()
                        .r#type("text")
                        .prop("value", move || self.name.get())
                        .on(ev::input, move |event| {
                            self.name.set(event_target_value(&event))
                        })
                        .on(ev::keydown, move |event| {
                            if event.key() == "Enter" && !self.unnamed() {
                                self.renaming.start(());
                            }
                        }),
                )),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("share-cancel")),
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || self.unnamed())
                        .attr("aria-busy", move || self.renaming.busy())
                        .on(ev::click, move |_| self.renaming.start(()))
                        .child(speech::said("copy-rename-confirm")),
                )),
            ),
        )
    }
}

/// The dialog a copy is deleted in, which leads back to the live work once it is gone.
#[derive(Clone, Copy)]
struct Deletion {
    asking: RwSignal<Option<Asking>>,
    named: StoredValue<String>,
    failed: Refused,
    deleting: Act,
}

impl Deletion {
    fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let failed = Refused::new();
        let navigate = hooks::use_navigate();
        let named = changing
            .chosen
            .with_untracked(|held| held.as_ref().map(|copy| copy.name.clone()))
            .unwrap_or_default();

        Self {
            asking,
            named: StoredValue::new(named),
            failed,
            deleting: Act::new(move |(), here: Here| {
                let reading_copy = changing.reading_copy();
                let navigate = navigate.clone();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::delete_copy(&reading_copy).await {
                        Ok(()) => {
                            if here.still() {
                                asking.set(None);
                                navigate(
                                    &route::reading(&changing.slug.get_value()),
                                    NavigateOptions::default(),
                                );
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-delete-title")),
            "copy-delete",
            close,
            (
                html::p().child(
                    self.named
                        .with_value(|named| speech::say_about("copy-delete-told", "name", named)),
                ),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("share-cancel")),
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || self.deleting.busy())
                        .on(ev::click, move |_| self.deleting.start(()))
                        .child(speech::said("copy-delete-confirm")),
                )),
            ),
        )
    }
}

/// The dialog a copy's times are moved later in: until when it is open, and when it is deleted.
#[derive(Clone, Copy)]
struct Extension {
    asking: RwSignal<Option<Asking>>,
    now: OffsetDateTime,
    here: UtcOffset,
    /// Until when the copy is open and when it is deleted, as they stand.
    stands: (Option<OffsetDateTime>, Option<OffsetDateTime>),
    open: RwSignal<Extending>,
    kept: RwSignal<Extending>,
    /// Until when the copy is open and when it is deleted, once moved as chosen.
    moved: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
    failed: Refused,
    extending: Act,
}

impl Extension {
    fn of(changing: Changing, asking: RwSignal<Option<Asking>>) -> Self {
        let now = OffsetDateTime::now_utc();
        let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let stands = changing
            .chosen
            .with_untracked(|held| held.as_ref().map(|copy| (copy.open_until, copy.deleted_on)))
            .unwrap_or((None, None));
        let open = RwSignal::new(Extending::AsItIs);
        let kept = RwSignal::new(Extending::AsItIs);
        let moved =
            Memo::new(move |_| sharing::extended(now, here, stands, open.get(), kept.get()));
        let failed = Refused::new();

        Self {
            asking,
            now,
            here,
            stands,
            open,
            kept,
            moved,
            failed,
            extending: Act::new(move |(), here_still: Here| {
                let reading_copy = changing.reading_copy();
                let (open_until, deleted_on) = moved.get_untracked();

                async move {
                    let Some(reading_copy) = reading_copy else {
                        return;
                    };
                    match service::extend_copy(&reading_copy, open_until, deleted_on).await {
                        Ok(extended) => {
                            if here_still.still() {
                                changing.changed(extended);
                                asking.set(None);
                            }
                        }
                        Err(failure) => failed.tell(failure),
                    }
                }
            }),
        }
    }

    /// A day some days after a time as it stands, or after today where it has passed, where the reader is.
    fn later_day(self, stands: Option<OffsetDateTime>, days: i64) -> Date {
        stands
            .map_or(self.now, |stands| stands.max(self.now))
            .to_offset(self.here)
            .date()
            + Duration::days(days)
    }

    fn view(self) -> impl IntoView {
        let close = move || self.asking.set(None);

        dialog::modal(
            Signal::derive(speech::said("copy-extend-title")),
            "copy-extend share-copy",
            close,
            (
                self.open_field(),
                self.kept_field(),
                self.failed.shown(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("share-cancel")),
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || self.moved.get() == self.stands)
                        .attr("aria-busy", move || self.extending.busy())
                        .on(ev::click, move |_| self.extending.start(()))
                        .child(speech::said("copy-extend-confirm")),
                )),
            ),
        )
    }

    /// Until when the copy is open; where it is open to no end, nothing to choose.
    fn open_field(self) -> impl IntoView {
        let open = self.open;

        html::div().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("share-open")),
            self.stands.0.map(|_| {
                share_dialog::chosen_among(
                    "share-open",
                    open,
                    vec![
                        ("extend-as-is", Extending::AsItIs),
                        ("extend-7", Extending::Days(7)),
                        ("extend-30", Extending::Days(30)),
                        ("share-open-no-end", Extending::NoEnd),
                        (
                            "share-open-until",
                            Extending::Until(self.later_day(self.stands.0, 30)),
                        ),
                    ],
                    same_choice,
                )
            }),
            crate::readings::copy_tools::day_chosen("share-open-on", open),
            html::p()
                .class("hint")
                .child(move || match self.moved.get().0 {
                    Some(until) => share_dialog::said_with(
                        "share-open-hint",
                        &[("day", moment::human_day(until))],
                    ),
                    None => speech::say("share-open-hint-no-end"),
                }),
        ))
    }

    /// When the copy is deleted; where it is kept for ever, nothing to choose.
    fn kept_field(self) -> impl IntoView {
        let kept = self.kept;

        html::div().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("share-kept")),
            self.stands.1.map(|_| {
                share_dialog::chosen_among(
                    "share-kept",
                    kept,
                    vec![
                        ("extend-as-is", Extending::AsItIs),
                        ("extend-90", Extending::Days(90)),
                        ("extend-365", Extending::Days(365)),
                        ("share-kept-ever", Extending::NoEnd),
                        (
                            "share-kept-until",
                            Extending::Until(self.later_day(self.stands.1, 90)),
                        ),
                    ],
                    same_choice,
                )
            }),
            crate::readings::copy_tools::day_chosen("share-kept-on", kept),
            html::p()
                .class("hint")
                .child(move || match self.moved.get().1 {
                    Some(on) => share_dialog::said_with(
                        "share-kept-hint",
                        &[("day", moment::human_day(on))],
                    ),
                    None => speech::say("share-kept-hint-ever"),
                }),
        ))
    }
}

/// The field a day of one's own is chosen in, shown while such a day is chosen.
fn day_chosen(label: &'static str, extending: RwSignal<Extending>) -> impl IntoView {
    share_dialog::date_field(
        label,
        move || match extending.get() {
            Extending::Until(day) => Some(day),
            _ => None,
        },
        move |day| extending.set(Extending::Until(day)),
    )
}

/// Whether a choice is the one shown pressed.
/// A day of one's own counts as one choice, whichever day it is.
fn same_choice(chosen: Extending, option: Extending) -> bool {
    match (chosen, option) {
        (Extending::Until(_), Extending::Until(_)) => true,
        (chosen, option) => chosen == option,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn a_day_of_one_own_is_one_choice_whichever_day_it_is() {
        // given: a day chosen, and the choice of a day offered with another
        let chosen = Extending::Until(date!(2027 - 03 - 01));
        let offered = Extending::Until(date!(2027 - 04 - 01));

        // when: it is asked whether the offer is the one chosen
        let same = same_choice(chosen, offered);

        // then: it is
        assert!(same);
        // and: other choices are the same only when they are equal
        assert!(same_choice(Extending::Days(7), Extending::Days(7)));
        assert!(!same_choice(Extending::Days(7), Extending::Days(30)));
        assert!(!same_choice(Extending::AsItIs, offered));
    }
}
