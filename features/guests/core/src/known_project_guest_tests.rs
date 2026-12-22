use std::collections::BTreeSet;

use email::EmailAddress;
use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, EventMetadata, Version,
};

use crate::guest_name::GuestName;
use crate::id::{GuestId, KnownProjectGuestId};
use crate::known_project_guest::*;
use crate::subject::{ProjectLink, ReadingCopyLink, Subject};

fn priya() -> KnownAs {
    KnownAs::Address(EmailAddress::new("priya@example.org").expect("an address is fine"))
}

fn priya_name() -> GuestName {
    GuestName::new("Priya").expect("a name is fine")
}

fn copy_loom() -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from("copy_loom"))
}

fn guest(seconds: i64) -> GuestId {
    GuestId::generate(clock::at(seconds))
}

fn joined(guest: GuestId) -> KnownProjectGuestEvent {
    KnownProjectGuestEvent::Joined {
        project: ProjectLink::from("project_loom"),
        who: priya(),
        guest,
        name: Some(priya_name()),
        subject: copy_loom(),
        invited_address: None,
    }
}

fn mentions_by_mail() -> BTreeSet<Consent> {
    BTreeSet::from([Consent::MentionsByMail])
}

fn at(seconds: i64) -> EventMetadata {
    EventMetadata {
        aggregate: AggregateId::from("known_project_guest_1".to_owned()),
        kind: KNOWN_PROJECT_GUEST_KIND,
        version: Version::of(1),
        occurred_at: clock::at(seconds),
        agent: Agent::System,
        context: AggregateContext::default(),
        is_snapshot: false,
    }
}

fn known(events: &[KnownProjectGuestEvent]) -> KnownProjectGuest {
    let (first, rest) = events.split_first().expect("there is a first event");
    let mut known = KnownProjectGuest::from_first(first, &at(1_000)).expect("it begins");
    for event in rest {
        known.apply(event, &at(1_000));
    }

    known
}

#[test]
fn a_guest_joining_first_makes_them_known_with_what_they_consent_to() {
    // given: Priya joining a copy of the project, ticking mentions by mail
    let joining = guest(1_000);

    // when: she joins
    let events = KnownProjectGuest::begin(
        KnownProjectGuestCommand::Join {
            project: ProjectLink::from("project_loom"),
            who: priya(),
            guest: joining,
            name: Some(priya_name()),
            subject: copy_loom(),
            invited_address: None,
            consents: mentions_by_mail(),
        },
        &Agent::System,
    )
    .expect("a guest joining makes them known");

    // then: the project knows her, the guest she joined as and her consent
    assert_eq!(
        events,
        vec![
            KnownProjectGuestEvent::Joined {
                project: ProjectLink::from("project_loom"),
                who: priya(),
                guest: joining,
                name: Some(priya_name()),
                subject: copy_loom(),
                invited_address: None,
            },
            KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
        ]
    );
    let known = known(&events);
    assert_eq!(known.guests(), &BTreeSet::from([joining]));
    assert!(known.consents_to(Consent::MentionsByMail));
    // and: rebuilt from a snapshot she is as she was
    assert_eq!(
        KnownProjectGuest::from_first(&known.snapshot(), &at(2_000)),
        Some(known.clone())
    );
    // and: whoever hears of her learns the project, never her address
    assert_eq!(known.context().get(context::PROJECT), Some("project_loom"));
    assert_eq!(known.context().get(context::ACCOUNT), None);
}

#[test]
fn whoever_hears_of_them_learns_since_when_they_are_known_however_much_happened_since() {
    // given: Priya known since she first joined, at 1_000
    let mut known = KnownProjectGuest::from_first(&joined(guest(1_000)), &at(1_000))
        .expect("she becomes known");

    // when: she joins again and is contacted later, and is rebuilt from a snapshot later still
    known.apply(&joined(guest(5_000)), &at(5_000));
    known.apply(&KnownProjectGuestEvent::Contacted, &at(6_000));
    let rebuilt = KnownProjectGuest::from_first(&known.snapshot(), &at(9_000))
        .expect("she is rebuilt from her snapshot");

    // then: both tell she is known since her first joining
    for told in [known.context(), rebuilt.context()] {
        assert_eq!(
            told.get(context::KNOWN_SINCE),
            Some(clock::text::serialize(clock::at(1_000)).as_str()),
            "a life after she is forgotten begins its versions anew, so this is what tells the lives apart"
        );
    }
}

