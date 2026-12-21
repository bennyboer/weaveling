use std::collections::BTreeSet;

use eventsourcing::{AccountId, AggregateId, Version};
use time::OffsetDateTime;
use transacting::Transaction;

use crate::asset::{Owner, ProjectLink};
use crate::assets::AssetsCore;
use crate::assets::guests;
use crate::error::AssetsError;
use crate::id::AssetId;
use crate::uses::{Holder, LAST_VERSION, Purpose, ReadingCopyLink, SceneLink};

/// A reading copy as the readings told it made: the copy, its project, the assets it shows,
/// until when it is open, and the copy's version.
pub struct ReadingCopyMade<'a> {
    pub copy: &'a ReadingCopyLink,
    pub project: &'a ProjectLink,
    pub assets: &'a [String],
    pub open_until: Option<OffsetDateTime>,
    pub version: Version,
}

impl AssetsCore {
    /// Records an account's new picture, as the accounts feature reported it at a version.
    ///
    /// Only an image of the account's own can be its picture. Any other id is not recorded,
    /// and the account then shows no picture as far as the assets feature is concerned.
    /// `dropping` is the picture shown before, given only when the account asked for it to be deleted.
    /// It is deleted if it is the account's own and nothing uses it any more.
    /// Its stored bytes are removed later, by the chore that removes stray contents.
    pub async fn remember_picture(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        picture: &str,
        dropping: Option<&str>,
    ) -> Result<(), AssetsError> {
        let own = Owner::Account(account.clone());
        let holder = Holder::Account(account.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            let shown: BTreeSet<AssetId> = self
                .image_of(transaction, &own, picture)
                .await?
                .into_iter()
                .collect();
            let dropped = match dropping {
                Some(previous) => self.image_of(transaction, &own, previous).await?,
                None => None,
            };
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::AccountPicture,
                    &holder,
                    &shown,
                    version,
                    self.clock.now(),
                )
                .await?;
            if let Some(previous) = dropped {
                self.delete_if_unused(transaction, &previous).await?;
            }

            Ok::<_, AssetsError>(())
        })
    }

    /// Records that an account shows no picture any more, as the accounts feature reported it at a version.
    /// `dropping` is the picture shown until now, given only when the account asked for it to be deleted.
    /// It is deleted if it is the account's own and nothing uses it any more.
    pub async fn forget_picture(
        &self,
        within: Option<&mut Transaction>,
        account: &AccountId,
        version: Version,
        dropping: Option<&str>,
    ) -> Result<(), AssetsError> {
        let holder = Holder::Account(account.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            let dropped = match dropping {
                Some(picture) => {
                    self.image_of(transaction, &Owner::Account(account.clone()), picture)
                        .await?
                }
                None => None,
            };
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::AccountPicture,
                    &holder,
                    &BTreeSet::new(),
                    version,
                    self.clock.now(),
                )
                .await?;
            if let Some(picture) = dropped {
                self.delete_if_unused(transaction, &picture).await?;
            }

            Ok::<_, AssetsError>(())
        })
    }

    /// Records which assets a scene holds, as the scenes feature reported it at a version of the scene's prose.
    ///
    /// Only the images of the scene's own project are kept as its uses. Any other id is not recorded,
    /// so a scene cannot keep an image of another project, or an account's own image, from being deleted.
    pub async fn remember_scene_uses(
        &self,
        within: Option<&mut Transaction>,
        scene: &SceneLink,
        project: &ProjectLink,
        assets: &[String],
        version: Version,
    ) -> Result<(), AssetsError> {
        let owner = Owner::Project(project.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            let mut held = BTreeSet::new();
            for asset in assets {
                if let Some(image) = self.image_of(transaction, &owner, asset).await? {
                    held.insert(image);
                }
            }
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::SceneImage,
                    &Holder::Scene(scene.clone()),
                    &held,
                    version,
                    self.clock.now(),
                )
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Ends the uses of a deleted scene's images for good.
    /// The tombstone laid at `at` keeps any later report about the scene from bringing them back.
    pub async fn end_scene_uses(
        &self,
        within: Option<&mut Transaction>,
        scene: &SceneLink,
        at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::SceneImage,
                    &Holder::Scene(scene.clone()),
                    &BTreeSet::new(),
                    LAST_VERSION,
                    at,
                )
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Records which of its project's images a reading copy shows, and until when it is open,
    /// as the readings told it made at a version.
    pub async fn remember_reading_copy_uses(
        &self,
        within: Option<&mut Transaction>,
        made: ReadingCopyMade<'_>,
    ) -> Result<(), AssetsError> {
        let owner = Owner::Project(made.project.clone());

        transacting::joining!(&*self.transactions, within, |transaction| {
            let mut shown = BTreeSet::new();
            for asset in made.assets {
                if let Some(image) = self.image_of(transaction, &owner, asset).await? {
                    shown.insert(image);
                }
            }
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::ReadingCopyImage,
                    &Holder::ReadingCopy(made.copy.clone()),
                    &shown,
                    made.version,
                    self.clock.now(),
                )
                .await?;
            self.uses
                .keep_reading_copy(transaction, made.copy, made.open_until, made.version)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Records until when a reading copy is open, as the readings told it extended at a version.
    pub async fn remember_reading_copy_open_until(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        open_until: Option<OffsetDateTime>,
        version: Version,
    ) -> Result<(), AssetsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.uses
                .keep_reading_copy(transaction, copy, open_until, version)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Ends the uses of a deleted reading copy's images for good, and forgets who was let in to it.
    /// The tombstones laid at `at` keep a late report of the copy made, or of a guest joining it, from bringing them back.
    pub async fn forget_reading_copy(
        &self,
        within: Option<&mut Transaction>,
        copy: &ReadingCopyLink,
        at: OffsetDateTime,
    ) -> Result<(), AssetsError> {
        transacting::joining!(&*self.transactions, within, |transaction| {
            self.uses
                .keep_uses(
                    transaction,
                    Purpose::ReadingCopyImage,
                    &Holder::ReadingCopy(copy.clone()),
                    &BTreeSet::new(),
                    LAST_VERSION,
                    at,
                )
                .await?;
            self.uses.forget_reading_copy(transaction, copy).await?;
            self.guest_access
                .subject_gone(transaction, &guests::as_subject(copy), at)
                .await?;

            Ok::<_, AssetsError>(())
        })
    }

    /// Returns the asset with this id if it is an image of this owner that is not deleted.
    async fn image_of(
        &self,
        transaction: &mut Transaction,
        owner: &Owner,
        id: &str,
    ) -> Result<Option<AssetId>, AssetsError> {
        let Ok(id) = id.parse::<AssetId>() else {
            return Ok(None);
        };
        let Some(standing) = self
            .events
            .latest_if_any(Some(&mut *transaction), &AggregateId::from(&id))
            .await?
        else {
            return Ok(None);
        };

        Ok((!standing.state.is_deleted() && standing.state.owner() == owner).then_some(id))
    }
}
