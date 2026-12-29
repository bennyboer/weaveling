use email::EmailAddress;
use eventsourcing::AccountId;
use guests_core::{
    CatalogError, PasswordDigest, PendingGuestInvitations, PendingInvitation, PendingInvitationId,
    ReadingCopyLink, Subject,
};
use speech::Language;
use time::OffsetDateTime;
use transactions::{Transactions, Tried};

/// Where the conformance cases on the pending invitations run: the store on one backend, and its transactions.
#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Store: PendingGuestInvitations;

    async fn setup() -> Self;

    fn store(&self) -> &Self::Store;

    fn transactions(&self) -> &dyn Transactions;

    async fn cleanup(self);
}

fn a_copy(copy: &str) -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(copy))
}

/// Ada inviting the addresses to a copy at a moment, with no known guests and no password, in English.
fn an_invitation(copy: &str, emails: &[&str], asked_at: i64) -> PendingInvitation {
    PendingInvitation {
        id: PendingInvitationId::generate(clock::at(asked_at)),
        subject: crate::pending_suite::a_copy(copy),
        asked_by: AccountId::from("account_ada"),
        emails: emails
            .iter()
            .map(|email| EmailAddress::new(email).expect("an address is fine"))
            .collect(),
        known: Vec::new(),
        password: None,
        language: Language::English,
        asked_at: clock::at(asked_at),
    }
}

/// Keeps the invitation, in a transaction of its own.
async fn kept<W: Workbench>(bench: &W, pending: &PendingInvitation) {
    transactions::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .keep(transaction, pending)
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("keeping a pending invitation should succeed");
}

/// Lets go of the invitation, in a transaction of its own; answers whether it was still kept.
async fn forgotten<W: Workbench>(bench: &W, id: &PendingInvitationId) -> bool {
    transactions::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .forget(transaction, id)
            .await
            .map_err(Tried::Refused)
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("forgetting a pending invitation should succeed")
}

async fn asked_before_forgotten<W: Workbench>(
    bench: &W,
    before: OffsetDateTime,
    at_most: u64,
) -> u64 {
    transactions::retrying!(bench.transactions(), |transaction| {
        bench
            .store()
            .forget_asked_before(transaction, before, at_most)
            .await
            .map_err(Tried::Refused)
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("forgetting pending invitations should succeed")
}

async fn pending_on<W: Workbench>(bench: &W, copy: &str) -> Vec<PendingInvitation> {
    bench
        .store()
        .pending_on(&crate::pending_suite::a_copy(copy))
        .await
        .expect("asking should succeed")
}

pub async fn an_invitation_is_kept_whole_and_found_by_its_subject_the_oldest_first<W: Workbench>(
    bench: &W,
) {
    // given: two invitations to the loom, the later kept first, one to the shed,
    // and one asking a password, picking known guests, in German
    let later = crate::pending_suite::an_invitation(
        "copy_loom",
        &["lena@example.org", "jonas@example.org"],
        2_000,
    );
    let earlier = PendingInvitation {
        known: vec!["known_1".to_owned(), "known_2".to_owned()],
        password: Some(PasswordDigest::kept("$argon2id$v=19$a-digest".to_owned())),
        language: Language::German,
        ..crate::pending_suite::an_invitation("copy_loom", &[], 1_000)
    };
    let elsewhere = crate::pending_suite::an_invitation("copy_shed", &["bo@example.org"], 1_500);
    for pending in [&later, &earlier, &elsewhere] {
        crate::pending_suite::kept(bench, pending).await;
    }

    // expect: the loom's are found as kept, the oldest first
    assert_eq!(
        crate::pending_suite::pending_on(bench, "copy_loom").await,
        [earlier, later]
    );
    // and: the shed's on their own
    assert_eq!(
        crate::pending_suite::pending_on(bench, "copy_shed").await,
        [elsewhere]
    );
}

pub async fn an_invitation_let_go_of_is_let_go_of_once<W: Workbench>(bench: &W) {
    // given: an invitation kept
    let pending = crate::pending_suite::an_invitation("copy_loom", &["lena@example.org"], 1_000);
    crate::pending_suite::kept(bench, &pending).await;

    // when: it is let go of twice
    let first = crate::pending_suite::forgotten(bench, &pending.id).await;
    let second = crate::pending_suite::forgotten(bench, &pending.id).await;

    // then: only the first let go of it, and it is found no more
    assert_eq!(
        (first, second),
        (true, false),
        "whoever lets go of it second must know it was sent already"
    );
    assert!(
        crate::pending_suite::pending_on(bench, "copy_loom")
            .await
            .is_empty()
    );
}

pub async fn invitations_asked_long_ago_are_forgotten_the_oldest_first_and_no_more_than_asked<
    W: Workbench,
>(
    bench: &W,
) {
    // given: invitations asked at different moments, one later than asked about
    let invitations: Vec<PendingInvitation> = [3_000, 1_000, 2_000, 9_000]
        .into_iter()
        .map(|asked_at| {
            crate::pending_suite::an_invitation("copy_loom", &["lena@example.org"], asked_at)
        })
        .collect();
    for pending in &invitations {
        crate::pending_suite::kept(bench, pending).await;
    }

    // when: at most two of those asked before 5_000 are forgotten
    let forgotten = crate::pending_suite::asked_before_forgotten(bench, clock::at(5_000), 2).await;

    // then: the oldest two are
    assert_eq!(forgotten, 2);
    assert_eq!(
        crate::pending_suite::pending_on(bench, "copy_loom")
            .await
            .iter()
            .map(|pending| pending.asked_at)
            .collect::<Vec<_>>(),
        [clock::at(3_000), clock::at(9_000)]
    );
}

pub async fn what_was_kept_in_a_transaction_that_is_dropped_is_gone<W: Workbench>(bench: &W) {
    // given: an invitation kept in a transaction that is dropped
    let mut transaction = bench
        .transactions()
        .begin()
        .await
        .expect("beginning should succeed");
    bench
        .store()
        .keep(
            &mut transaction,
            &crate::pending_suite::an_invitation("copy_loom", &["lena@example.org"], 1_000),
        )
        .await
        .expect("keeping should succeed");
    drop(transaction);

    // expect: it is not kept
    assert!(
        crate::pending_suite::pending_on(bench, "copy_loom")
            .await
            .is_empty()
    );
}

macro_rules! pending_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::pending_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::pending_suite::$case(&bench).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! pending_conformance_tests {
    ($workbench:ty) => {
        $crate::pending_suite::pending_conformance_case!(
            $workbench,
            an_invitation_is_kept_whole_and_found_by_its_subject_the_oldest_first
        );
        $crate::pending_suite::pending_conformance_case!(
            $workbench,
            an_invitation_let_go_of_is_let_go_of_once
        );
        $crate::pending_suite::pending_conformance_case!(
            $workbench,
            invitations_asked_long_ago_are_forgotten_the_oldest_first_and_no_more_than_asked
        );
        $crate::pending_suite::pending_conformance_case!(
            $workbench,
            what_was_kept_in_a_transaction_that_is_dropped_is_gone
        );
    };
}

pub(crate) use {pending_conformance_case, pending_conformance_tests};
