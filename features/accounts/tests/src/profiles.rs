use accounts_core::AccountsError;

use crate::projects_to_hand_over::{a_verified_account, ada_alone_owning_a_project_grace_is_in};
use crate::wiring;

#[tokio::test]
async fn the_profile_of_someone_is_seen_by_themselves_and_whoever_shares_a_project_and_by_nobody_else()
 {
    // given: ada and grace in a project, and zed in none of theirs
    let wired = wiring::a_workbench();
    let (ada, grace, _) = ada_alone_owning_a_project_grace_is_in(&wired).await;
    let zed = a_verified_account(&wired, "zed@example.com").await;

    // when: grace looks at ada, and ada at herself
    let by_grace = wired.accounts.profile(&ada, &grace).await;
    let by_ada = wired.accounts.profile(&ada, &ada).await;

    // then: both see her name, as she signed up
    for seen in [by_grace, by_ada] {
        let seen = seen.expect("ada is there for them");
        assert_eq!(seen.account, ada);
        assert_eq!(seen.name, "Someone");
        assert_eq!(seen.picture, None);
    }

    // when: zed, who shares no project with her, looks at ada
    let by_zed = wired.accounts.profile(&ada, &zed).await;

    // then: she is not there for him
    assert!(matches!(by_zed, Err(AccountsError::ProfileNotThere)));
}
