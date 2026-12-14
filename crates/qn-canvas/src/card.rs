//! Note cards (phase 18, deliverable 4a): a box on the board that stands
//! for a note of the vault, so the board shows the note itself (its title
//! and first lines, which the host reads from the vault and hands in, see
//! [`CardText`]) rather than a copy. The board draws that text inside the
//! box, in the box's own place among the shapes, so whatever sits above
//! the card covers its text too.
//!
//! A card is an ordinary rectangle that carries the note's id in
//! `customData.qnNote`, the field Excalidraw keeps for its hosts. No new
//! element type is needed: a device on an older version reads the board
//! whole and sees a plain box, where a new type would make it refuse the
//! board (it reads the scene as one list of known types). The id is all a
//! card holds, never the note's title, so a board shared with someone who
//! lacks the note says nothing of it ("nota que você não tem").
//!
//! Analogy: a library's index card. It does not hold the book, only the
//! call number; whoever has the library finds the book from it, and
//! whoever does not still sees that a card is pinned there.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model::{Element, FillStyle, Kind, LINE_HEIGHT, TextAlign, font_css};
use crate::render::{Cmd, parse_color};

/// Where Excalidraw lets a host keep its own data on an element.
const CUSTOM: &str = "customData";
/// The key of the note's id inside `customData`.
const NOTE: &str = "qnNote";

/// A new card's size in board units: room for a title and a few lines.
pub const CARD_WIDTH: f64 = 240.0;
pub const CARD_HEIGHT: f64 = 160.0;
/// The gap between cards added together, laid out in a grid.
pub const CARD_GAP: f64 = 40.0;
/// The most cards one insertion adds: a picker never floods the board.
pub const MAX_CARDS_AT_ONCE: usize = 50;

/// Whether `s` is a note id as the vault writes them: a lowercase UUID
/// (8-4-4-4-12 hex digits). Anything else is never taken for a card, so a
/// hand-edited or foreign `qnNote` can not smuggle text into the index.
pub fn is_note_id(s: &str) -> bool {
    const DASHES: [usize; 4] = [8, 13, 18, 23];
    s.len() == 36
        && s.char_indices().all(|(i, c)| {
            if DASHES.contains(&i) {
                c == '-'
            } else {
                matches!(c, '0'..='9' | 'a'..='f')
            }
        })
}

/// The note a card stands for: only a live rectangle whose `qnNote` is a
/// note id counts.
pub fn card_note(e: &Element) -> Option<&str> {
    if e.kind != Kind::Rectangle || e.is_deleted {
        return None;
    }
    note_in(e.extra.get(CUSTOM))
}

/// The same rule as [`card_note`], read straight from an element's stored
/// JSON: the vault's index (in `qn-core`) uses it, so the board and the
/// index never disagree on what is a card.
pub fn card_note_in_json(v: &Value) -> Option<&str> {
    let live = v.get("isDeleted").and_then(Value::as_bool) != Some(true);
    let boxed = v.get("type").and_then(Value::as_str) == Some("rectangle");
    if !(live && boxed) {
        return None;
    }
    note_in(v.get(CUSTOM))
}

/// The note id kept in a `customData` value, if it is one.
fn note_in(custom: Option<&Value>) -> Option<&str> {
    custom?.get(NOTE)?.as_str().filter(|id| is_note_id(id))
}

/// Makes `e` a card for note `note`, keeping any other custom data.
pub fn mark_card(e: &mut Element, note: &str) {
    let custom = e
        .extra
        .entry(CUSTOM)
        .or_insert_with(|| Value::Object(Map::new()));
    if !custom.is_object() {
        *custom = Value::Object(Map::new());
    }
    if let Value::Object(m) = custom {
        m.insert(NOTE.into(), Value::String(note.to_owned()));
    }
}

/// A card on screen as the host sees it: which box and which note. The
/// board writes the note's text itself (see [`card_text_cmds`]); the host
/// only needs the list to know which notes to read, and to name them for
/// a screen reader. Carrying no position keeps the list the same while
/// the user pans, so the host hears of it only when cards come and go.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CardView {
    pub id: String,
    pub note: String,
}

/// What a card writes inside its box, already in the user's language:
/// the note's title (or the words for a note this device lacks, with
/// `missing` set), an optional short tag under it ("Na lixeira") and the
/// note's first lines.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CardText {
    pub title: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub missing: bool,
}

