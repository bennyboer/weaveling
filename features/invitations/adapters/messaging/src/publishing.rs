use clock::text;
use eventsourcing::Recorded;
use invitations_contract::{InvitationEventDTO, ScopeDTO, decline_reason, role};
use invitations_core::{DeclineReason, InvitationEvent, Role, Scope};
use messaging::Message;

pub fn message_for(happened: &Recorded<InvitationEvent>) -> Option<Message> {
    eventpublishing::message_for(happened, to_event_dto)
}

fn to_event_dto(event: &InvitationEvent) -> Option<InvitationEventDTO> {
    Some(match event {
        InvitationEvent::Issued {
            to,
            digest,
            token,
            until,
            scope,
            by_an_operator,
            for_account,
        } => InvitationEventDTO::Issued {
            to: to.to_string(),
            digest: digest.as_str().to_owned(),
            token: token.as_ref().map(|token| token.as_str().to_owned()),
            until: text::serialize(*until),
            scope: to_scope_dto(scope),
            by_an_operator: *by_an_operator,
            for_account: for_account.as_ref().map(ToString::to_string),
        },
        InvitationEvent::Accepted { scope } => InvitationEventDTO::Accepted {
            scope: to_scope_dto(scope),
        },
        InvitationEvent::Withdrawn => InvitationEventDTO::Withdrawn,
        InvitationEvent::Declined { reason } => InvitationEventDTO::Declined {
            reason: declined_for(*reason).to_owned(),
        },
        InvitationEvent::Retired => InvitationEventDTO::Retired,
        InvitationEvent::Snapshotted { .. } => return None,
    })
}

fn to_scope_dto(scope: &Scope) -> ScopeDTO {
    match scope {
        Scope::Instance => ScopeDTO::Instance,
        Scope::Project { project, role } => ScopeDTO::Project {
            project: project.to_string(),
            role: to_role_name(*role).to_owned(),
        },
    }
}

fn to_role_name(given: Role) -> &'static str {
    match given {
        Role::Owner => role::OWNER,
        Role::Author => role::AUTHOR,
        Role::Reader => role::READER,
    }
}

fn declined_for(reason: DeclineReason) -> &'static str {
    match reason {
        DeclineReason::AddressHasAccount => decline_reason::ADDRESS_HAS_ACCOUNT,
        DeclineReason::TurnedDown => decline_reason::TURNED_DOWN,
    }
}

#[cfg(test)]
mod tests {
    use email::EmailAddress;
    use eventsourcing::{Agent, AggregateContext, AggregateId, Event, EventMetadata, Version};
    use invitations_contract::{ACCEPTED, DECLINED, EVERY_INVITATION, ISSUED, RETIRED, WITHDRAWN};
    use invitations_core::{
        InvitationId, InvitationToken, InvitationTokenDigest, KIND, Outcome, ProjectLink,
    };
    use messaging::Subscription;
    use time::Duration;

    use super::*;

    fn ada() -> EmailAddress {
        EmailAddress::new("ada@example.com").expect("a plain address")
    }

    fn recorded(id: &InvitationId, event: InvitationEvent) -> Recorded<InvitationEvent> {
        Recorded {
            metadata: EventMetadata {
                aggregate: AggregateId::from(id),
                kind: KIND,
                version: Version::of(1),
                agent: Agent::Account("account_1".into()),
                occurred_at: clock::at(1_000),
                is_snapshot: event.is_snapshot(),
                context: AggregateContext::default(),
            },
            event,
        }
    }

    fn an_issue() -> InvitationEvent {
        InvitationEvent::Issued {
            to: ada(),
            digest: InvitationTokenDigest::kept("ab12".to_owned()),
            token: Some(InvitationToken::presented("token_for_ada")),
            until: clock::at(1_000) + Duration::days(7),
            scope: Scope::Instance,
            by_an_operator: true,
            for_account: None,
        }
    }

    fn everything_worth_publishing() -> Vec<(InvitationEvent, &'static str)> {
        vec![
            (an_issue(), ISSUED),
            (
                InvitationEvent::Accepted {
                    scope: Scope::Instance,
                },
                ACCEPTED,
            ),
            (InvitationEvent::Withdrawn, WITHDRAWN),
            (
                InvitationEvent::Declined {
                    reason: DeclineReason::AddressHasAccount,
                },
                DECLINED,
            ),
            (InvitationEvent::Retired, RETIRED),
        ]
    }

