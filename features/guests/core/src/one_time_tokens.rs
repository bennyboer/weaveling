use email::EmailAddress;
use eventsourcing::{Agent, AggregateId, Standing};
use speech::Language;
use transactions::Transaction;

use crate::catalog::GuestSummary;
use crate::coming_back::CameBack;
use crate::error::GuestsError;
use crate::guest::{Guest, GuestCommand, Joiner};
use crate::guests::GuestsCore;
use crate::id::GuestId;
use crate::known_project_guest::Consent;
use crate::secrets::{OneTimeToken, OneTimeTokenDigest};
use crate::subject::{ProjectLink, Subject};

/// The mail a mention of a guest calls for: where to send it, the one-time token it signs them in with,
/// and the copy they joined in the project, with its name.
#[derive(Debug)]
pub struct MentionMail {
    pub guest: GuestId,
    pub email: EmailAddress,
    pub token: OneTimeToken,
    pub project: ProjectLink,
    pub subject: Subject,
    pub subject_name: String,
    /// The language the guest joined in, which the mail goes out in.
    pub language: Language,
}

impl GuestsCore {
    /// The mail a mention of the guest calls for, its one-time token issued within the transaction where one is
    /// given, only its digest kept: where they left an address, are let in, and whom the project knows them as
    /// consents to be told of mentions by mail. None for anyone else, gone or never a guest, and nothing issued.
    pub async fn mention_mail_for(
        &self,
        within: Option<&mut Transaction>,
        guest: &GuestId,
    ) -> Result<Option<MentionMail>, GuestsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let key = AggregateId::from(guest);
            let Some(standing) = self
                .guest_events
                .latest_if_any(Some(&mut *transaction), &key)
                .await?
                .map(|standing| standing.state)
            else {
                return Ok(None);
            };
            let joined = standing.joined();
            let Joiner::Named {
                email: Some(email), ..
            } = &joined.who
            else {
                return Ok(None);
            };
            if standing.is_shut_out()
                || self
                    .does_not_consent_to(
                        transaction,
                        Consent::MentionsByMail,
                        &joined.project,
                        &joined.who,
                    )
                    .await?
            {
                return Ok(None);
            }
            let subject_name = self
                .reading_copies
                .name_of(Some(&mut *transaction), &joined.subject)
                .await?
                .unwrap_or_default();
            let token = OneTimeToken::drawn(*guest);
            self.guest_events
                .execute_if_any(
                    transaction,
                    &key,
                    GuestCommand::IssueOneTimeToken(token.digest()),
                    &Agent::System,
                )
                .await?
                .ok_or(GuestsError::GuestNotThere)?;

            Ok::<_, GuestsError>(Some(MentionMail {
                guest: *guest,
                email: email.clone(),
                token,
                project: joined.project.clone(),
                subject: joined.subject.clone(),
                subject_name,
                language: joined.language.unwrap_or_default(),
            }))
        })
    }

    /// The guest the one-time token names, signed in once, with a session begun in the same transaction
    /// the token is used in. A token not issued, used already, run out, or naming no guest leads nowhere;
    /// a guest shut out is told so, and the token is kept for when they are let back in.
    pub async fn sign_in_once(&self, token: &str) -> Result<CameBack, GuestsError> {
        let token = OneTimeToken::given(token).ok_or(GuestsError::GuestNotThere)?;
        let (guest, digest) = (*token.guest(), token.digest());
        let key = AggregateId::from(&guest);

        let (summary, session) = transactions::retrying!(&*self.transactions, |transaction| {
            let standing = self.joined_guest(transaction, &key).await?;
            self.assert_one_time_token_valid(&standing.state, &digest)?;
            crate::guests::assert_not_shut_out(&standing.state)?;
            self.guest_events
                .execute(
                    transaction,
                    &key,
                    GuestCommand::UseOneTimeToken(digest.clone()),
                    &guest.acting(),
                )
                .await?;
            let session = self.begin_session(transaction, guest).await?;

            Ok::<_, GuestsError>((
                GuestSummary::of(guest, standing.version, &standing.state),
                session,
            ))
        })?;
        let subject_name = self
            .reading_copies
            .name_of(None, &summary.subject)
            .await?
            .unwrap_or_default();

        Ok(CameBack {
            guest: summary,
            subject_name,
            session,
        })
    }

    /// The guest as they stand within the transaction; one who never joined, or was forgotten, is not there.
    async fn joined_guest(
        &self,
        transaction: &mut Transaction,
        key: &AggregateId,
    ) -> Result<Standing<Guest>, GuestsError> {
        self.guest_events
            .latest_if_any(Some(&mut *transaction), key)
            .await?
            .ok_or(GuestsError::GuestNotThere)
    }

    /// Ensures the one-time token was issued to the guest, is not used, and still signs them in now;
    /// any other token leads nowhere.
    fn assert_one_time_token_valid(
        &self,
        guest: &Guest,
        digest: &OneTimeTokenDigest,
    ) -> Result<(), GuestsError> {
        if !guest.one_time_token_valid_at(digest, self.clock.now()) {
            return Err(GuestsError::GuestNotThere);
        }

        Ok(())
    }
}
