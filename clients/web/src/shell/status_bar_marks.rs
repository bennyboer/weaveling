use leptos::html;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{HtmlElement, ResizeObserver};

const WIDTH: &str = "--status-bar-marks";

type Watching = (ResizeObserver, Closure<dyn Fn()>);

/// Tells the page how wide the status bar's own marks are, such as the rebuilds and the alarm.
/// The width is kept as `--status-bar-marks` on the page's root, and follows the marks as they change,
/// so a note laid over the status bar, like the writing view's, keeps to their left.
pub fn told_to_the_page(marks: NodeRef<html::Span>) {
    let watching = StoredValue::new_local(None::<Watching>);

    Effect::new(move |_| {
        let Some(marks) = marks.get() else {
            return;
        };
        let measured = marks.clone();
        let callback = Closure::<dyn Fn()>::new(move || tell(measured.offset_width()));
        if let Ok(observer) = ResizeObserver::new(callback.as_ref().unchecked_ref()) {
            observer.observe(&marks);
            watching.set_value(Some((observer, callback)));
        }
    });

    on_cleanup(move || {
        watching.with_value(|watching| {
            if let Some((observer, _)) = watching {
                observer.disconnect();
            }
        });
    });
}

fn tell(width: i32) {
    let root = document()
        .document_element()
        .and_then(|root| root.dyn_into::<HtmlElement>().ok());
    if let Some(root) = root {
        _ = root.style().set_property(WIDTH, &format!("{width}px"));
    }
}
