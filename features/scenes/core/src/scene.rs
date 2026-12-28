use std::collections::BTreeSet;
use std::fmt::{self, Debug, Formatter};

use thiserror::Error;
use yrs::updates::decoder::Decode;
use yrs::updates::encoder::Encode;
use yrs::{Doc, ReadTxn, StateVector, Transact, Update};

use quotation::QuotationMarks;

use crate::projection;
use crate::readable;
use crate::readable::Block;
use crate::{IdeaLink, ProjectLink, SceneId, SceneTitle};

#[derive(Debug, Error)]
pub enum SceneError {
    #[error("the payload could not be read: {0}")]
    Unreadable(#[from] yrs::encoding::read::Error),

    #[error("the update could not be applied: {0}")]
    Unusable(#[from] yrs::error::UpdateError),
}

/// Personal data: what the author wrote, as its title and its text.
/// Kept so that authors can write their scenes.
/// Cleaned up: deleting it removes it whole, by hand or by `delete-scenes-of-deleted-project`.
pub struct Scene {
    id: SceneId,
    project: ProjectLink,
    title: SceneTitle,
    ideas: Vec<IdeaLink>,
    doc: Doc,
}

impl Scene {
    pub fn empty(id: SceneId, project: ProjectLink) -> Self {
        Scene {
            id,
            project,
            title: SceneTitle::untitled(),
            ideas: Vec::new(),
            doc: Doc::new(),
        }
    }

    pub fn titled(self, title: SceneTitle) -> Self {
        Self { title, ..self }
    }

    pub fn linked_to(self, ideas: Vec<IdeaLink>) -> Self {
        Self { ideas, ..self }
    }

    pub fn project(&self) -> &ProjectLink {
        &self.project
    }

    pub fn title(&self) -> &SceneTitle {
        &self.title
    }

    pub fn ideas(&self) -> &[IdeaLink] {
        &self.ideas
    }

    pub fn rehydrate(id: SceneId, project: ProjectLink, stored: &[u8]) -> Result<Self, SceneError> {
        let scene = Scene::empty(id, project);
        scene.apply(stored)?;

        Ok(scene)
    }

    pub fn id(&self) -> SceneId {
        self.id
    }

    pub fn assert_readable(update: &[u8]) -> Result<(), SceneError> {
        Doc::new()
            .transact_mut()
            .apply_update(Update::decode_v1(update)?)?;

        Ok(())
    }

    pub fn apply(&self, update: &[u8]) -> Result<(), SceneError> {
        self.doc
            .transact_mut()
            .apply_update(Update::decode_v1(update)?)?;

        Ok(())
    }

    /// Whether the update only deletes what the scene already holds, so applying it cannot make
    /// the scene larger.
    pub fn only_deletes_from(&self, update: &[u8]) -> bool {
        let Ok(update) = Update::decode_v1(update) else {
            return false;
        };
        if !update.insertions(true).is_empty() {
            return false;
        }
        let held = self.doc.transact().state_vector();

        update
            .delete_set()
            .iter()
            .all(|(client, ranges)| ranges.iter().all(|range| range.end <= held.get(client)))
    }

    pub fn everything(&self) -> Vec<u8> {
        self.doc
            .transact()
            .encode_state_as_update_v1(&StateVector::default())
    }

    pub fn state_vector(&self) -> Vec<u8> {
        self.doc.transact().state_vector().encode_v1()
    }

    pub fn changes_since(&self, state_vector: &[u8]) -> Result<Vec<u8>, SceneError> {
        let theirs = StateVector::decode_v1(state_vector)?;

        Ok(self.doc.transact().encode_state_as_update_v1(&theirs))
    }

    pub fn text(&self) -> String {
        projection::plain_text(&self.doc)
    }

    /// Returns the ids of the assets the scene holds, sorted and each once: the images of its figures.
    /// A figure that names no image, or something not shaped like an asset's id, is left out.
    /// At most `MOST_ASSETS` are returned, the first ones in sorted order.
    pub fn assets(&self) -> BTreeSet<String> {
        projection::assets_in(&self.doc)
    }

    /// Returns the scene's text as a reader sees it, in blocks of runs with their marks.
    pub fn blocks(&self) -> Vec<Block> {
        readable::blocks_of(&self.doc)
    }

    pub fn words(&self) -> usize {
        words::words_in(&self.text())
    }

    pub fn opening(&self) -> String {
        words::opening_of(&self.text())
    }

    /// Rewrites the scene's quotation marks in the style a change of the project asked for.
    /// The scene remembers that change, so a change it already took or an older one
    /// leaves it as it is and hands back nothing.
    pub fn restyled(&self, style: QuotationMarks, change: u64) -> Option<Vec<u8>> {
        let before = self.doc.transact().state_vector();

        projection::restyle(&self.doc, style, change)
            .then(|| self.doc.transact().encode_state_as_update_v1(&before))
    }
}

impl Debug for Scene {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scene")
            .field("id", &self.id)
            .field("text", &self.text())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Arc;

    use time::OffsetDateTime;

    use yrs::types::Attrs;
    use yrs::types::xml::XmlOut;
    use yrs::{
        Any, Doc, ReadTxn, StateVector, Text, Transact, Xml, XmlElementPrelim, XmlFragment,
        XmlTextPrelim,
    };

    use super::*;
    use crate::projection::{FRAGMENT, MOST_ASSETS};

    fn a_project() -> ProjectLink {
        ProjectLink::from("project_1")
    }

    fn an_id() -> SceneId {
        SceneId::generate(OffsetDateTime::UNIX_EPOCH)
    }

    fn write(scene: &Scene, at: u32, text: &str) {
        let doc = &scene.doc;
        let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
        let mut txn = doc.transact_mut();
        let paragraph = fragment.insert(&mut txn, at, XmlElementPrelim::empty("paragraph"));
        paragraph.insert(&mut txn, 0, XmlTextPrelim::new(text));
    }

    fn append(scene: &Scene, at: u32, text: &str) {
        let doc = &scene.doc;
        let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
        let mut txn = doc.transact_mut();
        let paragraph = match fragment.get(&txn, at) {
            Some(yrs::types::xml::XmlOut::Element(element)) => element,
            other => panic!("expected a paragraph, found {other:?}"),
        };
        let prose = match paragraph.get(&txn, 0) {
            Some(yrs::types::xml::XmlOut::Text(prose)) => prose,
            other => panic!("expected prose, found {other:?}"),
        };
        let end = prose.len(&txn);
        prose.insert(&mut txn, end, text);
    }

    #[test]
    fn a_new_scene_holds_no_prose() {
        // given: a new scene
        let scene = Scene::empty(an_id(), a_project());

        // then: it holds no prose
        assert_eq!(scene.text(), "");
    }

    #[test]
    fn prose_survives_a_trip_through_storage() {
        // given: a scene with prose
        let written = Scene::empty(an_id(), a_project());
        write(&written, 0, "The loom stood silent.");

        // when: it is reloaded from what was stored
        let reloaded = Scene::rehydrate(an_id(), a_project(), &written.everything())
            .expect("what we stored should reload");

        // then: the prose is still there
        assert_eq!(reloaded.text(), "The loom stood silent.");
    }

    #[test]
    fn a_scene_counts_its_words_across_its_paragraphs() {
        // given: a scene of two paragraphs
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");
        write(&scene, 1, "— And then?");

        // then: the words of both are counted
        assert_eq!(
            scene.words(),
            6,
            "a paragraph's last word and the next one's first stay two words"
        );
    }

    fn quoting(side: &str) -> Attrs {
        Attrs::from([(
            Arc::from("quote"),
            Any::from(HashMap::from([("side".to_owned(), Any::from(side))])),
        )])
    }

    fn a_paragraph_in(doc: &Doc, saying: &str) {
        let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
        let mut txn = doc.transact_mut();
        let paragraph = fragment.insert(&mut txn, 0, XmlElementPrelim::empty("paragraph"));
        paragraph.insert(&mut txn, 0, XmlTextPrelim::new(saying));
    }

    #[test]
    fn deleting_what_a_scene_holds_is_told_apart_from_adding_or_deleting_elsewhere() {
        // given: a scene holding a paragraph written in another document
        let scene = Scene::empty(
            SceneId::generate(OffsetDateTime::UNIX_EPOCH),
            ProjectLink::from("p"),
        );
        let writer = Doc::new();
        a_paragraph_in(&writer, "The loom stood silent.");
        scene
            .apply(
                &writer
                    .transact()
                    .encode_state_as_update_v1(&StateVector::default()),
            )
            .expect("the paragraph applies");
        let before = writer.transact().state_vector();

        // when: the writer deletes the paragraph
        let fragment = writer.get_or_insert_xml_fragment(FRAGMENT);
        fragment.remove_range(&mut writer.transact_mut(), 0, 1);
        let deleting = writer.transact().encode_state_as_update_v1(&before);

        // then: that only deletes from the scene
        assert!(scene.only_deletes_from(&deleting));
        // and: deleting what a document the scene never heard of wrote does not
        let stranger = Doc::new();
        a_paragraph_in(&stranger, "Elsewhere.");
        let before = stranger.transact().state_vector();
        let fragment = stranger.get_or_insert_xml_fragment(FRAGMENT);
        fragment.remove_range(&mut stranger.transact_mut(), 0, 1);
        assert!(!scene.only_deletes_from(&stranger.transact().encode_state_as_update_v1(&before)));
        // and: neither does adding a paragraph
        let adding = Doc::new();
        a_paragraph_in(&adding, "More.");
        assert!(
            !scene.only_deletes_from(
                &adding
                    .transact()
                    .encode_state_as_update_v1(&StateVector::default())
            )
        );
    }

    fn written(scene: &Scene, pieces: Vec<(&str, Attrs)>) {
        let fragment = scene.doc.get_or_insert_xml_fragment(FRAGMENT);
        let mut txn = scene.doc.transact_mut();
        let at = fragment.len(&txn);
        let paragraph = fragment.insert(&mut txn, at, XmlElementPrelim::empty("paragraph"));
        let prose = paragraph.insert(&mut txn, 0, XmlTextPrelim::new(""));
        for (piece, attrs) in pieces {
            let end = prose.len(&txn);
            prose.insert_with_attributes(&mut txn, end, piece, attrs);
        }
    }

    fn said(scene: &Scene, pieces: &[(&str, Option<&str>)]) {
        written(
            scene,
            pieces
                .iter()
                .map(|(piece, side)| (*piece, side.map(quoting).unwrap_or_default()))
                .collect(),
        );
    }

    #[test]
    fn a_mark_whose_letters_are_set_apart_is_still_one_mark() {
        // given: a quotation whose opening mark is half in italics
        let scene = Scene::empty(an_id(), a_project());
        let mut emphasized = quoting("opening");
        emphasized.insert(Arc::from("em"), Any::from(HashMap::<String, Any>::new()));
        written(
            &scene,
            vec![
                ("«", emphasized),
                ("\u{202F}", quoting("opening")),
                ("Oui", Attrs::new()),
                ("\u{202F}»", quoting("closing")),
            ],
        );

        // when: the scene is restyled
        scene.restyled(QuotationMarks::PointingIn, 1);

        // then: each mark is rewritten whole
        assert_eq!(
            scene.text(),
            "»Oui«",
            "half a mark set in italics is not a mark of its own"
        );
    }

    #[test]
    fn tagged_marks_are_rewritten_in_the_style_asked_for() {
        // given: a scene of tagged quotations
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Komm her,", None),
                ("«", Some("closing")),
                (" sagte sie.", None),
            ],
        );
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Gleich.", None),
                ("«", Some("closing")),
            ],
        );

        // when: it is restyled
        let update = scene.restyled(QuotationMarks::LowHigh, 1);

        // then: its marks are in the style asked for
        assert_eq!(scene.text(), "„Komm her,“ sagte sie.\n„Gleich.“");
        // and: the change is handed back
        assert!(
            update.is_some(),
            "what was rewritten is handed back to be sent on"
        );
    }

    #[test]
    fn the_change_handed_back_brings_another_copy_of_the_scene_up_to_date() {
        // given: a scene with a tagged quotation
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Komm", None),
                ("«", Some("closing")),
            ],
        );
        // and: a copy of it
        let copy = Scene::rehydrate(an_id(), a_project(), &scene.everything())
            .expect("a copy of the scene");

        // when: the scene is restyled
        let update = scene
            .restyled(QuotationMarks::Curly, 1)
            .expect("something was rewritten");
        // and: the change handed back is applied to the copy
        copy.apply(&update).expect("the change applies to the copy");

        // then: the copy is restyled too
        assert_eq!(copy.text(), "“Komm”");
    }

    #[test]
    fn marks_already_in_the_style_leave_the_scene_as_it_was() {
        // given: a quotation already in the style
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("„", Some("opening")),
                ("Ja.", None),
                ("“", Some("closing")),
            ],
        );

        // when: it is restyled in that style
        scene.restyled(QuotationMarks::LowHigh, 1);

        // then: the prose is as it was
        assert_eq!(scene.text(), "„Ja.“");
    }

    #[test]
    fn a_change_the_scene_already_took_hands_back_nothing() {
        // given: a scene restyled for a change
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Ja.", None),
                ("«", Some("closing")),
            ],
        );
        scene.restyled(QuotationMarks::LowHigh, 3);

        // when: the same change is heard again
        let update = scene.restyled(QuotationMarks::LowHigh, 3);

        // then: nothing is handed back
        assert!(update.is_none(), "the scene already took that change");
    }

    #[test]
    fn an_older_change_heard_after_a_newer_one_leaves_the_marks_as_they_are() {
        // given: a scene restyled for a change
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Ja.", None),
                ("«", Some("closing")),
            ],
        );
        scene.restyled(QuotationMarks::Curly, 5);

        // when: an older change is heard after it
        let update = scene.restyled(QuotationMarks::LowHigh, 3);

        // then: the marks keep the newer style
        assert_eq!(scene.text(), "“Ja.”");
        // and: nothing is handed back
        assert!(update.is_none(), "an older change would undo the newer one");
    }

    #[test]
    fn a_copy_brought_up_to_date_knows_which_change_it_took() {
        // given: a scene restyled for a change
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Ja.", None),
                ("«", Some("closing")),
            ],
        );
        scene.restyled(QuotationMarks::Curly, 5);

        // when: a copy is made of it
        let copy = Scene::rehydrate(an_id(), a_project(), &scene.everything())
            .expect("a copy of the scene");

        // then: the copy turns an older change away too
        assert!(copy.restyled(QuotationMarks::LowHigh, 3).is_none());
        assert_eq!(copy.text(), "“Ja.”");
    }

    #[test]
    fn a_newer_change_in_the_same_style_is_still_remembered() {
        // given: a quotation already in a style
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("„", Some("opening")),
                ("Ja.", None),
                ("“", Some("closing")),
            ],
        );

        // when: a change to that style is heard
        let update = scene.restyled(QuotationMarks::LowHigh, 5);

        // then: the change is handed back to be kept
        assert!(
            update.is_some(),
            "an older change heard later must still find the scene took a newer one"
        );
        // and: an older change heard later leaves the marks as they are
        scene.restyled(QuotationMarks::Curly, 3);
        assert_eq!(scene.text(), "„Ja.“");
    }

    #[test]
    fn a_mark_typed_without_its_tag_is_left_as_it_was_typed() {
        // given: an untagged quotation beside a tagged one
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»Zitat« und ", None),
                ("»", Some("opening")),
                ("Rede", None),
                ("«", Some("closing")),
            ],
        );

        // when: the scene is restyled
        scene.restyled(QuotationMarks::LowHigh, 1);

        // then: only the tagged one is rewritten
        assert_eq!(scene.text(), "»Zitat« und „Rede“");
    }

    #[test]
    fn marks_of_more_than_one_letter_are_rewritten_whole_and_stay_tagged() {
        // given: a scene of tagged quotations
        let scene = Scene::empty(an_id(), a_project());
        said(
            &scene,
            &[
                ("»", Some("opening")),
                ("Oui", None),
                ("«", Some("closing")),
                (" et ", None),
                ("»", Some("opening")),
                ("non", None),
                ("«", Some("closing")),
            ],
        );

        // when: it is restyled with marks of more than one letter
        scene.restyled(QuotationMarks::SpacedOut, 1);
        // then: the marks are rewritten whole
        assert_eq!(
            scene.text(),
            "«\u{202F}Oui\u{202F}» et «\u{202F}non\u{202F}»"
        );

        // when: it is restyled again
        scene.restyled(QuotationMarks::PointingIn, 2);
        // then: the longer marks are rewritten too
        assert_eq!(
            scene.text(),
            "»Oui« et »non«",
            "rewritten once, the marks are still known as marks"
        );
    }

    #[test]
    fn marks_on_the_prose_are_not_part_of_its_text() {
        // given: prose marked as speech and emphasis
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, " she asked, ");
        {
            let fragment = scene.doc.get_or_insert_xml_fragment(FRAGMENT);
            let mut txn = scene.doc.transact_mut();
            let Some(XmlOut::Element(paragraph)) = fragment.get(&txn, 0) else {
                panic!("expected a paragraph");
            };
            let Some(XmlOut::Text(prose)) = paragraph.get(&txn, 0) else {
                panic!("expected prose");
            };
            let marked =
                |mark: &str| Attrs::from([(Arc::from(mark), Any::Map(Default::default()))]);
            prose.insert_with_attributes(&mut txn, 0, "What am I to do?", marked("speech"));
            let end = prose.len(&txn);
            prose.insert_with_attributes(&mut txn, end, "quietly", marked("em"));
        }

        // then: its text is the prose alone
        assert_eq!(scene.text(), "What am I to do? she asked, quietly");
        // and: so are its words
        assert_eq!(scene.words(), 8);
    }

    #[test]
    fn textblocks_are_separated_by_newlines() {
        // given: a scene of two paragraphs
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");
        write(&scene, 1, "She had not touched it since spring.");

        // then: its text has a newline between them
        assert_eq!(
            scene.text(),
            "The loom stood silent.\nShe had not touched it since spring."
        );
    }

    fn a_figure(scene: &Scene, asset: Option<&str>, caption: &str) {
        let fragment = scene.doc.get_or_insert_xml_fragment(FRAGMENT);
        let mut txn = scene.doc.transact_mut();
        let at = fragment.len(&txn);
        let figure = fragment.insert(&mut txn, at, XmlElementPrelim::empty("figure"));
        if let Some(asset) = asset {
            figure.insert_attribute(&mut txn, "asset", asset);
        }
        figure.insert_attribute(&mut txn, "size", "medium");
        figure.insert(&mut txn, 0, XmlTextPrelim::new(caption));
    }

    #[test]
    fn a_figure_adds_no_words_and_keeps_the_paragraphs_around_it_apart() {
        // given: a paragraph, a captioned figure, and another paragraph
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");
        a_figure(
            &scene,
            Some("asset_loom"),
            "The loom at dawn, seen from the door",
        );
        write(&scene, 2, "Nobody came.");

        // then: its caption is not part of the prose
        assert_eq!(
            scene.text(),
            "The loom stood silent.\nNobody came.",
            "a caption describes the image, it is not prose of the scene"
        );
        // and: adds no words
        assert_eq!(scene.words(), 6);
    }

    #[test]
    fn a_figure_at_the_start_is_not_the_opening() {
        // given: a scene that starts with a captioned figure
        let scene = Scene::empty(an_id(), a_project());
        a_figure(&scene, Some("asset_loom"), "The loom at dawn");
        write(&scene, 1, "Nobody came.");

        // then: the opening is the prose after it
        assert_eq!(scene.opening(), "Nobody came.");
    }

    #[test]
    fn a_scene_holds_the_images_of_its_figures_sorted_and_each_once() {
        // given: figures naming two images, one of them twice
        let scene = Scene::empty(an_id(), a_project());
        a_figure(&scene, Some("asset_weft"), "");
        write(&scene, 1, "The loom stood silent.");
        a_figure(&scene, Some("asset_loom"), "Again");
        a_figure(&scene, Some("asset_weft"), "Once more");
        // and: figures naming no image
        a_figure(&scene, None, "Nothing yet");
        a_figure(&scene, Some(""), "Still nothing");

        // then: the scene holds the two images, sorted
        assert_eq!(
            scene.assets().into_iter().collect::<Vec<_>>(),
            vec!["asset_loom".to_owned(), "asset_weft".to_owned()]
        );
    }

    #[test]
    fn a_scene_holds_only_what_has_the_shape_of_the_id_of_an_asset() {
        // given: a figure naming a well-formed image
        let scene = Scene::empty(an_id(), a_project());
        a_figure(&scene, Some("asset_loom_2"), "");
        // and: figures naming something else
        a_figure(&scene, Some("project_loom"), "Not an asset");
        a_figure(&scene, Some("asset_loom/../weft"), "Not an id");
        a_figure(&scene, Some("asset_lööm"), "Not plain");
        a_figure(
            &scene,
            Some(&format!("asset_{}", "a".repeat(59))),
            "Too long",
        );

        // then: the scene holds the well-formed image alone
        assert_eq!(
            scene.assets().into_iter().collect::<Vec<_>>(),
            vec!["asset_loom_2".to_owned()],
            "what a scene reports is stored as uses, so a client cannot fill them with anything"
        );
    }

    #[test]
    fn a_scene_holds_an_id_as_long_as_the_id_of_an_asset_may_be() {
        // given: a figure naming an id of the longest shape
        let scene = Scene::empty(an_id(), a_project());
        let longest = format!("asset_{}", "a".repeat(58));
        a_figure(&scene, Some(&longest), "");

        // then: the scene holds it
        assert_eq!(
            scene.assets().into_iter().collect::<Vec<_>>(),
            vec![longest]
        );
    }

    #[test]
    fn a_scene_reports_no_more_than_the_most_assets_and_keeps_the_first_in_order() {
        // given: a scene naming one image more than it may report
        let scene = Scene::empty(an_id(), a_project());
        for each in (0..=MOST_ASSETS).rev() {
            a_figure(&scene, Some(&format!("asset_{each:04}")), "");
        }

        // when: its images are read
        let assets = scene.assets();

        // then: only the most it may report are held
        assert_eq!(assets.len(), MOST_ASSETS);
        // and: they are the first in sorted order
        assert_eq!(assets.first().map(String::as_str), Some("asset_0000"));
        assert_eq!(
            assets.last(),
            Some(&format!("asset_{:04}", MOST_ASSETS - 1)),
            "the one past the most is the last in order, so it is the one left out"
        );
    }

    #[test]
    fn a_scene_without_figures_holds_no_images() {
        // given: a scene of prose alone
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");

        // then: it holds no images
        assert!(scene.assets().is_empty());
    }

    #[test]
    fn two_replicas_editing_apart_converge() {
        // given: two replicas of one scene
        let ada = Scene::empty(an_id(), a_project());
        write(&ada, 0, "The loom stood silent.");
        let bo =
            Scene::rehydrate(an_id(), a_project(), &ada.everything()).expect("bo should catch up");

        // when: each edits apart
        append(&ada, 0, " Ada wrote this.");
        append(&bo, 0, " Bo wrote this.");
        // and: each takes the other's edits
        ada.apply(&bo.everything()).expect("bo's edit should apply");
        bo.apply(&ada.everything())
            .expect("ada's edit should apply");

        // then: they agree
        assert_eq!(ada.text(), bo.text(), "replicas must agree");
        // and: both edits are kept
        assert!(ada.text().contains("Ada wrote this."));
        assert!(ada.text().contains("Bo wrote this."));
    }

    #[test]
    fn applying_the_same_update_twice_changes_nothing() {
        // given: an update of a scene with prose
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");
        let update = scene.everything();

        // when: a replica applies it twice
        let replica = Scene::empty(an_id(), a_project());
        replica.apply(&update).expect("first apply");
        replica.apply(&update).expect("second apply");

        // then: the prose is there once
        assert_eq!(replica.text(), "The loom stood silent.");
    }

    #[test]
    fn changes_since_asks_only_for_what_is_missing() {
        // given: a long scene a replica has caught up with
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, &"a settled paragraph. ".repeat(200));
        let caught_up = scene.state_vector();
        // and: one late line since
        write(&scene, 1, "one late line");

        // when: the changes since the catching up are asked for
        let catch_up = scene
            .changes_since(&caught_up)
            .expect("our own state vector should be readable");

        // then: they are a small part of the scene
        assert!(
            catch_up.len() * 10 < scene.everything().len(),
            "catching up cost {} bytes against a {} byte scene",
            catch_up.len(),
            scene.everything().len()
        );
    }

    #[test]
    fn a_fresh_replica_asks_for_everything() {
        // given: a scene with prose
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");
        // and: a fresh replica
        let newcomer = Scene::empty(an_id(), a_project());

        // when: the changes since the fresh replica are asked for
        let catch_up = scene
            .changes_since(&newcomer.state_vector())
            .expect("an empty state vector should be readable");

        // then: they are everything
        assert_eq!(catch_up, scene.everything());
    }

    #[test]
    fn a_corrupt_update_is_refused_rather_than_applied() {
        // given: a scene with prose
        let scene = Scene::empty(an_id(), a_project());
        write(&scene, 0, "The loom stood silent.");

        // when: a corrupt update is applied
        let outcome = scene.apply(&[255, 255, 255, 255]);

        // then: it is refused
        assert!(outcome.is_err(), "garbage must not be accepted");
        // and: the scene is untouched
        assert_eq!(
            scene.text(),
            "The loom stood silent.",
            "a refused update must leave the scene untouched"
        );
    }

    #[test]
    fn a_corrupt_state_vector_is_refused() {
        // given: a scene
        let scene = Scene::empty(an_id(), a_project());

        // then: changes since a corrupt state vector are refused
        assert!(scene.changes_since(&[255, 255, 255, 255]).is_err());
    }
}
