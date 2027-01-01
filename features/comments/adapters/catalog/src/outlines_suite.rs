use comments_core::{
    CatalogError, KnownOutlines, OutlinedSection, ProjectLink, SceneLink, SectionLink,
};
use transactions::Tried;

use crate::workbench::Committing;

fn section(id: &str, depth: u8, scenes: &[&str]) -> OutlinedSection {
    OutlinedSection {
        section: SectionLink::from(id),
        depth,
        scenes: scenes.iter().map(|scene| SceneLink::from(*scene)).collect(),
    }
}

/// The loom's work: a morning with a market under it, and an evening.
pub fn the_loom() -> Vec<OutlinedSection> {
    vec![
        section("section_morning", 0, &["scene_harbour", "scene_wall"]),
        section("section_market", 1, &["scene_stalls"]),
        section("section_evening", 0, &[]),
    ]
}

/// Keeps a work's outline at a version, in a transaction of its own, as the listener does.
pub async fn kept(
    catalog: &Committing<'_, impl KnownOutlines>,
    project: &str,
    sections: &[OutlinedSection],
    version: u64,
) {
    transactions::retrying!(catalog.transactions, |transaction| {
        catalog
            .uncommitted()
            .keep_outline(transaction, &ProjectLink::from(project), sections, version)
            .await
            .map_err(Tried::Refused)?;

        Ok(())
    })
    .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    .expect("keeping an outline should succeed");
}

/// Keeps the loom's outline at a version.
pub async fn kept_at(catalog: &Committing<'_, impl KnownOutlines>, project: &str, version: u64) {
    crate::outlines_suite::kept(
        catalog,
        project,
        &crate::outlines_suite::the_loom(),
        version,
    )
    .await;
}

async fn outline_of(
    catalog: &Committing<'_, impl KnownOutlines>,
    project: &str,
) -> Vec<OutlinedSection> {
    catalog
        .uncommitted()
        .outline_of(&ProjectLink::from(project))
        .await
        .expect("asking should succeed")
}

pub async fn a_work_is_outlined_as_it_was_told_and_another_not_at_all(
    catalog: &Committing<'_, impl KnownOutlines>,
) {
    // given: the loom's outline told
    crate::outlines_suite::kept_at(catalog, "project_loom", 1).await;

    // expect: its sections in reading order, each as deep as it lies, with its scenes
    assert_eq!(
        crate::outlines_suite::outline_of(catalog, "project_loom").await,
        crate::outlines_suite::the_loom()
    );
    // and: a work whose outline was never told has none
    assert!(
        crate::outlines_suite::outline_of(catalog, "project_other")
            .await
            .is_empty()
    );
}

pub async fn a_work_keeps_the_newest_outline_whatever_order_it_is_heard_in(
    catalog: &Committing<'_, impl KnownOutlines>,
) {
    // given: the loom's outline at its third version, and an evening alone at its second, heard late
    crate::outlines_suite::kept_at(catalog, "project_loom", 3).await;
    let evening = [section("section_evening", 0, &["scene_lamps"])];
    crate::outlines_suite::kept(catalog, "project_loom", &evening, 2).await;

    // expect: the newer outline is kept
    assert_eq!(
        crate::outlines_suite::outline_of(catalog, "project_loom").await,
        crate::outlines_suite::the_loom()
    );

    // when: a newer one yet is told
    crate::outlines_suite::kept(catalog, "project_loom", &evening, 4).await;

    // then: it is kept in place of the rest
    assert_eq!(
        crate::outlines_suite::outline_of(catalog, "project_loom").await,
        evening
    );
}

pub async fn a_discarded_outline_is_empty_however_late_an_older_one_comes(
    catalog: &Committing<'_, impl KnownOutlines>,
) {
    // given: the loom's outline, then discarded at a later version
    crate::outlines_suite::kept_at(catalog, "project_loom", 1).await;
    crate::outlines_suite::kept(catalog, "project_loom", &[], 5).await;

    // when: an older outline comes late
    crate::outlines_suite::kept_at(catalog, "project_loom", 4).await;

    // then: the work has no sections
    assert!(
        crate::outlines_suite::outline_of(catalog, "project_loom")
            .await
            .is_empty()
    );
}

macro_rules! outlines_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::workbench::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::outlines_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! outlines_conformance_tests {
    ($workbench:ty) => {
        $crate::outlines_suite::outlines_conformance_case!(
            $workbench,
            a_work_is_outlined_as_it_was_told_and_another_not_at_all
        );
        $crate::outlines_suite::outlines_conformance_case!(
            $workbench,
            a_work_keeps_the_newest_outline_whatever_order_it_is_heard_in
        );
        $crate::outlines_suite::outlines_conformance_case!(
            $workbench,
            a_discarded_outline_is_empty_however_late_an_older_one_comes
        );
    };
}

pub(crate) use {outlines_conformance_case, outlines_conformance_tests};
