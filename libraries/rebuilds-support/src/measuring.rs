use time::OffsetDateTime;

use crate::Run;

/// How many entries a list's rebuild has rebuilt, and about how many there are in all.
pub const REBUILD_DONE: &str = "weaveling_rebuild_done";
pub const REBUILD_ABOUT: &str = "weaveling_rebuild_about";

/// Whether a list is being rebuilt, or waits for its owner to tell everything again: 1, or else 0.
pub const REBUILD_RUNNING: &str = "weaveling_rebuild_running";

/// The last moment a list was seen fine: when its rebuild last moved on, or, when no rebuild runs,
/// when the chore last looked at it.
/// The newest of all instances is the one that counts, as another instance may have looked at it last.
pub const REBUILD_FINE: &str = "weaveling_rebuild_fine_timestamp_seconds";

/// Sets the measures of a list from its run, as the chore saw it at `now`.
pub(crate) fn measure(run: &Run, now: OffsetDateTime) {
    let rebuild = &run.rebuild;
    let labels = [
        ("feature", rebuild.feature.clone()),
        ("list", rebuild.list.clone()),
    ];
    let fine = if rebuild.is_running() {
        rebuild.moved_at.unwrap_or(now)
    } else {
        now
    };

    metrics::gauge!(REBUILD_DONE, &labels).set(rebuild.done as f64);
    metrics::gauge!(REBUILD_ABOUT, &labels).set(rebuild.about as f64);
    metrics::gauge!(REBUILD_RUNNING, &labels).set(u8::from(rebuild.is_running()));
    metrics::gauge!(REBUILD_FINE, &labels).set(fine.unix_timestamp() as f64);
}
