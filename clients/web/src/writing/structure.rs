use std::collections::HashSet;
use std::future::Future;

use leptos::prelude::*;
use leptos::task;

use crate::ideas::model::IdeaId;
use crate::outline::model::{Attachment, Outline, OutlineId, Section, SectionId};
use crate::outline::service;
use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy::{Landed, WorkingCopy};
use crate::writing::cursor_kept;
use crate::writing::in_the_trash::InTheTrash;
use crate::writing::rearranged;
use crate::writing::rearranged::Removed;
use crate::writing::saving::Saving;
use crate::writing::scene_copies::SceneCopies;
use crate::writing::shaping::{Intent, Naming, Spot};
use outline_contract::OutlineEventDTO;

/// The work's outline as the writing view holds it, and the changes made to it.
/// It shows no scene that lies in the trash, though the outline keeps its place.
/// Every question it answers is tracked, so a view that asks one is drawn again when the outline
/// changes. An act that only decides on the outline as it stands asks inside `untrack`.
#[derive(Clone, Copy)]
pub struct Structure {
    project: StoredValue<ProjectId>,
    working: WorkingCopy<Outline, Intent>,
    outline: Memo<Option<Outline>>,
    unanswered: Memo<bool>,
    added: StoredValue<Option<SectionId>>,
    naming: StoredValue<Option<Naming>, LocalStorage>,
    rearranged_by_others: RwSignal<Vec<SectionId>>,
    removed_by_others: RwSignal<Vec<Removed>>,
    overtaken: RwSignal<u64>,
    problems: Refused,
    in_the_trash: InTheTrash,
}

impl Structure {
    pub fn open(
        project: &ProjectId,
        problems: Refused,
        saving: Saving,
        scenes: SceneCopies,
    ) -> Self {
        let added = StoredValue::new(None::<SectionId>);
        let naming = StoredValue::new_local(None::<Naming>);
        let overtaken = RwSignal::new(0);
        let project = StoredValue::new(project.clone());
        let working = WorkingCopy::new(
            move |on: Outline, intent: Intent| {
                let project = project.get_value();

                async move { intent.made_on(&on, &project, (added, naming)).await }
            },
            move || {
                let project = project.get_value();

                async move { service::open(&project).await }
            },
            move |failure| crate::writing::structure::told_refused(failure, overtaken, problems),
        );
        let unanswered = Memo::new(move |_| working.unanswered());
        saving.while_unanswered(unanswered.into());
        let in_the_trash = InTheTrash::nothing_known(scenes);

        let structure = Self {
            project,
            working,
            outline: Memo::new(move |_| {
                working
                    .shown()
                    .filter(|_| in_the_trash.is_known())
                    .map(|work| in_the_trash.left_out_of(work))
            }),
            unanswered,
            added,
            naming,
            rearranged_by_others: RwSignal::new(Vec::new()),
            removed_by_others: RwSignal::new(Vec::new()),
            overtaken,
            problems,
            in_the_trash,
        };

        working.noticing_others(move |before, after, taking_in| {
            cursor_kept::keeping_the_cursor(taking_in);
            if !structure.is_unanswered() {
                structure.notice(before, after);
            }
        });
        working.read_again();
        working.following(
            "outlines",
            |outline: &Outline| ("outline", outline.id.to_string()),
            |held: Outline, event: OutlineEventDTO| held.taken_in(event),
        );

        structure
    }

    fn notice(self, before: &Outline, after: &Outline) {
        let moved = rearranged::rearranged(
            &rearranged::placements(before),
            &rearranged::placements(after),
        );
        if !moved.is_empty() {
            _ = self.rearranged_by_others.try_set(moved);
        }
        let gone = rearranged::removed(before, after);
        if !gone.is_empty() {
            _ = self.removed_by_others.try_set(gone);
        }
    }

    fn is_unanswered(self) -> bool {
        self.unanswered.try_get_untracked().unwrap_or(true)
    }

    /// Whether every change the author made to the work was answered by the server,
    /// so the work shows what the server holds. It is followed as changes go out and are answered.
    pub fn settled(self) -> bool {
        !self.unanswered.try_get().unwrap_or(true)
    }

    /// Reports the refusal of a change the author waited on, the same way as one nobody waited on.
    /// If another change got in first, a quiet note is shown; otherwise it is shown as a problem.
    pub fn refused(self, failure: ApiError) {
        crate::writing::structure::told_refused(failure, self.overtaken, self.problems);
    }

