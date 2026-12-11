mod guest {
    ids::id!(GuestId, "guest_");
}

mod invitation {
    ids::id!(GuestInvitationId, "guest_invitation_");
}

mod known_project_guest {
    ids::id!(KnownProjectGuestId, "known_project_guest_");
}

pub use guest::GuestId;
pub use invitation::GuestInvitationId;
pub use known_project_guest::KnownProjectGuestId;
