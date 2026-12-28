use authorizing::Act;
use eventsourcing::{AccountId, Agent, AggregateId, Standing};
use throttling::{Admission, Allowance};
use transacting::Transaction;

use crate::asset::{Asset, AssetCommand, Owner, ProjectLink};
use crate::assets::AssetsCore;
use crate::catalog::AssetSummary;
use crate::contents::Piece;
use crate::error::AssetsError;
use crate::id::AssetId;
use crate::images::Prepared;
use crate::limits::Counted;
use crate::preparing;

/// How many images one account may upload or copy in each stretch of time, unless the operator
/// says otherwise, so that an account taken over cannot keep the instance busy preparing images.
pub const UPLOADING_ALLOWED: Allowance = Allowance::hourly(100);

/// What the uploads and copies are counted under, for each account and stretch of time.
pub(crate) const UPLOADING: &str = "uploading-assets";

/// Whose bounds an upload counts against, besides the installation:
/// the uploading account's, if an account uploads, and the project's it goes into, if it goes into one.
struct CountedAgainst {
    uploader: Option<AccountId>,
    project: Option<ProjectLink>,
}

impl CountedAgainst {
    fn of(owner: &Owner, agent: &Agent) -> Self {
        Self {
            uploader: match agent {
                Agent::Account(account) => Some(account.clone()),
                _ => None,
            },
            project: match owner {
                Owner::Project(project) => Some(project.clone()),
                Owner::Account(_) => None,
            },
        }
    }

    fn counted(&self) -> Counted {
        Counted {
            by_an_account: self.uploader.is_some(),
            into_a_project: self.project.is_some(),
        }
    }
}

impl AssetsCore {
    /// Uploads an image into a project.
    /// The agent must be allowed to write in the project.
    /// An upload larger than the upload limit is refused before anything is made from it.
    /// The image is prepared outside the async runtime, and its pieces are stored.
    /// It is recorded as uploaded only if it fits every limit it counts against.
    /// Those limits are checked before any piece is stored, and again in the transaction that records the upload.
    pub async fn upload_into(
        &self,
        project: &str,
        uploaded: Vec<u8>,
        agent: &Agent,
    ) -> Result<(AssetId, Standing<Asset>), AssetsError> {
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Write, &project, || AssetsError::ProjectNotThere)
            .await?;