    pub fn project(self) -> ProjectId {
        self.project.get_value()
    }

    pub fn overtaken(self) -> u64 {
        self.overtaken.get()
    }

    pub fn removed_by_others(self) -> Vec<Removed> {
        self.removed_by_others.get()
    }

    pub fn rearranged_by_others(self) -> Vec<SectionId> {
        self.rearranged_by_others.get()
    }

    pub fn is_open(self) -> bool {
        self.outline.with(Option::is_some)
    }

    pub fn is_unshaped(self) -> bool {
        self.read(|work| work.sections.top().is_empty())
            .unwrap_or(false)
    }

    /// Each section with how deep it is nested, in reading order.
    pub fn sections(self) -> Vec<(usize, Section)> {
        self.read(|work| {
            work.sections
                .reading_order()
                .into_iter()
                .filter_map(|(depth, section)| {
                    work.sections
                        .placement_of(section)
                        .map(|placed| (depth, placed))
                })
                .collect()
        })
        .unwrap_or_default()
    }

    /// Each section shown in reading order, with how deep it is nested in what is shown:
    /// all of them, or the section shown and every section inside it, the section shown at nought.
    pub fn sections_shown(self, shown: Option<&SectionId>) -> Vec<(usize, Section)> {
        let Some(shown) = shown else {
            return self.sections();
        };
        let within: HashSet<SectionId> = self.sections_within(shown).into_iter().collect();
        let outside = self.depth_of(shown);

        self.sections()
            .into_iter()
            .filter(|(_, section)| within.contains(&section.section))
            .map(|(depth, section)| (depth - outside, section))
            .collect()
    }

    pub fn scenes_of(self, section: &SectionId) -> Vec<SceneId> {
        self.read(|work| work.scenes_of(section))
            .unwrap_or_default()
    }

    pub fn ideas_of(self, section: &SectionId) -> Vec<IdeaId> {
        self.read(|work| work.ideas_of(section)).unwrap_or_default()
    }

    pub fn section_holding(self, scene: &SceneId) -> Option<SectionId> {
        self.read(|work| {
            work.sections
                .section_holding(&Attachment::Scene(scene.clone()))
                .cloned()
        })
        .flatten()
    }

    pub fn has_children(self, section: &SectionId) -> bool {
        self.read(|work| !work.sections.children_of(section).is_empty())
            .unwrap_or(false)
    }

    pub fn top_level(self) -> Vec<SectionId> {
        self.read(|work| work.sections.top().to_vec())
            .unwrap_or_default()
    }

    pub fn first_section(self) -> Option<SectionId> {
        self.read(|work| work.sections.top().first().cloned())
            .flatten()
    }

    pub fn title_of(self, section: &SectionId) -> Option<String> {
        self.read(|work| work.sections.title_of(section).cloned())
            .flatten()
    }

