use leptos::html::Input;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, ev, html};
use time::OffsetDateTime;
use wasm_bindgen::JsCast;
use web_sys::{AbortController, AbortSignal, File, HtmlInputElement};

use crate::assets::choosing::model::{Kept, Offered};
use crate::assets::model::{AssetId, ProjectUploads};
use crate::assets::service;
use crate::projects::model::ProjectId;
use crate::shared::networking::paged::Paged;
use crate::shared::networking::problem;
use crate::shared::networking::problem::Refused;
use crate::speech::Speech;

/// The image types that may be uploaded from the dialog.
const ACCEPTED: &str = "image/jpeg,image/png,image/gif,image/webp";

/// A file uploaded from the dialog: its name, how far it got, and why it was refused, if it was.
#[derive(Clone, Copy)]
pub(super) struct Sending {
    pub(super) key: u32,
    name: StoredValue<String>,
    done: RwSignal<f64>,
    refused: Refused,
}

/// Aborts every upload of the dialog when the dialog goes, so nothing arrives unseen.
pub(super) struct Halting(Option<AbortController>);

impl Halting {
    pub(super) fn new() -> Self {
        Self(AbortController::new().ok())
    }

    pub(super) fn signal(&self) -> Option<AbortSignal> {
        self.0.as_ref().map(AbortController::signal)
    }
}

impl Drop for Halting {
    fn drop(&mut self) {
        if let Some(controller) = &self.0 {
            controller.abort();
        }
    }
}

/// The files uploaded from the dialog into the project, each shown in the grid with how far it got
/// until it is offered like any other asset of the project, and the hidden field that picks them.
#[derive(Clone, Copy)]
pub(super) struct Uploads {
    project: StoredValue<ProjectId>,
    offered: Paged<Offered>,
    halting: StoredValue<Halting, LocalStorage>,
    pub(super) sending: RwSignal<Vec<Sending>>,
    counted: StoredValue<u32>,
    picking: NodeRef<Input>,
    speech: Speech,
}

impl Uploads {
    /// Uploads into the project, offering what was uploaded among `offered`,
    /// and stopping once `halting` goes.
    pub(super) fn into_project(
        project: StoredValue<ProjectId>,
        offered: Paged<Offered>,
        halting: StoredValue<Halting, LocalStorage>,
        speech: Speech,
    ) -> Self {
        Self {
            project,
            offered,
            halting,
            sending: RwSignal::new(Vec::new()),
            counted: StoredValue::new(0),
            picking: NodeRef::new(),
            speech,
        }
    }

    /// Opens the picker for the files to upload.
    pub(super) fn pick(self) {
        if let Some(input) = self.picking.get_untracked() {
            input.click();
        }
    }

    /// Uploads files into the project, each shown first in the grid with how far it got.
    /// An uploaded file is offered like any other asset of the project; a refused one says why until dismissed.
    fn take(self, files: Vec<File>) {
        let tiles: Vec<Sending> = files
            .iter()
            .map(|file| {
                self.counted.update_value(|counted| *counted += 1);
                Sending {
                    key: self.counted.get_value(),
                    name: StoredValue::new(file.name()),
                    done: RwSignal::new(0.0),
                    refused: Refused::new(),
                }
            })
            .collect();
        self.sending
            .update(|sending| _ = sending.splice(0..0, tiles.iter().copied()));
        let Some(halted) = self.halting.with_value(Halting::signal) else {
            return;
        };
        let project = self.project.get_value().to_string();
        let progressing = tiles.clone();
        spawn_local(async move {
            service::upload_each_into(ProjectUploads {
                project,
                files,
                halted: Some(halted),
                progressed: move |nth, fraction| {
                    progressing[nth].done.try_set(fraction);
                },
                finished: |nth, told| match told {
                    Ok(id) => self.uploaded(tiles[nth].key, AssetId::from(id)),
                    Err(failure) => {
                        tiles[nth].refused.tell(failure);
                    }
                },
            })
            .await;
        });
    }

    /// Offers a file uploaded first, in place of its tile showing how far it got.
    fn uploaded(self, key: u32, id: AssetId) {
        self.dismiss(key);
        self.offered.listed.update(|offered| {
            offered.insert(
                0,
                Offered {
                    id,
                    uploaded_at: OffsetDateTime::now_utc(),
                    kept: Kept::Here,
                    project: Some(self.project.get_value()),
                },
            );
        });
    }

    fn dismiss(self, key: u32) {
        self.sending
            .update(|sending| sending.retain(|other| other.key != key));
    }

    /// The hidden field that picks the files to upload.
    pub(super) fn picker(self) -> impl IntoView {
        html::input()
            .node_ref(self.picking)
            .r#type("file")
            .class("visually-hidden")
            .attr("accept", ACCEPTED)
            .attr("multiple", true)
            .attr("tabindex", "-1")
            .attr("aria-hidden", "true")
            .on(ev::change, move |event| {
                let Some(input) = event
                    .target()
                    .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let files: Vec<File> = input
                    .files()
                    .map(|files| {
                        (0..files.length())
                            .filter_map(|nth| files.get(nth))
                            .collect()
                    })
                    .unwrap_or_default();
                input.set_value("");
                self.take(files);
            })
    }

    /// The tile of a file being uploaded: how far it got, or why it was refused.
    pub(super) fn tile(self, shown: Sending) -> impl IntoView {
        let speech = self.speech;
        let name = shown.name.get_value();
        let uploading = speech.say_with("image-uploading", &[("name", name.as_str().into())]);

        html::li().child(
            html::div()
                .class("image-sending")
                .class(("refused", move || shown.refused.any()))
                .child((
                    html::span().class("sending-name").child(name),
                    move || match shown.refused.failure() {
                        None => html::div()
                            .class("sending-bar")
                            .role("progressbar")
                            .attr("aria-label", uploading.clone())
                            .attr("aria-valuemin", "0")
                            .attr("aria-valuemax", "100")
                            .attr("aria-valuenow", move || {
                                (shown.done.get() * 100.0).round().to_string()
                            })
                            .style(("--done", move || format!("{}%", shown.done.get() * 100.0)))
                            .into_any(),
                        Some(failure) => (
                            html::span()
                                .class("sending-refused")
                                .role("alert")
                                .child(problem::worded(&failure, speech)),
                            html::button()
                                .r#type("button")
                                .class("dismiss")
                                .attr("aria-label", move || speech.say("problem-dismiss"))
                                .on(ev::click, move |_| self.dismiss(shown.key))
                                .child("×"),
                        )
                            .into_any(),
                    },
                )),
        )
    }
}
