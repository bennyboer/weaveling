use leptos::prelude::*;
use leptos_router::hooks;

use crate::ideas::followed::FollowedIdeas;
use crate::ideas::model::Idea;
use crate::outline::intent::{Intent, Urge};
use crate::outline::model::{Attachment, Outline, Section, SectionId};
use crate::outline::service;
use crate::projects::model::ProjectId;
use crate::scenes::followed as scenes_followed;
use crate::scenes::model;
use crate::scenes::model::SceneSummary;
use crate::scenes::service as scene_service;
use crate::shared::browser::route;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy::WorkingCopy;
use outline_contract::OutlineEventDTO;

/// The outline of a project as its page holds it: the sections with what is placed in them,
/// and the scenes and ideas that wait to be placed.
/// Built once, it reads the outline, the scenes and the ideas and follows them live;
/// the views only read it and ask it to change the outline.
#[derive(Clone, Copy)]
pub struct ProjectOutline {
    failed: Refused,
    outline: Memo<Option<Outline>>,
    scenes: RwSignal<Option<Vec<SceneSummary>>>,
    ideas: FollowedIdeas,
    /// The section just added, until its title field took the focus.
    added: RwSignal<Option<SectionId>>,
    working: WorkingCopy<Outline, Intent>,
    writing: Act<SectionId>,
}

impl ProjectOutline {
    pub fn of(project: &ProjectId) -> Self {
        let failed = Refused::new();
        let added = RwSignal::new(None::<SectionId>);
        let working = Self::working_on(project, added, failed);
        let outline = Memo::new(move |_| working.shown());
        let scenes = RwSignal::new(None::<Vec<SceneSummary>>);
        working.read_again();
        let listing_scenes = Self::follow_scenes(project, scenes, failed);
        let ideas = FollowedIdeas::follow(project, move |failure| failed.tell(failure));
        let writing = Self::starting_scenes(project.clone(), scenes, working, failed);
        working.following(
            "outlines",
            |held| ("outline", held.id.to_string()),
            |held: Outline, event: OutlineEventDTO| held.taken_in(event),
        );
        Self::read_what_is_placed(working, scenes, ideas, listing_scenes);

        Self {
            failed,
            outline,
            scenes,
            ideas,
            added,
            working,
            writing,
        }
    }

    fn working_on(
        project: &ProjectId,
        added: RwSignal<Option<SectionId>>,
        failed: Refused,
    ) -> WorkingCopy<Outline, Intent> {
        let project = StoredValue::new(project.clone());

        WorkingCopy::new(
            move |on: Outline, intent: Intent| {
                let project = project.get_value();

                async move { intent.made_on(&on, &project, added).await }
            },
            move || {
                let project = project.get_value();

                async move { service::open(&project).await }
            },
            move |failure| failed.tell(failure),
        )
    }

    fn follow_scenes(
        project: &ProjectId,
        scenes: RwSignal<Option<Vec<SceneSummary>>>,
        failed: Refused,
    ) -> impl Fn() + Clone + 'static {
        let (scenes_followed, listing_scenes) = scenes_followed::follow(
            project,
            move |listed| _ = scenes.try_set(Some(listed.to_vec())),
            move |summary| {
                scenes.update(|held| {
                    if let Some(held) = held {
                        model::hold(held, summary.clone());
                    }
                })
            },
            move |failure| failed.tell(failure),
        );
        StoredValue::new_local(scenes_followed);

