use std::collections::HashSet;

use leptos::html::{self, Li};
use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::A;

use crate::icons;
use crate::icons::Icon;
use crate::members::roles::Roles;
use crate::outline::dragging;
use crate::outline::dragging::Landing;
use crate::outline::in_view::{InView, LEAVES_PLACE};
use crate::outline::model::{Attachment, Section, SectionId};
use crate::outline::project_outline::ProjectOutline;
use crate::outline::row;
use crate::outline::row::{RenamedMeanwhile, Row};
use crate::route;
use crate::speech;
use crate::tray;

/// The outline page of a project: the manuscript as a tree of sections with what is placed in them,
/// and beside it the scenes and ideas waiting to be placed.
/// It keeps what is carried or hauled, what is folded and what is being edited;
/// the rows only read it and ask it to act.
#[derive(Clone, Copy)]
pub(super) struct OutlineTree {
    project: StoredValue<String>,
    /// A scene or idea picked up to be placed in a section.
    carrying: RwSignal<Option<Attachment>>,
    /// A section picked up by its grip to be moved elsewhere.
    hauling: RwSignal<Option<SectionId>>,
    landing: RwSignal<Option<Landing>>,
    /// The section a scene or idea carried is over.
    over: RwSignal<Option<SectionId>>,
    editing: RwSignal<Option<SectionId>>,
    folded: RwSignal<HashSet<SectionId>>,
    in_view: InView,
    outline: ProjectOutline,
    renamed_meanwhile: RwSignal<Option<RenamedMeanwhile>>,
    may_write: Memo<bool>,
}

const FLOCK: usize = 50;

#[component]
pub fn OutlineView(project: String) -> impl IntoView {
    OutlineTree::of_project(project).view()
}

impl OutlineTree {
    fn of_project(project: String) -> Self {
        let carrying = RwSignal::new(None);
        let hauling = RwSignal::new(None);
        let in_view = InView::around_the_window(Signal::derive(move || {
            carrying.with(Option::is_some) || hauling.with(Option::is_some)
        }));
        on_cleanup(move || in_view.close());
        let roles = expect_context::<Roles>();
        let outline = ProjectOutline::of(&route::project_id(&project));
        let project = StoredValue::new(project);

        Self {
            project,
            carrying,
            hauling,
            landing: RwSignal::new(None),
            over: RwSignal::new(None),
            editing: RwSignal::new(None),
            folded: RwSignal::new(HashSet::new()),
            in_view,
            outline,
            renamed_meanwhile: RwSignal::new(None),
            may_write: Memo::new(move |_| project.with_value(|project| roles.may_write(project))),
        }
    }

    pub(super) fn outline(self) -> ProjectOutline {
        self.outline
    }

    pub(super) fn may_write(self) -> bool {
        self.may_write.get()
    }

    pub(super) fn may_write_untracked(self) -> bool {
        self.may_write.get_untracked()
    }

    /// Whether a section holds anything: scenes, ideas or sections of its own.
    pub(super) fn bears(self, section: &SectionId) -> bool {
        !self.outline.attachments_in(section).is_empty()
            || !self.outline.sections_under(Some(section)).is_empty()
    }

    pub(super) fn folded(self, section: &SectionId) -> bool {
        self.folded.with(|shut| shut.contains(section))
    }

    /// Folds an open section, or opens a folded one.
    pub(super) fn turn_fold(self, section: &SectionId) {
        self.folded.update(|shut| {
            if !shut.remove(section) {
                shut.insert(section.clone());
            }
        });
    }

    pub(super) fn editing(self) -> Option<SectionId> {
        self.editing.get()
    }

    pub(super) fn begin_editing(self, section: SectionId) {
        self.editing.set(Some(section));
    }

    pub(super) fn stop_editing(self) {
        self.editing.set(None);
    }

    /// Asks which title to keep, where the section was renamed by someone else while it was edited.
    pub(super) fn ask_which_title(self, asked: RenamedMeanwhile) {
        self.renamed_meanwhile.set(Some(asked));
    }

    pub(super) fn stop_asking_which_title(self) {
        self.renamed_meanwhile.set(None);
    }

    pub(super) fn carries(self, attachment: &Attachment) -> bool {
        self.carrying
            .with(|carried| carried.as_ref() == Some(attachment))
    }

    pub(super) fn carry(self, attachment: Attachment) {
        self.carrying.set(Some(attachment));
        self.over.set(None);
    }

    pub(super) fn carries_anything(self) -> bool {
        self.carrying.with_untracked(Option::is_some)
    }

    pub(super) fn carried_over(self, section: Option<SectionId>) {
        self.over.set(section);
    }

    pub(super) fn is_carried_over(self, section: &SectionId) -> bool {
        self.over.with(|over| over.as_ref() == Some(section))
    }

    /// Places the scene or idea carried in `section`, where one is carried.
    pub(super) fn put_carried_into(self, section: SectionId) {
        let Some(attachment) = self.carrying.get_untracked() else {
            return;
        };

        self.outline.attach(attachment, section);
        self.carrying.set(None);
        self.over.set(None);
    }

