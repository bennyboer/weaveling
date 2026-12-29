use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    PasswordDigest, PendingGuestInvitations, PendingInvitation, PendingInvitationId,
    ReadingCopyLink, Subject,
};
use serde_json::json;
use snapshots::Snapshotted;
use speech::Language;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryPendingGuestInvitations;

#[tokio::test]
async fn the_invitations_put_back_still_wait_for_their_subject() {
    // given: two invitations waiting for a copy, one asking a password in German
    let pending = InMemoryPendingGuestInvitations::new();
    let subject = Subject::ReadingCopy(ReadingCopyLink::from("reading_copy_1"));
    let with_password = PendingInvitation {
        id: PendingInvitationId::generate(clock::at(1_000)),
        subject: subject.clone(),
        asked_by: AccountId::from("account_1"),
        emails: vec![
            EmailAddress::new("ada@example.com").expect("a valid address"),
            EmailAddress::new("bob@example.com").expect("a valid address"),
        ],
        known: vec!["known_project_guest_1".to_owned()],
        password: Some(PasswordDigest::kept("$argon2id$digest".to_owned())),
        language: Language::German,
        asked_at: clock::at(1_000),
    };
    let without = PendingInvitation {
        id: PendingInvitationId::generate(clock::at(2_000)),
        known: Vec::new(),
        password: None,
        language: Language::Portuguese,
        asked_at: clock::at(2_000),
        ..with_password.clone()
    };
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    for each in [&with_password, &without] {
        pending
            .keep(&mut transaction, each)
            .await
            .expect("keeping should succeed");
    }
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into invitations begun anew
    let begun_anew = InMemoryPendingGuestInvitations::new();
    begun_anew
        .put_back(pending.held())
        .expect("the invitations read back what they wrote");

    // then: both still wait for the copy as they were
    assert_eq!(
        begun_anew
            .pending_on(&subject)
            .await
            .expect("listing should succeed"),
        vec![with_password, without]
    );
    // and: they hold the same
    assert_eq!(begun_anew.held(), pending.held());
}

#[test]
fn an_invitation_in_a_language_not_spoken_is_unreadable() {
    // given: pending invitations
    let pending = InMemoryPendingGuestInvitations::new();

    // when: one is put back in a language not spoken
    let put_back = pending.put_back(json!([{
        "id": "pending_invitation_0000000000000000000000",
        "subject": { "ReadingCopy": "reading_copy_1" },
        "asked_by": "account_1",
        "emails": [],
        "known": [],
        "password": null,
        "language": "nl",
        "asked_at": "2026-01-01T00:00:00Z"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
