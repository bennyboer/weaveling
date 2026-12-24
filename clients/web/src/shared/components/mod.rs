/// A person's picture, or their initials on a tint of their own.
pub mod avatar;
/// The page frame, cards and lists that the account, instance and members pages are built from.
pub mod blocks;
/// A row of buttons of which one is chosen.
pub mod button_group;
/// Clicks kept inside a menu or dialog, so that only clicks away from it close it.
pub mod clicks;
/// A button that copies a text and says whether the browser allowed it.
pub mod copy_button;
/// A dialog over the page, and the answers at its foot.
pub mod dialog;
/// A button that shows a list of plain buttons below it, and takes the focus back as the list closes.
pub mod disclosure;
/// A drawer at the edge of a view, opened and shut and as wide as last left.
pub mod drawer;
/// What ties a field to its hint, and marks it invalid while a refusal names it.
pub mod forms;
/// The icons the page draws.
pub mod icons;
/// An image fetched from the server, shown wherever the client runs.
pub mod image;
/// Which row of a list has its menu open.
pub mod open_menu;
/// Cards of which one is chosen, each telling what it offers.
pub mod option_cards;
/// A field for picking people by name or email.
pub mod people_field;
/// A note told quietly at the foot of the page, which goes away on its own.
pub mod quiet_note;
/// The mark drawn where one scene ends and the next begins.
pub mod scene_break;
/// A region whose message screen readers tell as it appears.
pub mod status;
/// How a text reads, set by whoever reads or writes it and kept per device.
pub mod text_set_up;
/// The work laid out beside a tray of what is kept apart from it, opened and shut at the side.
pub mod tray;
/// Something done in steps, one after the other, so each is short enough for a phone.
pub mod wizard;
