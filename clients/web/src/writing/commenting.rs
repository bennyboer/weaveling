use crate::comments::model::{Comment, CommentId, LiveWorkPlace};
use crate::comments::service;
use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;

/// Begins a comment on the passage chosen in a scene, its box hanging beside it, from the toolbar or Ctrl+Alt+M.
/// Nothing is begun where no words are chosen.
pub fn begin_on_the_passage(scene: &SceneId, desk: WritingDesk) {
    let Some(selected) = leptos::prelude::untrack(|| desk.formatting.in_scene(scene)) else {
        return;
    };
    let Some(quote) = desk
        .editors
        .with_editor(scene, ProseEditor::selected_text)
        .filter(|quote| !quote.trim().is_empty())
    else {
        return;
    };
    desk.live_comments.begin(
        LiveWorkPlace::Passage {
            scene: scene.clone(),
            quote,
        },
        format!(
            "--above: {}px; --below: {}px",
            selected.above, selected.below
        ),
    );
    desk.editors
        .with_editor(scene, ProseEditor::hold_for_a_comment);
}

/// Begins a comment on all of a scene or section, in its inspector, opened for it.
pub fn begin_on_the_whole(inspected: Inspected, desk: WritingDesk) {
    let whole = match &inspected {
        Inspected::Scene(scene) => LiveWorkPlace::Scene(scene.clone()),
        Inspected::Section(section) => LiveWorkPlace::Section(section.clone()),
    };
    desk.inspector.follow(inspected);
    desk.inspector.drawer().open();
    desk.live_comments.begin(whole, String::new());
}

/// Marks the passage a comment was kept on in its scene's text, or lets go of the passage held for it
/// where none was kept.
pub fn mark_the_passage(desk: WritingDesk, scene: &SceneId, kept: Option<&CommentId>) {
    desk.editors.with_editor(scene, |editor| match kept {
        Some(comment) => _ = editor.mark_comment(comment.as_str()),
        None => editor.let_go_of_the_comment(),
    });
}

/// Asks which of the comments marked in a scene's text you may see, as its editor tells them,
/// and hands those to the editor to draw, with who sees each. The others stay in the text undrawn.
pub fn see_what_is_marked(scene: SceneId, desk: WritingDesk, told: &str) {
    let marked: Vec<CommentId> = serde_json::from_str::<Vec<String>>(told)
        .unwrap_or_default()
        .into_iter()
        .map(CommentId::from)
        .collect();
    leptos::task::spawn_local(async move {
        let found = if marked.is_empty() {
            Vec::new()
        } else {
            service::pieces(&marked).await.unwrap_or_default()
        };
        let seen = crate::writing::commenting::seen(&found);
        desk.editors
            .with_editor(&scene, |editor| editor.see_comments(&seen));
    });
}

fn seen(found: &[Comment]) -> String {
    serde_json::Value::Array(
        found
            .iter()
            .filter(|piece| !piece.in_the_trash)
            .map(|piece| {
                serde_json::json!({
                    "id": piece.id.to_string(),
                    "visibility": crate::comments::model::to_visibility_dto(piece.visibility),
                })
            })
            .collect(),
    )
    .to_string()
}
