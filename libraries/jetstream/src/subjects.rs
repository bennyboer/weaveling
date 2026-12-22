use messaging::{RoutingKey, Subscription};
use thiserror::Error;

const SEPARATOR: char = '.';
const REST: &str = "#";
const NATS_REST: &str = ">";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("`{0}` has `#` before its last part, which a NATS subject cannot say")]
pub struct Untranslatable(pub String);

/// The subject a message is published on: its routing key beneath the root.
pub(crate) fn of(root: &str, routing: &RoutingKey) -> String {
    format!("{root}{SEPARATOR}{routing}")
}

/// The subjects that hear what a subscription hears, beneath the root.
/// A `#` at the end hears no part or any number of them, so it becomes two subjects:
/// the parts before it alone, and those parts followed by `>`.
pub(crate) fn heard_by(
    root: &str,
    subscription: &Subscription,
) -> Result<Vec<String>, Untranslatable> {
    let pattern = subscription.to_string();
    let parts: Vec<&str> = pattern.split(SEPARATOR).collect();
    let Some((last, before)) = parts.split_last() else {
        return Ok(Vec::new());
    };
    if before.contains(&REST) {
        return Err(Untranslatable(pattern));
    }
    if *last != REST {
        return Ok(vec![format!("{root}{SEPARATOR}{pattern}")]);
    }
    if before.is_empty() {
        return Ok(vec![format!("{root}{SEPARATOR}{NATS_REST}")]);
    }
    let leading = before.join(".");

    Ok(vec![
        format!("{root}{SEPARATOR}{leading}"),
        format!("{root}{SEPARATOR}{leading}{SEPARATOR}{NATS_REST}"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(pattern: &str) -> Result<Vec<String>, Untranslatable> {
        crate::subjects::heard_by(
            "weaveling",
            &Subscription::parse(pattern).expect("a plain pattern parses"),
        )
    }

    #[test]
    fn a_message_is_published_beneath_the_root() {
        // given: a routing key
        let routing = RoutingKey::parse("idea.captured").expect("a plain key parses");

        // expect: its subject is the key beneath the root
        assert_eq!(
            crate::subjects::of("weaveling", &routing),
            "weaveling.idea.captured"
        );
    }

    #[test]
    fn a_subscription_without_hash_is_its_own_subject() {
        // expect: plain parts and `*` stay as they are
        assert_eq!(
            heard("idea.captured"),
            Ok(vec!["weaveling.idea.captured".to_owned()])
        );
        assert_eq!(heard("idea.*"), Ok(vec!["weaveling.idea.*".to_owned()]));
    }

    #[test]
    fn a_trailing_hash_hears_the_parts_before_it_alone_and_anything_beneath_them() {
        // expect: `idea.#` hears `idea` and everything beneath it
        assert_eq!(
            heard("idea.#"),
            Ok(vec![
                "weaveling.idea".to_owned(),
                "weaveling.idea.>".to_owned()
            ])
        );
    }

    #[test]
    fn a_hash_alone_hears_everything_beneath_the_root() {
        // expect: `#` hears every subject beneath the root
        assert_eq!(heard("#"), Ok(vec!["weaveling.>".to_owned()]));
    }

    #[test]
    fn a_hash_before_the_last_part_is_refused() {
        // expect: NATS has no way to say it
        assert_eq!(
            heard("idea.#.captured"),
            Err(Untranslatable("idea.#.captured".to_owned()))
        );
    }
}
