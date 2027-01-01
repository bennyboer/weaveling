use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use comments_contract::{GivenCommentChangeDTO, SubjectDTO};
use leptos::prelude::*;
use live_contract::FrameDTO;

use crate::comments::model::{Comment, CommentId};
use crate::shared::networking::live::Subscription;

/// How long after a change is heard what was heard is handed on:
/// changes heard close together, as when many drafts are submitted at once, are taken in together,
/// and a piece you marked done yourself has finished moving to where it now belongs before it is shown afresh.
const SETTLING: Duration = Duration::from_millis(1200);

/// What was heard of the comments given in the project followed, gathered while it settled.
#[derive(Clone, Debug, Default)]
pub struct Heard {
    /// The pieces given that changed, each with what it is given on, named as `subjects=` names it.
    pub changed: HashMap<CommentId, String>,
    /// The pieces given that went, each with what it was given on.
    pub gone: HashMap<CommentId, String>,
    /// Whether changes may have been missed, as the following was taken up again after a break,
    /// so what is shown is asked for anew.
    pub missed: bool,
}

impl Heard {
    /// The pieces that changed on one subject.
    pub fn changed_on(&self, subject: &str) -> Vec<CommentId> {
        on(&self.changed, |on| on == subject)
    }

    /// The pieces that went from one subject.
    pub fn gone_on(&self, subject: &str) -> Vec<CommentId> {
        on(&self.gone, |on| on == subject)
    }

    /// The pieces given on the work that changed, its comments, leaving out the replies to them.
    pub fn changed_on_the_work(&self) -> Vec<CommentId> {
        on(&self.changed, on_the_work)
    }

    /// Whether a piece went.
    pub fn is_gone(&self, piece: &CommentId) -> bool {
        self.gone.contains_key(piece)
    }

    /// Whether anything given on the work changed or went, or may have been missed: replies alone do not.
    pub fn touches_the_work(&self) -> bool {
        self.missed
            || self.changed.values().any(|on| on_the_work(on))
            || self.gone.values().any(|on| on_the_work(on))
    }

    fn hear(&mut self, frame: FrameDTO) {
        let Some(piece) = frame.of.map(CommentId::from) else {
            return;
        };
        match serde_json::from_value::<GivenCommentChangeDTO>(frame.event) {
            Ok(GivenCommentChangeDTO::Changed { subject }) => {
                self.changed.insert(piece, subject);
            }
            Ok(GivenCommentChangeDTO::Gone { subject }) => {
                self.changed.remove(&piece);
                self.gone.insert(piece, subject);
            }
            Err(_) => {}
        }
    }
}

/// The pieces held whose subject is as asked.
fn on(held: &HashMap<CommentId, String>, asked: impl Fn(&str) -> bool) -> Vec<CommentId> {
    held.iter()
        .filter(|(_, on)| asked(on))
        .map(|(piece, _)| piece.clone())
        .collect()
}

/// Whether a subject is something of the work, not a comment whose replies are given on it.
fn on_the_work(subject: &str) -> bool {
    !matches!(
        SubjectDTO::listed(subject).as_deref(),
        Ok([SubjectDTO::Comment(_)])
    )
}

/// The comments given in the project open now, followed live.
/// What is heard is gathered while it settles, then handed on together to whatever shows comments,
/// which takes in the pieces changed and lets go of those gone.
#[derive(Clone, Copy)]
pub struct FollowedComments {
    project: StoredValue<Option<String>>,
    gathered: StoredValue<Heard>,
    heard: RwSignal<Heard>,
    /// Moves on with what is heard where it touches the work, so what counts it asks again only then.
    work_changed: RwSignal<u64>,
    settling: StoredValue<Option<TimeoutHandle>, LocalStorage>,
    following: StoredValue<Option<Subscription>, LocalStorage>,
}

impl FollowedComments {
    pub fn none() -> Self {
        Self {
            project: StoredValue::new(None),
            gathered: StoredValue::new(Heard::default()),
            heard: RwSignal::new(Heard::default()),
            work_changed: RwSignal::new(0),
            settling: StoredValue::new_local(None),
            following: StoredValue::new_local(None),
        }
    }

    /// Follows the comments given in a project, unless it is followed already; the project followed before is let go.
    pub fn follow(self, project: &str) {
        if self
            .project
            .with_value(|followed| followed.as_deref() == Some(project))
        {
            return;
        }
        self.project.set_value(Some(project.to_owned()));
        self.following.set_value(None);
        self.gathered.set_value(Heard::default());
        let opened_before = Rc::new(Cell::new(false));
        self.following.set_value(Some(Subscription::start(
            "comments",
            &[("project", project)],
            move |frame| self.gathering(|heard| heard.hear(frame)),
            move || {
                if opened_before.get() {
                    self.gathering(|heard| heard.missed = true);
                }
                opened_before.set(true);
            },
        )));
    }

    /// What was heard last, tracked, for whatever takes it in.
    pub fn heard(self) -> Heard {
        self.heard.get()
    }

    /// Tracks what is heard where it touches the work, for what counts the work's comments.
    pub fn track_the_work(self) {
        self.work_changed.track();
    }

    fn gathering(self, told: impl FnOnce(&mut Heard)) {
        self.gathered.update_value(told);
        if self.settling.with_value(Option::is_some) {
            return;
        }
        let settled = move || {
            _ = self.settling.try_set_value(None);
            if let Some(heard) = self.gathered.try_update_value(std::mem::take) {
                if heard.touches_the_work() {
                    _ = self.work_changed.try_update(|changed| *changed += 1);
                }
                _ = self.heard.try_set(heard);
            }
        };
        self.settling.set_value(set_timeout(settled, SETTLING).ok());
    }
}

/// Takes the pieces asked for again into what is held: each found replaces the one held,
/// or is added where `adding` lets it; one asked for and not found any more is let go of.
pub fn taken_in(held: &mut Vec<Comment>, asked: &[CommentId], found: Vec<Comment>, adding: bool) {
    held.retain(|piece| !asked.contains(&piece.id) || found.iter().any(|one| one.id == piece.id));
    for piece in found {
        match held.iter_mut().find(|one| one.id == piece.id) {
            Some(one) => *one = piece,
            None => {
                if adding {
                    held.push(piece);
                }
            }
        }
    }
}