/// The card's text sizes and margin, in board units: they zoom with it.
const TITLE_SIZE: f64 = 15.0;
const TAG_SIZE: f64 = 12.0;
const BODY_SIZE: f64 = 13.0;
const PAD: f64 = 12.0;
/// The gap between the title (and tag) and the first lines.
const GAP: f64 = 4.0;
/// The colours on a light card (the white paper cards come in): ink, a
/// softer grey and red.
const INK: &str = "#1e1e1e";
const SOFT: &str = "#52525b";
const ALERT: &str = "#b3261e";
/// The same three on a card the user filled with a dark colour.
const INK_ON_DARK: &str = "#f4f4f5";
const SOFT_ON_DARK: &str = "#d4d4d8";
const ALERT_ON_DARK: &str = "#ffb4ab";

/// The inks a card writes with: `(ink, soft, alert)`. A card is an ordinary
/// box, so the user may fill it with any colour; on a solid dark fill the
/// dark inks would vanish, so the light ones are used. The line between the
/// two is where both read equally well: a relative luminance of about 0.19
/// (WCAG's formula, from the sRGB colour). Hachures and transparent fills
/// leave the board's paper showing, so they keep the dark inks.
fn inks(e: &Element) -> (&'static str, &'static str, &'static str) {
    let linear = |c: f32| {
        let c = f64::from(c);
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let dark = e.fill_style == FillStyle::Solid
        && parse_color(&e.background_color).is_some_and(|c| {
            c.alpha >= 0.5
                && 0.2126 * linear(c.red) + 0.7152 * linear(c.green) + 0.0722 * linear(c.blue)
                    < 0.19
        });
    if dark {
        (INK_ON_DARK, SOFT_ON_DARK, ALERT_ON_DARK)
    } else {
        (INK, SOFT, ALERT)
    }
}

/// The commands that write `text` inside card `e`, in the card's own
/// frame (so they turn with it): the title on one line, the tag on the
/// next, then as many lines of the body as fit, the last one ending in
/// "…" when text is left over. A line too wide is cut with "…" too, and
/// nothing goes below the box, so no clip is needed. `measure(font,
/// line)` gives a line's width. A box too small for the title gets none.
pub fn card_text_cmds(
    e: &Element,
    text: &CardText,
    measure: &dyn Fn(&str, &str) -> f64,
) -> Vec<Cmd> {
    let b = e.local_bounds();
    let (left, width, bottom) = (b.min.x + PAD, b.width() - 2.0 * PAD, b.max.y - PAD);
    let font = |weight: &str, size: f64| format!("{weight}{size}px {}", font_css(2));
    let mut out = Vec::new();
    let mut y = b.min.y + PAD;
    // Writes one block of lines at `y` and moves `y` below it, if it fits
    // above the bottom margin; says whether it did.
    let mut put = |y: &mut f64, lines: Vec<String>, font: String, size: f64, color: &str| {
        let tall = lines.len() as f64 * size * LINE_HEIGHT;
        if lines.is_empty() || *y + tall > bottom + 0.01 {
            return false;
        }
        out.push(Cmd::Text {
            lines,
            x: left,
            y: *y,
            font,
            size,
            color: color.to_owned(),
            align: TextAlign::Left,
        });
        *y += tall;
        true
    };
    if width <= 0.0 {
        return Vec::new();
    }
    let (ink, soft, alert) = inks(e);
    let title_font = font(if text.missing { "italic " } else { "bold " }, TITLE_SIZE);
    let title = fit(text.title.trim(), &title_font, width, measure);
    if !put(
        &mut y,
        vec![title],
        title_font,
        TITLE_SIZE,
        if text.missing { soft } else { ink },
    ) {
        return Vec::new();
    }
    if !text.tag.is_empty() {
        let tag_font = font("", TAG_SIZE);
        let tag = fit(&text.tag, &tag_font, width, measure);
        put(&mut y, vec![tag], tag_font, TAG_SIZE, alert);
    }
    let room = ((bottom - y - GAP) / (BODY_SIZE * LINE_HEIGHT)).floor();
    if room >= 1.0 {
        let body_font = font("", BODY_SIZE);
        // An excerpt is short; this bound only keeps a long one cheap.
        let body: String = text.body.chars().take(MAX_BODY).collect();
        let lines = wrap(&body, &body_font, width, room as usize, measure);
        y += GAP;
        put(&mut y, lines, body_font, BODY_SIZE, soft);
    }
    out.insert(
        0,
        Cmd::Begin {
            origin: e.origin(),
            pivot: e.local_center(),
            angle: e.angle,
            alpha: (e.opacity / 100.0).clamp(0.0, 1.0),
        },
    );
    out.push(Cmd::End);
    out
}

/// The most characters of a body laid out: more than any card can show.
const MAX_BODY: usize = 1_000;

/// `line` as it fits in `width`: whole, or cut at a character and ended
/// with "…" (found by halving, so a long line costs few measures).
fn fit(line: &str, font: &str, width: f64, measure: &dyn Fn(&str, &str) -> f64) -> String {
    if measure(font, line) <= width {
        return line.to_owned();
    }
    let chars: Vec<char> = line.chars().collect();
    // The longest start that still fits with the "…" after it.
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let cut: String = chars[..mid].iter().collect::<String>() + "…";
        if measure(font, &cut) <= width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_owned() + "…"
}

/// `text` broken at the spaces into lines that fit in `width` (a word
/// wider than a line is cut), at most `max` of them, the last ending in
/// "…" when text is left over.
fn wrap(
    text: &str,
    font: &str,
    width: f64,
    max: usize,
    measure: &dyn Fn(&str, &str) -> f64,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if measure(font, &tried) <= width {
            line = tried;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if lines.len() > max {
            break;
        }
        line = fit(word, font, width, measure);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > max {
        lines.truncate(max);
        if let Some(last) = lines.last_mut() {
            *last = fit(
                &format!("{}…", last.trim_end_matches('…')),
                font,
                width,
                measure,
            );
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::pt;
    use crate::model::Style;

    const ID: &str = "3f2a0c1e-5b6d-4e7f-8a9b-0c1d2e3f4a5b";

    fn rect() -> Element {
        Element::new(
            "r".into(),
            Kind::Rectangle,
            pt(0.0, 0.0),
            &Style::default(),
            1,
        )
    }

    /// A measure where every character is 8 units wide, whatever the font.
    fn eight(_: &str, line: &str) -> f64 {
        8.0 * line.chars().count() as f64
    }

    /// The lines of each text block `card_text_cmds` writes, with its colour.
    fn blocks(cmds: &[Cmd]) -> Vec<(Vec<String>, String)> {
        cmds.iter()
            .filter_map(|c| match c {
                Cmd::Text { lines, color, .. } => Some((lines.clone(), color.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_index_reads_cards_by_the_same_rule_as_the_board() {
        let mut e = rect();
        mark_card(&mut e, ID);
        let json = serde_json::to_value(&e).unwrap();
        assert_eq!(card_note_in_json(&json), Some(ID));
        for (key, value) in [
            ("isDeleted", serde_json::json!(true)),
            ("type", serde_json::json!("ellipse")),
            (CUSTOM, serde_json::json!({ NOTE: ID.to_uppercase() })),
            (CUSTOM, serde_json::json!("not an object")),
        ] {
            let mut bad = json.clone();
            bad[key] = value;
            assert_eq!(card_note_in_json(&bad), None, "{key}");
            let back: Element = serde_json::from_value(bad).unwrap();
            assert_eq!(card_note(&back), None, "{key}");
        }
    }

    #[test]
    fn a_card_writes_its_title_tag_and_as_many_lines_as_fit() {
        let mut e = rect();
        (e.width, e.height) = (CARD_WIDTH, CARD_HEIGHT);
        // 216 units across: 27 characters of 8.
        let text = CardText {
            title: "Metabolismo da glicose no fígado".into(),
            tag: "Na lixeira".into(),
            body: "um dois três quatro cinco seis sete oito nove dez onze doze treze catorze quinze dezesseis dezessete dezoito dezenove vinte vinte e um vinte e dois vinte e três vinte e quatro".into(),
            missing: false,
        };
        let cmds = card_text_cmds(&e, &text, &eight);
        assert!(matches!(cmds[0], Cmd::Begin { .. }) && matches!(cmds.last(), Some(Cmd::End)));
        let b = blocks(&cmds);
        assert_eq!(
            b[0],
            (
                vec!["Metabolismo da glicose no…".to_owned()],
                INK.to_owned()
            )
        );
        assert_eq!(b[1], (vec!["Na lixeira".to_owned()], ALERT.to_owned()));
        let body = &b[2].0;
        // 136 units of height left: 15·1.25 + 12·1.25 + 4 taken, room for 6 lines of 13·1.25.
        assert_eq!(body.len(), 6, "{body:?}");
        assert!(body.iter().all(|l| eight("", l) <= 216.0), "{body:?}");
        assert!(body.last().unwrap().ends_with('…'), "{body:?}");
        assert_eq!(body[0], "um dois três quatro cinco");
    }

    #[test]
    fn a_missing_note_reads_softly_and_a_tiny_card_writes_nothing() {
        let mut e = rect();
        (e.width, e.height) = (CARD_WIDTH, CARD_HEIGHT);
        let text = CardText {
            title: "Nota que você não tem".into(),
            missing: true,
            ..CardText::default()
        };
        let b = blocks(&card_text_cmds(&e, &text, &eight));
        assert_eq!(
            b,
            vec![(vec!["Nota que você não tem".to_owned()], SOFT.to_owned())]
        );
        (e.width, e.height) = (CARD_WIDTH, 30.0);
        assert!(card_text_cmds(&e, &text, &eight).is_empty());
        (e.width, e.height) = (20.0, CARD_HEIGHT);
        assert!(card_text_cmds(&e, &text, &eight).is_empty());
    }

    #[test]
    fn a_card_filled_dark_writes_in_light_ink() {
        let mut e = rect();
        (e.width, e.height) = (CARD_WIDTH, CARD_HEIGHT);
        let text = CardText {
            title: "Métodos".into(),
            tag: "Na lixeira".into(),
            body: "texto".into(),
            missing: false,
        };
        let colours = |e: &Element| -> Vec<String> {
            blocks(&card_text_cmds(e, &text, &eight))
                .into_iter()
                .map(|(_, c)| c)
                .collect()
        };
        (e.fill_style, e.background_color) = (FillStyle::Solid, "#ffffff".into());
        assert_eq!(colours(&e), [INK, ALERT, SOFT]);
        // Navy and black are dark; a light yellow is not.
        for dark in ["#1e3a8a", "#000", "#000000ff"] {
            e.background_color = dark.into();
            assert_eq!(
                colours(&e),
                [INK_ON_DARK, ALERT_ON_DARK, SOFT_ON_DARK],
                "{dark}"
            );
        }
        e.background_color = "#fff3bf".into();
        assert_eq!(colours(&e), [INK, ALERT, SOFT]);
        // A dark hachure or a see-through dark fill leaves the paper showing.
        (e.fill_style, e.background_color) = (FillStyle::Hachure, "#000000".into());
        assert_eq!(colours(&e), [INK, ALERT, SOFT]);
        (e.fill_style, e.background_color) = (FillStyle::Solid, "#00000033".into());
        assert_eq!(colours(&e), [INK, ALERT, SOFT]);
    }

    #[test]
    fn a_word_wider_than_the_line_is_cut_and_short_text_stays_whole() {
        assert_eq!(wrap("abcdefghij", "", 40.0, 3, &eight), vec!["abcd…"]);
        assert_eq!(wrap("ab cd", "", 40.0, 3, &eight), vec!["ab cd"]);
        assert_eq!(wrap("ab cd ef gh", "", 40.0, 1, &eight), vec!["ab c…"]);
        assert!(wrap("", "", 40.0, 3, &eight).is_empty());
        assert_eq!(fit("abc", "", 0.0, &eight), "…");
    }

    #[test]
    fn only_a_lowercase_uuid_is_a_note_id() {
        assert!(is_note_id(ID));
        for bad in [
            "",
            "x",
            &ID.to_uppercase(),
            &ID[..35],
            &format!("{ID}0"),
            "3f2a0c1e_5b6d-4e7f-8a9b-0c1d2e3f4a5b",
            "3f2a0c1e-5b6d-4e7f-8a9b-0c1d2e3f4a5g",
            "ééééééééééééééééééé",
        ] {
            assert!(!is_note_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_marked_rectangle_is_a_card_and_survives_json() {
        let mut e = rect();
        e.extra
            .insert(CUSTOM.into(), serde_json::json!({ "other": 1 }));
        mark_card(&mut e, ID);
        assert_eq!(card_note(&e), Some(ID));
        let back: Element = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(card_note(&back), Some(ID));
        // What another host kept beside it stays.
        assert_eq!(back.extra[CUSTOM]["other"], 1);
    }

    #[test]
    fn not_a_card_when_deleted_another_kind_or_a_bad_id() {
        let mut e = rect();
        mark_card(&mut e, ID);
        e.is_deleted = true;
        assert_eq!(card_note(&e), None);

        let mut ellipse = Element::new(
            "e".into(),
            Kind::Ellipse,
            pt(0.0, 0.0),
            &Style::default(),
            1,
        );
        mark_card(&mut ellipse, ID);
        assert_eq!(card_note(&ellipse), None);

        let mut junk = rect();
        mark_card(&mut junk, "não é um id");
        assert_eq!(card_note(&junk), None);

        let mut odd = rect();
        odd.extra.insert(CUSTOM.into(), Value::String("x".into()));
        mark_card(&mut odd, ID);
        assert_eq!(card_note(&odd), Some(ID));
    }
}
