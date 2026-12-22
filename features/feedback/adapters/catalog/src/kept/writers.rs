use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::{CatalogError, WithTheirComments};

use crate::kept::NoLongerReadable;

/// Whoever wrote a piece, as two columns keep them: their kind, `account`, `guest`, `local` or `system`, and their id.
/// Local and the system have no id, so theirs is empty, and the two columns still key a row.
pub(crate) fn to_columns(agent: &Agent) -> (&'static str, String) {
    match agent {
        Agent::Account(account) => ("account", account.to_string()),
        Agent::Guest(guest) => ("guest", guest.to_string()),
        Agent::Local => ("local", String::new()),
        Agent::System => ("system", String::new()),
    }
}

/// Whoever wrote a piece, read back from its two columns.
pub(crate) fn read(kind: &str, id: &str) -> Result<Agent, CatalogError> {
    match (kind, id) {
        ("account", account) if !account.is_empty() => Ok(Agent::Account(AccountId::from(account))),
        ("guest", guest) if !guest.is_empty() => Ok(Agent::Guest(GuestId::from(guest))),
        ("local", "") => Ok(Agent::Local),
        ("system", "") => Ok(Agent::System),
        _ => Err(CatalogError::backend(NoLongerReadable("a writer"))),
    }
}

/// What a writer who is gone asked of what they submitted, as its column keeps it.
pub(crate) fn to_with_their_comments_column(
    with_their_comments: WithTheirComments,
) -> &'static str {
    match with_their_comments {
        WithTheirComments::Erase => "erase",
        WithTheirComments::Keep => "keep",
    }
}

/// What a writer who is gone asked of what they submitted, read back from its column.
pub(crate) fn read_with_their_comments(text: &str) -> Result<WithTheirComments, CatalogError> {
    match text {
        "erase" => Ok(WithTheirComments::Erase),
        "keep" => Ok(WithTheirComments::Keep),
        _ => Err(CatalogError::backend(NoLongerReadable(
            "what a writer asked of their comments",
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_writer_asked_of_their_comments_reads_back_as_kept() {
        // given: everything a writer who is gone may ask
        for with_their_comments in [WithTheirComments::Erase, WithTheirComments::Keep] {
            // then: it reads back as it was kept
            assert_eq!(
                read_with_their_comments(to_with_their_comments_column(with_their_comments)).ok(),
                Some(with_their_comments)
            );
        }
    }

    #[test]
    fn whoever_wrote_a_piece_reads_back_as_kept_whatever_kind_of_agent() {
        // given: every kind of agent
        for agent in [
            Agent::Local,
            Agent::System,
            Agent::Account(AccountId::from("account_ada")),
            Agent::Guest(GuestId::from("guest_priya")),
        ] {
            // then: it reads back as it was kept
            let (kind, id) = to_columns(&agent);
            assert_eq!(read(kind, &id).ok(), Some(agent));
        }
    }

    #[test]
    fn a_writer_whose_kind_and_id_do_not_fit_together_no_longer_reads_back() {
        // given: an account without an id, and the system with one
        for (kind, id) in [("account", ""), ("system", "account_ada")] {
            // then: neither reads back as a writer
            assert!(read(kind, id).is_err());
        }
    }
}
