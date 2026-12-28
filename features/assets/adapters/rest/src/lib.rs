mod transformer;

use admitting::Caller::{Guest, SignedIn};
use admitting::{RouteOptions, Routes, TimeLimit};
use assets_contract::{
    AccountLimitRequest, AccountStorageDTO, AccountsStorageDTO, AssetDTO, InstanceStorageDTO,
    ProjectAssetDTO, ProjectAssetsDTO, ProjectOwnerDTO, ProjectStorageDTO, ProjectsStorageDTO,
    UploadDTO, UploadLimitsDTO, UploadsDTO, UsageDTO, asset_type, bound, refused, sort,
};
use assets_core::{
    Asset, AssetError, AssetType, AssetUse, AssetsCore, AssetsError, Bound, HeldMark, ImageRefused,
    Limit, Listed, Sorted, UploadMark, UploadsSorted,
};
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, ETAG};
use axum::response::{IntoResponse, Response};
use axum::routing;
use axum::{Extension, Json};
use eventsourcing::{Agent, Standing};
use serde::Deserialize;
use serving::Problem;
use time::OffsetDateTime;

const KEPT_FOR_GOOD: &str = "private, max-age=31536000, immutable";
const A_PAGE: u64 = 50;

pub fn router(assets: AssetsCore) -> Routes {
    let taken = match assets.limits().on_the_upload() {
        Some(limit) => DefaultBodyLimit::max(usize::try_from(limit.most).unwrap_or(usize::MAX)),
        None => DefaultBodyLimit::disable(),
    };

    Routes::new()
        .route(
            "/assets",
            routing::post(upload).layer(taken),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::Streaming,
            },
        )
        .route(
            "/assets",
            routing::get(uploads),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/usage",
            routing::get(usage),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/limits",
            routing::get(upload_limits),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/storage",
            routing::get(instance_storage),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/storage/accounts",
            routing::get(accounts_storage),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/storage/projects",
            routing::get(projects_storage),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/{id}",
            routing::get(asset).delete(delete),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/{id}/content",
            routing::get(content),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::Streaming,
            },
        )
        .route(
            "/assets/{id}/copies",
            routing::post(copy),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/projects/{project}",
            routing::get(assets_in),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/assets/accounts/{account}/limit",
            routing::put(give_account_limit).delete(take_back_account_limit),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(assets)
}

#[derive(Deserialize)]
struct IntoProject {
    project: Option<String>,
}

#[derive(Deserialize)]
struct Paging {
    sort: Option<String>,
    after: Option<String>,
    search: Option<String>,
}

impl Paging {
    fn read(&self) -> Result<(Sorted, Option<HeldMark>), Problem> {
        let sorted = match self.sort.as_deref() {
            None | Some(sort::MOST_USED) => Sorted::MostUsed,
            Some(sort::ID) => Sorted::ById,
            Some(unknown) => {
                return Err(Problem::rejected(
                    refused::SORT_UNKNOWN,
                    format!("no sort {unknown}; take most-used or id"),
                ));
            }
        };
        Ok((sorted, cursor_of(self.after.as_deref(), to_held_mark)?))
    }
}

#[derive(Deserialize)]
struct UploadsPaging {
    sort: Option<String>,
    after: Option<String>,
    #[serde(rename = "type")]
    of_type: Option<String>,
}

impl UploadsPaging {
    fn read(&self) -> Result<(UploadsSorted, Option<AssetType>, Option<UploadMark>), Problem> {
        let sorted = match self.sort.as_deref() {
            None | Some(sort::NEWEST) => UploadsSorted::Newest,
            Some(sort::LARGEST) => UploadsSorted::Largest,
            Some(unknown) => {
                return Err(Problem::rejected(
                    refused::SORT_UNKNOWN,
                    format!("no sort {unknown}; take newest or largest"),
                ));
            }
        };
        Ok((
            sorted,
            to_asset_type(self.of_type.as_deref())?,
            cursor_of(self.after.as_deref(), to_mark)?,
        ))
    }
}

