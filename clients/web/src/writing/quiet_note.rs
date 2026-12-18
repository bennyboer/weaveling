use leptos::prelude::*;

use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::question::Question;

pub fn told_quietly(desk: WritingDesk) {
    Effect::new(move || {
        let rearranged = desk.structure.rearranged_by_others();
        if rearranged.is_empty() {
            return;
        }
        let mut around = untrack(|| desk.writing_in.last_written_in());
        while let Some(section) = around {
            if rearranged.contains(&section) {
                let title = untrack(|| desk.structure.title_of(&section)).unwrap_or_default();
                desk.quiet_note.tell(speech::say_about(
                    "quiet-rearranged",
                    "section",
                    title.trim(),
                ));
                return;
            }
            around = desk.structure.parent_of(&section);
        }
    });

    Effect::new(move || {
        let removed = desk.structure.removed_by_others();
        let Some((section, scene)) = untrack(|| desk.writing_in.was_writing_in()) else {
            return;
        };
        let Some(mine) = removed.into_iter().find(|gone| gone.section == section) else {
            return;
        };
        match scene {
            Some(scene) => desk.margin.ask(Question::RemovedMeanwhile {
                title: mine.title,
                scene,
            }),
            None => desk.quiet_note.tell(speech::say_about(
                "quiet-removed",
                "section",
                mine.title.trim(),
            )),
        }
    });

    Effect::new(move |told_before: Option<u64>| {
        let times = desk.structure.overtaken();
        if told_before.is_some_and(|before| before < times) {
            desk.quiet_note.tell(speech::say("quiet-overtaken"));
        }
        times
    });
}
