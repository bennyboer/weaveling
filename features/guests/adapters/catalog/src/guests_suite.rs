use email::EmailAddress;
use eventsourcing::Version;
use guests_core::{
    AccessToken, CatalogError, GuestCatalog, GuestId, GuestInvitationId, GuestName, GuestSummary,
    ProjectLink, Purpose, ReadingCopyLink, Subject,
};
use transacting::{Transaction, Transactions, Tried};

#[async_trait::async_trait]
pub trait Workbench: Sized {
    type Catalog: GuestCatalog;

    async fn setup() -> Self;

    fn catalog(&self) -> &Self::Catalog;

    fn transactions(&self) -> &dyn Transactions;

    fn committing(&self) -> Committing<'_, Self::Catalog> {
        Committing {
            catalog: self.catalog(),
            transactions: self.transactions(),
        }
    }

    async fn cleanup(self);
}

/// The list of guests, each write made in a transaction of its own and committed, as a listener's are.
pub struct Committing<'a, C> {
    pub catalog: &'a C,
    transactions: &'a dyn Transactions,
}

fn unreachable(failure: transacting::Failure) -> CatalogError {
    CatalogError::Backend(Box::new(failure))
}

impl<C: GuestCatalog> Committing<'_, C> {
    async fn begun(&self) -> Transaction {
        self.transactions
            .begin()
            .await
            .expect("beginning should succeed")
    }

    async fn try_remember(&self, summary: &GuestSummary) -> Result<(), CatalogError> {
        transacting::retrying!(self.transactions, |transaction| {
            self.catalog
                .remember(transaction, summary)
                .await
                .map_err(Tried::Refused)?;

            Ok(())
        })
        .map_err(|tried: Tried<_>| tried.answered(unreachable))
    }

    async fn remember(&self, summary: &GuestSummary) {
        self.try_remember(summary)
            .await
            .expect("remembering should succeed");
    }

    async fn with_access_token(&self, token: &str) -> Option<GuestSummary> {
        self.catalog
            .with_access_token(&AccessToken::given(token).digest())
            .await
            .expect("asking should succeed")
    }
}

fn an_address(name: &str) -> EmailAddress {
    EmailAddress::new(&format!("{name}@example.org")).expect("an address is fine")
}

/// A guest who joined at a time under a name, at a version, with an access token of their own,
/// and an address named for them.
fn a_guest(name: &str, joined_at: i64, version: u64) -> GuestSummary {
    GuestSummary {
        id: GuestId::generate(clock::at(joined_at)),
        version: Version::of(version),
        invitation: GuestInvitationId::generate(clock::at(1_000)),
        subject: Subject::ReadingCopy(ReadingCopyLink::from("copy_loom")),
        project: ProjectLink::from("project_loom"),
        name: GuestName::new(name).expect("a name is fine"),
        email: Some(an_address(name)),
        through: Purpose::new("Writing group").expect("a purpose is fine"),
        access_token: AccessToken::given(&format!("token-of-{name}")).digest(),
        joined_at: clock::at(joined_at),
    }
}

pub async fn a_guest_is_found_by_the_digest_of_their_access_token(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya and jonas joined
    let (priya, jonas) = (a_guest("Priya", 2_000, 1), a_guest("Jonas", 3_000, 1));
    for guest in [&priya, &jonas] {
        catalog.remember(guest).await;
    }

    // then: each is found by their own access token, as kept
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
    assert_eq!(
        catalog.with_access_token("token-of-Jonas").await,
        Some(jonas)
    );
    // and: a token nobody was given finds nobody
    assert_eq!(catalog.with_access_token("nobody's").await, None);
}

pub async fn a_version_heard_late_changes_nothing(catalog: &Committing<'_, impl GuestCatalog>) {
    // given: priya kept at her second version, under the name she later gave
    let first = a_guest("Priya", 2_000, 1);
    let later = GuestSummary {
        version: Version::of(2),
        name: GuestName::new("Priya R.").expect("a name is fine"),
        ..first.clone()
    };
    catalog.remember(&later).await;

    // when: her first version is heard late
    catalog.remember(&first).await;

    // then: she is kept as at her second
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(later)
    );
}

