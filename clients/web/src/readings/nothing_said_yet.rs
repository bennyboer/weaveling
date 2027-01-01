use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};

use crate::guests;
use crate::guests::model::GuestInvitation;
use crate::guests::service as guests_service;
use crate::members::roles::Roles;
use crate::readings::reading_copies::{ListedReadingCopy, ReadingCopyId};
use crate::speech;

/// What a copy's empty column says to an owner or an author, while nobody is invited to it and no guest joined:
/// that nobody reads it yet, that comments can be left for its readers before it is shared, and a way to share it,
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
                .child(speech::said("comments-nothing-yet"))
                .into_any(),
        }
    }

    fn nobody_reads_yet(self) -> impl IntoView {
        html::section().class("nobody-reads").child((
            html::h3().child(speech::said("comments-nobody-reads")),
            html::p().child(speech::said("comments-nobody-reads-comment-first")),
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
