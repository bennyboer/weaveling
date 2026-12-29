use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::rebuilds::dialog;
use crate::rebuilds::model::RebuildsSummary;
use crate::rebuilds::service;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::networking::live::Subscription;
use crate::speech;

/// The rebuilds in the status bar of an operator: an icon while nothing is rebuilt,
/// a chip with how many lists are rebuilt while some are, and the dialog that shows them all.
/// Each time the rebuilds change, `told` counts up, so the dialog asks for them again.
#[derive(Clone, Copy)]
pub struct Rebuilds {
    summary: RwSignal<RebuildsSummary>,
    told: RwSignal<u64>,
    looking: RwSignal<bool>,
    let_in: Memo<bool>,
    account: Memo<Option<String>>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
}

impl Rebuilds {
    pub fn in_the_status_bar() -> Self {
        let session = expect_context::<CurrentSession>();
        let let_in = Memo::new(move |_| match session.state() {
            SignInState::SignedIn(account) => account.operator,
            SignInState::NoAccounts => true,
            _ => false,
        });
        let account = Memo::new(move |_| match session.state() {
            SignInState::SignedIn(account) => Some(account.account.to_string()),
            _ => None,
        });
        let rebuilds = Self {
            summary: RwSignal::new(RebuildsSummary::default()),
            told: RwSignal::new(0),
            looking: RwSignal::new(false),
            let_in,
            account,
            following: StoredValue::new_local(None),
        };

        Effect::new(move |_| {
            rebuilds.following.set_value(let_in.get().then(|| {
                Subscription::start(
                    "rebuilds",
                    &[],
                    move |_| rebuilds.ask(),
                    move || rebuilds.ask(),
                )
            }));
        });

        rebuilds
    }

    pub fn ask(self) {
        self.told.update(|told| *told += 1);
        task::spawn_local(async move {
            if let Ok(summary) = service::summary().await {
                _ = self.summary.try_set(summary);
            }
        });
    }

    /// Counts each time the rebuilds changed, for whoever shows them to ask again.
    pub fn told(self) -> u64 {
        self.told.get()
    }

    /// The account looking, to tell a rebuild it started from one another operator started.
    pub fn account(self) -> Option<String> {
        self.account.get()
    }

    fn running(self) -> usize {
        self.summary.with(|summary| summary.running)
    }

    fn is_looking(self) -> bool {
        self.looking.get()
    }

    fn start_looking(self) {
        self.looking.set(true);
    }

    pub fn stop_looking(self) {
        self.looking.set(false);
    }

    pub fn rebuild(self, list: String) {
        task::spawn_local(async move {
            if service::rebuild(&list).await.is_ok() {
                self.ask();
            }
        });
    }
}

impl Rebuilds {
    pub fn view(self) -> impl IntoView {
        (
            move || {
                self.let_in.get().then(|| {
                    let running = self.running();
                    html::button()
                        .r#type("button")
                        .class("rebuilds-chip")
                        .class(("running", running > 0))
                        .attr("aria-label", speech::said("rebuilds"))
                        .on(ev::click, move |_| self.start_looking())
                        .child((
                            icons::mark(Icon::Reload),
                            (running > 0).then(|| {
                                html::span().child(speech::say_with(
                                    "rebuilds-running",
                                    &[("count", running.into())],
                                ))
                            }),
                        ))
                })
            },
            move || self.is_looking().then(|| dialog::rebuilds_dialog(self)),
        )
    }
}
