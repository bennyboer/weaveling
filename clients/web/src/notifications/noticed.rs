use leptos::IntoView;
use leptos::prelude::*;
use leptos::task;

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

/// The account's notices, as the bell holds them.
/// It holds which notice's project is being asked about keeping from inviting again,
/// and what last failed.
#[derive(Clone, Copy)]
pub struct Noticed {
    open: WorkingCopies<String, News, Intent>,
    asking: RwSignal<Option<String>>,
    refused: Refused,
}

impl Noticed {
    pub fn following() -> Self {
        let refused = Refused::new();
        let noticed = Self {
            open: crate::notifications::noticed::dismissed_one_by_one(refused),
            asking: RwSignal::new(None),
            refused,
        };
        noticed.list();
        StoredValue::new_local(Subscription::start(
            "notifications",
            &[("mine", "true")],
            move |_| noticed.list(),
            move || noticed.list(),
        ));

        noticed
    }

    /// Reads the account's notices anew.
    fn list(self) {
        let reading = self.open.read_all(
            || async { Ok(service::open().await?.into_iter().map(held).collect()) },
            None,
        );
        task::spawn_local(async move {
            _ = reading.await;
        });
    }

    pub fn notices(self) -> Vec<Notice> {
        self.open.shown().into_iter().map(Notice::News).collect()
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
        move |id: String| async move {
            service::open()
                .await?
                .into_iter()
                .find(|news| news.id == id)
                .map(|news| held(news).1)
                .ok_or(ApiError::NotFound("notice"))
        },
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
            told: Told::RoleChanged { role: Role::Author },
        })
        .1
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
