use std::time::Duration;

use leptos::prelude::*;
use live_contract::FrameDTO;

use crate::shared::networking::working_copy::ahead::Ahead;

const AWAITING_WHAT_IS_MISSING: Duration = Duration::from_millis(300);

/// Puts the changes the server reports about one aggregate back in the order of their versions.
///
/// With several instances, changes can arrive out of order.
/// A change that comes before the versions in between is kept for a short while, until they come.
/// If they do not come in time, the aggregate must be read again.
#[derive(Clone, Copy)]
pub struct InOrder {
    ahead: StoredValue<Ahead, LocalStorage>,
    awaiting: StoredValue<Option<TimeoutHandle>, LocalStorage>,
}

impl Default for InOrder {
    fn default() -> Self {
        Self {
            ahead: StoredValue::new_local(Ahead::default()),
            awaiting: StoredValue::new_local(None),
        }
    }
}

impl InOrder {
    /// Hands `told` to `next` once it is the version right after the one held, and each change kept that follows it.
    ///
    /// `held` tells the version held at the moment.
    /// `next` takes in one change, and tells whether it could.
    /// `missing` is called when a change could not be taken in, or a version in between did not come in time.
    /// The changes kept are then let go, as reading the aggregate again brings them in.
    pub fn heard(
        self,
        told: FrameDTO,
        held: impl Fn() -> Option<u64> + Copy + 'static,
        next: impl Fn(FrameDTO) -> bool + Copy + 'static,
        missing: impl Fn() + Copy + 'static,
    ) {
        _ = self.ahead.try_update_value(|ahead| ahead.keep(told));
        if self.take_in_what_came_ahead(held, next, missing) {
            self.await_what_is_missing(held, next, missing);
        }
    }

    /// Lets go of the changes kept, for example when another aggregate is followed from now on.
    pub fn let_go(self) {
        _ = self.ahead.try_update_value(Ahead::let_go);
    }

    /// Takes in the changes kept, as long as the next version is among them.
    /// Tells whether changes are still kept, waiting for a version in between.
    fn take_in_what_came_ahead(
        self,
        held: impl Fn() -> Option<u64>,
        next: impl Fn(FrameDTO) -> bool,
        missing: impl Fn(),
    ) -> bool {
        loop {
            let Some(version) = held() else {
                return false;
            };
            let told = self
                .ahead
                .try_update_value(|ahead| ahead.next_after(version))
                .flatten();
            let Some(told) = told else {
                return self.ahead.try_with_value(|ahead| !ahead.is_empty()) == Some(true);
            };
            if !next(told) {
                _ = self.ahead.try_update_value(Ahead::let_go);
                missing();
                return false;
            }
        }
    }

    fn await_what_is_missing(
        self,
        held: impl Fn() -> Option<u64> + Copy + 'static,
        next: impl Fn(FrameDTO) -> bool + Copy + 'static,
        missing: impl Fn() + Copy + 'static,
    ) {
        if self.awaiting.try_with_value(Option::is_some) != Some(false) {
            return;
        }
        let waited = move || {
            _ = self.awaiting.try_set_value(None);
            if self.take_in_what_came_ahead(held, next, missing) {
                _ = self.ahead.try_update_value(Ahead::let_go);
                missing();
            }
        };
        self.awaiting
            .set_value(set_timeout(waited, AWAITING_WHAT_IS_MISSING).ok());
    }
}
