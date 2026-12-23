use std::sync::Arc;

use messaging::{Broadcasting, Heard, Topic, Unheard};
use scenes_core::SceneId;
use uuid::Uuid;
use yrs::encoding::read::{Cursor, Error, Read};
use yrs::encoding::write::Write;

/// The topic the live scenes of every instance relay their frames on.
fn topic() -> Topic {
    Topic::named("scene-frames")
}

/// Passes what happens in a live scene on to the same scene on every other instance.
/// Each instance draws its own name, so it can let by what it relayed itself.
pub(crate) struct Relay {
    broadcasting: Arc<dyn Broadcasting>,
    instance: Uuid,
}

/// A frame relayed by an instance for one of its live scenes.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Relayed {
    pub instance: Uuid,
    pub scene: String,
    pub frame: Vec<u8>,
}

impl Relay {
    /// A relay for this instance, and what the others relay from now on.
    pub(crate) async fn over(
        broadcasting: Arc<dyn Broadcasting>,
    ) -> Result<(Self, Heard), Unheard> {
        let heard = broadcasting.hear(crate::relaying::topic()).await?;

        Ok((
            Self {
                broadcasting,
                instance: Uuid::new_v4(),
            },
            heard,
        ))
    }

    pub(crate) fn pass_on(&self, scene: SceneId, frame: Vec<u8>) {
        let relayed = Relayed {
            instance: self.instance,
            scene: scene.to_string(),
            frame,
        };
        self.broadcasting
            .broadcast(crate::relaying::topic(), relayed.encode());
    }

    /// Whether the frame was relayed by this very instance.
    pub(crate) fn is_own(&self, relayed: &Relayed) -> bool {
        relayed.instance == self.instance
    }
}

impl Relayed {
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.write_buf(self.instance.as_bytes());
        out.write_string(&self.scene);
        out.write_buf(&self.frame);

        out
    }

    pub(crate) fn decode(relayed: &[u8]) -> Result<Self, Error> {
        let mut cursor = Cursor::new(relayed);
        let instance = Uuid::from_slice(cursor.read_buf()?).map_err(|_| Error::UnexpectedValue)?;

        Ok(Self {
            instance,
            scene: cursor.read_string()?.to_owned(),
            frame: cursor.read_buf()?.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_relayed_survives_a_round_trip() {
        // given: a relayed frame
        let relayed = Relayed {
            instance: Uuid::new_v4(),
            scene: "scene_1".to_owned(),
            frame: vec![0, 2, 1, 7],
        };

        // when: it is encoded and decoded
        let decoded = Relayed::decode(&relayed.encode()).expect("our own relay should decode");

        // then: it is what was relayed
        assert_eq!(decoded, relayed);
    }

    #[test]
    fn a_truncated_relay_is_an_error_not_a_panic() {
        // expect: truncated relays and names of the wrong length are refused
        assert!(Relayed::decode(&[]).is_err());
        assert!(Relayed::decode(&[3, 1, 2, 3]).is_err());
        let mut short = Relayed {
            instance: Uuid::new_v4(),
            scene: "scene_1".to_owned(),
            frame: vec![1],
        }
        .encode();
        short.truncate(short.len() - 1);
        assert!(Relayed::decode(&short).is_err());
    }
}
