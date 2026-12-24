/// A served instance is no demo, so it tells nothing of the kind.
#[derive(Clone)]
pub struct DemoNote;

impl DemoNote {
    pub fn here() -> Self {
        Self
    }

    pub fn band(self) {}

    pub fn badge(self) {}
}
