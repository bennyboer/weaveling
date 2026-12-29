use appearances_core::{AssetLink, IdeaLink, Place, ProjectLink, SceneLink, SectionLink, Subject};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{Appearances, InMemoryAppearanceCatalog, Seen, Trashing};

#[derive(Serialize, Deserialize)]
struct Written {
    seen: Vec<WrittenSeen>,
    projects: Vec<WrittenProject>,
    projects_gone: Vec<WrittenSubject>,
    place_projects: Vec<WrittenPlaceProject>,
    assets_told: Vec<WrittenAssetsTold>,
    trashing: Vec<WrittenTrashing>,
}

#[derive(Serialize, Deserialize)]
struct WrittenTrashing {
    place: WrittenPlace,
    in_the_trash: bool,
    version: u64,
}

#[derive(Serialize, Deserialize)]
struct WrittenSeen {
    subject: WrittenSubject,
    place: WrittenPlace,
    version: u64,
    present: bool,
}

#[derive(Serialize, Deserialize)]
struct WrittenProject {
    subject: WrittenSubject,
    project: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenPlaceProject {
    place: WrittenPlace,
    project: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenAssetsTold {
    place: WrittenPlace,
    version: u64,
}

#[derive(Serialize, Deserialize)]
enum WrittenSubject {
    Idea(String),
    Asset(String),
}

#[derive(Serialize, Deserialize)]
enum WrittenPlace {
    Scene(String),
    Section(String),
}

/// Where each idea and asset appears or no longer does, at which version,
/// the projects of subjects and places, those of subjects gone, the versions assets were told at,
/// and whether each place lies in the trash.
/// The tombstones of what was forgotten are written by the feature's tombstones.
impl Snapshotted for InMemoryAppearanceCatalog {
    fn held(&self) -> Value {
        let appearances = self.read();
        let written = Written {
            seen: appearances
                .seen
                .iter()
                .map(|((subject, place), seen)| WrittenSeen {
                    subject: written_subject(subject),
                    place: written_place(place),
                    version: seen.version,
                    present: seen.present,
                })
                .collect(),
            projects: appearances
                .projects
                .iter()
                .map(|(subject, project)| WrittenProject {
                    subject: written_subject(subject),
                    project: project.as_str().to_owned(),
                })
                .collect(),
            projects_gone: appearances
                .projects_gone
                .iter()
                .map(written_subject)
                .collect(),
            place_projects: appearances
                .place_projects
                .iter()
                .map(|(place, project)| WrittenPlaceProject {
                    place: written_place(place),
                    project: project.as_str().to_owned(),
                })
                .collect(),
            assets_told: appearances
                .assets_told
                .iter()
                .map(|(place, version)| WrittenAssetsTold {
                    place: written_place(place),
                    version: *version,
                })
                .collect(),
            trashing: appearances
                .trashing
                .iter()
                .map(|(place, trashing)| WrittenTrashing {
                    place: written_place(place),
                    in_the_trash: trashing.in_the_trash,
                    version: trashing.version,
                })
                .collect(),
        };

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let appearances = Appearances {
            seen: written
                .seen
                .into_iter()
                .map(|each| {
                    (
                        (subject_of(each.subject), place_of(each.place)),
                        Seen {
                            version: each.version,
                            present: each.present,
                        },
                    )
                })
                .collect(),
            projects: written
                .projects
                .into_iter()
                .map(|each| (subject_of(each.subject), ProjectLink::from(each.project)))
                .collect(),
            projects_gone: written.projects_gone.into_iter().map(subject_of).collect(),
            place_projects: written
                .place_projects
                .into_iter()
                .map(|each| (place_of(each.place), ProjectLink::from(each.project)))
                .collect(),
            assets_told: written
                .assets_told
                .into_iter()
                .map(|each| (place_of(each.place), each.version))
                .collect(),
            trashing: written
                .trashing
                .into_iter()
                .map(|each| {
                    (
                        place_of(each.place),
                        Trashing {
                            in_the_trash: each.in_the_trash,
                            version: each.version,
                        },
                    )
                })
                .collect(),
        };
        *self.write() = appearances;

        Ok(())
    }
}

fn written_subject(subject: &Subject) -> WrittenSubject {
    match subject {
        Subject::Idea(idea) => WrittenSubject::Idea(idea.as_str().to_owned()),
        Subject::Asset(asset) => WrittenSubject::Asset(asset.as_str().to_owned()),
    }
}

fn subject_of(written: WrittenSubject) -> Subject {
    match written {
        WrittenSubject::Idea(idea) => Subject::Idea(IdeaLink::from(idea)),
        WrittenSubject::Asset(asset) => Subject::Asset(AssetLink::from(asset)),
    }
}

fn written_place(place: &Place) -> WrittenPlace {
    match place {
        Place::Scene(scene) => WrittenPlace::Scene(scene.as_str().to_owned()),
        Place::Section(section) => WrittenPlace::Section(section.as_str().to_owned()),
    }
}

fn place_of(written: WrittenPlace) -> Place {
    match written {
        WrittenPlace::Scene(scene) => Place::Scene(SceneLink::from(scene)),
        WrittenPlace::Section(section) => Place::Section(SectionLink::from(section)),
    }
}
