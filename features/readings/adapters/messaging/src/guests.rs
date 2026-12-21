use readings_core::ReadingsCore;

guests_contract::guest_access_listener!(
    LetGuestsReadListener,
    ReadingsCore,
    "readings-let-guests-read"
);
