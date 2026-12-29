use accounts_support::{KeepsAccountNames, KnownAccounts};
use clock::Clock;
use projects_support::{KeepsProjects, KnownProjects};
use transactions::Transactions;

use crate::error::GuestsError;
use crate::guests::GuestsCore;

/// The names accounts signed up with tell whoever follows a link who shares it.
impl KeepsAccountNames for GuestsCore {
    type Refused = GuestsError;

    fn kept_accounts(&self) -> &dyn KnownAccounts {
        &*self.accounts.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }
}

/// The names projects go by tell an account what was shared with it by the name of the work.
impl KeepsProjects for GuestsCore {
    type Refused = GuestsError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects.kept
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}