pub async fn no_two_guests_are_kept_with_the_same_access_token(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya kept
    let priya = a_guest("Priya", 2_000, 1);
    catalog.remember(&priya).await;

    // when: another guest is told with her access token
    let refused = catalog
        .try_remember(&GuestSummary {
            access_token: priya.access_token.clone(),
            ..a_guest("Mallory", 3_000, 1)
        })
        .await;

    // then: it is refused, and her token still leads to her alone
    assert!(refused.is_err());
    assert_eq!(
        catalog.with_access_token("token-of-Priya").await,
        Some(priya)
    );
}

pub async fn what_was_written_in_a_transaction_that_is_dropped_is_gone(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: a guest written in a transaction
    let mut transaction = catalog.begun().await;
    catalog
        .catalog
        .remember(&mut transaction, &a_guest("Priya", 2_000, 1))
        .await
        .expect("remembering should succeed");

    // when: the transaction is dropped
    drop(transaction);

    // then: nobody was kept
    assert_eq!(catalog.with_access_token("token-of-Priya").await, None);
}

pub async fn a_guest_is_found_by_the_invitation_and_address_they_joined_with_the_latest_if_several(
    catalog: &Committing<'_, impl GuestCatalog>,
) {
    // given: priya joined one invitation twice with her address, and another once; jonas left no address
    let first = a_guest("Priya", 2_000, 1);
    let again = GuestSummary {
        id: GuestId::generate(clock::at(3_000)),
        access_token: AccessToken::given("priya's second").digest(),
        joined_at: clock::at(3_000),
        ..first.clone()
    };
    let elsewhere = GuestSummary {
        id: GuestId::generate(clock::at(4_000)),
        invitation: GuestInvitationId::generate(clock::at(1_500)),
        access_token: AccessToken::given("priya's elsewhere").digest(),
        joined_at: clock::at(4_000),
        ..first.clone()
    };
    let jonas = GuestSummary {
        email: None,
        ..a_guest("Jonas", 5_000, 1)
    };
    for guest in [&first, &again, &elsewhere, &jonas] {
        catalog.remember(guest).await;
    }
    let joined_with = |invitation: GuestInvitationId, email: EmailAddress| async move {
        catalog
            .catalog
            .joined_with(&invitation, &email)
            .await
            .expect("asking should succeed")
    };

    // then: through the first invitation with her address, the latest of her two is found
    assert_eq!(
        joined_with(first.invitation, an_address("Priya")).await,
        Some(again)
    );
    // and: through the other, the one who joined there
    assert_eq!(
        joined_with(elsewhere.invitation, an_address("Priya")).await,
        Some(elsewhere)
    );
    // and: an address nobody joined with finds nobody, nor does one who left none
    assert_eq!(
        joined_with(first.invitation, an_address("Jonas")).await,
        None
    );
}

macro_rules! guests_conformance_case {
    ($workbench:ty, $case:ident) => {
        #[tokio::test]
        async fn $case() {
            use $crate::guests_suite::Workbench;

            let bench = <$workbench>::setup().await;
            $crate::guests_suite::$case(&bench.committing()).await;
            bench.cleanup().await;
        }
    };
}

macro_rules! guests_conformance_tests {
    ($workbench:ty) => {
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_found_by_the_digest_of_their_access_token
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_version_heard_late_changes_nothing
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            no_two_guests_are_kept_with_the_same_access_token
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            what_was_written_in_a_transaction_that_is_dropped_is_gone
        );
        $crate::guests_suite::guests_conformance_case!(
            $workbench,
            a_guest_is_found_by_the_invitation_and_address_they_joined_with_the_latest_if_several
        );
    };
}

pub(crate) use {guests_conformance_case, guests_conformance_tests};
