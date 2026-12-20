use accounts_contract::{
    AccountEventDTO, PersonalDTO, decline_reason, deletion_asked_by, key_role, lock_kind,
};
use accounts_core::{
    AccountEvent, AccountName, DeclineReason, DeletionAskedBy, EmailAddress, KeyRole, LockKind,
};
use clock::text;
use eventsourcing::Recorded;
use messaging::Message;

pub fn message_for(happened: &Recorded<AccountEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

fn to_event_dto(event: &AccountEvent) -> Option<AccountEventDTO> {
    Some(match event {
        AccountEvent::SignedUp { email, name } => AccountEventDTO::SignedUp {
            personal: to_personal_dto(email, name),
        },
        AccountEvent::SignedUpByInvitation { email, name } => {
            AccountEventDTO::SignedUpByInvitation {
                personal: to_personal_dto(email, name),
            }
        }
        AccountEvent::EmailVerified => AccountEventDTO::EmailVerified,
        AccountEvent::PasswordReset => AccountEventDTO::PasswordReset,
        AccountEvent::BecameOperator => AccountEventDTO::BecameOperator,
        AccountEvent::StoppedBeingOperator => AccountEventDTO::StoppedBeingOperator,
        AccountEvent::Locked { kind, .. } => AccountEventDTO::Locked {
            kind: to_lock_kind_name(*kind).to_owned(),
        },
        AccountEvent::Unlocked { kind } => AccountEventDTO::Unlocked {
            kind: to_lock_kind_name(*kind).to_owned(),
        },
        AccountEvent::InvitationDeclined { invitation, reason } => {
            AccountEventDTO::InvitationDeclined {
                invitation: invitation.clone(),
                reason: declined_for(*reason).to_owned(),
            }
        }
        AccountEvent::InvitationTakenUp { invitation } => AccountEventDTO::InvitationTakenUp {
            invitation: invitation.clone(),
        },
        AccountEvent::TotpAdded => AccountEventDTO::TotpAdded,
        AccountEvent::TotpRemoved => AccountEventDTO::TotpRemoved,
        AccountEvent::KeyAdded { key, role, .. } => AccountEventDTO::KeyAdded {
            key: key.to_string(),
            role: to_key_role_name(*role).to_owned(),
        },
        AccountEvent::KeyRenamed { key, .. } => AccountEventDTO::KeyRenamed {
            key: key.to_string(),
        },
        AccountEvent::KeyRemoved { key } => AccountEventDTO::KeyRemoved {
            key: key.to_string(),
        },
        AccountEvent::KeyDemoted { key } => AccountEventDTO::KeyDemoted {
            key: key.to_string(),
        },
        AccountEvent::DeletionAsked { until, by, .. } => AccountEventDTO::DeletionAsked {
            until: text::serialize(*until),
            by: match by {
                DeletionAskedBy::Holder => deletion_asked_by::HOLDER,
                DeletionAskedBy::Operator => deletion_asked_by::OPERATOR,
            }
            .to_owned(),
        },
        AccountEvent::PictureChanged {
            picture,
            previous,
            drop_previous,
        } => AccountEventDTO::PictureChanged {
            picture: picture.to_string(),
            previous: previous.as_ref().map(ToString::to_string),
            drop_previous: *drop_previous,
        },
        AccountEvent::PictureRemoved { picture, drop } => AccountEventDTO::PictureRemoved {
            picture: picture.to_string(),
            drop: *drop,
        },
        AccountEvent::DeletionCalledOff => AccountEventDTO::DeletionCalledOff,
        AccountEvent::LanguageChosen { language } => AccountEventDTO::LanguageChosen {
            language: language.tag().to_owned(),
        },
        AccountEvent::Deleted { delete_comments } => AccountEventDTO::Deleted {
            delete_comments: *delete_comments,
        },
        AccountEvent::RecoveryCodesDrawn
        | AccountEvent::RecoveryCodeUsed
        | AccountEvent::PreferredWayChosen { .. }
        | AccountEvent::Snapshotted { .. } => return None,
    })
}

fn to_personal_dto(email: &EmailAddress, name: &AccountName) -> PersonalDTO {
    PersonalDTO {
        name: name.as_str().to_owned(),
        email: email.as_str().to_owned(),
    }
}

fn declined_for(reason: DeclineReason) -> &'static str {
    match reason {
        DeclineReason::AddressHasAccount => decline_reason::ADDRESS_HAS_ACCOUNT,
        DeclineReason::TurnedDown => decline_reason::TURNED_DOWN,
    }
}

