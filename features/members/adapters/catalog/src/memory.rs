use std::collections::BTreeMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use async_trait::async_trait;
use eventsourcing::{AccountId, Version};
use members_core::{
    CatalogError, Leaving, Membership, MembershipCatalog, Pictured, ProjectLink, ProjectMembers,
    Role,
};
use time::OffsetDateTime;
use transactions::Transaction;

mod snapshotted;
#[cfg(test)]
mod snapshotted_tests;

type Kept = BTreeMap<String, ProjectMembers>;

type LeavingAccounts = BTreeMap<String, (Version, Option<OffsetDateTime>, Option<OffsetDateTime>)>;

type Pictures = BTreeMap<String, (Version, Option<String>, Option<OffsetDateTime>)>;

#[derive(Debug, Default)]
pub struct InMemoryMembershipCatalog {
    kept: Arc<RwLock<Kept>>,
    leaving: Arc<RwLock<LeavingAccounts>>,
    pictures: Arc<RwLock<Pictures>>,
}

impl InMemoryMembershipCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    fn read(&self) -> RwLockReadGuard<'_, Kept> {
        self.kept.read().expect("membership catalog lock poisoned")
    }

    fn write(&self) -> RwLockWriteGuard<'_, Kept> {
        self.kept.write().expect("membership catalog lock poisoned")
    }

    fn undo_on_rollback(&self, transaction: &mut Transaction) -> Result<(), CatalogError> {
        let kept = self
            .kept
            .read()
            .expect("membership catalog lock poisoned")
            .clone();
        let leaving = self
            .leaving
            .read()
            .expect("membership catalog lock poisoned")
            .clone();
        let pictures = self
            .pictures
            .read()
            .expect("membership catalog lock poisoned")
            .clone();
        let into_kept = self.kept.clone();
        let into_leaving = self.leaving.clone();
        let into_pictures = self.pictures.clone();

        transactions::memory::undo_on_rollback(transaction, move || {
            *into_kept.write().expect("membership catalog lock poisoned") = kept;
            *into_leaving
                .write()
                .expect("membership catalog lock poisoned") = leaving;
            *into_pictures
                .write()
                .expect("membership catalog lock poisoned") = pictures;
        })
        .map_err(CatalogError::backend)
    }
}

fn role_in(members: &ProjectMembers, account: &AccountId) -> Option<Role> {
    members
        .members
        .iter()
        .find(|member| member.account == *account)
        .map(|member| member.role)
}

#[async_trait]
impl MembershipCatalog for InMemoryMembershipCatalog {
    async fn remember(
        &self,
        transaction: &mut Transaction,
        members: &ProjectMembers,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut kept = self.write();
        if kept
            .get(members.project.as_str())
            .is_none_or(|known| known.version <= members.version)
        {
            kept.insert(members.project.to_string(), members.clone());
        }

        Ok(())
    }

    async fn role_of(
        &self,
        _within: Option<&mut Transaction>,
        project: &ProjectLink,
        account: &AccountId,
    ) -> Result<Option<Role>, CatalogError> {
        Ok(self
            .read()
            .get(project.as_str())
            .and_then(|members| role_in(members, account)))
    }

    async fn memberships_of(
        &self,
        _within: Option<&mut Transaction>,
        account: &AccountId,
    ) -> Result<Vec<Membership>, CatalogError> {
        Ok(self
            .read()
            .values()
            .filter_map(|members| {
                role_in(members, account).map(|role| Membership {
                    project: members.project.clone(),
                    role,
                })
            })
            .collect())
    }

    async fn remember_leaving(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        until: Option<OffsetDateTime>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut leaving = self
            .leaving
            .write()
            .expect("membership catalog lock poisoned");
        if leaving
            .get(account.as_str())
            .is_none_or(|(known, _, _)| *known < version)
        {
            leaving.insert(
                account.to_string(),
                (version, until, until.is_none().then_some(at)),
            );
        }

        Ok(())
    }

