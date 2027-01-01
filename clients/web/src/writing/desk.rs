use std::sync::Arc;

use leptos::prelude::*;
use leptos::task;
use statistics_contract::WordCountDTO;

use crate::comments::live_work::LiveWorkComments;
use crate::projects::model::ProjectId;
use crate::scenes::followed as scenes_followed;
use crate::scenes::prose::SyncConnection;
use crate::shared::components::drawer;
use crate::shared::components::toasts::Toasts;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::statistics::model::SceneWordCount;
use crate::statistics::service as statistics;
use crate::writing::beginnings::Beginnings;
use crate::writing::choosing::Choosing;
use crate::writing::copying::Copying;
use crate::writing::editors::Editors;
use crate::writing::focus::Focus;
use crate::writing::formatting::Formatting;
use crate::writing::history::History;
use crate::writing::image_choice::ImageChoice;
use crate::writing::inspector::Inspector;
use crate::writing::labels::Labels;
use crate::writing::left_off::{LeftOff, LeftOffIn};
use crate::writing::loose_scenes::LooseScenes;
use crate::writing::margin::Margin;
use crate::writing::moving::Moving;
use crate::writing::presence::Presence;
use crate::writing::saving::Saving;
use crate::writing::scene_copies::SceneCopies;
use crate::writing::scene_ideas::SceneIdeas;
use crate::writing::settings::Settings;
use crate::writing::sharing::Sharing;
use crate::writing::side::Side;
use crate::writing::structure::Structure;
use crate::writing::viewport::Viewport;
use crate::writing::walk::{Walk, WalkedThrough};
use crate::writing::word_count::WordCount;
use crate::writing::work_rail::WorkRail;
use crate::writing::writing_in::WritingIn;
use live_contract::FrameDTO;

use crate::shared::components::text_set_up::SetUp;

/// Where how the text looks while writing is kept on this device, apart from how it reads in the reading view,
/// as an author may write and read differently.
const SET_UP_KEPT: &str = "writing";

/// The work open for writing, or its loose scenes, with everything around it: its structure and the walk
/// through it, what is begun, chosen, moved or copied, the drawers and dialogs, and the problems the parts report.
/// Built once, it follows the scenes and the word counts live, and tells the connection who is here.
#[derive(Clone, Copy)]
pub struct WritingDesk {
    pub problems: Refused,
    pub structure: Structure,
    pub walk: Walk,
    pub editors: Editors,
    pub history: History,
    pub beginnings: Beginnings,
    pub labels: Labels,
    pub margin: Margin,
    pub saving: Saving,
    pub writing_in: WritingIn,
    pub word_count: WordCount,
    pub left_off: LeftOff,
    pub viewport: Viewport,
    pub inspector: Inspector,
    pub work_rail: WorkRail,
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
    pub toasts: Toasts,
    pub live_comments: LiveWorkComments,
    /// Leads to the project's trash, from wherever in the view it is asked for.
    pub open_trash: StoredValue<Arc<dyn Fn() + Send + Sync>>,
}

impl WritingDesk {
    pub fn open(project: &ProjectId, side: Side) -> Self {
        let problems = Refused::new();
        let saving = Saving::nothing();
        let scenes = SceneCopies::of(problems, saving);
        let structure = Structure::open(project, problems, saving, scenes);
        let viewport = Viewport::around_the_window(saving);
        let loose = LooseScenes::of(structure);
        let editors = Editors::none();
        let walk = Walk::through(WalkedThrough {
            structure,
            viewport,
            side,
            loose,
            editors,
        });
        let writing_in = WritingIn::of(structure);
        let choosing = Choosing::nothing(structure, loose, side);
        let history = History::empty(StoredValue::new_local(SyncConnection::new()));

        let desk = Self {
            problems,
            structure,
            walk,
            editors,
            history,
            beginnings: Beginnings::of(structure, scenes, viewport, problems, history),
            labels: Labels::of(scenes),
            margin: Margin::closed(),
            saving,
            writing_in,
            word_count: WordCount::of(structure, writing_in, walk.shown()),
            left_off: LeftOff::in_project(LeftOffIn {
                project: project.clone(),
                side,
                structure,
                loose,
                walk,
                viewport,
            }),
            viewport,
            inspector: Inspector::as_last_left(),
            work_rail: WorkRail::as_last_left(),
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
            connection: history.connection(),
            toasts: expect_context::<Toasts>(),
            live_comments: LiveWorkComments::on(project),
            open_trash: StoredValue::new(crate::trash::told::opening_the_trash(project)),
        };
        desk.settle_in(project);

        desk
    }

