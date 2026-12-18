/// The flag that counts the comments not done yet on a scene or a section.
mod feedback_flag;
/// The gaps between scenes, and the edges of the book, where something may be added.
mod insertion;
/// A menu in the margin, and the button that opens it.
mod margin_menu;
/// The margin beside a scene: its grip, its label and its menu.
mod scene_margin;
/// The margin beside a section heading, with its menu.
mod section_margin;

pub use insertion::{book_edge, insertion};
pub use margin_menu::open_menu_where_writing;
pub use scene_margin::scene_margin;
pub use section_margin::section_margin;
