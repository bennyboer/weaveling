use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::service as accounts;
use crate::accounts::service::Answer;
use crate::blocking;
use crate::invitations::model::InvitationId;
use crate::invitations::service;
use crate::invitations::to_you::InvitationToYou;
use crate::notifications::notice::Notice;
use crate::projects::model::ProjectId;
use crate::shared::browser::moment;
use crate::shared::components::avatar;
use crate::shared::components::quiet_note::QuietNote;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::{Versioned, WorkingCopies};
use crate::speech;
use crate::speech::Speech;

#[derive(Debug, Clone, PartialEq, Eq)]
struct HeldInvitation {
    invitation: InvitationToYou,
    answering: Option<Answer>,
    turn: u64,
}

/// The invitations to the account, as the bell holds them.
/// It holds which invitation's declining is being asked about, whether its project is then blocked
/// from inviting again, and what last failed.
#[derive(Clone, Copy)]
pub struct Invited {
    mine: WorkingCopies<InvitationId, HeldInvitation, Answer>,
    asking: RwSignal<Option<InvitationId>>,
    blocking: RwSignal<bool>,
    refused: Refused,
    turns: StoredValue<u64>,
}

impl Invited {
    pub fn following() -> Self {
        let turns = StoredValue::new(0);
        let refused = Refused::new();
        let invited = Self {
            mine: crate::notifications::invited::answered_one_by_one(turns, refused),
            asking: RwSignal::new(None),
            blocking: RwSignal::new(false),
            refused,
            turns,
        };
        invited.list();
        StoredValue::new_local(Subscription::start(
            "invitations",
            &[("mine", "true")],
            move |_| invited.list(),
            move || invited.list(),
        ));

        invited
    }

    /// Reads the invitations to the account anew, each at a newer turn.
    fn list(self) {
        let turn = next_turn(self.turns);
        let reading = self.mine.read_all(
            move || async move {
                Ok(service::mine()
                    .await?
                    .into_iter()
                    .map(|invitation| held(invitation, turn))
                    .collect())
            },
            None,
        );
        task::spawn_local(async move {
            _ = reading.await;
        });
    }

    pub fn notices(self) -> Vec<Notice> {
        self.mine
            .shown()
            .into_iter()
            .map(|held| Notice::Invitation(held.invitation))
            .collect()
    }

    /// What was refused last, shown while it is there.
    pub fn refused(self) -> impl IntoView {
        self.refused.shown()
    }

    fn answer(self, id: InvitationId, given: Answer) {
        self.refused.clear();
        self.asking.set(None);
        let ending = self.mine.ending(&id, given);
        task::spawn_local(async move {
            ending.await;
        });
    }

    fn ask_about_declining(self, id: InvitationId) {
        self.blocking.set(false);
        self.asking.set(Some(id));
    }

