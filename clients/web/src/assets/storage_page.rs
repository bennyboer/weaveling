use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, component, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::assets::model::{AssetId, Purpose, Upload, UploadsSorted, Usage, Use};
use crate::assets::service;
use crate::assets::uses as assets_uses;
use crate::projects::model::ProjectId;
use crate::shared::browser::moment;
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, PageFrame, Row};
use crate::shared::components::dialog;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::paged::Paged;
use crate::shared::networking::problem::Refused;
use crate::shared::size;
use crate::shell;
use crate::speech;
use crate::speech::Speech;

/// The width asked for the thumbnails, in pixels.
/// They are shown 64 pixels wide, so this stays sharp on screens with three times the pixel density.
const THUMBNAIL: u32 = 192;

/// The width asked for an upload shown bigger.
/// It is shown at most about 760 pixels wide, so this stays sharp on screens with twice the pixel density.
const VIEWED: u32 = 1_536;

/// The storage page of the signed-in account: what the account uses,
/// its uploads a page at a time in the order picked, the upload being deleted and the one viewed bigger.
/// Built once, it reads the first page of uploads and how much the account uses.
#[derive(Clone, Copy)]
struct StorageShelf {
    sorted: RwSignal<UploadsSorted>,
    uploads: Paged<Upload>,
    usage: RwSignal<Option<Usage>>,
    refused: Refused,
    deleting: RwSignal<Option<Upload>>,
    viewing: RwSignal<Option<Viewed>>,
    speech: Speech,
}

/// An upload shown bigger in a dialog: its id, the words that say whose it is,
/// the project it is in, if any, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Viewed {
    id: AssetId,
    whose: String,
    project: Option<ProjectId>,
    uses: Vec<Use>,
}

impl Viewed {
    fn of(upload: &Upload, speech: Speech) -> Self {
        Self {
            id: upload.id.clone(),
            whose: crate::assets::storage_page::whose(upload, speech),
            project: upload.project.clone(),
            uses: upload.uses.clone(),
        }
    }
}

impl StorageShelf {
    fn of_the_account() -> Self {
        let shelf = Self {
            sorted: RwSignal::new(UploadsSorted::Newest),
            uploads: Paged::new(),
            usage: RwSignal::new(None),
            refused: Refused::new(),
            deleting: RwSignal::new(None),
            viewing: RwSignal::new(None),
            speech: expect_context::<Speech>(),
        };
        shelf.load(None);
        shelf.measure();

        shelf
    }

    /// Loads a page of uploads.
    /// Without a cursor it replaces the list, with one it adds the next page to it.
    fn load(self, after: Option<String>) {
        let sorted = self.sorted.get_untracked();
        let refused = self.refused;
        self.uploads.load(
            after,
            move |failed| refused.tell(failed),
            move |after| async move { service::uploads(sorted, None, after.as_deref()).await },
        );
    }

    fn measure(self) {
        spawn_local(async move {
            match service::usage().await {
                Ok(usage) => self.usage.set(Some(usage)),
                Err(failed) => self.refused.tell(failed),
            }
        });
    }

    fn sort(self, sorted: UploadsSorted) {
        self.sorted.set(sorted);
        self.load(None);
    }

    fn gone(self, id: &AssetId) {
        self.uploads
            .listed
            .update(|shown| shown.retain(|upload| &upload.id != id));
        self.measure();
    }

    fn look_at(self, upload: Viewed) {
        self.viewing.set(Some(upload));
    }

    fn stop_looking(self) {
        self.viewing.set(None);
    }

    /// Asks whether to delete an upload.
    fn ask_to_delete(self, upload: Upload) {
        self.refused.clear();
        self.deleting.set(Some(upload));
    }

    fn stop_deleting(self) {
        self.refused.clear();
        self.deleting.set(None);
    }

    fn view(self) -> impl IntoView {
        let speech = self.speech;

        (
            move || {
                self.usage.get().map(|usage| {
                    blocks::usage_card(used(usage, speech), speech::said("storage-hint"))
                })
            },
            move || {
                self.deleting
                    .with(Option::is_none)
                    .then(|| self.refused.shown())
            },
            self.uploads_card(),
            move || self.deleting.get().map(|upload| self.deletion(upload)),
            move || self.viewing.get().map(|viewed| self.viewing(viewed)),
        )
    }

