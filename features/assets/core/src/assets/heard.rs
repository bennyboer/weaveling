use std::collections::BTreeSet;

use access::{AccessAuthorizer, HearsOperators, KeepsAccess};
use async_trait::async_trait;
use clock::Clock;
use eventsourcing::{AccountId, Version};
use time::OffsetDateTime;
use transactions::{Transaction, Transactions};

use crate::asset::ProjectLink;
use crate::assets::AssetsCore;
use crate::catalog::Person;
use crate::error::AssetsError;
use crate::uses::{Holder, Purpose};

impl AssetsCore {
    /// Stores an account's name and email, as the accounts feature reported them.
    /// Operators see them in the storage overview and can search by them.
    pub async fn remember_person(
        &self,
        within: Option<&mut Transaction>,
        person: &Person,
        version: Version,
    ) -> Result<(), AssetsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .remember_person(transaction, person, version)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Removes the name and email of a deleted account, and ends the use of its picture.
    pub async fn forget_person(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
    ) -> Result<(), AssetsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .forget_person(transaction, account, version, self.clock.now())
                .await?;
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::AccountPicture,
                    &Holder::Account(account.clone()),
                    &BTreeSet::new(),
                    version,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Stores a project's name, as the projects feature reported it, and the text it is searched by.
    /// Operators see it in the storage overview and can search by it.
    /// The text is made of the name kept after this one is heard.
    /// So an older name heard late leaves the newer one searchable, and a deleted project none.
    pub async fn remember_project_name(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        version: Version,
        name: &str,
    ) -> Result<(), AssetsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .kept
                .remember_name(transaction, project.as_str(), name, version)
                .await?;
            if let Some(kept) = self
                .projects
                .names
                .name_of(Some(&mut *transaction), project.as_str())
                .await?
            {
                self.catalog
                    .remember_project_search(transaction, project, &kept)
                    .await?;
            }

            Ok::<_, AssetsError>(())
        })
    }

    /// Removes the name of a deleted project and the text it is searched by.
    /// A tombstone is laid at the time it was deleted, or when it is heard if that is later,
    /// so a name heard late does not bring it back.
    pub async fn forget_project(
        &self,
        within: Option<&mut Transaction>,
        project: &ProjectLink,
        at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.projects
                .kept
                .forget(transaction, project.as_str(), at.max(self.clock.now()))
                .await?;
            self.catalog
                .forget_project_search(transaction, project)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Deletes old tombstones: those among the feature's own, of the projects deleted and the reading copies guests were let in to,
    /// and those kept apart, in the access tables, the stored names and the uses of assets.
    /// A tombstone keeps a late, outdated message from bringing deleted data back.
    /// Once it is old enough, no such message can arrive any more.
    /// Returns how many tombstones were deleted.
    /// Forgets whole the assets deleted before the time given, at most `at_most` of them,
    /// their events and the mark of when they ended. Tells how many it looked at.
    pub async fn forget_ended_assets(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AssetsError> {
        Ok(self
            .events
            .forget_ended_before(&*self.transactions, before, at_most)
            .await?)
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, AssetsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let names = self
                .catalog
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let laid = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let uses = self
                .uses
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;
            let guests_forgotten = self
                .guest_access
                .forget_guest_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok::<_, AssetsError>(access + names + laid + uses + guests_forgotten)
        })
    }
}

/// The stored roles decide who may see what.
impl KeepsAccess for AssetsCore {
    type Refused = AssetsError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

#[async_trait]
impl HearsOperators for AssetsCore {
    type Refused = AssetsError;

    /// Stores whether an account runs the instance, as the accounts feature reported it at a version.
    async fn remember_operator(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        operator: bool,
    ) -> Result<(), AssetsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.access
                .remember_operator(transaction, account, version, operator, self.clock.now())
                .await?;

            Ok::<_, AssetsError>(())
        })
    }
}
