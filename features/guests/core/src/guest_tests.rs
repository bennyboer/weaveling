use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, EventMetadata, Version,
};
use projects_contract::context;

use crate::guest::*;
use crate::guest_name::GuestName;
use crate::id::GuestInvitationId;
use crate::invitation::Purpose;
use crate::secrets::AccessToken;
use crate::subject::{ProjectLink, ReadingCopyLink, Subject};

fn joining() -> Joining {
    joining_as(Joiner::Named {
        name: GuestName::new("Priya").expect("a name is fine"),
        email: Some(EmailAddress::new("priya@example.org").expect("an address is fine")),
        access_token: AccessToken::drawn().digest(),
    })
}

fn joining_as(who: Joiner) -> Joining {
    Joining {
        invitation: GuestInvitationId::generate(clock::at(1_000)),
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
        project: ProjectLink::from("project_loom"),
        through: Purpose::new("Writing group").expect("a purpose is fine"),
        who,
    }
}

fn at(seconds: i64) -> EventMetadata {
    EventMetadata {
        aggregate: AggregateId::from("guest_1".to_owned()),
        kind: GUEST_KIND,
        version: Version::of(1),
        occurred_at: clock::at(seconds),
        agent: Agent::System,
        context: AggregateContext::default(),
        is_snapshot: false,
    }
}

#[test]
fn a_guest_joins_once_and_is_rebuilt_from_its_snapshot_in_its_project() {
    // expect: joining joins
    let priya = joining();
    assert_eq!(
        Guest::begin(GuestCommand::Join(priya.clone()), &Agent::System),
        Ok(vec![GuestEvent::Joined(priya.clone())])
    );

    // given: a guest who joined
    let guest = Guest::from_first(&GuestEvent::Joined(priya.clone()), &at(2_000))
        .expect("a guest begins when they join");

    // then: they do not join again
    assert_eq!(
        guest.decide(GuestCommand::Join(priya), &Agent::System),
        Err(GuestRefused::AlreadyJoined)
    );
    // and: rebuilt from a snapshot they are as they were, in their project
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(3_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt, guest);
    assert_eq!(rebuilt.joined_at(), clock::at(2_000));
    assert_eq!(
        rebuilt.context().get(context::PROJECT),
        Some("project_loom")
    );
}

#[test]
fn a_guest_s_access_token_renewed_lets_in_alone_and_is_kept_through_a_snapshot() {
    // given: a guest who joined
    let priya = joining();
    let mut guest = Guest::from_first(&GuestEvent::Joined(priya.clone()), &at(2_000))
        .expect("a guest begins when they join");
    assert_eq!(guest.joined().who.access_token(), priya.who.access_token());

    // when: their access token is renewed
    let renewed = AccessToken::drawn().digest();
    assert_eq!(
        guest.decide(
            GuestCommand::RenewAccessToken(renewed.clone()),
            &Agent::System
        ),
        Ok(vec![GuestEvent::AccessTokenRenewed(renewed.clone())])
    );
    guest.apply(&GuestEvent::AccessTokenRenewed(renewed.clone()), &at(3_000));

    // then: the new one is theirs, and the one they joined with no more
    assert_eq!(guest.joined().who.access_token(), Some(&renewed));
    assert_ne!(guest.joined().who.access_token(), priya.who.access_token());
    // and: rebuilt from a snapshot, it is still the new one
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(4_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt.joined().who.access_token(), Some(&renewed));
    // and: no token is renewed for a guest who never joined
    assert_eq!(
        Guest::begin(GuestCommand::RenewAccessToken(renewed), &Agent::System),
        Err(GuestRefused::NotJoinedYet)
    );
}

#[test]
fn a_guest_goes_by_another_name_kept_through_a_snapshot_and_the_same_name_changes_nothing() {
    // given: a guest who joined as priya
    let mut guest = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    let renamed = GuestName::new("Priya R.").expect("a name is fine");

    // when: she asks to go by another name
    let decided = guest.decide(GuestCommand::Rename(renamed.clone()), &Agent::System);

    // then: she is renamed
    assert_eq!(decided, Ok(vec![GuestEvent::Renamed(renamed.clone())]));
    guest.apply(&GuestEvent::Renamed(renamed.clone()), &at(3_000));
    assert_eq!(guest.joined().who.name(), Some(&renamed));
    // and: the name is kept through a snapshot
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(4_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt.joined().who.name(), Some(&renamed));
    // and: asking for the name she already goes by changes nothing
    assert_eq!(
        guest.decide(GuestCommand::Rename(renamed), &Agent::System),
        Ok(vec![])
    );
}

