use leptos::prelude::*;
use readings_contract::SharedDTO;
use time::{OffsetDateTime, UtcOffset};

use crate::readings::model::OutlinedSection;
use crate::readings::sharing;
use crate::readings::sharing::{ChosenAtFirst, KeptFor, OpenFor};
use crate::scenes::model::SceneId;
use crate::shared::browser::moment;
use crate::speech;

/// How many days a copy is open for, as it is chosen at first.
pub(crate) const OPEN_BY_DEFAULT: i64 = 30;
/// How many days a copy is kept for, as it is chosen at first.
pub(crate) const KEPT_BY_DEFAULT: i64 = 90;

/// What of the work is shared: the whole work, a run of sections, or a run of scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum What {
    Book,
    Sections,
    Scenes,
}

/// Whether a copy cannot be made as chosen: it has no name, or no sections or scenes are ticked where those are shared.
fn unfinished(
    name: &str,
    what: What,
    run: Option<(usize, usize)>,
    scene_run: Option<(usize, usize)>,
) -> bool {
    name.trim().is_empty()
        || match what {
            What::Book => false,
            What::Sections => run.is_none(),
            What::Scenes => scene_run.is_none(),
        }
}

/// What is chosen on the steps before the last, as the last sums it up:
/// what of the work is shared and the copy's name, and how long it is open and kept.
#[derive(Clone, Copy)]
pub(crate) struct Chosen {
    pub(crate) what: RwSignal<What>,
    pub(crate) run: RwSignal<Option<(usize, usize)>>,
    pub(crate) scene_run: RwSignal<Option<(usize, usize)>>,
    pub(crate) name: RwSignal<String>,
    pub(crate) open: RwSignal<OpenFor>,
    pub(crate) kept: RwSignal<KeptFor>,
    /// Until when the copy is open and when it is deleted, from how long it is open and kept.
    pub(crate) times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
}

impl Chosen {
    /// The whole work, named for today, open and kept for as long as a copy is by default.
    pub(crate) fn at_first(now: OffsetDateTime, here: UtcOffset) -> Self {
        let open = RwSignal::new(OpenFor::Days(OPEN_BY_DEFAULT));
        let kept = RwSignal::new(KeptFor::Days(KEPT_BY_DEFAULT));

        Self {
            what: RwSignal::new(What::Book),
            run: RwSignal::new(None),
            scene_run: RwSignal::new(None),
            name: RwSignal::new(speech::say_with(
                "share-name-default",
                &[("day", moment::human_day(now).into())],
            )),
            open,
            kept,
            times: Memo::new(move |_| sharing::times(now, here, open.get(), kept.get())),
        }
    }

    /// Whether what was chosen cannot be made yet: it has no name, or no sections or scenes are ticked.
    pub(crate) fn unfinished(self) -> bool {
        self.name.with(|named| {
            crate::readings::chosen_to_share::unfinished(
                named,
                self.what.get(),
                self.run.get(),
                self.scene_run.get(),
            )
        })
    }

    /// What to send for what is chosen now, among the work's sections.
    pub(crate) fn to_shared_dto(self, sections: &[OutlinedSection]) -> Option<SharedDTO> {
        crate::readings::chosen_to_share::to_shared_dto(
            self.what.get_untracked(),
            self.run.get_untracked(),
            self.scene_run.get_untracked(),
            sections,
        )
    }
}

/// Chooses what the dialog starts with once the work's sections are known, and only then,
/// so what is chosen afterwards stays. A section or scene no longer in the work leaves the whole work chosen.
pub(crate) fn chosen_once_known(
    at_first: ChosenAtFirst,
    sections: LocalResource<Vec<OutlinedSection>>,
    chosen: Chosen,
) {
    Effect::new(move |known: Option<bool>| {
        if known == Some(true) {
            return true;
        }
        let Some(asked) = sections.with(|held| {
            held.as_ref().map(|held| match &at_first {
                ChosenAtFirst::Work => None,
                ChosenAtFirst::Section(section) => {
                    sharing::run_of_section(held, section).map(|run| (What::Sections, run))
                }
                ChosenAtFirst::Scene(scene) => {
                    sharing::run_of_scene(held, scene).map(|run| (What::Scenes, run))
                }
            })
        }) else {
            return false;
        };
        match asked {
            Some((What::Sections, run)) => {
                chosen.what.set(What::Sections);
                chosen.run.set(Some(run));
            }
            Some((What::Scenes, run)) => {
                chosen.what.set(What::Scenes);
                chosen.scene_run.set(Some(run));
            }
            _ => {}
        }

        true
    });
}

