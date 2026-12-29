use accounts_core::{InvitationScope, InvitationTicket, SecretsError, TokenDigest};
use futures_util::future;
use transactions::Tried;

use super::{Committing, Secrets};

impl<S: Secrets> Committing<'_, S> {
    pub async fn keep_ticket(
        &self,
        digest: &TokenDigest,
        ticket: &InvitationTicket,
    ) -> Result<bool, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let kept = self
                .store
                .keep_ticket(transaction, digest, ticket)
                .await
                .map_err(Tried::Refused)?;

            Ok(kept)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn take_ticket(
        &self,
        digest: &TokenDigest,
    ) -> Result<Option<InvitationTicket>, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            let taken = self
                .store
                .take_ticket(transaction, digest)
                .await
                .map_err(Tried::Refused)?;

            Ok(taken)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn forget_ticket(&self, invitation: &str) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .forget_ticket(transaction, invitation)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn retire_ticket(&self, invitation: &str, at: i64) -> Result<(), SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .retire_ticket(transaction, invitation, clock::at(at))
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }

    pub async fn forget_tombstones_of_tickets_retired_before(
        &self,
        before: i64,
        at_most: u64,
    ) -> Result<u64, SecretsError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.store
                .forget_tombstones_of_tickets_retired_before(
                    transaction,
                    clock::at(before),
                    at_most,
                )
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(SecretsError::backend))
    }
}

fn a_ticket(invitation: &str, to: &str) -> InvitationTicket {
    InvitationTicket {
        invitation: invitation.to_owned(),
        to: super::an_address(to),
        until: clock::at(5_000),
        scope: InvitationScope::Instance,
        by_an_operator: true,
    }
}

pub async fn a_ticket_into_a_project_is_kept_with_its_project_and_who_issued_it<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a ticket into a project issued by someone who is no operator
    let into_a_project = InvitationTicket {
        scope: InvitationScope::Project {
            project: "project_loom".to_owned(),
        },
        by_an_operator: false,
        ..a_ticket("invitation_ada", "ada@example.com")
    };
    secrets
        .keep_ticket(&super::a_digest("ada's"), &into_a_project)
        .await
        .expect("keeping should succeed");

    // then: it is found as it was kept
    assert_eq!(
        secrets
            .find_ticket(&super::a_digest("ada's"))
            .await
            .expect("finding should succeed"),
        Some(into_a_project.clone())
    );
    // and: it is taken as it was kept
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        Some(into_a_project),
        "only an operator's invitation into a project may sign a new address up where sign-up is closed"
    );
}

pub async fn a_ticket_still_open_is_found_by_its_invitation_to_take_it_up_signed_in<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: three kept tickets
    for (digest, invitation, to) in [
        ("ada's", "invitation_ada", "ada@example.com"),
        ("bob's", "invitation_bob", "bob@example.com"),
        ("cy's", "invitation_cy", "cy@example.com"),
    ] {
        secrets
            .keep_ticket(&super::a_digest(digest), &a_ticket(invitation, to))
            .await
            .expect("keeping should succeed");
    }
    // and: one of them forgotten
    secrets
        .forget_ticket("invitation_bob")
        .await
        .expect("forgetting should succeed");
    // and: one of them taken
    secrets
        .take_ticket(&super::a_digest("cy's"))
        .await
        .expect("taking should succeed");

    // then: only the one still open is found by its invitation
    let digest_of = |invitation: &'static str| async move {
        secrets
            .digest_of_ticket(invitation)
            .await
            .expect("asking should succeed")
    };
    assert_eq!(
        digest_of("invitation_ada").await,
        Some(super::a_digest("ada's"))
    );
    assert_eq!(
        digest_of("invitation_bob").await,
        None,
        "a withdrawn one is no more"
    );
    assert_eq!(digest_of("invitation_cy").await, None, "nor one taken up");
    assert_eq!(digest_of("invitation_nobody").await, None);
}

