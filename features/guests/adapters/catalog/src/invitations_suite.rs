use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use guests_core::{
    GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, InvitedKnownGuest,
    KnownProjectGuestId, LinkToken, Meant, ProjectLink, Purpose,
};

use crate::suite::Committing;

/// An invitation to a copy issued at a time, at a version, with a token of its own.
fn an_invitation(copy: &str, issued_at: i64, version: u64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        id: GuestInvitationId::generate(clock::at(issued_at)),
        version: Version::of(version),
        subject: crate::suite::a_copy(copy),
        project: ProjectLink::from("project_loom"),
        issued_by: Some(AccountId::from("account_ada")),
        issuer_membership_version: Some(Version::of(1)),
        meant: Meant::ForAnyone {
            purpose: Purpose::new("For Lena").expect("a purpose is fine"),
            at_most: Some(3),
        },
        token: LinkToken::kept(format!("token-{copy}-{issued_at}")),
        joined: 0,
        asks_password: true,
        issued_at: clock::at(issued_at),
        withdrawn_at: None,
        deleted_at: None,
        known: None,
    }
}

fn withdrawn(summary: GuestInvitationSummary, at: i64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        version: Version::of(summary.version.count() + 1),
        withdrawn_at: Some(clock::at(at)),
        ..summary
    }
}

fn deleted(summary: GuestInvitationSummary, at: i64) -> GuestInvitationSummary {
    GuestInvitationSummary {
        version: Version::of(summary.version.count() + 1),
        deleted_at: Some(clock::at(at)),
        ..summary
    }
}

pub async fn the_invitations_to_a_subject_are_listed_newest_first_withdrawn_ones_last_and_deleted_ones_not(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: four invitations to the loom, one withdrawn and one deleted, and one to the weft
    let older = an_invitation("copy_loom", 1_000, 1);
    let newer = an_invitation("copy_loom", 2_000, 1);
    let gone_back = withdrawn(an_invitation("copy_loom", 3_000, 1), 3_500);
    let removed = deleted(an_invitation("copy_loom", 4_000, 1), 4_500);
    let elsewhere = an_invitation("copy_weft", 5_000, 1);
    for summary in [&older, &newer, &gone_back, &removed, &elsewhere] {
        catalog.remember(summary).await;
    }

    // then: the loom's are listed as kept, the newest working one first, the withdrawn one last, the deleted one not
    assert_eq!(catalog.on("copy_loom").await, vec![newer, older, gone_back]);
    // and: the weft's alone on it
    assert_eq!(catalog.on("copy_weft").await, vec![elsewhere]);
}

pub async fn an_invitation_is_kept_with_whom_it_is_meant_for(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: one invitation meant for lena's address, and one for anyone without a limit
    let for_lena = GuestInvitationSummary {
        meant: Meant::ForAddress(
            EmailAddress::new("lena@example.org").expect("an address is fine"),
        ),
        ..an_invitation("copy_loom", 1_000, 1)
    };
    let for_anyone = GuestInvitationSummary {
        meant: Meant::ForAnyone {
            purpose: Purpose::new("Writing group").expect("a purpose is fine"),
            at_most: None,
        },
        ..an_invitation("copy_loom", 2_000, 1)
    };

    // and: one made for priya, a known guest, at an address the owners may not be told
    let for_priya = GuestInvitationSummary {
        meant: Meant::ForAddress(
            EmailAddress::new("priya@example.org").expect("an address is fine"),
        ),
        known: Some(InvitedKnownGuest {
            known: KnownProjectGuestId::generate(clock::at(500)),
            address_told: false,
        }),
        ..an_invitation("copy_loom", 3_000, 1)
    };
    // and: one made for marta's account, a known guest too
    let for_marta = GuestInvitationSummary {
        meant: Meant::ForAccount(AccountId::from("account_marta")),
        known: Some(InvitedKnownGuest {
            known: KnownProjectGuestId::generate(clock::at(600)),
            address_told: false,
        }),
        ..an_invitation("copy_loom", 4_000, 1)
    };

    // when: all are kept
    catalog.remember(&for_lena).await;
    catalog.remember(&for_anyone).await;
    catalog.remember(&for_priya).await;
    catalog.remember(&for_marta).await;

    // then: each is listed meant for whom it was, lena's and marta's letting one join, priya's as made for her
    let listed = catalog.on("copy_loom").await;
    assert_eq!(listed, vec![for_marta, for_priya, for_anyone, for_lena]);
    assert_eq!(listed[0].meant.at_most(), Some(1));
    assert_eq!(listed[3].meant.at_most(), Some(1));
}