/// What to send for the choice: the whole work, or the run of sections or of scenes from its first to its last.
fn to_shared_dto(
    what: What,
    run: Option<(usize, usize)>,
    scene_run: Option<(usize, usize)>,
    sections: &[OutlinedSection],
) -> Option<SharedDTO> {
    match what {
        What::Book => Some(SharedDTO::Book),
        What::Sections => {
            let (first, last) = run?;

            Some(SharedDTO::Sections {
                first: sections.get(first)?.section.to_string(),
                last: sections.get(last)?.section.to_string(),
            })
        }
        What::Scenes => {
            let (first, last) = scene_run?;
            let in_order: Vec<&SceneId> = sections
                .iter()
                .flat_map(|outlined| &outlined.scenes)
                .collect();

            Some(SharedDTO::Scenes {
                first: in_order.get(first)?.to_string(),
                last: in_order.get(last)?.to_string(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::model::SectionId;

    fn a_section(id: &str, depth: u8, scenes: &[&str]) -> OutlinedSection {
        OutlinedSection {
            section: SectionId::from(id.to_owned()),
            depth,
            title: id.to_uppercase(),
            scenes: scenes
                .iter()
                .map(|scene| SceneId::from((*scene).to_owned()))
                .collect(),
        }
    }

    fn a_work() -> Vec<OutlinedSection> {
        vec![
            a_section("part", 0, &[]),
            a_section("one", 1, &["dawn", "noon"]),
            a_section("two", 1, &["dusk"]),
        ]
    }

    #[test]
    fn the_whole_work_is_shared_without_any_run() {
        // given: the whole work chosen, and no sections known yet
        let sections = [];

        // when: what to send is asked
        let sent = to_shared_dto(What::Book, None, None, &sections);

        // then: it is the whole work
        assert_eq!(sent, Some(SharedDTO::Book));
    }

    #[test]
    fn a_run_of_sections_is_shared_from_its_first_to_its_last() {
        // given: the chapters of a work chosen as a run
        let sections = a_work();

        // when: what to send is asked
        let sent = to_shared_dto(What::Sections, Some((1, 2)), None, &sections);

        // then: it runs from the first chapter to the second
        assert_eq!(
            sent,
            Some(SharedDTO::Sections {
                first: "one".to_owned(),
                last: "two".to_owned(),
            })
        );
        // and: a run outside the work, or none at all, sends nothing
        assert_eq!(
            to_shared_dto(What::Sections, Some((1, 5)), None, &sections),
            None
        );
        assert_eq!(to_shared_dto(What::Sections, None, None, &sections), None);
    }

    #[test]
    fn a_run_of_scenes_is_shared_by_their_places_in_reading_order() {
        // given: the second scene and the third chosen, across two chapters
        let sections = a_work();

        // when: what to send is asked
        let sent = to_shared_dto(What::Scenes, None, Some((1, 2)), &sections);

        // then: it runs from noon to dusk
        assert_eq!(
            sent,
            Some(SharedDTO::Scenes {
                first: "noon".to_owned(),
                last: "dusk".to_owned(),
            })
        );
    }

    #[test]
    fn a_copy_without_a_name_or_a_run_where_one_is_needed_is_unfinished() {
        // expect: a named whole work is finished, a blank name is not
        assert!(!unfinished("Spring", What::Book, None, None));
        assert!(unfinished("  ", What::Book, None, None));
        // and: sections or scenes need their own run ticked
        assert!(unfinished("Spring", What::Sections, None, Some((0, 1))));
        assert!(!unfinished("Spring", What::Sections, Some((0, 1)), None));
        assert!(unfinished("Spring", What::Scenes, Some((0, 1)), None));
        assert!(!unfinished("Spring", What::Scenes, None, Some((0, 0))));
    }
}
