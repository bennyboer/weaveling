use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use eventsourcing::Agent;
use metrics::Gauge;

pub const LIVE_SOCKETS_OPEN: &str = "weaveling_live_sockets_open";

/// How many live sockets one account or guest may hold open on one instance at once.
/// Each tab holds one, so this is far more than anyone works with.
pub const MOST_SOCKETS_EACH: usize = 20;

/// How many live sockets each account and guest holds open on this instance.
#[derive(Clone, Default)]
pub(crate) struct SocketsHeld(Arc<Mutex<HashMap<Agent, usize>>>);

impl SocketsHeld {
    /// Holds another socket for the agent, or nothing when it holds as many as it may already.
    /// The instance itself and a local agent hold as many as they like.
    pub(crate) fn another_for(&self, agent: &Agent) -> Option<HeldSocket> {
        if !matches!(agent, Agent::Account(_) | Agent::Guest(_)) {
            return Some(HeldSocket(None));
        }
        let mut held = self.0.lock().expect("the sockets held are not poisoned");
        let count = held.entry(agent.clone()).or_default();
        if *count >= MOST_SOCKETS_EACH {
            return None;
        }
        *count += 1;

        Some(HeldSocket(Some((self.clone(), agent.clone()))))
    }

    fn let_go(&self, agent: &Agent) {
        let mut held = self.0.lock().expect("the sockets held are not poisoned");
        if let Some(count) = held.get_mut(agent) {
            *count -= 1;
            if *count == 0 {
                held.remove(agent);
            }
        }
    }
}

/// A socket held for an agent, until it is let go.
pub(crate) struct HeldSocket(Option<(SocketsHeld, Agent)>);

impl Drop for HeldSocket {
    fn drop(&mut self) {
        if let Some((held, agent)) = &self.0 {
            held.let_go(agent);
        }
    }
}

/// Counts a live socket as open for as long as it is held.
pub struct OpenSocket(Gauge);

impl OpenSocket {
    /// Shows that no socket is open yet, so the count is there before the first socket opens.
    pub fn none_yet() {
        metrics::gauge!(LIVE_SOCKETS_OPEN).increment(0.0);
    }

    pub fn counted() -> Self {
        let open = metrics::gauge!(LIVE_SOCKETS_OPEN);
        open.increment(1.0);

        Self(open)
    }
}

impl Drop for OpenSocket {
    fn drop(&mut self) {
        self.0.decrement(1.0);
    }
}

#[cfg(test)]
mod tests {
    use metrics_exporter_prometheus::PrometheusBuilder;

    use super::*;

    #[test]
    fn an_account_holds_at_most_so_many_sockets_until_it_lets_one_go() {
        // given: an account holding as many sockets as it may
        let held = SocketsHeld::default();
        let ada = Agent::Account(eventsourcing::AccountId::from("account_ada"));
        let mut sockets: Vec<HeldSocket> = (0..MOST_SOCKETS_EACH)
            .map(|_| held.another_for(&ada).expect("there is room"))
            .collect();

        // expect: it is held no other
        assert!(held.another_for(&ada).is_none());
        // and: another account and the local agent are
        let bea = Agent::Account(eventsourcing::AccountId::from("account_bea"));
        assert!(held.another_for(&bea).is_some());
        assert!(held.another_for(&Agent::Local).is_some());

        // when: it lets one go
        sockets.pop();

        // then: it is held another
        assert!(held.another_for(&ada).is_some());
    }

    #[test]
    fn a_socket_counts_as_open_until_it_is_let_go() {
        // given: a recorder that counts
        let recorder = PrometheusBuilder::new().build_recorder();
        let counted = recorder.handle();

        metrics::with_local_recorder(&recorder, || {
            // when: no socket is open yet
            OpenSocket::none_yet();

            // then: none is counted as open
            let rendered = counted.render();
            assert!(
                rendered.contains("weaveling_live_sockets_open 0"),
                "{rendered}"
            );

            // when: two sockets open and one closes
            let first = OpenSocket::counted();
            let second = OpenSocket::counted();
            drop(first);

            // then: one is counted as open
            let rendered = counted.render();
            assert!(
                rendered.contains("weaveling_live_sockets_open 1"),
                "{rendered}"
            );
            drop(second);
        });

        // and: none once the other closes too
        let rendered = counted.render();
        assert!(
            rendered.contains("weaveling_live_sockets_open 0"),
            "{rendered}"
        );
    }
}
