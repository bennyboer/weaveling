use boards_core::BoardsCore;

members_contract::access_roles_listener!(
    RememberRolesListener,
    BoardsCore,
    "boards-remember-roles"
);

projects_contract::access_standing_listener!(
    RememberStandingListener,
    BoardsCore,
    "boards-remember-standing"
);
