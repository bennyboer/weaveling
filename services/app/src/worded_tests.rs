use std::sync::Arc;

use clock::SystemClock;

use crate::{Accounts, Adapters};

const ENGLISH: &str = include_str!("../../../clients/web/public/catalogue/en.ftl");

#[tokio::test(flavor = "multi_thread")]
async fn every_listener_wired_says_in_plain_words_what_it_could_not_do() {
    // given: the instance with every feature wired, accounts too
    let adapters = Adapters::in_memory(Accounts::On, Arc::new(SystemClock)).await;
    let dispatcher = adapters.dispatcher.clone();
    let _app = crate::app(adapters);

    // when: the listeners are named
    let listeners = dispatcher.listener_names();

    // then: the catalogue words what each could not do
    assert!(!listeners.is_empty());
    let unworded: Vec<String> = listeners
        .iter()
        .map(|listener| format!("refusal-by-{listener} = "))
        .filter(|worded| {
            !ENGLISH
                .lines()
                .any(|line| line.starts_with(worded.as_str()))
        })
        .collect();
    assert!(
        unworded.is_empty(),
        "the operator is told in plain words what a listener could not do, so each needs them: \
         {unworded:?}"
    );
}