fn to_key_role_name(role: KeyRole) -> &'static str {
    match role {
        KeyRole::Primary => key_role::PRIMARY,
        KeyRole::SecondFactor => key_role::SECOND_FACTOR,
    }
}

fn to_lock_kind_name(kind: LockKind) -> &'static str {
    match kind {
        LockKind::Operator => lock_kind::OPERATOR,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use accounts_contract::{
        BECAME_OPERATOR, DELETED, DELETION_ASKED, DELETION_CALLED_OFF, EMAIL_VERIFIED,
        EVERY_ACCOUNT, INVITATION_DECLINED, INVITATION_TAKEN_UP, KEY_ADDED, KEY_DEMOTED,
        KEY_REMOVED, KEY_RENAMED, LANGUAGE_CHOSEN, LOCKED, PASSWORD_RESET, PICTURE_CHANGED,
        PICTURE_REMOVED, SIGNED_UP, SIGNED_UP_BY_INVITATION, STOPPED_BEING_OPERATOR, TOTP_ADDED,
        TOTP_REMOVED, UNLOCKED,
    };
    use accounts_core::{AccountId, KIND, KeyId, KeyName, LockReason, PictureId};
    use eventsourcing::{AggregateContext, AggregateId, Event, EventMetadata, Version};
    use messaging::Subscription;

    use super::*;

    fn an_account() -> AccountId {
        AccountId::generate(clock::at(1_000))
    }

    fn recorded(id: &AccountId, event: AccountEvent) -> Recorded<AccountEvent> {
        Recorded {
            metadata: EventMetadata {
                aggregate: AggregateId::from(id),
                kind: KIND,
                version: Version::of(1),
                agent: id.acting(),
                occurred_at: clock::at(1_000),
                is_snapshot: event.is_snapshot(),
                context: AggregateContext::default(),
            },
            event,
        }
    }

    fn ada() -> (EmailAddress, AccountName) {
        (
            EmailAddress::new("ada@example.com").expect("a plain address"),
            AccountName::new("Ada Lovelace").expect("a plain name"),
        )
    }

    fn a_sign_up() -> AccountEvent {
        let (email, name) = ada();

        AccountEvent::SignedUp { email, name }
    }

    fn a_sign_up_by_invitation() -> AccountEvent {
        let (email, name) = ada();

        AccountEvent::SignedUpByInvitation { email, name }
    }

    fn a_lock() -> AccountEvent {
        AccountEvent::Locked {
            kind: LockKind::Operator,
            reason: LockReason::new("Sent spam to every member.").expect("a plain reason"),
        }
    }

    fn everything_worth_publishing() -> Vec<(AccountEvent, &'static str)> {
        vec![
            (a_sign_up(), SIGNED_UP),
            (a_sign_up_by_invitation(), SIGNED_UP_BY_INVITATION),
            (AccountEvent::EmailVerified, EMAIL_VERIFIED),
            (AccountEvent::PasswordReset, PASSWORD_RESET),
            (AccountEvent::BecameOperator, BECAME_OPERATOR),
            (AccountEvent::StoppedBeingOperator, STOPPED_BEING_OPERATOR),
            (a_lock(), LOCKED),
            (
                AccountEvent::LanguageChosen {
                    language: speech::Language::German,
                },
                LANGUAGE_CHOSEN,
            ),
            (
                AccountEvent::Unlocked {
                    kind: LockKind::Operator,
                },
                UNLOCKED,
            ),
            (
                AccountEvent::InvitationDeclined {
                    invitation: "invitation_1".to_owned(),
                    reason: DeclineReason::AddressHasAccount,
                },
                INVITATION_DECLINED,
            ),
            (
                AccountEvent::InvitationTakenUp {
                    invitation: "invitation_1".to_owned(),
                },
                INVITATION_TAKEN_UP,
            ),
            (AccountEvent::TotpAdded, TOTP_ADDED),
            (AccountEvent::TotpRemoved, TOTP_REMOVED),
            (
                AccountEvent::KeyAdded {
                    key: a_key(),
                    name: KeyName::new("YubiKey blue").expect("a plain name"),
                    role: KeyRole::SecondFactor,
                },
                KEY_ADDED,
            ),
            (
                AccountEvent::KeyRenamed {
                    key: a_key(),
                    name: KeyName::new("Keyring").expect("a plain name"),
                },
                KEY_RENAMED,
            ),
            (AccountEvent::KeyRemoved { key: a_key() }, KEY_REMOVED),
            (
                AccountEvent::PictureChanged {
                    picture: PictureId::new("asset_2").expect("a plain id"),
                    previous: Some(PictureId::new("asset_1").expect("a plain id")),
                    drop_previous: true,
                },
                PICTURE_CHANGED,
            ),
            (
                AccountEvent::PictureRemoved {
                    picture: PictureId::new("asset_2").expect("a plain id"),
                    drop: false,
                },
                PICTURE_REMOVED,
            ),
            (AccountEvent::KeyDemoted { key: a_key() }, KEY_DEMOTED),
            (
                AccountEvent::DeletionAsked {
                    until: clock::at(9_000),
                    by: accounts_core::DeletionAskedBy::Holder,
                    delete_comments: false,
                },
                DELETION_ASKED,
            ),
            (AccountEvent::DeletionCalledOff, DELETION_CALLED_OFF),
            (
                AccountEvent::Deleted {
                    delete_comments: true,
                },
                DELETED,
            ),
        ]
    }

    fn published(id: &AccountId, event: AccountEvent) -> Message {
        message_for(&recorded(id, event)).expect("this event should be published")
    }

    #[test]
    fn every_event_lands_on_the_routing_key_the_contract_declares() {
        // given: an account
        let id = an_account();

        for (event, declared) in everything_worth_publishing() {
            // expect: each event's key is the declared one
            assert_eq!(
                eventpublishing::routing_for(KIND, event.name()).to_string(),
                declared,
                "the key the library derives and the key subscribers bind to must not drift"
            );
            // and: it is published on it
            assert_eq!(published(&id, event).routing.to_string(), declared);
        }
    }

    #[test]
    fn the_subscription_the_contract_declares_is_the_one_the_library_derives() {
        // expect: the declared subscription is the derived one
        assert_eq!(eventpublishing::everything_from(KIND), EVERY_ACCOUNT);
        // and: it covers every event
        assert!(
            everything_worth_publishing().into_iter().all(|(event, _)| {
                Subscription::parse(EVERY_ACCOUNT)
                    .expect("a declared pattern")
                    .covers(&eventpublishing::routing_for(KIND, event.name()))
            }),
            "a listener asking for every account must hear all of them"
        );
    }

    #[test]
    fn the_name_on_the_wire_is_the_name_of_the_event() {
        // given: an account
        let id = an_account();

        for (event, _) in everything_worth_publishing() {
            let expected = event.name().as_str().to_owned();

            // expect: each event is published under its name
            assert_eq!(published(&id, event).payload["event"]["name"], expected);
        }
    }

    #[test]
    fn nothing_personal_travels_outside_what_is_marked_personal() {
        // given: an account
        let id = an_account();

        for (event, _) in everything_worth_publishing() {
            // when: each event is published and stripped of what is marked personal
            let mut payload = published(&id, event).payload;
            if let Some(body) = payload["event"].as_object_mut() {
                body.remove("personal");
            }
            let told = payload.to_string();

            // then: nothing personal is left
            for personal in ["ada@example.com", "Ada Lovelace", "Sent spam"] {
                assert!(
                    !told.contains(personal),
                    "messages are kept and refused ones shown, so {personal} must not be in {told}"
                );
            }
        }
    }

    #[test]
    fn a_lock_and_an_unlock_say_whose_lock_it_is() {
        // given: an account
        let id = an_account();

        // when: a lock and an unlock are published
        let locked = eventpublishing::published_in::<AccountEventDTO>(&published(&id, a_lock()))
            .expect("what we wrote must be readable");
        let unlocked = eventpublishing::published_in::<AccountEventDTO>(&published(
            &id,
            AccountEvent::Unlocked {
                kind: LockKind::Operator,
            },
        ))
        .expect("what we wrote must be readable");

        // then: each tells the kind of lock
        assert_eq!(
            locked.event.body,
            AccountEventDTO::Locked {
                kind: "operator".to_owned()
            }
        );
        assert_eq!(
            unlocked.event.body,
            AccountEventDTO::Unlocked {
                kind: "operator".to_owned()
            }
        );
    }

    #[test]
    fn a_sign_up_tells_the_name_and_address_as_personal() {
        // given: a name and address told as personal
        let ada = PersonalDTO {
            name: "Ada Lovelace".to_owned(),
            email: "ada@example.com".to_owned(),
        };

        for (event, told) in [
            (
                a_sign_up(),
                AccountEventDTO::SignedUp {
                    personal: ada.clone(),
                },
            ),
            (
                a_sign_up_by_invitation(),
                AccountEventDTO::SignedUpByInvitation {
                    personal: ada.clone(),
                },
            ),
        ] {
            // expect: either sign up published tells them
            assert_eq!(
                eventpublishing::published_in::<AccountEventDTO>(&published(&an_account(), event))
                    .expect("what we wrote must be readable")
                    .event
                    .body,
                told,
                "the name it signed up with goes out, and the invitation taken up is told once, as taken up"
            );
        }
    }

    #[test]
    fn a_declined_invitation_says_which_invitation_it_was_and_why() {
        // when: an invitation declined for each reason is published
        for (reason, why) in [
            (DeclineReason::AddressHasAccount, "address-has-account"),
            (DeclineReason::TurnedDown, "turned-down"),
        ] {
            let told = eventpublishing::published_in::<AccountEventDTO>(&published(
                &an_account(),
                AccountEvent::InvitationDeclined {
                    invitation: "invitation_1".to_owned(),
                    reason,
                },
            ))
            .expect("what we wrote must be readable");

            // then: it tells the invitation and the reason
            assert_eq!(
                told.event.body,
                AccountEventDTO::InvitationDeclined {
                    invitation: "invitation_1".to_owned(),
                    reason: why.to_owned(),
                },
                "which invitation it was and why is told, and nothing personal"
            );
        }
    }

    #[test]
    fn an_invitation_taken_up_says_which_invitation_it_was() {
        // when: an invitation taken up is published
        let told = eventpublishing::published_in::<AccountEventDTO>(&published(
            &an_account(),
            AccountEvent::InvitationTakenUp {
                invitation: "invitation_1".to_owned(),
            },
        ))
        .expect("what we wrote must be readable");

        // then: it tells the invitation
        assert_eq!(
            told.event.body,
            AccountEventDTO::InvitationTakenUp {
                invitation: "invitation_1".to_owned()
            },
            "that the invitation was taken up is told, with the account as the agent"
        );
    }

    #[test]
    fn a_snapshot_is_not_published_at_all() {
        // given: a snapshot of an account
        let id = an_account();
        let (email, name) = ada();
        let snapshot = AccountEvent::Snapshotted {
            email,
            name,
            verified: true,
            signed_up_at: clock::at(1_000),
            sessions_since: None,
            operator: false,
            locks: BTreeMap::new(),
            totp: None,
            keys: BTreeMap::new(),
            recovery_codes_left: 0,
            preferred_way: accounts_core::PreferredWay::LastUsed,
            picture: None,
            language: None,
            pending_deletion: None,
            delete_comments: false,
            gone: false,
        };

        // expect: no message is made of it
        assert!(message_for(&recorded(&id, snapshot)).is_none());
    }

    #[test]
    fn recovery_codes_are_kept_to_the_account() {
        // given: an account
        let id = an_account();

        // expect: nothing about its recovery codes is published
        for event in [
            AccountEvent::RecoveryCodesDrawn,
            AccountEvent::RecoveryCodeUsed,
        ] {
            assert!(
                message_for(&recorded(&id, event.clone())).is_none(),
                "{event:?}"
            );
        }
    }

    #[test]
    fn the_account_can_be_read_back_out_of_a_message() {
        // given: an account
        let id = an_account();

        // expect: it is read back out of a message about it
        assert_eq!(
            eventpublishing::aggregate_in::<AccountId>(&published(&id, a_sign_up()))
                .expect("what we wrote must be readable"),
            id
        );
    }

    fn a_key() -> KeyId {
        KeyId::generate(clock::at(5_000))
    }

    #[test]
    fn a_key_is_published_with_its_role_but_never_its_name() {
        // given: a key added under a name its author chose
        let id = an_account();
        let key = a_key();

        // when: it is published
        let message = published(
            &id,
            AccountEvent::KeyAdded {
                key,
                name: KeyName::new("Ada's YubiKey").expect("a plain name"),
                role: KeyRole::SecondFactor,
            },
        );

        // then: it tells the key and its role, and nothing of its name
        let body: AccountEventDTO = serde_json::from_value(message.payload["event"].clone())
            .expect("the body is the contract's");
        assert_eq!(
            body,
            AccountEventDTO::KeyAdded {
                key: key.to_string(),
                role: key_role::SECOND_FACTOR.to_owned(),
            }
        );
        assert!(!message.payload.to_string().contains("YubiKey"));
    }
}
