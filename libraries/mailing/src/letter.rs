use std::fmt::{self, Display, Formatter};
use std::sync::LazyLock;

use maud::{DOCTYPE, Html, html};
use speech::{Catalogue, Language};

use crate::{LOGO_CONTENT_ID, Mail};

/// The few words the layout says itself, in every language.
static WORDS: LazyLock<Catalogue> = LazyLock::new(|| {
    Catalogue::of(&[
        (Language::English, include_str!("../words/en.ftl")),
        (Language::German, include_str!("../words/de.ftl")),
        (Language::Spanish, include_str!("../words/es.ftl")),
        (Language::French, include_str!("../words/fr.ftl")),
        (Language::Portuguese, include_str!("../words/pt-BR.ftl")),
    ])
});

const GROUND: &str = "margin:0;padding:0;background:#efe8dc;";
const AROUND: &str = "padding:32px 16px;";
const COLUMN: &str =
    "max-width:560px;font-family:Lexend, 'Segoe UI', Helvetica, Arial, sans-serif;color:#1d3b47;";
const LOGO: &str = "vertical-align:middle;border:0;";
const NAME: &str =
    "font-family:Newsreader, Georgia, serif;font-size:22px;font-weight:600;vertical-align:middle;";
const HOST: &str = "font-size:12px;color:#6f6659;";
const CARD: &str = "background:#fdfaf5;border:1px solid #e6ddcf;border-radius:12px;padding:32px;";
const HEADING: &str = "margin:0;font-family:Newsreader, Georgia, serif;font-weight:500;font-size:28px;line-height:1.2;";
const TEXT: &str = "margin:18px 0 0;font-size:15px;line-height:1.6;";
const ITEM: &str = "margin-top:18px;border:1px solid #e6ddcf;border-radius:8px;";
const ITEM_INSIDE: &str = "padding:14px 16px;";
const ITEM_LINE: &str = "font-size:12px;color:#6f6659;";
const ITEM_NAME: &str = "font-family:Newsreader, Georgia, serif;font-size:19px;font-weight:500;";
const BUTTON_ROW: &str = "margin-top:18px;";
const BUTTON: &str = "background:#8c5f27;border-radius:8px;";
const BUTTON_LINK: &str = "display:inline-block;padding:13px 24px;color:#fdfaf5;text-decoration:none;font-size:15px;font-weight:500;";
const WRITTEN_OUT: &str =
    "margin:8px 0 0;font-size:12px;line-height:1.5;color:#6f6659;word-break:break-all;";
const NOTE: &str = "margin:18px 0 0;background:#f4ede2;border-radius:8px;padding:14px 16px;font-size:14px;line-height:1.55;";
const CODE: &str = "margin:18px 0 0;background:#f4ede2;border-radius:8px;padding:18px;text-align:center;font-family:Consolas, Menlo, monospace;font-size:34px;letter-spacing:8px;font-weight:500;";
const QUOTE: &str = "margin-top:18px;border:1px solid #e6ddcf;border-radius:8px;";
const QUOTE_INSIDE: &str = "padding:16px;";
const PASSAGE_LABEL: &str = "font-size:12px;color:#6f6659;";
const PASSAGE: &str =
    "margin:8px 0 12px;font-family:Newsreader, Georgia, serif;font-size:17px;line-height:1.5;";
const PASSAGE_MARKED: &str = "background:#f1dfbf;padding:1px 2px;";
const INITIALS: &str = "width:28px;height:28px;border-radius:14px;background:#8c5f27;color:#fdfaf5;font-size:12px;font-weight:500;text-align:center;vertical-align:middle;";
const WRITER: &str = "padding-left:10px;vertical-align:top;";
const WRITER_NAME: &str = "font-size:13px;font-weight:500;";
const SAID: &str = "margin:2px 0 0;font-size:14px;line-height:1.55;";
const MENTION: &str = "color:#8c5f27;font-weight:500;";
const FOOT: &str = "padding:16px 8px 0;font-size:12px;line-height:1.55;color:#6f6659;";
const WHY: &str = "margin:0 0 10px;";
const WAYS_OUT: &str = "margin:0;";
const WAY_OUT: &str = "color:#6f6659;";

