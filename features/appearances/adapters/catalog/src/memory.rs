use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use appearances_core::{AppearanceCatalog, AssetLink, CatalogError, Place, ProjectLink, Subject};
use async_trait::async_trait;
use time::OffsetDateTime;
use tombstones::{InMemoryTombstones, Tombstones};
use transactions::Transaction;
use trash_support::{InMemoryKnownTrash, KnownTrash};

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

#[derive(Debug, Clone, Copy)]
struct Seen {
    version: u64,
    present: bool,
}

#[derive(Debug, Clone, Default)]
struct Appearances {
    seen: BTreeMap<(Subject, Place), Seen>,
    projects: BTreeMap<Subject, ProjectLink>,
    projects_gone: BTreeSet<Subject>,
    place_projects: BTreeMap<Place, ProjectLink>,
    assets_told: BTreeMap<Place, u64>,
}

#[derive(Debug)]
pub struct InMemoryAppearanceCatalog {
    tombstones: InMemoryTombstones,
    trash: InMemoryKnownTrash,
    appearances: Arc<RwLock<Appearances>>,
}

impl InMemoryAppearanceCatalog {
    pub fn new(tombstones: InMemoryTombstones) -> Self {
        Self {
            trash: InMemoryKnownTrash::new(tombstones.clone()),
            tombstones,
            appearances: Arc::default(),
        }
    }

    fn read(&self) -> RwLockReadGuard<'_, Appearances> {
        self.appearances
            .read()
            .expect("appearance catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Appearances> {
        self.appearances
            .write()
            .expect("appearance catalog lock poisoned")
    }

    async fn in_the_trash_among(&self, places: &[Place]) -> Result<HashSet<Place>, CatalogError> {
        let mut in_the_trash = HashSet::new();
        for kind in ["scene", "section"] {
            let ids: Vec<&str> = places
                .iter()
                .map(place_kind_and_id)
                .filter(|(of, _)| *of == kind)
                .map(|(_, id)| id)
                .collect();
            let found = self
                .trash
                .in_the_trash_among(None, kind, &ids)
                .await
                .map_err(CatalogError::backend)?;
            in_the_trash.extend(
                places
                    .iter()
                    .filter(|place| {
                        let (of, id) = place_kind_and_id(place);
                        of == kind && found.contains(id)
                    })
                    .cloned(),
            );
        }

        Ok(in_the_trash)
    }

    async fn is_gone(
        &self,
        transaction: &mut Transaction,
        (kind, id): (&str, &str),
    ) -> Result<bool, CatalogError> {
        self.tombstones
            .is_laid(Some(transaction), kind, id)
            .await
            .map_err(CatalogError::backend)
    }

    async fn mark(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        now: Seen,
    ) -> Result<(), CatalogError> {
        if self
            .is_gone(transaction, subject_kind_and_id(subject))
            .await?
            || self.is_gone(transaction, place_kind_and_id(place)).await?
        {
            return Ok(());
        }

        let mut appearances = self.write();
        let held = appearances
            .seen
            .entry((subject.clone(), place.clone()))
            .or_insert(now);

        if held.version <= now.version {
            *held = now;
        }

        Ok(())
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let appearances = self
            .appearances
            .read()
            .expect("appearance catalog lock poisoned")
            .clone();
        let into_appearances = self.appearances.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_appearances
                .write()
                .expect("appearance catalog lock poisoned") = appearances;
        })
        .map_err(CatalogError::backend)
    }
}

fn subject_kind_and_id(subject: &Subject) -> (&'static str, &str) {
    match subject {
        Subject::Idea(idea) => ("idea", idea.as_str()),
        Subject::Asset(asset) => ("asset", asset.as_str()),
    }
}

fn place_kind_and_id(place: &Place) -> (&'static str, &str) {
    match place {
        Place::Scene(scene) => ("scene", scene.as_str()),
        Place::Section(section) => ("section", section.as_str()),
    }
}

