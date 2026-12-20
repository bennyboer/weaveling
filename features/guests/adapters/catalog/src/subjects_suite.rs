use guests_core::{GuestInvitationCatalog, KnownSubject, ProjectLink, SubjectCatalog};

use crate::suite::Committing;

pub async fn a_subject_is_known_as_last_told_until_it_is_gone_and_a_late_word_brings_it_not_back(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: the loom heard of twice, open until 9,000 then extended to 12,000, and the older word heard late
    let loom = crate::suite::a_copy("copy_loom");
    let open_until = |at| KnownSubject {
        project: ProjectLink::from("project_loom"),
        open_until: Some(clock::at(at)),
    };
    catalog.keep(&loom, &open_until(12_000), 2).await;
    catalog.keep(&loom, &open_until(9_000), 1).await;

    // then: it is known as last told
    assert_eq!(
        catalog
            .subjects
            .known(&loom)
            .await
            .expect("asking should succeed"),
        Some(open_until(12_000))
    );

    // when: it is gone, and a late word of it is heard
    catalog.forget_subject(&loom, clock::at(20_000)).await;
    catalog.keep(&loom, &open_until(15_000), 3).await;

    // then: it is known no more
    assert_eq!(
        catalog
            .subjects
            .known(&loom)
            .await
            .expect("asking should succeed"),
        None
    );
    // and: its tombstone goes once old
    assert_eq!(
        catalog
            .forget_subject_tombstones(clock::at(10_000), 10)
            .await,
        0
    );
    assert_eq!(
        catalog
            .forget_subject_tombstones(clock::at(30_000), 10)
            .await,
        1
    );
}

pub async fn the_subjects_closed_before_a_time_are_found_and_none_open_without_end(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: a copy closing at 1,000, one at 5,000, and one open without end
    for (copy, open_until) in [
        ("copy_early", Some(1_000)),
        ("copy_late", Some(5_000)),
        ("copy_open", None),
    ] {
        catalog
            .keep(
                &crate::suite::a_copy(copy),
                &KnownSubject {
                    project: ProjectLink::from("project_loom"),
                    open_until: open_until.map(clock::at),
                },
                1,
            )
            .await;
    }

    // then: only the one closed before 2,000 is found
    assert_eq!(
        catalog
            .subjects
            .closed_before(clock::at(2_000))
            .await
            .expect("asking should succeed"),
        vec![crate::suite::a_copy("copy_early")]
    );
}

pub async fn the_name_of_a_subject_is_kept_as_last_told_apart_from_when_it_is_open_and_goes_with_it(
    catalog: &Committing<'_, impl GuestInvitationCatalog, impl SubjectCatalog>,
) {
    // given: the loom made as Draft at version 1, extended at 3, and renamed at 2, the extension heard first
    let loom = crate::suite::a_copy("copy_loom");
    let open_until = |at| KnownSubject {
        project: ProjectLink::from("project_loom"),
        open_until: Some(clock::at(at)),
    };
    catalog.keep(&loom, &open_until(12_000), 3).await;
    catalog.keep_name(&loom, "Chapters 1–3", 2).await;
    catalog.keep(&loom, &open_until(9_000), 1).await;
    catalog.keep_name(&loom, "Draft", 1).await;

    // then: it is named as last renamed, open as last extended
    assert_eq!(
        catalog.subject_name("copy_loom").await.as_deref(),
        Some("Chapters 1–3")
    );
    assert_eq!(
        catalog
            .subjects
            .known(&loom)
            .await
            .expect("asking should succeed"),
        Some(open_until(12_000))
    );
    // and: a subject never named has no name
    assert_eq!(catalog.subject_name("copy_weft").await, None);

    // when: it is gone, and a late name is heard
    catalog.forget_subject(&loom, clock::at(20_000)).await;
    catalog.keep_name(&loom, "Chapters 1–4", 4).await;

    // then: its name is gone with it
    assert_eq!(catalog.subject_name("copy_loom").await, None);
}