    fn uploads_card(self) -> impl IntoView {
        blocks::list_card(ListCard {
            style_class: "uploads",
            heading: speech::said("storage-media"),
            tools: self.sorting(),
            body: (
                move || {
                    self.uploads
                        .nothing()
                        .then(|| html::p().class("hint").child(speech::said("storage-none")))
                },
                blocks::rows(move || {
                    self.uploads
                        .listed
                        .get()
                        .into_iter()
                        .map(|upload| self.listed(upload))
                        .collect_view()
                }),
            ),
            foot: move || {
                self.uploads.next.get().map(|next| {
                    blocks::more(
                        "storage-more",
                        move || self.uploads.loading.get(),
                        move |_| self.load(Some(next.clone())),
                    )
                })
            },
        })
    }

    fn sorting(self) -> impl IntoView {
        html::label().class("sorting").child((
            html::span()
                .class("visually-hidden")
                .child(speech::said("storage-sort")),
            html::select()
                .on(ev::change, move |event| {
                    if let Some(sorted) = UploadsSorted::of(&event_target_value(&event)) {
                        self.sort(sorted);
                    }
                })
                .child((
                    html::option()
                        .value(UploadsSorted::Newest.named())
                        .selected(move || self.sorted.get() == UploadsSorted::Newest)
                        .child(speech::said("storage-sort-newest")),
                    html::option()
                        .value(UploadsSorted::Largest.named())
                        .selected(move || self.sorted.get() == UploadsSorted::Largest)
                        .child(speech::said("storage-sort-largest")),
                )),
        ))
    }

    fn listed(self, upload: Upload) -> impl IntoView {
        let speech = self.speech;
        let (id, deletable) = (upload.id.clone(), upload.deletable);
        let mark = crate::assets::storage_page::not_deletable_because(&upload.uses);
        let in_use = !upload.uses.is_empty();
        let upload = StoredValue::new(upload);
        let viewed = move || upload.with_value(|upload| Viewed::of(upload, speech));

        blocks::row(Row {
            leading: html::button()
                .r#type("button")
                .class("thumbnail-button")
                .attr("aria-label", move || speech.say("storage-view"))
                .on(ev::click, move |_| self.look_at(viewed()))
                .child(
                    html::img()
                        .class("thumbnail")
                        .src(service::content(id.as_str(), THUMBNAIL))
                        .alt("")
                        .attr("loading", "lazy"),
                ),
            name: move || {
                upload.with_value(|upload| crate::assets::storage_page::whose(upload, speech))
            },
            detail: move || {
                upload.with_value(|upload| crate::assets::storage_page::detail(upload, speech))
            },
            marks: (!deletable).then(|| match in_use {
                true => html::button()
                    .r#type("button")
                    .class("mark")
                    .attr("aria-haspopup", "dialog")
                    .on(ev::click, move |_| self.look_at(viewed()))
                    .child(speech::said(mark))
                    .into_any(),
                false => blocks::mark(speech::said(mark)).into_any(),
            }),
            actions: deletable.then(|| {
                html::button()
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| self.ask_to_delete(upload.get_value()))
                    .child(speech::said("storage-delete"))
            }),
        })
    }

    /// A dialog that shows an upload bigger, as large as the window allows, and what uses it.
    fn viewing(self, viewed: Viewed) -> impl IntoView {
        let close = move || self.stop_looking();
        let whose = viewed.whose;
        let used_in =
            crate::assets::storage_page::used_in(viewed.id.clone(), viewed.project, viewed.uses);

        dialog::modal(
            Signal::derive(move || whose.clone()),
            "viewing-upload",
            close,
            (
                html::img()
                    .class("viewed")
                    .src(service::content(viewed.id.as_str(), VIEWED))
                    .alt(""),
                used_in,
                html::div().class("dialog-actions").child(
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("storage-view-close")),
                ),
            ),
        )
    }

    fn deletion(self, upload: Upload) -> impl IntoView {
        let close = move || self.stop_deleting();
        let deleting = Act::new(move |id: AssetId, _: Here| async move {
            match service::delete(&id).await {
                Ok(()) => {
                    self.gone(&id);
                    self.deleting.set(None);
                }
                Err(failed) => self.refused.tell(failed),
            }
        });
        let id = StoredValue::new(upload.id);

        dialog::modal(
            Signal::derive(|| speech::say("storage-delete-heading")),
            "deleting-upload",
            close,
            (
                html::p().child(speech::said("storage-delete-hint")),
                self.refused.shown(),
                dialog::actions(
                    close,
                    html::button()
                        .r#type("button")
                        .class("danger")
                        .attr("aria-busy", move || deleting.busy())
                        .on(ev::click, move |_| deleting.start(id.get_value()))
                        .child(speech::said("storage-delete-confirm")),
                ),
            ),
        )
    }
}

