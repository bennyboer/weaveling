use outline_support::ToldSection;
use time::OffsetDateTime;
use transactions::Transaction;

use crate::catalog::OutlinedSection;
use crate::error::ReadingsError;
use crate::link::{ProjectLink, SceneLink, SectionLink};
use crate::readings::ReadingsCore;

impl ReadingsCore {
    /// Keeps a work's sections as the outline told them at a version.
    /// The sections come in reading order, each after its parent.
    pub async fn remember_outline(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        sections: &[ToldSection],
        version: u64,
    ) -> Result<(), ReadingsError> {
        let outlined = to_sections(outline_support::nested(sections));
        let project = ProjectLink::from(project);

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .works
                .keep_outline(transaction, &project, &outlined, version)
                .await?
            {
                self.followers.outline_kept(transaction, &project);
            }

            Ok(())
        })
    }

    /// Keeps a work's title as the projects feature named the project at a version.
    pub async fn remember_work_title(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        title: &str,
        version: u64,
    ) -> Result<(), ReadingsError> {
        let project = ProjectLink::from(project);

        transactions::joining!(&*self.transactions, within, |transaction| {
            if self
                .works
                .keep_title(transaction, &project, title, version)
                .await?
            {
                self.followers.title_kept(transaction, &project);
            }

            Ok(())
        })
    }

    /// Keeps the language a work is written in, as the project's details named it at a version.
    pub async fn remember_work_language(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        language: Option<&str>,
        version: u64,
    ) -> Result<(), ReadingsError> {
        let project = ProjectLink::from(project);

        transactions::joining!(&*self.transactions, within, |transaction| {
            self.works
                .keep_language(transaction, &project, language, version)
                .await?;

            Ok(())
        })
    }

    /// Forgets the work of a project that was deleted, or whose outline was discarded.
    pub async fn forget_work(
        &self,
        within: Option<&mut Transaction>,
        project: &str,
        at: OffsetDateTime,
    ) -> Result<(), ReadingsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.works
                .forget_work(transaction, &ProjectLink::from(project), at)
                .await?;

            Ok(())
        })
    }
}

/// The sections as the outline told them, nested, in readings' own links.
fn to_sections(nested: Vec<outline_support::OutlinedSection>) -> Vec<OutlinedSection> {
    nested
        .into_iter()
        .map(|outlined| OutlinedSection {
            section: SectionLink::from(outlined.section),
            depth: outlined.depth,
            title: outlined.title.unwrap_or_default(),
            scenes: outlined.scenes.into_iter().map(SceneLink::from).collect(),
        })
        .collect()
}
