use leptos::html;
use leptos::prelude::*;

#[cfg(feature = "in-page")]
mod in_page;
#[cfg(not(feature = "in-page"))]
mod served;

/// An image the client fetches from the server, such as an asset's variant, shown as an `<img>`.
/// It is only decoration, as what it shows is always told beside it.
/// Built for a server it is a plain `<img>` of that address.
/// Built for the page there is no server to load it from, so it asks the app in the page
/// and shows the bytes from a blob address, which it lets go once it is gone.
pub struct Image {
    address: String,
    class: Option<&'static str>,
    lazy: bool,
    hidden: bool,
}

/// The image at that address.
pub fn of(address: String) -> Image {
    Image {
        address,
        class: None,
        lazy: false,
        hidden: false,
    }
}

impl Image {
    pub fn class(mut self, class: &'static str) -> Self {
        self.class = Some(class);
        self
    }

    /// Loads only once it comes near the window.
    pub fn lazy(mut self) -> Self {
        self.lazy = true;
        self
    }

    /// Hidden from screen readers as well, where a name beside it already tells everything.
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    fn element(&self) -> impl IntoView + use<> {
        html::img()
            .alt("")
            .attr("class", self.class)
            .attr("loading", self.lazy.then_some("lazy"))
            .attr("aria-hidden", self.hidden.then_some("true"))
    }
}
