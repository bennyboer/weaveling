use leptos::portal::Portal;
use leptos::prelude::*;
use leptos::{IntoView, html, view};
use leptos_router::NavigateOptions;
use leptos_router::hooks;
use readings_contract::SharedDTO;
use time::{OffsetDateTime, UtcOffset};

use crate::comments::column;
use crate::comments::column::Commenting;
use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{About, CommentBlock, ReadingCopyPlace, Visibility};
use crate::comments::service as comments;
use crate::projects::model::ProjectId;
use crate::readings::model::{Text, Work};
use crate::readings::reading_copies::ReadingCopyId;
use crate::readings::service;
use crate::readings::service::CopyToMake;
use crate::readings::sharing;
use crate::readings::sharing::{KeptFor, OpenFor};
use crate::readings::view;
use crate::shared::browser::moment;
use crate::shared::browser::route;
use crate::shared::components::dialog;
use crate::shared::components::drawer::Drawer;
use crate::shared::components::toasts::Toasts;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// How long a copy made for a comment is open for comments, and kept before it is deleted with it, as when sharing one.
const OPEN_FOR_DAYS: i64 = 30;
const KEPT_FOR_DAYS: i64 = 90;

/// Once a comment is begun on the live work, asks to make a reading copy of the whole work for it,
/// as comments are kept in a copy: the live work keeps changing.
pub fn asked(slug: String, commenting: Commenting, work: RwSignal<Option<Work>>) -> impl IntoView {
    let begun = commenting.begun_on_the_live_work();
    let slug = StoredValue::new(slug);

    move || {
        begun.get().map(|place| {
            let copy_for_feedback = untrack(|| {
                let new_copy = NewCopy::for_comments(slug.get_value(), place, work);

                CopyForFeedback::begun_at(new_copy, begun, work, commenting)
            });

            view! { <Portal>{copy_for_feedback.view()}</Portal> }
        })
    }
}

/// The dialog that makes a reading copy of the whole live work for a comment begun on it:
/// the copy's name, how long it is open and kept, who sees the comment, and the comment itself,
/// drafted in the copy once it is made.
#[derive(Clone, Copy)]
struct CopyForFeedback {
    new_copy: NewCopy,
    begun: RwSignal<Option<ReadingCopyPlace>>,
    work: RwSignal<Option<Work>>,
    commenting: Commenting,
    failed: Refused,
    making: Act<Vec<CommentBlock>>,
}

/// The copy to make, as it is named and timed in the dialog, and the comments begun that goes into it:
/// where it was begun, the text seen there, and who sees it.
#[derive(Clone, Copy)]
struct NewCopy {
    slug: StoredValue<String>,
    name: RwSignal<String>,
    open_until: Option<OffsetDateTime>,
    deleted_on: Option<OffsetDateTime>,
    place: StoredValue<ReadingCopyPlace>,
    seen: StoredValue<Option<Text>>,
    visibility: RwSignal<Visibility>,
}

impl NewCopy {
    /// A copy named for today, open and kept as long as one made for a comment is, for comments begun at a place.
    fn for_comments(slug: String, place: ReadingCopyPlace, work: RwSignal<Option<Work>>) -> Self {
        let now = OffsetDateTime::now_utc();
        let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let (open_until, deleted_on) = sharing::times(
            now,
            here,
            OpenFor::Days(OPEN_FOR_DAYS),
            KeptFor::Days(KEPT_FOR_DAYS),
        );
        let seen = match &place {
            ReadingCopyPlace::Passage { scene, .. } => {
                work.with_untracked(|held| held.as_ref().and_then(|held| held.text_of(scene)))
            }
            _ => None,
        };

        Self {
            slug: StoredValue::new(slug),
            name: RwSignal::new(speech::say_with(
                "share-name-default",
                &[("day", moment::human_day(now).into())],
            )),
            open_until,
            deleted_on,
            place: StoredValue::new(place),
            seen: StoredValue::new(seen),
            visibility: RwSignal::new(Visibility::Members),
        }
    }

    /// The copy as it stands now, with the comment written for it.
    fn asked(self, text: Vec<CommentBlock>) -> Asked {
        Asked {
            project: route::project_id(&self.slug.get_value()),
            name: self.name.get_untracked(),
            open_until: self.open_until,
            deleted_on: self.deleted_on,
            place: self.place.get_value(),
            seen: self.seen.get_value(),
            visibility: self.visibility.get_untracked(),
            text,
        }
    }
}

impl CopyForFeedback {
    fn begun_at(
        new_copy: NewCopy,
        begun: RwSignal<Option<ReadingCopyPlace>>,
        work: RwSignal<Option<Work>>,
        commenting: Commenting,
    ) -> Self {
        let failed = Refused::new();
        let navigate = hooks::use_navigate();
        let note = expect_context::<Toasts>();
        let making = Act::new(move |comment: Vec<CommentBlock>, here_still: Here| {
            let navigate = navigate.clone();
            let asked = new_copy.asked(comment);

            async move {
                match crate::readings::comment_on_live::drafted_in_a_new_copy(asked).await {
                    Ok((made, moved)) => {
                        if !here_still.still() {
                            return;
                        }
                        begun.set(None);
                        Drawer::as_last_left(view::COMMENTS_KEPT, true).open();
                        if moved {
                            note.tell(speech::say("comment-on-live-passage-changed"));
                        }
                        navigate(
                            &route::reading_copy(&new_copy.slug.get_value(), &made.to_string()),
                            NavigateOptions::default(),
                        );
                    }
                    Err(failure) => failed.tell(failure),
                }
            }
        });

        Self {
            new_copy,
            begun,
            work,
            commenting,
            failed,
            making,
        }
    }