/// A mail as it is laid out: a heading, then its blocks, then a foot saying why it came and the ways out.
/// Both the plain text and the HTML of a mail are made from it, so they say the same.
/// Whatever it holds is text: the HTML escapes all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    pub heading: String,
    pub blocks: Vec<Block>,
    pub foot: Vec<Foot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// A paragraph.
    Text(String),
    /// What the mail is about, in a box of its own: a line above, its name, and a line below.
    Item {
        above: Option<String>,
        name: String,
        below: Option<String>,
    },
    /// The one thing to do, as a button.
    /// Its link is written out beneath it, for mail programs that show no buttons.
    Button { label: String, link: Link },
    /// Something to heed, in a shaded box.
    Note(String),
    /// A code to type, set large.
    Code(String),
    /// What someone wrote, quoted: the passage it is on, if any, then who wrote it, by name, and what they said.
    Quote {
        passage: Option<Passage>,
        by: String,
        said: Vec<Said>,
    },
}

/// A passage quoted, under a line saying what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub label: String,
    pub text: String,
}

/// A stretch of what someone wrote: text as it was written, or someone mentioned, by the name they are shown with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Text(String),
    Mention(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Foot {
    /// Why the mail came.
    Why(String),
    /// A way out, such as forgetting the address or changing which mails come.
    WayOut { label: String, link: Link },
}

/// A link a mail leads to, always into the instance itself.
/// It is the instance's origin, as whoever runs it set it, followed by a path Weaveling wrote.
/// So no other address can be put into a mail, whatever someone typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link(String);

impl Link {
    /// The link to a path on the instance at `origin`.
    /// The path begins with a slash and may end with a query or a fragment.
    pub fn into_instance(origin: &str, path: &str) -> Self {
        Self(format!(
            "{}/{}",
            origin.trim_end_matches('/'),
            path.trim_start_matches('/')
        ))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The host an instance is served at, as a mail names it, from its origin.
pub fn host_of(origin: &str) -> &str {
    origin
        .split_once("://")
        .map_or(origin, |(_, host)| host)
        .trim_end_matches('/')
}

impl Display for Link {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Letter {
    /// The mail this letter goes out as, to an address, in the language its words are in.
    /// It names the instance by its host above the card, where `origin` tells where the instance is served.
    pub fn mail(
        &self,
        to: &str,
        subject: String,
        origin: Option<&str>,
        language: Language,
    ) -> Mail {
        Mail {
            to: to.to_owned(),
            body: self.text(),
            html: self.html(&subject, origin, language).into_string(),
            subject,
            unsubscribe_link: None,
            caused_by: None,
        }
    }

    fn text(&self) -> String {
        let blocks = self
            .blocks
            .iter()
            .map(|block| match block {
                Block::Text(text) | Block::Note(text) | Block::Code(text) => text.clone(),
                Block::Item { above, name, below } => {
                    let named = match above {
                        Some(above) => format!("  {above} \u{b7} {name}"),
                        None => format!("  {name}"),
                    };
                    match below {
                        Some(below) => format!("{named}\n  {below}"),
                        None => named,
                    }
                }
                Block::Button { label, link } => format!("{label}:\n{link}"),
                Block::Quote { passage, by, said } => {
                    let quoted = |text: &str| {
                        text.lines()
                            .map(|line| format!("> {line}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    let said = quoted(&crate::letter::said_text(said));
                    match passage {
                        Some(Passage { label, text }) => {
                            format!("{label}\n{}\n\n{by}:\n{said}", quoted(text))
                        }
                        None => format!("{by}:\n{said}"),
                    }
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n");
        let why = self.whys().collect::<Vec<_>>().join("\n");
        let ways_out = self
            .ways_out()
            .map(|(label, link)| format!("{label}:\n{link}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let foot = [why, ways_out]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        if foot.is_empty() {
            return format!("{}\n\n{blocks}", self.heading);
        }

        format!("{}\n\n{blocks}\n\n--\n{foot}", self.heading)
    }

    fn html(&self, subject: &str, origin: Option<&str>, language: Language) -> Html {
        let host = origin.map_or("", crate::letter::host_of);
        let ways_out = self.ways_out().collect::<Vec<_>>();

        html! {
            (DOCTYPE)
            html lang=(language.tag()) {
                head {
                    meta charset="utf-8";
                    meta name="viewport" content="width=device-width";
                    title { (subject) }
                }
                body style=(GROUND) {
                    table role="presentation" width="100%" cellpadding="0" cellspacing="0" style=(GROUND) {
                        tr { td align="center" style=(AROUND) {
                            table role="presentation" width="100%" cellpadding="0" cellspacing="0" style=(COLUMN) {
                                tr { td style="padding:0 0 16px;" {
                                    table role="presentation" width="100%" cellpadding="0" cellspacing="0" {
                                        tr {
                                            td {
                                                img src={ "cid:" (LOGO_CONTENT_ID) } width="44" height="30" alt="" style=(LOGO);
                                                " "
                                                span style=(NAME) { "Weaveling" }
                                            }
                                            td align="right" style=(HOST) { (host) }
                                        }
                                    }
                                } }
                                tr { td style=(CARD) {
                                    h1 style=(HEADING) { (self.heading) }
                                    @for block in &self.blocks {
                                        (crate::letter::block_html(block, language))
                                    }
                                } }
                                tr { td style=(FOOT) {
                                    @for why in self.whys() {
                                        p style=(WHY) { (why) }
                                    }
                                    @if !ways_out.is_empty() {
                                        p style=(WAYS_OUT) {
                                            @for (each, (label, link)) in ways_out.iter().enumerate() {
                                                @if each > 0 { " \u{b7} " }
                                                a href=(link) style=(WAY_OUT) { (label) }
                                            }
                                        }
                                    }
                                } }
                            }
                        } }
                    }
                }
            }
        }
    }

    fn whys(&self) -> impl Iterator<Item = &str> {
        self.foot.iter().filter_map(|foot| match foot {
            Foot::Why(why) => Some(why.as_str()),
            Foot::WayOut { .. } => None,
        })
    }

    fn ways_out(&self) -> impl Iterator<Item = (&str, &Link)> {
        self.foot.iter().filter_map(|foot| match foot {
            Foot::WayOut { label, link } => Some((label.as_str(), link)),
            Foot::Why(_) => None,
        })
    }
}

fn block_html(block: &Block, language: Language) -> Html {
    html! {
        @match block {
            Block::Text(text) => p style=(TEXT) { (crate::letter::lines(text)) },
            Block::Item { above, name, below } => {
                table role="presentation" width="100%" cellpadding="0" cellspacing="0" style=(ITEM) {
                    tr { td style=(ITEM_INSIDE) {
                        @if let Some(above) = above { div style=(ITEM_LINE) { (above) } }
                        div style=(ITEM_NAME) { (name) }
                        @if let Some(below) = below { div style=(ITEM_LINE) { (below) } }
                    } }
                }
            }
            Block::Button { label, link } => {
                table role="presentation" cellpadding="0" cellspacing="0" style=(BUTTON_ROW) {
                    tr { td style=(BUTTON) {
                        a href=(link) style=(BUTTON_LINK) { (label) }
                    } }
                }
                p style=(WRITTEN_OUT) {
                    (WORDS.say(language, "written-out", &[])) " "
                    a href=(link) style=(WAY_OUT) { (link) }
                }
            }
            Block::Note(text) => p style=(NOTE) { (crate::letter::lines(text)) },
            Block::Code(code) => p style=(CODE) { (code) },
            Block::Quote { passage, by, said } => {
                table role="presentation" width="100%" cellpadding="0" cellspacing="0" style=(QUOTE) {
                    tr { td style=(QUOTE_INSIDE) {
                        @if let Some(Passage { label, text }) = passage {
                            div style=(PASSAGE_LABEL) { (label) }
                            p style=(PASSAGE) {
                                span style=(PASSAGE_MARKED) { (crate::letter::lines(text)) }
                            }
                        }
                        table role="presentation" cellpadding="0" cellspacing="0" {
                            tr {
                                td width="28" height="28" style=(INITIALS) { (crate::letter::initials(by)) }
                                td style=(WRITER) {
                                    div style=(WRITER_NAME) { (by) }
                                    p style=(SAID) {
                                        @for stretch in said {
                                            @match stretch {
                                                Said::Text(text) => (crate::letter::lines(text)),
                                                Said::Mention(name) => span style=(MENTION) { "@" (name) },
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } }
                }
            }
        }
    }
}

/// What someone said as plain text, each mention set apart by an @ before the name.
fn said_text(said: &[Said]) -> String {
    said.iter()
        .map(|stretch| match stretch {
            Said::Text(text) => text.clone(),
            Said::Mention(name) => format!("@{name}"),
        })
        .collect()
}

/// The first letters of the first two words of a name, as its circle shows them.
fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// Text as HTML, each of its lines kept.
fn lines(text: &str) -> Html {
    html! {
        @for (each, line) in text.lines().enumerate() {
            @if each > 0 { br; }
            (line)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "https://weaveling.example";

    fn an_invitation() -> Letter {
        Letter {
            heading: "Ada Lovelace shares a chapter with you".to_owned(),
            blocks: vec![
                Block::Item {
                    above: Some("The Loom".to_owned()),
                    name: "Chapter 3".to_owned(),
                    below: Some("Open until 31 January 2027".to_owned()),
                },
                Block::Text("Read it and comment on any passage.".to_owned()),
                Block::Button {
                    label: "Start reading".to_owned(),
                    link: Link::into_instance(ORIGIN, "/shared/token"),
                },
                Block::Note("This link is for you alone.".to_owned()),
            ],
            foot: vec![
                Foot::Why("You get this mail because Ada Lovelace typed your address.".to_owned()),
                Foot::WayOut {
                    label: "No more mails from weaveling.example".to_owned(),
                    link: Link::into_instance(ORIGIN, "/unsubscribe#token"),
                },
            ],
        }
    }

    #[test]
    fn the_plain_text_says_the_heading_the_blocks_and_the_foot_with_every_link_written_out() {
        // given: an invitation laid out as a letter
        let letter = an_invitation();

        // when: it goes out as a mail
        let mail = letter.mail(
            "lena@example.org",
            "Ada Lovelace invites you".to_owned(),
            Some(ORIGIN),
            Language::English,
        );

        // then: its plain text says it all in order, each link written out after its label
        assert_eq!(
            mail.body,
            "Ada Lovelace shares a chapter with you\n\n  \
             The Loom \u{b7} Chapter 3\n  Open until 31 January 2027\n\n\
             Read it and comment on any passage.\n\n\
             Start reading:\nhttps://weaveling.example/shared/token\n\n\
             This link is for you alone.\n\n\
             --\nYou get this mail because Ada Lovelace typed your address.\n\n\
             No more mails from weaveling.example:\nhttps://weaveling.example/unsubscribe#token"
        );
        assert_eq!(mail.to, "lena@example.org");
        assert_eq!(mail.subject, "Ada Lovelace invites you");
        assert_eq!(mail.unsubscribe_link, None);
    }

    #[test]
    fn the_html_shows_the_logo_the_instance_and_every_link() {
        // given: an invitation laid out as a letter
        let letter = an_invitation();

        // when: it goes out as a mail
        let mail = letter.mail(
            "lena@example.org",
            "Ada Lovelace invites you".to_owned(),
            Some(ORIGIN),
            Language::English,
        );

        // then: its HTML shows the logo attached to the mail, and the instance by its host
        assert!(mail.html.contains("src=\"cid:weaveling-logo\""));
        assert!(mail.html.contains(">weaveling.example</td>"));
        // and: the button leads to its link, also written out beneath it, as do the ways out
        assert!(
            mail.html
                .contains("href=\"https://weaveling.example/shared/token\"")
        );
        assert!(
            mail.html
                .contains(">https://weaveling.example/shared/token</a>")
        );
        assert!(
            mail.html
                .contains("href=\"https://weaveling.example/unsubscribe#token\"")
        );
        assert!(
            mail.html
                .contains("<title>Ada Lovelace invites you</title>")
        );
    }

    #[test]
    fn what_people_wrote_is_never_taken_as_html() {
        // given: a letter naming a work as someone typed it
        let letter = Letter {
            heading: "A <b>bold</b> \"title\"".to_owned(),
            blocks: vec![
                Block::Text("Tom & Jerry\nsecond line".to_owned()),
                Block::Code("123456".to_owned()),
            ],
            foot: Vec::new(),
        };

        // when: it goes out as a mail
        let mail = letter.mail(
            "ada@example.org",
            "<script>".to_owned(),
            None,
            Language::English,
        );

        // then: the HTML shows each as text, keeping its lines
        assert!(
            mail.html
                .contains("A &lt;b&gt;bold&lt;/b&gt; &quot;title&quot;")
        );
        assert!(mail.html.contains("Tom &amp; Jerry<br>second line"));
        assert!(mail.html.contains("<title>&lt;script&gt;</title>"));
        assert!(!mail.html.contains("<script>"));
        // and: the plain text keeps it as it was typed, with no foot where it has none
        assert_eq!(
            mail.body,
            "A <b>bold</b> \"title\"\n\nTom & Jerry\nsecond line\n\n123456"
        );
    }

    #[test]
    fn a_letter_goes_out_in_the_language_asked_for_whatever_it_says() {
        // when: an invitation goes out in German
        let mail = an_invitation().mail(
            "lena@example.org",
            "Ada Lovelace invites you".to_owned(),
            Some(ORIGIN),
            Language::German,
        );

        // then: its HTML says it is German, and the layout's own words are German
        assert!(mail.html.contains("<html lang=\"de\">"));
        assert!(mail.html.contains("Oder öffne diesen Link: <a"));
    }

    fn a_mention() -> Letter {
        Letter {
            heading: "Ada Lovelace mentioned you".to_owned(),
            blocks: vec![Block::Quote {
                passage: Some(Passage {
                    label: "On a passage:".to_owned(),
                    text: "The shuttle flew <back> & forth.".to_owned(),
                }),
                by: "Ada Lovelace".to_owned(),
                said: vec![
                    Said::Mention("Bo Chen".to_owned()),
                    Said::Text(" does this match?\nIt should feel <b>heavier</b>.".to_owned()),
                ],
            }],
            foot: Vec::new(),
        }
    }

    #[test]
    fn a_quote_says_the_passage_then_who_wrote_what_each_line_set_apart_in_the_plain_text() {
        // when: a mention quoting a passage and a comment goes out as a mail
        let mail = a_mention().mail(
            "bo@example.org",
            "Ada Lovelace mentioned you".to_owned(),
            None,
            Language::English,
        );

        // then: the plain text quotes each line, the mention set apart by an @
        assert_eq!(
            mail.body,
            "Ada Lovelace mentioned you\n\n\
             On a passage:\n> The shuttle flew <back> & forth.\n\n\
             Ada Lovelace:\n> @Bo Chen does this match?\n> It should feel <b>heavier</b>."
        );
    }

    #[test]
    fn a_quote_shows_the_passage_marked_and_the_writer_by_initials_name_and_words_never_as_html() {
        // when: a mention quoting a passage and a comment goes out as a mail
        let mail = a_mention().mail(
            "bo@example.org",
            "Ada Lovelace mentioned you".to_owned(),
            None,
            Language::English,
        );

        // then: the passage is marked, under its label
        assert!(mail.html.contains(">On a passage:</div>"));
        assert!(
            mail.html
                .contains("The shuttle flew &lt;back&gt; &amp; forth.")
        );
        // and: the writer shows by initials and name, the mention set apart, each line kept
        assert!(mail.html.contains(">AL</td>"));
        assert!(mail.html.contains(">Ada Lovelace</div>"));
        assert!(mail.html.contains(">@Bo Chen</span> does this match?<br>"));
        assert!(
            mail.html
                .contains("It should feel &lt;b&gt;heavier&lt;/b&gt;.")
        );
    }

    #[test]
    fn a_quote_on_no_passage_says_only_who_wrote_what() {
        // given: a comment quoted on no passage
        let letter = Letter {
            heading: "Ada mentioned you".to_owned(),
            blocks: vec![Block::Quote {
                passage: None,
                by: "ada".to_owned(),
                said: vec![Said::Text("Look here.".to_owned())],
            }],
            foot: Vec::new(),
        };

        // when: it goes out as a mail
        let mail = letter.mail("bo@example.org", "Ada".to_owned(), None, Language::English);

        // then: it says who wrote what, a single name giving a single initial
        assert_eq!(mail.body, "Ada mentioned you\n\nada:\n> Look here.");
        assert!(mail.html.contains(">A</td>"));
        assert!(!mail.html.contains("On a passage"));
    }

    #[test]
    fn every_language_says_what_english_says_in_the_layout() {
        // expect: the layout's words are alike in every language
        assert_eq!(WORDS.unalike(), Vec::<String>::new());
    }

    #[test]
    fn a_link_leads_into_the_instance_whichever_scheme_it_is_served_with() {
        // expect: a link is the origin followed by the path, with one slash between them
        assert_eq!(
            Link::into_instance("https://weaveling.example/", "/shared/token").as_str(),
            "https://weaveling.example/shared/token"
        );
        assert_eq!(
            Link::into_instance("http://192.168.1.20:3000", "guest/forget#token").to_string(),
            "http://192.168.1.20:3000/guest/forget#token"
        );
    }
}