pub async fn a_version_heard_late_changes_nothing(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation kept as withdrawn, at its second version
    let issued = an_invitation("copy_loom", 1_000, 1);
    let later = withdrawn(issued.clone(), 2_000);
    catalog.remember(&later).await;

    // when: its first version is heard late
    catalog.remember(&issued).await;

    // then: it stays withdrawn
    assert_eq!(catalog.on("copy_loom").await, vec![later]);
}

pub async fn remembering_at_the_version_kept_writes_it_again(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation kept
    let issued = an_invitation("copy_loom", 1_000, 1);
    catalog.remember(&issued).await;

    // when: it is remembered again at the same version, as a rebuild writing it anew does
    let mended = GuestInvitationSummary {
        joined: 1,
        ..issued
    };
    catalog.remember(&mended).await;

    // then: what was written again is listed
    assert_eq!(
        catalog.on("copy_loom").await,
        vec![mended],
        "a rebuild mends what is kept at the same version"
    );
}

pub async fn every_invitation_kept_is_walked_in_the_order_of_its_id_and_counted(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation standing, one withdrawn and one deleted
    let kept = [
        an_invitation("copy_loom", 3_000, 1),
        withdrawn(an_invitation("copy_loom", 1_000, 1), 1_500),
        deleted(an_invitation("copy_weft", 2_000, 1), 2_500),
    ];
    for summary in &kept {
        catalog.remember(summary).await;
    }
    let mut in_order: Vec<GuestInvitationId> = kept.iter().map(|summary| summary.id).collect();
    in_order.sort_by_key(GuestInvitationId::to_string);

    // when: they are walked two at a time
    let first = catalog
        .invitations
        .ids_after(None, 2)
        .await
        .expect("walking should succeed");
    let rest = catalog
        .invitations
        .ids_after(first.last().copied(), 2)
        .await
        .expect("walking should succeed");

    // then: each comes once, in the order of its id
    assert_eq!([first, rest].concat(), in_order);
    // and: all three are counted
    assert_eq!(
        catalog
            .invitations
            .count()
            .await
            .expect("counting should succeed"),
        3
    );
}

pub async fn the_invitations_withdrawn_or_deleted_before_a_time_are_found_no_more_than_asked(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: invitations withdrawn at 2,000 and 4,000, deleted at 2,000 and 4,000, and one working
    let early_withdrawn = withdrawn(an_invitation("copy_loom", 1_000, 1), 2_000);
    let late_withdrawn = withdrawn(an_invitation("copy_loom", 1_100, 1), 4_000);
    let early_deleted = deleted(an_invitation("copy_loom", 1_200, 1), 2_000);
    let late_deleted = deleted(an_invitation("copy_loom", 1_300, 1), 4_000);
    let working = an_invitation("copy_loom", 1_400, 1);
    for summary in [
        &early_withdrawn,
        &late_withdrawn,
        &early_deleted,
        &late_deleted,
        &working,
    ] {
        catalog.remember(summary).await;
    }

    // then: those withdrawn before 3,000 and not deleted are found
    assert_eq!(
        catalog
            .invitations
            .withdrawn_before(clock::at(3_000), 10)
            .await
            .expect("asking should succeed"),
        vec![early_withdrawn.id]
    );
    // and: those deleted before 3,000
    assert_eq!(
        catalog
            .invitations
            .deleted_before(clock::at(3_000), 10)
            .await
            .expect("asking should succeed"),
        vec![early_deleted.id]
    );
    // and: no more than asked
    assert_eq!(
        catalog
            .invitations
            .deleted_before(clock::at(5_000), 1)
            .await
            .expect("asking should succeed")
            .len(),
        1
    );
}

