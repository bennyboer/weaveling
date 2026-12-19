use fluent_bundle::FluentArgs;
use time::OffsetDateTime;

use crate::assets::service;
use crate::assets::service::{AssetType, Holder, UploadsSorted, Use};
use crate::http::ApiError;
use crate::moment;
use crate::paged::Page;
use crate::speech::Speech;

/// Whose assets the dialog offers: the project's, or everything the signed-in account uploaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whose {
    Project,
    Mine,
}

/// Where an offered asset is kept, as far as this project is concerned.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Kept {
    Here,
    Own,
    Elsewhere(Option<String>),
}

/// An asset offered in the grid: its id, when it was uploaded, where it is kept,
/// and the project that holds it, if one does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Offered {
    pub(super) id: String,
    pub(super) uploaded_at: OffsetDateTime,
    pub(super) kept: Kept,
    pub(super) project: Option<String>,
}

/// An asset that could not be deleted because it is in use, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InUse {
    pub(super) id: String,
    pub(super) project: Option<String>,
    pub(super) uses: Vec<Use>,
}

pub(super) fn used_in_a_reading_copy(uses: &[Use]) -> bool {
    uses.iter()
        .any(|used| matches!(used.by, Holder::ReadingCopy(_)))
}

pub(super) fn described(image: &Offered, speech: Speech) -> String {
    let mut args = FluentArgs::new();
    args.set("when", moment::human_day(image.uploaded_at));
    match &image.kept {
        Kept::Here => speech.say_with_args("image-choice-here", &args),
        Kept::Own => speech.say_with_args("image-choice-own", &args),
        Kept::Elsewhere(Some(name)) => {
            args.set("project", name.clone());
            speech.say_with_args("image-choice-elsewhere", &args)
        }
        Kept::Elsewhere(None) => speech.say_with_args("image-choice-elsewhere-unnamed", &args),
    }
}

/// Where an upload of the account is kept, as seen from the project the dialog is opened in.
fn kept_of(kept: Option<&str>, kept_name: Option<String>, here: &str) -> Kept {
    match kept {
        None => Kept::Own,
        Some(kept) if kept == here => Kept::Here,
        Some(_) => Kept::Elsewhere(kept_name),
    }
}

pub(super) async fn page_of(
    whose: Whose,
    of_type: AssetType,
    project: &str,
    after: Option<&str>,
) -> Result<Page<Offered>, ApiError> {
    match whose {
        Whose::Project => {
            let page = service::assets_in(project, Some(of_type), after).await?;
            let offered = page
                .items
                .into_iter()
                .map(|asset| Offered {
                    id: asset.id,
                    uploaded_at: asset.uploaded_at,
                    kept: Kept::Here,
                    project: Some(project.to_owned()),
                })
                .collect();

            Ok(Page {
                items: offered,
                next: page.next,
            })
        }
        Whose::Mine => {
            let page = service::uploads(UploadsSorted::Newest, Some(of_type), after).await?;
            let offered = page
                .items
                .into_iter()
                .map(|upload| Offered {
                    kept: crate::assets::choosing::offered::kept_of(
                        upload.project.as_deref(),
                        upload.project_name,
                        project,
                    ),
                    project: upload.project,
                    id: upload.id,
                    uploaded_at: upload.uploaded_at,
                })
                .collect();

            Ok(Page {
                items: offered,
                next: page.next,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::service::Purpose;
    use crate::scenes::model::SceneId;

    #[test]
    fn an_upload_without_a_project_is_the_account_own() {
        // expect:
        assert_eq!(
            crate::assets::choosing::offered::kept_of(None, None, "project_1"),
            Kept::Own
        );
    }

    #[test]
    fn an_upload_of_the_project_open_is_kept_here() {
        // expect:
        assert_eq!(
            crate::assets::choosing::offered::kept_of(
                Some("project_1"),
                Some("Book".to_owned()),
                "project_1"
            ),
            Kept::Here
        );
    }

    #[test]
    fn an_upload_of_another_project_is_kept_elsewhere_under_its_name() {
        // when:
        let kept = crate::assets::choosing::offered::kept_of(
            Some("project_2"),
            Some("Other book".to_owned()),
            "project_1",
        );

        // then:
        assert_eq!(kept, Kept::Elsewhere(Some("Other book".to_owned())));
    }

    #[test]
    fn only_a_use_by_a_reading_copy_counts_as_one_in_a_reading_copy() {
        // given:
        let by_a_scene = Use {
            purpose: Purpose::SceneImage,
            by: Holder::Scene(SceneId::from("scene_1".to_owned())),
        };
        let by_a_reading_copy = Use {
            purpose: Purpose::SceneImage,
            by: Holder::ReadingCopy("copy_1".to_owned()),
        };

        // expect:
        assert!(!crate::assets::choosing::offered::used_in_a_reading_copy(
            std::slice::from_ref(&by_a_scene)
        ));
        // and:
        assert!(crate::assets::choosing::offered::used_in_a_reading_copy(&[
            by_a_scene,
            by_a_reading_copy
        ]));
    }
}
