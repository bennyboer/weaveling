mod guest {
    ids::id!(GuestId, "guest_");
}

mod invitation {
    ids::id!(GuestInvitationId, "guest_invitation_");
}

pub use guest::GuestId;
pub use invitation::GuestInvitationId;
