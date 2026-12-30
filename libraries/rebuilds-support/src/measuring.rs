use time::OffsetDateTime;

use crate::{Run, Standing};

/// How many entries a list's rebuild has rebuilt, and about how many there are in all.
pub const REBUILD_DONE: &str = "weaveling_rebuild_done";
pub const REBUILD_ABOUT: &str = "weaveling_rebuild_about";

/// Whether a list is being walked: 1, or else 0.
pub const REBUILD_RUNNING: &str = "weaveling_rebuild_running";

/// Whether a copy waits for its owner to tell everything again: 1, or else 0.
pub const REBUILD_WAITING: &str = "weaveling_rebuild_waiting";

/// The last moment a list was seen fine: when its walk last moved on, or, when no walk runs,
/// when the chore last looked at it. A copy waiting for its owner counts as fine, as the owner's walk is measured.
/// The newest of all instances is the one that counts, as another instance may have looked at it last.
pub const REBUILD_FINE: &str = "weaveling_rebuild_fine_timestamp_seconds";

/// Sets the measures of a list from its run, as the chore saw it at `now`.
pub(crate) fn measure(run: &Run, now: OffsetDateTime) {
    let rebuild = &run.rebuild;
    let labels = [
        ("feature", rebuild.feature.clone()),
        ("list", rebuild.list.clone()),
    ];
    let running = rebuild.standing == Standing::Running;
    let waiting = matches!(rebuild.standing, Standing::Waiting { .. });
    let fine = if running {
        rebuild.moved_at.unwrap_or(now)
    } else {
        now
    };

    metrics::gauge!(REBUILD_DONE, &labels).set(rebuild.done as f64);
    metrics::gauge!(REBUILD_ABOUT, &labels).set(rebuild.about as f64);
    metrics::gauge!(REBUILD_RUNNING, &labels).set(u8::from(running));
    metrics::gauge!(REBUILD_WAITING, &labels).set(u8::from(waiting));
    metrics::gauge!(REBUILD_FINE, &labels).set(fine.unix_timestamp() as f64);
}
