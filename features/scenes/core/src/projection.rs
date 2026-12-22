use std::collections::BTreeSet;

use quotation::QuotationMarks;
use yrs::any::Number;
use yrs::types::Attrs;
use yrs::types::text::YChange;
use yrs::types::xml::{XmlElementRef, XmlOut, XmlTextRef};
use yrs::{Any, Doc, Map, MapRef, OffsetKind, Out, ReadTxn, Text, Transact, Xml, XmlFragment};

pub const FRAGMENT: &str = "prose";

const RESTYLING: &str = "restyling";

const RESTYLED_FOR_CHANGE: &str = "change";

const TEXTBLOCKS: &[&str] = &["paragraph", "heading", "code_block"];

const FIGURE: &str = "figure";

const ASSET: &str = "asset";

/// The most assets one scene reports.
/// A scene naming more keeps only the first ones, in sorted order.
pub(crate) const MOST_ASSETS: usize = 500;

const ASSET_ID_START: &str = "asset_";

const LONGEST_ASSET_ID: usize = 64;

fn unmarked<T: ReadTxn>(text: &XmlTextRef, txn: &T) -> String {
    text.diff(txn, YChange::identity)
        .into_iter()
        .filter_map(|run| match run.insert {
            Out::Any(Any::String(written)) => Some(written),
            _ => None,
        })
        .fold(String::new(), |text, written| text + &written)
}

fn inline_text<T: ReadTxn>(nodes: impl Iterator<Item = XmlOut>, txn: &T, out: &mut String) {
    for node in nodes {
        match node {
            XmlOut::Text(text) => out.push_str(&unmarked(&text, txn)),
            XmlOut::Element(element) => {
                if is_figure(&element) {
                    continue;
                }

                inline_text(element.children(txn), txn, out);
            }
            XmlOut::Fragment(fragment) => inline_text(fragment.children(txn), txn, out),
        }
    }
}

fn textblocks<T: ReadTxn>(nodes: impl Iterator<Item = XmlOut>, txn: &T, out: &mut Vec<String>) {
    for node in nodes {
        match node {
            XmlOut::Element(element) => {
                if is_figure(&element) {
                    continue;
                }
                if !TEXTBLOCKS.contains(&element.tag().as_ref()) {
                    textblocks(element.children(txn), txn, out);
                    continue;
                }

                let mut text = String::new();
                inline_text(element.children(txn), txn, &mut text);
                out.push(text);
            }
            XmlOut::Fragment(fragment) => textblocks(fragment.children(txn), txn, out),
            XmlOut::Text(text) => out.push(unmarked(&text, txn)),
        }
    }
}

pub(crate) fn plain_text(doc: &Doc) -> String {
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    let txn = doc.transact();
    let mut blocks = Vec::new();
    textblocks(fragment.children(&txn), &txn, &mut blocks);

    blocks.join("\n")
}

fn is_figure(element: &XmlElementRef) -> bool {
    element.tag().as_ref() == FIGURE
}

fn assets_among<T: ReadTxn>(
    nodes: impl Iterator<Item = XmlOut>,
    txn: &T,
    out: &mut BTreeSet<String>,
) {
    for node in nodes {
        match node {
            XmlOut::Element(element) => {
                if !is_figure(&element) {
                    assets_among(element.children(txn), txn, out);
                    continue;
                }

                if let Some(Out::Any(Any::String(asset))) = element.get_attribute(txn, ASSET)
                    && is_asset_id(&asset)
                {
                    out.insert(asset.to_string());
                }
            }
            XmlOut::Fragment(fragment) => assets_among(fragment.children(txn), txn, out),
            XmlOut::Text(_) => {}
        }
    }
}

pub(crate) fn assets_in(doc: &Doc) -> BTreeSet<String> {
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    let txn = doc.transact();
    let mut assets = BTreeSet::new();
    assets_among(fragment.children(&txn), &txn, &mut assets);

    assets.into_iter().take(MOST_ASSETS).collect()
}