    async fn forget_leaving_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut leaving = self
            .leaving
            .write()
            .expect("membership catalog lock poisoned");
        let mut settled: Vec<(OffsetDateTime, String)> = leaving
            .iter()
            .filter_map(|(account, (_, _, settled_at))| {
                settled_at
                    .filter(|at| *at < before)
                    .map(|at| (at, account.clone()))
            })
            .collect();
        settled.sort();
        settled.truncate(usize::try_from(at_most).unwrap_or(usize::MAX));
        for (_, account) in &settled {
            leaving.remove(account);
        }

        Ok(u64::try_from(settled.len()).unwrap_or(u64::MAX))
    }

    async fn leaving(&self, accounts: &[AccountId]) -> Result<Vec<Leaving>, CatalogError> {
        let known = self
            .leaving
            .read()
            .expect("membership catalog lock poisoned");

        Ok(known
            .iter()
            .filter_map(|(account, (_, until, _))| {
                let account = AccountId::from(account.as_str());
                let until = (*until)?;
                accounts
                    .contains(&account)
                    .then_some(Leaving { account, until })
            })
            .collect())
    }

    async fn remember_picture(
        &self,
        transaction: &mut Transaction,
        account: &AccountId,
        version: Version,
        picture: Option<&str>,
        at: OffsetDateTime,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut pictures = self
            .pictures
            .write()
            .expect("membership catalog lock poisoned");
        if pictures
            .get(account.as_str())
            .is_none_or(|(known, _, _)| *known < version)
        {
            pictures.insert(
                account.to_string(),
                (
                    version,
                    picture.map(str::to_owned),
                    picture.is_none().then_some(at),
                ),
            );
        }

        Ok(())
    }

    async fn forget_pictures_settled_before(
        &self,
        transaction: &mut Transaction,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, CatalogError> {
        self.undo_on_rollback(transaction)?;
        let mut pictures = self
            .pictures
            .write()
            .expect("membership catalog lock poisoned");
        let mut settled: Vec<(OffsetDateTime, String)> = pictures
            .iter()
            .filter_map(|(account, (_, _, settled_at))| {
                settled_at
                    .filter(|at| *at < before)
                    .map(|at| (at, account.clone()))
            })
            .collect();
        settled.sort();
        let forgotten: Vec<String> = settled
            .into_iter()
            .take(usize::try_from(at_most).unwrap_or(usize::MAX))
            .map(|(_, account)| account)
            .collect();
        for account in &forgotten {
            pictures.remove(account);
        }

        Ok(forgotten.len() as u64)
    }

    async fn pictures(&self, accounts: &[AccountId]) -> Result<Vec<Pictured>, CatalogError> {
        let known = self
            .pictures
            .read()
            .expect("membership catalog lock poisoned");

        Ok(known
            .iter()
            .filter_map(|(account, (_, picture, _))| {
                let account = AccountId::from(account.as_str());
                let picture = picture.clone()?;
                accounts
                    .contains(&account)
                    .then_some(Pictured { account, picture })
            })
            .collect())
    }

    async fn forget_member_list(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), CatalogError> {
        self.undo_on_rollback(transaction)?;
        self.write().remove(project.as_str());

        Ok(())
    }

    async fn projects_after(
        &self,
        after: Option<ProjectLink>,
        at_most: usize,
    ) -> Result<Vec<ProjectLink>, CatalogError> {
        Ok(self
            .read()
            .keys()
            .filter(|project| {
                after
                    .as_ref()
                    .is_none_or(|last| project.as_str() > last.as_str())
            })
            .take(at_most)
            .map(|project| ProjectLink::from(project.as_str()))
            .collect())
    }

    async fn count(&self) -> Result<u64, CatalogError> {
        Ok(self.read().len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use crate::InMemoryMembershipCatalog;
    use transactions::{InMemoryTransactions, Transactions};

    use crate::suite::Workbench;

    struct InMemory(InMemoryMembershipCatalog, InMemoryTransactions);

    #[async_trait]
    impl Workbench for InMemory {
        type Store = InMemoryMembershipCatalog;

        async fn setup() -> Self {
            Self(
                InMemoryMembershipCatalog::new(),
                InMemoryTransactions::new(),
            )
        }

        fn store(&self) -> &Self::Store {
            &self.0
        }

        fn transactions(&self) -> &dyn Transactions {
            &self.1
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
