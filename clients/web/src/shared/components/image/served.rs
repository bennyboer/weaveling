use leptos::prelude::*;

use crate::shared::components::image::Image;

impl Image {
    /// The plain `<img>` of its address, which the browser loads from the server.
    pub fn shown(self) -> AnyView {
        self.element().attr("src", self.address).into_any()
    }
}
