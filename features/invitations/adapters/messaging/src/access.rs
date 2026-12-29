use invitations_core::InvitationsCore;

access::roles_listener!(
    RememberRolesListener,
    InvitationsCore,
    "invitations-remember-roles"
);

access::standing_listener!(
    RememberStandingListener,
    InvitationsCore,
    "invitations-remember-standing"
);
