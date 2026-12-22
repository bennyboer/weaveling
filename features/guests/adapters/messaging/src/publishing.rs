use eventsourcing::Recorded;
use guests_contract::{
    GuestEventDTO, GuestInvitationEventDTO, JoinerDTO, KnownProjectGuestEventDTO,
    PublishedMeantDTO, SubjectDTO, purpose,
};
use guests_core::{
    Consent, ForgetToken, GuestEvent, GuestInvitationEvent, Issuing, Joiner,
    KnownProjectGuestEvent, Meant, Subject,
};
use messaging::Message;

/// The message an invitation's event goes out as; a snapshot goes out as none.
pub fn message_for(happened: &Recorded<GuestInvitationEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

/// The message a guest's event goes out as; a snapshot, or a one-time token issued or used, goes out as none:
/// a token's mail goes out on `guest-mention.told`, carrying it.
pub fn guest_message_for(happened: &Recorded<GuestEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_guest_event_dto)
}

/// The message a known project guest's event goes out as, never with their address;
/// a snapshot goes out as none.
pub fn known_project_guest_message_for(
    happened: &Recorded<KnownProjectGuestEvent>,
) -> Option<Message> {
    eventpublishing::message_for(happened, to_known_project_guest_event_dto)
}

fn to_known_project_guest_event_dto(
    event: &KnownProjectGuestEvent,
) -> Option<KnownProjectGuestEventDTO> {
    Some(match event {
        KnownProjectGuestEvent::Joined { guest, .. } => KnownProjectGuestEventDTO::Joined {
            guest: guest.to_string(),
        },
        KnownProjectGuestEvent::ConsentGiven(consent) => KnownProjectGuestEventDTO::ConsentGiven {
            purpose: to_purpose(*consent).to_owned(),
        },
        KnownProjectGuestEvent::ConsentWithdrawn(consent) => {
            KnownProjectGuestEventDTO::ConsentWithdrawn {
                purpose: to_purpose(*consent).to_owned(),
            }
        }
        KnownProjectGuestEvent::Contacted => KnownProjectGuestEventDTO::Contacted,
        KnownProjectGuestEvent::Renamed(_) => KnownProjectGuestEventDTO::Renamed,
        KnownProjectGuestEvent::Left(guest) => KnownProjectGuestEventDTO::Left {
            guest: guest.to_string(),
        },
        KnownProjectGuestEvent::Forgotten => KnownProjectGuestEventDTO::Forgotten,
        KnownProjectGuestEvent::Snapshotted { .. } => return None,
    })
}

fn to_purpose(consent: Consent) -> &'static str {
    match consent {
        Consent::MentionsByMail => purpose::MENTIONS_BY_MAIL,
        Consent::InviteAgain => purpose::INVITE_AGAIN,
    }
}

fn to_guest_event_dto(event: &GuestEvent) -> Option<GuestEventDTO> {
    match event {
        GuestEvent::Joined(joined) => Some(GuestEventDTO::Joined {
            invitation: joined.invitation.to_string(),
            subject: to_subject_dto(&joined.subject),
            who: match &joined.who {
                Joiner::Account(account) => JoinerDTO::Account {
                    account: account.to_string(),
                },
                Joiner::Named { name, .. } => JoinerDTO::Named {
                    name: name.as_str().to_owned(),
                },
            },
        }),
        GuestEvent::AccessTokenRenewed(_) => Some(GuestEventDTO::AccessTokenRenewed),
        GuestEvent::Renamed(name) => Some(GuestEventDTO::Renamed {
            name: name.as_str().to_owned(),
        }),
        GuestEvent::ShutOut => Some(GuestEventDTO::ShutOut),
        GuestEvent::LetBackIn => Some(GuestEventDTO::LetBackIn),
        GuestEvent::ShutOutSettled => Some(GuestEventDTO::ShutOutSettled),
        GuestEvent::Forgotten { delete_comments } => Some(GuestEventDTO::Forgotten {
            delete_comments: *delete_comments,
        }),
        GuestEvent::OneTimeTokenIssued(_)
        | GuestEvent::OneTimeTokenUsed(_)
        | GuestEvent::Snapshotted { .. } => None,
    }
}

