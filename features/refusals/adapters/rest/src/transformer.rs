use clock::text;
use refusals_contract::{RefusalDTO, RefusalsFoundDTO, RefusalsSummaryDTO, RefusingListenerDTO};
use refusals_core::{Refusal, RefusalsFound, RefusalsSummary};
use time::OffsetDateTime;

pub(crate) fn to_found_dto(found: RefusalsFound, now: OffsetDateTime) -> RefusalsFoundDTO {
    RefusalsFoundDTO {
        refusals: found
            .refusals
            .iter()
            .map(|refusal| crate::transformer::to_dto(refusal, found.is_settled(refusal), now))
            .collect(),
        matching: found.matching,
        too_old: found.too_old,
        settled: found.settled,
        listeners: found
            .listeners
            .into_iter()
            .map(|(listener, refused)| RefusingListenerDTO {
                listener: listener.to_string(),
                refused,
            })
            .collect(),
    }
}

pub(crate) fn to_summary_dto(summary: RefusalsSummary) -> RefusalsSummaryDTO {
    RefusalsSummaryDTO {
        any: summary.any,
        newest_not_acknowledged: summary
            .newest_not_acknowledged
            .map(|refusal| refusal.to_string()),
    }
}

fn to_dto(refusal: &Refusal, rebuilt_since: bool, now: OffsetDateTime) -> RefusalDTO {
    RefusalDTO {
        id: refusal.id.to_string(),
        listener: refusal.listener.to_string(),
        routing: refusal.message.routing.to_string(),
        attempts: refusal.attempts,
        why: refusal.why.clone(),
        occurred_at: text::serialize(refusal.message.occurred_at),
        given_up_at: text::serialize(refusal.given_up_at),
        acknowledged_at: refusal.acknowledged_at.map(text::serialize),
        may_be_tried_again: refusal.may_be_tried_again(now),
        rebuilt_since,
    }
}
