use std::future::Future;

use fluent_bundle::FluentArgs;
use leptos::html::{self, Input};
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev};
use quotation::QuotationMarks;
use scenes_contract::QuotationRestylingDTO;

use crate::act::{Act, Here};
use crate::dialog;
use crate::icons;
use crate::icons::Icon;
use crate::live::Subscription;
use crate::members::roles::Roles;
use crate::problem::Refused;
use crate::projects::details_form;
use crate::projects::details_form::DetailsDraft;
use crate::projects::intent::Intent;
use crate::projects::model::{DescribedProject, ProjectId, Version};
use crate::projects::open_project::OpenProject;
use crate::scenes::restyling::Restyled;
use crate::scenes::service as scenes;
use crate::speech;
use crate::speech::Speech;
use live_contract::FrameDTO;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Editing,
    Confirming {
        from: QuotationMarks,
        to: QuotationMarks,
    },
    Restyling {
        to: QuotationMarks,
    },
}

pub fn project_details(project: ProjectId) -> impl IntoView {
    let open_project = expect_context::<OpenProject>();
    let changing = RwSignal::new(false);

    (
        html::button()
            .r#type("button")
            .class("project-details-button")
            .attr("aria-label", speech::said("project-details"))
            .attr("title", speech::said("project-details"))
            .disabled(move || open_project.described().is_none())
            .on(ev::click, move |_| changing.set(true))
            .child(icons::mark(Icon::Cogwheel)),
        move || {
            changing
                .get()
                .then(|| untrack(|| open_project.described()))
                .flatten()
                .map(|known| {
                    DetailsChange::of(project.clone(), known, changing, open_project).view()
                })
        },
    )
}

/// The change of a project's details in its dialog: the details as drafted, what was refused,
/// and whether the change is edited, confirmed for new quotation marks, or followed while the
/// scenes are restyled. Only an owner may save it.
#[derive(Clone, Copy)]
struct DetailsChange {
    project: StoredValue<ProjectId>,
    known: StoredValue<DescribedProject>,
    draft: DetailsDraft,
    title: NodeRef<Input>,
    owning: Memo<bool>,
    refused: Refused,
    stage: RwSignal<Stage>,
    restyled: RwSignal<Restyled>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
    saving: Act<()>,
    changing: RwSignal<bool>,
    open_project: OpenProject,
}

impl DetailsChange {
    fn of(
        project: ProjectId,
        known: DescribedProject,
        changing: RwSignal<bool>,
        open_project: OpenProject,
    ) -> Self {
        let roles = expect_context::<Roles>();
        let owned = project.to_string();
        let change = Self {
            project: StoredValue::new(project),
            draft: DetailsDraft::of(RwSignal::new(known.name.clone()), &known.details),
            known: StoredValue::new(known),
            title: NodeRef::new(),
            owning: Memo::new(move |_| roles.owns(&owned)),
            refused: Refused::new(),
            stage: RwSignal::new(Stage::Editing),
            restyled: RwSignal::new(Restyled::Waiting),
            following: StoredValue::new_local(None),
            saving: Act::new(|(), _: Here| async {}),
            changing,
            open_project,
        };

        Self {
            saving: Act::new(move |(), _: Here| change.saved()),
            ..change
        }
    }

    /// Saves the name and then the details; where the quotation marks changed, the restyling of the
    /// scenes is followed, and otherwise the dialog closes.
    fn saved(self) -> impl Future<Output = ()> + use<> {
        let name = self.draft.title.get_untracked().trim().to_owned();
        let details = self.draft.details();
        let project = self.project.get_value();
        let before = self.known.get_value();
        let (from, to) = (before.details.quotation_marks(), details.quotation_marks());

        async move {
            let renamed = match name == before.name {
                true => Ok(()),
                false => {
                    self.open_project
                        .intended(&project, Intent::Rename { name })
                        .await
                }
            };
            let changed = match renamed {
                Ok(()) => {
                    let seen = before.details;
                    self.open_project
                        .intended(&project, Intent::ChangeDetails { details, seen })
                        .await
                }
                Err(failure) => Err(failure),
            };

            if let Err(failure) = changed {
                self.refused.tell(failure);
                self.stage.set(Stage::Editing);
            } else if from == to {
                self.close();
            } else {
                self.restyle(project, before.version, to);
            }
        }
    }

    /// Follows the restyling of the scenes to the new quotation marks.
    fn restyle(self, project: ProjectId, before: Version, to: QuotationMarks) {
        let saved_against = self.open_project.details_built_on().unwrap_or(before);
        self.stage.set(Stage::Restyling { to });
        let followed =
            crate::projects::project_details::follow(project, saved_against, self.restyled);
        self.following.set_value(Some(followed));
    }

    /// Saves what is drafted; new quotation marks are first asked to be confirmed.
    fn save(self, confirmed: bool) {
        if self.draft.title.get_untracked().trim().is_empty() {
            return;
        }
        let from = self
            .known
            .with_value(|before| before.details.quotation_marks());
        let to = self.draft.details().quotation_marks();
        if from != to && !confirmed {
            self.stage.set(Stage::Confirming { from, to });
            return;
        }
        self.saving.start(());
    }

    fn back_to_editing(self) {
        self.stage.set(Stage::Editing);
    }

