use std::collections::HashMap;
use std::hash::Hash;
use std::iter;

use crate::{PlacedSection, Unfit};

/// A section as a node of the tree, with its children in their order.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node<S, T, A> {
    parent: Option<S>,
    title: T,
    children: Vec<S>,
    attachments: Vec<A>,
}

/// The sections of an outline as a tree: `S` names a section, `T` is its title,
/// and `A` is what can be attached to it.
/// Each change is checked against the rules before it is made, and a change that does not fit
/// leaves the tree as it was. The checks can also be asked alone, to decide before changing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree<S: Eq + Hash, T, A> {
    nodes: HashMap<S, Node<S, T, A>>,
    top: Vec<S>,
}

impl<S, T, A> Default for Tree<S, T, A>
where
    S: Clone + Eq + Hash,
    T: Clone,
    A: Clone + PartialEq,
{
    fn default() -> Self {
        Self::new()
    }
}

impl<S, T, A> Tree<S, T, A>
where
    S: Clone + Eq + Hash,
    T: Clone,
    A: Clone + PartialEq,
{
    /// An empty tree, since a book has no section it must have.
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            top: Vec::new(),
        }
    }

    /// The tree of sections placed as given, in reading order.
    /// A section whose parent is not among them is kept out of the reading order.
    pub fn of(placed: impl IntoIterator<Item = PlacedSection<S, T, A>>) -> Self {
        let placed: Vec<_> = placed.into_iter().collect();
        let mut tree = Self::new();
        for each in &placed {
            tree.nodes.insert(
                each.section.clone(),
                Node {
                    parent: each.parent.clone(),
                    title: each.title.clone(),
                    children: Vec::new(),
                    attachments: each.attachments.clone(),
                },
            );
        }
        for each in placed {
            if let Some(siblings) = tree.siblings_mut(each.parent.as_ref()) {
                siblings.push(each.section);
            }
        }

        tree
    }

    /// The sections in reading order, each parent before its children.
    pub fn placed(&self) -> Vec<PlacedSection<S, T, A>> {
        self.reading_order()
            .into_iter()
            .filter_map(|(_, section)| self.placement_of(section))
            .collect()
    }

    /// Each section with how deep it is nested, in reading order, each parent before its children.
    pub fn reading_order(&self) -> Vec<(usize, &S)> {
        let mut read = Vec::with_capacity(self.nodes.len());
        for section in &self.top {
            self.read(section, 0, &mut read);
        }

        read
    }

    /// The section and every section inside it, however deep, in reading order.
    /// Nothing lies within a section that is not there.
    pub fn within(&self, section: &S) -> Vec<&S> {
        let mut read = Vec::new();
        if let Some((held, _)) = self.nodes.get_key_value(section) {
            self.read(held, 0, &mut read);
        }

        read.into_iter().map(|(_, section)| section).collect()
    }

    /// How many sections a section lies inside; none for a section that is not there.
    pub fn depth_of(&self, section: &S) -> Option<usize> {
        self.assert_holds(section).ok()?;

        Some(iter::successors(self.parent_of(section), |here| self.parent_of(here)).count())
    }

    /// A section as it stands, the same as among all the sections placed.
    pub fn placement_of(&self, section: &S) -> Option<PlacedSection<S, T, A>> {
        let node = self.nodes.get(section)?;

        Some(PlacedSection {
            section: section.clone(),
            parent: node.parent.clone(),
            title: node.title.clone(),
            attachments: node.attachments.clone(),
        })
    }

    pub fn holds(&self, section: &S) -> bool {
        self.nodes.contains_key(section)
    }

    pub fn title_of(&self, section: &S) -> Option<&T> {
        self.nodes.get(section).map(|node| &node.title)
    }

    pub fn parent_of(&self, section: &S) -> Option<&S> {
        self.nodes
            .get(section)
            .and_then(|node| node.parent.as_ref())
    }

    /// The sections directly under a section, or at the top where none is named, in their order.
    pub fn under(&self, parent: Option<&S>) -> &[S] {
        match parent {
            None => &self.top,
            Some(parent) => self.children_of(parent),
        }
    }

    /// The sections under the same parent as a section, itself among them, in their order.
    /// A section that is not there has none.
    pub fn siblings_of(&self, section: &S) -> &[S] {
        match self.holds(section) {
            true => self.under(self.parent_of(section)),
            false => &[],
        }
    }

    /// The sections at the top, in their order.
    pub fn top(&self) -> &[S] {
        &self.top
    }

    pub fn children_of(&self, section: &S) -> &[S] {
        self.nodes
            .get(section)
            .map(|node| node.children.as_slice())
            .unwrap_or_default()
    }

    pub fn attachments_in(&self, section: &S) -> &[A] {
        self.nodes
            .get(section)
            .map(|node| node.attachments.as_slice())
            .unwrap_or_default()
    }

    /// The section something is attached to, if it is attached at all.
    pub fn section_holding(&self, attachment: &A) -> Option<&S> {
        self.nodes
            .iter()
            .find(|(_, node)| node.attachments.contains(attachment))
            .map(|(section, _)| section)
    }

    /// Where a section stands among its siblings, counted from nought.
    pub fn rank_of(&self, section: &S) -> Option<usize> {
        self.under(self.parent_of(section))
            .iter()
            .position(|sibling| sibling == section)
    }

    /// Whether a section is the ancestor or the section itself, or lies somewhere inside it.
    pub fn descends_from(&self, section: &S, ancestor: &S) -> bool {
        let mut walking = Some(section);
        while let Some(here) = walking {
            if here == ancestor {
                return true;
            }
            walking = self.parent_of(here);
        }

        false
    }

    pub fn assert_holds(&self, section: &S) -> Result<(), Unfit> {
        match self.holds(section) {
            true => Ok(()),
            false => Err(Unfit::NoSuchSection),
        }
    }

    /// Whether a new section can be added under a section and after a sibling, each if named.
    pub fn assert_addable(
        &self,
        section: &S,
        under: Option<&S>,
        after: Option<&S>,
    ) -> Result<(), Unfit> {
        if self.holds(section) {
            return Err(Unfit::AlreadyThere);
        }

        self.assert_knows_where(under, after)
    }

    /// Whether a section can be moved under a section and after a sibling, each if named.
    pub fn assert_movable(
        &self,
        section: &S,
        under: Option<&S>,
        after: Option<&S>,
    ) -> Result<(), Unfit> {
        self.assert_holds(section)?;
        if under.is_some_and(|under| self.descends_from(under, section)) {
            return Err(Unfit::WouldContainItself);
        }
        self.assert_knows_where(under, after)?;
        if after == Some(section) {
            return Err(Unfit::NoSuchNeighbour);
        }

        Ok(())
    }

    /// Whether something can be attached to a section, after something attached there if named.
    pub fn assert_attachable(
        &self,
        attachment: &A,
        to: &S,
        after: Option<&A>,
    ) -> Result<(), Unfit> {
        self.assert_holds(to)?;
        let Some(after) = after else {
            return Ok(());
        };
        if after == attachment || !self.attachments_in(to).contains(after) {
            return Err(Unfit::NoSuchNeighbour);
        }

        Ok(())
    }

    /// Adds a section under a section and after a sibling, each if named; first among its
    /// siblings when it follows none.
    pub fn add(
        &mut self,
        section: S,
        under: Option<S>,
        after: Option<&S>,
        title: T,
    ) -> Result<(), Unfit> {
        self.assert_addable(&section, under.as_ref(), after)?;
        self.nodes.insert(
            section.clone(),
            Node {
                parent: None,
                title,
                children: Vec::new(),
                attachments: Vec::new(),
            },
        );
        self.put(&section, under, after);

        Ok(())
    }

    pub fn retitle(&mut self, section: &S, title: T) -> Result<(), Unfit> {
        self.nodes
            .get_mut(section)
            .ok_or(Unfit::NoSuchSection)?
            .title = title;

        Ok(())
    }

    /// Moves a section, with everything inside it, under a section and after a sibling.
    pub fn move_to(
        &mut self,
        section: &S,
        under: Option<S>,
        after: Option<&S>,
    ) -> Result<(), Unfit> {
        self.assert_movable(section, under.as_ref(), after)?;
        self.put(section, under, after);

        Ok(())
    }

    /// Lifts a section out to sit right after its parent, taking the siblings that followed it
    /// along as its children, so the book reads as before. A section at the top stays.
    pub fn promote(&mut self, section: &S) -> Result<(), Unfit> {
        self.assert_holds(section)?;
        let (Some(parent), Some(rank)) = (self.parent_of(section).cloned(), self.rank_of(section))
        else {
            return Ok(());
        };
        let adopted = self.children_of(&parent)[rank + 1..].to_vec();
        let grandparent = self.parent_of(&parent).cloned();
        self.put(section, grandparent, Some(&parent));
        for each in &adopted {
            let last = self.children_of(section).last().cloned();
            self.put(each, Some(section.clone()), last.as_ref());
        }

        Ok(())
    }

    /// Nests a section last inside the sibling before it. The first among its siblings stays.
    pub fn demote(&mut self, section: &S) -> Result<(), Unfit> {
        self.assert_holds(section)?;
        let Some(rank) = self.rank_of(section).filter(|rank| *rank > 0) else {
            return Ok(());
        };
        let elder = self.under(self.parent_of(section))[rank - 1].clone();
        let last = self.children_of(&elder).last().cloned();
        self.put(section, Some(elder), last.as_ref());

        Ok(())
    }

    /// Removes a section and leaves what was inside it in its place, its attachments with it.
    pub fn remove(&mut self, section: &S) -> Result<(), Unfit> {
        self.assert_holds(section)?;
        let rank = self.rank_of(section).unwrap_or_default();
        let parent = self.parent_of(section).cloned();
        self.lift(section);
        let orphans = self
            .nodes
            .remove(section)
            .map(|node| node.children)
            .unwrap_or_default();
        for (at, orphan) in (rank..).zip(orphans) {
            if let Some(node) = self.nodes.get_mut(&orphan) {
                node.parent = parent.clone();
            }
            if let Some(siblings) = self.siblings_mut(parent.as_ref()) {
                siblings.insert(at.min(siblings.len()), orphan);
            }
        }

        Ok(())
    }

    /// Attaches something to a section, after something attached there if named, first if not.
    /// It leaves the section it was attached to before.
    pub fn attach(&mut self, attachment: A, to: &S, after: Option<&A>) -> Result<(), Unfit> {
        self.assert_attachable(&attachment, to, after)?;
        self.let_go(&attachment);
        let node = self.nodes.get_mut(to).ok_or(Unfit::NoSuchSection)?;
        let at = after
            .and_then(|after| {
                node.attachments
                    .iter()
                    .position(|attached| attached == after)
            })
            .map_or(0, |nth| nth + 1);
        node.attachments.insert(at, attachment);

        Ok(())
    }

    pub fn detach(&mut self, attachment: &A) -> Result<(), Unfit> {
        if self.section_holding(attachment).is_none() {
            return Err(Unfit::NotAttached);
        }
        self.let_go(attachment);

        Ok(())
    }

    fn read<'a>(&'a self, section: &'a S, depth: usize, into: &mut Vec<(usize, &'a S)>) {
        into.push((depth, section));
        for child in self.children_of(section) {
            self.read(child, depth + 1, into);
        }
    }

    fn siblings_mut(&mut self, parent: Option<&S>) -> Option<&mut Vec<S>> {
        match parent {
            None => Some(&mut self.top),
            Some(parent) => self.nodes.get_mut(parent).map(|node| &mut node.children),
        }
    }

    fn assert_knows_where(&self, under: Option<&S>, after: Option<&S>) -> Result<(), Unfit> {
        if under.is_some_and(|under| !self.holds(under)) {
            return Err(Unfit::NoSuchSection);
        }
        let Some(after) = after else {
            return Ok(());
        };
        if !self.under(under).contains(after) {
            return Err(Unfit::NoSuchNeighbour);
        }

        Ok(())
    }

    fn lift(&mut self, section: &S) {
        let parent = self.parent_of(section).cloned();
        if let Some(siblings) = self.siblings_mut(parent.as_ref()) {
            siblings.retain(|sibling| sibling != section);
        }
    }

    fn put(&mut self, section: &S, under: Option<S>, after: Option<&S>) {
        self.lift(section);
        if let Some(node) = self.nodes.get_mut(section) {
            node.parent = under.clone();
        }
        if let Some(siblings) = self.siblings_mut(under.as_ref()) {
            let at = after
                .and_then(|after| siblings.iter().position(|sibling| sibling == after))
                .map_or(0, |nth| nth + 1);
            siblings.insert(at, section.clone());
        }
    }

    fn let_go(&mut self, attachment: &A) {
        for node in self.nodes.values_mut() {
            node.attachments.retain(|attached| attached != attachment);
        }
    }
}