/// Whether a figure's attribute has the shape of an asset's id.
/// Anything else is no asset, whatever a client wrote there.
pub(crate) fn is_asset_id(named: &str) -> bool {
    named.starts_with(ASSET_ID_START)
        && named.len() <= LONGEST_ASSET_ID
        && named
            .bytes()
            .all(|each| each.is_ascii_alphanumeric() || each == b'_')
}

const QUOTE: &str = "quote";

struct QuoteRun {
    at: u32,
    length: u32,
    side: String,
    written: String,
    attrs: Attrs,
}

fn texts_in<T: ReadTxn>(nodes: impl Iterator<Item = XmlOut>, txn: &T, out: &mut Vec<XmlTextRef>) {
    for node in nodes {
        match node {
            XmlOut::Text(text) => out.push(text),
            XmlOut::Element(element) => texts_in(element.children(txn), txn, out),
            XmlOut::Fragment(fragment) => texts_in(fragment.children(txn), txn, out),
        }
    }
}

fn side_of(attrs: &Attrs) -> Option<String> {
    match attrs.get(QUOTE)? {
        Any::Map(held) => match held.get("side") {
            Some(Any::String(side)) => Some(side.to_string()),
            _ => Some("opening".to_owned()),
        },
        _ => None,
    }
}

fn quote_runs<T: ReadTxn>(text: &XmlTextRef, txn: &T, measured: OffsetKind) -> Vec<QuoteRun> {
    let mut runs: Vec<QuoteRun> = Vec::new();
    let mut at = 0;
    let mut open = false;

    for chunk in text.diff(txn, YChange::identity) {
        let Out::Any(Any::String(written)) = chunk.insert else {
            open = false;
            continue;
        };
        let length = match measured {
            OffsetKind::Bytes => written.len() as u32,
            OffsetKind::Utf16 => written.encode_utf16().count() as u32,
        };
        let attrs = chunk.attributes.map(|attrs| *attrs).unwrap_or_default();

        match side_of(&attrs) {
            Some(side) => {
                if open
                    && let Some(run) = runs.last_mut()
                    && run.side == side
                {
                    run.length += length;
                    run.written.push_str(&written);
                } else {
                    runs.push(QuoteRun {
                        at,
                        length,
                        side,
                        written: written.to_string(),
                        attrs,
                    });
                    open = true;
                }
            }
            None => open = false,
        }
        at += length;
    }

    runs
}

pub(crate) fn restyle(doc: &Doc, style: QuotationMarks, change: u64) -> bool {
    let fragment = doc.get_or_insert_xml_fragment(FRAGMENT);
    let restyling = doc.get_or_insert_map(RESTYLING);
    let measured = doc.offset_kind();
    let mut txn = doc.transact_mut();
    if restyled_for_change(&restyling, &txn).is_some_and(|done| done >= change) {
        return false;
    }
    let mut texts = Vec::new();
    texts_in(fragment.children(&txn), &txn, &mut texts);

    for text in texts {
        for run in quote_runs(&text, &txn, measured).into_iter().rev() {
            let wanted = match run.side.as_str() {
                "closing" => style.closing(),
                _ => style.opening(),
            };
            if run.written != wanted {
                text.remove_range(&mut txn, run.at, run.length);
                text.insert_with_attributes(&mut txn, run.at, wanted, run.attrs);
            }
        }
    }
    restyling.insert(
        &mut txn,
        RESTYLED_FOR_CHANGE,
        Any::Number(Number::Int(i64::try_from(change).unwrap_or(i64::MAX))),
    );

    true
}

fn restyled_for_change(restyling: &MapRef, txn: &impl ReadTxn) -> Option<u64> {
    match restyling.get(txn, RESTYLED_FOR_CHANGE)? {
        Out::Any(Any::Number(Number::Int(change))) => u64::try_from(change).ok(),
        _ => None,
    }
}
