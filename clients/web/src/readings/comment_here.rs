use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::Element;

use crate::feedback::column::Commenting;
use crate::feedback::model::{FeedbackKind, ReadingCopyPlace};
use crate::shared::components::disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;

/// A quiet button beside a section or a scene that begins feedback on it, shown at all times and filled
/// while you have a draft about it, since such a draft is not marked in the text; then it leads to that draft instead.
/// Whoever may leave remarks chooses in a menu it opens between a comment and a remark, each marked where drafted;
/// anyone else begins a comment at once.
#[derive(Clone, Copy)]
pub(crate) struct CommentHere {
    place: StoredValue<ReadingCopyPlace>,
    commenting: Commenting,
    /// Whether the menu between a comment and a remark is open.
    choosing: RwSignal<bool>,
    button: NodeRef<html::Button>,
}

impl CommentHere {
    pub(crate) fn on(place: ReadingCopyPlace, commenting: Commenting) -> Self {
        let comment_here = Self {
            place: StoredValue::new(place),
            commenting,
            choosing: RwSignal::new(false),
            button: NodeRef::new(),
        };
        comment_here.close_once_chosen_elsewhere();

        comment_here
    }

    fn close_once_chosen_elsewhere(self) {
        Effect::new(move |_| {
            if !self
                .place
                .with_value(|place| self.commenting.choosing_on(place))
            {
                self.choosing.set(false);
            }
        });
    }

    /// Whether you have a draft of a comment or a remark here.
    fn drafted(self) -> bool {
        self.place.with_value(|place| {
            self.commenting.drafted_on(place, FeedbackKind::Comment)
                || self.commenting.drafted_on(place, FeedbackKind::Remark)
        })
    }

    /// Whether you have a draft of a kind here.
    fn drafted_as(self, kind: FeedbackKind) -> bool {
        self.place
            .with_value(|place| self.commenting.drafted_on(place, kind))
    }

    /// Opens or closes the menu for whoever may leave remarks; anyone else begins a comment at once.
    fn pressed(self, event: &ev::MouseEvent) {
        if self.commenting.may_remark() {
            event.stop_propagation();
            let opening = !self.choosing.get_untracked();
            if opening {
                self.commenting.choose_on(self.place.get_value());
            }
            self.choosing.set(opening);
        } else {
            self.begin(FeedbackKind::Comment);
        }
    }

    fn begin(self, kind: FeedbackKind) {
        self.commenting.begin(self.place.get_value(), kind);
    }

    /// Closes the menu on Escape, and gives the focus back to the button.
    fn closed_on_escape(self) -> impl FnMut(ev::KeyboardEvent) + 'static {
        disclosure::closed_on_escape(
            move || self.choosing.get_untracked(),
            move || self.choosing.set(false),
            self.button,
        )
    }

    pub(crate) fn view(self, named: String) -> impl IntoView {
        (
            html::button()
                .node_ref(self.button)
                .r#type("button")
                .class("comment-here")
                .class(("drafted", move || self.drafted()))
                .attr("aria-label", named.clone())
                .attr("title", named)
                .attr("aria-expanded", move || {
                    self.commenting
                        .may_remark()
                        .then(|| self.choosing.get().to_string())
                })
                .on(ev::click, move |event| self.pressed(&event))
                .on(ev::keydown, self.closed_on_escape())
                .child(icons::mark(Icon::Comment)),
            move || self.choosing.get().then(|| self.menu()),
        )
    }

    /// The menu the button opens for whoever may leave remarks: a comment or a remark on the place,
    /// each marked where you have a draft of it there.
    fn menu(self) -> impl IntoView {
        let menu: NodeRef<html::Div> = NodeRef::new();
        let button = self.button;
        disclosure::closed_by_a_click_outside(
            move || {
                let menu = menu.try_get_untracked().flatten().map(Element::from);
                let button = button.try_get_untracked().flatten().map(Element::from);
                menu.into_iter().chain(button).collect()
            },
            move || _ = self.choosing.try_set(false),
        );

        html::div()
            .class("comment-here-menu")
            .node_ref(menu)
            .on(ev::keydown, self.closed_on_escape())
            .child((
                self.choice(
                    FeedbackKind::Comment,
                    Icon::Comment,
                    "feedback-comment-on-passage",
                ),
                self.choice(
                    FeedbackKind::Remark,
                    Icon::Remark,
                    "feedback-remark-on-passage",
                ),
            ))
    }

    /// One kind of feedback in the menu.
    /// Once it is chosen the menu goes a frame later, as pointing at a draft begun again finishes on the next frame,
    /// and would not run once the menu it was begun from is gone.
    fn choice(self, kind: FeedbackKind, icon: Icon, named: &'static str) -> impl IntoView {
        html::button()
            .r#type("button")
            .class(("remark", kind == FeedbackKind::Remark))
            .class(("drafted", self.drafted_as(kind)))
            .on(ev::click, move |event| {
                event.stop_propagation();
                self.begin(kind);
                _ = request_animation_frame(move || _ = self.choosing.try_set(false));
            })
            .child((icons::mark(icon), html::span().child(speech::said(named))))
    }
}