    /// Places what is carried in the section it is over, where it is over one.
    pub(super) fn put_carried_down(self, attachment: Attachment) {
        let Some(section) = self.over.get_untracked() else {
            return;
        };

        self.outline.attach(attachment, section);
        self.carrying.set(None);
        self.over.set(None);
    }

    pub(super) fn haul(self, section: SectionId) {
        self.hauling.set(Some(section));
        self.landing.set(None);
    }

    pub(super) fn hauled(self) -> Option<SectionId> {
        self.hauling.get_untracked()
    }

    pub(super) fn is_hauled(self, section: &SectionId) -> bool {
        self.hauling.with(|hauled| hauled.as_ref() == Some(section))
    }

    pub(super) fn land_at(self, landing: Option<Landing>) {
        self.landing.set(landing);
    }

    pub(super) fn lands(self, landing: &Landing) -> bool {
        self.landing.with(|at| at.as_ref() == Some(landing))
    }

    /// Moves the section hauled to where it would land, if it would land anywhere.
    pub(super) fn put_hauled_down(self) {
        let section = self.hauling.get_untracked();
        let at = self.landing.get_untracked();
        self.let_go();

        let (Some(section), Some(at)) = (section, at) else {
            return;
        };
        let outline = self.outline;
        let (under, after) = match at {
            Landing::Into(target) => {
                let last = outline.landing_into(&target);
                (Some(target), last)
            }
            Landing::Before(target) => {
                (outline.parent_of(&target), outline.landing_before(&target))
            }
            Landing::After(target) => (outline.parent_of(&target), Some(target)),
        };

        outline.place(section, under, after);
    }

    pub(super) fn let_go(self) {
        self.hauling.set(None);
        self.landing.set(None);
    }

    fn view(self) -> impl IntoView {
        let outline = self.outline;

        html::section().class("outline").child((
            outline.failed().shown_to_dismiss(),
            move || {
                self.renamed_meanwhile
                    .get()
                    .map(|asked| row::renamed_meanwhile(asked, self))
            },
            tray::laid_out(
                self.manuscript().into_any(),
                self.kept().into_any(),
                move || crate::outline::tree::not_in_the_book(outline),
            ),
        ))
    }

    /// The sections of the work as a tree, and what adds one.
    fn manuscript(self) -> impl IntoView {
        let outline = self.outline;

        html::div().class("manuscript").child((
            html::p()
                .class("tally")
                .child(speech::said("outline-manuscript")),
            html::ul()
                .class("branches")
                .attr("aria-label", speech::said("outline-the-manuscript"))
                .child(move || self.twigs(None)),
            move || {
                outline.empty().then(|| {
                    html::p()
                        .class("empty")
                        .child(speech::said("outline-nothing-yet"))
                })
            },
            html::button()
                .r#type("button")
                .class("begin")
                .prop("disabled", move || !outline.ready() || !self.may_write())
                .on(ev::click, move |_| outline.add_at_the_end())
                .child((icons::mark(Icon::Plus), speech::said("outline-add-section"))),
        ))
    }

    fn twigs(self, parent: Option<SectionId>) -> AnyView {
        let outline = self.outline;

        view! {
            <For
                each=move || outline.sections_under(parent.as_ref())
                key=|section| section.id.clone()
                let:section
            >
                {self.branch(section)}
            </For>
        }
        .into_any()
    }

    fn branch(self, section: Section) -> AnyView {
        let under = StoredValue::new(section.id.clone());

        html::li()
            .class("branch")
            .child((Row::of(section, self).view(), move || {
                under.with_value(|section| self.held_in(section))
            }))
            .into_any()
    }

    /// What a section holds, unless it is folded: its scenes, its ideas and its own sections.
    fn held_in(self, section: &SectionId) -> Option<impl IntoView + use<>> {
        let shut = self.folded(section);
        let (scenes, ideas): (Vec<Attachment>, Vec<Attachment>) = self
            .outline
            .attachments_in(section)
            .into_iter()
            .partition(|attachment| matches!(attachment, Attachment::Scene(_)));

        (self.bears(section) && !shut).then(|| {
            html::ul().class("twigs").child((
                self.group(section, "scenes", scenes),
                self.group(section, "ideas", ideas),
                self.twigs(Some(section.clone())),
            ))
        })
    }

    fn group(
        self,
        section: &SectionId,
        kind: &'static str,
        attachments: Vec<Attachment>,
    ) -> Option<impl IntoView + use<>> {
        (!attachments.is_empty()).then(|| {
            html::li().class("kind").child((
                html::div().class("row").child(
                    html::span()
                        .class("kind-label")
                        .child(crate::outline::tree::named_as(kind)),
                ),
                html::ul()
                    .class("twigs")
                    .attr("aria-label", crate::outline::tree::named_as(kind))
                    .child(
                        attachments
                            .chunks(FLOCK)
                            .enumerate()
                            .map(|(nth, flock)| {
                                self.leaves(format!("{section}/{kind}/{nth}"), flock.to_vec())
                            })
                            .collect::<Vec<_>>(),
                    ),
            ))
        })
    }

