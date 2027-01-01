use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::comments::composer;
use crate::comments::composer::Composing;
use crate::comments::model::{About, CommentBlock, LiveWorkPlace, Visibility};
use crate::comments::service;
use crate::scenes::model::SceneId;
use crate::speech;

/// The comment being begun on the live work, one at a time, and how many were kept here,
/// so the lists showing the live work's comments ask for them again.
#[derive(Clone, Copy)]
pub struct LiveWorkComments {
    begun: RwSignal<Option<Begun>>,
    kept: RwSignal<u32>,
}

/// What a comment on the live work is begun on, and for a passage where its box hangs beside it,
/// as the style of the scene's row places it.
#[derive(Clone, Debug, PartialEq)]
struct Begun {
    place: LiveWorkPlace,
    placed: String,
}

impl LiveWorkComments {
    pub fn none() -> Self {
        Self {
            begun: RwSignal::new(None),
            kept: RwSignal::new(0),
        }
    }

    /// Begins a comment on a place in the live work, in place of one begun before.
    /// A passage's box hangs where `placed` puts it in the scene's row; a scene's or section's stands in the inspector.
    pub fn begin(self, place: LiveWorkPlace, placed: String) {
        self.begun.set(Some(Begun { place, placed }));
    }

    pub fn stop(self) {
        self.begun.set(None);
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
        let about = StoredValue::new(About::LiveWork(place.clone()));
        let keeping = Action::new_local(move |text: &Vec<CommentBlock>| {
            let (about, visibility, text) =
                (about.get_value(), visibility.get_untracked(), text.clone());
            refused.set(false);

            async move {
                match service::comment_on_the_live_work(&about, visibility, &text).await {
                    Ok(_) => {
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
