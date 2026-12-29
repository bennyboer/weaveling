use boards_core::BoardsCore;

access::roles_listener!(RememberRolesListener, BoardsCore, "boards-remember-roles");

access::standing_listener!(
    RememberStandingListener,
    BoardsCore,
    "boards-remember-standing"
);