pub async fn a_found_ticket_is_left_to_be_taken<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    // and: another kept and forgotten
    secrets
        .keep_ticket(
            &super::a_digest("bob's"),
            &a_ticket("invitation_bob", "bob@example.com"),
        )
        .await
        .expect("keeping should succeed");
    secrets
        .forget_ticket("invitation_bob")
        .await
        .expect("forgetting should succeed");

    // then: the kept one is found however often it is looked at
    for _ in 0..2 {
        assert_eq!(
            secrets
                .find_ticket(&super::a_digest("ada's"))
                .await
                .expect("finding should succeed"),
            Some(a_ticket("invitation_ada", "ada@example.com")),
            "a link may be looked at before it is used"
        );
    }
    // and: the forgotten one is not found
    assert_eq!(
        secrets
            .find_ticket(&super::a_digest("bob's"))
            .await
            .expect("finding should succeed"),
        None,
        "a withdrawn invitation's link leads nowhere"
    );
    // and: nor one never kept
    assert_eq!(
        secrets
            .find_ticket(&super::a_digest("someone else's"))
            .await
            .expect("finding should succeed"),
        None
    );
    // when: the kept one is taken
    secrets
        .take_ticket(&super::a_digest("ada's"))
        .await
        .expect("taking should succeed")
        .expect("the ticket is still there to be taken");
    // then: it is found no more
    assert_eq!(
        secrets
            .find_ticket(&super::a_digest("ada's"))
            .await
            .expect("finding should succeed"),
        None,
        "a ticket taken is used up"
    );
}

pub async fn a_kept_ticket_is_taken_once_and_whole<S: Secrets>(secrets: &Committing<'_, S>) {
    // expect: a ticket never kept before is news
    assert!(
        secrets
            .keep_ticket(
                &super::a_digest("ada's"),
                &a_ticket("invitation_ada", "ada@example.com"),
            )
            .await
            .expect("keeping should succeed"),
        "a ticket never kept before is news"
    );
    // when: it is kept again
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // then: it is taken whole
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        Some(a_ticket("invitation_ada", "ada@example.com"))
    );
    // and: only once
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None,
        "a ticket lets one account in"
    );
}

pub async fn a_digest_nobody_was_given_takes_no_ticket<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // then: a digest nobody was given takes no ticket
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("someone else's"))
            .await
            .expect("taking should succeed"),
        None
    );
}

pub async fn a_ticket_kept_again_is_kept_once_as_it_first_was<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // then: keeping it again is no news
    assert!(
        !secrets
            .keep_ticket(
                &super::a_digest("ada's"),
                &a_ticket("invitation_ada", "ada@example.com"),
            )
            .await
            .expect("a message told twice keeps its ticket once"),
        "what was kept already is no news"
    );
    // and: keeping another under its digest keeps nothing
    assert!(
        !secrets
            .keep_ticket(
                &super::a_digest("ada's"),
                &a_ticket("invitation_other", "eve@example.com"),
            )
            .await
            .expect("a digest already kept is not taken over")
    );

    // and: it is taken as it was first kept
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        Some(a_ticket("invitation_ada", "ada@example.com"))
    );
    // and: only once
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None
    );
}

pub async fn a_forgotten_invitation_leaves_no_ticket_and_the_others_kept<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: the tickets of two invitations
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    secrets
        .keep_ticket(
            &super::a_digest("bob's"),
            &a_ticket("invitation_bob", "bob@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // when: one invitation is forgotten
    secrets
        .forget_ticket("invitation_ada")
        .await
        .expect("forgetting should succeed");
    // and: one never kept
    secrets
        .forget_ticket("invitation_never")
        .await
        .expect("forgetting what was never kept is harmless");

    // then: the forgotten one's ticket is gone
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None
    );
    // and: the other's is still kept
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("bob's"))
            .await
            .expect("taking should succeed"),
        Some(a_ticket("invitation_bob", "bob@example.com"))
    );
}

pub async fn a_ticket_taken_by_many_at_once_goes_to_one<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // when: many take it at once
    let digest = super::a_digest("ada's");
    let taken = future::join_all((0..8).map(|_| secrets.take_ticket(&digest))).await;

    // then: one of them gets it
    assert_eq!(
        taken
            .into_iter()
            .map(|taken| taken.expect("taking should succeed"))
            .filter(Option::is_some)
            .count(),
        1
    );
}

pub async fn an_invitation_kept_again_by_another_digest_keeps_its_first<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: an invitation's ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // then: keeping it under another digest keeps nothing
    assert!(
        !secrets
            .keep_ticket(
                &super::a_digest("another"),
                &a_ticket("invitation_ada", "ada@example.com"),
            )
            .await
            .expect("keeping should succeed"),
        "an invitation has one link"
    );
    // and: the other digest takes nothing
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("another"))
            .await
            .expect("taking should succeed"),
        None
    );
    // and: the first digest still takes it
    assert!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed")
            .is_some()
    );
}

