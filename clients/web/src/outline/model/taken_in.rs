use outline_contract::OutlineEventDTO;

use crate::outline::model::Outline;

impl Outline {
    /// Takes in an event told of this outline.
    /// Returns the outline a version further, or nothing when the event does not fit it.
    pub fn taken_in(self, event: OutlineEventDTO) -> Option<Self> {
        let Self {
            id,
            version,
            sections: mut tree,
        } = self;
        let fitted = match event {
            OutlineEventDTO::SectionAdded {
                section,
                under,
                after,
                title,
            } => tree.add(
                section.into(),
                under.map(Into::into),
                after.map(Into::into).as_ref(),
                title,
            ),
            OutlineEventDTO::SectionRetitled { section, title } => {
                tree.retitle(&section.into(), title)
            }
            OutlineEventDTO::SectionMoved {
                section,
                under,
                after,
            } => tree.move_to(
                &section.into(),
                under.map(Into::into),
                after.map(Into::into).as_ref(),
            ),
            OutlineEventDTO::SectionPromoted { section } => tree.promote(&section.into()),
            OutlineEventDTO::SectionDemoted { section } => tree.demote(&section.into()),
            OutlineEventDTO::SectionRemoved { section } => tree.remove(&section.into()),
            OutlineEventDTO::Attached {
                attachment,
                to,
                after,
            } => tree.attach(
                crate::outline::model::to_attachment(attachment),
                &to.into(),
                after.map(crate::outline::model::to_attachment).as_ref(),
            ),
            OutlineEventDTO::Detached { attachment, .. } => {
                tree.detach(&crate::outline::model::to_attachment(attachment))
            }
            OutlineEventDTO::Started { .. } | OutlineEventDTO::Discarded => return None,
        };
        fitted.ok()?;

        Some(Self {
            id,
            version: version + 1,
            sections: tree,
        })
    }
}
