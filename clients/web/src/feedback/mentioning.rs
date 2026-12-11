use leptos::prelude::*;

use crate::feedback::model::Who;
use crate::feedback::service as feedback;
use crate::members::service as members;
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
/// and in a reading copy whoever its feedback may mention besides.
#[derive(Clone, Copy)]
pub struct Mentionable(LocalResource<Vec<Someone>>);

impl Mentionable {
    /// Offers whoever the feedback may mention to whatever comment is written here.
    pub fn provided_for(project: &ProjectId, copy: Option<&ReadingCopyId>) {
        let project = project.clone();
        let copy = copy.cloned();
        provide_context(Self(LocalResource::new(move || {
            let (project, copy) = (project.clone(), copy.clone());

            async move {
                // TODO G9d
                let mut offered =
                    crate::feedback::mentioning::members_named(&project.to_string()).await;
                offered.extend(
                    feedback::mentionable_in(&project, copy.as_ref())
                        .await
                        .unwrap_or_default(),
                );

                offered
            }
        })));
    }

    /// Those with a word of their name beginning as typed, a few at most.
    pub fn matching(self, typed: &str) -> Vec<Someone> {
        let typed = typed.to_lowercase();

        self.0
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

/// The project's members who have a name, none where they cannot be told.
async fn members_named(project: &str) -> Vec<Someone> {
    members::members_of(project)
        .await
        .map(|members| {
            members
                .people
                .into_iter()
                .filter_map(|member| {
                    member.name.map(|name| Someone {
                        who: Who::Account(member.account),
                        name,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}