/// Reads the type a listing is asked for. None asks for every type, an unknown one is refused.
fn to_asset_type(asked: Option<&str>) -> Result<Option<AssetType>, Problem> {
    match asked {
        None => Ok(None),
        Some(asset_type::IMAGE) => Ok(Some(AssetType::Image)),
        Some(unknown) => Err(Problem::rejected(
            refused::TYPE_UNKNOWN,
            format!("no type {unknown}; take image"),
        )),
    }
}

/// Reads a page's cursor with the given reader.
/// No cursor asks for the first page. A cursor the reader cannot read is refused.
fn cursor_of<Mark>(
    after: Option<&str>,
    read: fn(&str) -> Option<Mark>,
) -> Result<Option<Mark>, Problem> {
    after
        .map(|cursor| {
            read(cursor).ok_or_else(|| {
                Problem::rejected(refused::CURSOR_INVALID, "no page goes on from there")
            })
        })
        .transpose()
}

/// Reads, from a page's cursor, the account or project that a page of the storage overview continues after.
/// The cursor holds its total and its id.
fn to_held_mark(cursor: &str) -> Option<HeldMark> {
    let (total, id) = cursor.split_once('.')?;

    Some(HeldMark {
        id: id.to_owned(),
        total: total.parse().ok()?,
    })
    .filter(|mark| !mark.id.is_empty())
}

/// Reads, from a page's cursor, the upload that the page continues after.
/// The cursor holds the upload's size, when it was uploaded in nanoseconds, and its id.
fn to_mark(cursor: &str) -> Option<UploadMark> {
    let mut parts = cursor.splitn(3, '.');
    let total_size = parts.next()?.parse().ok()?;
    let uploaded_at =
        OffsetDateTime::from_unix_timestamp_nanos(parts.next()?.parse().ok()?).ok()?;
    let id = parts.next()?.parse().ok()?;

    Some(UploadMark {
        id,
        total_size,
        uploaded_at,
    })
}

fn to_mark_text(mark: &UploadMark) -> String {
    format!(
        "{}.{}.{}",
        mark.total_size,
        mark.uploaded_at.unix_timestamp_nanos(),
        mark.id
    )
}

fn next_of<T>(listed: &Listed<T>) -> Option<String> {
    listed
        .next
        .as_ref()
        .map(|mark| format!("{}.{}", mark.total, mark.id))
}

#[derive(Deserialize)]
struct CopiedInto {
    project: String,
}

#[derive(Deserialize)]
struct AssetsPaging {
    after: Option<String>,
    #[serde(rename = "type")]
    of_type: Option<String>,
}

#[derive(Deserialize)]
struct AsWide {
    width: Option<u32>,
}

async fn upload(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Query(into): Query<IntoProject>,
    uploaded: Result<Bytes, BytesRejection>,
) -> Result<Response, Problem> {
    let uploaded = uploaded.map_err(|rejection| {
        if rejection.status() != StatusCode::PAYLOAD_TOO_LARGE {
            return Problem::rejected(serving::UNREADABLE, rejection);
        }

        match assets.limits().on_the_upload() {
            Some(limit) => problem_of(AssetsError::LimitReached(limit)),
            None => Problem::rejected(serving::UNREADABLE, rejection),
        }
    })?;
    let (id, uploaded) = match into.project {
        Some(project) => {
            assets
                .upload_into(&project, uploaded.to_vec(), &acting)
                .await
        }
        None => assets.upload_as_own(uploaded.to_vec(), &acting).await,
    }
    .map_err(problem_of)?;

    Ok(to_response(
        StatusCode::CREATED,
        &id.to_string(),
        &uploaded,
        &[],
    ))
}

async fn copy(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(id): Path<String>,
    Query(into): Query<CopiedInto>,
) -> Result<Response, Problem> {
    let (copy, copied) = assets
        .copy_into(&id, &into.project, &acting)
        .await
        .map_err(problem_of)?;

    Ok(to_response(
        StatusCode::CREATED,
        &copy.to_string(),
        &copied,
        &[],
    ))
}

