use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use time::OffsetDateTime;

use crate::{ChoreLeases, ChoreLeasesError, Lease};

/// The chore leases, in memory, for an instance that runs alone.
/// A clone shares the same leases.
#[derive(Clone, Debug, Default)]
pub struct InMemoryChoreLeases {
    held: Arc<Mutex<HashMap<String, OffsetDateTime>>>,
}

impl InMemoryChoreLeases {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl ChoreLeases for InMemoryChoreLeases {
    async fn take(
        &self,
        lease: &str,
        now: OffsetDateTime,
        until: OffsetDateTime,
    ) -> Result<Lease, ChoreLeasesError> {
        let mut held = self.held.lock().expect("chore leases lock poisoned");
        match held.get(lease) {
            Some(held_until) if *held_until > now => Ok(Lease::HeldUntil(*held_until)),
            _ => {
                held.insert(lease.to_owned(), until);
                Ok(Lease::Taken)
            }
        }
    }

    async fn hand_back(&self, lease: &str) -> Result<bool, ChoreLeasesError> {
        Ok(self
            .held
            .lock()
            .expect("chore leases lock poisoned")
            .remove(lease)
            .is_some())
    }
}

#[cfg(test)]
mod tests {
    use async_trait::async_trait;

    use super::*;
    use crate::suite::Workbench;

    struct InMemory(InMemoryChoreLeases);

    #[async_trait]
    impl Workbench for InMemory {
        type Leases = InMemoryChoreLeases;

        async fn setup() -> Self {
            Self(InMemoryChoreLeases::new())
        }

        fn leases(&self) -> &Self::Leases {
            &self.0
        }

        async fn cleanup(self) {}
    }

    crate::conformance_tests!(InMemory);
}
