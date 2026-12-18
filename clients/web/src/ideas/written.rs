use std::cell::RefCell;
use std::collections::HashMap;

use crate::ideas::model::{Idea, IdeaId};
use crate::projects::model::ProjectId;

thread_local! {
    static WRITTEN: RefCell<HashMap<IdeaId, Idea>> = RefCell::new(HashMap::new());
}

pub fn remember(idea: &Idea) {
    WRITTEN.with_borrow_mut(|written| {
        if written
            .get(&idea.id)
            .is_some_and(|known| known.version >= idea.version)
        {
            return;
        }

        written.insert(idea.id.clone(), idea.clone());
    });
}

pub fn caught_up(project: &ProjectId, mut listed: Vec<Idea>) -> Vec<Idea> {
    WRITTEN.with_borrow_mut(|written| {
        written.retain(|id, mine| {
            if &mine.project != project {
                return true;
            }

            match listed.iter_mut().find(|known| &known.id == id) {
                Some(known) => {
                    if known.version >= mine.version {
                        return false;
                    }

                    *known = mine.clone();
                    true
                }
                None => {
                    listed.push(mine.clone());
                    true
                }
            }
        });
    });
    listed.sort_by(|one, other| other.id.cmp(&one.id));

    listed
}
