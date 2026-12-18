use std::collections::HashMap;

use outline_contract::{AttachmentDTO, OutlineEventDTO};

use crate::ideas::model::IdeaId;
use crate::outline::model::{Attachment, Outline, Section, SectionId};
use crate::scenes::model::SceneId;

impl Outline {
    /// Takes in an event told of this outline.
    /// Returns the outline a version further, or nothing when the event does not fit it.
    pub fn taken_in(self, event: OutlineEventDTO) -> Option<Self> {
        let mut tree = Tree::of(&self.sections);
        let fitted = match event {
            OutlineEventDTO::SectionAdded {
                section,
                under,
                after,
                title,
            } => tree.add(
                section.into(),
                under.map(Into::into),
                after.map(Into::into),
                title,
            ),
            OutlineEventDTO::SectionRetitled { section, title } => {
                tree.retitle(&section.into(), title)
            }
            OutlineEventDTO::SectionMoved {
                section,
                under,
                after,
            } => tree.moved(section.into(), under.map(Into::into), after.map(Into::into)),
            OutlineEventDTO::SectionPromoted { section } => tree.promote(section.into()),
            OutlineEventDTO::SectionDemoted { section } => tree.demote(section.into()),
            OutlineEventDTO::SectionRemoved { section } => tree.remove(section.into()),
            OutlineEventDTO::Attached {
                attachment,
                to,
                after,
            } => tree.attach(attached(attachment), &to.into(), after.map(attached)),
            OutlineEventDTO::Detached { attachment, .. } => tree.detach(&attached(attachment)),
            OutlineEventDTO::Started { .. } | OutlineEventDTO::Discarded => None,
        };

        fitted.map(|()| Self {
            id: self.id,
            version: self.version + 1,
            sections: tree.walked(),
        })
    }
}

fn attached(dto: AttachmentDTO) -> Attachment {
    match dto {
        AttachmentDTO::Scene { id } => Attachment::Scene(SceneId::from(id)),
        AttachmentDTO::Idea { id } => Attachment::Idea(IdeaId::from(id)),
    }
}

/// A section as the tree holds it, with its children in their order.
struct Held {
    parent: Option<SectionId>,
    title: String,
    children: Vec<SectionId>,
    attachments: Vec<Attachment>,
}

/// The sections of an outline as a tree, to fit an event into.
struct Tree {
    sections: HashMap<SectionId, Held>,
    children: Vec<SectionId>,
}

impl Tree {
    fn of(sections: &[Section]) -> Self {
        let mut tree = Self {
            sections: sections
                .iter()
                .map(|section| {
                    (
                        section.id.clone(),
                        Held {
                            parent: section.parent.clone(),
                            title: section.title.clone(),
                            children: Vec::new(),
                            attachments: section.attachments.clone(),
                        },
                    )
                })
                .collect(),
            children: Vec::new(),
        };
        for section in sections {
            tree.siblings_mut(section.parent.as_ref())
                .push(section.id.clone());
        }

        tree
    }

    fn walked(&self) -> Vec<Section> {
        let mut walked = Vec::with_capacity(self.sections.len());
        for child in &self.children {
            self.walk(child, &mut walked);
        }

        walked
    }

    fn walk(&self, section: &SectionId, into: &mut Vec<Section>) {
        let Some(held) = self.sections.get(section) else {
            return;
        };
        into.push(Section {
            id: section.clone(),
            parent: held.parent.clone(),
            title: held.title.clone(),
            attachments: held.attachments.clone(),
        });
        for child in &held.children {
            self.walk(child, into);
        }
    }

    fn holds(&self, section: &SectionId) -> bool {
        self.sections.contains_key(section)
    }

    fn parent_of(&self, section: &SectionId) -> Option<SectionId> {
        self.sections
            .get(section)
            .and_then(|held| held.parent.clone())
    }

    fn siblings_of(&self, parent: Option<&SectionId>) -> &[SectionId] {
        match parent {
            None => &self.children,
            Some(parent) => self
                .sections
                .get(parent)
                .map(|held| held.children.as_slice())
                .unwrap_or_default(),
        }
    }

    fn siblings_mut(&mut self, parent: Option<&SectionId>) -> &mut Vec<SectionId> {
        match parent {
            Some(parent) => {
                if !self.sections.contains_key(parent) {
                    return &mut self.children;
                }

                &mut self
                    .sections
                    .get_mut(parent)
                    .expect("a section just found is still there")
                    .children
            }
            None => &mut self.children,
        }
    }

