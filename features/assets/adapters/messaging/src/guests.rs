use assets_core::AssetsCore;

guests_contract::guest_access_listener!(
    LetGuestsSeeListener,
    AssetsCore,
    "assets-let-guests-see",
    "A guest who joined did not reach the assets feature. They cannot see the images of the reading copy they joined."
);