pub async fn a_ticket_taken_is_not_kept_again<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a ticket kept and taken
    let ticket = a_ticket("invitation_ada", "ada@example.com");
    secrets
        .keep_ticket(&super::a_digest("ada's"), &ticket)
        .await
        .expect("keeping should succeed");
    secrets
        .take_ticket(&super::a_digest("ada's"))
        .await
        .expect("taking should succeed");

    // then: keeping it again keeps nothing
    assert!(
        !secrets
            .keep_ticket(&super::a_digest("ada's"), &ticket)
            .await
            .expect("an issue told again keeps nothing")
    );

    // and: it is not taken again
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None,
        "a message told again must not let a second account in"
    );
}

pub async fn a_ticket_forgotten_is_not_kept_again<S: Secrets>(secrets: &Committing<'_, S>) {
    // given: a ticket kept and its invitation forgotten
    let ticket = a_ticket("invitation_ada", "ada@example.com");
    secrets
        .keep_ticket(&super::a_digest("ada's"), &ticket)
        .await
        .expect("keeping should succeed");
    secrets
        .forget_ticket("invitation_ada")
        .await
        .expect("forgetting should succeed");

    // then: keeping it again keeps nothing
    assert!(
        !secrets
            .keep_ticket(&super::a_digest("ada's"), &ticket)
            .await
            .expect("an issue told again keeps nothing")
    );

    // and: it is not taken
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None,
        "a withdrawn link stays withdrawn, however late its issue is told again"
    );
}

pub async fn an_invitation_forgotten_before_its_ticket_came_keeps_none<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a forgotten invitation
    secrets
        .forget_ticket("invitation_ada")
        .await
        .expect("forgetting should succeed");

    // then: keeping its ticket later keeps nothing
    assert!(
        !secrets
            .keep_ticket(
                &super::a_digest("ada's"),
                &a_ticket("invitation_ada", "ada@example.com"),
            )
            .await
            .expect("an issue told after its withdrawal keeps nothing")
    );

    // and: the ticket is not taken
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None
    );
}

pub async fn a_retired_ticket_is_never_taken_nor_kept_again_and_the_others_stay<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: the tickets of two invitations, one of them taken
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    secrets
        .keep_ticket(
            &super::a_digest("bob's"),
            &a_ticket("invitation_bob", "bob@example.com"),
        )
        .await
        .expect("keeping should succeed");
    secrets
        .take_ticket(&super::a_digest("bob's"))
        .await
        .expect("taking should succeed");
    // and: an invitation forgotten before its ticket came
    secrets
        .forget_ticket("invitation_eve")
        .await
        .expect("forgetting should succeed");
    // and: the ticket of another invitation
    secrets
        .keep_ticket(
            &super::a_digest("grace's"),
            &a_ticket("invitation_grace", "grace@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // when: every invitation but the last is retired, and one never kept
    for invitation in [
        "invitation_ada",
        "invitation_bob",
        "invitation_eve",
        "invitation_never",
    ] {
        secrets
            .retire_ticket(invitation, 1_000)
            .await
            .expect("retiring should succeed");
    }

    // then: the retired open ticket is neither found nor taken
    assert_eq!(
        secrets
            .digest_of_ticket("invitation_ada")
            .await
            .expect("finding should succeed"),
        None
    );
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None
    );
    // and: no retired invitation is kept again, as an issue heard late would ask
    for (digest, invitation, to) in [
        ("ada's", "invitation_ada", "ada@example.com"),
        ("bob's", "invitation_bob", "bob@example.com"),
        ("eve's", "invitation_eve", "eve@example.com"),
        ("never's", "invitation_never", "never@example.com"),
    ] {
        assert!(
            !secrets
                .keep_ticket(&super::a_digest(digest), &a_ticket(invitation, to))
                .await
                .expect("keeping should succeed"),
            "the tombstone of {invitation} keeps it from coming back"
        );
    }
    // and: the other ticket stays
    assert!(
        secrets
            .take_ticket(&super::a_digest("grace's"))
            .await
            .expect("taking should succeed")
            .is_some(),
        "the others stay"
    );
}

