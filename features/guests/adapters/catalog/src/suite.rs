use transactions::{Transaction, Transactions, Tried};

use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary,
    ReadingCopyLink, Subject,
};
use time::OffsetDateTime;
use tombstones::Tombstones;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Invitations: GuestInvitationCatalog;

    async fn setup() -> Self;

    fn invitations(&self) -> &Self::Invitations;

    fn tombstones(&self) -> &dyn Tombstones;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Invitations> {
        Committing {
            invitations: self.invitations(),
            tombstones: self.tombstones(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The lists, each write made in a transaction of its own and committed.
pub struct Committing<'a, I> {
    pub invitations: &'a I,
    tombstones: &'a dyn Tombstones,
    transactions: &'a dyn Transactions,
}

impl<I: GuestInvitationCatalog> Committing<'_, I> {
    pub async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    pub(crate) async fn remember(&self, summary: &GuestInvitationSummary) {
        self.try_remember(summary)
            .await
            .expect("remembering should succeed");
    }

    pub(crate) async fn try_remember(
        &self,
        summary: &GuestInvitationSummary,
    ) -> Result<(), CatalogError> {
        transactions::retrying!(self.transactions, |transaction| {
            self.invitations
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub(crate) async fn forget(&self, invitation: &GuestInvitationId, at: OffsetDateTime) {
        transactions::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget(transaction, invitation, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed");
    }

    pub(crate) async fn forget_tombstones(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transactions::retrying!(self.transactions, |transaction| {
            self.tombstones
                .forget_laid_before(transaction, before, at_most)
                .await
                .map_err(|failed| Tried::Refused(CatalogError::backend(failed)))
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting tombstones should succeed")
    }

    pub(crate) async fn on(&self, copy: &str) -> Vec<GuestInvitationSummary> {
        self.invitations
            .invitations_on(None, &a_copy(copy))
            .await
            .expect("listing should succeed")
    }
}

pub(crate) fn a_copy(copy: &str) -> Subject {
    Subject::ReadingCopy(ReadingCopyLink::from(copy))
}

#[macro_export]
macro_rules! catalog_conformance_case {
    ($workbench:ty, $suite:ident, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::$suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

#[macro_export]
macro_rules! conformance_tests {
    ($workbench:ty) => {
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            remembering_at_the_version_kept_writes_it_again
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            every_invitation_kept_is_walked_in_the_order_of_its_id_and_counted
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            the_invitations_to_a_subject_are_listed_newest_first_withdrawn_ones_last_and_deleted_ones_not
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            a_version_heard_late_changes_nothing
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            an_invitation_is_kept_with_whom_it_is_meant_for
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            the_invitations_issued_before_a_time_are_found_while_they_stand_page_by_page
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            the_invitations_withdrawn_or_deleted_before_a_time_are_found_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            the_invitations_an_account_issued_in_a_project_are_found_while_they_stand
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            a_leaving_finds_only_the_invitations_issued_before_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            an_invitation_forgotten_is_not_listed_again_and_its_tombstone_goes_once_old
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            an_invitation_is_found_by_the_token_its_link_ends_with_whatever_became_of_it
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            no_two_invitations_are_kept_with_the_same_token
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            a_transaction_reads_the_invitations_it_wrote_before_it_commits
        );
    };
}