    fn close(self) {
        self.changing.set(false);
    }

    fn view(self) -> impl IntoView {
        dialog::modal(
            Signal::derive(speech::said("project-details")),
            "project-details",
            move || self.close(),
            move || match self.stage.get() {
                Stage::Editing => self.editing().into_any(),
                Stage::Confirming { from, to } => self.confirming(from, to).into_any(),
                Stage::Restyling { to } => {
                    crate::projects::project_details::restyling(to, self.restyled, self.changing)
                        .into_any()
                }
            },
        )
    }

    /// The fields, what was refused, and saving them, which only an owner may.
    fn editing(self) -> impl IntoView {
        (
            html::fieldset()
                .class("details-fields")
                .prop("disabled", move || !self.owning.get())
                .child(details_form::details_fields(
                    self.draft,
                    self.title,
                    move || self.refused.clear(),
                    move || self.save(false),
                )),
            self.refused.shown(),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.close())
                    .child(speech::said("project-details-cancel")),
                move || {
                    self.owning.get().then(|| {
                        html::button()
                            .r#type("button")
                            .class("primary")
                            .disabled(move || self.draft.title.get().trim().is_empty())
                            .attr("aria-busy", move || self.saving.busy())
                            .on(ev::click, move |_| self.save(false))
                            .child(speech::said("project-details-save"))
                    })
                },
            )),
        )
    }

    /// What changing the quotation marks does to the scenes, asked before it is done.
    fn confirming(self, from: QuotationMarks, to: QuotationMarks) -> impl IntoView {
        let speech = expect_context::<Speech>();

        (
            html::p().child(move || {
                let mut args = FluentArgs::new();
                args.set("from", from.shown());
                args.set("to", to.shown());

                speech.say_with_args("project-details-changing-the-marks", &args)
            }),
            html::div().class("dialog-actions").child((
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.back_to_editing())
                    .child(speech::said("project-details-back")),
                html::button()
                    .r#type("button")
                    .class("primary")
                    .attr("aria-busy", move || self.saving.busy())
                    .on(ev::click, move |_| self.save(true))
                    .child(speech::said("project-details-change-the-marks")),
            )),
        )
    }
}

fn restyling(
    to: QuotationMarks,
    restyled: RwSignal<Restyled>,
    changing: RwSignal<bool>,
) -> impl IntoView {
    let speech = expect_context::<Speech>();

    (
        html::p().attr("aria-live", "polite").child(move || {
            let mut args = FluentArgs::new();
            match restyled.get() {
                Restyled::Waiting => speech.say("restyling-waiting"),
                Restyled::Running { done, total } => {
                    args.set("done", done);
                    args.set("total", total);

                    speech.say_with_args("restyling-running", &args)
                }
                Restyled::Finished => {
                    args.set("marks", to.shown());

                    speech.say_with_args("restyling-finished", &args)
                }
            }
        }),
        html::progress()
            .class("restyling")
            .attr("aria-label", speech::said("restyling"))
            .attr("max", move || shown_on_the_bar(restyled.get()).1)
            .attr("value", move || shown_on_the_bar(restyled.get()).0),
        html::div().class("dialog-actions").child(
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| changing.set(false))
                .child(speech::said("restyling-close")),
        ),
    )
}

/// How far the restyling has come, as the value and the most of the bar showing it.
fn shown_on_the_bar(restyled: Restyled) -> (Option<String>, String) {
    match restyled {
        Restyled::Waiting => (None, "1".to_owned()),
        Restyled::Running { done, total } => (Some(done.to_string()), total.max(1).to_string()),
        Restyled::Finished => (Some("1".to_owned()), "1".to_owned()),
    }
}

fn follow(
    project: ProjectId,
    saved_against: Version,
    restyled: RwSignal<Restyled>,
) -> Subscription {
    let asked = project.clone();

    Subscription::start(
        "quotation-restylings",
        &[("project", project.to_string().as_str())],
        move |told: FrameDTO| {
            if let Ok(found) = serde_json::from_value::<QuotationRestylingDTO>(told.event) {
                let found = crate::scenes::restyling::standing(Some(found.into()), saved_against);
                _ = restyled.try_update(|held| *held = held.advanced_to(found));
            }
        },
        move || {
            let project = asked.clone();
            task::spawn_local(async move {
                if let Ok(found) = scenes::quotation_restyling(&project).await {
                    let found = crate::scenes::restyling::standing(found, saved_against);
                    _ = restyled.try_update(|held| *held = held.advanced_to(found));
                }
            });
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_shows_how_far_the_restyling_has_come() {
        // expect: waiting, the bar has no value yet
        assert_eq!(shown_on_the_bar(Restyled::Waiting), (None, "1".to_owned()));
        // and: running, it shows the scenes done of all
        assert_eq!(
            shown_on_the_bar(Restyled::Running { done: 2, total: 5 }),
            (Some("2".to_owned()), "5".to_owned())
        );
        // and: running on no scenes, it never shows a bar of nothing
        assert_eq!(
            shown_on_the_bar(Restyled::Running { done: 0, total: 0 }),
            (Some("0".to_owned()), "1".to_owned())
        );
        // and: finished, it is full
        assert_eq!(
            shown_on_the_bar(Restyled::Finished),
            (Some("1".to_owned()), "1".to_owned())
        );
    }
}