        listing_scenes
    }

    /// Starts a scene in a section, and opens it to be written once it is placed there.
    fn starting_scenes(
        project: ProjectId,
        scenes: RwSignal<Option<Vec<SceneSummary>>>,
        working: WorkingCopy<Outline, Intent>,
        failed: Refused,
    ) -> Act<SectionId> {
        let project = StoredValue::new(project);
        let opening = hooks::use_navigate();

        Act::new(move |to: SectionId, here: Here| {
            let project = project.get_value();
            let opening = opening.clone();

            async move {
                let started = match scene_service::create(&project).await {
                    Ok(started) => started,
                    Err(failure) => return failed.tell(failure),
                };

                scenes
                    .update(|held| model::hold(held.get_or_insert_default(), started.summarized()));
                let placed = working
                    .intended(Intent::Attach {
                        attachment: Attachment::Scene(started.id.clone()),
                        to,
                    })
                    .await;

                match placed {
                    Ok(()) => {
                        if here.still() {
                            opening(
                                &route::writing_at(&project.to_string(), &started.id),
                                Default::default(),
                            );
                        }
                    }
                    Err(failure) => failed.tell(failure),
                }
            }
        })
    }

    /// Reads the scenes or the ideas again when the outline holds one they do not know yet.
    fn read_what_is_placed(
        working: WorkingCopy<Outline, Intent>,
        scenes: RwSignal<Option<Vec<SceneSummary>>>,
        ideas: FollowedIdeas,
        listing_scenes: impl Fn() + 'static,
    ) {
        Effect::new(move || {
            let Some(attached) = working.confirmed().map(|held| {
                held.sections
                    .iter()
                    .flat_map(|section| section.attachments.clone())
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            let unknown_scene = untrack(|| {
                scenes.with(|known| {
                    known.as_ref().is_some_and(|known| {
                        crate::outline::project_outline::any_scene_unknown(&attached, known)
                    })
                })
            });
            let unknown_idea = untrack(|| {
                if !ideas.is_read() {
                    return None;
                }
                attached.iter().find_map(|attached| match attached {
                    Attachment::Idea(idea) => {
                        (!ideas.copies().is_listed(idea)).then(|| idea.clone())
                    }
                    _ => None,
                })
            });
            if unknown_scene {
                listing_scenes();
            }
            if let Some(idea) = unknown_idea {
                ideas.read_until_listed(&idea);
            }
        });
    }

    /// What failed last, as when reading the outline or changing it.
    pub fn failed(self) -> Refused {
        self.failed
    }

    pub fn ready(self) -> bool {
        self.outline.get().is_some()
    }

    /// Whether the outline is read and has no section yet.
    pub fn empty(self) -> bool {
        self.ready() && self.sections().is_empty()
    }

    pub fn sections(self) -> Vec<Section> {
        self.outline
            .get()
            .map(|open| open.sections)
            .unwrap_or_default()
    }

    /// The sections directly under `parent`, or at the top where there is none.
    pub fn sections_under(self, parent: Option<&SectionId>) -> Vec<Section> {
        crate::outline::project_outline::under(self.sections(), parent)
    }

    pub fn attachments_in(self, section: &SectionId) -> Vec<Attachment> {
        self.outline
            .with(|held| {
                held.as_ref().and_then(|held| {
                    held.sections
                        .iter()
                        .find(|known| &known.id == section)
                        .map(|known| known.attachments.clone())
                })
            })
            .unwrap_or_default()
    }

    pub fn title_of(self, section: &SectionId) -> String {
        self.outline
            .with(|held| {
                held.as_ref().and_then(|held| {
                    held.sections
                        .iter()
                        .find(|known| &known.id == section)
                        .map(|known| known.title.clone())
                })
            })
            .unwrap_or_default()
    }

    pub fn can(self, section: &SectionId, urge: Urge) -> bool {
        self.outline
            .with(|held| {
                held.as_ref().map(|held| match urge {
                    Urge::Earlier => held.can_move_earlier(section),
                    Urge::Later => held.can_move_later(section),
                    Urge::Promote => held.can_promote(section),
                    Urge::Demote => held.can_demote(section),
                })
            })
            .unwrap_or_default()
    }

    pub fn waiting_scenes(self) -> Vec<SceneSummary> {
        let Some(open) = self.outline.get() else {
            return Vec::new();
        };

        self.scenes
            .get()
            .unwrap_or_default()
            .into_iter()
            .filter(|scene| !open.holds(&Attachment::Scene(scene.id.clone())))
            .collect()
    }

    pub fn waiting_ideas(self) -> Vec<Idea> {
        let Some(open) = self.outline.get() else {
            return Vec::new();
        };

        self.ideas
            .copies()
            .shown()
            .into_iter()
            .filter(|idea| !open.holds(&Attachment::Idea(idea.id.clone())))
            .collect()
    }

    pub fn named(self, attachment: &Attachment) -> String {
        match attachment {
            Attachment::Scene(scene) => self
                .scenes
                .get()
                .unwrap_or_default()
                .into_iter()
                .find(|held| &held.id == scene)
                .map(|held| held.shown_as())
                .unwrap_or_default(),
            Attachment::Idea(idea) => self
                .ideas
                .copies()
                .shown_one(idea)
                .map(|held| held.shown_as())
                .unwrap_or_default(),
        }
    }

    pub fn just_added(self) -> Option<SectionId> {
        self.added.get()
    }

    pub fn settled_in(self) {
        self.added.set(None);
    }

    pub fn add(self, under: Option<SectionId>, after: Option<SectionId>, title: String) {
        self.working.intend(Intent::Add {
            under,
            after,
            title,
        });
    }

    /// Adds an untitled section at the end of the top level.
    pub fn add_at_the_end(self) {
        let last = crate::outline::project_outline::last_at_the_top(&self.sections());

        self.add(None, last, String::new());
    }

    /// Adds an untitled section right after `section`, beside it under the same parent.
    pub fn add_after(self, section: &SectionId) {
        let parent = self
            .sections()
            .iter()
            .find(|held| &held.id == section)
            .and_then(|held| held.parent.clone());

        self.add(parent, Some(section.clone()), String::new());
    }

    pub fn retitle(self, section: SectionId, title: String) {
        self.working.intend(Intent::Retitle { section, title });
    }

    pub fn place(self, section: SectionId, under: Option<SectionId>, after: Option<SectionId>) {
        self.working.intend(Intent::Place {
            section,
            under,
            after,
        });
    }

    pub fn landing_into(self, section: &SectionId) -> Option<SectionId> {
        self.outline
            .with(|held| held.as_ref().and_then(|held| held.last_child_of(section)))
    }

    pub fn landing_before(self, section: &SectionId) -> Option<SectionId> {
        self.outline
            .with(|held| held.as_ref().and_then(|held| held.before(section)))
    }

    pub fn parent_of(self, section: &SectionId) -> Option<SectionId> {
        self.outline
            .with(|held| held.as_ref().and_then(|held| held.parent_of(section)))
    }

    pub fn would_swallow(self, section: &SectionId, target: &SectionId) -> bool {
        self.outline
            .with(|held| {
                held.as_ref()
                    .map(|held| held.descends_from(target, section))
            })
            .unwrap_or_default()
    }

    pub fn urge(self, section: SectionId, urge: Urge) {
        self.working.intend(Intent::Urge { section, urge });
    }

    pub fn remove(self, section: SectionId) {
        self.working.intend(Intent::Remove { section });
    }

    pub fn attach(self, attachment: Attachment, to: SectionId) {
        self.working.intend(Intent::Attach { attachment, to });
    }

    pub fn detach(self, attachment: Attachment) {
        self.working.intend(Intent::Detach { attachment });
    }

    pub fn write_in(self, section: SectionId) {
        self.writing.start(section);
    }

    pub fn writing_in(self, section: &SectionId) -> Option<&'static str> {
        self.writing.busy_on(section)
    }
}

/// The last section at the top level, after which a new one is added at the end.
pub(super) fn last_at_the_top(sections: &[Section]) -> Option<SectionId> {
    sections
        .iter()
        .rfind(|held| held.parent.is_none())
        .map(|held| held.id.clone())
}

/// The sections directly under `parent`, or at the top where there is none, in their order.
pub(super) fn under(sections: Vec<Section>, parent: Option<&SectionId>) -> Vec<Section> {
    sections
        .into_iter()
        .filter(|section| section.parent.as_ref() == parent)
        .collect()
}

/// Whether a scene placed in the outline is missing from the scenes known.
pub(super) fn any_scene_unknown(attached: &[Attachment], known: &[SceneSummary]) -> bool {
    attached.iter().any(|attached| match attached {
        Attachment::Scene(scene) => known.iter().all(|held| &held.id != scene),
        Attachment::Idea(_) => false,
    })
}