#[test]
fn joining_again_adds_the_guest_and_consents_but_never_withdraws_one() {
    // given: Priya known, consenting to mentions by mail
    let first = guest(1_000);
    let known = known(&[
        joined(first),
        KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
    ]);
    let second = guest(2_000);

    // when: she joins another copy, leaving the box unticked
    let again = known.decide(
        KnownProjectGuestCommand::Join {
            project: ProjectLink::from("project_loom"),
            who: priya(),
            guest: second,
            name: Some(priya_name()),
            subject: copy_loom(),
            invited_address: None,
            consents: BTreeSet::new(),
        },
        &Agent::System,
    );

    // then: the guest is added, the consent kept
    assert_eq!(again, Ok(vec![joined(second)]));
    // and: the same guest joining with a consent given already changes nothing
    assert_eq!(
        known.decide(
            KnownProjectGuestCommand::Join {
                project: ProjectLink::from("project_loom"),
                who: priya(),
                guest: first,
                name: Some(priya_name()),
                subject: copy_loom(),
                invited_address: None,
                consents: mentions_by_mail(),
            },
            &Agent::System,
        ),
        Ok(vec![])
    );
}

#[test]
fn they_keep_the_name_they_last_gave_the_copies_they_joined_and_the_address_last_invited() {
    // given: Priya joined the loom through a link anyone could use
    let mut known = known(&[joined(guest(1_000))]);
    let weft = Subject::ReadingCopy(ReadingCopyLink::from("copy_weft"));
    let invited = EmailAddress::new("priya@example.org").expect("an address is fine");

    // when: she joins the weft as Priya Raman, through a link made for her address, and the loom once more
    for (seconds, name, subject, invited_address) in [
        (2_000, "Priya Raman", weft.clone(), Some(invited.clone())),
        (3_000, "Priya Raman", copy_loom(), None),
    ] {
        let events = known
            .decide(
                KnownProjectGuestCommand::Join {
                    project: ProjectLink::from("project_loom"),
                    who: priya(),
                    guest: guest(seconds),
                    name: Some(GuestName::new(name).expect("a name is fine")),
                    subject,
                    invited_address,
                    consents: BTreeSet::new(),
                },
                &Agent::System,
            )
            .expect("joining again is fine");
        for event in &events {
            known.apply(event, &at(seconds));
        }
    }

    // then: she goes by the name she gave last
    assert_eq!(known.name().map(GuestName::as_str), Some("Priya Raman"));
    // and: the loom and the weft are kept once each, the first joined first
    assert_eq!(known.subjects(), [copy_loom(), weft]);
    // and: the address invited is kept, though she last came through a link for anyone
    assert_eq!(known.invited_address(), Some(&invited));
    // and: rebuilt from a snapshot she is as she was
    assert_eq!(
        KnownProjectGuest::from_first(&known.snapshot(), &at(4_000)),
        Some(known)
    );
}

#[test]
fn a_guest_renamed_renames_whom_the_project_knows_but_never_an_account() {
    // given: Priya known by her address, and ada by her account
    let mut priya = known(&[joined(guest(1_000))]);
    let ada = known(&[KnownProjectGuestEvent::Joined {
        project: ProjectLink::from("project_loom"),
        who: KnownAs::Account(AccountId::from("account_ada")),
        guest: guest(1_000),
        name: None,
        subject: copy_loom(),
        invited_address: None,
    }]);
    let raman = GuestName::new("Priya Raman").expect("a name is fine");

    // when: a guest of Priya's is renamed
    let renaming = priya.decide(
        KnownProjectGuestCommand::Rename(raman.clone()),
        &Agent::System,
    );
    priya.apply(&KnownProjectGuestEvent::Renamed(raman.clone()), &at(2_000));

    // then: she goes by the new name
    assert_eq!(
        renaming,
        Ok(vec![KnownProjectGuestEvent::Renamed(raman.clone())])
    );
    assert_eq!(priya.name(), Some(&raman));
    // and: the same name again changes nothing
    assert_eq!(
        priya.decide(
            KnownProjectGuestCommand::Rename(raman.clone()),
            &Agent::System
        ),
        Ok(vec![])
    );
    // and: an account is never renamed, as it goes by its own name
    assert_eq!(
        ada.decide(KnownProjectGuestCommand::Rename(raman), &Agent::System),
        Ok(vec![])
    );
    assert_eq!(ada.name(), None);
}