pub async fn the_invitations_issued_before_a_time_are_found_while_they_stand_page_by_page(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: three invitations issued before 5,000, one withdrawn, one deleted, and one issued later
    let mut standing = vec![
        an_invitation("copy_loom", 1_000, 1),
        an_invitation("copy_loom", 2_000, 1),
        an_invitation("copy_weft", 3_000, 1),
    ];
    for summary in &standing {
        catalog.remember(summary).await;
    }
    for summary in [
        &withdrawn(an_invitation("copy_loom", 1_500, 1), 1_600),
        &deleted(an_invitation("copy_loom", 2_500, 1), 2_600),
        &an_invitation("copy_loom", 6_000, 1),
    ] {
        catalog.remember(summary).await;
    }
    standing.sort_by_key(|summary| summary.id);
    let ids: Vec<GuestInvitationId> = standing.iter().map(|summary| summary.id).collect();
    let page = |after: Option<GuestInvitationId>, at_most| async move {
        catalog
            .invitations
            .standing_issued_before(clock::at(5_000), after.as_ref(), at_most)
            .await
            .expect("asking should succeed")
    };

    // then: those standing and issued before the time are found by their ids
    assert_eq!(page(None, 10).await, ids);
    // and: page by page, each starting after the last one found
    assert_eq!(page(None, 2).await, ids[..2]);
    assert_eq!(page(Some(ids[1]), 2).await, ids[2..]);
}

pub async fn the_invitations_an_account_issued_in_a_project_are_found_while_they_stand(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: ada's invitations in the loom project, one withdrawn and one deleted, otto's there,
    // and ada's in another project
    let first = an_invitation("copy_loom", 1_000, 1);
    let second = an_invitation("copy_weft", 2_000, 1);
    let gone_back = withdrawn(an_invitation("copy_loom", 3_000, 1), 3_500);
    let removed = deleted(an_invitation("copy_loom", 4_000, 1), 4_500);
    let otto_s = GuestInvitationSummary {
        issued_by: Some(AccountId::from("account_otto")),
        ..an_invitation("copy_loom", 5_000, 1)
    };
    let elsewhere = GuestInvitationSummary {
        project: ProjectLink::from("project_shuttle"),
        ..an_invitation("copy_shuttle", 6_000, 1)
    };
    for summary in [&first, &second, &gone_back, &removed, &otto_s, &elsewhere] {
        catalog.remember(summary).await;
    }

    // when: those ada issued in the loom project are asked for
    let standing = catalog
        .invitations
        .standing_issued_before_leaving(
            None,
            &AccountId::from("account_ada"),
            &ProjectLink::from("project_loom"),
            Version::of(5),
        )
        .await
        .expect("asking should succeed");

    // then: the two that stand are found, neither the withdrawn nor the deleted one, nor otto's, nor the other project's
    let mut expected = vec![first.id, second.id];
    expected.sort();
    assert_eq!(standing, expected);
}

pub async fn a_leaving_finds_only_the_invitations_issued_before_it(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: ada's invitations issued while her membership was told at 2, at 6 after she joined again,
    // and at none
    let before = GuestInvitationSummary {
        issuer_membership_version: Some(Version::of(2)),
        ..an_invitation("copy_loom", 1_000, 1)
    };
    let after_joining_again = GuestInvitationSummary {
        issuer_membership_version: Some(Version::of(6)),
        ..an_invitation("copy_loom", 2_000, 1)
    };
    let told_nothing = GuestInvitationSummary {
        issuer_membership_version: None,
        ..an_invitation("copy_loom", 3_000, 1)
    };
    let at_the_leaving = GuestInvitationSummary {
        issuer_membership_version: Some(Version::of(4)),
        ..an_invitation("copy_loom", 4_000, 1)
    };
    for summary in [
        &before,
        &after_joining_again,
        &told_nothing,
        &at_the_leaving,
    ] {
        catalog.remember(summary).await;
    }

    // when: those issued before her leaving at 4 are asked for
    let standing = catalog
        .invitations
        .standing_issued_before_leaving(
            None,
            &AccountId::from("account_ada"),
            &ProjectLink::from("project_loom"),
            Version::of(4),
        )
        .await
        .expect("asking should succeed");

    // then: the one issued before and the one that told nothing are found, not those told at 4 or later
    let mut expected = vec![before.id, told_nothing.id];
    expected.sort();
    assert_eq!(standing, expected);
    // and: what each told is read back
    assert_eq!(
        catalog
            .on("copy_loom")
            .await
            .into_iter()
            .find(|listed| listed.id == after_joining_again.id)
            .map(|listed| listed.issuer_membership_version),
        Some(Some(Version::of(6)))
    );
}

