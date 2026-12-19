use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::assets::service as assets;
use crate::feedback::column::Commenting;
use crate::feedback::model::ReadingCopyPlace;
use crate::outline::model::SectionId;
use crate::readings::comment_here::CommentHere;
use crate::readings::model::{Block, Book, FigureSize, Marks, Run};
use crate::scenes::model::SceneId;
use crate::shared::components::scene_break;
use crate::speech;

const FIGURE_WIDTH: u32 = 1536;

/// What the book shows, in reading order: each section, and each scene with something written.
/// A scene after another scene stands behind a scene break.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Shown {
    Section {
        section: SectionId,
        depth: u8,
        title: String,
    },
    Scene {
        scene: SceneId,
        after_a_scene: bool,
    },
}

pub(crate) fn heading_id(section: &SectionId) -> String {
    format!("section-{section}")
}

fn shown(book: &Book) -> Vec<Shown> {
    let mut shown = Vec::new();
    for outlined in &book.sections {
        let mut after_a_scene = false;
        shown.push(Shown::Section {
            section: outlined.section.clone(),
            depth: outlined.depth,
            title: outlined.title.clone(),
        });
        for scene in &outlined.scenes {
            if book.text_of(scene).is_some() {
                shown.push(Shown::Scene {
                    scene: scene.clone(),
                    after_a_scene,
                });
                after_a_scene = true;
            }
        }
    }

    shown
}

/// The book's parts in reading order, each section and scene offering to be commented on.
pub(crate) fn parts(book: RwSignal<Option<Book>>, commenting: Commenting) -> impl IntoView {
    let shown = Memo::new(move |_| {
        book.with(|held| {
            held.as_ref()
                .map(crate::readings::book_text::shown)
                .unwrap_or_default()
        })
    });

    For(ForProps::builder()
        .each(move || shown.get())
        .key(Clone::clone)
        .children(move |part| match part {
            Shown::Section {
                section,
                depth,
                title,
            } => crate::readings::book_text::section_part(&section, depth, title, commenting)
                .into_any(),
            Shown::Scene {
                scene,
                after_a_scene,
            } => crate::readings::book_text::scene_part(book, scene, after_a_scene, commenting)
                .into_any(),
        })
        .build())
}

/// A section's heading, offering to comment on the section.
fn section_part(
    section: &SectionId,
    depth: u8,
    title: String,
    commenting: Commenting,
) -> impl IntoView + use<> {
    let named = speech::say_with(
        "feedback-comment-on-section",
        &[("section", title.as_str().into())],
    );

    html::div().class("section-head").child((
        crate::readings::book_text::section_heading(section, depth, title),
        CommentHere::on(ReadingCopyPlace::Section(section.clone()), commenting).view(named),
    ))
}

/// A scene's text, behind a scene break where it follows another scene, offering to comment on the scene.
fn scene_part(
    book: RwSignal<Option<Book>>,
    scene: SceneId,
    after_a_scene: bool,
    commenting: Commenting,
) -> impl IntoView {
    let marked = scene.to_string();
    let place = ReadingCopyPlace::Scene(scene.clone());
    let text =
        Memo::new(move |_| book.with(|held| held.as_ref().and_then(|held| held.text_of(&scene))));

    (
        after_a_scene.then(crate::readings::book_text::scene_break),
        html::section()
            .class("scene")
            .attr("data-scene", marked)
            .child((
                CommentHere::on(place, commenting)
                    .view(speech::say("feedback-comment-on-this-scene")),
                move || {
                    text.get().map(|told| {
                        crate::readings::book_text::blocks_of(told.blocks().to_vec(), &[])
                    })
                },
            )),
    )
}

fn section_heading(section: &SectionId, depth: u8, title: String) -> impl IntoView + use<> {
    let id = heading_id(section);

    match depth {
        0 => html::h2().id(id).child(title).into_any(),
        1 => html::h3().id(id).child(title).into_any(),
        _ => html::h4().id(id).child(title).into_any(),
    }
}

fn scene_break() -> impl IntoView {
    html::div()
        .class("scene-break")
        .role("separator")
        .child(scene_break::diamonds())
}

/// The blocks of a scene, or of a quote or a list item in it, each block that holds text marked with its path from the scene,
/// so a passage selected in it can say where it lies; a figure's text is its caption, marked so in its stead.
fn blocks_of(blocks: Vec<Block>, path: &[u32]) -> Vec<AnyView> {
    blocks
        .into_iter()
        .enumerate()
        .map(|(nth, held)| block(held, crate::readings::book_text::path_to(path, nth)))
        .collect()
}

