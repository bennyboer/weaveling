use leptos::prelude::*;

/// What is still on its way to the server, from anywhere on the page.
/// A reload waits until nothing is, so no writing is lost to it.
#[derive(Clone, Copy)]
pub struct Unsent {
    held: StoredValue<Vec<(u64, Signal<bool>)>>,
    counted: StoredValue<u64>,
}

impl Unsent {
    pub fn nothing() -> Self {
        Self {
            held: StoredValue::new(Vec::new()),
            counted: StoredValue::new(0),
        }
    }

    /// Counts as unsent for as long as `unsent` says so, until the caller's part of the page goes.
    pub fn while_unsent(self, unsent: Signal<bool>) {
        self.counted.update_value(|counted| *counted += 1);
        let held = self.counted.get_value();
        self.held.update_value(|all| all.push((held, unsent)));
        on_cleanup(move || {
            _ = self
                .held
                .try_update_value(|all| all.retain(|(each, _)| *each != held));
        });
    }

    /// Whether anything is still on its way to the server.
    pub fn any(self) -> bool {
        self.held
            .try_with_value(|all| all.iter().any(|(_, unsent)| unsent.get_untracked()))
            .unwrap_or(false)
    }
}