fn to_event_dto(event: &GuestInvitationEvent) -> Option<GuestInvitationEventDTO> {
    Some(match event {
        GuestInvitationEvent::Issued(issued) => GuestInvitationEventDTO::Issued {
            subject: to_subject_dto(&issued.subject),
            meant: to_meant_dto(&issued.meant),
            asks_password: issued.password.is_some(),
            token: token_to_tell(issued),
            forget_token: issued.forget_token.as_ref().map(ForgetToken::written),
            subject_name: issued.shared_as.name.clone(),
            open_until: issued.shared_as.open_until.map(clock::text::serialize),
            language: issued.language.map(|language| language.tag().to_owned()),
        },
        GuestInvitationEvent::SharedAgain(issued) => GuestInvitationEventDTO::SharedAgain {
            subject: to_subject_dto(&issued.subject),
            meant: to_meant_dto(&issued.meant),
            asks_password: issued.password.is_some(),
            token: token_to_tell(issued),
            forget_token: issued.forget_token.as_ref().map(ForgetToken::written),
            subject_name: issued.shared_as.name.clone(),
            open_until: issued.shared_as.open_until.map(clock::text::serialize),
            language: issued.language.map(|language| language.tag().to_owned()),
        },
        GuestInvitationEvent::GuestJoined(guest) => GuestInvitationEventDTO::GuestJoined {
            guest: guest.to_string(),
        },
        GuestInvitationEvent::Withdrawn => GuestInvitationEventDTO::Withdrawn,
        GuestInvitationEvent::Deleted => GuestInvitationEventDTO::Deleted,
        GuestInvitationEvent::InvitingAgainPrevented { project, by } => {
            GuestInvitationEventDTO::InvitingAgainPrevented {
                project: project.to_string(),
                address_digest: by.as_str().to_owned(),
            }
        }
        GuestInvitationEvent::Snapshotted { .. } => return None,
    })
}

fn to_meant_dto(meant: &Meant) -> PublishedMeantDTO {
    match meant {
        Meant::ForAnyone { purpose, at_most } => PublishedMeantDTO::Anyone {
            purpose: purpose.as_str().to_owned(),
            at_most: *at_most,
        },
        Meant::ForAddress(email) => PublishedMeantDTO::Address {
            email: email.to_string(),
        },
        Meant::ForAccount(account) => PublishedMeantDTO::Account {
            account: account.to_string(),
        },
    }
}

/// The token an invitation's link ends with, told only for a link made for an address or an account.
fn token_to_tell(issued: &Issuing) -> Option<String> {
    match &issued.meant {
        Meant::ForAnyone { .. } => None,
        Meant::ForAddress(_) | Meant::ForAccount(_) => Some(issued.token.as_str().to_owned()),
    }
}