/// The path of the nth block or item under a path.
fn path_to(path: &[u32], nth: usize) -> Vec<u32> {
    let mut at = path.to_vec();
    at.push(u32::try_from(nth).unwrap_or(u32::MAX));

    at
}

pub(crate) fn path_written(path: &[u32]) -> String {
    path.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn block(block: Block, path: Vec<u32>) -> AnyView {
    let written = path_written(&path);
    match block {
        Block::Paragraph(runs) => html::p()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        Block::Heading { level, runs } => {
            crate::readings::book_text::heading_block(level, runs, written)
        }
        Block::Quote(blocks) => html::blockquote()
            .child(blocks_of(blocks, &path))
            .into_any(),
        Block::List { ordered, items } => {
            crate::readings::book_text::list_block(ordered, items, &path)
        }
        Block::Code(text) => html::pre()
            .attr("data-block", written)
            .child(html::code().child(text))
            .into_any(),
        Block::Rule => scene_break().into_any(),
        Block::Figure {
            asset,
            size,
            caption,
        } => crate::readings::book_text::figure_block(&asset, size, caption, written),
    }
}

/// A heading inside a scene, below the headings of the sections.
fn heading_block(level: u8, runs: Vec<Run>, written: String) -> AnyView {
    match level {
        1 => html::h4()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        2 => html::h5()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
        _ => html::h6()
            .attr("data-block", written)
            .child(runs_of(runs))
            .into_any(),
    }
}

fn list_block(ordered: bool, items: Vec<Vec<Block>>, path: &[u32]) -> AnyView {
    let items = items
        .into_iter()
        .enumerate()
        .map(|(nth, item)| {
            html::li().child(blocks_of(
                item,
                &crate::readings::book_text::path_to(path, nth),
            ))
        })
        .collect::<Vec<_>>();

    if ordered {
        html::ol().child(items).into_any()
    } else {
        html::ul().child(items).into_any()
    }
}

fn figure_block(asset: &str, size: FigureSize, caption: String, written: String) -> AnyView {
    html::figure()
        .class(format!("figure {}", size.name()))
        .child((
            html::img()
                .src(assets::content(asset, FIGURE_WIDTH))
                .alt(caption.clone()),
            (!caption.is_empty()).then(|| {
                html::figcaption()
                    .attr("data-block", written)
                    .child(caption)
            }),
        ))
        .into_any()
}

fn runs_of(runs: Vec<Run>) -> Vec<AnyView> {
    runs.into_iter().map(run).collect()
}

fn run(run: Run) -> AnyView {
    match run {
        Run::Text { text, marks } => marked(text, marks),
        Run::Break => html::br().into_any(),
    }
}

fn marked(text: String, marks: Marks) -> AnyView {
    let mut shown = text.into_any();
    if marks.code {
        shown = html::code().child(shown).into_any();
    }
    if marks.emphasis {
        shown = html::em().child(shown).into_any();
    }
    if marks.strong {
        shown = html::strong().child(shown).into_any();
    }
    match marks.link.as_deref().filter(|link| safe_link(link)) {
        Some(link) => html::a()
            .href(link.to_owned())
            .target("_blank")
            .rel("noopener noreferrer")
            .child(shown)
            .into_any(),
        None => shown,
    }
}

pub(crate) fn safe_link(link: &str) -> bool {
    let lowered = link.to_ascii_lowercase();

    ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lowered.starts_with(scheme) && lowered.len() > scheme.len())
        && !link.chars().any(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_links_are_followed() {
        // expect: web and mail addresses are links
        assert!(safe_link("https://example.org/loom"));
        assert!(safe_link("HTTP://example.org"));
        assert!(safe_link("mailto:ada@example.org"));
        // and: anything else, or a scheme alone, or one with spaces, is not
        assert!(!safe_link("javascript:alert(1)"));
        assert!(!safe_link("https://"));
        assert!(!safe_link("https://example.org/a b"));
        assert!(!safe_link("/projects/loom"));
    }

    #[test]
    fn a_block_path_is_written_with_dots() {
        // given: the third block of the second item of a list, the first block of a scene
        let path = path_to(&path_to(&[0], 1), 2);

        // when: it is written
        let written = path_written(&path);

        // then: each step is told, parted by dots
        assert_eq!(written, "0.1.2");
    }
}