    /// Closes the dialog, nothing made.
    fn close(self) {
        self.begun.set(None);
    }

    fn view(self) -> impl IntoView {
        let close = move || self.close();

        dialog::modal(
            Signal::derive(speech::said("comment-on-live")),
            "comment-on-live",
            close,
            (
                html::p().child(speech::said("comment-on-live-why")),
                html::div().class("about").child(
                    self.new_copy
                        .place
                        .with_value(|place| column::what_about(place, self.work)),
                ),
                self.name_field(),
                self.times(),
                html::p()
                    .class("hint")
                    .child(speech::said("comment-on-live-later")),
                self.failed.shown(),
                move || {
                    self.commenting.may_write_for_the_readers().get().then(|| {
                        crate::comments::seen_by::chosen(
                            self.new_copy.visibility,
                            Signal::stored(true),
                        )
                    })
                },
                composer::composer(Composing {
                    held: Vec::new(),
                    saved_as: "comment-on-live-make",
                    saving: Signal::derive(move || self.making.running()),
                    save: move |comment| self.making.start(comment),
                    cancel: close,
                    told_before_saving: (),
                }),
            ),
        )
    }

    fn name_field(self) -> impl IntoView {
        html::label().class("field").child((
            html::span()
                .class("label")
                .child(speech::said("comment-on-live-name")),
            html::input()
                .r#type("text")
                .prop("value", move || self.new_copy.name.get())
                .on(leptos::ev::input, move |typed| {
                    self.new_copy.name.set(event_target_value(&typed))
                }),
        ))
    }

    /// Until when the copy is open for comments, and when it is deleted.
    fn times(self) -> impl IntoView {
        html::div().class("times").child((
            html::div().class("time").child((
                html::b().child(speech::said("comment-on-live-open")),
                html::span().child(self.new_copy.open_until.map(|until| {
                    speech::say_with(
                        "comment-on-live-open-until",
                        &[("day", moment::human_day(until).into())],
                    )
                })),
            )),
            html::div().class("time").child((
                html::b().child(speech::said("comment-on-live-deleted")),
                html::span().child(self.new_copy.deleted_on.map(|on| {
                    speech::say_with(
                        "comment-on-live-deleted-on",
                        &[("day", moment::human_day(on).into())],
                    )
                })),
            )),
        ))
    }
}

/// A comment on the live work, as it stood when the copy for it was asked to be made:
/// the copy's project, name and times, and where the comments were begun, with the text seen there.
struct Asked {
    project: ProjectId,
    name: String,
    open_until: Option<OffsetDateTime>,
    deleted_on: Option<OffsetDateTime>,
    place: ReadingCopyPlace,
    seen: Option<Text>,
    visibility: Visibility,
    text: Vec<CommentBlock>,
}

/// Makes a copy of the whole live work and drafts the comments in it, once the copy lists it among your drafts;
/// answers the copy made, and whether the comments moved to its scene, as its passage changed.
async fn drafted_in_a_new_copy(asked: Asked) -> Result<(ReadingCopyId, bool), ApiError> {
    let made = service::make_copy(CopyToMake {
        project: asked.project,
        name: asked.name.trim().to_owned(),
        shared: SharedDTO::Work,
        open_until: asked.open_until,
        deleted_on: asked.deleted_on,
    })
    .await?;
    let frozen = service::reading_copy(&made.id)
        .await
        .map(|(_, frozen)| frozen)
        .ok();
    let (place, moved) = crate::readings::comment_on_live::kept_where(
        asked.place,
        asked.seen.as_ref(),
        frozen.as_ref(),
    );
    let about = About::ReadingCopy {
        reading_copy: made.id.clone(),
        place,
    };
    let drafted = comments::draft(&about, asked.visibility, &asked.text).await?;
    comments::until_listed_among_your_drafts(&made.id, &drafted.id).await;

    Ok((made.id, moved))
}

/// Where a comment on the live work is kept in the copy made for it: where it was begun,
/// unless the scene of a passage changed between its selecting and the copy freezing it, so its words may lie elsewhere;
/// then it is kept on the scene, and whether it moved is told, so the passage can be selected again.
fn kept_where(
    place: ReadingCopyPlace,
    seen: Option<&Text>,
    frozen: Option<&Work>,
) -> (ReadingCopyPlace, bool) {
    let ReadingCopyPlace::Passage { scene, .. } = &place else {
        return (place, false);
    };
    let unchanged = seen
        .zip(frozen.and_then(|frozen| frozen.text_of(scene)))
        .is_some_and(|(seen, frozen)| seen.says_as(&frozen));
    if unchanged {
        return (place, false);
    }
    let scene = scene.clone();

    (ReadingCopyPlace::Scene(scene), true)
}
