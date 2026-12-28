use std::fmt::{self, Display, Formatter};

use eventsourcing::{
    AccountId, Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event,
    EventMetadata, EventName, Version,
};
use thiserror::Error;
use time::OffsetDateTime;

use crate::id::AssetId;

pub const KIND: AggregateType = AggregateType::of("asset");

impl From<&AssetId> for AggregateId {
    fn from(id: &AssetId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const UPLOADED: EventName = EventName::of("UPLOADED");
const DELETED: EventName = EventName::of("DELETED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

/// Whom an asset belongs to: a project or an account.
/// A project's asset is seen by those who may read the project.
/// An account's asset is seen by those who share a project with the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Project(ProjectLink),
    Account(AccountId),
}

/// The format of the original image, recognized from its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Gif,
    Webp,
}

/// What kind of asset something is, as the first part of its media type says: `image` of `image/png`.
/// A listing may be asked for one type alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetType {
    Image,
}

/// What is known of an image as it was uploaded: its format, its size, and the widths its variants were made in.
/// The size is that of the original as it is kept, turned upright and without what its camera wrote.
/// An animated image is a GIF of more than one frame. It keeps moving in its original and in its variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub original_size: u64,
    pub variants: Vec<u32>,
    pub animated: bool,
}

impl ImageInfo {
    /// Returns the media type the variants are handed out in.
    /// The variants of an animated image are GIFs, so they keep moving.
    /// Those of any other image are WebP.
    pub fn variants_content_type(&self) -> &'static str {
        if self.animated {
            Format::Gif.content_type()
        } else {
            Format::Webp.content_type()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetCommand {
    Upload {
        owner: Owner,
        image: ImageInfo,
        total_size: u64,
    },
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssetEvent {
    Uploaded {
        owner: Owner,
        image: ImageInfo,
        total_size: u64,
    },
    Deleted,
    Snapshotted {
        owner: Owner,
        image: ImageInfo,
        total_size: u64,
        uploaded_at: OffsetDateTime,
        deleted_at: Option<OffsetDateTime>,
    },
}

/// A file that Weaveling stores and that is not text. For now it is always an image.
/// It holds its owner, the image, and all bytes stored for it, the original and its variants.
/// These bytes count against the installation's limit.
/// Personal data: who uploaded it, and the account that owns its own images.
/// The image itself may show a person.
/// Kept so the image can be shown wherever it is used.
/// Cleaned up: someone deletes it, or an account drops it as its picture.
/// `assets-sweep-deleted-owner` deletes every asset of a deleted project or account.
/// An upload into a project stays when its uploader's account is deleted.
/// `forget-ended-assets` forgets its events, and with them who uploaded it, 90 days after it was deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    owner: Owner,
    image: ImageInfo,
    total_size: u64,
    uploaded_at: OffsetDateTime,
    deleted_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AssetError {
    #[error("an asset is uploaded once")]
    AlreadyUploaded,
    #[error("an asset must be uploaded before anything is done with it")]
    NotUploadedYet,
    #[error("the asset was deleted")]
    Deleted,
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ProjectLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Format {
    pub const EVERY: [Format; 4] = [Format::Jpeg, Format::Png, Format::Gif, Format::Webp];

    pub fn asset_type(self) -> AssetType {
        match self {
            Self::Jpeg | Self::Png | Self::Gif | Self::Webp => AssetType::Image,
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Gif => "image/gif",
            Self::Webp => "image/webp",
        }
    }
}

impl Asset {
    pub fn owner(&self) -> &Owner {
        &self.owner
    }

    pub fn image(&self) -> &ImageInfo {
        &self.image
    }

    pub fn total_size(&self) -> u64 {
        self.total_size
    }

    pub fn uploaded_at(&self) -> OffsetDateTime {
        self.uploaded_at
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn deleted_at(&self) -> Option<OffsetDateTime> {
        self.deleted_at
    }
}

impl Event for AssetEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Uploaded { .. } => UPLOADED,
            Self::Deleted => DELETED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Asset {
    type Command = AssetCommand;
    type Event = AssetEvent;
    type Error = AssetError;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        match &self.owner {
            Owner::Project(project) => {
                AggregateContext::default().with(context::PROJECT, project.to_string())
            }
            Owner::Account(_) => AggregateContext::default(),
        }
    }

    fn begin(command: AssetCommand, _agent: &Agent) -> Result<Vec<AssetEvent>, AssetError> {
        match command {
            AssetCommand::Upload {
                owner,
                image,
                total_size,
            } => Ok(vec![AssetEvent::Uploaded {
                owner,
                image,
                total_size,
            }]),
            AssetCommand::Delete => Err(AssetError::NotUploadedYet),
        }
    }

    fn from_first(event: &AssetEvent, metadata: &EventMetadata) -> Option<Self> {
        match event {
            AssetEvent::Uploaded {
                owner,
                image,
                total_size,
            } => Some(Self {
                owner: owner.clone(),
                image: image.clone(),
                total_size: *total_size,
                uploaded_at: metadata.occurred_at,
                deleted_at: None,
            }),
            AssetEvent::Snapshotted {
                owner,
                image,
                total_size,
                uploaded_at,
                deleted_at,
            } => Some(Self {
                owner: owner.clone(),
                image: image.clone(),
                total_size: *total_size,
                uploaded_at: *uploaded_at,
                deleted_at: *deleted_at,
            }),
            AssetEvent::Deleted => None,
        }
    }

    fn decide(&self, command: AssetCommand, _agent: &Agent) -> Result<Vec<AssetEvent>, AssetError> {
        match command {
            AssetCommand::Delete => {
                if self.is_deleted() {
                    return Ok(Vec::new());
                }

                Ok(vec![AssetEvent::Deleted])
            }
            AssetCommand::Upload { .. } => {
                if self.is_deleted() {
                    return Err(AssetError::Deleted);
                }

                Err(AssetError::AlreadyUploaded)
            }
        }
    }

    fn apply(&mut self, event: &AssetEvent, metadata: &EventMetadata) {
        match event {
            AssetEvent::Uploaded { .. } => {}
            AssetEvent::Deleted => self.deleted_at = Some(metadata.occurred_at),
            AssetEvent::Snapshotted {
                owner,
                image,
                total_size,
                uploaded_at,
                deleted_at,
            } => {
                self.owner = owner.clone();
                self.image = image.clone();
                self.total_size = *total_size;
                self.uploaded_at = *uploaded_at;
                self.deleted_at = *deleted_at;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.is_deleted()
    }

    fn snapshot(&self) -> AssetEvent {
        AssetEvent::Snapshotted {
            owner: self.owner.clone(),
            image: self.image.clone(),
            total_size: self.total_size,
            uploaded_at: self.uploaded_at,
            deleted_at: self.deleted_at,
        }
    }
}
