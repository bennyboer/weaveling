use std::collections::HashMap;

use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::NavigateOptions;
use leptos_router::hooks;
use readings_contract::SharedDTO;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::act::{Act, Here};
use crate::dialog;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::moment;
use crate::problem::Refused;
use crate::projects::model::ProjectId;
use crate::quiet_note::QuietNote;
use crate::readings::model::OutlinedSection;
use crate::readings::reading_copies::ReadingCopyId;
use crate::readings::service;
use crate::readings::share_with::{Asked, Whom};
use crate::readings::sharing;
use crate::readings::sharing::{ChosenAtFirst, KeptFor, OpenFor};
use crate::route;
use crate::scenes::model::SceneId;
use crate::scenes::service as scenes;
use crate::speech;
use crate::wizard;

const OPEN_BY_DEFAULT: i64 = 30;
const KEPT_BY_DEFAULT: i64 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Book,
    Sections,
    Scenes,
}

/// The steps a reading copy is made in, one after the other, so each fits a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    What,
    HowLong,
    Who,
}

impl wizard::Step for Step {
    const ALL: &'static [Self] = &[Step::What, Step::HowLong, Step::Who];

    fn named(self) -> &'static str {
        match self {
            Step::What => "share-step-what",
            Step::HowLong => "share-step-how-long",
            Step::Who => "share-step-who",
        }
    }
}

pub(crate) fn said_with(key: &'static str, args: &[(&'static str, String)]) -> String {
    let mut told = FluentArgs::new();
    for (name, value) in args {
        told.set(*name, value.clone());
    }

    speech::say_with(key, &told)
}

fn day_written(day: Date) -> String {
    day.format(format_description!("[year]-[month]-[day]"))
        .expect("a day is always written as a date")
}

fn day_read(written: &str) -> Option<Date> {
    Date::parse(written, format_description!("[year]-[month]-[day]")).ok()
}

/// The dialog an author makes a reading copy in, in three steps: what of the work to share and its name,
/// how long it is open and kept, and last who it is shared with, summing up the steps before.
/// It starts with the whole work chosen, or with the section or the scene it was asked for from,
/// once the work's sections are known. Back keeps what was chosen. The last step asks whether it is shared
/// with readers now or only made, for the authors to leave remarks first. Once made, whoever was named
/// is invited into it, the copy is opened, and a quiet note tells how the inviting went.
pub fn share_dialog(
    slug: String,
    at_first: ChosenAtFirst,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    ShareDialog::in_project(slug, at_first, Callback::new(move |()| close())).view()
}

/// The dialog a reading copy is made in, as `share_dialog` tells, with what is chosen on its steps.
#[derive(Clone, Copy)]
struct ShareDialog {
    today: Date,
    sections: LocalResource<Vec<OutlinedSection>>,
    /// The scenes' names, as they are shown in the list of scenes to choose from.
    names: LocalResource<HashMap<SceneId, String>>,
    chosen: Chosen,
    failed: Refused,
    whom: Whom,
    step: RwSignal<Step>,
    making: Act,
    close: Callback<()>,
}

impl ShareDialog {
    fn in_project(slug: String, at_first: ChosenAtFirst, close: Callback<()>) -> Self {
        let project = StoredValue::new(route::project_id(&slug));
        let now = OffsetDateTime::now_utc();
        let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
        let sections = crate::readings::share_dialog::sections_in(project);
        let names = crate::readings::share_dialog::scene_names_in(project);
        let chosen = Chosen::at_first(now, here);
        let failed = Refused::new();
        let whom = Whom::of(project.get_value().to_string());
        let making = ShareDialog::making(
            StoredValue::new(slug),
            sections,
            chosen,
            whom,
            failed,
            close,
        );
        crate::readings::share_dialog::chosen_once_known(at_first, sections, chosen);

        Self {
            today: now.to_offset(here).date(),
            sections,
            names,
            chosen,
            failed,
            whom,
            step: RwSignal::new(Step::What),
            making,
            close,
        }
    }