#[component]
pub fn StoragePage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "storage",
            heading: speech::said("storage-heading"),
            lead: Some("storage-lead"),
            tabs: (),
            content: move || match session.state() {
                SignInState::SignedIn(_) => Some(StorageShelf::of_the_account().view()),
                _ => None,
            },
        }),
    )
}

pub(crate) fn used(usage: Usage, speech: Speech) -> impl IntoView {
    let told = move || {
        let used = size::worded(usage.used, speech.language());
        match usage.most {
            Some(most) => speech.say_with(
                "storage-used",
                &[
                    ("used", used.into()),
                    ("most", size::worded(most, speech.language()).into()),
                ],
            ),
            None => speech.say_with("storage-used-unbounded", &[("used", used.into())]),
        }
    };

    blocks::usage(told, usage.used, usage.most, move || {
        speech.say("storage-heading")
    })
}

/// Whose an upload is: the account's own, or in a project, named where its name is known.
fn whose(upload: &Upload, speech: Speech) -> String {
    match (&upload.project, &upload.project_name) {
        (None, _) => speech.say("storage-own"),
        (Some(_), Some(name)) => {
            speech.say_with("storage-in-project", &[("project", name.as_str().into())])
        }
        (Some(_), None) => speech.say("storage-in-a-project"),
    }
}

/// How big an upload is and when it was uploaded.
fn detail(upload: &Upload, speech: Speech) -> String {
    speech.say_with(
        "storage-detail",
        &[
            (
                "size",
                size::worded(upload.total_size, speech.language()).into(),
            ),
            ("when", moment::human_day(upload.uploaded_at).into()),
        ],
    )
}

/// The mark that says why an upload cannot be deleted.
/// An upload in use says what it is used for. Otherwise it is in a project the account may only read.
fn not_deletable_because(uses: &[Use]) -> &'static str {
    if uses
        .iter()
        .any(|used| used.purpose == Purpose::AccountPicture)
    {
        "storage-mark-picture"
    } else if !uses.is_empty() {
        "storage-mark-in-use"
    } else {
        "storage-mark-read-only"
    }
}

/// Lists what uses an upload, under a heading, each a link to where it is used.
fn used_in(id: AssetId, project: Option<ProjectId>, uses: Vec<Use>) -> impl IntoView {
    (!uses.is_empty()).then(|| {
        html::section().class("used-in").child((
            html::h3().child(speech::said("storage-used-in")),
            assets_uses::listed(id, project, uses, None),
        ))
    })
}

#[cfg(test)]
mod tests {
    use crate::assets::model::Holder;

    use super::*;
    use crate::accounts::model::AccountId;

    fn used_for(purpose: Purpose) -> Use {
        Use {
            purpose,
            by: Holder::Account(AccountId::from("account_ada".to_owned())),
        }
    }

    #[test]
    fn an_upload_that_cannot_be_deleted_says_why() {
        // expect: a picture says it is one
        assert_eq!(
            not_deletable_because(&[used_for(Purpose::Other), used_for(Purpose::AccountPicture)]),
            "storage-mark-picture"
        );
        // and: a use this client does not know says only that it is in use
        assert_eq!(
            not_deletable_because(&[used_for(Purpose::Other)]),
            "storage-mark-in-use"
        );
        // and: an upload used for nothing is in a project the account may only read
        assert_eq!(not_deletable_because(&[]), "storage-mark-read-only");
    }
}
