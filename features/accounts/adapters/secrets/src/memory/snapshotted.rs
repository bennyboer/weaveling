use std::collections::{BTreeMap, HashMap};

use accounts_core::{
    AccountId, CeremonyKind, CodeDigest, CodePurpose, EmailAddress, InvitationScope,
    InvitationTicket, KeptTotp, KeyCredential, KeyId, PasswordHash, PendingVerification,
    RecoveryCodeHash, SealedTotpSecret, SecondStepWay, Session, Stage, TokenDigest, TotpStep,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Bytes, Snapshotted, Unreadable};
use time::OffsetDateTime;

use super::{InMemorySecrets, Kept, KeptTotpSecrets};

#[derive(Serialize, Deserialize)]
struct Written {
    email_addresses: Vec<WrittenEmailAddress>,
    passwords: Vec<WrittenPassword>,
    pending: Vec<WrittenPending>,
    sessions: Vec<WrittenSession>,
    operator_code: Option<WrittenOperatorCode>,
    operators: Vec<String>,
    invitation_tickets: Vec<WrittenTicket>,
    ended_invitations: Vec<String>,
    retired_invitations: Vec<WrittenRetired>,
    totps: Vec<WrittenTotps>,
    recovery_codes: Vec<WrittenRecoveryCodes>,
    key_credentials: Vec<WrittenKeyCredential>,
    answered_last_by: Vec<WrittenAnswered>,
    key_ceremonies: Vec<WrittenCeremony>,
    used_sign_ins: Vec<WrittenSignIn>,
}