#[test]
fn a_consent_is_given_and_withdrawn_once() {
    // given: Priya known, consenting to nothing
    let known_without = known(&[joined(guest(1_000))]);

    // expect: withdrawing what she never gave changes nothing, giving it gives it
    assert_eq!(
        known_without.decide(
            KnownProjectGuestCommand::Withdraw(Consent::MentionsByMail),
            &Agent::System
        ),
        Ok(vec![])
    );
    assert_eq!(
        known_without.decide(
            KnownProjectGuestCommand::Give(Consent::MentionsByMail),
            &Agent::System
        ),
        Ok(vec![KnownProjectGuestEvent::ConsentGiven(
            Consent::MentionsByMail
        )])
    );

    // given: she gave it
    let mut known_with = known_without;
    known_with.apply(
        &KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
        &at(2_000),
    );

    // expect: giving it again changes nothing, withdrawing it withdraws it
    assert_eq!(
        known_with.decide(
            KnownProjectGuestCommand::Give(Consent::MentionsByMail),
            &Agent::System
        ),
        Ok(vec![])
    );
    assert_eq!(
        known_with.decide(
            KnownProjectGuestCommand::Withdraw(Consent::MentionsByMail),
            &Agent::System
        ),
        Ok(vec![KnownProjectGuestEvent::ConsentWithdrawn(
            Consent::MentionsByMail
        )])
    );
}

#[test]
fn they_are_forgotten_with_the_last_guest_they_joined_as_unless_they_may_be_invited_again() {
    // given: Priya known through two guests
    let (first, second) = (guest(1_000), guest(2_000));
    let mut known = known(&[joined(first), joined(second)]);

    // expect: a guest she never joined as leaving changes nothing
    assert_eq!(
        known.decide(
            KnownProjectGuestCommand::Leave(guest(3_000)),
            &Agent::System
        ),
        Ok(vec![])
    );
    // and: one of hers leaving leaves her known
    assert_eq!(
        known.decide(KnownProjectGuestCommand::Leave(first), &Agent::System),
        Ok(vec![KnownProjectGuestEvent::Left(first)])
    );

    // when: the first left
    known.apply(&KnownProjectGuestEvent::Left(first), &at(3_000));

    // then: the last leaving forgets her
    assert_eq!(
        known.decide(KnownProjectGuestCommand::Leave(second), &Agent::System),
        Ok(vec![
            KnownProjectGuestEvent::Left(second),
            KnownProjectGuestEvent::Forgotten,
        ])
    );

    // when: she allowed to be invited again
    known.apply(
        &KnownProjectGuestEvent::ConsentGiven(Consent::InviteAgain),
        &at(4_000),
    );

    // then: the last leaving leaves her known, without a guest
    assert_eq!(
        known.decide(KnownProjectGuestCommand::Leave(second), &Agent::System),
        Ok(vec![KnownProjectGuestEvent::Left(second)])
    );
    known.apply(&KnownProjectGuestEvent::Left(second), &at(5_000));
    assert!(known.guests().is_empty());
    assert!(known.is_reachable());
}

#[test]
fn an_account_stays_known_after_the_last_guest_it_joined_as() {
    // given: ada known by her account through one guest
    let only = guest(1_000);
    let known = known(&[KnownProjectGuestEvent::Joined {
        project: ProjectLink::from("project_loom"),
        who: KnownAs::Account(AccountId::from("account_ada")),
        guest: only,
        name: None,
        subject: copy_loom(),
        invited_address: None,
    }]);

    // expect: that guest leaving leaves her known, as an account can always be reached
    assert_eq!(
        known.decide(KnownProjectGuestCommand::Leave(only), &Agent::System),
        Ok(vec![KnownProjectGuestEvent::Left(only)])
    );
}

#[test]
fn only_someone_without_a_guest_left_and_not_contacted_since_is_forgotten_as_uncontacted() {
    // given: Priya, allowed to be invited again, joined at 1000 through one guest
    let only = guest(1_000);
    let mut known = known(&[
        joined(only),
        KnownProjectGuestEvent::ConsentGiven(Consent::InviteAgain),
    ]);
    let forgetting = |known: &KnownProjectGuest, since: i64| {
        known.decide(
            KnownProjectGuestCommand::ForgetIfUncontactedSince(clock::at(since)),
            &Agent::System,
        )
    };

    // expect: while her guest is left, she is kept however long ago she was contacted
    assert_eq!(forgetting(&known, 9_000), Ok(vec![]));

    // when: her guest left
    known.apply(&KnownProjectGuestEvent::Left(only), &at(2_000));

    // then: she is kept if contacted since, and forgotten if not
    assert_eq!(forgetting(&known, 1_000), Ok(vec![]));
    assert_eq!(
        forgetting(&known, 9_000),
        Ok(vec![KnownProjectGuestEvent::Forgotten])
    );
}

