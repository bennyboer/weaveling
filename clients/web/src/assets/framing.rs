use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, ImageBitmap};

use crate::assets::squaring;
use crate::assets::squaring::{Framing, MOST_ZOOM, Square};
use crate::dialog;
use crate::speech;

/// How far one press of an arrow key moves the picture, as a share of the view's width.
const STEP: f64 = 0.05;

/// How much one turn of the mouse wheel zooms in or out.
const WHEEL_ZOOM: f64 = 1.1;

/// A dialog that lets the account choose which square of an image becomes its picture.
/// The picture is moved by dragging it or with the arrow keys, and zoomed with the slider or the mouse wheel.
/// A round outline shows what is seen where the picture is shown round.
pub fn framing_dialog(
    image: ImageBitmap,
    chosen: impl Fn(Square) + 'static,
    close: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    PictureFrame::around(image).view(chosen, close)
}

/// The square framed of an image, drawn on a canvas whenever it moves or zooms,
/// and where the pointer was last while the picture is dragged.
#[derive(Clone, Copy)]
struct PictureFrame {
    framing: RwSignal<Framing>,
    image: StoredValue<ImageBitmap, LocalStorage>,
    canvas: NodeRef<html::Canvas>,
    pressed: StoredValue<Option<(i32, i32)>>,
}

impl PictureFrame {
    fn around(image: ImageBitmap) -> Self {
        let frame = Self {
            framing: RwSignal::new(Framing::of(image.width(), image.height())),
            image: StoredValue::new_local(image),
            canvas: NodeRef::new(),
            pressed: StoredValue::new(None),
        };
        frame.draw_when_moved();

        frame
    }

    fn draw_when_moved(self) {
        Effect::new(move |_| {
            let square = self.framing.get().square();
            let Some(canvas) = self.canvas.get() else {
                return;
            };
            let ratio = window().device_pixel_ratio();
            let side = (f64::from(canvas.client_width()) * ratio).round().max(1.0) as u32;
            if canvas.width() != side {
                canvas.set_width(side);
                canvas.set_height(side);
            }
            self.image
                .with_value(|image| _ = squaring::drawn(image, square, &canvas));
        });
    }

    /// How wide the picture is seen, in pixels.
    fn seen_wide(self) -> f64 {
        self.canvas
            .get_untracked()
            .map_or(1.0, |canvas| f64::from(canvas.client_width()).max(1.0))
    }

    fn moved_by(self, by_x: f64, by_y: f64) {
        let seen_wide = self.seen_wide();
        self.framing
            .update(|framing| *framing = framing.dragged(by_x, by_y, seen_wide));
    }

    fn zoomed(self, zoom: f64) {
        self.framing
            .update(|framing| *framing = framing.zoomed(zoom));
    }

    fn press(self, event: &ev::PointerEvent) {
        if let Some(under) = event
            .current_target()
            .and_then(|target| target.dyn_into::<HtmlElement>().ok())
        {
            let _ = under.set_pointer_capture(event.pointer_id());
        }
        self.pressed
            .set_value(Some((event.client_x(), event.client_y())));
    }

    /// Moves the picture as far as the pointer moved while it is pressed.
    fn drag(self, event: &ev::PointerEvent) {
        let Some((x, y)) = self.pressed.get_value() else {
            return;
        };
        let (now_x, now_y) = (event.client_x(), event.client_y());
        self.pressed.set_value(Some((now_x, now_y)));
        self.moved_by(f64::from(now_x - x), f64::from(now_y - y));
    }

    fn let_go(self) {
        self.pressed.set_value(None);
    }

    fn wheeled(self, event: &ev::WheelEvent) {
        event.prevent_default();
        let by = if event.delta_y() < 0.0 {
            WHEEL_ZOOM
        } else {
            1.0 / WHEEL_ZOOM
        };
        self.zoomed(self.framing.get_untracked().zoom() * by);
    }

    /// Moves the picture a step for an arrow key.
    fn stepped(self, event: &ev::KeyboardEvent) {
        let step = self.seen_wide() * STEP;
        let (by_x, by_y) = match event.key().as_str() {
            "ArrowLeft" => (-step, 0.0),
            "ArrowRight" => (step, 0.0),
            "ArrowUp" => (0.0, -step),
            "ArrowDown" => (0.0, step),
            _ => return,
        };
        event.prevent_default();
        self.moved_by(by_x, by_y);
    }

    fn view(
        self,
        chosen: impl Fn(Square) + 'static,
        close: impl Fn() + Copy + Send + Sync + 'static,
    ) -> impl IntoView {
        dialog::modal(
            Signal::derive(|| speech::say("picture-frame-heading")),
            "framing-picture",
            close,
            (
                html::p().child(speech::said("picture-frame-hint")),
                self.picture(),
                self.zooming(),
                html::div().class("dialog-actions").child((
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| close())
                        .child(speech::said("picture-cancel")),
                    html::button()
                        .r#type("button")
                        .class("primary")
                        .on(ev::click, move |_| {
                            chosen(self.framing.get_untracked().square())
                        })
                        .child(speech::said("picture-frame-confirm")),
                )),
            ),
        )
    }

    /// The picture as framed, moved by dragging it, the mouse wheel or the arrow keys.
    fn picture(self) -> impl IntoView {
        html::div()
            .class("framing")
            .attr("tabindex", "0")
            .role("group")
            .attr("aria-label", move || speech::say("picture-frame-move"))
            .on(ev::pointerdown, move |event| self.press(&event))
            .on(ev::pointermove, move |event| self.drag(&event))
            .on(ev::pointerup, move |_| self.let_go())
            .on(ev::pointercancel, move |_| self.let_go())
            .on(ev::wheel, move |event| self.wheeled(&event))
            .on(ev::keydown, move |event| self.stepped(&event))
            .child((
                html::canvas()
                    .node_ref(self.canvas)
                    .attr("aria-hidden", "true"),
                html::div().class("ring").attr("aria-hidden", "true"),
            ))
    }

    fn zooming(self) -> impl IntoView {
        html::label().class("field zooming").child((
            html::span().child(speech::said("picture-frame-zoom")),
            html::input()
                .r#type("range")
                .attr("min", "1")
                .attr("max", MOST_ZOOM.to_string())
                .attr("step", "0.01")
                .prop("value", move || self.framing.get().zoom().to_string())
                .on(ev::input, move |event| {
                    if let Ok(zoom) = event_target_value(&event).parse::<f64>() {
                        self.zoomed(zoom);
                    }
                }),
        ))
    }
}