pub async fn a_ticket_kept_in_a_dropped_transaction_was_never_kept<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a ticket kept in a transaction
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .keep_ticket(
            &mut transaction,
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: it is not found
    assert_eq!(
        secrets
            .find_ticket(&super::a_digest("ada's"))
            .await
            .expect("finding should succeed"),
        None
    );
    // and: it is kept afresh
    assert!(
        secrets
            .keep_ticket(
                &super::a_digest("ada's"),
                &a_ticket("invitation_ada", "ada@example.com")
            )
            .await
            .expect("keeping should succeed"),
        "kept afresh, as a redelivery after a failure must be"
    );
}

pub async fn a_ticket_taken_in_a_dropped_transaction_is_still_open<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    // and: taken in a transaction
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .take_ticket(&mut transaction, &super::a_digest("ada's"))
        .await
        .expect("taking should succeed")
        .expect("the ticket is open");

    // when: the transaction is dropped
    drop(transaction);

    // then: it is still taken
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed")
            .map(|ticket| ticket.invitation),
        Some("invitation_ada".to_owned()),
        "a take rolled back leaves the ticket to be taken again"
    );
}

pub async fn a_ticket_forgotten_or_retired_in_a_dropped_transaction_is_still_there<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a kept ticket
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    // and: forgotten in a transaction that is dropped
    let mut forgetting = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .forget_ticket(&mut forgetting, "invitation_ada")
        .await
        .expect("forgetting should succeed");
    drop(forgetting);
    // and: retired in another transaction
    let mut retiring = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .retire_ticket(&mut retiring, "invitation_ada", clock::at(1_000))
        .await
        .expect("retiring should succeed");

    // when: that transaction is dropped
    drop(retiring);

    // then: the ticket is still found by its invitation
    assert_eq!(
        secrets
            .digest_of_ticket("invitation_ada")
            .await
            .expect("finding should succeed"),
        Some(super::a_digest("ada's"))
    );
}

pub async fn a_used_ticket_retired_in_a_dropped_transaction_stays_used<S: Secrets>(
    secrets: &Committing<'_, S>,
) {
    // given: a ticket kept and taken
    secrets
        .keep_ticket(
            &super::a_digest("ada's"),
            &a_ticket("invitation_ada", "ada@example.com"),
        )
        .await
        .expect("keeping should succeed");
    secrets
        .take_ticket(&super::a_digest("ada's"))
        .await
        .expect("taking should succeed")
        .expect("the ticket is open");
    // and: retired in a transaction
    let mut transaction = secrets.begun().await.expect("beginning should succeed");
    secrets
        .store
        .retire_ticket(&mut transaction, "invitation_ada", clock::at(1_000))
        .await
        .expect("retiring should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: it stays used
    assert_eq!(
        secrets
            .take_ticket(&super::a_digest("ada's"))
            .await
            .expect("taking should succeed"),
        None,
        "a retirement rolled back leaves a used ticket used"
    );
}

pub async fn the_tombstones_of_retired_tickets_are_forgotten_oldest_first_and_no_more_than_asked<
    S: Secrets,
>(
    secrets: &Committing<'_, S>,
) {
    // given: ada's invitation retired first, retired again later, then bob's and carl's
    for (invitation, at) in [
        ("invitation_ada", 10),
        ("invitation_bob", 20),
        ("invitation_ada", 25),
        ("invitation_carl", 30),
    ] {
        secrets
            .retire_ticket(invitation, at)
            .await
            .expect("retiring should succeed");
    }
    let kept_again = |invitation: &'static str| async move {
        secrets
            .keep_ticket(
                &super::a_digest(invitation),
                &a_ticket(invitation, "someone@example.com"),
            )
            .await
            .expect("keeping should succeed")
    };

    // when: the tombstones laid before carl's are forgotten, one at a time
    let first = secrets
        .forget_tombstones_of_tickets_retired_before(30, 1)
        .await
        .expect("forgetting should succeed");

    // then: only ada's, the oldest by when she was first retired, was forgotten
    assert_eq!(first, 1);
    assert!(kept_again("invitation_ada").await);
    assert!(!kept_again("invitation_bob").await);
    // and: asked again, bob's goes, and carl's, retired at the time asked, stays
    assert_eq!(
        secrets
            .forget_tombstones_of_tickets_retired_before(30, 10)
            .await
            .expect("forgetting should succeed"),
        1
    );
    assert!(!kept_again("invitation_carl").await);
}
