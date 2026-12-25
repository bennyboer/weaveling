use leptos::prelude::*;
use web_sys::Storage;

const ON: &str = "on";
const OFF: &str = "off";

/// A switch kept in the browser as it was last left, such as whether a drawer is open.
/// Until it is first set, it stands as its default.
#[derive(Clone, Copy)]
pub struct Switch {
    key: StoredValue<String>,
    on: RwSignal<bool>,
}

impl Switch {
    pub fn new(key: &str, default: bool) -> Self {
        let on = match crate::shared::browser::kept::recall(key).as_deref() {
            Some(ON) => true,
            Some(OFF) => false,
            _ => default,
        };

        Self {
            key: StoredValue::new(key.to_owned()),
            on: RwSignal::new(on),
        }
    }

    #[track_caller]
    pub fn is_on(self) -> bool {
        self.on.get()
    }

    pub fn is_on_untracked(self) -> bool {
        self.on.get_untracked()
    }

    pub fn set(self, on: bool) {
        self.on.set(on);
        self.key
            .with_value(|key| crate::shared::browser::kept::keep(key, if on { ON } else { OFF }));
    }

    pub fn toggle(self) {
        self.set(!self.on.get_untracked());
    }
}

pub fn recall(key: &str) -> Option<String> {
    shelf()?.get_item(key).ok().flatten()
}

pub fn keep(key: &str, value: &str) {
    if let Some(shelf) = shelf() {
        _ = shelf.set_item(key, value);
    }
}

pub fn forget(key: &str) {
    if let Some(shelf) = shelf() {
        _ = shelf.remove_item(key);
    }
}

fn shelf() -> Option<Storage> {
    leptos::prelude::window().local_storage().ok().flatten()
}