        self.upload(Owner::Project(project), uploaded, agent).await
    }

    /// Uploads an image as the uploading account's own, like its picture.
    /// It counts only against the installation's and the account's limits.
    /// It is refused if nobody is signed in, which is always the case without accounts.
    pub async fn upload_as_own(
        &self,
        uploaded: Vec<u8>,
        agent: &Agent,
    ) -> Result<(AssetId, Standing<Asset>), AssetsError> {
        let Agent::Account(account) = agent else {
            return Err(AssetsError::NoAccount);
        };

        self.upload(Owner::Account(account.clone()), uploaded, agent)
            .await
    }

    /// Copies an image into a project, so the project holds it as its own.
    /// The agent must be allowed to see the image and to write in the project.
    /// The copy is made from the image's original as an upload would be, and counts against the same limits.
    pub async fn copy_into(
        &self,
        id: &str,
        project: &str,
        agent: &Agent,
    ) -> Result<(AssetId, Standing<Asset>), AssetsError> {
        let id: AssetId = id.parse()?;
        self.seen_by(&id, agent).await?;
        let project = ProjectLink::from(project);
        self.assert_may(agent, Act::Write, &project, || AssetsError::ProjectNotThere)
            .await?;
        let original = self
            .contents
            .read(&id, Piece::Original)
            .await?
            .ok_or(AssetsError::ContentsMissing)?;

        self.upload(Owner::Project(project), original, agent).await
    }

    /// Prepares an upload, stores its pieces, and records it as uploaded.
    ///
    /// The limits are checked once before any piece is stored, so an upload that cannot fit stores nothing at all.
    /// They are checked again in the transaction that records the upload,
    /// because another upload may have taken the room in between.
    async fn upload(
        &self,
        owner: Owner,
        uploaded: Vec<u8>,
        agent: &Agent,
    ) -> Result<(AssetId, Standing<Asset>), AssetsError> {
        self.assert_within_upload_limit(uploaded.len() as u64)?;
        self.assert_may_upload_another(agent).await?;

        let images = self.images.clone();
        let prepared = preparing::aside(move || images.prepared(&uploaded)).await?;
        let counted_against = CountedAgainst::of(&owner, agent);
        let total_size = prepared.total_size();
        transacting::retrying!(&*self.transactions, |transaction| {
            self.assert_within_limits(transaction, &counted_against, total_size)
                .await
        })?;

        let id = AssetId::generate(self.clock.now());
        if let Err(failed) = self.store_pieces(&id, &prepared).await {
            self.contents.forget(&id).await?;
            return Err(failed);
        }

        if let Err(refused) = self
            .record_upload(&id, owner, &counted_against, prepared, agent)
            .await
        {
            self.contents.forget(&id).await?;
            return Err(refused);
        }

        Ok((id, self.events.latest(None, &AggregateId::from(&id)).await?))
    }

    /// Counts one upload or copy by an account, and holds it back once it added its images of the hour.
    /// Nobody else uploads often enough to be counted.
    async fn assert_may_upload_another(&self, agent: &Agent) -> Result<(), AssetsError> {
        let Agent::Account(account) = agent else {
            return Ok(());
        };
        match self
            .uploading
            .admit_about(account.as_str(), self.clock.now())
            .await?
        {
            Admission::Admitted => Ok(()),
            Admission::Wait(wait) => Err(AssetsError::TooOften { wait }),
        }
    }

    /// Refuses an upload of more bytes than the limit on a single upload.
    fn assert_within_upload_limit(&self, size: u64) -> Result<(), AssetsError> {
        if let Some(limit) = self.limits.on_the_upload()
            && !limit.takes(size)
        {
            return Err(AssetsError::LimitReached(limit));
        }

        Ok(())
    }

    /// Refuses an upload of this many bytes if it would pass a limit, as the catalog stands in this transaction.
    /// The installation's limit is checked first.
    async fn assert_within_limits(
        &self,
        transaction: &mut Transaction,
        counted_against: &CountedAgainst,
        adding: u64,
    ) -> Result<(), AssetsError> {
        let uploader = counted_against.uploader.as_ref();
        let usage = self
            .catalog
            .usage_within(transaction, uploader, counted_against.project.as_ref())
            .await?;
        let limits = self.limits_of(transaction, uploader).await?;

        match crate::limits::first_passed(
            limits.on_what_is_kept(usage, counted_against.counted()),
            adding,
        ) {
            Some(limit) => Err(AssetsError::LimitReached(limit)),
            None => Ok(()),
        }
    }

    async fn store_pieces(&self, id: &AssetId, prepared: &Prepared) -> Result<(), AssetsError> {
        self.contents
            .keep(id, Piece::Original, &prepared.original)
            .await?;
        for (width, bytes) in &prepared.variants {
            self.contents.keep(id, Piece::Width(*width), bytes).await?;
        }

        Ok(())
    }

    async fn record_upload(
        &self,
        id: &AssetId,
        owner: Owner,
        counted_against: &CountedAgainst,
        prepared: Prepared,
        agent: &Agent,
    ) -> Result<(), AssetsError> {
        let total_size = prepared.total_size();

        transacting::retrying!(&*self.transactions, |transaction| {
            self.assert_within_limits(transaction, counted_against, total_size)
                .await?;
            self.events
                .begin(
                    transaction,
                    &AggregateId::from(id),
                    AssetCommand::Upload {
                        owner: owner.clone(),
                        image: prepared.image.clone(),
                        total_size,
                    },
                    agent,
                )
                .await?;
            self.catalog
                .remember(
                    transaction,
                    &AssetSummary {
                        id: *id,
                        owner: owner.clone(),
                        uploader: counted_against.uploader.clone(),
                        format: prepared.image.format,
                        width: prepared.image.width,
                        height: prepared.image.height,
                        original_size: prepared.image.original_size,
                        total_size,
                        uploaded_at: self.clock.now(),
                    },
                )
                .await?;

            Ok::<_, AssetsError>(())
        })
    }
}
