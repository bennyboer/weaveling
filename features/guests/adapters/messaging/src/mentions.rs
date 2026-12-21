use std::sync::Arc;

use async_trait::async_trait;
use clock::Clock;
use feedback_contract::{FeedbackEventDTO, MENTIONED, QuoteDTO, QuotedDTO};
use guests_contract::{GuestMentionToldDTO, MENTION_TOLD, MentionQuoteDTO, MentionQuotedDTO};
use guests_core::{GuestId, GuestsCore};
use inbox::KeptHandler;
use messaging::{Failure, Message};
use outbox::{Origin, Outbox};
use transacting::Transaction;

/// How a published event names an account as its agent.
const AN_ACCOUNT: &str = "account";

/// Tells each guest a piece of feedback newly mentions who is to be mailed of it: a one-time token is issued,
/// and `guest-mention.told` is put in the outbox for whoever mails it, in the same transaction.
/// Anyone else is passed over, and told of nothing.
pub struct TellMentionedGuestsListener {
    guests: GuestsCore,
    outbox: Arc<dyn Outbox>,
    clock: Arc<dyn Clock>,
}

impl TellMentionedGuestsListener {
    pub fn new(guests: GuestsCore, outbox: Arc<dyn Outbox>, clock: Arc<dyn Clock>) -> Self {
        Self {
            guests,
            outbox,
            clock,
        }
    }
}

impl TellMentionedGuestsListener {
    /// The quote told with the mention, each guest it mentions named as they joined.
    async fn named(
        &self,
        transaction: &mut Transaction,
        quote: QuoteDTO,
    ) -> Result<MentionQuoteDTO, Failure> {
        let mut said = Vec::with_capacity(quote.said.len());
        for stretch in quote.said {
            said.push(match stretch {
                QuotedDTO::Text(text) => MentionQuotedDTO::Text(text),
                QuotedDTO::Account(account) => MentionQuotedDTO::Account(account),
                QuotedDTO::Guest(guest) => {
                    MentionQuotedDTO::Guest(match guest.parse::<GuestId>() {
                        Ok(guest) => self.guests.name_of_guest(transaction, &guest).await?,
                        Err(_) => None,
                    })
                }
            });
        }

        Ok(MentionQuoteDTO {
            passage: quote.passage,
            said,
        })
    }
}

#[async_trait]
impl KeptHandler for TellMentionedGuestsListener {
    const NAME: &'static str = "guests-tell-mentioned-guests";
    const LISTENS_TO: &'static [&'static str] = &[MENTIONED];
    const WHEN_REFUSED: &'static str = "A piece of feedback mentioned guests, but the guests feature did not hear it. They are mailed nothing about it.";

    async fn take_in(
        &self,
        transaction: &mut Transaction,
        message: &Message,
    ) -> Result<(), Failure> {
        let told = eventpublishing::published_in::<FeedbackEventDTO>(message)?;
        let FeedbackEventDTO::Mentioned { guests, quote, .. } = told.event.body else {
            return Err("this tells of no mention".into());
        };
        let quote = match quote {
            Some(quote) => Some(self.named(transaction, quote).await?),
            None => None,
        };
        let mentioned_by = (told.agent.kind == AN_ACCOUNT)
            .then_some(told.agent.id)
            .flatten();
        for named in guests {
            let Ok(guest) = named.parse::<GuestId>() else {
                continue;
            };
            let Some(mail) = self
                .guests
                .mention_mail_for(Some(&mut *transaction), &guest)
                .await?
            else {
                continue;
            };
            self.outbox
                .enqueue_follow_up_within(
                    transaction,
                    Origin::unversioned(&named, "guest"),
                    message,
                    MENTION_TOLD,
                    &GuestMentionToldDTO {
                        guest: named.clone(),
                        email: mail.email.to_string(),
                        token: mail.token.written(),
                        feedback: told.aggregate.id.clone(),
                        project: mail.project.to_string(),
                        subject: crate::publishing::to_subject_dto(&mail.subject),
                        subject_name: mail.subject_name.clone(),
                        mentioned_by: mentioned_by.clone(),
                        language: Some(mail.language.tag().to_owned()),
                        quote: quote.clone(),
                    },
                    self.clock.now(),
                )
                .await?;
        }

        Ok(())
    }
}