    /// The section and every section inside it, in reading order.
    pub fn sections_within(self, section: &SectionId) -> Vec<SectionId> {
        self.read(|work| work.sections.within(section).into_iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The scenes of the section and of every section inside it, in reading order.
    pub fn scenes_within(self, section: &SectionId) -> Vec<SceneId> {
        self.read(|work| {
            work.sections
                .within(section)
                .into_iter()
                .flat_map(|within| work.scenes_of(within))
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn every_scene(self) -> Vec<SceneId> {
        self.read(|work| {
            work.sections
                .reading_order()
                .into_iter()
                .flat_map(|(_, section)| work.scenes_of(section))
                .collect()
        })
        .unwrap_or_default()
    }

    pub fn last_section(self) -> Option<SectionId> {
        self.read(|work| {
            work.sections
                .reading_order()
                .last()
                .map(|(_, section)| (*section).clone())
        })
        .flatten()
    }

    pub fn ends_in_a_scene(self) -> bool {
        self.last_section()
            .is_some_and(|last| !self.scenes_of(&last).is_empty())
    }

    pub fn parent_of(self, section: &SectionId) -> Option<SectionId> {
        self.read(|work| work.sections.parent_of(section).cloned())
            .flatten()
    }

    /// How many sections a section lies inside; nought for one not in the work.
    pub fn depth_of(self, section: &SectionId) -> usize {
        self.read(|work| work.sections.depth_of(section))
            .flatten()
            .unwrap_or(0)
    }

    /// The last section within a section, read in order: the section itself when nothing lies inside it.
    pub fn end_of_block(self, section: &SectionId) -> Option<SectionId> {
        self.read(|work| {
            work.sections
                .within(section)
                .last()
                .map(|end| (*end).clone())
        })
        .flatten()
    }

    pub fn id(self) -> Option<OutlineId> {
        self.read(|work| work.id.clone())
    }

    pub fn holds(self, scene: &SceneId) -> bool {
        self.read(|work| work.holds(&Attachment::Scene(scene.clone())))
            .unwrap_or(false)
    }

    pub fn can_nest(self, section: &SectionId) -> bool {
        self.read(|work| work.can_demote(section)).unwrap_or(false)
    }

    pub fn can_lift(self, section: &SectionId) -> bool {
        self.read(|work| work.can_promote(section)).unwrap_or(false)
    }

    pub fn is_pinned(self, idea: &IdeaId) -> bool {
        self.read(|work| work.holds(&Attachment::Idea(idea.clone())))
            .unwrap_or(false)
    }

    pub fn read<T>(self, reading: impl FnOnce(&Outline) -> T) -> Option<T> {
        self.outline.with(|outline| outline.as_ref().map(reading))
    }

    pub fn retitle(self, section: SectionId, title: String) {
        self.working.intend(Intent::Retitle { section, title });
    }

    /// Adds an untitled section.
    /// Returns the section once the server created it, or the reason it was refused.
    /// `named` is called with the section's id as soon as the server assigned it, before the section is shown.
    pub fn added(
        self,
        under: Option<SectionId>,
        after: Option<SectionId>,
        named: impl FnOnce(SectionId) + 'static,
    ) -> impl Future<Output = Result<SectionId, ApiError>> + 'static {
        _ = self.naming.try_set_value(Some(Box::new(named)));
        let landed = self.working.intended(Intent::AddSection { under, after });

        async move {
            landed.await?;
            self.added
                .try_update_value(Option::take)
                .flatten()
                .ok_or(ApiError::Unexpected)
        }
    }

    pub fn bring_back(self, scene: SceneId, to: SectionId, after: Option<SceneId>) {
        self.working.intend(Intent::Attach {
            attachment: Attachment::Scene(scene),
            to,
            spot: Spot::behind(after),
        });
    }

    pub fn brought_back(self, scene: SceneId, to: SectionId, after: Option<SceneId>) -> Landed {
        self.working.intended(Intent::Attach {
            attachment: Attachment::Scene(scene),
            to,
            spot: Spot::behind(after),
        })
    }

    pub fn bring_back_then(
        self,
        scene: SceneId,
        to: SectionId,
        after: Option<SceneId>,
        then: impl FnOnce() + 'static,
    ) {
        let landed = self.brought_back(scene, to, after);

        task::spawn_local(async move {
            match landed.await {
                Ok(()) => then(),
                Err(failure) => self.refused(failure),
            }
        });
    }

    pub fn nested(self, section: SectionId) -> Landed {
        self.working.intended(Intent::Nest { section })
    }

    pub fn lifted(self, section: SectionId) -> Landed {
        self.working.intended(Intent::Lift { section })
    }

    /// Puts a section, with everything inside it, under a section and after a sibling:
    /// at the top where there is no section, first where there is no sibling.
    pub fn placed(
        self,
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    ) -> Landed {
        self.working.intended(Intent::Place {
            section,
            under,
            after,
        })
    }

    pub fn pin(self, section: SectionId, ideas: Vec<IdeaId>) {
        for idea in ideas {
            self.working.intend(Intent::Attach {
                attachment: Attachment::Idea(idea),
                to: section.clone(),
                spot: Spot::Last,
            });
        }
    }

    pub fn unpin(self, idea: IdeaId) {
        self.working.intend(Intent::Detach {
            attachment: Attachment::Idea(idea),
        });
    }

    pub fn taken_out(self, scene: SceneId) -> Landed {
        self.working.intended(Intent::Detach {
            attachment: Attachment::Scene(scene),
        })
    }

    /// The project's scenes that lie in the trash, which the work leaves out.
    pub fn in_the_trash(self) -> InTheTrash {
        self.in_the_trash
    }

    pub fn removed(self, section: SectionId) -> Landed {
        self.working.intended(Intent::Remove { section })
    }

    pub fn restored(self, section: SectionId) -> Landed {
        self.working.intended(Intent::Restore { section })
    }
}

fn told_refused(failure: ApiError, overtaken: RwSignal<u64>, problems: Refused) {
    match failure {
        ApiError::Overtaken => _ = overtaken.try_update(|times| *times += 1),
        failure => problems.tell(failure),
    }
}
