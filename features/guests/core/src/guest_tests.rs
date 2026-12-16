use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, EventMetadata, Version,
};
use guests_contract::context as guest_context;
use projects_contract::context;

use crate::guest::*;
use crate::guest_name::GuestName;
use crate::id::{GuestId, GuestInvitationId};
use crate::invitation::Purpose;
use crate::secrets::{AccessToken, OneTimeToken, OneTimeTokenDigest};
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
        through: Through::Purpose(Purpose::new("Writing group").expect("a purpose is fine")),
        who,
        language: None,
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

    // when: they are shut out
    assert_eq!(
        guest.decide(GuestCommand::ShutOut, &Agent::System),
        Ok(vec![GuestEvent::ShutOut])
    );
    guest.apply(&GuestEvent::ShutOut, &at(3_000));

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
        Ok(vec![GuestEvent::LetBackIn])
    );
    guest.apply(&GuestEvent::LetBackIn, &at(5_000));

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
fn a_guest_s_events_tell_the_subject_and_the_account_they_joined_as_in_their_context() {
    // given: priya, who joined without an account, and marta, who joined as her account
    let priya = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    let marta = Guest::from_first(
        &GuestEvent::Joined(joining_as(Joiner::Account(AccountId::from(
            "account_marta",
        )))),
        &at(2_000),
    )
    .expect("a guest begins when they join");

    // expect: each tells the project and the subject, and marta her account
    for (guest, account) in [(&priya, None), (&marta, Some("account_marta"))] {
        let told = guest.context();
        assert_eq!(told.get(context::PROJECT), Some("project_loom"));
        assert_eq!(
            told.get(guest_context::SUBJECT),
            Some("reading_copy:copy_loom")
        );
        assert_eq!(told.get(guest_context::ACCOUNT), account);
    }
}

#[test]
fn a_guest_is_forgotten_whatever_became_of_them() {
    // given: a guest who joined, and one shut out since
    let joined = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    let mut shut_out = joined.clone();
    shut_out.apply(&GuestEvent::ShutOut, &at(3_000));

    // then: each is forgotten, saying whether their comments are to be deleted too
    for guest in [joined, shut_out] {
        for delete_comments in [false, true] {
            assert_eq!(
                guest.decide(GuestCommand::Forget { delete_comments }, &Agent::System),
                Ok(vec![GuestEvent::Forgotten { delete_comments }])
            );
        }
    }
    // and: nobody is forgotten who never joined
    assert_eq!(
        Guest::begin(
            GuestCommand::Forget {
                delete_comments: false
            },
            &Agent::System
        ),
        Err(GuestRefused::NotJoinedYet)
    );
}

#[test]
fn a_shut_out_settles_once_and_is_cleared_once_let_back_in() {
    // given: a guest shut out
    let joined = joining();
    let mut guest = Guest::from_first(&GuestEvent::Joined(joined), &at(2_000))
        .expect("a guest begins when they join");
    assert_eq!(
        guest.decide(GuestCommand::SettleShutOut, &Agent::System),
        Ok(vec![])
    );
    guest.apply(&GuestEvent::ShutOut, &at(3_000));

    // when: their shut-out settles
    assert_eq!(
        guest.decide(GuestCommand::SettleShutOut, &Agent::System),
        Ok(vec![GuestEvent::ShutOutSettled])
    );
    guest.apply(&GuestEvent::ShutOutSettled, &at(4_000));

    // then: it is settled, kept so through a snapshot, and settling it again changes nothing
    assert!(guest.is_shut_out_settled());
    let rebuilt = Guest::from_first(&guest.snapshot(), &at(5_000)).expect("a snapshot begins it");
    assert!(rebuilt.is_shut_out_settled());
    assert_eq!(
        guest.decide(GuestCommand::SettleShutOut, &Agent::System),
        Ok(vec![])
    );

    // when: they are let back in, as a settled shut-out may still be undone, and shut out once more
    assert_eq!(
        guest.decide(GuestCommand::LetBackIn, &Agent::System),
        Ok(vec![GuestEvent::LetBackIn])
    );
    guest.apply(&GuestEvent::LetBackIn, &at(6_000));
    assert!(!guest.is_shut_out_settled());
    guest.apply(&GuestEvent::ShutOut, &at(7_000));

    // then: the new shut-out settles of its own
    assert_eq!(
        guest.decide(GuestCommand::SettleShutOut, &Agent::System),
        Ok(vec![GuestEvent::ShutOutSettled])
    );
}

