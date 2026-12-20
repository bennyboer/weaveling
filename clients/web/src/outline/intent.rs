use leptos::prelude::*;

use crate::outline::model::{Attachment, Outline, OutlineChange, SectionId};
use crate::outline::service;
use crate::outline::service::{NewAttachment, NewSection, Placement};
use crate::projects::model::ProjectId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::Versioned;

/// A change the outline page intends to make to the outline, held over the outline shown until it is sent.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Intent {
    Add {
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: String,
    },
    Retitle {
        section: SectionId,
        title: String,
    },
    Urge {
        section: SectionId,
        urge: Urge,
    },
    Place {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    },
    Remove {
        section: SectionId,
    },
    Attach {
        attachment: Attachment,
        to: SectionId,
    },
    Detach {
        attachment: Attachment,
    },
}

/// Where a section is urged: earlier or later among its siblings, a level up or a level down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Urge {
    Earlier,
    Later,
    Promote,
    Demote,
}

impl Versioned for Outline {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<Outline> for Intent {
    fn lay_over(&self, open: &mut Outline) {
        match self {
            Self::Retitle { section, title } => {
                _ = open.sections.retitle(section, title.clone());
            }
            Self::Detach { attachment } => {
                _ = open.sections.detach(attachment);
            }
            Self::Add { .. }
            | Self::Urge { .. }
            | Self::Place { .. }
            | Self::Remove { .. }
            | Self::Attach { .. } => {}
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        match (self, earlier) {
            (
                Self::Retitle { section, .. },
                Self::Retitle {
                    section: before, ..
                },
            ) => (section == before).then(|| self.clone()),
            _ => None,
        }
    }
}

impl Intent {
    /// Sends the intent made on an outline, and returns the outline it changed into.
    pub(super) async fn made_on(
        &self,
        on: &Outline,
        project: &ProjectId,
        added: RwSignal<Option<SectionId>>,
    ) -> Result<Outline, ApiError> {
        let Some(told) = self.sent(on, added).await? else {
            return service::open(project).await;
        };

        match on.fits(&told) {
            true => Ok(on.changed_by(told)),
            false => service::open(project).await,
        }
    }

    /// Sends the intent, and tells the change it made; none where the outline is to be read anew.
    async fn sent(
        &self,
        on: &Outline,
        added: RwSignal<Option<SectionId>>,
    ) -> Result<Option<OutlineChange>, ApiError> {
        let version = on.version;
        let told = match self {
            Self::Add {
                under,
                after,
                title,
            } => {
                let (section, told) = service::add(NewSection {
                    outline: &on.id,
                    under: under.clone(),
                    after: after.clone(),
                    title,
                    on: version,
                })
                .await?;
                _ = added.try_set(Some(section));
                told
            }
            Self::Retitle { section, title } => {
                service::retitle(&on.id, section, title, version).await?
            }
            Self::Urge { section, urge } => Self::urged(on, section, *urge).await?,
            Self::Place {
                section,
                under,
                after,
            } => {
                service::place(Placement {
                    outline: &on.id,
                    section,
                    under: under.clone(),
                    after: after.clone(),
                    on: version,
                })
                .await?
            }
            Self::Remove { section } => service::remove(&on.id, section, version).await?,
            Self::Attach { attachment, to } => {
                let behind = on.sections.attachments_in(to).last().cloned();

                service::attach(NewAttachment {
                    outline: &on.id,
                    attachment,
                    to,
                    after: behind,
                    on: version,
                })
                .await?
            }
            Self::Detach { attachment } => {
                service::detach(&on.id, attachment, version).await?;

                return Ok(None);
            }
        };

        Ok(Some(told))
    }

    async fn urged(
        on: &Outline,
        section: &SectionId,
        urge: Urge,
    ) -> Result<OutlineChange, ApiError> {
        match urge {
            Urge::Promote => service::promote(&on.id, section, on.version).await,
            Urge::Demote => service::demote(&on.id, section, on.version).await,
            shifted => {
                service::place(Placement {
                    outline: &on.id,
                    section,
                    under: on.sections.parent_of(section).cloned(),
                    after: on.landing_for(section, shifted == Urge::Later),
                    on: on.version,
                })
                .await
            }
        }
    }
}