    fn rank_of(&self, section: &SectionId) -> Option<usize> {
        self.siblings_of(self.parent_of(section).as_ref())
            .iter()
            .position(|held| held == section)
    }

    fn descends_from(&self, section: &SectionId, ancestor: &SectionId) -> bool {
        let mut walking = Some(section.clone());
        while let Some(here) = walking {
            if &here == ancestor {
                return true;
            }
            walking = self.parent_of(&here);
        }

        false
    }

    fn knows_where(&self, under: Option<&SectionId>, after: Option<&SectionId>) -> bool {
        under.is_none_or(|under| self.holds(under))
            && after.is_none_or(|after| self.siblings_of(under).contains(after))
    }

    fn lift(&mut self, section: &SectionId) {
        let parent = self.parent_of(section);
        self.siblings_mut(parent.as_ref())
            .retain(|held| held != section);
    }

    fn put(&mut self, section: SectionId, under: Option<SectionId>, after: Option<&SectionId>) {
        self.lift(&section);
        if let Some(held) = self.sections.get_mut(&section) {
            held.parent = under.clone();
        }
        let siblings = self.siblings_mut(under.as_ref());
        let at = after
            .and_then(|after| siblings.iter().position(|held| held == after))
            .map_or(0, |nth| nth + 1);
        siblings.insert(at.min(siblings.len()), section);
    }

    fn add(
        &mut self,
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: String,
    ) -> Option<()> {
        if self.holds(&section) || !self.knows_where(under.as_ref(), after.as_ref()) {
            return None;
        }
        self.sections.insert(
            section.clone(),
            Held {
                parent: None,
                title,
                children: Vec::new(),
                attachments: Vec::new(),
            },
        );
        self.put(section, under, after.as_ref());

        Some(())
    }

    fn retitle(&mut self, section: &SectionId, title: String) -> Option<()> {
        self.sections.get_mut(section)?.title = title;

        Some(())
    }

    fn moved(
        &mut self,
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    ) -> Option<()> {
        let fits = self.holds(&section)
            && self.knows_where(under.as_ref(), after.as_ref())
            && under
                .as_ref()
                .is_none_or(|under| !self.descends_from(under, &section))
            && after.as_ref() != Some(&section);
        if !fits {
            return None;
        }
        self.put(section, under, after.as_ref());

        Some(())
    }

    fn promote(&mut self, section: SectionId) -> Option<()> {
        let parent = self.parent_of(&section)?;
        let rank = self.rank_of(&section)?;
        let adopted = self.siblings_of(Some(&parent))[rank + 1..].to_vec();
        let grandparent = self.parent_of(&parent);
        self.put(section.clone(), grandparent, Some(&parent));
        for each in adopted {
            let last = self.siblings_of(Some(&section)).last().cloned();
            self.put(each, Some(section.clone()), last.as_ref());
        }

        Some(())
    }

    fn demote(&mut self, section: SectionId) -> Option<()> {
        let rank = self.rank_of(&section)?;
        let elder = self
            .siblings_of(self.parent_of(&section).as_ref())
            .get(rank.checked_sub(1)?)?
            .clone();
        let last = self.siblings_of(Some(&elder)).last().cloned();
        self.put(section, Some(elder), last.as_ref());

        Some(())
    }

    fn remove(&mut self, section: SectionId) -> Option<()> {
        let rank = self.rank_of(&section)?;
        let parent = self.parent_of(&section);
        self.lift(&section);
        let orphans = self.sections.remove(&section)?.children;
        for (at, orphan) in (rank..).zip(orphans) {
            if let Some(held) = self.sections.get_mut(&orphan) {
                held.parent = parent.clone();
            }
            let siblings = self.siblings_mut(parent.as_ref());
            siblings.insert(at.min(siblings.len()), orphan);
        }

        Some(())
    }

    fn attach(
        &mut self,
        attachment: Attachment,
        to: &SectionId,
        after: Option<Attachment>,
    ) -> Option<()> {
        if !self.holds(to) {
            return None;
        }
        for held in self.sections.values_mut() {
            held.attachments.retain(|held| held != &attachment);
        }
        let held = self.sections.get_mut(to)?;
        let at = after
            .and_then(|after| held.attachments.iter().position(|held| held == &after))
            .map_or(0, |nth| nth + 1);
        held.attachments
            .insert(at.min(held.attachments.len()), attachment);

        Some(())
    }

    fn detach(&mut self, attachment: &Attachment) -> Option<()> {
        let held = self
            .sections
            .values_mut()
            .find(|held| held.attachments.contains(attachment))?;
        held.attachments.retain(|held| held != attachment);

        Some(())
    }
}
