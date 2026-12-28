use tracing::Subscriber;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

use crate::LogFormat;

/// What is logged unless `RUST_LOG` says otherwise.
const LOG_LEVEL_UNLESS_TOLD: &str = "info";

/// Starts writing the logs of the whole process to standard output, in the format chosen.
/// A process logs through one writer only, so this is called once, as the instance starts.
pub fn logging(format: LogFormat) {
    tracing::subscriber::set_global_default(crate::logging::written_as(format, std::io::stdout))
        .expect("no other logging should be set up");
}

fn written_as<W>(format: LogFormat, writer: W) -> Box<dyn Subscriber + Send + Sync>
where
    W: for<'writer> MakeWriter<'writer> + Send + Sync + 'static,
{
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(LOG_LEVEL_UNLESS_TOLD));
    let written = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(writer);

    match format {
        LogFormat::Text => Box::new(written.finish()),
        LogFormat::Json => Box::new(
            written
                .json()
                .flatten_event(true)
                .with_span_list(false)
                .finish(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};
    use std::sync::{Arc, Mutex};

    use serde_json::Value;

    use super::*;

    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);

    impl Write for Kept {
        fn write(&mut self, written: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .expect("lock poisoned")
                .extend_from_slice(written);
            Ok(written.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl<'writer> MakeWriter<'writer> for Kept {
        type Writer = Kept;

        fn make_writer(&'writer self) -> Self::Writer {
            self.clone()
        }
    }

    impl Kept {
        fn lines(&self) -> Vec<String> {
            String::from_utf8(self.0.lock().expect("lock poisoned").clone())
                .expect("logs are text")
                .lines()
                .map(str::to_owned)
                .collect()
        }
    }

    #[test]
    fn as_json_each_event_is_one_object_with_each_field_of_its_own() {
        // given: logs written as JSON
        let kept = Kept::default();
        let written = crate::logging::written_as(LogFormat::Json, kept.clone());

        // when: a chore fails, inside a request's span
        tracing::subscriber::with_default(written, || {
            let _request = tracing::info_span!("request", uri = "/api/projects").entered();
            tracing::warn!(chore = "sweep-links", attempts = 3, "a chore failed");
        });

        // then: one line was written, a JSON object with the event's fields at the top
        let lines = kept.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        let event: Value = serde_json::from_str(&lines[0]).expect("the line is JSON");
        assert_eq!(event["level"], "WARN");
        assert_eq!(event["message"], "a chore failed");
        assert_eq!(event["chore"], "sweep-links");
        assert_eq!(event["attempts"], 3);
        assert!(event["timestamp"].is_string(), "{event}");
        // and: the span it happened in
        assert_eq!(event["span"]["name"], "request");
        assert_eq!(event["span"]["uri"], "/api/projects");
    }

    #[test]
    fn as_text_each_event_is_one_plain_line() {
        // given: logs written as text
        let kept = Kept::default();
        let written = crate::logging::written_as(LogFormat::Text, kept.clone());

        // when: a chore fails
        tracing::subscriber::with_default(written, || {
            tracing::warn!(chore = "sweep-links", "a chore failed");
        });

        // then: one line was written, which is no JSON
        let lines = kept.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("a chore failed"), "{}", lines[0]);
        assert!(lines[0].contains("sweep-links"), "{}", lines[0]);
        assert!(serde_json::from_str::<Value>(&lines[0]).is_err());
    }
}
