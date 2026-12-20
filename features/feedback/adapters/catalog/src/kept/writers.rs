use eventsourcing::{AccountId, Agent, GuestId};
use feedback_core::CatalogError;

use crate::kept::NoLongerReadable;

/// Whoever wrote a piece, as one column keeps them: `account:<id>`, `guest:<id>`, `local` or `system`.
pub(crate) fn to_column(agent: &Agent) -> String {
    match agent {
        Agent::Account(account) => format!("account:{account}"),
        Agent::Guest(guest) => format!("guest:{guest}"),
        Agent::Local => "local".to_owned(),
        Agent::System => "system".to_owned(),
    }
}

/// Whoever wrote a piece, read back from its column.
pub(crate) fn read(text: &str) -> Result<Agent, CatalogError> {
    match text {
        "local" => Ok(Agent::Local),
        "system" => Ok(Agent::System),
        _ => match text.split_once(':') {
            Some(("account", account)) => Ok(Agent::Account(AccountId::from(account))),
            Some(("guest", guest)) => Ok(Agent::Guest(GuestId::from(guest))),
            _ => Err(CatalogError::backend(NoLongerReadable("a writer"))),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(read(&to_column(&agent)).ok(), Some(agent));
        }
    }
}
