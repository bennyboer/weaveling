use feedback_contract::SubjectDTO;
use leptos::prelude::*;

use crate::feedback::model::{FeedbackId, Who};
use crate::feedback::service as feedback;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;

/// How many people are offered at once when an "@" is typed.
const OFFERED_AT_ONCE: usize = 6;

/// Someone a comment may mention, by who they are and the name they go by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Someone {
    pub who: Who,
    pub name: String,
}

/// Whom a comment written here may mention, as the feedback tells it: whoever may read the project,
/// and in a reading copy, or in a thread on one, whoever its feedback may mention besides.
#[derive(Clone, Copy)]
pub struct Mentionable {
    project: StoredValue<ProjectId>,
    offered: LocalResource<Vec<Someone>>,
}

impl Mentionable {
    /// Offers whoever the feedback may mention to whatever comment is written here.
    pub fn provided_for(project: &ProjectId, copy: Option<&ReadingCopyId>) {
        let on = copy.map(|copy| SubjectDTO::ReadingCopy(copy.to_string()));
        provide_context(Self::asked(project.clone(), on, Signal::stored(true)));
    }

    /// Offers whoever the feedback may mention in a thread to a reply written or changed in it,
    /// wherever the thread is shown: those of its copy too, also outside the copy.
    /// The feedback is asked only while something is written in the thread, so a thread merely shown asks nothing.
    pub fn provided_in_thread(root: &FeedbackId, writing: Signal<bool>) {
        if let Some(around) = use_context::<Self>() {
            let on = SubjectDTO::Feedback(root.to_string());
            provide_context(Self::asked(around.project.get_value(), Some(on), writing));
        }
    }

    /// Whom the feedback may mention in the project, and on the subject, if any, asked whenever it is wanted.
    fn asked(project: ProjectId, on: Option<SubjectDTO>, wanted: Signal<bool>) -> Self {
        Self {
            project: StoredValue::new(project.clone()),
            offered: LocalResource::new(move || {
                let (project, on, wanted) = (project.clone(), on.clone(), wanted.get());

                async move {
                    if !wanted {
                        return Vec::new();
                    }

                    feedback::mentionable_in(&project, on.as_ref())
                        .await
                        .unwrap_or_default()
                }
            }),
        }
    }

    /// Those with a word of their name beginning as typed, a few at most.
    pub fn matching(self, typed: &str) -> Vec<Someone> {
        let typed = typed.to_lowercase();

        self.offered
            .get()
            .map(|everyone| {
                everyone
                    .into_iter()
                    .filter(|someone| {
                        someone
                            .name
                            .to_lowercase()
                            .split_whitespace()
                            .any(|word| word.starts_with(&typed))
                    })
                    .take(OFFERED_AT_ONCE)
                    .collect()
            })
            .unwrap_or_default()
    }
}
