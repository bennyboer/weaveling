use transacting::{Transaction, Transactions, Tried};

use eventsourcing::{AccountId, Version};
use guests_core::{
    CatalogError, GuestInvitationCatalog, GuestInvitationId, GuestInvitationSummary, KnownSubject,
    ProjectLink, ReadingCopyLink, Subject, SubjectCatalog,
};
use time::OffsetDateTime;

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Invitations: GuestInvitationCatalog;
    type Subjects: SubjectCatalog;

    async fn setup() -> Self;

    fn invitations(&self) -> &Self::Invitations;

    fn subjects(&self) -> &Self::Subjects;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Invitations, Self::Subjects> {
        Committing {
            invitations: self.invitations(),
            subjects: self.subjects(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The lists, each write made in a transaction of its own and committed.
pub struct Committing<'a, I, S> {
    pub invitations: &'a I,
    pub subjects: &'a S,
    transactions: &'a dyn Transactions,
}

impl<I: GuestInvitationCatalog, S: SubjectCatalog> Committing<'_, I, S> {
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
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
    }

    pub(crate) async fn forget(&self, invitation: &GuestInvitationId, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget(transaction, invitation, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed");
    }

    pub(crate) async fn forget_invitation_tombstones(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting tombstones should succeed")
    }

    pub(crate) async fn member_gone(
        &self,
        account: &AccountId,
        project: &ProjectLink,
        leaving_version: u64,
        at: i64,
    ) {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .remember_member_gone(
                    transaction,
                    account,
                    project,
                    Version::of(leaving_version),
                    clock::at(at),
                )
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping a member gone should succeed");
    }

    pub(crate) async fn leaving_version_of(
        &self,
        account: &AccountId,
        project: &ProjectLink,
    ) -> Option<Version> {
        self.invitations
            .leaving_version_of(None, account, project)
            .await
            .expect("asking should succeed")
    }

    pub(crate) async fn forget_members_gone(&self, before: OffsetDateTime, at_most: u64) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.invitations
                .forget_members_gone_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting members gone should succeed")
    }

    pub(crate) async fn keep(&self, subject: &Subject, known: &KnownSubject, version: u64) {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .keep(transaction, subject, known, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping should succeed");
    }

    pub(crate) async fn keep_name(&self, subject: &Subject, name: &str, version: u64) {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .keep_name(transaction, subject, name, version)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("keeping a name should succeed");
    }

    pub(crate) async fn subject_name(&self, copy: &str) -> Option<String> {
        self.subjects
            .name_of(None, &a_copy(copy))
            .await
            .expect("asking should succeed")
    }

    pub(crate) async fn forget_subject(&self, subject: &Subject, at: OffsetDateTime) {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .forget(transaction, subject, at)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(CatalogError::backend))
        .expect("forgetting should succeed");
    }

    pub(crate) async fn forget_subject_tombstones(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> u64 {
        transacting::retrying!(self.transactions, |transaction| {
            self.subjects
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await
                .map_err(Tried::Refused)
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
            a_member_gone_is_kept_at_the_highest_version_they_left_at_until_old
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            the_members_gone_are_forgotten_the_oldest_first_and_no_more_than_asked
        );
        $crate::catalog_conformance_case!(
            $workbench,
            invitations_suite,
            an_invitation_forgotten_is_not_listed_again_and_its_tombstone_goes_once_old
        );
        $crate::catalog_conformance_case!(
            $workbench,
            subjects_suite,
            a_subject_is_known_as_last_told_until_it_is_gone_and_a_late_word_brings_it_not_back
        );
        $crate::catalog_conformance_case!(
            $workbench,
            subjects_suite,
            the_subjects_closed_before_a_time_are_found_and_none_open_without_end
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
            a_transaction_reads_the_invitations_and_names_it_wrote_before_it_commits
        );
        $crate::catalog_conformance_case!(
            $workbench,
            subjects_suite,
            the_name_of_a_subject_is_kept_as_last_told_apart_from_when_it_is_open_and_goes_with_it
        );
    };
}
