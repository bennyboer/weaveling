use crate::projects::model::{DescribedProject, Project, ProjectDetails, TrashedProject};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::working_copy;

const SUBJECT: &str = "project";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Rename {
        name: String,
    },
    ChangeDetails {
        details: ProjectDetails,
        seen: ProjectDetails,
    },
    Trash,
    Restore,
}

impl working_copy::Intent<Project> for Intent {
    fn lay_over(&self, on: &mut Project) {
        match self {
            Self::Rename { name } => on.name = name.clone(),
            Self::Trash => on.trashed = true,
            Self::ChangeDetails { .. } | Self::Restore => {}
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        self.outright_after(earlier)
    }
}

impl working_copy::Intent<DescribedProject> for Intent {
    fn lay_over(&self, on: &mut DescribedProject) {
        match self {
            Self::Rename { name } => on.name = name.clone(),
            Self::ChangeDetails { details, .. } => on.details = details.clone(),
            Self::Trash | Self::Restore => {}
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        self.outright_after(earlier)
    }

    fn still_fits(&self, on: &DescribedProject) -> Result<(), ApiError> {
        if let Self::ChangeDetails { seen, .. } = self
            && *seen != on.details
        {
            return Err(ApiError::Outdated(SUBJECT));
        }

        Ok(())
    }
}

impl working_copy::Intent<TrashedProject> for Intent {
    fn lay_over(&self, on: &mut TrashedProject) {
        if let Self::Restore = self {
            on.restored = true;
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        self.outright_after(earlier)
    }
}

impl Intent {
    pub(super) fn outright_after(&self, earlier: &Self) -> Option<Self> {
        match (self, earlier) {
            (Self::Rename { .. }, Self::Rename { .. }) => Some(self.clone()),
            (Self::ChangeDetails { details, .. }, Self::ChangeDetails { seen, .. }) => {
                Some(Self::ChangeDetails {
                    details: details.clone(),
                    seen: seen.clone(),
                })
            }
            _ => None,
        }
    }
}