#[derive(Serialize, Deserialize)]
struct WrittenEmailAddress {
    email: String,
    account: String,
    #[serde(with = "time::serde::rfc3339")]
    claimed_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
struct WrittenPassword {
    account: String,
    hash: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenPending {
    account: String,
    purpose: WrittenPurpose,
    digest: String,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
    tried: u32,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum WrittenPurpose {
    ConfirmAddress,
    ResetPassword,
}

#[derive(Serialize, Deserialize)]
struct WrittenSession {
    digest: String,
    account: String,
    stage: WrittenStage,
    #[serde(with = "time::serde::rfc3339")]
    begun: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
enum WrittenStage {
    SecondFactorOwed,
    SignedIn,
    DeletionPending,
}

#[derive(Serialize, Deserialize)]
struct WrittenOperatorCode {
    digest: String,
    held_for: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct WrittenTicket {
    digest: String,
    invitation: String,
    to: String,
    #[serde(with = "time::serde::rfc3339")]
    until: OffsetDateTime,
    project: Option<String>,
    by_an_operator: bool,
}

#[derive(Serialize, Deserialize)]
struct WrittenRetired {
    invitation: String,
    #[serde(with = "time::serde::rfc3339")]
    retired_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize)]
struct WrittenTotps {
    account: String,
    in_use: Option<WrittenTotp>,
    being_set_up: Option<Bytes>,
}

#[derive(Serialize, Deserialize)]
struct WrittenTotp {
    secret: Bytes,
    last_accepted: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenRecoveryCodes {
    account: String,
    hashes: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct WrittenKeyCredential {
    account: String,
    key: String,
    id: Bytes,
    written: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenAnswered {
    account: String,
    way: WrittenWay,
}

#[derive(Serialize, Deserialize)]
enum WrittenWay {
    Totp,
    Key,
}

#[derive(Serialize, Deserialize)]
struct WrittenCeremony {
    account: String,
    kind: WrittenCeremonyKind,
    owing: Option<String>,
    written: String,
    #[serde(with = "time::serde::rfc3339")]
    begun_at: OffsetDateTime,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum WrittenCeremonyKind {
    Adding,
    Answering,
}

#[derive(Serialize, Deserialize)]
struct WrittenSignIn {
    digest: String,
    #[serde(with = "time::serde::rfc3339")]
    begun_at: OffsetDateTime,
}

/// Every secret the accounts keep: claimed addresses, password hashes, pending codes, sessions,
/// the operator code and the operators, invitation tickets, second factors, keys,
/// key ceremonies under way and the sign-ins by passkey used.
/// Byte strings are written as base64 text.
impl Snapshotted for InMemorySecrets {
    fn held(&self) -> Value {
        let kept = self.kept();
        let mut written = Written {
            email_addresses: kept
                .email_addresses
                .iter()
                .map(|(email, (account, claimed_at))| WrittenEmailAddress {
                    email: email.to_string(),
                    account: account.to_string(),
                    claimed_at: *claimed_at,
                })
                .collect(),
            passwords: kept
                .passwords
                .iter()
                .map(|(account, hash)| WrittenPassword {
                    account: account.to_string(),
                    hash: hash.as_str().to_owned(),
                })
                .collect(),
            pending: kept
                .pending
                .iter()
                .map(|((account, purpose), pending)| WrittenPending {
                    account: account.to_string(),
                    purpose: match purpose {
                        CodePurpose::ConfirmAddress => WrittenPurpose::ConfirmAddress,
                        CodePurpose::ResetPassword => WrittenPurpose::ResetPassword,
                    },
                    digest: pending.digest.as_str().to_owned(),
                    until: pending.until,
                    tried: pending.tried,
                })
                .collect(),
            sessions: kept
                .sessions
                .iter()
                .map(|(digest, session)| WrittenSession {
                    digest: digest.as_str().to_owned(),
                    account: session.account.to_string(),
                    stage: match session.stage {
                        Stage::SecondFactorOwed => WrittenStage::SecondFactorOwed,
                        Stage::SignedIn => WrittenStage::SignedIn,
                        Stage::DeletionPending => WrittenStage::DeletionPending,
                    },
                    begun: session.begun,
                    until: session.until,
                })
                .collect(),
            operator_code: kept.operator_code.as_ref().map(|(digest, held_for)| {
                WrittenOperatorCode {
                    digest: digest.as_str().to_owned(),
                    held_for: held_for.as_ref().map(ToString::to_string),
                }
            }),
            operators: kept.operators.iter().map(ToString::to_string).collect(),
            invitation_tickets: kept
                .invitation_tickets
                .values()
                .map(|(digest, ticket)| WrittenTicket {
                    digest: digest.as_str().to_owned(),
                    invitation: ticket.invitation.clone(),
                    to: ticket.to.to_string(),
                    until: ticket.until,
                    project: match &ticket.scope {
                        InvitationScope::Instance => None,
                        InvitationScope::Project { project } => Some(project.clone()),
                    },
                    by_an_operator: ticket.by_an_operator,
                })
                .collect(),
            ended_invitations: kept.ended_invitations.iter().cloned().collect(),
            retired_invitations: kept
                .retired_invitations
                .iter()
                .map(|(invitation, retired_at)| WrittenRetired {
                    invitation: invitation.clone(),
                    retired_at: *retired_at,
                })
                .collect(),
            totps: kept
                .totps
                .iter()
                .map(|(account, secrets)| WrittenTotps {
                    account: account.to_string(),
                    in_use: secrets.in_use.as_ref().map(|in_use| WrittenTotp {
                        secret: Bytes(in_use.secret.as_bytes().to_vec()),
                        last_accepted: in_use.last_accepted.get(),
                    }),
                    being_set_up: secrets
                        .being_set_up
                        .as_ref()
                        .map(|secret| Bytes(secret.as_bytes().to_vec())),
                })
                .collect(),
            recovery_codes: kept
                .recovery_codes
                .iter()
                .map(|(account, hashes)| WrittenRecoveryCodes {
                    account: account.to_string(),
                    hashes: hashes.iter().map(|hash| hash.as_str().to_owned()).collect(),
                })
                .collect(),
            key_credentials: kept
                .key_credentials
                .iter()
                .flat_map(|(account, credentials)| {
                    credentials
                        .iter()
                        .map(move |(key, credential)| WrittenKeyCredential {
                            account: account.to_string(),
                            key: key.to_string(),
                            id: Bytes(credential.id.clone()),
                            written: credential.written.clone(),
                        })
                })
                .collect(),
            answered_last_by: kept
                .answered_last_by
                .iter()
                .map(|(account, way)| WrittenAnswered {
                    account: account.to_string(),
                    way: match way {
                        SecondStepWay::Totp => WrittenWay::Totp,
                        SecondStepWay::Key => WrittenWay::Key,
                    },
                })
                .collect(),
            key_ceremonies: kept
                .key_ceremonies
                .iter()
                .map(
                    |((account, kind), (owing, written, begun_at))| WrittenCeremony {
                        account: account.to_string(),
                        kind: match kind {
                            CeremonyKind::Adding => WrittenCeremonyKind::Adding,
                            CeremonyKind::Answering => WrittenCeremonyKind::Answering,
                        },
                        owing: owing.as_ref().map(|digest| digest.as_str().to_owned()),
                        written: written.clone(),
                        begun_at: *begun_at,
                    },
                )
                .collect(),
            used_sign_ins: kept
                .used_sign_ins
                .iter()
                .map(|(digest, begun_at)| WrittenSignIn {
                    digest: digest.as_str().to_owned(),
                    begun_at: *begun_at,
                })
                .collect(),
        };
        written.sorted();

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let kept = written.kept()?;
        *self.kept() = kept;

        Ok(())
    }
}

impl Written {
    fn sorted(&mut self) {
        self.email_addresses
            .sort_by(|one, other| one.email.cmp(&other.email));
        self.passwords
            .sort_by(|one, other| one.account.cmp(&other.account));
        self.pending.sort_by(|one, other| {
            (&one.account, &one.purpose).cmp(&(&other.account, &other.purpose))
        });
        self.sessions
            .sort_by(|one, other| one.digest.cmp(&other.digest));
        self.operators.sort();
        self.invitation_tickets
            .sort_by(|one, other| one.invitation.cmp(&other.invitation));
        self.ended_invitations.sort();
        self.retired_invitations
            .sort_by(|one, other| one.invitation.cmp(&other.invitation));
        self.totps
            .sort_by(|one, other| one.account.cmp(&other.account));
        self.recovery_codes
            .sort_by(|one, other| one.account.cmp(&other.account));
        self.key_credentials
            .sort_by(|one, other| (&one.account, &one.key).cmp(&(&other.account, &other.key)));
        self.answered_last_by
            .sort_by(|one, other| one.account.cmp(&other.account));
        self.key_ceremonies
            .sort_by(|one, other| (&one.account, &one.kind).cmp(&(&other.account, &other.kind)));
        self.used_sign_ins
            .sort_by(|one, other| one.digest.cmp(&other.digest));
    }

    fn kept(self) -> Result<Kept, Unreadable> {
        let mut kept = Kept::default();
        for each in self.email_addresses {
            let email = EmailAddress::new(&each.email).map_err(|invalid| Unreadable {
                why: format!("{} is no claimed address: {invalid}", each.email),
            })?;
            kept.email_addresses
                .insert(email, (account(&each.account)?, each.claimed_at));
        }
        for each in self.passwords {
            kept.passwords
                .insert(account(&each.account)?, PasswordHash::kept(each.hash));
        }
        for each in self.pending {
            let purpose = match each.purpose {
                WrittenPurpose::ConfirmAddress => CodePurpose::ConfirmAddress,
                WrittenPurpose::ResetPassword => CodePurpose::ResetPassword,
            };
            kept.pending.insert(
                (account(&each.account)?, purpose),
                PendingVerification {
                    digest: CodeDigest::kept(each.digest),
                    until: each.until,
                    tried: each.tried,
                },
            );
        }
        for each in self.sessions {
            let stage = match each.stage {
                WrittenStage::SecondFactorOwed => Stage::SecondFactorOwed,
                WrittenStage::SignedIn => Stage::SignedIn,
                WrittenStage::DeletionPending => Stage::DeletionPending,
            };
            kept.sessions.insert(
                TokenDigest::kept(each.digest),
                Session {
                    account: account(&each.account)?,
                    stage,
                    begun: each.begun,
                    until: each.until,
                },
            );
        }
        kept.operator_code = self
            .operator_code
            .map(|code| {
                let held_for = code.held_for.as_deref().map(account).transpose()?;
                Ok::<_, Unreadable>((TokenDigest::kept(code.digest), held_for))
            })
            .transpose()?;
        for each in self.operators {
            kept.operators.insert(account(&each)?);
        }
        for each in self.invitation_tickets {
            let to = EmailAddress::new(&each.to).map_err(|invalid| Unreadable {
                why: format!("{} invites no valid address: {invalid}", each.invitation),
            })?;
            let ticket = InvitationTicket {
                invitation: each.invitation.clone(),
                to,
                until: each.until,
                scope: match each.project {
                    None => InvitationScope::Instance,
                    Some(project) => InvitationScope::Project { project },
                },
                by_an_operator: each.by_an_operator,
            };
            kept.invitation_tickets
                .insert(each.invitation, (TokenDigest::kept(each.digest), ticket));
        }
        kept.ended_invitations = self.ended_invitations.into_iter().collect();
        kept.retired_invitations = self
            .retired_invitations
            .into_iter()
            .map(|each| (each.invitation, each.retired_at))
            .collect();
        for each in self.totps {
            let in_use = each
                .in_use
                .map(|in_use| {
                    Ok::<_, Unreadable>(KeptTotp {
                        secret: SealedTotpSecret::kept(in_use.secret.0),
                        last_accepted: TotpStep::kept(in_use.last_accepted),
                    })
                })
                .transpose()?;
            let being_set_up = each
                .being_set_up
                .map(|secret| SealedTotpSecret::kept(secret.0));
            kept.totps.insert(
                account(&each.account)?,
                KeptTotpSecrets {
                    in_use,
                    being_set_up,
                },
            );
        }
        for each in self.recovery_codes {
            kept.recovery_codes.insert(
                account(&each.account)?,
                each.hashes
                    .into_iter()
                    .map(RecoveryCodeHash::kept)
                    .collect(),
            );
        }
        let mut key_credentials: HashMap<AccountId, BTreeMap<KeyId, KeyCredential>> =
            HashMap::new();
        for each in self.key_credentials {
            let key: KeyId = each.key.parse().map_err(|invalid| Unreadable {
                why: format!("{} names no key: {invalid}", each.key),
            })?;
            key_credentials
                .entry(account(&each.account)?)
                .or_default()
                .insert(
                    key,
                    KeyCredential {
                        id: each.id.0,
                        written: each.written,
                    },
                );
        }
        kept.key_credentials = key_credentials;
        for each in self.answered_last_by {
            let way = match each.way {
                WrittenWay::Totp => SecondStepWay::Totp,
                WrittenWay::Key => SecondStepWay::Key,
            };
            kept.answered_last_by.insert(account(&each.account)?, way);
        }
        for each in self.key_ceremonies {
            let kind = match each.kind {
                WrittenCeremonyKind::Adding => CeremonyKind::Adding,
                WrittenCeremonyKind::Answering => CeremonyKind::Answering,
            };
            kept.key_ceremonies.insert(
                (account(&each.account)?, kind),
                (
                    each.owing.map(TokenDigest::kept),
                    each.written,
                    each.begun_at,
                ),
            );
        }
        kept.used_sign_ins = self
            .used_sign_ins
            .into_iter()
            .map(|each| (TokenDigest::kept(each.digest), each.begun_at))
            .collect();

        Ok(kept)
    }
}

fn account(written: &str) -> Result<AccountId, Unreadable> {
    written.parse().map_err(|invalid| Unreadable {
        why: format!("{written} names no account: {invalid}"),
    })
}
