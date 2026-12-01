use crate::agent::{AccountId, Agent, GuestId};

const LOCAL: &str = "local";
const SYSTEM: &str = "system";
const ACCOUNT_PREFIX: &str = "account:";
const GUEST_PREFIX: &str = "guest:";

pub(crate) fn encode(agent: &Agent) -> String {
    match agent {
        Agent::Local => LOCAL.to_owned(),
        Agent::System => SYSTEM.to_owned(),
        Agent::Account(id) => format!("{ACCOUNT_PREFIX}{id}"),
        Agent::Guest(id) => format!("{GUEST_PREFIX}{id}"),
    }
}

pub(crate) fn decode(stored: &str) -> Agent {
    match stored {
        SYSTEM => Agent::System,
        other => {
            if let Some(id) = other.strip_prefix(ACCOUNT_PREFIX) {
                Agent::Account(AccountId::from(id))
            } else if let Some(id) = other.strip_prefix(GUEST_PREFIX) {
                Agent::Guest(GuestId::from(id))
            } else {
                Agent::Local
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(agent: Agent) -> Agent {
        decode(&encode(&agent))
    }

    #[test]
    fn every_kind_of_agent_survives_a_round_trip() {
        // expect: every kind of agent reads back as it was written
        assert_eq!(round_trip(Agent::Local), Agent::Local);
        assert_eq!(round_trip(Agent::System), Agent::System);
        assert_eq!(
            round_trip(Agent::Account(AccountId::from("author-7"))),
            Agent::Account(AccountId::from("author-7"))
        );
        assert_eq!(
            round_trip(Agent::Guest(GuestId::from("guest_priya"))),
            Agent::Guest(GuestId::from("guest_priya"))
        );
    }

    #[test]
    fn an_agent_is_written_as_something_a_person_can_read_in_the_table() {
        // expect: an agent is written as plain text
        assert_eq!(encode(&Agent::Local), "local");
        assert_eq!(encode(&Agent::System), "system");
        assert_eq!(
            encode(&Agent::Account(AccountId::from("author-7"))),
            "account:author-7"
        );
        assert_eq!(
            encode(&Agent::Guest(GuestId::from("guest_priya"))),
            "guest:guest_priya"
        );
    }

    #[test]
    fn an_account_named_like_the_others_is_still_an_account() {
        // expect: an account named like another kind of agent reads back as an account
        assert_eq!(
            round_trip(Agent::Account(AccountId::from("system"))),
            Agent::Account(AccountId::from("system"))
        );
    }

    #[test]
    fn text_from_nowhere_names_nobody() {
        // expect: text naming no agent reads as the instance itself
        assert_eq!(decode("scribbled by hand"), Agent::Local);
    }

    #[test]
    fn what_was_written_as_anonymous_before_accounts_reads_as_local() {
        // expect: what was written as anonymous reads as the instance itself
        assert_eq!(decode("anonymous"), Agent::Local);
    }
}
