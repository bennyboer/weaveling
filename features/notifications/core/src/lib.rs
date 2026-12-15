mod address_key;
mod catalog;
mod error;
mod id;
mod kept_blocks;
mod mailing;
mod notice;
mod notice_mail;
mod notifications;
mod settings;
mod unsubscription;

pub use address_key::{AddressKeys, UnsubscribeToken};
pub use addresses::{AddressDigest, AddressKey};
pub use catalog::{
    CatalogError, NoticeCatalog, NoticeSummary, Person, ProjectName, SpokenLanguage,
};
pub use error::NotificationsError;
pub use id::NoticeId;
pub use kept_blocks::{Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, KeptBlocks};
pub use mailing::NoticeMailing;
pub use notice::{
    About, FeedbackLink, GuestInvitationLink, InvitationLink, InvitedInto, KIND, Notice,
    NoticeCommand, NoticeError, NoticeEvent, ProjectLink, Quote, Quoted, ReadingCopyLink,
    Recipient, Role, Sharable, Shared, Subject,
};
pub use notifications::{
    DISMISSED_KEPT_FOR, Names, NotificationsCore, RESUBSCRIBED_KEPT_FOR, UNDISMISSED_KEPT_FOR,
};
pub use settings::{
    Channel, Channels, NoticeKind, NotificationSettings, SETTINGS_KIND, SettingsCommand,
    SettingsError, SettingsEvent,
};
pub use unsubscription::{
    UNSUBSCRIPTION_KIND, Unsubscription, UnsubscriptionCommand, UnsubscriptionEvent,
};
