use metrics::Gauge;

pub const LIVE_SOCKETS_OPEN: &str = "weaveling_live_sockets_open";

/// Counts a live socket as open for as long as it is held.
pub struct OpenSocket(Gauge);

impl OpenSocket {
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
    fn a_socket_counts_as_open_until_it_is_let_go() {
        // given: a recorder that counts
        let recorder = PrometheusBuilder::new().build_recorder();
        let counted = recorder.handle();

        metrics::with_local_recorder(&recorder, || {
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
