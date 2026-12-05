use readings_core::ReadingsCore;

guests_contract::guest_access_listener!(
    LetGuestsReadListener,
    ReadingsCore,
    "readings-let-guests-read",
    "A guest who joined did not reach the readings feature. They cannot read the reading copy they joined."
);
