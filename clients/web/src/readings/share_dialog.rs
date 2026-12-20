use std::collections::HashMap;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::NavigateOptions;
use leptos_router::hooks;
use time::{Date, OffsetDateTime, UtcOffset};

use crate::projects::model::ProjectId;
use crate::readings::chosen_to_share::{Chosen, What};
use crate::readings::model::OutlinedSection;
use crate::readings::reading_copies::ReadingCopyId;
use crate::readings::service;
use crate::readings::service::CopyToMake;
use crate::readings::share_with::{Asked, Whom};
use crate::readings::sharing::ChosenAtFirst;
use crate::scenes::model::SceneId;
use crate::scenes::service as scenes;
use crate::shared::browser::route;
use crate::shared::components::dialog;
use crate::shared::components::quiet_note::QuietNote;
use crate::shared::components::wizard;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// The steps a reading copy is made in, one after the other, so each fits a phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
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
        let making = ShareDialog::making(MakingFrom {
            slug: StoredValue::new(slug),
            sections,
            chosen,
            whom,
            failed,
            close,
        });
        crate::readings::chosen_to_share::chosen_once_known(at_first, sections, chosen);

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
    fn making(from: MakingFrom) -> Act {
        let MakingFrom {
            slug,
            sections,
            chosen,
            whom,
            failed,
            close,
        } = from;
        let note = expect_context::<QuietNote>();
        let navigate = hooks::use_navigate();

        Act::new(move |(), here_still: Here| {
            let navigate = navigate.clone();
            let shared = sections
                .with_untracked(|held| chosen.to_shared_dto(held.as_deref().unwrap_or_default()));
            let named = chosen.name.get_untracked();
            let (open_until, deleted_on) = chosen.times.get_untracked();
            let asked = whom.asked();

            async move {
                let Some(shared) = shared else {
                    return;
                };
                let made = crate::readings::share_dialog::made_and_shared(
                    CopyToMake {
                        project: route::project_id(&slug.get_value()),
                        name: named.trim().to_owned(),
                        shared,
                        open_until,
                        deleted_on,
                    },
                    asked,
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
            crate::readings::what_to_share::what_to_share(what),
            move || match what.get() {
                What::Book => None,
                What::Sections => Some(
                    crate::readings::what_to_share::sections_to_share(
                        self.sections,
                        self.chosen.run,
                    )
                    .into_any(),
                ),
                What::Scenes => Some(
                    crate::readings::what_to_share::scenes_to_share(
                        self.sections,
                        self.names,
                        self.chosen.scene_run,
                    )
                    .into_any(),
                ),
            },
            html::label().class("field").child((
                html::span()
                    .class("label")
                    .child(speech::said("share-name")),
                html::input()
                    .r#type("text")
                    .attr(
                        "aria-invalid",
                        crate::shared::components::forms::invalid_when(
                            self.failed,
                            crate::readings::copy_renaming::NAME_REFUSED,
                        ),
                    )
                    .prop("value", move || name.get())
                    .on(ev::input, move |event| name.set(event_target_value(&event))),
            )),
        )
    }

    fn how_long_step(self) -> impl IntoView {
        (
            crate::readings::how_long_shared::how_long_open(
                self.chosen.open,
                self.today,
                self.chosen.times,
            ),
            crate::readings::how_long_shared::how_long_kept(
                self.chosen.kept,
                self.today,
                self.chosen.times,
            ),
        )
    }

    fn who_step(self) -> impl IntoView {
        (
            crate::readings::share_summary::summed_up(self.chosen, self.step),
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
                (true, count) => speech::say_with(
                    "share-make-and-invite",
                    &[("count", count.to_string().into())],
                ),
            })
    }
}

/// What making a copy needs of the dialog: the project, the work's sections, what is chosen and whom it is
/// shared with, where a failure is told, and how the dialog closes.
struct MakingFrom {
    slug: StoredValue<String>,
    sections: LocalResource<Vec<OutlinedSection>>,
    chosen: Chosen,
    whom: Whom,
    failed: Refused,
    close: Callback<()>,
}

/// The sections of a project's live work, as a copy is chosen from them.
fn sections_in(project: StoredValue<ProjectId>) -> LocalResource<Vec<OutlinedSection>> {
    LocalResource::new(move || {
        let project = project.get_value();

        async move { service::live_outline(&project).await.unwrap_or_default() }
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
    copy: CopyToMake,
    asked: Option<Asked>,
) -> Result<(ReadingCopyId, Option<String>), ApiError> {
    let made = service::make_copy(copy).await?;
    let invited = match asked {
        Some(asked) => Some(crate::readings::share_with::invited_into(&made.id, asked).await),
        None => None,
    };

    Ok((made.id, invited))
}
