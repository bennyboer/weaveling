use leptos::prelude::*;

/// Which row of a list has its menu open, if any: only one is open at a time.
pub struct OpenMenu<K: Send + Sync + 'static>(RwSignal<Option<K>>);

impl<K: Send + Sync + 'static> Clone for OpenMenu<K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<K: Send + Sync + 'static> Copy for OpenMenu<K> {}

impl<K: Clone + PartialEq + Send + Sync + 'static> Default for OpenMenu<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone + PartialEq + Send + Sync + 'static> OpenMenu<K> {
    pub fn new() -> Self {
        Self(RwSignal::new(None))
    }

    /// Opens the row's menu, closing any other, or closes it where it is open.
    pub fn toggle(self, row: &K) {
        self.0
            .update(|open| *open = (open.as_ref() != Some(row)).then(|| row.clone()));
    }

    /// Closes whichever menu is open.
    pub fn close(self) {
        self.0.set(None);
    }

    /// Whether the row's menu is open.
    pub fn is_open(self, row: &K) -> bool {
        self.0.with(|open| open.as_ref() == Some(row))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_menu_is_open_at_a_time_and_a_second_toggle_closes_it() {
        // given: a list's menus, all closed
        let owner = Owner::new();
        owner.set();
        let menu = OpenMenu::<&str>::new();

        // when: one row's menu is toggled
        menu.toggle(&"first");

        // then: that one is open, and no other
        assert!(menu.is_open(&"first"));
        assert!(!menu.is_open(&"second"));

        // when: another row's menu is toggled
        menu.toggle(&"second");

        // then: it is open in place of the first
        assert!(menu.is_open(&"second"));
        assert!(!menu.is_open(&"first"));

        // when: it is toggled again
        menu.toggle(&"second");

        // then: no menu is open
        assert!(!menu.is_open(&"first") && !menu.is_open(&"second"));
    }

    #[test]
    fn closing_closes_whichever_menu_is_open() {
        // given: a row's menu open
        let owner = Owner::new();
        owner.set();
        let menu = OpenMenu::<&str>::new();
        menu.toggle(&"first");

        // when: the menus are closed
        menu.close();

        // then: it is closed
        assert!(!menu.is_open(&"first"));
    }
}
