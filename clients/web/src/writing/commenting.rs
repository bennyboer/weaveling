use crate::comments::model::LiveWorkPlace;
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