#[test]
fn nobody_is_renamed_before_they_joined() {
    // expect: a rename that begins a guest is refused
    assert_eq!(
        Guest::begin(
            GuestCommand::Rename(GuestName::new("Priya").expect("a name is fine")),
            &Agent::System
        ),
        Err(GuestRefused::NotJoinedYet)
    );
}

#[test]
fn an_account_that_joined_is_neither_renamed_nor_given_a_link_of_its_own() {
    // given: ada, an account, who joined as herself
    let ada = joining_as(Joiner::Account(AccountId::from("account_ada")));
    let guest = Guest::from_first(&GuestEvent::Joined(ada.clone()), &at(2_000))
        .expect("a guest begins when they join");

    // when: she is renamed, or given an access token
    let renamed = guest.decide(
        GuestCommand::Rename(GuestName::new("Ada L.").expect("a name is fine")),
        &Agent::System,
    );
    let given_a_link = guest.decide(
        GuestCommand::RenewAccessToken(AccessToken::drawn().digest()),
        &Agent::System,
    );

    // then: both are refused, as she goes by her own name and comes back signed in
    assert_eq!(renamed, Err(GuestRefused::JoinedAsAccount));
    assert_eq!(given_a_link, Err(GuestRefused::JoinedAsAccount));
    // and: she has neither name nor link of her own
    assert_eq!(guest.joined().who.name(), None);
    assert_eq!(guest.joined().who.access_token(), None);
    // and: rebuilt from a snapshot she is as she was
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(3_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt.joined(), &ada);
}

#[test]
fn a_guest_shut_out_is_kept_out_through_a_snapshot_until_let_back_in_and_asking_twice_changes_nothing()
 {
    // given: a guest who joined
    let mut guest = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    assert!(!guest.is_shut_out());
    let admitted = Admission {
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
        account: None,
    };

    // when: they are shut out
    assert_eq!(
        guest.decide(GuestCommand::ShutOut, &Agent::System),
        Ok(vec![GuestEvent::ShutOut(admitted.clone())])
    );
    guest.apply(&GuestEvent::ShutOut(admitted.clone()), &at(3_000));

    // then: they are shut out since then, kept so through a snapshot
    assert_eq!(guest.shut_out_at(), Some(clock::at(3_000)));
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(4_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt.shut_out_at(), Some(clock::at(3_000)));
    // and: shutting them out again changes nothing
    assert_eq!(
        guest.decide(GuestCommand::ShutOut, &Agent::System),
        Ok(vec![])
    );

    // when: they are let back in
    assert_eq!(
        guest.decide(GuestCommand::LetBackIn, &Agent::System),
        Ok(vec![GuestEvent::LetBackIn(admitted.clone())])
    );
    guest.apply(&GuestEvent::LetBackIn(admitted), &at(5_000));

    // then: they are let in again, and letting them in again changes nothing
    assert!(!guest.is_shut_out());
    assert_eq!(
        guest.decide(GuestCommand::LetBackIn, &Agent::System),
        Ok(vec![])
    );
    // and: nobody is shut out before they joined
    assert_eq!(
        Guest::begin(GuestCommand::ShutOut, &Agent::System),
        Err(GuestRefused::NotJoinedYet)
    );
}

#[test]
fn an_account_shut_out_is_told_as_the_account_it_joined_as() {
    // given: marta, who joined as her account
    let guest = Guest::from_first(
        &GuestEvent::Joined(joining_as(Joiner::Account(AccountId::from(
            "account_marta",
        )))),
        &at(2_000),
    )
    .expect("a guest begins when they join");

    // expect: being shut out tells her account and the subject she joined
    assert_eq!(
        guest.decide(GuestCommand::ShutOut, &Agent::System),
        Ok(vec![GuestEvent::ShutOut(Admission {
            subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
            account: Some(AccountId::from("account_marta")),
        })])
    );
}
