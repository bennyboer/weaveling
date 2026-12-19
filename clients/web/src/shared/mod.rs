/// The browser and its address, its clock and what it keeps.
pub mod browser;
/// The parts of the page that more than one feature draws.
pub mod components;
/// The typed ids, each a type of its own around the text the server names something by.
pub mod ids;
/// Talking to the server and holding what it said.
pub mod networking;
/// Sizes in bytes, told in the reader's language.
pub mod size;