#[test]
fn being_invited_by_address_contacts_them_again() {
    // given: Priya known, having joined at 1000
    let mut known = known(&[joined(guest(1_000))]);

    // when: her address is invited again at 9000
    let contacting = known.decide(KnownProjectGuestCommand::Contact, &Agent::System);
    known.apply(&KnownProjectGuestEvent::Contacted, &at(9_000));

    // then: she was contacted then
    assert_eq!(contacting, Ok(vec![KnownProjectGuestEvent::Contacted]));
    assert_eq!(known.last_contacted_at(), clock::at(9_000));
    // and: rebuilt from a snapshot she was contacted then still
    assert_eq!(
        KnownProjectGuest::from_first(&known.snapshot(), &at(10_000))
            .map(|rebuilt| rebuilt.last_contacted_at()),
        Some(clock::at(9_000))
    );
}

#[test]
fn nothing_is_done_with_them_before_they_are_known() {
    // expect: consents, contact, renaming, leaving and forgetting refused before anyone joined
    for command in [
        KnownProjectGuestCommand::Give(Consent::MentionsByMail),
        KnownProjectGuestCommand::Withdraw(Consent::MentionsByMail),
        KnownProjectGuestCommand::Contact,
        KnownProjectGuestCommand::Rename(priya_name()),
        KnownProjectGuestCommand::Leave(guest(1_000)),
        KnownProjectGuestCommand::ForgetIfUncontactedSince(clock::at(1_000)),
    ] {
        assert_eq!(
            KnownProjectGuest::begin(command, &Agent::System),
            Err(KnownProjectGuestRefused::NotKnownYet)
        );
    }
}

#[test]
fn someone_is_one_known_guest_in_each_project_however_their_address_is_written() {
    // given: Priya by her address, written two ways, and an account
    let written_otherwise =
        KnownAs::Address(EmailAddress::new(" Priya@Example.org ").expect("fine"));
    let ada = KnownAs::Account(AccountId::from("account_ada"));
    let (loom, weft) = (
        ProjectLink::from("project_loom"),
        ProjectLink::from("project_weft"),
    );

    // expect: one known guest for her in a project, another in another project
    assert_eq!(
        KnownProjectGuestId::of(&loom, &priya()),
        KnownProjectGuestId::of(&loom, &written_otherwise)
    );
    assert_ne!(
        KnownProjectGuestId::of(&loom, &priya()),
        KnownProjectGuestId::of(&weft, &priya())
    );
    // and: an account is someone else
    assert_ne!(
        KnownProjectGuestId::of(&loom, &priya()),
        KnownProjectGuestId::of(&loom, &ada)
    );
    // and: whoever hears of the account learns it
    let known_ada = known(&[KnownProjectGuestEvent::Joined {
        project: loom,
        who: ada,
        guest: guest(1_000),
        name: None,
        subject: copy_loom(),
        invited_address: None,
    }]);
    assert_eq!(
        known_ada.context().get(context::ACCOUNT),
        Some("account_ada")
    );
}

#[test]
fn the_owners_forget_a_known_guest_while_their_guests_stay() {
    // given: Priya known, with two guests, consenting to mentions by mail
    let known = known(&[
        joined(guest(1_000)),
        joined(guest(2_000)),
        KnownProjectGuestEvent::ConsentGiven(Consent::MentionsByMail),
    ]);

    // when: the owners forget her
    let forgetting = known.decide(KnownProjectGuestCommand::Forget, &Agent::System);

    // then: she is forgotten whole at once, however many guests she has
    assert_eq!(forgetting, Ok(vec![KnownProjectGuestEvent::Forgotten]));
    // and: someone never known cannot be forgotten
    assert_eq!(
        KnownProjectGuest::begin(KnownProjectGuestCommand::Forget, &Agent::System),
        Err(KnownProjectGuestRefused::NotKnownYet)
    );
}
