use leptos::prelude::*;

use crate::shared::browser::kept::Switch;

const SPELLING: &str = "weaveling.writing.spellcheck";
const JUSTIFIED: &str = "weaveling.writing.justified";
const TYPEWRITER: &str = "weaveling.writing.typewriter";

#[derive(Clone, Copy)]
pub struct Settings {
    spelling: Switch,
    justified: Switch,
    typewriter: Switch,
    open: RwSignal<bool>,
}

impl Settings {
    pub fn as_last_left() -> Self {
        Self {
            spelling: Switch::new(SPELLING, true),
            justified: Switch::new(JUSTIFIED, false),
            typewriter: Switch::new(TYPEWRITER, false),
            open: RwSignal::new(false),
        }
    }

    #[track_caller]
    pub fn checks_spelling(self) -> bool {
        self.spelling.is_on()
    }

    pub fn check_spelling(self, wanted: bool) {
        self.spelling.set(wanted);
    }

    #[track_caller]
    pub fn justifies(self) -> bool {
        self.justified.is_on()
    }

    pub fn justify(self, wanted: bool) {
        self.justified.set(wanted);
    }

    #[track_caller]
    pub fn scrolls_like_a_typewriter(self) -> bool {
        self.typewriter.is_on()
    }

    pub fn scroll_like_a_typewriter(self, wanted: bool) {
        self.typewriter.set(wanted);
    }

    pub fn is_open(self) -> bool {
        self.open.get()
    }

    pub fn open(self) {
        self.open.set(true);
    }

    pub fn close(self) {
        self.open.set(false);
    }
}