pub async fn an_invitation_forgotten_is_not_listed_again_and_its_tombstone_goes_once_old(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: two invitations deleted, forgotten at 10,000 and 20,000
    let first = deleted(an_invitation("copy_loom", 1_000, 1), 5_000);
    let second = deleted(an_invitation("copy_loom", 2_000, 1), 5_000);
    for (summary, at) in [(&first, 10_000), (&second, 20_000)] {
        catalog.remember(summary).await;
        catalog.forget(&summary.id, clock::at(at)).await;
    }

    // when: a late version of the first is heard
    catalog.remember(&withdrawn(first.clone(), 6_000)).await;

    // then: it is not listed again, nor found to be forgotten
    assert!(catalog.on("copy_loom").await.is_empty());
    assert!(
        catalog
            .invitations
            .deleted_before(clock::at(30_000), 10)
            .await
            .expect("asking should succeed")
            .is_empty()
    );
    // and: the tombstones laid before 15,000 go, no more than asked, the older first
    assert_eq!(catalog.forget_tombstones(clock::at(30_000), 1).await, 1);
    assert_eq!(catalog.forget_tombstones(clock::at(15_000), 10).await, 0);
    assert_eq!(catalog.forget_tombstones(clock::at(30_000), 10).await, 1);
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation written in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .invitations
        .remember(&mut transaction, &an_invitation("copy_loom", 1_000, 1))
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: it was not kept
    assert!(catalog.on("copy_loom").await.is_empty());
}

pub async fn a_transaction_reads_the_invitations_it_wrote_before_it_commits(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation to the loom written in a transaction not yet finished
    let loom = crate::suite::a_copy("copy_loom");
    let invitation = an_invitation("copy_loom", 1_000, 1);
    let mut transaction = catalog.begun().await;
    catalog
        .invitations
        .remember(&mut transaction, &invitation)
        .await
        .expect("remembering should succeed");

    // when: the same transaction reads them back
    let on = catalog
        .invitations
        .invitations_on(Some(&mut transaction), &loom)
        .await
        .expect("listing should succeed");

    // then: it sees what it wrote, as a listener holding the transaction must
    assert_eq!(on, vec![invitation]);
    // and: a subject it wrote nothing of has none
    let weft = crate::suite::a_copy("copy_weft");
    assert!(
        catalog
            .invitations
            .invitations_on(Some(&mut transaction), &weft)
            .await
            .expect("listing should succeed")
            .is_empty()
    );
}

pub async fn an_invitation_is_found_by_the_token_its_link_ends_with_whatever_became_of_it(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation working, and one withdrawn
    let working = an_invitation("copy_loom", 1_000, 1);
    let gone_back = withdrawn(an_invitation("copy_loom", 2_000, 1), 2_500);
    for summary in [&working, &gone_back] {
        catalog.remember(summary).await;
    }

    // then: each is found by its token, as kept
    for summary in [&working, &gone_back] {
        assert_eq!(
            catalog
                .invitations
                .with_token(&summary.token)
                .await
                .expect("asking should succeed")
                .as_ref(),
            Some(summary)
        );
    }
    // and: a token no link ends with finds none
    assert_eq!(
        catalog
            .invitations
            .with_token(&LinkToken::kept("nowhere".to_owned()))
            .await
            .expect("asking should succeed"),
        None
    );
}

pub async fn no_two_invitations_are_kept_with_the_same_token(
    catalog: &Committing<'_, impl GuestInvitationCatalog>,
) {
    // given: an invitation kept
    let first = an_invitation("copy_loom", 1_000, 1);
    catalog.remember(&first).await;

    // when: another one is told with the same token
    let second = GuestInvitationSummary {
        token: first.token.clone(),
        ..an_invitation("copy_loom", 2_000, 1)
    };
    let refused = catalog.try_remember(&second).await;

    // then: it is refused, and the token still leads to the first alone
    assert!(refused.is_err());
    assert_eq!(catalog.on("copy_loom").await, vec![first.clone()]);
    assert_eq!(
        catalog
            .invitations
            .with_token(&first.token)
            .await
            .expect("asking should succeed"),
        Some(first.clone())
    );
    // and: the first is still kept at a later version, its token unchanged
    let later = withdrawn(first, 3_000);
    catalog.remember(&later).await;
    assert_eq!(catalog.on("copy_loom").await, vec![later]);
}
