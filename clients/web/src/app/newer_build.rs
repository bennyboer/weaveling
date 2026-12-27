use std::sync::Arc;
use std::time::Duration;

use leptos::prelude::*;

use crate::shared::components::toasts::{Answer, Kind, Toasts};
use crate::shared::networking::unsent::Unsent;
use crate::speech::Speech;

/// How often a reload asked for looks again whether everything reached the server.
const SETTLED_LOOKED_AT_EVERY: Duration = Duration::from_millis(250);

/// The build of the client this page runs, as its page names it, and when the build was made,
/// in seconds since the epoch.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Build {
    name: String,
    built_at: u64,
}

/// Offers a reload once the server greets the live socket with a newer build than this page runs.
/// The offer comes once a tab: put off for later, it does not come again.
/// A page that names no build of its own, as while developing, is offered nothing.
pub fn offering_a_newer_build() {
    let Some(own) = crate::app::newer_build::own_build() else {
        return;
    };
    let toasts = expect_context::<Toasts>();
    let speech = expect_context::<Speech>();
    let unsent = expect_context::<Unsent>();
    let offered = StoredValue::new(false);

    crate::shared::networking::live::when_greeted(move |name, built_at| {
        let served = Build { name, built_at };
        if offered.get_value() || !crate::app::newer_build::is_newer(&served, &own) {
            return;
        }
        offered.set_value(true);
        toasts.raise(
            Kind::Update,
            Arc::new(move || speech.say("updated-note")),
            Some(Answer {
                label: Arc::new(move || speech.say("updated-reload")),
                chosen: Arc::new(move || crate::app::newer_build::reloaded_once_settled(unsent)),
            }),
        );
    });
}

/// The build the page names in its `weaveling-build` meta element.
fn own_build() -> Option<Build> {
    // TODO served-greeting: the instance writes this element into the page in the next slice
    let named = document()
        .query_selector("meta[name=weaveling-build]")
        .ok()??;

    Some(Build {
        name: named.get_attribute("content")?,
        built_at: named.get_attribute("data-built-at")?.parse().ok()?,
    })
}

/// Whether the build served is another one than this page runs, and a later one.
/// While a deployment replaces one instance after the other, a socket may reach one still on the earlier build,
/// which is no reason to reload.
fn is_newer(served: &Build, own: &Build) -> bool {
    served.name != own.name && served.built_at > own.built_at
}

/// Reloads the page as soon as nothing is on its way to the server any more.
/// It waits in a task of its own, as the toast it was chosen in goes at once, and with it its timers.
fn reloaded_once_settled(unsent: Unsent) {
    leptos::task::spawn_local(async move {
        while unsent.any() {
            crate::shared::networking::asking::paused(SETTLED_LOOKED_AT_EVERY).await;
        }
        _ = window().location().reload();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(name: &str, built_at: u64) -> Build {
        Build {
            name: name.to_owned(),
            built_at,
        }
    }

    #[test]
    fn only_another_build_made_later_is_newer() {
        // given: the build this page runs
        let own = build("aaaa", 1_000);

        // expect: another build made later is newer
        assert!(is_newer(&build("bbbb", 2_000), &own));
        // and: the same build is not, whenever it was made
        assert!(!is_newer(&build("aaaa", 2_000), &own));
        // and: another build made earlier is not, as an instance not yet replaced serves it
        assert!(!is_newer(&build("cccc", 500), &own));
        // and: another build made at the same time is not
        assert!(!is_newer(&build("dddd", 1_000), &own));
    }
}