    /// Declines the invitation, blocking its project from inviting again first where that was ticked.
    fn decline(self, id: InvitationId, project: ProjectId) {
        if !self.blocking.get_untracked() {
            return self.answer(id, Answer::Decline);
        }
        self.refused.clear();
        self.asking.set(None);
        task::spawn_local(async move {
            match blocking::service::block_inviting_by(project.as_str()).await {
                Ok(()) => self.answer(id, Answer::Decline),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    fn busy_on(self, id: &InvitationId, given: Answer) -> Option<&'static str> {
        self.mine
            .shown_one(id)
            .is_some_and(|held| held.answering == Some(given))
            .then_some("true")
    }
}

/// The invitations to the account, each answered through its own working copy;
/// an answer that lands is told in a quiet note.
fn answered_one_by_one(
    turns: StoredValue<u64>,
    refused: Refused,
) -> WorkingCopies<InvitationId, HeldInvitation, Answer> {
    let (note, speech) = (expect_context::<QuietNote>(), expect_context::<Speech>());

    WorkingCopies::new(
        move |id: InvitationId, on: HeldInvitation, given: Answer| async move {
            accounts::answer_invitation(&id, given).await?;
            note.tell(speech.say_with(
                match given {
                    Answer::Accept => "notice-invitation-joined",
                    Answer::Decline => "notice-invitation-declined",
                },
                &[("project", project_named(&on.invitation, speech).into())],
            ));

            Ok(answered(on, given, next_turn(turns)))
        },
        move |id: InvitationId| {
            let turn = next_turn(turns);

            async move {
                service::mine()
                    .await?
                    .into_iter()
                    .find(|invitation| invitation.id == id)
                    .map(|invitation| held(invitation, turn).1)
                    .ok_or(ApiError::NotFound("invitation"))
            }
        },
        move |failure| refused.tell(failure),
    )
}

impl Versioned for HeldInvitation {
    fn version(&self) -> u64 {
        self.turn
    }
}

impl working_copy::Intent<HeldInvitation> for Answer {
    fn lay_over(&self, on: &mut HeldInvitation) {
        on.answering = Some(*self);
    }

    fn merged_after(&self, _: &Self) -> Option<Self> {
        None
    }
}

fn next_turn(turns: StoredValue<u64>) -> u64 {
    turns
        .try_update_value(|turn| {
            *turn += 1;
            *turn
        })
        .unwrap_or_default()
}

fn held(invitation: InvitationToYou, turn: u64) -> (InvitationId, HeldInvitation) {
    (
        invitation.id.clone(),
        HeldInvitation {
            invitation,
            answering: None,
            turn,
        },
    )
}

fn answered(on: HeldInvitation, given: Answer, turn: u64) -> HeldInvitation {
    HeldInvitation {
        answering: Some(given),
        turn,
        ..on
    }
}

/// An invitation in the bell: who invites, into what and as what, until when, with Join and Decline.
/// Declining asks first, in place, whether the project may invite the account again.
pub fn row(invited: Invited, invitation: InvitationToYou) -> impl IntoView {
    let speech = expect_context::<Speech>();
    let lead = match &invitation.invited_by {
        Some(by) => avatar::avatar(by, Some(by), None).into_any(),
        None => crate::notifications::notice_row::marked("quiet"),
    };
    let until = invitation.until;
    let until = move || {
        speech.say_with(
            "notice-invitation-until",
            &[("day", moment::human_day(until).into())],
        )
    };
    let id = StoredValue::new(invitation.id.clone());
    let project = StoredValue::new(invitation.project.clone());
    let said = move || {
        crate::notifications::names_set_apart::emphasised(&crate::notifications::invited::said(
            &invitation,
            speech,
        ))
    };
    let asked = Memo::new(move |_| {
        id.with_value(|id| invited.asking.with(|asking| asking.as_ref() == Some(id)))
    });

    html::li().class("notice").child((
        lead,
        html::div().class("body").child((
            html::p().class("said").child(said),
            html::p().class("when").child(until),
            move || {
                if asked.get() {
                    crate::notifications::invited::declining(invited, id, project).into_any()
                } else {
                    crate::notifications::invited::answers(invited, id).into_any()
                }
            },
        )),
    ))
}

/// What an invitation says: into which project, as what, and by whom where it is known.
fn said(invitation: &InvitationToYou, speech: Speech) -> String {
    let project = invitation.project_name.as_deref().map_or_else(
        || speech.say("notice-invitation-unnamed-project"),
        crate::notifications::names_set_apart::named,
    );
    let role = invitation.role.named();
    match &invitation.invited_by {
        Some(by) => speech.say_with(
            "notice-invitation-by",
            &[
                ("project", project.into()),
                ("role", role.into()),
                (
                    "by",
                    crate::notifications::names_set_apart::named(by).into(),
                ),
            ],
        ),
        None => speech.say_with(
            "notice-invitation",
            &[("project", project.into()), ("role", role.into())],
        ),
    }
}

fn answers(invited: Invited, id: StoredValue<InvitationId>) -> impl IntoView {
    html::div().class("answers").child((
        html::button()
            .r#type("button")
            .class("act primary")
            .attr("aria-busy", move || {
                id.with_value(|id| invited.busy_on(id, Answer::Accept))
            })
            .on(ev::click, move |_| {
                invited.answer(id.get_value(), Answer::Accept)
            })
            .child(speech::said("notice-invitation-join")),
        html::button()
            .r#type("button")
            .class("act")
            .attr("aria-busy", move || {
                id.with_value(|id| invited.busy_on(id, Answer::Decline))
            })
            .on(ev::click, move |_| {
                invited.ask_about_declining(id.get_value())
            })
            .child(speech::said("notice-invitation-decline")),
    ))
}

/// What the row shows in place of its answers while declining is asked about:
/// whether the project may invite again, unticked, then declining or going back.
fn declining(
    invited: Invited,
    id: StoredValue<InvitationId>,
    project: StoredValue<ProjectId>,
) -> impl IntoView {
    html::div().class("declining").child((
        html::p()
            .class("asked")
            .child(speech::said("notice-invitation-decline-asked")),
        html::label().class("check").child((
            html::input()
                .r#type("checkbox")
                .prop("checked", move || invited.blocking.get())
                .on(ev::change, move |event| {
                    invited.blocking.set(event_target_checked(&event))
                }),
            html::span().child(speech::said("notice-block-project")),
        )),
        html::div().class("answers").child((
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    invited.decline(id.get_value(), project.get_value())
                })
                .child(speech::said("notice-invitation-decline")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| invited.asking.set(None))
                .child(speech::said("notice-back")),
        )),
    ))
}

fn project_named(invitation: &InvitationToYou, speech: Speech) -> String {
    invitation
        .project_name
        .clone()
        .unwrap_or_else(|| speech.say("notice-invitation-unnamed-project"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::members::listed::Role;
    use crate::shared::networking::working_copy::Intent as _;

    fn an_invitation_to_shared() -> HeldInvitation {
        held(
            InvitationToYou {
                id: InvitationId::from("invitation_7".to_owned()),
                project: ProjectId::from("project_1".to_owned()),
                project_name: Some("Shared".to_owned()),
                role: Role::Author,
                invited_by: Some("Grace".to_owned()),
                until: time::macros::datetime!(2026-11-05 08:00 UTC),
            },
            1,
        )
        .1
    }

    #[test]
    fn an_answer_on_its_way_marks_the_invitation_with_it() {
        // given: an invitation not yet answered
        let open = an_invitation_to_shared();

        // when: joining it is laid over it
        let mut shown = open.clone();
        Answer::Accept.lay_over(&mut shown);

        // then: it is marked as being joined, the rest as it was
        assert_eq!(shown.answering, Some(Answer::Accept));
        assert_eq!(shown.invitation, open.invitation);
    }

    #[test]
    fn an_answer_landed_stands_on_a_newer_turn() {
        // when: declining an invitation read in turn one is answered in turn two
        let answered = answered(an_invitation_to_shared(), Answer::Decline, 2);

        // then: it is declined, at the newer turn
        assert_eq!(answered.answering, Some(Answer::Decline));
        assert_eq!(answered.version(), 2);
    }

    #[test]
    fn answers_are_never_merged() {
        // expect: a second answer is sent on its own, as each is heard of
        assert_eq!(Answer::Decline.merged_after(&Answer::Accept), None);
        assert_eq!(Answer::Accept.merged_after(&Answer::Accept), None);
    }
}
