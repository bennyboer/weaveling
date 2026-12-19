/// The dialog for choosing an image of a project.
mod image_choice;
/// What the dialog offers and where an offered asset is kept, as the dialog knows them.
mod model;
/// What the dialog offers, and where an offered asset is kept.
mod offered;
/// An asset offered in the grid of the dialog.
mod tile;
/// The files uploaded from the dialog into the project.
mod uploads;

pub use image_choice::{Choosing, dialog};
