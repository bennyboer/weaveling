use crate::ideas::model::IdeaId;
use crate::outline::model::Attachment;
use crate::scenes::model::SceneId;

#[test]
fn only_a_placed_scene_missing_from_those_known_is_unknown() {
    // given:
    let attached = vec![
        Attachment::Idea(IdeaId::from("idea_1".to_owned())),
        Attachment::Scene(SceneId::from("scene_1".to_owned())),
    ];

    // expect:
    assert!(crate::outline::project_outline::any_scene_unknown(
        &attached,
        &[]
    ));
    // and:
    assert!(!crate::outline::project_outline::any_scene_unknown(
        &attached[..1],
        &[]
    ));
}