    /// Keeps the drawers apart, shares the comment begun on the live work with the inspector, and follows the project.
    fn settle_in(self, project: &ProjectId) {
        drawer::keep_apart(self.work_rail.drawer(), self.inspector.drawer());
        provide_context(self.live_comments);
        self.live_comments.marked_by(move |scene, kept| {
            crate::writing::commenting::mark_the_passage(self, scene, kept);
        });
        self.follow_the_project(project);
    }

    /// Follows who is writing here, the project's scenes and their word counts.
    fn follow_the_project(self, project: &ProjectId) {
        self.history.follow_the_work(self);
        self.tell_the_connection_who_is_here();
        self.follow_the_scenes(project);
        self.follow_the_word_counts(project);
    }

    fn tell_the_connection_who_is_here(self) {
        Effect::new(move |_| {
            let told = self.presence.people_told();
            self.connection
                .with_value(|connection| connection.set_people(&told));
        });
        Effect::new(move |_| {
            let without = self.presence.without_accounts();
            self.connection
                .with_value(|connection| connection.set_without_accounts(without));
        });
    }

    /// Takes in the project's scenes as they are listed and told, for their labels and the loose ones,
    /// and lets go of a loose one once it is told gone.
    fn follow_the_scenes(self, project: &ProjectId) {
        let (followed, _) = scenes_followed::follow(
            project,
            move |listed| {
                self.structure.in_the_trash().listed(listed);
                self.labels.remember(listed);
                self.loose.remember(listed);
            },
            move |summary| {
                self.structure.in_the_trash().told_kept(&summary.id);
                self.labels.take_in_title(summary);
                self.loose.include(vec![summary.id.clone()]);
            },
            move |gone| self.structure.in_the_trash().told_gone(gone),
            move |failure| self.problems.tell(failure),
        );
        StoredValue::new_local(followed);
    }

    /// Asks for the project's word counts whenever the subscription begins anew, and takes in each count told,
    /// also those told while the counts were asked for.
    fn follow_the_word_counts(self, project: &ProjectId) {
        let counts_told_meanwhile = StoredValue::new(Vec::<SceneWordCount>::new());
        let asked_about = StoredValue::new(project.clone());
        let asking = move || {
            let project = asked_about.get_value();
            counts_told_meanwhile.set_value(Vec::new());

            task::spawn_local(async move {
                match statistics::word_counts(&project).await {
                    Ok(counted) => {
                        self.word_count.take_in_counts(counted);
                        self.word_count.take_in_counts(
                            counts_told_meanwhile.try_get_value().unwrap_or_default(),
                        );
                    }
                    Err(failure) => self.problems.tell(failure),
                }
            });
        };
        StoredValue::new_local(Subscription::start(
            "word-counts",
            &[("project", project.to_string().as_str())],
            move |told: FrameDTO| {
                if let Ok(found) = serde_json::from_value::<WordCountDTO>(told.event) {
                    let count = crate::statistics::model::to_scene_word_count(found);
                    _ = counts_told_meanwhile.try_update_value(|told| told.push(count.clone()));
                    self.word_count.take_in_counts(vec![count]);
                }
            },
            asking,
        ));
    }
}
