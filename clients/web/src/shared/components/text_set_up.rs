use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::readings::switcher;
use crate::shared::browser::kept;
use crate::speech;

const PANEL: &str = "reading-set-up";

/// One way the text may be set, its options each named in the catalogue, kept per device under a key of its own.
#[derive(Clone, Copy)]
struct Setting {
    view: &'static str,
    named: &'static str,
    options: &'static [&'static str],
    usual: &'static str,
    chosen: RwSignal<&'static str>,
}

impl Setting {
    fn kept(
        view: &'static str,
        named: &'static str,
        options: &'static [&'static str],
        usual: &'static str,
    ) -> Self {
        let kept_as = format!("weaveling.{view}.{named}");
        let recalled = crate::shared::components::text_set_up::recalled_among(
            kept::recall(&kept_as),
            options,
            usual,
        );

        Self {
            view,
            named,
            options,
            usual,
            chosen: RwSignal::new(recalled),
        }
    }

    fn choose(self, option: &'static str) {
        self.chosen.set(option);
        let kept_as = format!("weaveling.{}.{}", self.view, self.named);
        if option == self.usual {
            kept::forget(&kept_as);
        } else {
            kept::keep(&kept_as, option);
        }
    }

    fn said_of(self, option: &'static str) -> String {
        speech::say(&format!("reading-{}-{option}", self.named))
    }
}

/// How the text reads, set by whoever reads or writes it: its size, its font, how wide its lines run and how far apart they stand.
/// Kept per device for each view, as the theme is, so the reading view and the writing view each keep their own,
/// and shown on the text at once.
#[derive(Clone, Copy)]
pub struct SetUp {
    size: Setting,
    font: Setting,
    width: Setting,
    spacing: Setting,
}

impl SetUp {
    /// The set-up kept for a view on this device, or the usual one.
    pub fn kept(view: &'static str) -> Self {
        Self {
            size: Setting::kept(
                view,
                "text-size",
                &["small", "medium", "large", "larger"],
                "medium",
            ),
            font: Setting::kept(view, "font", &["sans", "serif"], "sans"),
            width: Setting::kept(view, "line-width", &["narrow", "medium", "wide"], "medium"),
            spacing: Setting::kept(
                view,
                "line-spacing",
                &["tight", "normal", "loose"],
                "normal",
            ),
        }
    }

    pub fn text_size(self) -> &'static str {
        self.size.chosen.get()
    }

    pub fn font(self) -> &'static str {
        self.font.chosen.get()
    }

    pub fn line_width(self) -> &'static str {
        self.width.chosen.get()
    }

    pub fn line_spacing(self) -> &'static str {
        self.spacing.chosen.get()
    }

    fn settings(self) -> [Setting; 4] {
        [self.size, self.font, self.width, self.spacing]
    }

    fn reset(self) {
        for setting in self.settings() {
            setting.choose(setting.usual);
        }
    }

    fn usual(self) -> bool {
        self.settings()
            .iter()
            .all(|setting| setting.chosen.get() == setting.usual)
    }
}

/// The option kept, where it is still one of the options; otherwise the usual one.
fn recalled_among(
    kept: Option<String>,
    options: &'static [&'static str],
    usual: &'static str,
) -> &'static str {
    kept.and_then(|kept| options.iter().find(|option| **option == kept).copied())
        .unwrap_or(usual)
}

/// The button that opens how the text reads, each setting a row of buttons to press, and a way back to the usual set-up;
/// the same in the reading view's bar above the text and in the writing view's status bar.
pub fn set_up_button(set_up: SetUp) -> impl IntoView {
    SetUpButton::of(set_up).view()
}

/// The button for how the text reads, with its panel while open; a click away or Escape closes it.
#[derive(Clone, Copy)]
struct SetUpButton {
    set_up: SetUp,
    open: RwSignal<bool>,
    button: NodeRef<html::Button>,
    holder: NodeRef<html::Div>,
}

impl SetUpButton {
    fn of(set_up: SetUp) -> Self {
        let set_up_button = Self {
            set_up,
            open: RwSignal::new(false),
            button: NodeRef::new(),
            holder: NodeRef::new(),
        };
        switcher::closed_when_clicked_away(set_up_button.holder, set_up_button.open);

        set_up_button
    }

    fn toggle(self) {
        self.open.update(|shown| *shown = !*shown);
    }

    /// Closes the panel, and gives the focus back to the button.
    fn close(self) {
        self.open.set(false);
        if let Some(button) = self.button.get_untracked() {
            _ = button.focus();
        }
    }

    fn view(self) -> impl IntoView {
        html::div().class("set-up").node_ref(self.holder).child((
            html::button()
                .node_ref(self.button)
                .r#type("button")
                .class("set-up-button")
                .attr("aria-label", speech::said("reading-set-up"))
                .attr("title", speech::said("reading-set-up"))
                .attr("aria-haspopup", "dialog")
                .attr("aria-controls", PANEL)
                .attr("aria-expanded", move || self.open.get().to_string())
                .on(ev::click, move |_| self.toggle())
                .child(html::span().attr("aria-hidden", "true").child("Aa")),
            move || self.open.get().then(|| self.panel()),
        ))
    }

    fn panel(self) -> impl IntoView {
        let set_up = self.set_up;

        html::div()
            .id(PANEL)
            .class("set-up-panel")
            .role("dialog")
            .attr("aria-label", speech::said("reading-set-up"))
            .on(ev::keydown, move |pressed| {
                if pressed.key() == "Escape" {
                    self.close();
                }
            })
            .child((
                set_up
                    .settings()
                    .into_iter()
                    .map(crate::shared::components::text_set_up::setting_row)
                    .collect::<Vec<_>>(),
                html::button()
                    .r#type("button")
                    .class("turning")
                    .disabled(move || set_up.usual())
                    .on(ev::click, move |_| set_up.reset())
                    .child(speech::said("reading-set-up-reset")),
            ))
    }
}

/// A setting's name, and its options side by side, the one chosen pressed.
fn setting_row(setting: Setting) -> impl IntoView {
    let named = format!("reading-{}", setting.named);

    html::div()
        .class("setting")
        .attr("data-setting", setting.named)
        .child((
            html::span()
                .class("named")
                .attr("aria-hidden", "true")
                .child(speech::say(&named)),
            crate::shared::components::button_group::button_group(
                move || speech::say(&named),
                setting
                    .options
                    .iter()
                    .map(|option| {
                        let option = *option;

                        crate::shared::components::button_group::group_button(
                            Signal::derive(move || setting.chosen.get() == option),
                            move || setting.choose(option),
                            setting.said_of(option),
                            None,
                        )
                    })
                    .collect::<Vec<_>>(),
            ),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: &[&str] = &["small", "medium", "large"];

    #[test]
    fn an_option_kept_is_recalled() {
        // expect:
        assert_eq!(
            recalled_among(Some("large".to_owned()), SIZES, "medium"),
            "large"
        );
    }

    #[test]
    fn nothing_kept_or_an_option_no_longer_offered_is_the_usual_one() {
        // expect: nothing kept
        assert_eq!(recalled_among(None, SIZES, "medium"), "medium");
        // and: an option no longer offered
        assert_eq!(
            recalled_among(Some("huge".to_owned()), SIZES, "medium"),
            "medium"
        );
    }
}
