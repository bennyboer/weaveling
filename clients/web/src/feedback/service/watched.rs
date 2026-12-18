use std::collections::HashSet;

use feedback_contract::{AskedDTO, COUNTED_AT_ONCE, SubjectDTO, WatchingDTO};
use gloo_net::http::Request;

use crate::feedback::service::{FEEDBACK, SUBJECT};
use crate::http;
use crate::http::ApiError;
use crate::readings::reading_copies::ReadingCopyId;

/// Whether you watch the reading copy, so you are told of feedback given on it.
pub async fn watching(copy: &ReadingCopyId) -> Result<bool, ApiError> {
    let response = http::sent(Request::get(
        &crate::feedback::service::watched::watching_at(copy),
    ))
    .await?;
    let told: WatchingDTO = http::parsed(response, SUBJECT).await?;

    Ok(told.watching)
}

/// Starts watching the reading copy, or stops.
pub async fn watch(copy: &ReadingCopyId, watching: bool) -> Result<(), ApiError> {
    let at = crate::feedback::service::watched::watching_at(copy);
    let response = http::sent(if watching {
        Request::put(&at)
    } else {
        Request::delete(&at)
    })
    .await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// The reading copies you watch, among those asked.
pub async fn watched_among(copies: &[ReadingCopyId]) -> Result<HashSet<ReadingCopyId>, ApiError> {
    let mut watched = HashSet::new();
    for batch in copies.chunks(COUNTED_AT_ONCE) {
        let asked = AskedDTO {
            subjects: batch
                .iter()
                .map(|copy| SubjectDTO::ReadingCopy(copy.to_string()))
                .collect(),
            ..AskedDTO::default()
        };
        let response = http::sent(Request::get(&format!(
            "{FEEDBACK}/watched?{}",
            asked.to_query()
        )))
        .await?;
        let told: Vec<String> = http::parsed(response, SUBJECT).await?;
        watched.extend(
            SubjectDTO::listed(&told.join(","))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|subject| match subject {
                    SubjectDTO::ReadingCopy(copy) => Some(ReadingCopyId::from(copy)),
                    SubjectDTO::Feedback(_) => None,
                }),
        );
    }

    Ok(watched)
}

fn watching_at(copy: &ReadingCopyId) -> String {
    let on = SubjectDTO::ReadingCopy(copy.to_string());

    format!("{FEEDBACK}/watching?subject={on}")
}
