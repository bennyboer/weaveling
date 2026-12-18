use leptos::prelude::*;
use leptos_router::hooks;

use crate::act::{Act, Here};
use crate::http::ApiError;
use crate::ideas::followed::FollowedIdeas;
use crate::ideas::model::Idea;
use crate::outline::model::{Attachment, Outline, OutlineChange, Section, SectionId};
use crate::outline::service;
use crate::problem::Refused;
use crate::projects::model::ProjectId;
use crate::route;
use crate::scenes::followed as scenes_followed;
use crate::scenes::model;
use crate::scenes::model::SceneSummary;
use crate::scenes::service as scene_service;
use crate::working_copy;
use crate::working_copy::{Versioned, WorkingCopy};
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

#[derive(Clone, Debug, PartialEq)]
enum Intent {
    Add {
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: String,
    },
    Retitle {
        section: SectionId,
        title: String,
    },
    Urge {
        section: SectionId,
        urge: Urge,
    },
    Place {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    },
    Remove {
        section: SectionId,
    },
    Attach {
        attachment: Attachment,
        to: SectionId,
    },
    Detach {
        attachment: Attachment,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urge {
    Earlier,
    Later,
    Promote,
    Demote,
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
fn last_at_the_top(sections: &[Section]) -> Option<SectionId> {
    sections
        .iter()
        .rfind(|held| held.parent.is_none())
        .map(|held| held.id.clone())
}

/// The sections directly under `parent`, or at the top where there is none, in their order.
fn under(sections: Vec<Section>, parent: Option<&SectionId>) -> Vec<Section> {
    sections
        .into_iter()
        .filter(|section| section.parent.as_ref() == parent)
        .collect()
}

/// Whether a scene placed in the outline is missing from the scenes known.
fn any_scene_unknown(attached: &[Attachment], known: &[SceneSummary]) -> bool {
    attached.iter().any(|attached| match attached {
        Attachment::Scene(scene) => known.iter().all(|held| &held.id != scene),
        Attachment::Idea(_) => false,
    })
}

impl Versioned for Outline {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<Outline> for Intent {
    fn lay_over(&self, open: &mut Outline) {
        match self {
            Self::Retitle { section, title } => {
                if let Some(held) = open.sections.iter_mut().find(|held| &held.id == section) {
                    held.title = title.clone();
                }
            }
            Self::Detach { attachment } => {
                for section in &mut open.sections {
                    section.attachments.retain(|held| held != attachment);
                }
            }
            Self::Add { .. }
            | Self::Urge { .. }
            | Self::Place { .. }
            | Self::Remove { .. }
            | Self::Attach { .. } => {}
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        match (self, earlier) {
            (
                Self::Retitle { section, .. },
                Self::Retitle {
                    section: before, ..
                },
            ) if section == before => Some(self.clone()),
            _ => None,
        }
    }
}

impl Intent {
    async fn made_on(
        &self,
        on: &Outline,
        project: &ProjectId,
        added: RwSignal<Option<SectionId>>,
    ) -> Result<Outline, ApiError> {
        let Some(told) = self.sent(on, added).await? else {
            return service::open(project).await;
        };

        match on.fits(&told) {
            true => Ok(on.changed_by(told)),
            false => service::open(project).await,
        }
    }

    /// Sends the intent, and tells the change it made; none where the outline is to be read anew.
    async fn sent(
        &self,
        on: &Outline,
        added: RwSignal<Option<SectionId>>,
    ) -> Result<Option<OutlineChange>, ApiError> {
        let version = on.version;
        let told = match self {
            Self::Add {
                under,
                after,
                title,
            } => {
                let (section, told) =
                    service::add(&on.id, under.clone(), after.clone(), title, version).await?;
                _ = added.try_set(Some(section));
                told
            }
            Self::Retitle { section, title } => {
                service::retitle(&on.id, section, title, version).await?
            }
            Self::Urge { section, urge } => Self::urged(on, section, *urge).await?,
            Self::Place {
                section,
                under,
                after,
            } => service::place(&on.id, section, under.clone(), after.clone(), version).await?,
            Self::Remove { section } => service::remove(&on.id, section, version).await?,
            Self::Attach { attachment, to } => {
                let behind = on
                    .sections
                    .iter()
                    .find(|section| &section.id == to)
                    .and_then(|section| section.attachments.last().cloned());

                service::attach(&on.id, attachment, to, behind, version).await?
            }
            Self::Detach { attachment } => {
                service::detach(&on.id, attachment, version).await?;

                return Ok(None);
            }
        };

        Ok(Some(told))
    }

    async fn urged(
        on: &Outline,
        section: &SectionId,
        urge: Urge,
    ) -> Result<OutlineChange, ApiError> {
        match urge {
            Urge::Promote => service::promote(&on.id, section, on.version).await,
            Urge::Demote => service::demote(&on.id, section, on.version).await,
            shifted => {
                service::place(
                    &on.id,
                    section,
                    on.parent_of(section),
                    on.landing_for(section, shifted == Urge::Later),
                    on.version,
                )
                .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ideas::model::IdeaId;
    use crate::scenes::model::SceneId;

    fn a_section(id: &str, parent: Option<&str>) -> Section {
        Section {
            id: SectionId::from(id.to_owned()),
            parent: parent.map(|parent| SectionId::from(parent.to_owned())),
            title: id.to_owned(),
            attachments: Vec::new(),
        }
    }

    fn ids(sections: &[Section]) -> Vec<String> {
        sections
            .iter()
            .map(|section| section.id.to_string())
            .collect()
    }

    #[test]
    fn a_section_added_at_the_end_follows_the_last_one_at_the_top() {
        // given:
        let sections = vec![
            a_section("one", None),
            a_section("two", None),
            a_section("inside", Some("two")),
        ];

        // when:
        let last = crate::outline::project_outline::last_at_the_top(&sections);

        // then:
        assert_eq!(last, Some(SectionId::from("two".to_owned())));
    }

    #[test]
    fn a_section_added_to_an_empty_outline_follows_nothing() {
        // expect:
        assert_eq!(crate::outline::project_outline::last_at_the_top(&[]), None);
    }

    #[test]
    fn the_sections_under_a_parent_are_only_its_own_in_their_order() {
        // given:
        let sections = vec![
            a_section("one", None),
            a_section("first", Some("one")),
            a_section("deeper", Some("first")),
            a_section("second", Some("one")),
        ];
        let one = SectionId::from("one".to_owned());

        // when:
        let under = crate::outline::project_outline::under(sections, Some(&one));

        // then:
        assert_eq!(ids(&under), vec!["first", "second"]);
    }

    #[test]
    fn the_sections_without_a_parent_are_those_at_the_top() {
        // given:
        let sections = vec![
            a_section("one", None),
            a_section("inside", Some("one")),
            a_section("two", None),
        ];

        // when:
        let under = crate::outline::project_outline::under(sections, None);

        // then:
        assert_eq!(ids(&under), vec!["one", "two"]);
    }

    #[test]
    fn only_a_placed_scene_missing_from_those_known_is_unknown() {
        // given:
        let attached = vec![
            Attachment::Idea(IdeaId::from("idea_1".to_owned())),
            Attachment::Scene(SceneId::from("scene_1".to_owned())),
        ];

        // expect:
        assert!(crate::outline::project_outline::any_scene_unknown(
            &attached,
            &[]
        ));
        // and:
        assert!(!crate::outline::project_outline::any_scene_unknown(
            &attached[..1],
            &[]
        ));
    }
}