async fn assets_in(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(project): Path<String>,
    Query(paging): Query<AssetsPaging>,
) -> Result<Json<ProjectAssetsDTO>, Problem> {
    let of_type = to_asset_type(paging.of_type.as_deref())?;
    let after = cursor_of(paging.after.as_deref(), to_mark)?;
    let listed = assets
        .assets_in(&project, of_type, after.as_ref(), A_PAGE, &acting)
        .await
        .map_err(problem_of)?;

    Ok(Json(ProjectAssetsDTO {
        next: listed.next.as_ref().map(to_mark_text),
        assets: listed
            .listed
            .into_iter()
            .map(|asset| ProjectAssetDTO {
                id: asset.id.to_string(),
                content_type: asset.format.content_type().to_owned(),
                width: asset.width,
                height: asset.height,
                uploaded_at: clock::text::serialize(asset.uploaded_at),
            })
            .collect(),
    }))
}

async fn content(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(id): Path<String>,
    Query(asked): Query<AsWide>,
) -> Result<Response, Problem> {
    let found = assets
        .content(&id, asked.width, &acting)
        .await
        .map_err(problem_of)?;

    Ok((
        [
            (CONTENT_TYPE, found.content_type),
            (CACHE_CONTROL, KEPT_FOR_GOOD),
        ],
        found.bytes,
    )
        .into_response())
}

async fn usage(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
) -> Result<Json<UsageDTO>, Problem> {
    let own = assets.usage_of(&acting).await.map_err(problem_of)?;

    Ok(Json(UsageDTO {
        used: own.used,
        most: own.most,
    }))
}

async fn upload_limits(State(assets): State<AssetsCore>) -> Json<UploadLimitsDTO> {
    Json(UploadLimitsDTO {
        each_upload: assets.limits().on_the_upload().map(|limit| limit.most),
    })
}

