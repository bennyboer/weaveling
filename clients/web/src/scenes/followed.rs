use leptos::prelude::*;
use leptos::task;
use scenes_contract::{SceneGoneDTO, SceneSummaryDTO};

use crate::projects::model::ProjectId;
use crate::scenes::model::{SceneId, SceneSummary};
use crate::scenes::service;
use crate::shared::networking::asking::Asking;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::live::Subscription;
use live_contract::FrameDTO;

#[derive(Clone)]
enum Heard {
    Kept(SceneSummary),
    Gone(SceneId),
}

/// Follows the scenes of a project: each listing, each scene told as it now stands, and each scene told gone.
/// What is told while a listing is asked for is taken in again once the listing arrives.
pub fn follow(
    project: &ProjectId,
    listed: impl Fn(&[SceneSummary]) + Copy + 'static,
    told: impl Fn(&SceneSummary) + Copy + 'static,
    gone: impl Fn(&SceneId) + Copy + 'static,
    failed: impl Fn(ApiError) + Copy + 'static,
) -> (Subscription, impl Fn() + Clone + 'static) {
    let meanwhile = StoredValue::new(None::<Vec<Heard>>);
    let take_in = move |heard: &Heard| match heard {
        Heard::Kept(summary) => told(summary),
        Heard::Gone(scene) => gone(scene),
    };
    let asking = Asking::new();
    let asking = {
        let project = StoredValue::new(project.clone());

        move || {
            let project = project.get_value();
            let asked = asking.next();
            meanwhile.set_value(Some(Vec::new()));

            task::spawn_local(async move {
                let answer = service::in_project(&project).await;
                if !asking.is_latest(asked) {
                    return;
                }
                match answer {
                    Ok(all) => {
                        listed(&all);
                        for heard in meanwhile.try_get_value().flatten().unwrap_or_default() {
                            take_in(&heard);
                        }
                    }
                    Err(failure) => failed(failure),
                }
                _ = meanwhile.try_set_value(None);
            });
        }
    };
    let following = Subscription::start(
        "scenes",
        &[("project", project.to_string().as_str())],
        move |frame: FrameDTO| {
            let Some(heard) = crate::scenes::followed::heard_in(frame) else {
                return;
            };
            _ = meanwhile.try_update_value(|held| {
                if let Some(held) = held {
                    held.push(heard.clone());
                }
            });
            take_in(&heard);
        },
        asking,
    );

    (following, asking)
}

fn heard_in(frame: FrameDTO) -> Option<Heard> {
    if let Ok(found) = serde_json::from_value::<SceneSummaryDTO>(frame.event.clone()) {
        return Some(Heard::Kept(crate::scenes::model::to_scene_summary(found)));
    }

    serde_json::from_value::<SceneGoneDTO>(frame.event)
        .ok()
        .map(|gone| Heard::Gone(SceneId::from(gone.gone)))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn a_frame(event: serde_json::Value) -> FrameDTO {
        FrameDTO {
            of: Some("scene_1".to_owned()),
            version: 1,
            at: None,
            event,
        }
    }

    #[test]
    fn a_scene_told_as_it_stands_is_heard_as_kept() {
        // given: a frame telling a scene as it stands
        let frame = a_frame(
            json!({ "id": "scene_1", "project": "project_1", "title": "The loom", "opening": "" }),
        );

        // when: it is heard
        let heard = heard_in(frame);

        // then: the scene is kept with its title
        assert!(matches!(heard, Some(Heard::Kept(summary)) if summary.title == "The loom"));
    }

    #[test]
    fn a_scene_told_gone_is_heard_as_gone() {
        // given: a frame telling a scene is gone
        let frame = a_frame(json!({ "gone": "scene_1", "project": "project_1" }));

        // when: it is heard
        let heard = heard_in(frame);

        // then: that scene is gone
        assert!(
            matches!(heard, Some(Heard::Gone(scene)) if scene == SceneId::from("scene_1".to_owned()))
        );
    }

    #[test]
    fn a_frame_of_neither_shape_is_not_heard() {
        // given: a frame of another shape
        let frame = a_frame(json!({ "something": "else" }));

        // when: it is heard
        let heard = heard_in(frame);

        // then: nothing is heard
        assert!(heard.is_none());
    }
}