    /// Makes the copy as chosen and invites whoever was named; once made, the dialog closes, the copy is opened,
    /// and a quiet note tells how the inviting went.
    fn making(
        slug: StoredValue<String>,
        sections: LocalResource<Vec<OutlinedSection>>,
        chosen: Chosen,
        whom: Whom,
        failed: Refused,
        close: Callback<()>,
    ) -> Act {
        let note = expect_context::<QuietNote>();
        let navigate = hooks::use_navigate();

        Act::new(move |(), here_still: Here| {
            let navigate = navigate.clone();
            let shared =
                sections.with_untracked(|held| chosen.shared(held.as_deref().unwrap_or_default()));
            let named = chosen.name.get_untracked();
            let times = chosen.times.get_untracked();
            let asked = whom.asked();

            async move {
                let Some(shared) = shared else {
                    return;
                };
                let project = route::project_id(&slug.get_value());
                let made = crate::readings::share_dialog::made_and_shared(
                    &project, &named, shared, times, asked,
                );
                match made.await {
                    Ok((made, invited)) => {
                        if here_still.still() {
                            close.run(());
                            navigate(
                                &route::reading_copy(&slug.get_value(), &made.to_string()),
                                NavigateOptions::default(),
                            );
                        }
                        if let Some(invited) = invited {
                            note.tell(invited);
                        }
                    }
                    Err(failure) => failed.tell(failure),
                }
            }
        })
    }

    fn view(self) -> impl IntoView {
        let close = move || self.close.run(());

        dialog::modal(
            Signal::derive(speech::said("share-copy")),
            "share-copy",
            close,
            (
                wizard::where_it_stands(self.step),
                move || match self.step.get() {
                    Step::What => self.what_step().into_any(),
                    Step::HowLong => self.how_long_step().into_any(),
                    Step::Who => self.who_step().into_any(),
                },
                self.failed.shown(),
                wizard::way_through(
                    self.step,
                    close,
                    move || !self.chosen.unfinished(),
                    move || self.make_button().into_any(),
                ),
            ),
        )
    }

    /// What of the work to share, and the copy's name.
    fn what_step(self) -> impl IntoView {
        let (what, name) = (self.chosen.what, self.chosen.name);

        (
            html::p()
                .class("intro")
                .child(speech::said("share-copy-intro")),
            what_to_share(what),
            move || match what.get() {
                What::Book => None,
                What::Sections => {
                    Some(sections_to_share(self.sections, self.chosen.run).into_any())
                }
                What::Scenes => Some(
                    scenes_to_share(self.sections, self.names, self.chosen.scene_run).into_any(),
                ),
            },
            html::label().class("field").child((
                html::span()
                    .class("label")
                    .child(speech::said("share-name")),
                html::input()
                    .r#type("text")
                    .prop("value", move || name.get())
                    .on(ev::input, move |event| name.set(event_target_value(&event))),
            )),
        )
    }

    fn how_long_step(self) -> impl IntoView {
        (
            how_long_open(self.chosen.open, self.today, self.chosen.times),
            how_long_kept(self.chosen.kept, self.today, self.chosen.times),
        )
    }

    fn who_step(self) -> impl IntoView {
        (
            crate::readings::share_dialog::summed_up(self.chosen, self.step),
            self.whom.choice(),
        )
    }

    /// The button that makes the copy, saying whether and how many it invites.
    fn make_button(self) -> impl IntoView {
        html::button()
            .r#type("button")
            .class("primary")
            .disabled(move || self.chosen.unfinished() || !self.whom.may_be_invited())
            .attr("aria-busy", move || self.making.busy())
            .on(ev::click, move |_| self.making.start(()))
            .child(move || match (self.whom.shares_now(), self.whom.count()) {
                (false, _) => speech::say("share-make"),
                (true, 0) => speech::say("share-make-and-invite-nobody-yet"),
                (true, count) => {
                    said_with("share-make-and-invite", &[("count", count.to_string())])
                }
            })
    }
}

/// The sections of a project's live work, as a copy is chosen from them.
fn sections_in(project: StoredValue<ProjectId>) -> LocalResource<Vec<OutlinedSection>> {
    LocalResource::new(move || {
        let project = project.get_value();

        async move {
            service::live_book(&project)
                .await
                .map(|book| book.sections)
                .unwrap_or_default()
        }
    })
}

/// The names of a project's scenes, as they are shown in the list of scenes to choose from.
fn scene_names_in(project: StoredValue<ProjectId>) -> LocalResource<HashMap<SceneId, String>> {
    LocalResource::new(move || {
        let project = project.get_value();

        async move {
            scenes::in_project(&project)
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|summary| (summary.id.clone(), summary.shown_as()))
                .collect::<HashMap<SceneId, String>>()
        }
    })
}

