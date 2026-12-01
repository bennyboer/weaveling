use eventsourcing::Recorded;
use guests_contract::{GuestInvitationEventDTO, SubjectDTO};
use guests_core::{GuestEvent, GuestInvitationEvent, Subject};
use messaging::Message;

/// The message an invitation's event goes out as; a snapshot goes out as none.
pub fn message_for(happened: &Recorded<GuestInvitationEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, body)
}

/// The message a guest's event goes out as.
// TODO G4c: a guest joined goes out, so the list of who joined is kept.
pub fn guest_message_for(_happened: &Recorded<GuestEvent>) -> Option<Message> {
    None
}

fn body(event: &GuestInvitationEvent) -> Option<GuestInvitationEventDTO> {
    Some(match event {
        GuestInvitationEvent::Issued(issued) => GuestInvitationEventDTO::Issued {
            subject: subject_dto(&issued.subject),
            purpose: issued.purpose.as_str().to_owned(),
            at_most: issued.at_most,
            asks_password: issued.password.is_some(),
        },
        GuestInvitationEvent::GuestJoined(guest) => GuestInvitationEventDTO::GuestJoined {
            guest: guest.to_string(),
        },
        GuestInvitationEvent::Withdrawn => GuestInvitationEventDTO::Withdrawn,
        GuestInvitationEvent::Deleted => GuestInvitationEventDTO::Deleted,
        GuestInvitationEvent::Snapshotted { .. } => return None,
    })
}

fn subject_dto(subject: &Subject) -> SubjectDTO {
    match subject {
        Subject::ReadingCopy(copy) => SubjectDTO::ReadingCopy(copy.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use eventsourcing::{AccountId, Agent, AggregateContext, AggregateId, EventMetadata, Version};
    use guests_core::{
        Issuing, KIND, LinkToken, PasswordDigest, ProjectLink, Purpose, ReadingCopyLink,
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

    #[test]
    fn an_invitation_issued_is_published_without_its_token_or_its_password() {
        // given: an invitation issued, asking a password
        let issued = recorded(GuestInvitationEvent::Issued(Issuing {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            project: ProjectLink::from("project_loom"),
            issued_by: Some(AccountId::from("account_ada")),
            purpose: Purpose::new("Beta readers").expect("a purpose is fine"),
            token: LinkToken::kept("the-secret-token".to_owned()),
            at_most: Some(5),
            password: Some(PasswordDigest::kept("$argon2id$digest".to_owned())),
        }));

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
                purpose: "Beta readers".to_owned(),
                at_most: Some(5),
                asks_password: true,
            }
        );
        // and: neither its token nor its password goes out
        let told = message.payload.to_string();
        assert!(!told.contains("the-secret-token"));
        assert!(!told.contains("argon2"));
    }
}