pub(crate) fn to_subject_dto(subject: &Subject) -> SubjectDTO {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use email::EmailAddress;
    use eventsourcing::{AccountId, Agent, AggregateContext, AggregateId, EventMetadata, Version};
    use guests_core::{
        AccessToken, GUEST_KIND, GuestId, GuestInvitationId, GuestName, Issuing, Joining, KIND,
        KNOWN_PROJECT_GUEST_KIND, KnownAs, LinkToken, Meant, PasswordDigest, ProjectLink, Purpose,
        ReadingCopyLink, SharedAs, Through,
    };
    use time::OffsetDateTime;

    use super::*;

    fn recorded(event: GuestInvitationEvent) -> Recorded<GuestInvitationEvent> {
        Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from("guest_invitation_1".to_owned()),
                kind: KIND,
                version: Version::of(1),
                occurred_at: OffsetDateTime::UNIX_EPOCH,
                agent: Agent::Account(AccountId::from("account_ada")),
                context: AggregateContext::default(),
                is_snapshot: false,
            },
        }
    }

    /// An invitation issued; one for an address has a token to forget whoever it is meant for.
    fn issuing(meant: Meant) -> Issuing {
        let forget_token = matches!(meant, Meant::ForAddress(_))
            .then(|| ForgetToken::drawn(GuestInvitationId::generate(OffsetDateTime::UNIX_EPOCH)));

        Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            issuer_membership_version: Some(Version::of(1)),
            meant,
            token: LinkToken::kept("the-secret-token".to_owned()),
            forget_token,
            password: Some(PasswordDigest::kept("$argon2id$digest".to_owned())),
            shared_as: SharedAs {
                name: "Draft".to_owned(),
                open_until: OffsetDateTime::from_unix_timestamp(1_700_000_000).ok(),
            },
            language: None,
            known: None,
        }
    }

    #[test]
    fn an_invitation_issued_is_published_without_its_token_or_its_password() {
        // given: an invitation issued, asking a password
        let issued = recorded(GuestInvitationEvent::Issued(issuing(Meant::ForAnyone {
            purpose: Purpose::new("Beta readers").expect("a purpose is fine"),
            at_most: Some(5),
        })));

        // when: it is published
        let message = message_for(&issued).expect("an invitation issued is published");

        // then: it lands on the issued key, telling what it invites to and for whom
        assert_eq!(message.routing.to_string(), guests_contract::ISSUED);
        assert_eq!(
            eventpublishing::published_in::<GuestInvitationEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestInvitationEventDTO::Issued {
                subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
                meant: PublishedMeantDTO::Anyone {
                    purpose: "Beta readers".to_owned(),
                    at_most: Some(5),
                },
                asks_password: true,
                token: None,
                forget_token: None,
                subject_name: "Draft".to_owned(),
                open_until: Some("2023-11-14T22:13:20Z".to_owned()),
                language: None,
            }
        );
        // and: neither its token nor its password goes out
        let told = message.payload.to_string();
        assert!(!told.contains("the-secret-token"));
        assert!(!told.contains("argon2"));
    }

    #[test]
    fn an_invitation_meant_for_an_address_is_published_with_the_address_its_tokens_and_its_language()
     {
        // given: an invitation issued for lena's address, mailed in German
        let for_lena = Issuing {
            language: Some(speech::Language::German),
            ..issuing(Meant::ForAddress(
                EmailAddress::new("lena@example.org").expect("an address is fine"),
            ))
        };
        let forget_token = for_lena.forget_token.as_ref().map(ForgetToken::written);
        let issued = recorded(GuestInvitationEvent::Issued(for_lena));

        // when: it is published
        let message = message_for(&issued).expect("an invitation issued is published");

        // then: it tells the address it is meant for, the token of its link, the token that forgets her,
        // and the language it is mailed in
        assert_eq!(
            eventpublishing::published_in::<GuestInvitationEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestInvitationEventDTO::Issued {
                subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
                meant: PublishedMeantDTO::Address {
                    email: "lena@example.org".to_owned(),
                },
                asks_password: true,
                token: Some("the-secret-token".to_owned()),
                forget_token: forget_token.clone(),
                subject_name: "Draft".to_owned(),
                open_until: Some("2023-11-14T22:13:20Z".to_owned()),
                language: Some("de".to_owned()),
            }
        );
        assert!(forget_token.is_some());
        // and: its password does not go out
        assert!(!message.payload.to_string().contains("argon2"));
    }

    #[test]
    fn an_invitation_shared_again_is_published_as_issued_on_its_own_key() {
        // given: lena's invitation shared again
        let for_lena = issuing(Meant::ForAddress(
            EmailAddress::new("lena@example.org").expect("an address is fine"),
        ));
        let forget_token = for_lena.forget_token.as_ref().map(ForgetToken::written);
        let shared = recorded(GuestInvitationEvent::SharedAgain(for_lena));

        // when: it is published
        let message = message_for(&shared).expect("an invitation shared again is published");

        // then: it lands on its own key, telling what an invitation issued tells
        assert_eq!(message.routing.to_string(), guests_contract::SHARED_AGAIN);
        assert_eq!(
            eventpublishing::published_in::<GuestInvitationEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestInvitationEventDTO::SharedAgain {
                subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
                meant: PublishedMeantDTO::Address {
                    email: "lena@example.org".to_owned(),
                },
                asks_password: true,
                token: Some("the-secret-token".to_owned()),
                forget_token,
                subject_name: "Draft".to_owned(),
                open_until: Some("2023-11-14T22:13:20Z".to_owned()),
                language: None,
            }
        );
        // and: its password does not go out
        assert!(!message.payload.to_string().contains("argon2"));
    }

    #[test]
    fn a_guest_joined_is_published_with_their_name_without_their_address_or_access_token() {
        // given: priya joined, leaving her address
        let token = AccessToken::given("priyas-access-token");
        let invitation = GuestInvitationId::generate(OffsetDateTime::UNIX_EPOCH);
        let joined = GuestEvent::Joined(joining_as(
            invitation,
            Joiner::Named {
                name: GuestName::new("Priya").expect("a name is fine"),
                email: Some(EmailAddress::new("priya@example.org").expect("an address is fine")),
                access_token: token.digest(),
            },
        ));

        // when: it is published
        let message =
            guest_message_for(&guest_recorded(joined)).expect("a guest joined is published");

        // then: it lands on the joined key, telling through what they joined, to what, and their name
        assert_eq!(message.routing.to_string(), guests_contract::JOINED);
        assert_eq!(
            eventpublishing::published_in::<GuestEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestEventDTO::Joined {
                invitation: invitation.to_string(),
                subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
                who: JoinerDTO::Named {
                    name: "Priya".to_owned(),
                },
            }
        );
        // and: neither their address nor their access token goes out, as it is or digested
        let told = message.payload.to_string();
        assert!(!told.contains("priya@example.org"));
        assert!(!told.contains("priyas-access-token"));
        assert!(!told.contains(token.digest().as_str()));
    }

    #[test]
    fn an_account_joined_is_published_by_its_id() {
        // given: ada, an account, joined as herself
        let invitation = GuestInvitationId::generate(OffsetDateTime::UNIX_EPOCH);
        let joined = GuestEvent::Joined(joining_as(
            invitation,
            Joiner::Account(AccountId::from("account_ada")),
        ));

        // when: it is published
        let message =
            guest_message_for(&guest_recorded(joined)).expect("an account joined is published");

        // then: it lands on the joined key, telling through what she joined, to what, and her account
        assert_eq!(message.routing.to_string(), guests_contract::JOINED);
        assert_eq!(
            eventpublishing::published_in::<GuestEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestEventDTO::Joined {
                invitation: invitation.to_string(),
                subject: SubjectDTO::ReadingCopy("copy_loom".to_owned()),
                who: JoinerDTO::Account {
                    account: "account_ada".to_owned(),
                },
            }
        );
    }

    #[test]
    fn a_guest_forgotten_is_published() {
        // given: a guest forgotten
        let forgotten = guest_recorded(GuestEvent::Forgotten {
            delete_comments: true,
        });

        // when: it is published
        let message = guest_message_for(&forgotten).expect("a guest forgotten is published");

        // then: it lands on the forgotten key, telling nothing but that
        assert_eq!(message.routing.to_string(), guests_contract::FORGOTTEN);
        assert_eq!(
            eventpublishing::published_in::<GuestEventDTO>(&message)
                .expect("the body reads back")
                .event
                .body,
            GuestEventDTO::Forgotten {
                delete_comments: true
            }
        );
    }

    #[test]
    fn whom_a_project_knows_joined_is_published_by_the_guest_without_the_address_or_name() {
        // given: priya joined the loom by her address
        let guest = GuestId::generate(clock::at(1_700_000_000));
        let joined = known_recorded(KnownProjectGuestEvent::Joined {
            project: ProjectLink::from("project_loom"),
            who: KnownAs::Address(EmailAddress::new("priya@example.org").expect("fine")),
            guest,
            name: Some(GuestName::kept("Priya Raman".to_owned())),
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            invited_address: Some(EmailAddress::new("priya@example.org").expect("fine")),
        });

        // when: it is published
        let message = known_project_guest_message_for(&joined).expect("joining is published");

        // then: it lands on the joined key, telling the guest, and the project in the context
        assert_eq!(
            message.routing.to_string(),
            guests_contract::known_project_guest::JOINED
        );
        let told = eventpublishing::published_in::<KnownProjectGuestEventDTO>(&message)
            .expect("the body reads back");
        assert_eq!(
            told.event.body,
            KnownProjectGuestEventDTO::Joined {
                guest: guest.to_string(),
            }
        );
        assert_eq!(
            eventpublishing::context_in(&message).get(projects_contract::context::PROJECT),
            Some("project_loom")
        );
        // and: her address and her name are nowhere in it
        assert!(!message.payload.to_string().contains("priya@example.org"));
        assert!(!message.payload.to_string().contains("Priya Raman"));
    }

    #[test]
    fn a_consent_given_withdrawn_contact_a_rename_a_guest_left_and_forgotten_are_published_on_their_keys()
     {
        // given: each of them
        let guest = GuestId::generate(clock::at(1_700_000_000));
        for (event, key, body) in [
            (
                KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
                guests_contract::known_project_guest::CONSENT_GIVEN,
                KnownProjectGuestEventDTO::ConsentGiven {
                    purpose: guests_contract::purpose::MENTIONS_BY_MAIL.to_owned(),
                },
            ),
            (
                KnownProjectGuestEvent::ConsentWithdrawn(Consent::MentionsByMail),
                guests_contract::known_project_guest::CONSENT_WITHDRAWN,
                KnownProjectGuestEventDTO::ConsentWithdrawn {
                    purpose: guests_contract::purpose::MENTIONS_BY_MAIL.to_owned(),
                },
            ),
            (
                KnownProjectGuestEvent::Contacted,
                guests_contract::known_project_guest::CONTACTED,
                KnownProjectGuestEventDTO::Contacted,
            ),
            (
                KnownProjectGuestEvent::Renamed(GuestName::kept("Priya Raman".to_owned())),
                guests_contract::known_project_guest::RENAMED,
                KnownProjectGuestEventDTO::Renamed,
            ),
            (
                KnownProjectGuestEvent::Left(guest),
                guests_contract::known_project_guest::LEFT,
                KnownProjectGuestEventDTO::Left {
                    guest: guest.to_string(),
                },
            ),
            (
                KnownProjectGuestEvent::Forgotten,
                guests_contract::known_project_guest::FORGOTTEN,
                KnownProjectGuestEventDTO::Forgotten,
            ),
        ] {
            // when: it is published
            let message =
                known_project_guest_message_for(&known_recorded(event)).expect("it is published");

            // then: it lands on its key, telling what happened
            assert_eq!(message.routing.to_string(), key);
            assert_eq!(
                eventpublishing::published_in::<KnownProjectGuestEventDTO>(&message)
                    .expect("the body reads back")
                    .event
                    .body,
                body
            );
        }
    }

    fn known_recorded(event: KnownProjectGuestEvent) -> Recorded<KnownProjectGuestEvent> {
        Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from("known_project_guest_1".to_owned()),
                kind: KNOWN_PROJECT_GUEST_KIND,
                version: Version::of(1),
                occurred_at: OffsetDateTime::UNIX_EPOCH,
                agent: Agent::System,
                context: AggregateContext::default()
                    .with(projects_contract::context::PROJECT, "project_loom"),
                is_snapshot: false,
            },
        }
    }

    fn joining_as(invitation: GuestInvitationId, who: Joiner) -> Joining {
        Joining {
            invitation,
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            through: Through::Purpose(Purpose::new("Writing group").expect("a purpose is fine")),
            who,
            language: None,
        }
    }

    fn guest_recorded(event: GuestEvent) -> Recorded<GuestEvent> {
        Recorded {
            event,
            metadata: EventMetadata {
                aggregate: AggregateId::from("guest_1".to_owned()),
                kind: GUEST_KIND,
                version: Version::of(1),
                occurred_at: OffsetDateTime::UNIX_EPOCH,
                agent: Agent::System,
                context: AggregateContext::default(),
                is_snapshot: false,
            },
        }
    }
}
