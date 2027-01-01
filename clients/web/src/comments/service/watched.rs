use std::collections::HashSet;

use comments_contract::{AskedDTO, COUNTED_AT_ONCE, SubjectDTO, WatchingDTO};

use crate::comments::service::{COMMENTS, SUBJECT};
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

/// Whether you watch the reading copy, so you are told of comments given on it.
pub async fn watching(copy: &ReadingCopyId) -> Result<bool, ApiError> {
    let told: WatchingDTO = http::got(
        &crate::comments::service::watched::watching_at(copy),
        SUBJECT,
    )
    .await?;

    Ok(told.watching)
}

/// Starts watching the reading copy, or stops.
pub async fn watch(copy: &ReadingCopyId, watching: bool) -> Result<(), ApiError> {
    let at = crate::comments::service::watched::watching_at(copy);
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
        let told: Vec<String> =
            http::got(&format!("{COMMENTS}/watched?{}", asked.to_query()), SUBJECT).await?;
        watched.extend(
            SubjectDTO::listed(&told.join(","))
                .unwrap_or_default()
                .into_iter()
                .filter_map(|subject| match subject {
                    SubjectDTO::ReadingCopy(copy) => Some(ReadingCopyId::from(copy)),
                    SubjectDTO::Comment(_) | SubjectDTO::LiveWork(_) => None,
                }),
        );
    }

    Ok(watched)
}

fn watching_at(copy: &ReadingCopyId) -> String {
    let on = SubjectDTO::ReadingCopy(copy.to_string());

    format!("{COMMENTS}/watching?subject={on}")
}
