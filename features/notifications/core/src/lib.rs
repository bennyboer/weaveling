mod catalog;
mod error;
mod id;
mod mailing;
mod notice;
mod notice_mail;
mod notifications;
mod settings;

pub use accounts_support::{
    AccountLanguages, AccountPeople, AccountsError, InMemoryAccountPeople, KnownAccounts, Person,
};
pub use blocks_support::{
    Block, BlockLink, BlockedBy, BlockedFrom, BlockedSubject, HearsBlocks, KnownBlocks,
    KnownBlocksError,
};
pub use catalog::{CatalogError, NoticeCatalog, NoticeSummary, SpokenLanguage};
pub use email::{AddressDigest, AddressKey, UnsubscribeToken};
pub use error::NotificationsError;
pub use id::NoticeId;
pub use mailing::{NOTICES_TO_AN_ADDRESS_EACH_HOUR, NoticeMailing};
pub use notice::{
    About, FeedbackLink, Gone, GuestGiver, GuestInvitationLink, GuestLink, InvitationLink,
    InvitedInto, KIND, Notice, NoticeCommand, NoticeError, NoticeEvent, ProjectLink, Quote, Quoted,
    ReadingCopyLink, Recipient, Role, Sharable, Shared, Subject, SubmissionLink, Undelivered,
};
pub use notifications::{
    AccountParts, CLAIMS_HELD_AT_MOST, DISMISSED_KEPT_FOR, Names, NotificationStores,
    NotificationsCore, OPEN_LISTED_AT_MOST, ProjectParts, UNDISMISSED_KEPT_FOR,
};
pub use projects_support::{
    HearsProjects, InMemoryKnownProjects, KnownProjects, ProjectNames, ProjectsError,
};
pub use settings::{
    Channel, Channels, NoticeKind, NotificationSettings, SETTINGS_KIND, SettingsCommand,
    SettingsError, SettingsEvent,
};
