use email::EmailAddress;
use eventsourcing::{AccountId, Version};
use serde_json::json;
use snapshots::Snapshotted;
use speech::Language;
use tombstones::InMemoryTombstones;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryAccountPeople;
use crate::{AccountAddresses, AccountLanguages, AccountNames, KnownAccounts};

fn address(raw: &str) -> EmailAddress {
    EmailAddress::new(raw).expect("the address is well formed")
}

#[tokio::test]
async fn the_accounts_put_back_are_known_as_they_were() {
    // given: one account with name, address and language, another only named
    let people = InMemoryAccountPeople::new(InMemoryTombstones::new());
    let ada = AccountId::from("account_1");
    let bo = AccountId::from("account_2");
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    people
        .remember_name(&mut transaction, &ada, "Ada")
        .await
        .expect("remembering should succeed");
    people
        .remember_address(&mut transaction, &ada, &address("ada@example.com"))
        .await
        .expect("remembering should succeed");
    people
        .remember_language(&mut transaction, &ada, Language::German, Version::of(3))
        .await
        .expect("remembering should succeed");
    people
        .remember_name(&mut transaction, &bo, "Bo")
        .await
        .expect("remembering should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what they hold is put back into people begun anew
    let begun_anew = InMemoryAccountPeople::new(InMemoryTombstones::new());
    begun_anew
        .put_back(people.held())
        .expect("the people read back what they wrote");

    // then: each keeps its name
    let names = begun_anew
        .names_of(&[ada.clone(), bo.clone()])
        .await
        .expect("reading should succeed");
    assert_eq!(names.get(&ada).map(String::as_str), Some("Ada"));
    assert_eq!(names.get(&bo).map(String::as_str), Some("Bo"));

    // and: the first keeps its address and language
    assert_eq!(
        begun_anew
            .address_of(None, &ada)
            .await
            .expect("reading should succeed"),
        Some(address("ada@example.com"))
    );
    assert_eq!(
        begun_anew
            .language_of(None, &ada)
            .await
            .expect("reading should succeed"),
        Some(Language::German)
    );

    // and: the second has neither
    assert_eq!(
        begun_anew
            .address_of(None, &bo)
            .await
            .expect("reading should succeed"),
        None
    );
    assert_eq!(
        begun_anew
            .language_of(None, &bo)
            .await
            .expect("reading should succeed"),
        None
    );
}

#[test]
fn what_is_not_a_list_of_accounts_is_unreadable() {
    // given: account people
    let people = InMemoryAccountPeople::new(InMemoryTombstones::new());

    // when: something else is put back
    let put_back = people.put_back(json!({ "x": 1 }));

    // then: it is refused
    assert!(put_back.is_err());
}

#[test]
fn a_language_weaveling_does_not_speak_is_unreadable() {
    // given: account people
    let people = InMemoryAccountPeople::new(InMemoryTombstones::new());

    // when: an account with an unknown language is put back
    let put_back = people.put_back(json!([{
        "account": "account_1",
        "name": "Ada",
        "email": null,
        "language": { "tag": "nl", "version": 1 }
    }]));

    // then: it is refused, naming the language
    let refused = put_back.expect_err("an unknown language is refused");
    assert!(refused.why.contains("nl"));
}

#[test]
fn an_address_that_is_not_one_is_unreadable() {
    // given: account people
    let people = InMemoryAccountPeople::new(InMemoryTombstones::new());

    // when: an account with a malformed address is put back
    let put_back = people.put_back(json!([{
        "account": "account_1",
        "name": "Ada",
        "email": "not an address",
        "language": null
    }]));

    // then: it is refused, naming the address
    let refused = put_back.expect_err("a malformed address is refused");
    assert!(refused.why.contains("not an address"));
}
