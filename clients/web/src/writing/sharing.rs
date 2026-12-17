use leptos::IntoView;
use leptos::prelude::*;

use crate::readings::sharing::ChosenAtFirst;
use crate::writing::write_view_state::WriteViewState;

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
}

/// The dialog for making a reading copy from the writing view, shown while one is asked for.
pub fn dialog(state: WriteViewState, project: String) -> impl IntoView {
    move || {
        state.sharing.asked.get().map(|chosen| {
            crate::readings::share_dialog::share_dialog(project.clone(), chosen, move || {
                state.sharing.asked.set(None)
            })
        })
    }
}
