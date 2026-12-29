use scenes_core::{
    Page, ProjectLink, QuotationRestylingProgress, QuotationRestylingStanding,
    QuotationRestylingTasks,
};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryQuotationRestylingTasks;

#[tokio::test]
async fn the_restylings_put_back_go_on_where_they_stood() {
    // given: one restyling part done and one finished
    let tasks = InMemoryQuotationRestylingTasks::new();
    let (going, finished) = (
        ProjectLink::from("project_1"),
        ProjectLink::from("project_2"),
    );
    let transactions = InMemoryTransactions::new();
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    tasks
        .begin(&mut transaction, &going, 4, 10, None)
        .await
        .expect("beginning a restyling should succeed");
    tasks
        .progressed(
            &mut transaction,
            &going,
            4,
            Page {
                from: None,
                to: Some("scene_3"),
                done: 3,
            },
            false,
        )
        .await
        .expect("progressing should succeed");
    tasks
        .begin(&mut transaction, &finished, 2, 1, Some("scene_0"))
        .await
        .expect("beginning a restyling should succeed");
    tasks
        .progressed(
            &mut transaction,
            &finished,
            2,
            Page {
                from: Some("scene_0"),
                to: None,
                done: 1,
            },
            true,
        )
        .await
        .expect("progressing should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into tasks begun anew
    let begun_anew = InMemoryQuotationRestylingTasks::new();
    begun_anew
        .put_back(tasks.held())
        .expect("the tasks read back what they wrote");

    // then: each shows the progress it had
    assert_eq!(
        begun_anew
            .progress(&going)
            .await
            .expect("reading should succeed"),
        Some(QuotationRestylingProgress {
            change: 4,
            total: 10,
            done: 3,
            finished: false,
        })
    );
    assert_eq!(
        begun_anew
            .progress(&finished)
            .await
            .expect("reading should succeed"),
        Some(QuotationRestylingProgress {
            change: 2,
            total: 1,
            done: 1,
            finished: true,
        })
    );
    // and: the one going on stands where it stopped
    let mut transaction = transactions
        .begin()
        .await
        .expect("beginning should succeed");
    assert_eq!(
        begun_anew
            .standing(&mut transaction, &going)
            .await
            .expect("reading should succeed"),
        Some(QuotationRestylingStanding {
            change: 4,
            cursor: Some("scene_3".to_owned()),
            finished: false,
        })
    );
    // and: they hold what the tasks held
    assert_eq!(begun_anew.held(), tasks.held());
}

#[test]
fn what_is_not_a_list_of_restylings_is_unreadable() {
    // given: quotation restyling tasks
    let tasks = InMemoryQuotationRestylingTasks::new();

    // when: something else is put back
    let put_back = tasks.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}