/// Makes a copy as chosen, and invites whoever was asked for into it;
/// answers the copy made, and how the inviting went where anyone was asked for.
async fn made_and_shared(
    project: &ProjectId,
    name: &str,
    shared: SharedDTO,
    (open_until, deleted_on): (Option<OffsetDateTime>, Option<OffsetDateTime>),
    asked: Option<Asked>,
) -> Result<(ReadingCopyId, Option<String>), ApiError> {
    let made = service::make_copy(project, name.trim(), shared, open_until, deleted_on).await?;
    let invited = match asked {
        Some(asked) => Some(crate::readings::share_with::invited_into(&made.id, asked).await),
        None => None,
    };

    Ok((made.id, invited))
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
struct Chosen {
    what: RwSignal<What>,
    run: RwSignal<Option<(usize, usize)>>,
    scene_run: RwSignal<Option<(usize, usize)>>,
    name: RwSignal<String>,
    open: RwSignal<OpenFor>,
    kept: RwSignal<KeptFor>,
    /// Until when the copy is open and when it is deleted, from how long it is open and kept.
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
}

impl Chosen {
    /// The whole work, named for today, open and kept for as long as a copy is by default.
    fn at_first(now: OffsetDateTime, here: UtcOffset) -> Self {
        let open = RwSignal::new(OpenFor::Days(OPEN_BY_DEFAULT));
        let kept = RwSignal::new(KeptFor::Days(KEPT_BY_DEFAULT));

        Self {
            what: RwSignal::new(What::Book),
            run: RwSignal::new(None),
            scene_run: RwSignal::new(None),
            name: RwSignal::new(said_with(
                "share-name-default",
                &[("day", moment::human_day(now))],
            )),
            open,
            kept,
            times: Memo::new(move |_| sharing::times(now, here, open.get(), kept.get())),
        }
    }

    /// Whether what was chosen cannot be made yet: it has no name, or no sections or scenes are ticked.
    fn unfinished(self) -> bool {
        self.name.with(|named| {
            crate::readings::share_dialog::unfinished(
                named,
                self.what.get(),
                self.run.get(),
                self.scene_run.get(),
            )
        })
    }

    /// What to send for what is chosen now, among the work's sections.
    fn shared(self, sections: &[OutlinedSection]) -> Option<SharedDTO> {
        crate::readings::share_dialog::shared(
            self.what.get_untracked(),
            self.run.get_untracked(),
            self.scene_run.get_untracked(),
            sections,
        )
    }
}

/// Chooses what the dialog starts with once the work's sections are known, and only then,
/// so what is chosen afterwards stays. A section or scene no longer in the work leaves the whole work chosen.
fn chosen_once_known(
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

/// What the last step sums up, a row each: what is shared, until when it is open, and when it is deleted.
/// Each row leads back to the step it was chosen on.
fn summed_up(chosen: Chosen, step: RwSignal<Step>) -> impl IntoView {
    let what = move || match chosen.what.get() {
        What::Book => speech::say("share-whole"),
        What::Sections => {
            crate::readings::share_dialog::counted("share-summary-sections", chosen.run.get())
        }
        What::Scenes => {
            crate::readings::share_dialog::counted("share-summary-scenes", chosen.scene_run.get())
        }
    };
    let open = move || match chosen.times.get().0 {
        Some(until) => moment::human_day(until),
        None => speech::say("share-row-open-no-end"),
    };
    let kept = move || match chosen.times.get().1 {
        Some(on) => moment::human_day(on),
        None => speech::say("share-row-kept-ever"),
    };

    html::ul()
        .class("summary")
        .attr("aria-label", speech::said("share-summary"))
        .child((
            crate::readings::share_dialog::back_to(
                Icon::Book,
                "share-row-what",
                what,
                Step::What,
                step,
            ),
            crate::readings::share_dialog::back_to(
                Icon::Clock,
                "share-row-open",
                open,
                Step::HowLong,
                step,
            ),
            crate::readings::share_dialog::back_to(
                Icon::Trash,
                "share-row-kept",
                kept,
                Step::HowLong,
                step,
            ),
        ))
}

/// One row of the summing up: what it is about, what was chosen, and a way back to the step it was chosen on.
fn back_to(
    icon: Icon,
    label: &'static str,
    chosen: impl Fn() -> String + Send + Sync + 'static,
    to: Step,
    step: RwSignal<Step>,
) -> impl IntoView {
    html::li().child(
        html::button()
            .r#type("button")
            .class("back-to")
            .on(ev::click, move |_| step.set(to))
            .child((
                icons::mark(icon),
                html::span().class("about").child(speech::said(label)),
                html::span().class("chosen").child(chosen),
                html::span()
                    .class("change")
                    .child(speech::said("share-row-change")),
            )),
    )
}

/// How many sections or scenes a run holds, in words.
fn counted(key: &'static str, run: Option<(usize, usize)>) -> String {
    let mut told = FluentArgs::new();
    told.set("count", run.map_or(0, |(first, last)| last - first + 1));

    speech::say_with(key, &told)
}

/// What to send for the choice: the whole work, or the run of sections or of scenes from its first to its last.
fn shared(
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

pub(crate) fn chosen_among<T: Copy + PartialEq + Send + Sync + 'static>(
    named: &'static str,
    choice: RwSignal<T>,
    options: Vec<(&'static str, T)>,
    is: fn(T, T) -> bool,
) -> impl IntoView {
    crate::button_group::button_group(
        speech::said(named),
        options
            .into_iter()
            .map(|(label, option)| {
                crate::button_group::group_button(
                    Signal::derive(move || is(choice.get(), option)),
                    move || choice.set(option),
                    speech::said(label),
                    None,
                )
            })
            .collect::<Vec<_>>(),
    )
}

/// The three things that can be shared, each a card to choose.
fn what_to_share(what: RwSignal<What>) -> impl IntoView {
    let options = [
        ("share-whole", "share-whole-hint", What::Book),
        ("share-sections", "share-sections-hint", What::Sections),
        ("share-scenes", "share-scenes-hint", What::Scenes),
    ];

    html::fieldset().class("what option-cards").child((
        html::legend()
            .class("label")
            .child(speech::said("share-what")),
        options
            .into_iter()
            .map(|(label, hint, option)| {
                crate::option_cards::option_card(
                    "share-what",
                    Signal::derive(move || what.get() == option),
                    Signal::stored(false),
                    move || what.set(option),
                    speech::said(label),
                    speech::said(hint),
                )
            })
            .collect::<Vec<_>>(),
    ))
}

fn sections_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    let in_run = move |at: usize| crate::readings::share_dialog::within(run.get(), at);

    (
        html::ul()
            .class("tree")
            .attr("aria-label", speech::said("share-sections"))
            .child(move || {
                sections.get().map(|held| {
                    held.iter()
                        .enumerate()
                        .map(|(at, outlined)| {
                            html::li()
                                .class(move || if in_run(at) { "in" } else { "" })
                                .style(("--depth", outlined.depth.to_string()))
                                .child(
                                    html::label().child((
                                        html::input()
                                            .r#type("checkbox")
                                            .prop("checked", move || in_run(at))
                                            .on(ev::change, move |_| {
                                                run.update(|chosen| {
                                                    *chosen = sharing::ticked(*chosen, at);
                                                });
                                            }),
                                        html::span().child(outlined.title.clone()),
                                    )),
                                )
                        })
                        .collect::<Vec<_>>()
                })
            }),
        crate::readings::share_dialog::run_hint(
            "share-sections-chosen",
            "share-sections-none",
            run,
        ),
    )
}

pub(crate) fn date_field(
    label: &'static str,
    shown: impl Fn() -> Option<Date> + Send + Sync + 'static,
    chosen: impl Fn(Date) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    move || {
        shown().map(|day| {
            html::label().class("date").child((
                html::span().child(speech::said(label)),
                html::input()
                    .r#type("date")
                    .prop("value", day_written(day))
                    .on(ev::change, move |event| {
                        if let Some(day) = day_read(&event_target_value(&event)) {
                            chosen(day);
                        }
                    }),
            ))
        })
    }
}

fn how_long_open(
    open: RwSignal<OpenFor>,
    today: Date,
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
) -> impl IntoView {
    let until = today + Duration::days(OPEN_BY_DEFAULT);

    html::div().class("field").child((
        html::span()
            .class("label")
            .child(speech::said("share-open")),
        chosen_among(
            "share-open",
            open,
            vec![
                ("share-open-7", OpenFor::Days(7)),
                ("share-open-30", OpenFor::Days(30)),
                ("share-open-90", OpenFor::Days(90)),
                ("share-open-no-end", OpenFor::NoEnd),
                ("share-open-until", OpenFor::Until(until)),
            ],
            |chosen, option| match (chosen, option) {
                (OpenFor::Until(_), OpenFor::Until(_)) => true,
                (chosen, option) => chosen == option,
            },
        ),
        date_field(
            "share-open-on",
            move || match open.get() {
                OpenFor::Until(day) => Some(day),
                _ => None,
            },
            move |day| open.set(OpenFor::Until(day)),
        ),
        html::p().class("hint").child(move || match times.get().0 {
            Some(until) => said_with("share-open-hint", &[("day", moment::human_day(until))]),
            None => speech::say("share-open-hint-no-end"),
        }),
    ))
}

fn how_long_kept(
    kept: RwSignal<KeptFor>,
    today: Date,
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
) -> impl IntoView {
    let on = today + Duration::days(KEPT_BY_DEFAULT);

    html::div().class("field").child((
        html::span()
            .class("label")
            .child(speech::said("share-kept")),
        chosen_among(
            "share-kept",
            kept,
            vec![
                ("share-kept-90", KeptFor::Days(90)),
                ("share-kept-365", KeptFor::Days(365)),
                ("share-kept-ever", KeptFor::Ever),
                ("share-kept-until", KeptFor::Until(on)),
            ],
            |chosen, option| match (chosen, option) {
                (KeptFor::Until(_), KeptFor::Until(_)) => true,
                (chosen, option) => chosen == option,
            },
        ),
        date_field(
            "share-kept-on",
            move || match kept.get() {
                KeptFor::Until(day) => Some(day),
                _ => None,
            },
            move |day| kept.set(KeptFor::Until(day)),
        ),
        html::p().class("hint").child(move || match times.get().1 {
            Some(on) => said_with("share-kept-hint", &[("day", moment::human_day(on))]),
            None => speech::say("share-kept-hint-ever"),
        }),
    ))
}

/// A row in the list of scenes to choose from: a section's title, which is not ticked itself,
/// or a scene with its place among all scenes in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
enum SceneRow {
    /// A section's title, and the place of the first scene after it.
    Heading {
        depth: u8,
        title: String,
        next: usize,
    },
    Scene {
        at: usize,
        depth: u8,
        scene: SceneId,
    },
}

/// The rows of the scenes to choose from: each section's title, and under it its scenes, one deeper.
fn scene_rows(sections: &[OutlinedSection]) -> Vec<SceneRow> {
    let mut rows = Vec::new();
    let mut at = 0;
    for outlined in sections {
        rows.push(SceneRow::Heading {
            depth: outlined.depth,
            title: outlined.title.clone(),
            next: at,
        });
        for scene in &outlined.scenes {
            rows.push(SceneRow::Scene {
                at,
                depth: outlined.depth + 1,
                scene: scene.clone(),
            });
            at += 1;
        }
    }

    rows
}

/// Whether a place lies in the run chosen.
fn within(run: Option<(usize, usize)>, at: usize) -> bool {
    run.is_some_and(|(first, last)| first <= at && at <= last)
}

/// The scenes in reading order under their sections, ticked as a run like the sections; a section's title is not ticked itself.
fn scenes_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    names: LocalResource<HashMap<SceneId, String>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    (
        html::ul()
            .class("tree")
            .attr("aria-label", speech::said("share-scenes"))
            .child(move || {
                let named = names.get().unwrap_or_default();
                sections.get().map(|held| {
                    crate::readings::share_dialog::scene_rows(&held)
                        .into_iter()
                        .map(|row| match row {
                            SceneRow::Heading { depth, title, next } => {
                                crate::readings::share_dialog::heading_row(depth, title, next, run)
                            }
                            SceneRow::Scene { at, depth, scene } => {
                                let name = named
                                    .get(&scene)
                                    .cloned()
                                    .unwrap_or_else(|| speech::say("scene-empty"));

                                crate::readings::share_dialog::scene_row(at, depth, name, run)
                            }
                        })
                        .collect::<Vec<_>>()
                })
            }),
        crate::readings::share_dialog::run_hint("share-scenes-chosen", "share-scenes-none", run),
    )
}

/// A section's title among the scenes, marked in the run where the scenes before and after it both are.
fn heading_row(
    depth: u8,
    title: String,
    next: usize,
    run: RwSignal<Option<(usize, usize)>>,
) -> AnyView {
    let between = move || next > 0 && within(run.get(), next - 1) && within(run.get(), next);

    html::li()
        .class(move || if between() { "heading in" } else { "heading" })
        .style(("--depth", depth.to_string()))
        .child(title)
        .into_any()
}

fn scene_row(at: usize, depth: u8, name: String, run: RwSignal<Option<(usize, usize)>>) -> AnyView {
    let in_run = move || within(run.get(), at);

    html::li()
        .class(move || if in_run() { "in" } else { "" })
        .style(("--depth", depth.to_string()))
        .child(html::label().child(
            (
                html::input().r#type("checkbox").prop("checked", in_run).on(
                    ev::change,
                    move |_| {
                        run.update(|chosen| *chosen = sharing::ticked(*chosen, at));
                    },
                ),
                html::span().child(name),
            ),
        ))
        .into_any()
}