#[async_trait]
impl AppearanceCatalog for InMemoryAppearanceCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.mark(
            transaction,
            subject,
            place,
            Seen {
                version,
                present: true,
            },
        )
        .await
    }

    async fn forget(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        place: &Place,
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.mark(
            transaction,
            subject,
            place,
            Seen {
                version,
                present: false,
            },
        )
        .await
    }

    async fn remember_assets(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        assets: &[AssetLink],
        version: u64,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if self.is_gone(transaction, place_kind_and_id(place)).await? {
            return Ok(());
        }
        let held: Vec<Subject> = {
            let mut appearances = self.write();
            if appearances
                .assets_told
                .get(place)
                .is_some_and(|told| *told > version)
            {
                return Ok(());
            }
            appearances.assets_told.insert(place.clone(), version);

            appearances
                .seen
                .iter()
                .filter(|((subject, at), seen)| {
                    at == place && seen.present && matches!(subject, Subject::Asset(_))
                })
                .map(|((subject, _), _)| subject.clone())
                .collect()
        };
        let told: Vec<Subject> = assets.iter().cloned().map(Subject::Asset).collect();

        for gone in held.iter().filter(|subject| !told.contains(subject)) {
            self.mark(
                transaction,
                gone,
                place,
                Seen {
                    version,
                    present: false,
                },
            )
            .await?;
        }
        for asset in &told {
            self.mark(
                transaction,
                asset,
                place,
                Seen {
                    version,
                    present: true,
                },
            )
            .await?;
        }

        Ok(())
    }

    async fn forget_subject(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let (kind, id) = subject_kind_and_id(subject);
        self.tombstones
            .lay(transaction, kind, id, at)
            .await
            .map_err(CatalogError::backend)?;
        let mut appearances = self.write();

        if appearances.projects.contains_key(subject) {
            appearances.projects_gone.insert(subject.clone());
        }
        appearances.seen.retain(|(held, _), _| held != subject);

        Ok(())
    }

    async fn forget_place(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let (kind, id) = place_kind_and_id(place);
        self.tombstones
            .lay(transaction, kind, id, at)
            .await
            .map_err(CatalogError::backend)?;
        self.trash
            .forget(transaction, kind, id)
            .await
            .map_err(CatalogError::backend)?;
        let mut appearances = self.write();
        let mut appeared = Vec::new();

        appearances.place_projects.remove(place);
        appearances.assets_told.remove(place);
        appearances.seen.retain(|(subject, held), seen| {
            if held != place {
                return true;
            }
            if seen.present {
                appeared.push(subject.clone());
            }

            false
        });

        Ok(appeared)
    }

    async fn note_trashing(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        in_the_trash: bool,
        version: u64,
    ) -> Result<Vec<Subject>, CatalogError> {
        let appearing: Vec<Subject> = self
            .read()
            .seen
            .iter()
            .filter(|((_, held), seen)| held == place && seen.present)
            .map(|((subject, _), _)| subject.clone())
            .collect();
        let (kind, id) = place_kind_and_id(place);
        self.trash
            .note(transaction, kind, id, in_the_trash, version)
            .await
            .map_err(CatalogError::backend)?;

        Ok(appearing)
    }

    async fn forget_projects_of_subjects_long_gone(
        &self,
        transaction: &mut Transaction,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let gone: Vec<Subject> = self.read().projects_gone.iter().cloned().collect();
        for subject in gone {
            if !self
                .is_gone(transaction, subject_kind_and_id(&subject))
                .await?
            {
                let mut appearances = self.write();
                appearances.projects_gone.remove(&subject);
                appearances.projects.remove(&subject);
            }
        }

        Ok(())
    }

    async fn places_of(&self, subject: &Subject) -> Result<Vec<Place>, CatalogError> {
        let places: Vec<Place> = {
            let appearances = self.read();
            let Some(project) = appearances.projects.get(subject) else {
                return Ok(Vec::new());
            };
            appearances
                .seen
                .iter()
                .filter(|((held, place), seen)| {
                    held == subject
                        && seen.present
                        && appearances.place_projects.get(place) == Some(project)
                })
                .map(|((_, place), _)| place.clone())
                .collect()
        };
        let in_the_trash = self.in_the_trash_among(&places).await?;

        Ok(places
            .into_iter()
            .filter(|place| !in_the_trash.contains(place))
            .collect())
    }

    async fn remember_project(
        &self,
        transaction: &mut Transaction,
        subject: &Subject,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let gone = self
            .is_gone(transaction, subject_kind_and_id(subject))
            .await?;
        let mut appearances = self.write();
        appearances
            .projects
            .insert(subject.clone(), project.clone());
        if gone {
            appearances.projects_gone.insert(subject.clone());
        }

        Ok(())
    }

    async fn project_of(&self, subject: &Subject) -> Result<Option<ProjectLink>, CatalogError> {
        Ok(self.read().projects.get(subject).cloned())
    }

    async fn forget_places_of_project(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<Vec<Subject>, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let places: Vec<Place> = self
            .read()
            .place_projects
            .iter()
            .filter(|(_, of)| *of == project)
            .map(|(place, _)| place.clone())
            .collect();
        for place in &places {
            let (kind, id) = place_kind_and_id(place);
            self.tombstones
                .lay(transaction, kind, id, at)
                .await
                .map_err(CatalogError::backend)?;
            self.trash
                .forget(transaction, kind, id)
                .await
                .map_err(CatalogError::backend)?;
        }
        let mut appearances = self.write();
        let mut appeared = Vec::new();

        for place in &places {
            appearances.place_projects.remove(place);
            appearances.assets_told.remove(place);
        }
        appearances.seen.retain(|(subject, held), seen| {
            if !places.contains(held) {
                return true;
            }
            if seen.present {
                appeared.push(subject.clone());
            }

            false
        });
        appeared.sort();
        appeared.dedup();

        Ok(appeared)
    }

    async fn remember_place_project(
        &self,
        transaction: &mut Transaction,
        place: &Place,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        if !self.is_gone(transaction, place_kind_and_id(place)).await? {
            self.write()
                .place_projects
                .insert(place.clone(), project.clone());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;
    use transactions::{InMemoryTransactions, Transactions};

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(
        InMemoryAppearanceCatalog,
        InMemoryTransactions,
        InMemoryTombstones,
    );

    #[async_trait]
    impl Workbench for InMemory {
        type Catalog = InMemoryAppearanceCatalog;

        async fn setup() -> Self {
            let tombstones = InMemoryTombstones::new();

            Self(
                InMemoryAppearanceCatalog::new(tombstones.clone()),
                InMemoryTransactions::new(),
                tombstones,
            )
        }

        fn catalog(&self) -> &Self::Catalog {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        fn tombstones(&self) -> &dyn Tombstones {
            &self.2
        }

        async fn cleanup(self) {}
    }

    crate::suite::conformance_tests!(InMemory);
}
