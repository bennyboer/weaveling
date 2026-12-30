use refusals_contract::{
    RefusalDTO, RefusalsFilterDTO, RefusalsFoundDTO, RefusalsSummaryDTO, RefusingListenerDTO,
};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::refusals::model::{
    Refusal, RefusalsFilter, RefusalsFound, RefusalsSummary, RefusingListener, Shown,
};
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const REFUSALS: &str = "/api/refusals";
const SUBJECT: &str = "refusal";

pub async fn summary() -> Result<RefusalsSummary, ApiError> {
    let summary: RefusalsSummaryDTO = http::got(&format!("{REFUSALS}/summary"), SUBJECT).await?;

    Ok(crate::refusals::service::to_refusals_summary(summary))
}

pub async fn found(filter: &RefusalsFilter, at_most: usize) -> Result<RefusalsFound, ApiError> {
    let found: RefusalsFoundDTO =
        http::got(&crate::refusals::service::asked(filter, at_most), SUBJECT).await?;

    crate::refusals::service::to_refusals_found(found)
}

pub async fn retry_all(filter: &RefusalsFilter) -> Result<(), ApiError> {
    let filter = crate::refusals::service::to_filter_dto(filter);
    let response = http::sent_with(Request::post(&format!("{REFUSALS}/retry")), &filter).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

pub async fn retry(refusal: &str) -> Result<(), ApiError> {
    act_on(refusal, "retry").await
}

pub async fn acknowledge(refusal: &str) -> Result<(), ApiError> {
    act_on(refusal, "acknowledge").await
}

/// Lets go of a refusal that is no longer needed, as its list was rebuilt since.
pub async fn let_go(refusal: &str) -> Result<(), ApiError> {
    act_on(refusal, "let-go").await
}

/// Lets go of every refusal the filter matches that is no longer needed.
pub async fn let_go_settled(filter: &RefusalsFilter) -> Result<(), ApiError> {
    let filter = crate::refusals::service::to_filter_dto(filter);
    let response = http::sent_with(Request::post(&format!("{REFUSALS}/let-go")), &filter).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

async fn act_on(refusal: &str, deed: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{REFUSALS}/{refusal}/{deed}"))).await?;
    http::checked(response, SUBJECT).await?;

    Ok(())
}

fn to_filter_dto(filter: &RefusalsFilter) -> RefusalsFilterDTO {
    RefusalsFilterDTO {
        listener: filter.listener.clone(),
        acknowledged_too: filter.shown == Shown::All,
    }
}

fn asked(filter: &RefusalsFilter, at_most: usize) -> String {
    let listener = filter
        .listener
        .as_ref()
        .map(|listener| format!("&listener={listener}"))
        .unwrap_or_default();
    let acknowledged_too = filter.shown == Shown::All;

    format!("{REFUSALS}?at_most={at_most}&acknowledged_too={acknowledged_too}{listener}")
}

fn to_refusals_found(dto: RefusalsFoundDTO) -> Result<RefusalsFound, ApiError> {
    Ok(RefusalsFound {
        refusals: dto
            .refusals
            .into_iter()
            .map(to_refusal)
            .collect::<Result<_, _>>()?,
        matching: dto.matching.max(0) as usize,
        too_old: dto.too_old.max(0) as usize,
        settled: dto.settled.max(0) as usize,
        listeners: dto
            .listeners
            .into_iter()
            .map(to_refusing_listener)
            .collect(),
    })
}

fn to_refusals_summary(dto: RefusalsSummaryDTO) -> RefusalsSummary {
    RefusalsSummary {
        any: dto.any,
        newest_not_acknowledged: dto.newest_not_acknowledged,
    }
}

fn to_refusing_listener(dto: RefusingListenerDTO) -> RefusingListener {
    RefusingListener {
        listener: dto.listener,
        refused: dto.refused.max(0) as usize,
    }
}

fn to_refusal(dto: RefusalDTO) -> Result<Refusal, ApiError> {
    Ok(Refusal {
        id: dto.id,
        listener: dto.listener,
        routing: dto.routing,
        attempts: dto.attempts,
        why: dto.why,
        given_up_at: OffsetDateTime::parse(&dto.given_up_at, &Rfc3339)
            .map_err(|_| ApiError::Unexpected)?,
        acknowledged: dto.acknowledged_at.is_some(),
        may_be_tried_again: dto.may_be_tried_again,
        rebuilt_since: dto.rebuilt_since,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusals_are_asked_for_by_the_filter_and_how_many_are_shown() {
        // given: the refusals of one listener, the acknowledged too
        let filter = RefusalsFilter {
            listener: Some("catalogue-idea".to_owned()),
            shown: Shown::All,
        };

        // when: forty are asked for
        let asked = asked(&filter, 40);

        // then: the address says so
        assert_eq!(
            asked,
            "/api/refusals?at_most=40&acknowledged_too=true&listener=catalogue-idea"
        );
        // and: without a listener, only those not acknowledged are asked for
        assert_eq!(
            super::asked(&RefusalsFilter::default(), 20),
            "/api/refusals?at_most=20&acknowledged_too=false"
        );
    }
}
