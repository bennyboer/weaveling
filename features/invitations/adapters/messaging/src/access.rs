use invitations_core::InvitationsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    InvitationsCore,
    "invitations-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    InvitationsCore,
    "invitations-remember-standing"
);