async fn give_account_limit(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(account): Path<String>,
    Json(request): Json<AccountLimitRequest>,
) -> Result<StatusCode, Problem> {
    assets
        .give_account_limit(&account, request.most, &acting)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn take_back_account_limit(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(account): Path<String>,
) -> Result<StatusCode, Problem> {
    assets
        .take_back_account_limit(&account, &acting)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn instance_storage(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
) -> Result<Json<InstanceStorageDTO>, Problem> {
    let storage = assets.instance_storage(&acting).await.map_err(problem_of)?;

    Ok(Json(InstanceStorageDTO {
        used: storage.used,
        most: storage.most,
    }))
}

async fn accounts_storage(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Query(paging): Query<Paging>,
) -> Result<Json<AccountsStorageDTO>, Problem> {
    let (sorted, after) = paging.read()?;
    let listed = assets
        .accounts_storage(
            sorted,
            after.as_ref(),
            paging.search.as_deref(),
            A_PAGE,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(Json(AccountsStorageDTO {
        next: next_of(&listed),
        accounts: listed
            .listed
            .into_iter()
            .map(|account| AccountStorageDTO {
                account: account.account.to_string(),
                name: account.name,
                email: account.email,
                used: account.used,
                most: account.most,
                own_limit: account.own_limit,
            })
            .collect(),
    }))
}

async fn projects_storage(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Query(paging): Query<Paging>,
) -> Result<Json<ProjectsStorageDTO>, Problem> {
    let (sorted, after) = paging.read()?;
    let listed = assets
        .projects_storage(
            sorted,
            after.as_ref(),
            paging.search.as_deref(),
            A_PAGE,
            &acting,
        )
        .await
        .map_err(problem_of)?;

    Ok(Json(ProjectsStorageDTO {
        next: next_of(&listed),
        projects: listed
            .listed
            .into_iter()
            .map(|project| ProjectStorageDTO {
                project: project.project.to_string(),
                name: project.name,
                used: project.used,
                most: project.most,
                owners: project
                    .owners
                    .into_iter()
                    .map(|owner| ProjectOwnerDTO {
                        account: owner.account.to_string(),
                        name: owner.name,
                        email: owner.email,
                    })
                    .collect(),
            })
            .collect(),
    }))
}

async fn uploads(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Query(paging): Query<UploadsPaging>,
) -> Result<Json<UploadsDTO>, Problem> {
    let (sorted, of_type, after) = paging.read()?;
    let listed = assets
        .uploads_of(sorted, of_type, after.as_ref(), A_PAGE, &acting)
        .await
        .map_err(problem_of)?;

    Ok(Json(UploadsDTO {
        next: listed.next.as_ref().map(to_mark_text),
        uploads: listed
            .listed
            .into_iter()
            .map(|own| UploadDTO {
                id: own.upload.id.to_string(),
                owner: transformer::to_owner_dto(&own.upload.owner),
                project_name: own.upload.project_name,
                content_type: own.upload.format.content_type().to_owned(),
                width: own.upload.width,
                height: own.upload.height,
                total_size: own.upload.total_size,
                uploaded_at: clock::text::serialize(own.upload.uploaded_at),
                deletable: own.deletable,
                uses: own.uses.iter().map(transformer::to_use_dto).collect(),
            })
            .collect(),
    }))
}

async fn asset(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<Response, Problem> {
    let (standing, uses) = assets.asset(&id, &acting).await.map_err(problem_of)?;

    Ok(to_response(StatusCode::OK, &id, &standing, &uses))
}

async fn delete(
    State(assets): State<AssetsCore>,
    Extension(acting): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    assets.delete(&id, &acting).await.map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

fn to_response(
    status: StatusCode,
    id: &str,
    standing: &Standing<Asset>,
    uses: &[AssetUse],
) -> Response {
    let asset = &standing.state;
    let image = asset.image();

    (
        status,
        [(ETAG, serving::tag(standing.version))],
        Json(AssetDTO {
            id: id.to_owned(),
            version: standing.version.count(),
            owner: transformer::to_owner_dto(asset.owner()),
            content_type: image.format.content_type().to_owned(),
            width: image.width,
            height: image.height,
            widths: image.variants.clone(),
            original_size: image.original_size,
            total_size: asset.total_size(),
            uses: uses.iter().map(transformer::to_use_dto).collect(),
        }),
    )
        .into_response()
}

fn bound_told(told: Bound) -> &'static str {
    match told {
        Bound::Upload => bound::UPLOAD,
        Bound::Instance => bound::INSTANCE,
        Bound::Account => bound::ACCOUNT,
        Bound::Project => bound::PROJECT,
    }
}

fn problem_of(refusal: AssetsError) -> Problem {
    match refusal {
        AssetsError::InvalidId(reason) => Problem::rejected(refused::ID_INVALID, reason),
        AssetsError::Image(why) => match why {
            ImageRefused::NotAnImage => Problem::unprocessable(refused::NOT_AN_IMAGE, why),
            ImageRefused::Unreadable => Problem::unprocessable(refused::IMAGE_UNREADABLE, why),
            ImageRefused::TooLarge => Problem::unprocessable(refused::IMAGE_TOO_LARGE, why),
        },
        AssetsError::LimitReached(Limit { bound, most, used }) => {
            Problem::too_large(refused::LIMIT_REACHED, refusal)
                .with("bound", bound_told(bound))
                .with("most", most)
                .with("used", used)
        }
        AssetsError::Events(events) => Problem::of(&events, |refusal| match refusal {
            AssetError::Deleted => Problem::not_found(serving::NOT_FOUND, refusal),
            beyond_reach => Problem::unexpected(beyond_reach),
        }),
        AssetsError::ProjectNotThere => {
            Problem::not_found(serving::NOT_FOUND, AssetsError::ProjectNotThere)
        }
        AssetsError::NotAnAuthor => {
            Problem::forbidden(refused::NOT_AN_AUTHOR, AssetsError::NotAnAuthor)
        }
        AssetsError::NoAccount => Problem::forbidden(refused::NO_ACCOUNT, AssetsError::NoAccount),
        AssetsError::NotAnOperator => {
            Problem::forbidden(refused::NOT_AN_OPERATOR, AssetsError::NotAnOperator)
        }
        AssetsError::InUse => Problem::refused(refused::IN_USE, AssetsError::InUse),
        AssetsError::TooOften { wait } => Problem::waiting(refused::TOO_OFTEN, refusal, wait),
        AssetsError::LimitUncountable => {
            Problem::unprocessable(refused::LIMIT_UNCOUNTABLE, AssetsError::LimitUncountable)
        }
        unserveable => Problem::unexpected(unserveable),
    }
}
