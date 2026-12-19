/// What the browser keeps between visits, such as a switch as it was last left.
pub mod kept;
/// The browser's clock, and moments told in the reader's language.
pub mod moment;
/// Whether a part is near the window, so far parts need not be drawn.
pub mod nearness;
/// The addresses of the pages, and reading them back.
pub mod route;
/// The colours of the page, light, dark or as the system says, as last chosen.
pub mod theme;
