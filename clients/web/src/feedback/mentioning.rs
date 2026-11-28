use leptos::prelude::*;

use crate::members::service as members;
use crate::projects::model::ProjectId;

/// How many people are offered at once when an "@" is typed.
const OFFERED_AT_ONCE: usize = 6;

/// Someone a comment may mention, by their account and the name they go by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Someone {
    pub account: String,
    pub name: String,
}

/// Whom a comment written here may mention: the project's members who have a name.
#[derive(Clone, Copy)]
pub struct Mentionable(LocalResource<Vec<Someone>>);

impl Mentionable {
    /// Offers the project's members to whatever comment is written here.
    pub fn provided_for(project: &ProjectId) {
        let project = project.to_string();
        provide_context(Self(LocalResource::new(move || {
            let project = project.clone();

            async move {
                members::members_of(&project)
                    .await
                    .map(|members| {
                        members
                            .people
                            .into_iter()
                            .filter_map(|member| {
                                member.name.map(|name| Someone {
                                    account: member.account,
                                    name,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default()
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
