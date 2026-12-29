use accounts_core::{
    AccountId, CeremonyKind, CodeDigest, CodePurpose, EmailAddress, EmailAddresses,
    InvitationScope, InvitationTicket, InvitationTickets, KeptTotp, KeyCeremoniesUnderWay,
    KeyCredential, KeyCredentials, KeyId, Operators, PasswordHash, Passwords, PendingVerification,
    RecoveryCodeHash, SealedTotpSecret, SecondFactors, SecondStepWay, Session, Sessions, Stage,
    TokenDigest, TotpStep, Verifications,
};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemorySecrets;

fn a_ticket(invitation: &str, scope: InvitationScope) -> InvitationTicket {
    InvitationTicket {
        invitation: invitation.to_owned(),
        to: EmailAddress::new("guest@example.com").expect("a valid address"),
        until: clock::at(8_000),
        scope,
        by_an_operator: true,
    }
}

#[tokio::test]
async fn the_secrets_put_back_are_kept_as_they_were() {
    // given: an account with every kind of secret, and an operator code held for it
    let secrets = InMemorySecrets::default();
    let ada = AccountId::generate(clock::at(1_000));
    let address = EmailAddress::new("ada@example.com").expect("a valid address");
    let key = KeyId::generate(clock::at(2_000));
    let session = Session {
        account: ada,
        stage: Stage::SecondFactorOwed,
        begun: clock::at(3_000),
        until: clock::at(4_000),
    };
    let ticket = a_ticket(
        "invitation_open",
        InvitationScope::Project {
            project: "project_loom".to_owned(),
        },
    );
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    secrets
        .claim(&mut transaction, &address, &ada, clock::at(1_000))
        .await
        .expect("claiming should succeed");
    secrets
        .keep(
            &mut transaction,
            &ada,
            &PasswordHash::kept("$argon2id$ada".to_owned()),
        )
        .await
        .expect("keeping a password should succeed");
    secrets
        .issue(
            &mut transaction,
            &ada,
            CodePurpose::ResetPassword,
            &PendingVerification {
                digest: CodeDigest::kept("code-digest".to_owned()),
                until: clock::at(5_000),
                tried: 2,
            },
        )
        .await
        .expect("issuing should succeed");
    secrets
        .open(
            &mut transaction,
            &TokenDigest::kept("session-digest".to_owned()),
            &session,
        )
        .await
        .expect("opening should succeed");
    let operator_code = TokenDigest::kept("operator-digest".to_owned());
    secrets
        .keep_code(&mut transaction, &operator_code)
        .await
        .expect("keeping the operator code should succeed");
    secrets
        .hold_code(&mut transaction, &operator_code, &ada)
        .await
        .expect("holding the operator code should succeed");
    let ticket_digest = TokenDigest::kept("ticket-digest".to_owned());
    secrets
        .keep_ticket(&mut transaction, &ticket_digest, &ticket)
        .await
        .expect("keeping a ticket should succeed");
    secrets
        .keep_ticket(
            &mut transaction,
            &TokenDigest::kept("ended-digest".to_owned()),
            &a_ticket("invitation_ended", InvitationScope::Instance),
        )
        .await
        .expect("keeping a ticket should succeed");
    secrets
        .forget_ticket(&mut transaction, "invitation_ended")
        .await
        .expect("forgetting a ticket should succeed");
    secrets
        .retire_ticket(&mut transaction, "invitation_retired", clock::at(6_000))
        .await
        .expect("retiring a ticket should succeed");
    let in_use = SealedTotpSecret::kept(vec![0x00, 0xab, 0xff]);
    secrets
        .begin_setting_up(&mut transaction, &ada, &in_use)
        .await
        .expect("setting up should succeed");
    secrets
        .finish_setting_up(&mut transaction, &ada, &in_use, TotpStep::kept(42))
        .await
        .expect("finishing setting up should succeed");
    let being_set_up = SealedTotpSecret::kept(vec![0x10, 0x20]);
    secrets
        .begin_setting_up(&mut transaction, &ada, &being_set_up)
        .await
        .expect("setting up again should succeed");
    let codes = vec![
        RecoveryCodeHash::kept("$argon2id$two".to_owned()),
        RecoveryCodeHash::kept("$argon2id$one".to_owned()),
    ];
    secrets
        .keep_recovery_codes(&mut transaction, &ada, &codes)
        .await
        .expect("keeping recovery codes should succeed");
    let credential = KeyCredential {
        id: vec![0xde, 0xad, 0xbe, 0xef],
        written: "{\"counter\":3}".to_owned(),
    };
    secrets
        .keep_credential(&mut transaction, &ada, &key, &credential)
        .await
        .expect("keeping a credential should succeed");
    secrets
        .note_answered_by(&mut transaction, &ada, SecondStepWay::Key)
        .await
        .expect("noting the way should succeed");
    secrets
        .hold_ceremony(
            &mut transaction,
            &ada,
            CeremonyKind::Answering,
            Some(&TokenDigest::kept("session-digest".to_owned())),
            "{\"challenge\":1}",
            clock::at(7_000),
        )
        .await
        .expect("holding a ceremony should succeed");
    secrets
        .first_use_of_sign_in(
            &mut transaction,
            &TokenDigest::kept("sign-in-digest".to_owned()),
            clock::at(7_500),
        )
        .await
        .expect("using a sign-in should succeed");
    secrets
        .appoint(&mut transaction, &AccountId::generate(clock::at(9_000)))
        .await
        .expect("appointing should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into secrets begun anew
    let begun_anew = InMemorySecrets::default();
    begun_anew
        .put_back(secrets.held())
        .expect("the secrets read back what they wrote");

    // then: the address, password, session and ticket are kept as they were
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    assert_eq!(
        begun_anew
            .holder(Some(&mut transaction), &address)
            .await
            .expect("reading should succeed"),
        Some(ada)
    );
    assert_eq!(
        begun_anew.of(&ada).await.expect("reading should succeed"),
        Some(PasswordHash::kept("$argon2id$ada".to_owned()))
    );
    assert_eq!(
        begun_anew
            .find(&TokenDigest::kept("session-digest".to_owned()))
            .await
            .expect("reading should succeed"),
        Some(session)
    );
    assert_eq!(
        begun_anew
            .find_ticket(&ticket_digest)
            .await
            .expect("reading should succeed"),
        Some(ticket)
    );
    // and: the operator code is held, and the second factors and keys are there
    assert!(
        begun_anew
            .holds_code(&operator_code)
            .await
            .expect("reading should succeed")
    );
    assert_eq!(
        begun_anew
            .totp_of(&ada)
            .await
            .expect("reading should succeed"),
        Some(KeptTotp {
            secret: in_use,
            last_accepted: TotpStep::kept(42),
        })
    );
    assert_eq!(
        begun_anew
            .totp_being_set_up(&ada)
            .await
            .expect("reading should succeed"),
        Some(being_set_up)
    );
    assert_eq!(
        begun_anew
            .recovery_codes_of(&ada)
            .await
            .expect("reading should succeed"),
        codes
    );
    assert_eq!(
        begun_anew
            .credentials_of(&ada)
            .await
            .expect("reading should succeed"),
        vec![(key, credential)]
    );
    assert_eq!(
        begun_anew
            .answered_last_by(&ada)
            .await
            .expect("reading should succeed"),
        Some(SecondStepWay::Key)
    );
    assert!(
        begun_anew
            .sign_in_used(&TokenDigest::kept("sign-in-digest".to_owned()))
            .await
            .expect("reading should succeed")
    );
    // and: they hold the same as the secrets they were taken from
    assert_eq!(begun_anew.held(), secrets.held());
}

#[test]
fn a_key_credential_whose_id_is_no_base64_is_unreadable() {
    // given: secrets
    let secrets = InMemorySecrets::default();
    let mut written = secrets.held();

    // when: a credential whose id is no base64 is put back
    written["key_credentials"] = json!([{
        "account": AccountId::generate(clock::at(1_000)).to_string(),
        "key": KeyId::generate(clock::at(2_000)).to_string(),
        "id": "not base64!",
        "written": "{}"
    }]);
    let put_back = secrets.put_back(written);

    // then: it is refused
    assert!(put_back.is_err());
}
