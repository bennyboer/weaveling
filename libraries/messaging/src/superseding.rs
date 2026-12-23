use std::collections::HashMap;
use std::hash::Hash;

use crate::message::Message;

/// The messages, in their order, without the state messages a later one among them supersedes.
/// `state_of` tells which thing a state message is of, and at which version.
/// A later one of the same thing at the same version or a newer one supersedes it.
/// A message `state_of` answers nothing for is always kept, such as a deletion.
pub fn without_the_superseded<'a, K: Eq + Hash>(
    messages: &[&'a Message],
    state_of: impl Fn(&Message) -> Option<(K, u64)>,
) -> Vec<&'a Message> {
    let mut newest_later: HashMap<K, u64> = HashMap::new();
    let mut kept = Vec::with_capacity(messages.len());
    for message in messages.iter().rev() {
        match state_of(message) {
            None => kept.push(*message),
            Some((of, version)) => match newest_later.get_mut(&of) {
                Some(newest) if *newest >= version => {}
                Some(newest) => {
                    kept.push(*message);
                    *newest = version;
                }
                None => {
                    kept.push(*message);
                    newest_later.insert(of, version);
                }
            },
        }
    }
    kept.reverse();

    kept
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::OffsetDateTime;

    use super::*;
    use crate::RoutingKey;

    fn a_state(of: &str, version: u64) -> Message {
        Message::opening(
            RoutingKey::parse("state.scene-text.changed").expect("a plain key"),
            json!({ "scene": of, "version": version }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn a_deletion(of: &str) -> Message {
        Message::opening(
            RoutingKey::parse("scene.deleted").expect("a plain key"),
            json!({ "scene": of }),
            OffsetDateTime::UNIX_EPOCH,
        )
    }

    fn state_of(message: &Message) -> Option<(String, u64)> {
        (message.routing.to_string() == "state.scene-text.changed").then(|| {
            (
                message.payload["scene"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                message.payload["version"].as_u64().unwrap_or_default(),
            )
        })
    }

    fn told(kept: &[&Message]) -> Vec<String> {
        kept.iter()
            .map(|message| {
                format!(
                    "{} {} {}",
                    message.routing,
                    message.payload["scene"].as_str().unwrap_or_default(),
                    message.payload["version"]
                )
            })
            .collect()
    }

    #[test]
    fn only_the_newest_state_of_each_thing_is_kept() {
        // given: three states of one scene and one of another, as they came
        let (one, two, three, other) = (
            a_state("a", 1),
            a_state("a", 2),
            a_state("a", 3),
            a_state("b", 1),
        );

        // when: the superseded are left out
        let kept = without_the_superseded(&[&one, &other, &two, &three], state_of);

        // then: the newest of each is kept, where it came
        assert_eq!(
            told(&kept),
            vec![
                "state.scene-text.changed b 1",
                "state.scene-text.changed a 3"
            ]
        );
    }

    #[test]
    fn a_later_state_of_an_older_version_supersedes_nothing() {
        // given: a newer state that came before an older one
        let (newer, older) = (a_state("a", 5), a_state("a", 4));

        // when: the superseded are left out
        let kept = without_the_superseded(&[&newer, &older], state_of);

        // then: the newer is kept, and so is the older, which its listener ignores
        assert_eq!(
            told(&kept),
            vec![
                "state.scene-text.changed a 5",
                "state.scene-text.changed a 4"
            ]
        );
    }

    #[test]
    fn what_is_no_state_is_kept_in_its_place() {
        // given: a state of a scene, its deletion, and a state of another
        let (state, deleted, other) = (a_state("a", 1), a_deletion("a"), a_state("b", 1));

        // when: the superseded are left out
        let kept = without_the_superseded(&[&state, &deleted, &other], state_of);

        // then: all are kept, in their order
        assert_eq!(
            told(&kept),
            vec![
                "state.scene-text.changed a 1",
                "scene.deleted a null",
                "state.scene-text.changed b 1"
            ]
        );
    }
}
