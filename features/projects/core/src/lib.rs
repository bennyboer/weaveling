mod catalog;
mod details;
mod error;
mod id;
mod name;
mod project;
mod projects;
mod purging;
mod service;

#[cfg(test)]
mod project_tests;

pub use catalog::{CatalogError, ProjectCatalog, ProjectSummary};
pub use details::{
    InvalidProjectDescription, InvalidQuotationMarks, InvalidWorkLanguage, ProjectDescription,
    ProjectDetails, QuotationMarks, WorkLanguage,
};
pub use error::ProjectsError;
pub use id::ProjectId;
pub use name::{InvalidProjectName, ProjectName};
pub use project::{KIND, Project, ProjectCommand, ProjectError, ProjectEvent};
pub use projects::{PROJECTS_PER_ACCOUNT, ProjectStores, ProjectsCore, STARTING_PROJECTS_ALLOWED};
pub use service::RawDetails;
