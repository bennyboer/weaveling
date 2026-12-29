use std::fmt::{self, Display, Formatter};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountId(String);

/// A guest who joined through an invitation, without an account, as the guests feature names them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuestId(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Agent {
    Local,
    System,
    Account(AccountId),
    Guest(GuestId),
}

/// The one author a test acts as, when it does not matter who acted.
#[cfg(any(test, feature = "testing"))]
pub fn an_author() -> Agent {
    Agent::Account(AccountId::from("author-7"))
}

impl AccountId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for AccountId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for AccountId {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for AccountId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl GuestId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for GuestId {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for GuestId {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for GuestId {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Agent {
    /// The account that acts, when an account does.
    pub fn account(&self) -> Option<&AccountId> {
        match self {
            Self::Account(id) => Some(id),
            Self::Local | Self::System | Self::Guest(_) => None,
        }
    }
}

impl Display for Agent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Local => f.write_str("local"),
            Self::System => f.write_str("system"),
            Self::Account(id) => write!(f, "account {id}"),
            Self::Guest(id) => write!(f, "guest {id}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_agent_carries_who_it_is() {
        // given: an account acting
        let acting = Agent::Account(AccountId::from("author-7"));

        // then: it is that account and no other
        assert_eq!(acting, Agent::Account(AccountId::from("author-7")));
        assert_ne!(acting, Agent::Account(AccountId::from("author-8")));
    }

    #[test]
    fn the_placeless_agents_need_no_id() {
        // expect: the system and the instance itself are agents of their own
        assert_eq!(Agent::System, Agent::System);
        assert_eq!(Agent::Local, Agent::Local);
        assert_ne!(Agent::System, Agent::Local);
    }

    #[test]
    fn an_agent_reads_well_in_an_audit_line() {
        // expect: an agent reads as what acted
        assert_eq!(Agent::Local.to_string(), "local");
        assert_eq!(Agent::System.to_string(), "system");
        assert_eq!(
            Agent::Account(AccountId::from("author-7")).to_string(),
            "account author-7"
        );
        assert_eq!(
            Agent::Guest(GuestId::from("guest_priya")).to_string(),
            "guest guest_priya"
        );
    }
}
