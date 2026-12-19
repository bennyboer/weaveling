use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::feedback::pending::PendingHere;
use crate::icons;
use crate::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;

/// A flag beside a scene, or a section's heading, with comments not done yet on it, counting them;
/// it opens its feedback in the inspector. A section counts its own alone, as its scenes are flagged on their own.
pub(super) fn feedback_flag(inspected: Inspected, desk: WritingDesk) -> impl IntoView {
    let not_done = use_context::<PendingHere>();
    let told = match inspected {
        Inspected::Scene(_) => "feedback-flag",
        Inspected::Section(_) => "feedback-flag-section",
    };
    let inspected = StoredValue::new(inspected);
    let counted = Memo::new(move |_| {
        not_done.map_or(0, |not_done| {
            inspected.with_value(|inspected| match inspected {
                Inspected::Scene(scene) => not_done.on_scene(scene),
                Inspected::Section(section) => not_done.on_section(section),
            })
        })
    });

    move || {
        let count = counted.get();

        (count > 0).then(|| {
            let mut args = FluentArgs::new();
            args.set("count", count);
            let said = speech::say_with_args(told, &args);

            html::button()
                .r#type("button")
                .class("feedback-flag")
                .attr("aria-label", said.clone())
                .attr("title", said)
                .on(ev::click, move |_| {
                    desk.inspector.follow(inspected.get_value());
                    desk.inspector.drawer().open();
                })
                .child((
                    icons::mark(Icon::Comment),
                    html::span().child(count.to_string()),
                ))
        })
    }
}
