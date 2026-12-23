use accounts_contract::{DeletionRequest, LanguageRequest, PictureRequest, ProfileDTO};

use crate::accounts::model::{AccountId, SignedInAccount};
use crate::accounts::service::{ACCOUNT, ACCOUNTS, SUBJECT};
use crate::members::model::Profile;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;
use crate::speech::language::Language;

const DELETION: &str = "/api/accounts/current/deletion";
const PICTURE: &str = "/api/accounts/current/picture";
const LANGUAGE: &str = "/api/accounts/current/language";

/// Someone as whoever asks knows them: their name and their picture;
/// not there for anyone sharing no project with them.
pub async fn profile(account: &AccountId) -> Result<Profile, ApiError> {
    let told: ProfileDTO = http::got(&format!("{ACCOUNTS}/{account}/profile"), "account").await?;

    Ok(to_profile(told))
}

fn to_profile(told: ProfileDTO) -> Profile {
    Profile {
        account: AccountId::from(told.account),
        name: told.name,
        picture: told.picture,
    }
}

/// Shows another image as the signed-in account's picture.
/// With `drop_previous`, the picture shown before is deleted, if nothing else uses it.
pub async fn change_picture(picture: &str, drop_previous: bool) -> Result<(), ApiError> {
    let payload = PictureRequest {
        picture: picture.to_owned(),
        drop_previous,
    };

    http::checked(
        http::sent_with(Request::put(PICTURE), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

/// Keeps the language the signed-in account speaks, so its mails go out in it.
pub async fn keep_language(language: Language) -> Result<(), ApiError> {
    let payload = LanguageRequest {
        language: language.tag().to_owned(),
    };

    http::checked(
        http::sent_with(Request::put(LANGUAGE), &payload).await?,
        SUBJECT,
    )
    .await
    .map(|_| ())
}

/// Shows no picture any more. With `drop`, the image is deleted too, if nothing else uses it.
pub async fn remove_picture(drop: bool) -> Result<(), ApiError> {
    let address = if drop {
        format!("{PICTURE}?drop=true")
    } else {
        PICTURE.to_owned()
    };

    http::checked(http::sent(Request::delete(&address)).await?, SUBJECT)
        .await
        .map(|_| ())
}

/// Asks for the signed-in account to be deleted.
/// The account's password is needed for this.
/// Every session of the account ends with the deletion.
/// With `delete_comments`, what it submitted loses its words once the account is deleted.
pub async fn ask_deletion(password: &str, delete_comments: bool) -> Result<(), ApiError> {
    let payload = DeletionRequest {
        password: password.to_owned(),
        delete_comments,
    };

    http::checked(
        http::sent_with(Request::post(DELETION), &payload).await?,
        ACCOUNT,
    )
    .await
    .map(|_| ())
}

/// Cancels the pending deletion of the account and keeps it.
/// This is called from a session that signed in while the deletion was pending.
/// Returns the account, signed in again.
pub async fn keep_account() -> Result<SignedInAccount, ApiError> {
    crate::accounts::service::sessions::to_signed_in_account(
        http::parsed(http::sent(Request::delete(DELETION)).await?, ACCOUNT).await?,
    )
}
