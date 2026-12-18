/// The book's text as it is read, section by section and scene by scene.
mod book_text;
/// What of the work is chosen to share in a new reading copy.
mod chosen_to_share;
/// The button beside a section or a scene that begins feedback on it.
mod comment_here;
mod comment_on_live;
/// The contents beside the text, with folding sections.
mod contents;
/// The dialog a reading copy is deleted in.
mod copy_deletion;
/// The dialog a reading copy's times are moved later in.
mod copy_extension;
/// The dialog a reading copy is renamed in.
mod copy_renaming;
mod copy_tools;
/// The buttons above the text that open the contents and a copy's feedback.
mod drawer_toggles;
/// How long a new reading copy is open and kept.
mod how_long_shared;
pub mod left_off;
pub mod model;
/// What a copy's empty feedback column says.
mod nothing_said_yet;
mod passage;
pub mod pointing;
/// The bar above the text.
mod reading_bar;
pub mod reading_copies;
pub mod service;
/// The button that opens a reading copy's links.
mod share_button;
pub(crate) mod share_dialog;
/// The summing up of a new reading copy, on the dialog's last step.
mod share_summary;
mod share_with;
pub(crate) mod sharing;
pub(crate) mod switcher;
pub mod view;
/// The way back to where a reader left off in a copy, and keeping how far they read.
mod way_through;
/// The panel the switcher opens: the live work and every reading copy.
mod what_to_read;
/// What of the work to share in a new reading copy: the whole work, sections or scenes.
mod what_to_share;
