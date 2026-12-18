use leptos::prelude::*;
use leptos::task;
use statistics_contract::WordCountDTO;

use crate::drawer;
use crate::live::Subscription;
use crate::projects::model::ProjectId;
use crate::quiet_note::QuietNote;
use crate::scenes::followed as scenes_followed;
use crate::scenes::prose::SyncConnection;
use crate::statistics::model::SceneWordCount;
use crate::statistics::service as statistics;
use crate::writing::beginnings::Beginnings;
use crate::writing::book_rail::BookRail;
use crate::writing::choosing::Choosing;
use crate::writing::copying::Copying;
use crate::writing::editors::Editors;
use crate::writing::focus::Focus;
use crate::writing::formatting::Formatting;
use crate::writing::image_choice::ImageChoice;
use crate::writing::inspector::Inspector;
use crate::writing::labels::Labels;
use crate::writing::left_off::LeftOff;
use crate::writing::loose_scenes::LooseScenes;
use crate::writing::margin::Margin;
use crate::writing::moving::Moving;
use crate::writing::presence::Presence;
use crate::writing::problems::Problems;
use crate::writing::saving::Saving;
use crate::writing::scene_copies::SceneCopies;
use crate::writing::scene_ideas::SceneIdeas;
use crate::writing::settings::Settings;
use crate::writing::sharing::Sharing;
use crate::writing::side::Side;
use crate::writing::structure::Structure;
use crate::writing::viewport::Viewport;
use crate::writing::walk::Walk;
use crate::writing::word_count::WordCount;
use crate::writing::writing_in::WritingIn;
use live_contract::FrameDTO;

use crate::text_set_up::SetUp;

/// Where how the text looks while writing is kept on this device, apart from how it reads in the reading view,
/// as an author may write and read differently.
const SET_UP_KEPT: &str = "writing";

#[derive(Clone, Copy)]
pub struct WriteViewState {
    pub problems: Problems,
    pub structure: Structure,
    pub walk: Walk,
    pub editors: Editors,
    pub beginnings: Beginnings,
    pub labels: Labels,
    pub margin: Margin,
    pub saving: Saving,
    pub writing_in: WritingIn,
    pub word_count: WordCount,
    pub left_off: LeftOff,
    pub viewport: Viewport,
    pub inspector: Inspector,
    pub book_rail: BookRail,
    pub scene_ideas: SceneIdeas,
    pub choosing: Choosing,
    pub copying: Copying,
    pub moving: Moving,
    pub settings: Settings,
    pub set_up: SetUp,
    pub focus: Focus,
    pub side: Side,
    pub loose: LooseScenes,
    pub presence: Presence,
    pub formatting: Formatting,
    pub image_choice: ImageChoice,
    pub sharing: Sharing,
    pub connection: StoredValue<SyncConnection, LocalStorage>,
    pub quiet_note: QuietNote,
}

impl WriteViewState {
    pub fn open(project: &ProjectId, side: Side) -> Self {
        let problems = Problems::none();
        let saving = Saving::nothing();
        let scenes = SceneCopies::of(problems, saving);
        let structure = Structure::open(project, problems, saving, scenes);
        let viewport = Viewport::around_the_window(saving);
        let loose = LooseScenes::of(structure, scenes);
        let editors = Editors::none();
        let walk = Walk::through(structure, viewport, side, loose, editors);
        let writing_in = WritingIn::of(structure);
        let choosing = Choosing::nothing(structure, loose, side);

        let state = Self {
            problems,
            structure,
            walk,
            editors,
            beginnings: Beginnings::of(structure, scenes, viewport, problems),
            labels: Labels::of(scenes),
            margin: Margin::closed(),
            saving,
            writing_in,
            word_count: WordCount::of(structure, writing_in),
            left_off: LeftOff::in_project(project, side, structure, loose, walk, viewport),
            viewport,
            inspector: Inspector::as_last_left(),
            book_rail: BookRail::as_last_left(),
            scene_ideas: SceneIdeas::of(project, scenes, problems),
            choosing,
            copying: Copying::of(choosing, structure, editors, problems),
            moving: Moving::nothing(choosing, structure),
            settings: Settings::as_last_left(),
            set_up: SetUp::kept(SET_UP_KEPT),
            focus: Focus::off(),
            side,
            loose,
            presence: Presence::of(project),
            formatting: Formatting::nothing(),
            image_choice: ImageChoice::nothing(),
            sharing: Sharing::nothing(),
            connection: StoredValue::new_local(SyncConnection::new()),
            quiet_note: expect_context::<QuietNote>(),
        };
        drawer::keep_apart(state.book_rail.drawer(), state.inspector.drawer());
        Effect::new(move |_| {
            let told = state.presence.people_told();
            state
                .connection
                .with_value(|connection| connection.set_people(&told));
        });
        Effect::new(move |_| {
            let without = state.presence.without_accounts();
            state
                .connection
                .with_value(|connection| connection.set_without_accounts(without));
        });
        let listing = project.clone();
        let counting = project.clone();

        let (scenes_followed, _) = scenes_followed::follow(
            &listing,
            move |listed| {
                state.labels.remember(listed);
                state.loose.remember(listed);
            },
            move |summary| {
                state.labels.told(summary);
                state.loose.include(vec![summary.id.clone()]);
            },
            move |failure| state.problems.report(failure),
        );
        StoredValue::new_local(scenes_followed);
        let counts_told_meanwhile = StoredValue::new(Vec::<SceneWordCount>::new());
        let asking = {
            let project = counting.clone();

            move || {
                let project = project.clone();
                counts_told_meanwhile.set_value(Vec::new());

                task::spawn_local(async move {
                    match statistics::word_counts(&project).await {
                        Ok(counted) => {
                            state.word_count.told(counted);
                            state
                                .word_count
                                .told(counts_told_meanwhile.try_get_value().unwrap_or_default());
                        }
                        Err(failure) => state.problems.report(failure),
                    }
                });
            }
        };
        StoredValue::new_local(Subscription::start(
            "word-counts",
            &[("project", counting.to_string().as_str())],
            move |told: FrameDTO| {
                if let Ok(found) = serde_json::from_value::<WordCountDTO>(told.event) {
                    let count = SceneWordCount::from(found);
                    _ = counts_told_meanwhile.try_update_value(|told| told.push(count.clone()));
                    state.word_count.told(vec![count]);
                }
            },
            asking,
        ));

        state
    }
}
