use leptos::IntoView;
use leptos::prelude::*;

use crate::readings::sharing::ChosenAtFirst;
use crate::writing::desk::WritingDesk;

/// What of the work is shared as a reading copy, as asked from a section's or a scene's menu.
/// While it is set, the dialog for making the copy is open.
#[derive(Clone, Copy)]
pub struct Sharing {
    asked: RwSignal<Option<ChosenAtFirst>>,
}

impl Sharing {
    pub fn nothing() -> Self {
        Self {
            asked: RwSignal::new(None),
        }
    }

    /// Opens the dialog for a reading copy that starts with what was asked for chosen.
    pub fn ask(self, chosen: ChosenAtFirst) {
        self.asked.set(Some(chosen));
    }

    fn asked(self) -> Option<ChosenAtFirst> {
        self.asked.get()
    }

    fn close(self) {
        self.asked.set(None);
    }
}

/// The dialog for making a reading copy from the writing view, shown while one is asked for.
pub fn dialog(desk: WritingDesk, project: String) -> impl IntoView {
    move || {
        desk.sharing.asked().map(|chosen| {
            crate::readings::share_dialog::share_dialog(project.clone(), chosen, move || {
                desk.sharing.close()
            })
        })
    }
}