    #[test]
    fn every_event_lands_on_the_routing_key_the_contract_declares() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // then: each event worth publishing lands on the key the contract declares, within every invitation's
        for (event, declared) in everything_worth_publishing() {
            assert_eq!(
                eventpublishing::routing_for(KIND, event.name()).to_string(),
                declared
            );
            let message = message_for(&recorded(&id, event)).expect("published");
            assert_eq!(message.routing.to_string(), declared);
            assert!(
                Subscription::parse(EVERY_INVITATION)
                    .expect("a declared pattern")
                    .covers(&message.routing)
            );
        }
        // and: every invitation's is everything of the kind
        assert_eq!(eventpublishing::everything_from(KIND), EVERY_INVITATION);
    }

    #[test]
    fn an_issue_tells_to_whom_by_what_digest_and_token_until_when_and_nothing_else_tells_the_address()
     {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // when: its issue is published
        let issued = body_published_for(&recorded(&id, an_issue()));
        // then: it tells to whom, by what digest and token, and until when
        assert_eq!(
            issued,
            InvitationEventDTO::Issued {
                to: "ada@example.com".to_owned(),
                digest: "ab12".to_owned(),
                token: Some("token_for_ada".to_owned()),
                until: "1970-01-08T00:16:40Z".to_owned(),
                scope: ScopeDTO::Instance,
                by_an_operator: true,
                for_account: None,
            },
            "an invitation issued tells its address and its link's token, judged so, as notifications mails it"
        );
        // and: nothing else published tells the address
        for event in [
            InvitationEvent::Accepted {
                scope: Scope::Instance,
            },
            InvitationEvent::Withdrawn,
            InvitationEvent::Declined {
                reason: DeclineReason::AddressHasAccount,
            },
        ] {
            let told = message_for(&recorded(&id, event))
                .expect("published")
                .payload
                .to_string();
            assert!(!told.contains("ada@example.com"), "{told}");
        }
    }

    #[test]
    fn an_acceptance_tells_into_which_project_as_what() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // when: its acceptance into a project is published
        let accepted = body_published_for(&recorded(
            &id,
            InvitationEvent::Accepted {
                scope: Scope::Project {
                    project: ProjectLink::from("project_1"),
                    role: Role::Author,
                },
            },
        ));

        // then: it tells into which project as what
        assert_eq!(
            accepted,
            InvitationEventDTO::Accepted {
                scope: ScopeDTO::Project {
                    project: "project_1".to_owned(),
                    role: "author".to_owned(),
                },
            },
            "an acceptance tells where the account was invited into and for which role, the account being its agent"
        );
    }

    #[test]
    fn an_issue_into_a_project_tells_which_as_what_and_whether_an_operator_issued_it() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // when: its issue into a project as each role is published
        for (role, named) in [
            (Role::Owner, "owner"),
            (Role::Author, "author"),
            (Role::Reader, "reader"),
        ] {
            let issued = body_published_for(&recorded(
                &id,
                InvitationEvent::Issued {
                    to: ada(),
                    digest: InvitationTokenDigest::kept("ab12".to_owned()),
                    token: None,
                    until: clock::at(1_000),
                    scope: Scope::Project {
                        project: ProjectLink::from("project_1"),
                        role,
                    },
                    by_an_operator: false,
                    for_account: None,
                },
            ));

            // then: it tells which project, as what and that no operator issued it
            assert_eq!(
                issued,
                InvitationEventDTO::Issued {
                    to: "ada@example.com".to_owned(),
                    digest: "ab12".to_owned(),
                    token: None,
                    until: "1970-01-01T00:16:40Z".to_owned(),
                    scope: ScopeDTO::Project {
                        project: "project_1".to_owned(),
                        role: named.to_owned(),
                    },
                    by_an_operator: false,
                    for_account: None,
                }
            );
        }
    }

    #[test]
    fn a_decline_tells_why() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // then: its declining for each reason tells why
        for (reason, told) in [
            (DeclineReason::AddressHasAccount, "address-has-account"),
            (DeclineReason::TurnedDown, "turned-down"),
        ] {
            assert_eq!(
                body_published_for(&recorded(&id, InvitationEvent::Declined { reason })),
                InvitationEventDTO::Declined {
                    reason: told.to_owned()
                }
            );
        }
    }

    fn body_published_for(happened: &Recorded<InvitationEvent>) -> InvitationEventDTO {
        eventpublishing::published_in::<InvitationEventDTO>(
            &message_for(happened).expect("published"),
        )
        .expect("readable")
        .event
        .body
    }

    #[test]
    fn the_name_on_the_wire_is_the_name_of_the_event_and_the_invitation_reads_back() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // when: each event worth publishing is published
        for (event, _) in everything_worth_publishing() {
            let expected = event.name().as_str().to_owned();
            let message = message_for(&recorded(&id, event)).expect("published");

            // then: the name on the wire is the event's
            assert_eq!(message.payload["event"]["name"], expected);
            // and: the invitation reads back
            assert_eq!(
                eventpublishing::aggregate_in::<InvitationId>(&message).expect("readable"),
                id
            );
        }
    }

    #[test]
    fn a_snapshot_is_not_published_at_all() {
        // given: an invitation
        let id = InvitationId::generate(clock::at(1_000));

        // then: its snapshot is not published
        assert!(
            message_for(&recorded(
                &id,
                InvitationEvent::Snapshotted {
                    to: ada(),
                    digest: InvitationTokenDigest::kept("ab12".to_owned()),
                    scope: Scope::Instance,
                    by_an_operator: true,
                    issued_by: None,
                    issued_at: clock::at(1_000),
                    until: clock::at(1_000) + Duration::days(7),
                    outcome: Outcome::Open,
                    settled_at: None,
                    retired: false,
                    for_account: None,
                }
            ))
            .is_none()
        );
    }
}
