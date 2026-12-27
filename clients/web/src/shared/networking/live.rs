use std::collections::BTreeMap;

use live_contract::FrameDTO;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen(raw_module = "../js/shell.js")]
extern "C" {
    type LiveSubscription;

    #[wasm_bindgen(constructor)]
    fn new(
        topic: &str,
        about: &str,
        heard: &Closure<dyn Fn(String)>,
        opened: &Closure<dyn Fn()>,
        not_there: &JsValue,
    ) -> LiveSubscription;

    #[wasm_bindgen(method)]
    fn close(this: &LiveSubscription);

    #[wasm_bindgen(js_name = whenSessionEnded)]
    fn when_session_ended_told(told: &Closure<dyn Fn()>);

    #[wasm_bindgen(js_name = whenGreeted)]
    fn when_greeted_told(told: &Closure<dyn Fn(String, f64)>);
}

pub fn when_session_ended(told: impl Fn() + 'static) {
    let told = Closure::<dyn Fn()>::new(told);
    when_session_ended_told(&told);
    told.forget();
}

/// Tells, each time the live socket opens, which build of the client the server it reached hands out,
/// and when that build was made, in seconds since the epoch.
pub fn when_greeted(told: impl Fn(String, u64) + 'static) {
    let told = Closure::<dyn Fn(String, f64)>::new(move |build: String, built_at: f64| {
        told(build, built_at as u64);
    });
    when_greeted_told(&told);
    told.forget();
}

fn heard_as_frames(heard: impl Fn(FrameDTO) + 'static) -> Closure<dyn Fn(String)> {
    Closure::<dyn Fn(String)>::new(move |frame: String| {
        if let Ok(told) = serde_json::from_str::<FrameDTO>(&frame) {
            heard(told);
        }
    })
}

fn about_as_told(about: &[(&str, &str)]) -> String {
    serde_json::to_string(&about.iter().copied().collect::<BTreeMap<&str, &str>>())
        .expect("what a subscription is about is plain text")
}

/// What a subscription calls as it hears: with each frame, once it is open,
/// and, where asked, the first time nothing is there to follow.
/// They must live as long as the subscription does.
struct Listeners {
    heard: Closure<dyn Fn(String)>,
    opened: Closure<dyn Fn()>,
    not_there: Option<Closure<dyn Fn()>>,
}

/// What a subscription follows, and whom it tells:
/// the topic and what in it, who hears each frame, who is told once it is open,
/// and who is told the first time nothing is there to follow.
pub struct Following<'a, Heard, Opened, NotThere> {
    pub topic: &'a str,
    pub about: &'a [(&'a str, &'a str)],
    pub heard: Heard,
    pub opened: Opened,
    pub not_there: NotThere,
}

pub struct Subscription {
    subscription: LiveSubscription,
    _listeners: Listeners,
}

impl Subscription {
    pub fn start(
        topic: &str,
        about: &[(&str, &str)],
        heard: impl Fn(FrameDTO) + 'static,
        opened: impl Fn() + 'static,
    ) -> Self {
        Self::started(
            topic,
            about,
            Listeners {
                heard: heard_as_frames(heard),
                opened: Closure::<dyn Fn()>::new(opened),
                not_there: None,
            },
        )
    }

    /// Starts one that is also told the first time the server finds nothing there to follow, while it keeps asking again.
    /// The server says so alike for what is not there and for what the asker may not follow,
    /// so whoever started it can ask what is there by other means.
    pub fn start_told_not_there(
        following: Following<
            '_,
            impl Fn(FrameDTO) + 'static,
            impl Fn() + 'static,
            impl Fn() + 'static,
        >,
    ) -> Self {
        let Following {
            topic,
            about,
            heard,
            opened,
            not_there,
        } = following;

        Self::started(
            topic,
            about,
            Listeners {
                heard: heard_as_frames(heard),
                opened: Closure::<dyn Fn()>::new(opened),
                not_there: Some(Closure::<dyn Fn()>::new(not_there)),
            },
        )
    }

    fn started(topic: &str, about: &[(&str, &str)], listeners: Listeners) -> Self {
        let subscription = LiveSubscription::new(
            topic,
            &about_as_told(about),
            &listeners.heard,
            &listeners.opened,
            listeners
                .not_there
                .as_ref()
                .map_or(&JsValue::UNDEFINED, |told| told.as_ref()),
        );

        Self {
            subscription,
            _listeners: listeners,
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.subscription.close();
    }
}

#[cfg(test)]
mod tests {
    use boards_contract::BoardEventDTO;

    use super::*;

    #[test]
    fn a_frame_as_the_server_sends_it_is_read_with_its_event() {
        // when: a frame as the server sends it is read
        let told: FrameDTO = serde_json::from_str(r#"{"event":{"at":{"x":400,"y":200},"idea":"idea_1","name":"IDEA_PINNED","size":{"height":84,"width":168}},"version":2}"#).expect("a frame");

        // then: it carries its version and an event its feature can read
        assert_eq!(told.version, 2);
        assert!(serde_json::from_value::<BoardEventDTO>(told.event).is_ok());
    }

    #[test]
    fn what_a_subscription_is_about_is_told_as_one_object() {
        // expect: each thing it is about is a field of one object
        assert_eq!(
            about_as_told(&[("mine", "true"), ("project", "project_1")]),
            r#"{"mine":"true","project":"project_1"}"#
        );
        // and: about nothing is an empty one
        assert_eq!(about_as_told(&[]), "{}");
    }
}
