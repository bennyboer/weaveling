mod catalog;
mod error;
mod id;
mod notice;
mod notice_mail;
mod notifications;
mod settings;

pub use catalog::{CatalogError, NoticeCatalog, NoticeSummary, Person, ProjectName};
pub use error::NotificationsError;
pub use id::NoticeId;
pub use notice::{
    About, FeedbackLink, GuestInvitationLink, KIND, Notice, NoticeCommand, NoticeError,
    NoticeEvent, ProjectLink, Role, Subject,
};
pub use notifications::{DISMISSED_KEPT_FOR, Names, NotificationsCore, UNDISMISSED_KEPT_FOR};
pub use settings::{
    Channel, Channels, NoticeKind, NotificationSettings, SETTINGS_KIND, SettingsCommand,
    SettingsEvent,
};
