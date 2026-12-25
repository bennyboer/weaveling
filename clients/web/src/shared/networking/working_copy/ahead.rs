use std::collections::BTreeMap;

use live_contract::FrameDTO;

/// Changes reported before the versions in between them and what is held.
///
/// With several instances, changes can arrive out of order.
/// So a change is kept here for a short while, until the versions before it arrive.
#[derive(Default)]
pub struct Ahead(BTreeMap<u64, FrameDTO>);

impl Ahead {
    pub fn keep(&mut self, told: FrameDTO) {
        self.0.insert(told.version, told);
    }

    /// Takes out the change of the version right after `held`, if it arrived.
    /// Changes of `held` or older are let go, as they come too late.
    pub fn next_after(&mut self, held: u64) -> Option<FrameDTO> {
        self.0 = self.0.split_off(&(held + 1));
        self.0.remove(&(held + 1))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn let_go(&mut self) {
        self.0.clear();
    }
}
