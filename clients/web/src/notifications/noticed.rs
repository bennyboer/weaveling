use leptos::IntoView;
use leptos::prelude::*;
use leptos::task;

use live_contract::FrameDTO;

use crate::blocking;
use crate::notifications::notice::{News, Notice};
use crate::notifications::service;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::{Versioned, WorkingCopies};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Intent {
    Dismiss,
}

/// The account's notices, as the bell holds them: the newest, and how many more are open than it holds.
/// It holds which notice's project is being asked about keeping from inviting again,
/// and what last failed.
#[derive(Clone, Copy)]
pub struct Noticed {
    open: WorkingCopies<String, News, Intent>,
    more: RwSignal<u64>,
    asking: RwSignal<Option<String>>,
    refused: Refused,
}

impl Noticed {
    pub fn following() -> Self {
        let refused = Refused::new();
        let noticed = Self {
            open: crate::notifications::noticed::dismissed_one_by_one(refused),
            more: RwSignal::new(0),
            asking: RwSignal::new(None),
            refused,
        };
        noticed.list();
        StoredValue::new_local(Subscription::start(
            "notifications",
            &[("mine", "true")],
            move |frame| noticed.heard(frame),
            move || noticed.list(),
        ));

        noticed
    }

    /// Reads the account's newest notices anew, and how many more there are.
    fn list(self) {
        let more = self.more;
        let reading = self.open.read_all(
            move || async move {
                let open = service::open().await?;
                more.set(crate::notifications::noticed::more_than(
                    open.count,
                    open.newest.len(),
                ));

                Ok(open.newest.into_iter().map(held).collect())
            },
            None,
        );
        task::spawn_local(async move {
            _ = reading.await;
        });
    }

    /// Takes in the one notice a frame tells of, read alone; any other change reads the notices anew.
    /// A notice no longer there goes, and where more wait than are held, the notices are read anew to bring them in.
    fn heard(self, frame: FrameDTO) {
        let told_of = crate::notifications::noticed::notice_told_of(&frame).map(str::to_owned);
        let Some(notice) = told_of.filter(|_| untrack(|| self.open.is_read())) else {
            return self.list();
        };
        let reading = self.open.read_again(&notice);
        task::spawn_local(async move {
            match reading.await {
                Ok(()) => {}
                Err(ApiError::NotFound(_)) => self.gone(&notice),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    /// Lets a notice go that is no longer there, and brings in one waiting behind it, if any.
    fn gone(self, notice: &String) {
        self.open.forget(notice);
        if self.more.get_untracked() > 0 {
            self.list();
        }
    }

    pub fn notices(self) -> Vec<Notice> {
        self.open.shown().into_iter().map(Notice::News).collect()
    }

    /// How many more notices are open than the bell holds.
    pub fn more(self) -> u64 {
        self.more.get()
    }

    /// What was refused last, shown while it is there.
    pub fn refused(self) -> impl IntoView {
        self.refused.shown()
    }

    pub(super) fn dismiss(self, notice: String) {
        self.refused.clear();
        self.asking.set(None);
        let ending = self.open.ending(&notice, Intent::Dismiss);
        task::spawn_local(async move {
            ending.await;
        });
    }

    pub(super) fn ask_about_blocking(self, notice: String) {
        self.asking.set(Some(notice));
    }

    /// Whether the notice asks in place of its Dismiss about keeping its project from inviting again.
    pub(super) fn asking_about_blocking(self, notice: &String) -> bool {
        self.asking.with(|asking| asking.as_ref() == Some(notice))
    }

    pub(super) fn back_from_blocking(self) {
        self.asking.set(None);
    }

    /// Keeps the notice's project from inviting again, then dismisses the notice.
    pub(super) fn block_and_dismiss(self, notice: String, project: String) {
        self.refused.clear();
        self.asking.set(None);
        task::spawn_local(async move {
            match blocking::service::block_inviting_by(&project).await {
                Ok(()) => self.dismiss(notice),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    pub(super) fn dismissing(self, notice: &String) -> Option<&'static str> {
        self.open.unanswered_on(notice).then_some("true")
    }
}

/// The account's notices, each dismissed through its own working copy;
/// one already gone counts as dismissed.
fn dismissed_one_by_one(refused: Refused) -> WorkingCopies<String, News, Intent> {
    WorkingCopies::new(
        move |id: String, on: News, intent: Intent| async move {
            match intent {
                Intent::Dismiss => match service::dismiss(&id, on.version).await {
                    Ok(()) | Err(ApiError::NotFound(_)) => {}
                    Err(failed) => return Err(failed),
                },
            }

            Ok(on)
        },
        move |id: String| async move { service::one(&id).await },
        move |failure| refused.tell(failure),
    )
}

impl Versioned for News {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<News> for Intent {
    fn lay_over(&self, _: &mut News) {}

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        (self == earlier).then(|| self.clone())
    }
}

fn held(news: News) -> (String, News) {
    (news.id.clone(), news)
}

/// The notice a frame tells of, if it tells of one rather than of a project its notices left with.
fn notice_told_of(frame: &FrameDTO) -> Option<&str> {
    frame
        .of
        .as_deref()
        .filter(|of| of.starts_with(NOTICE_ID_PREFIX))
}

const NOTICE_ID_PREFIX: &str = "notice_";

/// How many more notices are open than are held.
fn more_than(count: u64, held: usize) -> u64 {
    count.saturating_sub(u64::try_from(held).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;

    use super::*;
    use crate::members::listed::Role;
    use crate::notifications::notice::Told;
    use crate::shared::networking::working_copy::Intent as _;

    fn a_role_changed() -> News {
        held(News {
            id: "notice_1".to_owned(),
            version: 1,
            noted_at: datetime!(2026-10-30 09:00 UTC),
            project_name: Some("Shared".to_owned()),
            by: Some("account_ada".to_owned()),
            by_name: Some("Ada Lovelace".to_owned()),
            by_a_guest: false,
            told: Told::RoleChanged { role: Role::Author },
        })
        .1
    }

    fn a_frame_of(of: Option<&str>) -> FrameDTO {
        FrameDTO {
            of: of.map(str::to_owned),
            version: 2,
            at: None,
            event: serde_json::Value::Null,
        }
    }

    #[test]
    fn a_frame_tells_of_a_notice_only_by_its_id() {
        // expect: a notice's id is told of, a project's or none is not
        assert_eq!(
            notice_told_of(&a_frame_of(Some("notice_1"))),
            Some("notice_1")
        );
        assert_eq!(notice_told_of(&a_frame_of(Some("project_1"))), None);
        assert_eq!(notice_told_of(&a_frame_of(None)), None);
    }

    #[test]
    fn more_notices_wait_than_are_held_only_where_more_are_counted() {
        // expect: what is counted beyond what is held, never fewer than none
        assert_eq!(more_than(51, 50), 1);
        assert_eq!(more_than(3, 3), 0);
        assert_eq!(more_than(2, 3), 0);
    }

    #[test]
    fn a_dismissal_on_its_way_changes_nothing_shown() {
        // given: a notice not yet dismissed
        let noted = a_role_changed();

        // when: its dismissal is laid over it
        let mut shown = noted.clone();
        Intent::Dismiss.lay_over(&mut shown);

        // then: it shows as it was
        assert_eq!(shown, noted);
    }
}
