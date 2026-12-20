use crate::projects::model::{Project, ProjectId};
use crate::shared::components::open_menu::OpenMenu;
use leptos::prelude::*;

#[derive(Clone, Copy)]
pub struct Overlays {
    pub menu: OpenMenu<ProjectId>,
    confirming: RwSignal<Option<Project>>,
}

impl Overlays {
    pub fn none() -> Self {
        Self {
            menu: OpenMenu::new(),
            confirming: RwSignal::new(None),
        }
    }

    pub fn confirming(self) -> ReadSignal<Option<Project>> {
        self.confirming.read_only()
    }

    pub fn ask_to_trash(self, project: Project) {
        self.confirming.set(Some(project));
    }

    pub fn dismiss(self) {
        self.confirming.set(None);
    }

    pub fn close_all(self) {
        self.menu.close();
        self.dismiss();
    }
}
