use std::sync::Arc;
use std::time::Duration;

use authorizing::AccessWatch;
use clock::SystemClock;
use live::{Broadcaster, Frames, Hearing};
use messaging::{Broadcasting, InMemoryDeliveries, InProcessBroadcasting, InProcessDispatcher};
use tokio::time;

use crate::{Context, Messaging, Secrets};

fn an_instance_on(broadcasting: &Arc<dyn Broadcasting>) -> Context {
    Context {
        clock: Arc::new(SystemClock),
        messaging: Messaging {
            publisher: Arc::new(InProcessDispatcher::queueing_to(Arc::new(
                InMemoryDeliveries::new(),
            ))),
            broadcasting: broadcasting.clone(),
        },
        with_accounts: true,
        secrets: Secrets::drawn(),
    }
}

async fn next_frame(hearing: &mut Hearing<String>) -> Option<Arc<str>> {
    time::timeout(Duration::from_millis(100), hearing.next())
        .await
        .ok()?
}

async fn heard(watch: &mut AccessWatch) -> bool {
    time::timeout(Duration::from_millis(100), watch.changed())
        .await
        .is_ok()
}

#[tokio::test]
async fn what_a_teller_tells_reaches_the_sockets_of_every_instance() {
    // given: two instances on one broadcasting, each with a socket following a project
    let broadcasting: Arc<dyn Broadcasting> = Arc::new(InProcessBroadcasting::new());
    let topic = messaging::Topic::named("word-counts");
    let (first, second) = (Broadcaster::new(), Broadcaster::new());
    let (mut on_first, mut on_second) = (
        first.hear("project_loom".to_owned()),
        second.hear("project_loom".to_owned()),
    );
    let teller = an_instance_on(&broadcasting)
        .teller(first, topic)
        .await
        .expect("in process it is heard");
    let _listening = an_instance_on(&broadcasting)
        .teller(second, topic)
        .await
        .expect("in process it is heard");

    // when: the first instance tells of the project
    teller.tell("project_loom".to_owned(), "scene_1", 42);

    // then: the sockets of both instances hear it
    for hearing in [&mut on_first, &mut on_second] {
        let frame = next_frame(hearing).await.expect("the socket hears it");
        assert!(frame.contains(r#""of":"scene_1""#), "{frame}");
    }
}

#[tokio::test]
async fn whose_access_changed_reaches_the_watches_of_that_feature_on_every_instance_alone() {
    // given: two instances on one broadcasting, each with the access changes of ideas
    let broadcasting: Arc<dyn Broadcasting> = Arc::new(InProcessBroadcasting::new());
    let (first, second) = (an_instance_on(&broadcasting), an_instance_on(&broadcasting));
    let ideas = first
        .access_changes_of("ideas")
        .await
        .expect("in process it is heard");
    let ideas_elsewhere = second
        .access_changes_of("ideas")
        .await
        .expect("in process it is heard");
    // and: the access changes of scenes on the second instance
    let scenes = second
        .access_changes_of("scenes")
        .await
        .expect("in process it is heard");
    let (mut watching_ideas, mut watching_scenes) = (
        ideas_elsewhere.watch("project_loom"),
        scenes.watch("project_loom"),
    );

    // when: the first instance tells that the access to a project changed in ideas
    ideas.tell("project_loom");

    // then: the watch of ideas on the second instance hears it
    assert!(heard(&mut watching_ideas).await);
    // and: the watch of scenes does not
    assert!(!heard(&mut watching_scenes).await);
}
