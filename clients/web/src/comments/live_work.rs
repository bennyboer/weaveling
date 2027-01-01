use std::sync::Arc;

use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{About, CommentBlock, CommentId, LiveWorkPlace, Visibility};
use crate::comments::service;
use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;
use crate::speech;

/// The comment being begun on the live work, one at a time, and how many were kept here,
/// so the lists showing the live work's comments ask for them again.
#[derive(Clone, Copy)]
pub struct LiveWorkComments {
    project: StoredValue<ProjectId>,
    begun: RwSignal<Option<Begun>>,
    kept: RwSignal<u32>,
    marking: StoredValue<Option<Marking>>,
}

/// Marks the passage a comment was kept on in its scene's text, or lets go of the passage where none was kept.
type Marking = Arc<dyn Fn(&SceneId, Option<&CommentId>) + Send + Sync>;

/// What a comment on the live work is begun on, and for a passage where its box hangs beside it,
/// as the style of the scene's row places it.
#[derive(Clone, Debug, PartialEq)]
struct Begun {
    place: LiveWorkPlace,
    placed: String,
}

impl LiveWorkComments {
    /// None begun yet on the project's live work.
    pub fn on(project: &ProjectId) -> Self {
        Self {
            project: StoredValue::new(project.clone()),
            begun: RwSignal::new(None),
            kept: RwSignal::new(0),
            marking: StoredValue::new(None),
        }
    }

    /// What marks a passage once its comment is kept, and lets go of it otherwise.
    pub fn marked_by(self, marking: impl Fn(&SceneId, Option<&CommentId>) + Send + Sync + 'static) {
        self.marking.set_value(Some(Arc::new(marking)));
    }

    /// Begins a comment on a place in the live work, in place of one begun before.
    /// A passage's box hangs where `placed` puts it in the scene's row; a scene's or section's stands in the inspector.
    pub fn begin(self, place: LiveWorkPlace, placed: String) {
        self.let_go_of_the_passage(None);
        self.begun.set(Some(Begun { place, placed }));
    }

    pub fn stop(self) {
        self.let_go_of_the_passage(None);
        self.begun.set(None);
    }

    /// Marks the passage begun on with the comment kept on it, or lets go of it where none was.
    fn let_go_of_the_passage(self, kept: Option<&CommentId>) {
        let scene = self.begun.with_untracked(|begun| match begun {
            Some(Begun {
                place: LiveWorkPlace::Passage { scene, .. },
                ..
            }) => Some(scene.clone()),
            _ => None,
        });
        if let (Some(scene), Some(marking)) = (scene, self.marking.get_value()) {
            marking(&scene, kept);
        }
    }

    /// How many comments were kept here, so a list can ask again as it changes.
    pub fn kept(self) -> u32 {
        self.kept.get()
    }

    /// Whether a comment is being begun on all of this scene or section.
    pub fn begun_on(self, whole: &LiveWorkPlace) -> bool {
        self.begun
            .with(|begun| begun.as_ref().is_some_and(|begun| begun.place == *whole))
    }

    /// The box of a comment begun on a passage in this scene, hanging beside it; nothing otherwise.
    pub fn beside_a_passage_in(self, scene: SceneId) -> impl IntoView {
        move || {
            let begun = self.begun.get()?;
            let on_it =
                matches!(&begun.place, LiveWorkPlace::Passage { scene: on, .. } if *on == scene);

            on_it.then(|| self.comment_box(begun.place, Some(begun.placed)))
        }
    }

    /// The box of a comment begun on all of this scene or section, in its inspector; nothing otherwise.
    pub fn in_the_inspector(self, whole: LiveWorkPlace) -> impl IntoView {
        move || {
            self.begun_on(&whole)
                .then(|| self.comment_box(whole.clone(), None))
        }
    }

    /// Where a comment on the live work is written: what it is on, the comment, who sees it,
    /// the members or only its writer, as the live work is shared with no guests, and what keeps it at once.
    fn comment_box(self, place: LiveWorkPlace, placed: Option<String>) -> impl IntoView {
        let visibility = RwSignal::new(Visibility::Members);
        let refused = RwSignal::new(false);
        let about = StoredValue::new(About::LiveWork {
            project: self.project.get_value(),
            place: place.clone(),
        });
        let keeping = Action::new_local(move |text: &Vec<CommentBlock>| {
            let (about, visibility, text) =
                (about.get_value(), visibility.get_untracked(), text.clone());
            refused.set(false);

            async move {
                match service::comment_on_the_live_work(&about, visibility, &text).await {
                    Ok(kept) => {
                        self.let_go_of_the_passage(Some(&kept.id));
                        self.kept.update(|kept| *kept += 1);
                        self.stop();
                    }
                    Err(_) => refused.set(true),
                }
            }
        });
        let quote = match &place {
            LiveWorkPlace::Passage { quote, .. } => Some(quote.clone()),
            LiveWorkPlace::Scene(_) | LiveWorkPlace::Section(_) => None,
        };

        html::section()
            .class("comment-box")
            .class(("beside", placed.is_some()))
            .class(("only-me", move || visibility.get() == Visibility::Private))
            .style(placed.unwrap_or_default())
            .attr("aria-label", speech::said("comments-new-comment"))
            .child((
                quote.map(|quote| {
                    html::p().class("quote").child(speech::say_with(
                        "comments-quote",
                        &[(
                            "quote",
                            crate::comments::piece_shown::shortened(&quote).into(),
                        )],
                    ))
                }),
                composer::composer(Composing {
                    held: Vec::new(),
                    saved_as: "comments-comment",
                    saving: keeping.pending().into(),
                    save: move |text| _ = keeping.dispatch(text),
                    cancel: move || self.stop(),
                    told_before_saving: (
                        crate::comments::seen_by::chosen(visibility, Signal::from(false)),
                        move || {
                            refused.get().then(|| {
                                html::p()
                                    .class("refused")
                                    .role("alert")
                                    .child(speech::said("comments-not-kept"))
                            })
                        },
                    ),
                }),
            ))
    }
}