/// How many sections or scenes are chosen, or that none are.
fn run_hint(
    chosen: &'static str,
    none: &'static str,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    html::p().class("hint").child(move || match run.get() {
        Some((first, last)) => {
            let mut told = FluentArgs::new();
            told.set("count", last - first + 1);

            speech::say_with(chosen, &told)
        }
        None => speech::say(none),
    })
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
        let sent = shared(What::Book, None, None, &sections);

        // then: it is the whole work
        assert_eq!(sent, Some(SharedDTO::Book));
    }

    #[test]
    fn a_run_of_sections_is_shared_from_its_first_to_its_last() {
        // given: the chapters of a work chosen as a run
        let sections = a_work();

        // when: what to send is asked
        let sent = shared(What::Sections, Some((1, 2)), None, &sections);

        // then: it runs from the first chapter to the second
        assert_eq!(
            sent,
            Some(SharedDTO::Sections {
                first: "one".to_owned(),
                last: "two".to_owned(),
            })
        );
        // and: a run outside the work, or none at all, sends nothing
        assert_eq!(shared(What::Sections, Some((1, 5)), None, &sections), None);
        assert_eq!(shared(What::Sections, None, None, &sections), None);
    }

    #[test]
    fn a_run_of_scenes_is_shared_by_their_places_in_reading_order() {
        // given: the second scene and the third chosen, across two chapters
        let sections = a_work();

        // when: what to send is asked
        let sent = shared(What::Scenes, None, Some((1, 2)), &sections);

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

    #[test]
    fn the_scenes_are_listed_under_their_sections_with_their_places_in_reading_order() {
        // given: a part with two chapters, holding three scenes between them
        let sections = a_work();

        // when: the rows of scenes to choose from are made
        let rows = scene_rows(&sections);

        // then: each title comes before its scenes, which lie one deeper and are counted on across chapters
        let scene = |id: &str| SceneId::from(id.to_owned());
        assert_eq!(
            rows,
            vec![
                SceneRow::Heading {
                    depth: 0,
                    title: "PART".to_owned(),
                    next: 0
                },
                SceneRow::Heading {
                    depth: 1,
                    title: "ONE".to_owned(),
                    next: 0
                },
                SceneRow::Scene {
                    at: 0,
                    depth: 2,
                    scene: scene("dawn")
                },
                SceneRow::Scene {
                    at: 1,
                    depth: 2,
                    scene: scene("noon")
                },
                SceneRow::Heading {
                    depth: 1,
                    title: "TWO".to_owned(),
                    next: 2
                },
                SceneRow::Scene {
                    at: 2,
                    depth: 2,
                    scene: scene("dusk")
                },
            ]
        );
    }

    #[test]
    fn a_place_lies_in_a_run_from_its_first_to_its_last() {
        // expect: the run's ends and what lies between are in it
        assert!(within(Some((1, 3)), 1));
        assert!(within(Some((1, 3)), 3));
        // and: what lies outside, or no run at all, is not
        assert!(!within(Some((1, 3)), 0));
        assert!(!within(Some((1, 3)), 4));
        assert!(!within(None, 0));
    }
}