fn a_one_time_token() -> OneTimeTokenDigest {
    OneTimeToken::drawn(GuestId::generate(clock::at(1_000))).digest()
}

/// The guest as it is once the command's events are applied at that time.
fn after(mut guest: Guest, command: GuestCommand, seconds: i64) -> Guest {
    for event in guest
        .decide(command, &Agent::System)
        .expect("the command is taken")
    {
        guest.apply(&event, &at(seconds));
    }

    guest
}

#[test]
fn a_guest_is_issued_one_time_tokens_each_used_once_and_an_account_is_issued_none() {
    // given: priya, who joined
    let priya = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    let once = a_one_time_token();

    // when: a one-time token is issued for her
    let issued = after(priya, GuestCommand::IssueOneTimeToken(once.clone()), 3_000);

    // then: it signs her in
    assert!(issued.one_time_token_valid_at(&once, clock::at(3_001)));

    // when: it is used
    let used = after(issued, GuestCommand::UseOneTimeToken(once.clone()), 4_000);

    // then: it signs her in no more, and is not used again
    assert!(!used.one_time_token_valid_at(&once, clock::at(4_001)));
    assert_eq!(
        used.decide(GuestCommand::UseOneTimeToken(once.clone()), &Agent::System),
        Err(GuestRefused::OneTimeTokenNotThere)
    );
    // and: a token never issued is not used either
    assert_eq!(
        used.decide(
            GuestCommand::UseOneTimeToken(a_one_time_token()),
            &Agent::System
        ),
        Err(GuestRefused::OneTimeTokenNotThere)
    );

    // when: an account that joined as itself is to be issued one
    let ada = Guest::from_first(
        &GuestEvent::Joined(joining_as(Joiner::Account(AccountId::from("account_ada")))),
        &at(2_000),
    )
    .expect("a guest begins when they join");

    // then: it is refused, as an account signs in as itself
    assert_eq!(
        ada.decide(GuestCommand::IssueOneTimeToken(once), &Agent::System),
        Err(GuestRefused::JoinedAsAccount)
    );
}

#[test]
fn a_one_time_token_is_valid_for_a_week_kept_through_a_snapshot_and_let_go_after() {
    // given: a one-time token issued for priya
    let week = ONE_TIME_TOKEN_VALID_FOR.whole_seconds();
    let priya = Guest::from_first(&GuestEvent::Joined(joining()), &at(2_000))
        .expect("a guest begins when they join");
    let (first, second) = (a_one_time_token(), a_one_time_token());
    let issued = after(priya, GuestCommand::IssueOneTimeToken(first.clone()), 3_000);

    // then: it is valid until a week after, and no longer
    assert!(issued.one_time_token_valid_at(&first, clock::at(3_000 + week - 1)));
    assert!(!issued.one_time_token_valid_at(&first, clock::at(3_000 + week)));
    // and: a snapshot keeps it
    let rebuilt = Guest::from_first(&issued.snapshot(), &at(4_000)).expect("a snapshot begins it");
    assert_eq!(rebuilt, issued);

    // when: a week on, another is issued
    let later = after(
        rebuilt,
        GuestCommand::IssueOneTimeToken(second.clone()),
        3_000 + week,
    );

    // then: the first, run out, is let go, and is not used any more
    assert_eq!(
        later.decide(GuestCommand::UseOneTimeToken(first), &Agent::System),
        Err(GuestRefused::OneTimeTokenNotThere)
    );
    assert!(later.one_time_token_valid_at(&second, clock::at(3_000 + week)));
}
