mod catalog;
mod details;
mod error;
mod id;
mod name;
mod project;
mod projects;
mod service;

#[cfg(test)]
mod project_tests;

pub use catalog::{CatalogError, ProjectCatalog, ProjectSummary};
pub use details::{
    BookLanguage, InvalidBookLanguage, InvalidProjectDescription, InvalidQuotationMarks,
    ProjectDescription, ProjectDetails, QuotationMarks,
};
pub use error::ProjectsError;
pub use id::ProjectId;
pub use name::{InvalidProjectName, ProjectName};
pub use project::{KIND, Project, ProjectCommand, ProjectError, ProjectEvent};
pub use projects::{
    KEPT_IN_THE_TRASH_FOR, PROJECTS_PER_ACCOUNT, ProjectStores, ProjectsCore,
    STARTING_PROJECTS_ALLOWED,
};
pub use service::RawDetails;