    /// A flock of scenes or ideas in a section, drawn only while it is near the window.
    fn leaves(self, place: String, attachments: Vec<Attachment>) -> impl IntoView {
        let spot: NodeRef<Li> = NodeRef::new();
        let rows = attachments.len();
        let near = self.in_view.watched(place.clone(), spot);

        html::li()
            .class("leaves")
            .class(("waiting", move || !near.get()))
            .attr(LEAVES_PLACE, place)
            .style(("--rows", rows.to_string()))
            .node_ref(spot)
            .child(move || {
                near.get().then(|| {
                    html::ul().class("flock").child(
                        attachments
                            .iter()
                            .cloned()
                            .map(|attachment| self.leaf(attachment))
                            .collect::<Vec<_>>(),
                    )
                })
            })
    }

    fn leaf(self, attachment: Attachment) -> impl IntoView {
        let outline = self.outline;
        let shown = outline.named(&attachment);
        let marked = icons::mark(crate::outline::tree::icon_for(&attachment));
        let at = self.project.with_value(|project| match &attachment {
            Attachment::Scene(scene) => route::writing_at(project, scene),
            Attachment::Idea(idea) => route::idea(project, idea, &shown),
        });
        let taking_out = self.may_write_untracked().then(|| {
            let attachment = StoredValue::new(attachment);

            crate::outline::tree::deed(
                speech::say_about("outline-take-out", "name", &shown),
                Icon::Remove,
                move || outline.detach(attachment.get_value()),
            )
        });

        html::li()
            .class("leaf")
            .child(html::div().class("row").child((
                marked,
                view! {
                    <A href=at attr:class="name">
                        {shown}
                    </A>
                },
                taking_out,
            )))
    }

    /// What waits beside the manuscript: the scenes and the ideas not placed yet.
    fn kept(self) -> impl IntoView {
        let outline = self.outline;

        (
            html::p()
                .class("tally")
                .child(move || crate::outline::tree::not_in_the_book(outline)),
            self.waiting_scenes(),
            move || {
                (outline.ready() && outline.waiting_scenes().is_empty()).then(|| {
                    html::p()
                        .class("empty")
                        .child(speech::said("outline-every-scene-placed"))
                })
            },
            html::p()
                .class("tally")
                .child(speech::said("outline-ideas")),
            self.waiting_ideas(),
            html::p()
                .class("how")
                .child(speech::said("outline-how-to-place")),
        )
    }

    fn waiting_scenes(self) -> impl IntoView {
        let outline = self.outline;

        html::ul()
            .class("waiting")
            .attr("aria-label", speech::said("outline-scenes-waiting"))
            .child(move || {
                outline
                    .waiting_scenes()
                    .into_iter()
                    .map(|scene| {
                        let shown = scene.shown_as();

                        dragging::carried(Attachment::Scene(scene.id), shown, self)
                    })
                    .collect::<Vec<_>>()
            })
    }

    fn waiting_ideas(self) -> impl IntoView {
        let outline = self.outline;

        html::ul()
            .class("waiting")
            .attr("aria-label", speech::said("outline-ideas-waiting"))
            .child(move || {
                outline
                    .waiting_ideas()
                    .into_iter()
                    .map(|idea| {
                        let shown = idea.shown_as().to_owned();

                        dragging::carried(Attachment::Idea(idea.id), shown, self)
                    })
                    .collect::<Vec<_>>()
            })
    }
}

/// How many scenes are not in the work yet, as the tray tells it.
fn not_in_the_book(outline: ProjectOutline) -> String {
    speech::say_about(
        "outline-not-in-the-book",
        "count",
        &outline.waiting_scenes().len().to_string(),
    )
}

pub(super) fn icon_for(attachment: &Attachment) -> Icon {
    match attachment {
        Attachment::Scene(_) => Icon::Scene,
        Attachment::Idea(_) => Icon::Idea,
    }
}

pub(super) fn deed(what: String, icon: Icon, done: impl Fn() + 'static) -> impl IntoView {
    html::button()
        .r#type("button")
        .attr("aria-label", what)
        .on(ev::click, move |event| {
            event.stop_propagation();
            done();
        })
        .child(icons::mark(icon))
}

pub(super) fn about_section(message: &str, title: &str) -> String {
    speech::say_about(
        message,
        "section",
        &crate::outline::tree::shown_or_blank(title),
    )
}

fn named_as(kind: &'static str) -> impl Fn() -> String + Send + Sync + 'static {
    move || match kind {
        "scenes" => speech::say("outline-scenes"),
        _ => speech::say("outline-ideas"),
    }
}

fn shown_or_blank(shown: &str) -> String {
    match shown.is_empty() {
        true => speech::say("untitled"),
        false => shown.to_owned(),
    }
}
