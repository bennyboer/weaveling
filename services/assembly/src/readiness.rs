use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;

/// How long each thing needed may take to answer before the instance counts it as not answering.
pub const ANSWER_WITHIN: Duration = Duration::from_secs(2);

/// Something the instance cannot work without, such as its database or the server its messages travel on.
/// It is asked whether it answers whenever someone asks whether the instance is ready.
#[async_trait]
pub trait Needed: Send + Sync {
    /// What it is, in words an operator reads in the answer, such as "the database".
    fn named(&self) -> &'static str;

    /// Whether it answers right now. The reason it does not is only written to the log.
    async fn answers(&self) -> Result<(), String>;
}

/// Asks everything needed whether it answers, each for at most `ANSWER_WITHIN`.
/// It answers 200 when all of them do. Otherwise it answers 503 and names those that did not,
/// without their reasons, as anyone may ask.
pub async fn answer(needed: &[Arc<dyn Needed>]) -> (StatusCode, String) {
    let mut silent = Vec::new();
    for each in needed {
        let answered = tokio::select! {
            answered = each.answers() => answered,
            () = runtime::sleep(ANSWER_WITHIN) => Err(format!("no answer within {ANSWER_WITHIN:?}")),
        };
        if let Err(why) = answered {
            tracing::warn!(needed = each.named(), %why, "the instance is not ready");
            silent.push(each.named());
        }
    }

    if silent.is_empty() {
        return (StatusCode::OK, "ready".to_owned());
    }

    (
        StatusCode::SERVICE_UNAVAILABLE,
        format!("not ready: {} did not answer", silent.join(", ")),
    )
}

/// The database a feature keeps its work in, which answers when a transaction can be begun in it.
pub struct DatabaseNeeded {
    transactions: Arc<dyn transactions::Transactions>,
}

impl DatabaseNeeded {
    pub fn of(transactions: Arc<dyn transactions::Transactions>) -> Self {
        Self { transactions }
    }
}

#[async_trait]
impl Needed for DatabaseNeeded {
    fn named(&self) -> &'static str {
        "the database"
    }

    async fn answers(&self) -> Result<(), String> {
        self.transactions
            .begin()
            .await
            .map(drop)
            .map_err(|why| why.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Answering(&'static str);

    #[async_trait]
    impl Needed for Answering {
        fn named(&self) -> &'static str {
            self.0
        }

        async fn answers(&self) -> Result<(), String> {
            Ok(())
        }
    }

    struct Failing(&'static str);

    #[async_trait]
    impl Needed for Failing {
        fn named(&self) -> &'static str {
            self.0
        }

        async fn answers(&self) -> Result<(), String> {
            Err("connection refused".to_owned())
        }
    }

    struct Hanging;

    #[async_trait]
    impl Needed for Hanging {
        fn named(&self) -> &'static str {
            "the stream"
        }

        async fn answers(&self) -> Result<(), String> {
            std::future::pending().await
        }
    }

    #[tokio::test]
    async fn an_instance_whose_needs_all_answer_is_ready() {
        // given: a database and a stream that answer
        let needed: Vec<Arc<dyn Needed>> = vec![
            Arc::new(Answering("the database")),
            Arc::new(Answering("the stream")),
        ];

        // when: it is asked whether it is ready
        let answered = crate::readiness::answer(&needed).await;

        // then: it is
        assert_eq!(answered, (StatusCode::OK, "ready".to_owned()));
    }

    #[tokio::test]
    async fn an_instance_names_what_did_not_answer_but_not_why() {
        // given: a database that refuses and a stream that answers
        let needed: Vec<Arc<dyn Needed>> = vec![
            Arc::new(Failing("the database")),
            Arc::new(Answering("the stream")),
        ];

        // when: it is asked whether it is ready
        let (status, text) = crate::readiness::answer(&needed).await;

        // then: it is not, and it names the database without the reason
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(text, "not ready: the database did not answer");
    }

    #[tokio::test(start_paused = true)]
    async fn a_need_that_hangs_counts_as_not_answering() {
        // given: a stream that never answers
        let needed: Vec<Arc<dyn Needed>> = vec![Arc::new(Hanging)];

        // when: it is asked whether it is ready
        let (status, text) = crate::readiness::answer(&needed).await;

        // then: it gives up on the stream after a while and says so
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(text, "not ready: the stream did not answer");
    }
}
