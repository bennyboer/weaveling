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
use crate::problem;
use crate::quiet_note::QuietNote;
use crate::readings::model::OutlinedSection;
use crate::readings::service;
use crate::readings::share_with::Whom;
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
    let project = route::project_id(&slug);
    let now = OffsetDateTime::now_utc();
    let here = UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC);
    let today = now.to_offset(here).date();
    let sections = LocalResource::new({
        let project = project.clone();

        move || {
            let project = project.clone();

            async move {
                service::live_book(&project)
                    .await
                    .map(|book| book.sections)
                    .unwrap_or_default()
            }
        }
    });
    let names = LocalResource::new({
        let project = project.clone();

        move || {
            let project = project.clone();

            async move {
                scenes::in_project(&project)
                    .await
                    .unwrap_or_default()
                    .into_iter()
                    .map(|summary| (summary.id.clone(), summary.shown_as()))
                    .collect::<HashMap<SceneId, String>>()
            }
        }
    });
    let what = RwSignal::new(What::Book);
    let run = RwSignal::new(None::<(usize, usize)>);
    let scene_run = RwSignal::new(None::<(usize, usize)>);
    let name = RwSignal::new(said_with(
        "share-name-default",
        &[("day", moment::human_day(now))],
    ));
    let open = RwSignal::new(OpenFor::Days(OPEN_BY_DEFAULT));
    let kept = RwSignal::new(KeptFor::Days(KEPT_BY_DEFAULT));
    let times = Memo::new(move |_| sharing::times(now, here, open.get(), kept.get()));
    let failed = RwSignal::new(None::<ApiError>);
    let whom = Whom::of(project.to_string());
    let note = expect_context::<QuietNote>();
    let navigate = hooks::use_navigate();
    let making = Act::new(move |(), here_still: Here| {
        let project = project.clone();
        let slug = slug.clone();
        let navigate = navigate.clone();
        let shared = shared(
            what.get_untracked(),
            run.get_untracked(),
            scene_run.get_untracked(),
            sections,
        );
        let named = name.get_untracked();
        let (open_until, deleted_on) = times.get_untracked();
        let asked = whom.asked();

        async move {
            let Some(shared) = shared else {
                return;
            };
            match service::make_copy(&project, named.trim(), shared, open_until, deleted_on).await {
                Ok(made) => {
                    let invited = match asked {
                        Some(asked) => {
                            Some(crate::readings::share_with::invited_into(&made.id, asked).await)
                        }
                        None => None,
                    };
                    if here_still.still() {
                        close();
                        navigate(
                            &route::reading_copy(&slug, &made.id.to_string()),
                            NavigateOptions::default(),
                        );
                    }
                    if let Some(invited) = invited {
                        note.tell(invited);
                    }
                }
                Err(failure) => _ = failed.try_set(Some(failure)),
            }
        }
    });
    let unusable = move || {
        name.with(|named| named.trim().is_empty())
            || match what.get() {
                What::Book => false,
                What::Sections => run.get().is_none(),
                What::Scenes => scene_run.get().is_none(),
            }
    };
    let step = RwSignal::new(Step::What);
    let chosen = Chosen {
        what,
        run,
        scene_run,
        times,
    };
    crate::readings::share_dialog::chosen_once_known(at_first, sections, chosen);

    dialog::modal(
        Signal::derive(speech::said("share-copy")),
        "share-copy",
        close,
        (
            wizard::where_it_stands(step),
            move || match step.get() {
                Step::What => (
                    html::p()
                        .class("intro")
                        .child(speech::said("share-copy-intro")),
                    what_to_share(what),
                    move || match what.get() {
                        What::Book => None,
                        What::Sections => Some(sections_to_share(sections, run).into_any()),
                        What::Scenes => {
                            Some(scenes_to_share(sections, names, scene_run).into_any())
                        }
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
                    .into_any(),
                Step::HowLong => (
                    how_long_open(open, today, times),
                    how_long_kept(kept, today, times),
                )
                    .into_any(),
                Step::Who => (
                    crate::readings::share_dialog::summed_up(chosen, step),
                    whom.choice(),
                )
                    .into_any(),
            },
            move || failed.get().map(problem::problem),
            wizard::way_through(
                step,
                close,
                move || !unusable(),
                move || {
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .disabled(move || unusable() || !whom.may_be_invited())
                        .attr("aria-busy", move || making.busy())
                        .on(ev::click, move |_| making.start(()))
                        .child(move || match (whom.shares_now(), whom.count()) {
                            (false, _) => speech::say("share-make"),
                            (true, 0) => speech::say("share-make-and-invite-nobody-yet"),
                            (true, count) => {
                                said_with("share-make-and-invite", &[("count", count.to_string())])
                            }
                        })
                        .into_any()
                },
            ),
        ),
    )
}

/// What was chosen on the steps before the last, as the last sums it up.
#[derive(Clone, Copy)]
struct Chosen {
    what: RwSignal<What>,
    run: RwSignal<Option<(usize, usize)>>,
    scene_run: RwSignal<Option<(usize, usize)>>,
    times: Memo<(Option<OffsetDateTime>, Option<OffsetDateTime>)>,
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
    sections: LocalResource<Vec<OutlinedSection>>,
) -> Option<SharedDTO> {
    match what {
        What::Book => Some(SharedDTO::Book),
        What::Sections => {
            let (first, last) = run?;
            sections.with_untracked(|held| {
                let held = held.as_ref()?;

                Some(SharedDTO::Sections {
                    first: held.get(first)?.section.to_string(),
                    last: held.get(last)?.section.to_string(),
                })
            })
        }
        What::Scenes => {
            let (first, last) = scene_run?;
            sections.with_untracked(|held| {
                let in_order: Vec<&SceneId> = held
                    .as_ref()?
                    .iter()
                    .flat_map(|outlined| &outlined.scenes)
                    .collect();

                Some(SharedDTO::Scenes {
                    first: in_order.get(first)?.to_string(),
                    last: in_order.get(last)?.to_string(),
                })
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
    html::div()
        .class("choices")
        .role("group")
        .attr("aria-label", speech::said(named))
        .child(
            options
                .into_iter()
                .map(|(label, option)| {
                    html::button()
                        .r#type("button")
                        .attr("aria-pressed", move || is(choice.get(), option).to_string())
                        .on(ev::click, move |_| choice.set(option))
                        .child(speech::said(label))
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

    html::fieldset().class("what").child((
        html::legend()
            .class("label")
            .child(speech::said("share-what")),
        options
            .into_iter()
            .map(|(label, hint, option)| {
                html::label()
                    .class(move || {
                        if what.get() == option {
                            "what-option chosen"
                        } else {
                            "what-option"
                        }
                    })
                    .child((
                        html::input()
                            .r#type("radio")
                            .name("share-what")
                            .prop("checked", move || what.get() == option)
                            .on(ev::change, move |_| what.set(option)),
                        html::span().class("words").child((
                            html::span().class("named").child(speech::said(label)),
                            html::span().class("hint").child(speech::said(hint)),
                        )),
                    ))
            })
            .collect::<Vec<_>>(),
    ))
}

fn sections_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    let in_run = move |at: usize| {
        run.get()
            .is_some_and(|(first, last)| first <= at && at <= last)
    };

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
        html::p().class("hint").child(move || match run.get() {
            Some((first, last)) => {
                let mut told = FluentArgs::new();
                told.set("count", last - first + 1);

                speech::say_with("share-sections-chosen", &told)
            }
            None => speech::say("share-sections-none"),
        }),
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

/// The scenes in reading order under their sections, ticked as a run like the sections; a section's title is not ticked itself.
fn scenes_to_share(
    sections: LocalResource<Vec<OutlinedSection>>,
    names: LocalResource<HashMap<SceneId, String>>,
    run: RwSignal<Option<(usize, usize)>>,
) -> impl IntoView {
    let in_run = move |at: usize| {
        run.get()
            .is_some_and(|(first, last)| first <= at && at <= last)
    };

    (
        html::ul()
            .class("tree")
            .attr("aria-label", speech::said("share-scenes"))
            .child(move || {
                let named = names.get().unwrap_or_default();
                sections.get().map(|held| {
                    let mut at = 0;
                    held.iter()
                        .flat_map(|outlined| {
                            let next = at;
                            let between = move || next > 0 && in_run(next - 1) && in_run(next);
                            let heading = html::li()
                                .class(move || if between() { "heading in" } else { "heading" })
                                .style(("--depth", outlined.depth.to_string()))
                                .child(outlined.title.clone())
                                .into_any();
                            let scenes = outlined.scenes.iter().map(|scene| {
                                let here = at;
                                at += 1;

                                html::li()
                                    .class(move || if in_run(here) { "in" } else { "" })
                                    .style(("--depth", (outlined.depth + 1).to_string()))
                                    .child(
                                        html::label().child((
                                            html::input()
                                                .r#type("checkbox")
                                                .prop("checked", move || in_run(here))
                                                .on(ev::change, move |_| {
                                                    run.update(|chosen| {
                                                        *chosen = sharing::ticked(*chosen, here);
                                                    });
                                                }),
                                            html::span().child(
                                                named
                                                    .get(scene)
                                                    .cloned()
                                                    .unwrap_or_else(|| speech::say("scene-empty")),
                                            ),
                                        )),
                                    )
                                    .into_any()
                            });

                            std::iter::once(heading).chain(scenes).collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                })
            }),
        html::p().class("hint").child(move || match run.get() {
            Some((first, last)) => {
                let mut told = FluentArgs::new();
                told.set("count", last - first + 1);

                speech::say_with("share-scenes-chosen", &told)
            }
            None => speech::say("share-scenes-none"),
        }),
    )
}
