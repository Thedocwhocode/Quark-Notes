//! What a PDF says about itself: the article's DOI and the details its
//! maker wrote inside the file, read with `lopdf`. This is the first layer
//! of a reference made from a PDF; nothing is looked up online.
//!
//! The places looked at, in order of trust:
//! 1. the XMP metadata (`prism:doi`, `dc:title`, `dc:creator`, the journal
//!    and its date), which publishers fill in;
//! 2. the document information dictionary (Title, Author, Subject,
//!    Keywords, and a `doi` key some publishers add);
//! 3. the text of the first two pages, for a DOI printed there. That one
//!    is never taken as the article's DOI, since it may belong to an
//!    article the pages cite: it is handed back apart, as `printed_doi`,
//!    for the person to check, and only when those pages print one DOI and
//!    no other.
//!
//! The file comes from anywhere, so the reader is bounded: each stream
//! inflates to a few megabytes at most, and all the object streams of a
//! file share one budget, so a file made of many small streams that each
//! inflate a lot cannot use memory without end. `lopdf` also opens an
//! object stream on its own when a stream's `/Length` is kept in one; the
//! streams it could open that way are measured before the file is read,
//! and only when together they could inflate past a second budget is the
//! limit on each stream lowered, to that budget shared out among them. The
//! passes made over the file before `lopdf` reads it stay linear in its
//! size, or stop at a bound and take the stricter limit. A document that will not
//! parse gives nothing (never an error the person has to understand), and a
//! panic in the parser is caught and treated the same way.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use lopdf::content::{Content, Operation};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, Stream, StringFormat};

use crate::{Date, Name, Reference, find_doi, find_dois, normalize_doi};

/// The most a single stream may inflate to while the file is read.
const MAX_INFLATE: usize = 16 * 1024 * 1024;
/// The most all the object streams of one file may inflate to, together.
const MAX_INFLATE_TOTAL: usize = 64 * 1024 * 1024;
/// An encrypted file shares [`MAX_INFLATE_TOTAL`] out among its streams;
/// below this much for each, it is not read at all.
const MIN_ENCRYPTED_INFLATE: usize = 64 * 1024;
/// The most the object streams that `lopdf` opens to read a `/Length` may
/// inflate to, together (see [`load_options`]).
const MAX_LENGTH_INFLATE_TOTAL: usize = 64 * 1024 * 1024;
/// The most one page's text may inflate to.
const MAX_PAGE_TEXT: usize = 4 * 1024 * 1024;
/// How many leading pages are searched for a printed DOI.
const DOI_PAGES: u32 = 2;
/// The longest a title or name read from the file may be.
const MAX_FIELD: usize = 1000;

/// Where the article's DOI was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoiSource {
    /// The XMP metadata or the document information dictionary.
    Metadata,
}

/// What [`read_pdf`] found. `reference` is empty where the file says
/// nothing; `title` falls back to nothing (the caller names it after the
/// file).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PdfDetails {
    pub reference: Reference,
    pub doi_source: Option<DoiSource>,
    /// The one DOI the first pages print, when the metadata gave none. It
    /// is not in `reference`: it may be the DOI of an article those pages
    /// cite, so it is never used to match or kept as the article's own.
    pub printed_doi: Option<String>,
    /// The file is encrypted (it has an owner or user password): its
    /// details may be unreadable, but it is still kept.
    pub encrypted: bool,
}

/// True when `bytes` starts like a PDF ("%PDF-", after at most a few
/// bytes some writers put first).
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    bytes.windows(5).take(1024).any(|w| w == b"%PDF-")
}

/// Reads the DOI and details a PDF carries. Never fails: a file it cannot
/// read gives empty details.
pub fn read_pdf(bytes: &[u8]) -> PdfDetails {
    read_bounded(bytes, MAX_INFLATE_TOTAL)
}

/// The text of the first `pages` pages, as the reader finds it, for a
/// model to read: at most `max_chars` characters. Never fails: a file that
/// will not parse, or an encrypted one that will not open without its
/// password, gives an empty string. Bounded the same way as [`read_pdf`].
pub fn first_pages_text(bytes: &[u8], pages: u32, max_chars: usize) -> String {
    joined_text(first_pages_texts(bytes, pages, max_chars))
}

/// The pages' texts from [`first_pages_texts`] run together in order, the
/// page numbers dropped: what [`first_pages_text`] gives for the same file.
pub fn joined_text(pages: Vec<(u32, String)>) -> String {
    pages.into_iter().map(|(_, text)| text).collect()
}

/// [`first_pages_text`] page by page: each page's number (the first is 1)
/// with its text, so what is read from it can say which page it came
/// from. Pages with no text (or only spaces) are left out; together the texts hold at most
/// `max_chars` characters.
pub fn first_pages_texts(bytes: &[u8], pages: u32, max_chars: usize) -> Vec<(u32, String)> {
    std::panic::catch_unwind(|| pages_text(bytes, pages, max_chars, MAX_INFLATE_TOTAL))
        .unwrap_or_default()
}

/// What a copy of the first pages leaves out of the catalog: the XMP
/// metadata, the outline and named destinations (they point at pages that
/// are gone), embedded files and scripts (`Names`), form fields and what
/// was typed in them, actions run on opening, the structure tree, the
/// article threads, the private data of the program that made the file
/// (`PieceInfo`), a portfolio's list of files (`Collection`) and the files
/// associated with the document (`AF`, which reach embedded files without
/// going through `Names`).
const CUT_FROM_CATALOG: &[&[u8]] = &[
    b"Metadata",
    b"Outlines",
    b"Names",
    b"Dests",
    b"AcroForm",
    b"OpenAction",
    b"AA",
    b"StructTreeRoot",
    b"Threads",
    b"PieceInfo",
    b"Collection",
    b"AF",
];

/// What a copy leaves out of each page it keeps: the notes written on it
/// (annotations), its actions, its own XMP, the private data of the
/// program that made it, its thumbnail, its article beads, the files
/// associated with it (`AF`) and its presentation steps (`PresSteps`),
/// whose navigation nodes can carry an action, a script among them.
const CUT_FROM_PAGE: &[&[u8]] = &[
    b"Annots",
    b"AA",
    b"Metadata",
    b"PieceInfo",
    b"Thumb",
    b"B",
    b"AF",
    b"PresSteps",
];

/// What a copy leaves out of every dictionary it keeps, wherever it is (a
/// form, an image, a font, a marked-content property list): the files
/// associated with it (`AF`), its own XMP and the private data of the
/// program that made it. None of these is needed to draw a page.
const CUT_FROM_EVERYTHING: &[&[u8]] = &[b"AF", b"Metadata", b"PieceInfo"];

/// Takes [`CUT_FROM_EVERYTHING`] out of every dictionary in `doc`, nested
/// ones included, and the reference to another file's page out of each
/// form (`Ref`, whose file may be embedded; the form's own drawing stands
/// in for it). An explicit stack, so a deep nesting cannot overflow.
fn cut_from_everything(doc: &mut Document) {
    let mut stack: Vec<&mut Object> = doc.objects.values_mut().collect();
    while let Some(object) = stack.pop() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            Object::Array(items) => {
                stack.extend(items.iter_mut());
                continue;
            }
            _ => continue,
        };
        for key in CUT_FROM_EVERYTHING {
            dict.remove(key);
        }
        if dict
            .get(b"Subtype")
            .and_then(Object::as_name)
            .is_ok_and(|n| n == b"Form")
        {
            dict.remove(b"Ref");
        }
        stack.extend(dict.iter_mut().map(|(_, value)| value));
    }
}

/// The kinds of resource a content stream names, and so the only ones a
/// copy keeps (with `ProcSet`, which names nothing).
const RESOURCE_KINDS: &[&[u8]] = &[
    b"ExtGState",
    b"ColorSpace",
    b"Pattern",
    b"Shading",
    b"XObject",
    b"Font",
    b"Properties",
];

/// The most forms and tiling patterns a copy looks into; a file with more
/// gets no copy rather than one that might carry what it should not.
const MAX_FORMS: usize = 4096;

/// For each kind of resource, the names a content stream uses.
type Used = BTreeMap<&'static [u8], BTreeSet<Vec<u8>>>;

/// Records the name `operand` holds as one of the resources of `kind` a content stream
/// uses; any other operand is ignored.
fn note(used: &mut Used, kind: &'static [u8], operand: Option<&Object>) {
    if let Some(Object::Name(name)) = operand {
        used.entry(kind).or_default().insert(name.clone());
    }
}

/// The default space that recolors what is painted in device space
/// `name` (`G`, `RGB` and `CMYK` are an inline image's short names).
fn default_for(name: &[u8]) -> Option<&'static [u8]> {
    match name {
        b"DeviceGray" | b"G" => Some(b"DefaultGray"),
        b"DeviceRGB" | b"RGB" => Some(b"DefaultRGB"),
        b"DeviceCMYK" | b"CMYK" => Some(b"DefaultCMYK"),
        _ => None,
    }
}

/// Notes, as used, the default spaces (`DefaultGray`, `DefaultRGB`,
/// `DefaultCMYK`) that apply to color space `space`: a device family it
/// names, as itself or as the base of an `Indexed`, `Separation`, `DeviceN`
/// or `Pattern` space. Those apply without being named by the content, so
/// they stay only when what is kept paints in that device space.
fn note_devices(doc: Option<&Document>, space: &Object, used: &mut Used, depth: u8) {
    match space {
        Object::Name(name) => {
            if let Some(default) = default_for(name) {
                used.entry(b"ColorSpace")
                    .or_default()
                    .insert(default.to_vec());
            }
        }
        Object::Array(items) if depth < 4 => {
            for item in items {
                note_devices(doc, item, used, depth + 1);
            }
        }
        Object::Reference(id) if depth < 4 => {
            if let Some(Ok(found @ (Object::Name(_) | Object::Array(_)))) =
                doc.map(|d| d.get_object(*id))
            {
                note_devices(doc, found, used, depth + 1);
            }
        }
        _ => {}
    }
}

/// The dictionary of a dictionary or of a stream, in place or behind a
/// reference (a shading can be either).
fn dict_or_stream(doc: &Document, obj: &Object) -> Option<Dictionary> {
    let obj = match obj {
        Object::Reference(id) => doc.get_object(*id).ok()?,
        other => other,
    };
    match obj {
        Object::Dictionary(d) => Some(d.clone()),
        Object::Stream(s) => Some(s.dict.clone()),
        _ => None,
    }
}

/// Notes the default spaces that an image, a shading or a shading
/// pattern paints with, from its `ColorSpace`.
fn note_space_of(doc: &Document, dict: &Dictionary, used: &mut Used) {
    if let Ok(space) = dict.get(b"ColorSpace") {
        note_devices(Some(doc), space, used, 0);
    }
    if let Some(shading) = dict
        .get(b"Shading")
        .ok()
        .and_then(|o| dict_or_stream(doc, o))
        && let Ok(space) = shading.get(b"ColorSpace")
    {
        note_devices(Some(doc), space, used, 0);
    }
}

/// What a content stream is read with: the default spaces of the fill
/// and of the stroke color it starts in and, for a Type 3 font, the
/// character codes the kept pages show with it (one byte each), since only
/// the glyphs shown are read and kept.
type Start = (BTreeSet<Vec<u8>>, BTreeSet<Vec<u8>>, BTreeSet<Vec<u8>>);

/// The pseudo-kind in [`Used`] for the default spaces of the colors text
/// is shown in, which a Type 3 glyph paints with. It is no resource kind,
/// so it never reaches a copied dictionary.
const TEXT: &[u8] = b" text";

/// Pseudo-kinds in [`Used`] for the colors each XObject is drawn in: the
/// name, a zero byte and a default space. Whether those colors paint is
/// known only once the XObject is found: a form starts in them (and may
/// use either, both or neither), an image mask paints the fill, and an
/// ordinary image paints in its own color space.
const DRAWN_FILL: &[u8] = b" drawn fill";
const DRAWN_STROKE: &[u8] = b" drawn stroke";

/// The pseudo-kind in [`Used`] for the character codes shown with each
/// font: `F` and the font's name (set by `Tf`), or `G` and the name of the
/// graphics state whose `Font` entry set it, then a zero byte and the code.
const SHOWN_CODES: &[u8] = b" shown";

/// The pseudo-kind in [`Used`] noted when text is shown before the stream
/// sets a font (a form may inherit the one it is drawn with): which glyphs
/// it shows cannot be told, so no copy is made.
const NO_FONT: &[u8] = b" no font";

/// The colors of the initial graphics state: black in `DeviceGray`.
fn initial() -> Start {
    let gray = BTreeSet::from([b"DefaultGray".to_vec()]);
    (gray.clone(), gray, BTreeSet::new())
}

/// What a color in the graphics state paints with, for its default space.
#[derive(Clone, Copy)]
enum Paint {
    /// A device space, whose default (`DefaultGray`, ...) applies.
    Device(&'static [u8]),
    /// The fill (`false`) or stroke (`true`) color the stream started in,
    /// still unchanged.
    Started(bool),
    /// A named space; the resource scan follows what it is based on.
    Named,
}

/// The font text is shown with, as far as the stream itself says.
#[derive(Clone)]
enum Font {
    /// None set yet: the stream may inherit one.
    Unset,
    /// The font of this name in the resources (`Tf`).
    Named(Vec<u8>),
    /// The font set by the `Font` entry of this graphics state (`gs`).
    State(Vec<u8>),
}

/// The bytes of the strings a text-showing operation shows.
fn shown_bytes(op: &Operation) -> BTreeSet<u8> {
    let mut out = BTreeSet::new();
    let mut add = |o: &Object| {
        if let Object::String(bytes, _) = o {
            out.extend(bytes.iter().copied());
        }
    };
    match op.operator.as_str() {
        "TJ" => {
            if let Some(Object::Array(items)) = op.operands.first() {
                items.iter().for_each(&mut add);
            }
        }
        _ => {
            if let Some(o) = op.operands.last() {
                add(o);
            }
        }
    }
    out
}

/// Adds to `used` every resource that `ops` names, and the default color
/// spaces of what they paint: those apply without being named, so they
/// stay only when something kept is painted in their device space. The
/// stream starts in the colors `start`: a page, a tiling pattern or a soft
/// mask in the initial graphics state ([`initial`]); a form in the colors
/// it is drawn in; a Type 3 glyph in the text's colors. It also notes the
/// character codes shown with each font ([`SHOWN_CODES`]), and text shown
/// with no font set ([`NO_FONT`]). `sets_font` tells whether a graphics
/// state of the stream's resources sets a font.
fn names_used(
    ops: &[Operation],
    used: &mut Used,
    start: &Start,
    sets_font: &dyn Fn(&[u8]) -> bool,
) {
    // Fill, stroke, text rendering mode and font, saved by `q` and put
    // back by `Q`.
    let mut state = (
        Paint::Started(false),
        Paint::Started(true),
        0i64,
        Font::Unset,
    );
    let mut saved = Vec::new();
    let defaults = |with: Paint| -> Vec<Vec<u8>> {
        match with {
            Paint::Device(name) => vec![name.to_vec()],
            Paint::Started(false) => start.0.iter().cloned().collect(),
            Paint::Started(true) => start.1.iter().cloned().collect(),
            Paint::Named => Vec::new(),
        }
    };
    let paint = |used: &mut Used, with: Paint, kinds: &[&'static [u8]]| {
        let names = defaults(with);
        for kind in kinds {
            used.entry(kind).or_default().extend(names.iter().cloned());
        }
    };
    let device = |name: &[u8]| match default_for(name) {
        Some(default) => Paint::Device(default),
        None => Paint::Named,
    };
    const HERE: &[&[u8]] = &[b"ColorSpace"];
    const TEXT_ONLY: &[&[u8]] = &[TEXT];
    for op in ops {
        let o = &op.operands;
        match op.operator.as_str() {
            "q" => saved.push(state.clone()),
            "Q" => {
                if let Some(s) = saved.pop() {
                    state = s;
                }
            }
            "g" => state.0 = device(b"DeviceGray"),
            "G" => state.1 = device(b"DeviceGray"),
            "rg" => state.0 = device(b"DeviceRGB"),
            "RG" => state.1 = device(b"DeviceRGB"),
            "k" => state.0 = device(b"DeviceCMYK"),
            "K" => state.1 = device(b"DeviceCMYK"),
            "cs" | "CS" => {
                note(used, b"ColorSpace", o.first());
                let set = match o.first() {
                    Some(Object::Name(name)) => device(name),
                    _ => Paint::Named,
                };
                if op.operator == "cs" {
                    state.0 = set;
                } else {
                    state.1 = set;
                }
            }
            "Tr" => state.2 = o.first().and_then(|n| n.as_i64().ok()).unwrap_or(0),
            "f" | "F" | "f*" => paint(used, state.0, HERE),
            "S" | "s" => paint(used, state.1, HERE),
            "B" | "B*" | "b" | "b*" => {
                paint(used, state.0, HERE);
                paint(used, state.1, HERE);
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if matches!(state.2, 0 | 2 | 4 | 6) {
                    paint(used, state.0, HERE);
                }
                if matches!(state.2, 1 | 2 | 5 | 6) {
                    paint(used, state.1, HERE);
                }
                // A Type 3 glyph paints with its own operators, in the
                // text's colors, whatever the rendering mode says.
                paint(used, state.0, TEXT_ONLY);
                paint(used, state.1, TEXT_ONLY);
                let mut key = match &state.3 {
                    Font::Unset => {
                        used.entry(NO_FONT).or_default().insert(Vec::new());
                        continue;
                    }
                    Font::Named(name) => [&b"F"[..], name].concat(),
                    Font::State(name) => [&b"G"[..], name].concat(),
                };
                key.push(0);
                let shown = used.entry(SHOWN_CODES).or_default();
                for code in shown_bytes(op) {
                    let mut entry = key.clone();
                    entry.push(code);
                    shown.insert(entry);
                }
            }
            "Do" => {
                note(used, b"XObject", o.last());
                if let Some(Object::Name(name)) = o.last() {
                    for (kind, with) in [(DRAWN_FILL, state.0), (DRAWN_STROKE, state.1)] {
                        for default in defaults(with) {
                            let mut entry = name.clone();
                            entry.push(0);
                            entry.extend(default);
                            used.entry(kind).or_default().insert(entry);
                        }
                    }
                }
            }
            "Tf" => {
                note(used, b"Font", o.first());
                if let Some(Object::Name(name)) = o.first() {
                    state.3 = Font::Named(name.clone());
                }
            }
            "gs" => {
                note(used, b"ExtGState", o.first());
                if let Some(Object::Name(name)) = o.first()
                    && sets_font(name)
                {
                    state.3 = Font::State(name.clone());
                }
            }
            "sh" => note(used, b"Shading", o.first()),
            "scn" | "SCN" => note(used, b"Pattern", o.last()),
            "BDC" | "DP" => note(used, b"Properties", o.get(1)),
            "BI" => {
                if let Some(Object::Stream(image)) = o.first() {
                    let mask = [&b"IM"[..], b"ImageMask"]
                        .iter()
                        .any(|k| image.dict.get(k).and_then(Object::as_bool).unwrap_or(false));
                    if mask {
                        paint(used, state.0, HERE);
                    }
                    let cs = image
                        .dict
                        .get(b"CS")
                        .or_else(|_| image.dict.get(b"ColorSpace"));
                    note(used, b"ColorSpace", cs.as_ref().ok().copied());
                    if let Ok(space) = cs {
                        note_devices(None, space, used, 0);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A dictionary, written in place or behind a reference.
fn dict_of(doc: &Document, obj: &Object) -> Option<Dictionary> {
    match obj {
        Object::Dictionary(d) => Some(d.clone()),
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        _ => None,
    }
}

/// The resources a page draws with: its own, or the nearest ancestor's.
fn page_resources(doc: &Document, page: ObjectId) -> Option<Dictionary> {
    let mut node = doc.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(r) = node.get(b"Resources") {
            return dict_of(doc, r);
        }
        let parent = node.get(b"Parent").and_then(Object::as_reference).ok()?;
        node = doc.get_dictionary(parent).ok()?;
    }
    None
}

/// The operations of a form or tiling pattern.
fn stream_ops(stream: &Stream) -> Option<Vec<Operation>> {
    let data = stream.decompressed_content_with_limit(MAX_INFLATE).ok()?;
    Some(Content::decode(&data).ok()?.operations)
}

/// Whether `dict` belongs to something drawn by operators of its own: a
/// form (a mask group is one too) or a tiling pattern. An image, a shading
/// pattern or an ordinary font is data, never read as drawing.
fn draws(dict: &Dictionary) -> bool {
    dict.get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|n| n == b"Form")
        || dict
            .get(b"PatternType")
            .and_then(Object::as_i64)
            .is_ok_and(|n| n == 1)
}

/// Whether `font` is a Type 3 font, whose glyphs are drawn by content
/// streams of its own (`CharProcs`).
fn is_type3(font: &Dictionary) -> bool {
    font.get(b"Subtype")
        .and_then(Object::as_name)
        .is_ok_and(|n| n == b"Type3")
}

/// An array, written in place or behind a reference.
fn array_of(doc: &Document, obj: &Object) -> Option<Vec<Object>> {
    match obj {
        Object::Array(a) => Some(a.clone()),
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok().cloned(),
        _ => None,
    }
}

/// The names of the glyphs that `codes` show in Type 3 font `font`, read
/// from its encoding's `Differences`. `None` when the encoding cannot tell
/// (missing, malformed, leaning on a base encoding, naming one code twice,
/// or leaving out a code that is shown, which readers settle differently:
/// `.notdef` for some, the standard encoding for others): then which
/// glyphs are shown is unknown.
fn glyph_names(
    doc: &Document,
    font: &Dictionary,
    codes: &BTreeSet<Vec<u8>>,
) -> Option<BTreeSet<Vec<u8>>> {
    let mut names = BTreeSet::new();
    if codes.is_empty() {
        return Some(names);
    }
    let encoding = dict_of(doc, font.get(b"Encoding").ok()?)?;
    if encoding.has(b"BaseEncoding") {
        return None;
    }
    let mut map: HashMap<i64, Vec<u8>> = HashMap::new();
    let mut code: Option<i64> = None;
    for item in array_of(doc, encoding.get(b"Differences").ok()?)? {
        match item {
            Object::Integer(n) => code = Some(n),
            Object::Name(name) => {
                let c = code?;
                if map.insert(c, name).is_some() {
                    return None;
                }
                code = Some(c.saturating_add(1));
            }
            _ => return None,
        }
    }
    for shown in codes {
        let &[b] = shown.as_slice() else {
            return None;
        };
        names.insert(map.get(&i64::from(b))?.clone());
    }
    Some(names)
}

/// The operations of each glyph of Type 3 font `font` that `codes` show,
/// one list per glyph: each starts afresh from the text's state.
fn glyph_ops(
    doc: &Document,
    font: &Dictionary,
    codes: &BTreeSet<Vec<u8>>,
) -> Option<Vec<Vec<Operation>>> {
    let names = glyph_names(doc, font, codes)?;
    let mut glyphs = Vec::new();
    let Some(procs) = font.get(b"CharProcs").ok().and_then(|o| dict_of(doc, o)) else {
        return Some(glyphs);
    };
    for name in &names {
        let Ok(Object::Stream(stream)) = procs
            .get(name)
            .and_then(Object::as_reference)
            .and_then(|id| doc.get_object(id))
        else {
            continue;
        };
        glyphs.push(stream_ops(stream)?);
    }
    Some(glyphs)
}

/// The font a graphics state sets: the first element of its `Font` entry
/// (`[font size]`).
fn font_of(doc: &Document, gs: &Dictionary) -> Option<Object> {
    array_of(doc, gs.get(b"Font").ok()?)?.into_iter().next()
}

/// Whether graphics state `name` in `resources` sets a font.
fn sets_font(doc: &Document, resources: &Dictionary, name: &[u8]) -> bool {
    resources
        .get(b"ExtGState")
        .ok()
        .and_then(|o| dict_of(doc, o))
        .and_then(|all| all.get(name).ok().and_then(|o| dict_of(doc, o)))
        .is_some_and(|gs| font_of(doc, &gs).is_some())
}

/// The character codes shown with the font that `tag` (`F` or `G`, see
/// [`SHOWN_CODES`]) and `name` stand for.
fn shown_with(used: &Used, tag: u8, name: &[u8]) -> BTreeSet<Vec<u8>> {
    used.get(SHOWN_CODES)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let (key, code) = entry.split_at(entry.len().checked_sub(2)?);
            (key.first() == Some(&tag) && &key[1..] == name && code[0] == 0).then(|| vec![code[1]])
        })
        .collect()
}

/// The default spaces that XObject `name` was drawn with, as fill and as
/// stroke (see [`DRAWN_FILL`]).
fn drawn_with(used: &Used, name: &[u8]) -> Start {
    let side = |kind: &[u8]| -> BTreeSet<Vec<u8>> {
        used.get(kind)
            .into_iter()
            .flatten()
            .filter_map(|entry| {
                let at = entry.iter().position(|b| *b == 0)?;
                (&entry[..at] == name).then(|| entry[at + 1..].to_vec())
            })
            .collect()
    };
    (side(DRAWN_FILL), side(DRAWN_STROKE), BTreeSet::new())
}

/// Adds `colors` to what `id` was read with in `known`; true when that is
/// its first reading or adds a color or a shown code, so it must be read
/// (again).
fn widen(known: &mut HashMap<ObjectId, Start>, id: ObjectId, colors: &Start) -> bool {
    let fresh = !known.contains_key(&id);
    let had = known.entry(id).or_default();
    let grew =
        !colors.0.is_subset(&had.0) || !colors.1.is_subset(&had.1) || !colors.2.is_subset(&had.2);
    had.0.extend(colors.0.iter().cloned());
    had.1.extend(colors.1.iter().cloned());
    had.2.extend(colors.2.iter().cloned());
    fresh || grew
}

/// The streams cut by themselves (with resources of their own), each with
/// the colors it starts in, and the colors each was already read with;
/// and for each Type 3 font reached, the codes the kept pages show with it,
/// whose glyphs alone stay in its `CharProcs`.
struct Own {
    todo: Vec<(ObjectId, Start)>,
    seen: HashMap<ObjectId, Start>,
    glyphs: HashMap<ObjectId, BTreeSet<Vec<u8>>>,
}

impl Own {
    /// Reads `id` (again) when it starts in a color not read with yet.
    fn add(&mut self, id: ObjectId, colors: &Start) {
        if widen(&mut self.seen, id, colors) {
            let all = self.seen[&id].clone();
            self.todo.retain(|(i, _)| *i != id);
            self.todo.push((id, all));
        }
    }
}

/// Follows what draws with resources of its own among what `used` names in
/// `resources`: forms, tiling patterns, the masks of graphics states and
/// Type 3 fonts. One with resources of its own goes to `own` (it is cut by
/// itself); one without draws with these, so what it names is added to
/// `used`. Each starts in its own colors: a form in those it is drawn in,
/// a glyph in the text's, a tiling pattern or a mask in the initial ones.
fn follow(
    doc: &Document,
    resources: &Dictionary,
    used: &mut Used,
    own: &mut Own,
    inert: &mut Vec<ObjectId>,
) -> Option<()> {
    let kind = |k: &[u8]| resources.get(k).ok().and_then(|o| dict_of(doc, o));
    // What has been read here, and with which colors.
    let mut read: HashMap<ObjectId, Start> = HashMap::new();
    loop {
        let mut next: Vec<(ObjectId, Start)> = Vec::new();
        if let (Some(names), Some(all)) = (used.get(&b"XObject"[..]), kind(b"XObject")) {
            for name in names {
                if let Ok(Object::Reference(id)) = all.get(name) {
                    next.push((*id, drawn_with(used, name)));
                }
            }
        }
        if let (Some(names), Some(all)) = (used.get(&b"Pattern"[..]), kind(b"Pattern")) {
            for name in names {
                if let Ok(Object::Reference(id)) = all.get(name) {
                    next.push((*id, initial()));
                }
            }
        }
        let text = used.get(TEXT).cloned().unwrap_or_default();
        // A font, by `Tf` or a graphics state, starts its glyphs in the
        // text's colors with the codes shown with it.
        let font = |next: &mut Vec<(ObjectId, Start)>, value: Option<&Object>, codes| {
            match value {
                Some(Object::Reference(id)) => {
                    next.push((*id, (text.clone(), text.clone(), codes)));
                    Some(())
                }
                // A Type 3 font written in place cannot be cut by itself.
                Some(Object::Dictionary(font)) if is_type3(font) => None,
                _ => Some(()),
            }
        };
        if let (Some(names), Some(all)) = (used.get(&b"ExtGState"[..]), kind(b"ExtGState")) {
            for name in names {
                let Some(gs) = all.get(name).ok().and_then(|o| dict_of(doc, o)) else {
                    continue;
                };
                let mask = gs.get(b"SMask").ok().and_then(|o| dict_of(doc, o));
                if let Some(Ok(Object::Reference(id))) = mask.as_ref().map(|m| m.get(b"G")) {
                    next.push((*id, initial()));
                }
                let set = font_of(doc, &gs);
                font(&mut next, set.as_ref(), shown_with(used, b'G', name))?;
            }
        }
        if let (Some(names), Some(all)) = (used.get(&b"Font"[..]), kind(b"Font")) {
            for name in names {
                font(&mut next, all.get(name).ok(), shown_with(used, b'F', name))?;
            }
        }
        next.retain(|(id, colors)| widen(&mut read, *id, colors));
        if next.is_empty() {
            // The named color spaces and shadings in use may paint in a
            // device space whose default then applies too.
            for k in [&b"ColorSpace"[..], &b"Shading"[..]] {
                let (Some(names), Some(all)) = (used.get(k).cloned(), kind(k)) else {
                    continue;
                };
                for name in names {
                    let Ok(value) = all.get(&name) else {
                        continue;
                    };
                    if k == b"Shading" {
                        if let Some(shading) = dict_or_stream(doc, value) {
                            note_space_of(doc, &shading, used);
                        }
                    } else {
                        note_devices(Some(doc), value, used, 0);
                    }
                }
            }
            return Some(());
        }
        if read.len() > MAX_FORMS {
            return None;
        }
        for (id, _) in next {
            // Everything it was found with so far.
            let colors = read[&id].clone();
            let (has_own, ops) = match doc.get_object(id) {
                Ok(Object::Stream(stream)) if draws(&stream.dict) => {
                    (stream.dict.has(b"Resources"), None)
                }
                Ok(Object::Dictionary(font)) if is_type3(font) => {
                    own.glyphs
                        .entry(id)
                        .or_default()
                        .extend(colors.2.iter().cloned());
                    (font.has(b"Resources"), Some(font))
                }
                // An image (a JPEG among them) or a shading pattern names
                // no resources; a `Resources` key on one would only keep
                // the shared dictionary reachable, so it goes. An image
                // mask paints in the fill color it is drawn in.
                Ok(Object::Stream(Stream { dict, .. }) | Object::Dictionary(dict)) => {
                    if dict
                        .get(b"ImageMask")
                        .and_then(Object::as_bool)
                        .unwrap_or(false)
                    {
                        used.entry(b"ColorSpace").or_default().extend(colors.0);
                    }
                    note_space_of(doc, dict, used);
                    inert.push(id);
                    continue;
                }
                _ => continue,
            };
            if has_own {
                own.add(id, &colors);
                continue;
            }
            let streams = match (ops, doc.get_object(id)) {
                (Some(font), _) => glyph_ops(doc, font, &colors.2)?,
                (None, Ok(Object::Stream(stream))) => vec![stream_ops(stream)?],
                _ => continue,
            };
            // Drawn with these resources, so what it paints is noted here.
            for ops in streams {
                names_used(&ops, used, &colors, &|gs| sets_font(doc, resources, gs));
            }
        }
    }
}

/// Only the resources that `used` names, so nothing drawn on a page that
/// is gone rides along in a dictionary the kept pages share with it.
fn only_used(doc: &Document, resources: &Dictionary, used: &Used) -> Dictionary {
    let mut out = Dictionary::new();
    if let Ok(procs) = resources.get(b"ProcSet") {
        out.set("ProcSet", procs.clone());
    }
    for kind in RESOURCE_KINDS {
        let Some(names) = used.get(kind) else {
            continue;
        };
        let Some(all) = resources.get(kind).ok().and_then(|o| dict_of(doc, o)) else {
            continue;
        };
        let mut kept = Dictionary::new();
        for (name, value) in all.iter() {
            if names.contains(name) {
                kept.set(name.clone(), value.clone());
            }
        }
        if !kept.is_empty() {
            out.set(kind.to_vec(), Object::Dictionary(kept));
        }
    }
    out
}

/// Gives each kept page, and each form, pattern, mask or Type 3 font it
/// draws with, only the resources its content names, and takes the
/// inherited ones off the page tree. A page whose drawing will not decode names nothing and so
/// keeps nothing. `None` when a page's drawing is too large to read or a
/// form will not decode: then nothing shows what the copy would carry, so
/// no copy is made.
fn keep_used_resources(doc: &mut Document, kept: &[ObjectId]) -> Option<()> {
    let mut own = Own {
        todo: Vec::new(),
        seen: HashMap::new(),
        glyphs: HashMap::new(),
    };
    let mut inert = Vec::new();
    let mut pages = Vec::new();
    for &page in kept {
        let resources = page_resources(doc, page).unwrap_or_default();
        let content = doc.get_page_content_with_limit(page, MAX_PAGE_TEXT).ok()?;
        let mut used = Used::new();
        names_used(
            &Content::decode(&content).ok()?.operations,
            &mut used,
            &initial(),
            &|gs| sets_font(doc, &resources, gs),
        );
        follow(doc, &resources, &mut used, &mut own, &mut inert)?;
        if used.contains_key(NO_FONT) {
            return None;
        }
        pages.push((page, only_used(doc, &resources, &used)));
    }
    // A stream read again (with more colors) replaces its first reading.
    let mut forms = HashMap::new();
    while let Some((id, starts)) = own.todo.pop() {
        let (dict, streams) = match doc.get_object(id) {
            Ok(Object::Stream(stream)) => (&stream.dict, vec![stream_ops(stream)?]),
            Ok(Object::Dictionary(font)) => (font, glyph_ops(doc, font, &starts.2)?),
            _ => continue,
        };
        let resources = dict
            .get(b"Resources")
            .ok()
            .and_then(|o| dict_of(doc, o))
            .unwrap_or_default();
        let mut used = Used::new();
        for ops in streams {
            names_used(&ops, &mut used, &starts, &|gs| {
                sets_font(doc, &resources, gs)
            });
        }
        follow(doc, &resources, &mut used, &mut own, &mut inert)?;
        if own.seen.len() > MAX_FORMS || used.contains_key(NO_FONT) {
            return None;
        }
        forms.insert(id, only_used(doc, &resources, &used));
    }
    let mut tree = HashSet::new();
    for &(page, _) in &pages {
        let mut node = doc
            .get_dictionary(page)
            .ok()?
            .get(b"Parent")
            .and_then(Object::as_reference)
            .ok();
        while let Some(id) = node {
            if !tree.insert(id) {
                break;
            }
            node = doc
                .get_dictionary(id)
                .ok()?
                .get(b"Parent")
                .and_then(Object::as_reference)
                .ok();
        }
    }
    for id in tree {
        doc.get_dictionary_mut(id).ok()?.remove(b"Resources");
    }
    for (page, resources) in pages {
        doc.get_dictionary_mut(page)
            .ok()?
            .set("Resources", resources);
    }
    for (id, resources) in forms {
        match doc.get_object_mut(id) {
            Ok(Object::Stream(stream)) => stream.dict.set("Resources", resources),
            Ok(Object::Dictionary(font)) => font.set("Resources", resources),
            _ => {}
        }
    }
    // Each Type 3 font keeps only the glyphs the kept pages show.
    let mut procs = Vec::new();
    for (&id, codes) in &own.glyphs {
        let Ok(Object::Dictionary(font)) = doc.get_object(id) else {
            continue;
        };
        let names = glyph_names(doc, font, codes)?;
        let mut kept = Dictionary::new();
        if let Some(all) = font.get(b"CharProcs").ok().and_then(|o| dict_of(doc, o)) {
            for (name, glyph) in all.iter() {
                if names.contains(name) {
                    kept.set(name.clone(), glyph.clone());
                }
            }
        }
        procs.push((id, kept));
    }
    for (id, kept) in procs {
        if let Ok(Object::Dictionary(font)) = doc.get_object_mut(id) {
            font.set("CharProcs", kept);
        }
    }
    for id in inert {
        match doc.get_object_mut(id) {
            Ok(Object::Stream(stream)) => {
                stream.dict.remove(b"Resources");
            }
            Ok(Object::Dictionary(dict)) => {
                dict.remove(b"Resources");
            }
            _ => {}
        }
    }
    Some(())
}

/// A copy of the PDF with only its first `pages` pages, for a reader that
/// needs a file (GROBID), so the rest of the article stays here. The copy
/// also leaves out the document information dictionary, the file's
/// identifier (`ID`, which would tell the reader which file the copy came
/// from), what [`CUT_FROM_CATALOG`] names, and on each kept page what
/// [`CUT_FROM_PAGE`] names, the annotations among them, where notes
/// someone wrote on the article live. Each kept page keeps only the
/// resources its drawing names, so a form or image drawn on a later page
/// does not ride along in a dictionary the pages share. `None` for a file that will
/// not parse, an encrypted one (re-saving it is not safe), or one with no
/// pages. Bounded the same way as [`read_pdf`].
pub fn first_pages_pdf(bytes: &[u8], pages: u32) -> Option<Vec<u8>> {
    std::panic::catch_unwind(|| cut_pages(bytes, pages, MAX_INFLATE_TOTAL))
        .ok()
        .flatten()
}

/// The whole file as a clean copy (phase 14 deliverable 5): every page,
/// with what [`first_pages_pdf`] leaves out taken out, so no script,
/// action run on opening, form, embedded file or link rides along in a
/// copy saved outside the vault. `None` when no such copy can be made
/// (an encrypted file, one that will not parse or one past the budget);
/// the caller then offers the original only with a warning.
pub fn clean_pdf(bytes: &[u8]) -> Option<Vec<u8>> {
    first_pages_pdf(bytes, u32::MAX)
}

/// [`first_pages_pdf`] within a budget of `total` bytes for the object streams;
/// `None` for a file it should not copy.
fn cut_pages(bytes: &[u8], pages: u32, total: usize) -> Option<Vec<u8>> {
    if pages == 0 || names_encrypt(bytes) {
        return None;
    }
    let options = load_options(bytes, total)?;
    let mut doc = Document::load_mem_with_options(bytes, options).ok()?;
    if doc.is_encrypted() {
        return None;
    }
    let all = doc.get_pages();
    if all.is_empty() {
        return None;
    }
    let gone: Vec<u32> = all.keys().copied().filter(|n| *n > pages).collect();
    if !gone.is_empty() {
        doc.delete_pages(&gone);
    }
    let kept: Vec<ObjectId> = doc.get_pages().into_values().collect();
    if kept.is_empty() {
        return None;
    }
    keep_used_resources(&mut doc, &kept)?;
    for id in kept {
        if let Ok(page) = doc.get_dictionary_mut(id) {
            for key in CUT_FROM_PAGE {
                page.remove(key);
            }
        }
    }
    doc.trailer.remove(b"Info");
    doc.trailer.remove(b"ID");
    let catalog = doc.catalog_mut().ok()?;
    for key in CUT_FROM_CATALOG {
        catalog.remove(key);
    }
    cut_from_everything(&mut doc);
    doc.prune_objects();
    let mut out = Vec::new();
    doc.save_to(&mut out).ok()?;
    Some(out)
}

/// [`first_pages_texts`] within a budget of `total` bytes for the object streams;
/// empty for a file that will not open.
fn pages_text(bytes: &[u8], pages: u32, max_chars: usize, total: usize) -> Vec<(u32, String)> {
    let Some(options) = load_options(bytes, total) else {
        return Vec::new();
    };
    let Ok(doc) = Document::load_mem_with_options(bytes, options) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut count = 0;
    for (number, p) in (1u32..).zip(doc.get_pages().keys().copied().take(pages as usize)) {
        if count == max_chars {
            break;
        }
        let Ok(text) = doc.extract_text_with_limit(&[p], MAX_PAGE_TEXT) else {
            continue;
        };
        let text: String = text.chars().take(max_chars - count).collect();
        count += text.chars().count();
        if !text.trim().is_empty() {
            out.push((number, text));
        }
    }
    out
}

/// [`read_pdf`] with the budget for all the object streams together.
fn read_bounded(bytes: &[u8], total: usize) -> PdfDetails {
    std::panic::catch_unwind(|| read_inner(bytes, total)).unwrap_or_default()
}

thread_local! {
    /// What the object streams of the file being read may still inflate to.
    static BUDGET: Cell<usize> = const { Cell::new(0) };
}

/// Called by `lopdf` on each object as the file is read, before an object
/// stream is opened: the stream is inflated here, against what is left of
/// the budget, and handed back already inflated, so it is inflated once.
/// One that does not fit is left out (its objects go missing, as in a
/// damaged file), and nothing after it is opened.
fn spend_budget(id: ObjectId, object: &mut Object) -> Option<(ObjectId, Object)> {
    if let Object::Stream(s) = object
        && s.dict.has_type(b"ObjStm")
    {
        let left = BUDGET.with(Cell::get);
        match s.decompressed_content_with_limit(left.min(MAX_INFLATE)) {
            Ok(plain) => {
                BUDGET.with(|b| b.set(left - plain.len()));
                s.set_plain_content(plain);
            }
            Err(_) => {
                BUDGET.with(|b| b.set(0));
                return None;
            }
        }
    }
    // `lopdf` keeps the object it passed in for one read from the file, and
    // the one handed back for one read from an object stream.
    Some((id, object.clone()))
}

/// The options to read `bytes` with, or `None` when it is encrypted and has
/// too many streams to read safely.
///
/// `lopdf` opens an encrypted file's object streams without calling the
/// filter, each up to the limit for one stream; so for such a file that
/// limit is the budget shared out among every stream the file could have.
fn load_options(bytes: &[u8], total: usize) -> Option<LoadOptions> {
    if names_encrypt(bytes) {
        let each = (total / count_streams(bytes).max(1)).min(MAX_INFLATE);
        return (each >= MIN_ENCRYPTED_INFLATE).then(|| LoadOptions {
            max_decompressed_size: Some(each),
            ..LoadOptions::default()
        });
    }
    BUDGET.with(|b| b.set(total));
    Some(LoadOptions {
        max_decompressed_size: Some(each_stream_limit(bytes, MAX_LENGTH_INFLATE_TOTAL)),
        filter: Some(spend_budget),
        ..LoadOptions::default()
    })
}

/// The limit on each stream `lopdf` inflates while it loads a file that
/// is not encrypted.
///
/// To read a stream whose `/Length` is a reference to an object kept in an
/// object stream, `lopdf` opens that object stream itself, before the
/// filter sees anything, and keeps it until the file is read. The same
/// limit also bounds the object streams the filter hands on and the
/// cross-reference streams, so it is lowered only when it has to be:
/// - a file that names no object as a `/Length` keeps the usual limit;
/// - so does one whose streams that could be opened that way inflate to
///   `total` at most, all of them together, as measured here;
/// - any other shares `total` out among as many as `lopdf` can open: no
///   more than the distinct objects named as a `/Length`, nor than the
///   streams that could be object streams.
///
/// A pass that takes more work than a few passes over the file stops, and
/// its count is taken as unknown: then the streams the file could have, at
/// most, stand in for it, which only makes the limit stricter.
fn each_stream_limit(bytes: &[u8], total: usize) -> usize {
    let mut scan = Scan::new(bytes);
    let bound = work_bound(&scan);
    let lengths = indirect_lengths(&mut scan, bound);
    if lengths == Some(0) {
        return MAX_INFLATE;
    }
    let measured = length_streams(&mut scan, total);
    share_out(total, lengths, measured, || count_streams(bytes))
}

/// The limit on each stream, from how many distinct objects are named as a
/// `/Length` and what the streams that could hold them inflate to (each
/// `None` when the pass that counts it stopped), with `all_streams` as the
/// count when neither is known.
fn share_out(
    total: usize,
    lengths: Option<usize>,
    measured: Option<(usize, usize)>,
    all_streams: impl FnOnce() -> usize,
) -> usize {
    let opened = match (measured, lengths) {
        (Some((_, inflated)), _) if inflated <= total => return MAX_INFLATE,
        (Some((count, _)), lengths) => lengths.map_or(count, |l| count.min(l)),
        (None, Some(lengths)) => lengths,
        (None, None) => all_streams(),
    };
    total
        .checked_div(opened)
        .map_or(MAX_INFLATE, |share| share.min(MAX_INFLATE))
}

/// Where a pass that starts now stops: after a few passes' worth of work
/// over the file.
fn work_bound(scan: &Scan) -> usize {
    scan.steps
        .saturating_add(scan.bytes.len().saturating_mul(4))
        .saturating_add(1 << 20)
}

/// How many distinct objects the file names as a `/Length` (the name
/// written plainly or with `#xx` escapes, then a reference `N G R`, with
/// white space and comments between as `lopdf` reads them). A stream's
/// dictionary is never inside a compressed stream, so a file that is not
/// encrypted has each one in plain sight; one counted that is not a
/// stream's length only makes the limit stricter. `None` once the work
/// passes `bound`.
fn indirect_lengths(scan: &mut Scan, bound: usize) -> Option<usize> {
    let bytes = scan.bytes;
    let mut targets = std::collections::HashSet::new();
    let stopped = each_name(bytes, |name, end| {
        if name == b"Length"
            && let Some(target) = scan.reference(end)
        {
            targets.insert(target);
        }
        scan.steps > bound
    });
    (!stopped).then_some(targets.len())
}

/// What the streams `lopdf` could open as object streams, to read a
/// `/Length` kept in one, inflate to: how many such streams the file could
/// have, and their size inflated, added up until the sum passes `total`.
///
/// `lopdf` reads such a stream wherever the cross-reference table points,
/// so every `obj` keyword in the file is looked at, even inside another
/// object, and the ones followed by a stream whose dictionary has a
/// `/First` are counted. A stream whose `/Length` is written in it and
/// ends at its `endstream` is inflated here as `lopdf` would inflate it; any
/// other, and any dictionary not read here, counts the most one stream may
/// inflate to. `None` when the file takes more work to read this way than a
/// few passes over it.
fn length_streams(scan: &mut Scan, total: usize) -> Option<(usize, usize)> {
    let bytes = scan.bytes;
    let bound = work_bound(scan);
    let (mut count, mut inflated) = (0usize, 0usize);
    let mut from = 0;
    while let Some(found) = bytes[from..].windows(3).position(|w| w == b"obj") {
        let start = scan.space(from + found + 3);
        from += found + 3;
        if !bytes[start..].starts_with(b"<<") {
            continue;
        }
        let read = scan.dictionary(start, NESTING);
        if scan.steps > bound {
            return None;
        }
        let Some((dict, end)) = read else {
            count += 1;
            inflated = inflated.saturating_add(MAX_INFLATE);
            continue;
        };
        let Some(data) = scan.stream_keyword(end) else {
            continue;
        };
        if !dict.has(b"First") {
            continue;
        }
        count += 1;
        if inflated > total {
            continue;
        }
        let Some(length) = exact_length(bytes, &dict, data) else {
            inflated = inflated.saturating_add(MAX_INFLATE);
            continue;
        };
        scan.steps += length;
        if scan.steps > bound {
            return None;
        }
        let limit = MAX_INFLATE.min(total - inflated);
        let stream = Stream::new(dict, bytes[data..data + length].to_vec());
        // One that fails is counted as more than it may take, as if it
        // were too big: the reading only gets stricter.
        inflated += stream
            .get_plain_content_with_limit(limit)
            .map_or(limit + 1, |plain| plain.len());
    }
    Some((count, inflated))
}

/// The length of a stream whose data starts at `data`, when its dictionary
/// writes it as a number and the data ends there at `endstream` (after an
/// optional end of line), as `lopdf` takes it.
fn exact_length(bytes: &[u8], dict: &Dictionary, data: usize) -> Option<usize> {
    let Ok(Object::Integer(length)) = dict.get(b"Length") else {
        return None;
    };
    let length = usize::try_from(*length).ok()?;
    let rest = bytes.get(data.checked_add(length)?..)?;
    let rest = match rest {
        [b'\r', b'\n', after @ ..] | [b'\n' | b'\r', after @ ..] => after,
        _ => rest,
    };
    rest.starts_with(b"endstream").then_some(length)
}

/// How deep `lopdf` reads arrays and dictionaries inside each other, and
/// parentheses inside a string.
const NESTING: usize = 100;

/// Whether a byte is white space to PDF.
fn is_white(c: u8) -> bool {
    b" \t\n\r\0\x0C".contains(&c)
}

/// Whether a byte is a regular character to PDF: neither white space nor a delimiter.
fn is_regular(c: u8) -> bool {
    !is_white(c) && !b"()<>[]{}/%".contains(&c)
}

/// Reads a file's tokens the way `lopdf` does, for the passes made over it
/// before `lopdf` loads it, and counts the bytes it looks at, so that a pass
/// can stop at a bound.
struct Scan<'a> {
    bytes: &'a [u8],
    /// The bytes looked at so far.
    steps: usize,
    /// The last few runs of comments (and the white space between them)
    /// read: from the first `%` to where the run ends. Any `%` inside a run
    /// is in one of its comments, so white space and comments from there
    /// end where the run ends; a pass that comes back into one (from a name
    /// written inside a comment) jumps to its end at once and never reads
    /// the same lines twice. A look for a reference crosses three runs at
    /// most, so the last four cover the ones a later look comes back into.
    runs: [(usize, usize); RUNS],
    /// The next of `runs` to replace.
    next_run: usize,
    /// Where the comment with no end of line starts, the last line of the
    /// file, once one was read: a `%` from there on is no comment either.
    open_comment: usize,
}

/// How many runs of comments [`Scan`] remembers.
const RUNS: usize = 4;

impl<'a> Scan<'a> {
    /// A scan of `bytes` that has looked at nothing yet.
    fn new(bytes: &'a [u8]) -> Self {
        Scan {
            bytes,
            steps: 0,
            runs: [(0, 0); RUNS],
            next_run: 0,
            open_comment: usize::MAX,
        }
    }

    /// The index after the white space and comments at `i`. A comment runs
    /// to its end of line; one with no end of line is no comment to
    /// `lopdf`, so it is not skipped.
    fn space(&mut self, mut i: usize) -> usize {
        let bytes = self.bytes;
        let mut first = None;
        let end = loop {
            let blanks = bytes[i..].iter().take_while(|&&c| is_white(c)).count();
            self.steps += blanks;
            i += blanks;
            if bytes.get(i) != Some(&b'%') || i >= self.open_comment {
                break i;
            }
            // The end of a run is where white space and comments end, so
            // nothing more is skipped from there.
            if let Some(&(_, to)) = self.runs.iter().find(|&&(from, to)| from <= i && i < to) {
                break to;
            }
            first.get_or_insert(i);
            let run = bytes[i..]
                .iter()
                .position(|c| b"\r\n".contains(c))
                .unwrap_or(bytes.len() - i);
            self.steps += run;
            if i + run == bytes.len() {
                self.open_comment = self.open_comment.min(i);
                break i;
            }
            i += run;
        };
        if let Some(from) = first.filter(|&from| from < end) {
            self.runs[self.next_run] = (from, end);
            self.next_run = (self.next_run + 1) % RUNS;
        }
        end
    }

    /// The value of the digits at `i`, or `None` past `u64`, and the index
    /// after them.
    fn unsigned(&mut self, i: usize) -> Option<(u64, usize)> {
        let n = self.bytes[i..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        self.steps += n;
        let value = self.bytes[i..i + n].iter().try_fold(0u64, |v, &d| {
            v.checked_mul(10)?.checked_add(u64::from(d - b'0'))
        });
        value.filter(|_| n > 0).map(|v| (v, i + n))
    }

    /// The object number of a reference `N G R` at `at`, after white space
    /// and comments. A number too long for `u64` still stands for itself,
    /// by its last digits, so the reference is counted all the same.
    fn reference(&mut self, at: usize) -> Option<u64> {
        let i = self.space(at);
        let n = self.bytes[i..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if n == 0 {
            return None;
        }
        self.steps += n;
        let number = self.bytes[i..i + n].iter().fold(0u64, |acc, &d| {
            acc.wrapping_mul(10).wrapping_add(u64::from(d - b'0'))
        });
        let i = self.space(i + n);
        let g = self.bytes[i..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if g == 0 {
            return None;
        }
        self.steps += g;
        let i = self.space(i + g);
        (self.bytes.get(i) == Some(&b'R')).then_some(number)
    }

    /// `stream` and its end of line after a dictionary that ends at `i`, and
    /// the index where the stream's data starts.
    fn stream_keyword(&mut self, i: usize) -> Option<usize> {
        let i = self.space(i);
        if !self.bytes[i..].starts_with(b"stream") {
            return None;
        }
        let mut j = i + 6;
        while matches!(self.bytes.get(j), Some(b' ' | b'\t')) {
            j += 1;
        }
        self.steps += j - i;
        match &self.bytes[j..] {
            [b'\r', b'\n', ..] => Some(j + 2),
            [b'\n' | b'\r', ..] => Some(j + 1),
            _ => None,
        }
    }

    /// A dictionary at `i`, `<<` to `>>`, and the index after it. Strings
    /// in it are read over and kept empty: only names, numbers and how they
    /// nest decide how a stream is inflated.
    fn dictionary(&mut self, i: usize, depth: usize) -> Option<(Dictionary, usize)> {
        if !self.bytes[i..].starts_with(b"<<") {
            return None;
        }
        self.steps += 2;
        let mut i = self.space(i + 2);
        let mut dict = Dictionary::new();
        loop {
            if self.bytes[i..].starts_with(b">>") {
                self.steps += 2;
                return Some((dict, i + 2));
            }
            let (key, j) = self.name(i)?;
            let j = self.space(j);
            let (value, j) = self.object(j, depth)?;
            dict.set(key, value);
            i = j;
        }
    }

    /// An object inside a dictionary or an array, with the white space and
    /// comments after it.
    fn object(&mut self, i: usize, depth: usize) -> Option<(Object, usize)> {
        let depth = depth.checked_sub(1)?;
        let (object, j) = match *self.bytes.get(i)? {
            b'n' => self.keyword(i, b"null", Object::Null)?,
            b't' => self.keyword(i, b"true", Object::Boolean(true))?,
            b'f' => self.keyword(i, b"false", Object::Boolean(false))?,
            b'0'..=b'9' => self.reference_object(i).or_else(|| self.number(i))?,
            b'+' | b'-' | b'.' => self.number(i)?,
            b'/' => self.name(i).map(|(name, j)| (Object::Name(name), j))?,
            b'(' => (
                Object::String(Vec::new(), StringFormat::Literal),
                self.literal_string(i)?,
            ),
            b'<' => match self.hex_string(i) {
                Some(j) => (Object::String(Vec::new(), StringFormat::Hexadecimal), j),
                None => self
                    .dictionary(i, depth)
                    .map(|(dict, j)| (Object::Dictionary(dict), j))?,
            },
            b'[' => self.array(i, depth)?,
            _ => return None,
        };
        Some((object, self.space(j)))
    }

    /// The object `word` stands for when the bytes at `i` start with it, and the index
    /// after it.
    fn keyword(&mut self, i: usize, word: &[u8], object: Object) -> Option<(Object, usize)> {
        self.steps += word.len();
        self.bytes[i..]
            .starts_with(word)
            .then_some((object, i + word.len()))
    }

    /// An indirect reference ("12 0 R") at `i`, and the index after it; `None` when
    /// the bytes there are not one.
    fn reference_object(&mut self, i: usize) -> Option<(Object, usize)> {
        let (number, j) = self.unsigned(i)?;
        let j = self.space(j);
        let (generation, j) = self.unsigned(j)?;
        let j = self.space(j);
        let id = (u32::try_from(number).ok()?, u16::try_from(generation).ok()?);
        (self.bytes.get(j) == Some(&b'R')).then_some((Object::Reference(id), j + 1))
    }

    /// A real (`1.5`, `.5`, `1.`, with a sign or not, and the stray minus
    /// signs some writers put in the fraction, which are left out) or else
    /// an integer that fits `i64`.
    fn number(&mut self, i: usize) -> Option<(Object, usize)> {
        let bytes = self.bytes;
        let run =
            |k: usize, keep: fn(u8) -> bool| bytes[k..].iter().take_while(|&&c| keep(c)).count();
        let negative = bytes.get(i) == Some(&b'-');
        let start = i + usize::from(matches!(bytes.get(i), Some(b'+' | b'-')));
        let whole = run(start, |c| c.is_ascii_digit());
        let point = start + whole;
        if bytes.get(point) == Some(&b'.') {
            let fraction = run(point + 1, |c| c.is_ascii_digit());
            if whole > 0 || fraction > 0 {
                let digits_end = point + 1 + fraction;
                let end = digits_end + run(digits_end, |c| c == b'-' || c.is_ascii_digit());
                self.steps += end - i;
                let text = &bytes[i..end];
                let kept: Vec<u8> = if bytes[digits_end..end].contains(&b'-') {
                    let mut kept = vec![text[0]];
                    kept.extend(text[1..].iter().filter(|&&c| c != b'-'));
                    kept
                } else {
                    text.to_vec()
                };
                if let Some(value) = std::str::from_utf8(&kept)
                    .ok()
                    .and_then(|s| s.parse::<f32>().ok())
                {
                    return Some((Object::Real(value), end));
                }
            }
        }
        if whole == 0 {
            return None;
        }
        self.steps += point - i;
        let magnitude = bytes[start..point].iter().try_fold(0u64, |v, &d| {
            v.checked_mul(10)?.checked_add(u64::from(d - b'0'))
        })?;
        let value = if negative {
            0i64.checked_sub_unsigned(magnitude)?
        } else {
            i64::try_from(magnitude).ok()?
        };
        Some((Object::Integer(value), point))
    }

    /// A name at `i`, `#xx` escapes read, and the index after it. A `#`
    /// that is not followed by two hexadecimal digits ends the name.
    fn name(&mut self, i: usize) -> Option<(Vec<u8>, usize)> {
        let bytes = self.bytes;
        if bytes.get(i) != Some(&b'/') {
            return None;
        }
        let hex = |c: Option<&u8>| c.and_then(|&c| (c as char).to_digit(16)).map(|d| d as u8);
        let mut j = i + 1;
        let mut name = Vec::new();
        loop {
            let run = bytes[j..]
                .iter()
                .position(|&c| c == b'#' || !is_regular(c))
                .unwrap_or(bytes.len() - j);
            name.extend_from_slice(&bytes[j..j + run]);
            j += run;
            match (bytes.get(j), hex(bytes.get(j + 1)), hex(bytes.get(j + 2))) {
                (Some(b'#'), Some(high), Some(low)) => {
                    name.push(high << 4 | low);
                    j += 3;
                }
                _ => break,
            }
        }
        self.steps += j - i;
        Some((name, j))
    }

    /// A string in parentheses at `i`, with its escapes and its balanced
    /// parentheses, and the index after it.
    fn literal_string(&mut self, i: usize) -> Option<usize> {
        let bytes = self.bytes;
        let mut j = i + 1;
        let mut open = 1usize;
        let found = loop {
            match bytes.get(j) {
                None => break None,
                Some(b'\\') => {
                    j += match &bytes[j + 1..] {
                        [] => break None,
                        [b'\r', b'\n', ..] => 3,
                        [first, ..] if (b'0'..=b'7').contains(first) => {
                            1 + bytes[j + 1..]
                                .iter()
                                .take(3)
                                .take_while(|c| (b'0'..=b'7').contains(c))
                                .count()
                        }
                        _ => 2,
                    };
                }
                Some(b'(') => {
                    if open > NESTING {
                        break None;
                    }
                    open += 1;
                    j += 1;
                }
                Some(b')') => {
                    open -= 1;
                    j += 1;
                    if open == 0 {
                        break Some(j);
                    }
                }
                Some(_) => j += 1,
            }
        };
        self.steps += j - i;
        found
    }

    /// A hexadecimal string at `i`, and the index after it.
    fn hex_string(&mut self, i: usize) -> Option<usize> {
        let bytes = self.bytes;
        let j = i
            + 1
            + bytes[i + 1..]
                .iter()
                .take_while(|&&c| is_white(c) || c.is_ascii_hexdigit())
                .count();
        self.steps += j - i;
        (bytes.get(j) == Some(&b'>')).then_some(j + 1)
    }

    /// An array at `i`, `[` to `]`, and the index after it. `lopdf` asks
    /// for its first element even when there is none, so at the deepest
    /// level even an empty array is not read.
    fn array(&mut self, i: usize, depth: usize) -> Option<(Object, usize)> {
        if depth == 0 {
            return None;
        }
        let mut j = self.space(i + 1);
        let mut items = Vec::new();
        loop {
            if self.bytes.get(j) == Some(&b']') {
                self.steps += 1;
                return Some((Object::Array(items), j + 1));
            }
            let (item, k) = self.object(j, depth)?;
            items.push(item);
            j = k;
        }
    }
}

/// True when the file has a name that reads `/Encrypt`, written plainly or
/// with `#xx` escapes, as `lopdf` reads names. A file `lopdf` takes as
/// encrypted has it in its trailer, which is never inside a compressed
/// stream; a name elsewhere only makes the reading more careful.
fn names_encrypt(bytes: &[u8]) -> bool {
    each_name(bytes, |name, _| name == b"Encrypt")
}

/// Hands each short name in the file (`/` and up to [`SHORT_NAME`] bytes,
/// read as `lopdf` reads names, `#xx` escapes and all) to `found`, with the
/// index just after it; a longer name is skipped. Stops when `found`
/// returns true, and says whether it did.
fn each_name(bytes: &[u8], mut found: impl FnMut(&[u8], usize) -> bool) -> bool {
    let regular = |c: u8| !b" \t\n\r\0\x0C()<>[]{}/%".contains(&c);
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'/' {
            i += 1;
            continue;
        }
        i += 1;
        let mut name = Vec::with_capacity(SHORT_NAME + 1);
        while i < bytes.len() {
            let c = bytes[i];
            let byte = if c == b'#' {
                match (
                    bytes.get(i + 1).and_then(|&h| hex(h)),
                    bytes.get(i + 2).and_then(|&l| hex(l)),
                ) {
                    (Some(h), Some(l)) => {
                        i += 3;
                        h << 4 | l
                    }
                    _ => break,
                }
            } else if regular(c) {
                i += 1;
                c
            } else {
                break;
            };
            // Past the longest name looked for, the rest is only read over.
            if name.len() <= SHORT_NAME {
                name.push(byte);
            }
        }
        if name.len() <= SHORT_NAME && found(&name, i) {
            return true;
        }
    }
    false
}

/// The longest name [`each_name`] hands on: enough for the ones looked for.
const SHORT_NAME: usize = 16;

/// How many streams the file could have, at most: every "stream" keyword
/// that is not part of "endstream".
fn count_streams(bytes: &[u8]) -> usize {
    bytes
        .windows(6)
        .enumerate()
        .filter(|&(i, w)| w == b"stream" && (i < 3 || &bytes[i - 3..i] != b"end"))
        .count()
}

/// [`read_bounded`]'s work: the DOI, title, authors and the rest from the XMP
/// metadata, then the document info, then a DOI printed on the first pages. An
/// encrypted file that cannot be read safely is marked encrypted with nothing else.
fn read_inner(bytes: &[u8], total: usize) -> PdfDetails {
    let Some(options) = load_options(bytes, total) else {
        return PdfDetails {
            encrypted: true,
            ..PdfDetails::default()
        };
    };
    let Ok(doc) = Document::load_mem_with_options(bytes, options) else {
        return PdfDetails::default();
    };
    let mut out = PdfDetails {
        encrypted: doc.is_encrypted() || doc.encryption_state.is_some(),
        ..PdfDetails::default()
    };
    let r = &mut out.reference;

    if let Some(xmp) = xmp(&doc) {
        if let Some(doi) = ["prism:doi", "pdfx:doi", "crossmark:DOI", "dc:identifier"]
            .iter()
            .flat_map(|tag| values(&xmp, tag))
            .find_map(|v| normalize_doi(&v).or_else(|| find_doi(&v)))
        {
            r.doi = doi;
            out.doi_source = Some(DoiSource::Metadata);
        }
        if let Some(t) = values(&xmp, "dc:title").into_iter().next() {
            r.title = clip(&t);
        }
        r.authors = values(&xmp, "dc:creator")
            .iter()
            .map(|n| Name::parse(&clip(n)))
            .filter(|n| !n.is_empty())
            .collect();
        if let Some(j) = values(&xmp, "prism:publicationName").into_iter().next() {
            r.container = clip(&j);
        }
        for tag in ["prism:volume", "prism:number"] {
            if let Some(v) = values(&xmp, tag).into_iter().next() {
                if tag == "prism:volume" {
                    r.volume = clip(&v);
                } else {
                    r.issue = clip(&v);
                }
            }
        }
        if let Some(p) = values(&xmp, "dc:publisher").into_iter().next() {
            r.publisher = clip(&p);
        }
        r.issued = [
            "prism:coverDate",
            "prism:publicationDate",
            "prism:coverDisplayDate",
        ]
        .iter()
        .flat_map(|tag| values(&xmp, tag))
        .find_map(|d| year_of(&d));
    }

    if let Some(info) = info(&doc) {
        let text = |key: &[u8]| -> Option<String> {
            info.get(key)
                .ok()
                .and_then(|o| doc.dereference(o).ok())
                .and_then(|(_, o)| lopdf::decode_text_string(o).ok())
                .map(|s| clip(&s))
                .filter(|s| !s.is_empty())
        };
        if r.doi.is_empty()
            && let Some(doi) = [&b"doi"[..], b"DOI", b"Subject", b"Keywords", b"Title"]
                .iter()
                .filter_map(|k| text(k))
                .find_map(|v| normalize_doi(&v).or_else(|| find_doi(&v)))
        {
            r.doi = doi;
            out.doi_source = Some(DoiSource::Metadata);
        }
        if r.title.is_empty()
            && let Some(t) = text(b"Title").filter(|t| plausible_title(t))
        {
            r.title = t;
        }
        if r.authors.is_empty()
            && let Some(a) = text(b"Author")
        {
            r.authors = split_authors(&a);
        }
    }

    if r.doi.is_empty() {
        let pages: Vec<u32> = doc
            .get_pages()
            .keys()
            .copied()
            .take(DOI_PAGES as usize)
            .collect();
        // A DOI the first pages print may be this article's or one they
        // cite, and nothing in the file tells the two apart: it is handed
        // back apart, for the person to check, and only when it is the one
        // DOI there. The search stops at the second.
        let mut found: Vec<String> = Vec::new();
        'pages: for p in pages {
            if let Ok(text) = doc.extract_text_with_limit(&[p], MAX_PAGE_TEXT) {
                for doi in find_dois(&text) {
                    if !found.contains(&doi) {
                        found.push(doi);
                        if found.len() > 1 {
                            break 'pages;
                        }
                    }
                }
            }
        }
        if let [doi] = found.as_slice() {
            out.printed_doi = Some(doi.clone());
        }
    }
    out
}

/// The document information dictionary, if the file has one.
fn info(doc: &Document) -> Option<&lopdf::Dictionary> {
    let o = doc.trailer.get(b"Info").ok()?;
    doc.dereference(o).ok()?.1.as_dict().ok()
}

/// The catalog's XMP metadata, as text.
fn xmp(doc: &Document) -> Option<String> {
    let o = doc.catalog().ok()?.get(b"Metadata").ok()?;
    let (_, o) = doc.dereference(o).ok()?;
    let Object::Stream(s) = o else { return None };
    let raw = if s.dict.get(b"Filter").is_ok() {
        s.decompressed_content_with_limit(MAX_INFLATE).ok()?
    } else {
        s.content.clone()
    };
    String::from_utf8(raw).ok()
}

/// Every value XMP gives for `tag`: the text inside `<tag>…</tag>` (or each
/// `<rdf:li>` in it), or the `tag="…"` attribute form.
fn values(xmp: &str, tag: &str) -> Vec<String> {
    let mut out = Vec::new();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut from = 0;
    while let Some(i) = xmp[from..].find(&open) {
        let start = from + i + open.len();
        from = start;
        // `<prism:doi>` but not `<prism:doiX>`.
        let Some(next) = xmp[start..].chars().next() else {
            break;
        };
        if !(next == '>' || next == '/' || next.is_whitespace()) {
            continue;
        }
        let Some(gt) = xmp[start..].find('>') else {
            break;
        };
        if xmp[start..start + gt].ends_with('/') {
            continue;
        }
        let body_start = start + gt + 1;
        let Some(end) = xmp[body_start..].find(&close) else {
            break;
        };
        let body = &xmp[body_start..body_start + end];
        from = body_start + end + close.len();
        let items = li_items(body);
        if items.is_empty() {
            push_text(&mut out, body);
        } else {
            for item in items {
                push_text(&mut out, item);
            }
        }
    }
    // The attribute form: `<rdf:Description prism:doi="10.1/x">`, with
    // either quote, as XML allows.
    for quote in ['"', '\''] {
        let attr = format!("{tag}={quote}");
        let mut from = 0;
        while let Some(i) = xmp[from..].find(&attr) {
            let at = from + i;
            let before = xmp[..at].chars().next_back();
            from = at + attr.len();
            if before.is_some_and(|c| !c.is_whitespace()) {
                continue;
            }
            if let Some(end) = xmp[from..].find(quote) {
                push_text(&mut out, &xmp[from..from + end]);
            }
        }
    }
    out
}

/// The text of each `<rdf:li>` in `body`.
fn li_items(body: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = body[from..].find("<rdf:li") {
        let start = from + i + "<rdf:li".len();
        let Some(gt) = body[start..].find('>') else {
            break;
        };
        let text_start = start + gt + 1;
        let Some(end) = body[text_start..].find("</rdf:li>") else {
            break;
        };
        out.push(&body[text_start..text_start + end]);
        from = text_start + end;
    }
    out
}

/// Keeps one XMP value: markup inside it (a nested element the reader does
/// not know) means it is not plain text, but an escaped `&lt;` is the
/// text's own "<" and stays.
fn push_text(out: &mut Vec<String>, raw: &str) {
    if raw.contains('<') {
        return;
    }
    let t = unescape(raw.trim());
    let t = t.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
}

/// XML's five named entities and numeric character references.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // The longest entity, "&#x10FFFF;", has its ";" at 10: looking no
        // further keeps a long run of "&" with no ";" from being read again
        // from each one.
        let Some(semi) = rest.bytes().take(11).position(|b| b == b';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..semi];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .or_else(|| ent.strip_prefix("#X"))
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// One line, without control characters, at most [`MAX_FIELD`] characters.
fn clip(s: &str) -> String {
    let one: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let one = one.split_whitespace().collect::<Vec<_>>().join(" ");
    one.chars().take(MAX_FIELD).collect()
}

/// Many writers put the file name or the program in Title ("Microsoft Word
/// - draft.docx", "untitled.pdf"); those are not the article's title.
fn plausible_title(t: &str) -> bool {
    let lower = t.to_lowercase();
    !(lower.ends_with(".pdf")
        || lower.ends_with(".doc")
        || lower.ends_with(".docx")
        || lower.ends_with(".tex")
        || lower.ends_with(".dvi")
        || lower.starts_with("microsoft word")
        || lower == "untitled"
        || t.chars().filter(|c| c.is_alphabetic()).count() < 3)
}

/// The Info dictionary's Author: one string, with the names joined by
/// ";", " and ", or "," between full names. "Smith, John and Doe, Jane"
/// is two names, each written family first.
fn split_authors(s: &str) -> Vec<Name> {
    let parts: Vec<&str> = if s.contains(';') {
        s.split(';').collect()
    } else {
        s.split(" and ").flat_map(split_commas).collect()
    };
    parts
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(Name::parse)
        .filter(|n| !n.is_empty())
        .collect()
}

/// A run of names joined by commas ("John Smith, Jane Doe") is split; a
/// comma inside one name ("Smith, John") is not: that comma has a single
/// word before it.
fn split_commas(s: &str) -> Vec<&str> {
    let full_names = s
        .split(',')
        .filter(|p| !p.trim().is_empty())
        .all(|p| p.trim().contains(' '));
    if s.contains(',') && full_names {
        s.split(',').collect()
    } else {
        vec![s]
    }
}

/// The year at the start of an XMP date ("2021-03-04", "2021").
fn year_of(s: &str) -> Option<Date> {
    let digits: String = s.trim().chars().take(4).collect();
    let year: i32 = digits.parse().ok()?;
    (1000..=9999).contains(&year).then(|| Date::year(year))
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::content::{Content, Operation};
    use lopdf::{Stream, dictionary};

    /// An ICC-based color space of `n` components whose profile stream
    /// holds `body`.
    fn icc(doc: &mut Document, n: i64, body: &str) -> Object {
        let id = doc.add_object(Stream::new(
            dictionary! { "N" => n },
            body.as_bytes().to_vec(),
        ));
        vec!["ICCBased".into(), id.into()].into()
    }

    /// A form one unit square in size that runs `ops`, with no resources
    /// of its own.
    fn unit_form(doc: &mut Document, ops: &str) -> ObjectId {
        doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 1.into(), 1.into()],
            },
            ops.as_bytes().to_vec(),
        ))
    }

    /// Adds a catalog over the page tree `pages_id` and saves the document.
    fn saved_with_catalog(mut doc: Document, pages_id: ObjectId) -> Vec<u8> {
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// Saves the document with its objects packed in object streams and a
    /// cross-reference stream.
    fn saved_in_object_streams(doc: &mut Document) -> Vec<u8> {
        let mut bytes = Vec::new();
        doc.save_with_options(
            &mut bytes,
            lopdf::SaveOptions::builder()
                .use_object_streams(true)
                .use_xref_streams(true)
                .build(),
        )
        .unwrap();
        bytes
    }

    /// A one-page PDF with optional Info entries, XMP and page text.
    fn pdf(info: &[(&str, &str)], xmp: Option<&str>, page_text: &str) -> Vec<u8> {
        let mut doc = document(info, xmp, page_text);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    /// The document [`pdf`] saves.
    fn document(info: &[(&str, &str)], xmp: Option<&str>, page_text: &str) -> Document {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(page_text)]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "Contents" => content_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![page_id.into()],
                "Count" => 1,
                "Resources" => resources_id,
            }),
        );
        let mut catalog = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
        if let Some(x) = xmp {
            let id = doc.add_object(Stream::new(
                dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
                x.as_bytes().to_vec(),
            ));
            catalog.set("Metadata", id);
        }
        let catalog_id = doc.add_object(catalog);
        doc.trailer.set("Root", catalog_id);
        if !info.is_empty() {
            let mut d = lopdf::Dictionary::new();
            for (k, v) in info {
                d.set(k.as_bytes().to_vec(), lopdf::text_string(v));
            }
            let id = doc.add_object(d);
            doc.trailer.set("Info", id);
        }
        doc
    }

    const XMP: &str = r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?>
<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:prism="http://prismstandard.org/namespaces/basic/2.0/">
<dc:title><rdf:Alt><rdf:li xml:lang="x-default">Insulin &amp; glucose in type 2 diabetes</rdf:li></rdf:Alt></dc:title>
<dc:creator><rdf:Seq><rdf:li>Maria Silva</rdf:li><rdf:li>Souza, João</rdf:li></rdf:Seq></dc:creator>
<prism:doi>10.1016/J.Diab.2021.01.002</prism:doi>
<prism:publicationName>Diabetes Research</prism:publicationName>
<prism:volume>12</prism:volume>
<prism:coverDate>2021-03-04</prism:coverDate>
</rdf:Description></rdf:RDF></x:xmpmeta>
<?xpacket end="w"?>"#;

    #[test]
    fn xmp_gives_the_doi_title_authors_and_journal() {
        let d = read_pdf(&pdf(&[("Title", "untitled.pdf")], Some(XMP), "no doi here"));
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        let r = d.reference;
        assert_eq!(r.doi, "10.1016/j.diab.2021.01.002");
        assert_eq!(r.title, "Insulin & glucose in type 2 diabetes");
        assert_eq!(r.authors.len(), 2);
        assert_eq!(r.authors[0].family, "Silva");
        assert_eq!(r.authors[1].family, "Souza");
        assert_eq!(r.authors[1].given, "João");
        assert_eq!(r.container, "Diabetes Research");
        assert_eq!(r.volume, "12");
        assert_eq!(r.issued, Some(Date::year(2021)));
    }

    #[test]
    fn the_info_dictionary_fills_in_what_xmp_lacks() {
        let d = read_pdf(&pdf(
            &[
                ("Title", "A trial of statins"),
                ("Author", "Ana Lima; Pedro Costa"),
                ("Subject", "Heart, doi:10.5555/ABC-123"),
            ],
            None,
            "",
        ));
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        assert_eq!(d.reference.doi, "10.5555/abc-123");
        assert_eq!(d.reference.title, "A trial of statins");
        let fam: Vec<_> = d
            .reference
            .authors
            .iter()
            .map(|n| n.family.as_str())
            .collect();
        assert_eq!(fam, ["Lima", "Costa"]);
    }

    #[test]
    fn a_doi_printed_on_the_first_page_is_handed_back_apart() {
        // It may be an article the page cites: never the article's own DOI.
        let d = read_pdf(&pdf(
            &[],
            None,
            "Received 2020. https://doi.org/10.1093/nar/gkab123.",
        ));
        assert_eq!(d.printed_doi.as_deref(), Some("10.1093/nar/gkab123"));
        assert_eq!(d.reference.doi, "");
        assert_eq!(d.doi_source, None);
    }

    #[test]
    fn the_first_pages_text_is_read_and_cut_at_the_limit() {
        let bytes = pdf(&[], None, "Statins after a stroke: a randomised trial");
        let text = first_pages_text(&bytes, 2, 1000);
        assert!(text.contains("Statins after a stroke"), "{text:?}");
        let short = first_pages_text(&bytes, 2, 7);
        assert_eq!(short.chars().count(), 7);
        assert!(text.starts_with(&short));
        assert_eq!(first_pages_text(&bytes, 0, 1000), "");
        assert_eq!(first_pages_text(b"not a pdf at all", 2, 1000), "");
    }

    /// A PDF of one page for each of `texts`, with an Info dictionary,
    /// XMP, a note written on the first page, a form and an embedded file.
    /// All pages share one resource dictionary, inherited from the page
    /// tree: a form drawn on the first page (whose own resources are that
    /// same dictionary), and a form and an image drawn only from the third
    /// page on. The document and the first page each have an associated
    /// file (`AF`).
    fn pages_pdf(texts: &[&str]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
        });
        let resources_id = doc.new_object_id();
        // Everything is painted in CMYK (fill and stroke), so the default
        // gray space is used only by the third page's gray image.
        let text_ops = |text: &str| {
            let black = || vec![0.into(), 0.into(), 0.into(), 1.into()];
            vec![
                Operation::new("k", black()),
                Operation::new("K", black()),
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 12.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(text)]),
                Operation::new("ET", vec![]),
            ]
        };
        let form = |doc: &mut Document, text: &str, resources: Option<ObjectId>| {
            let mut dict = dictionary! {
                "Type" => "XObject", "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            };
            if let Some(r) = resources {
                dict.set("Resources", r);
            }
            let ops = Content {
                operations: text_ops(text),
            };
            doc.add_object(Stream::new(dict, ops.encode().unwrap()))
        };
        let first_form = form(&mut doc, "first page form", Some(resources_id));
        let third_form = form(&mut doc, "third page secret drawing", None);
        let third_image = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8,
            },
            b"imagepayload3".to_vec(),
        ));
        // A JPEG drawn on the first page, which the reader of the copy
        // cannot inflate, with a stray `Resources` key to the shared
        // dictionary.
        let first_jpeg = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ColorSpace" => "DeviceCMYK", "BitsPerComponent" => 8,
                "Filter" => "DCTDecode", "Resources" => resources_id,
            },
            b"jpegpayload1".to_vec(),
        ));
        let profile = |doc: &mut Document, n: i64, body: &str| {
            doc.add_object(Stream::new(
                dictionary! { "N" => n },
                body.as_bytes().to_vec(),
            ))
        };
        let rgb_profile = profile(&mut doc, 3, "rgbprofile3");
        let cmyk_profile = profile(&mut doc, 4, "cmykprofile1");
        let gray_profile = profile(&mut doc, 1, "grayprofile3");
        // A soft mask (drawn on the first page) and a Type 3 font (on the
        // second) that draw with the shared dictionary too.
        let mask_form = form(&mut doc, "mask group", Some(resources_id));
        let glyph = doc.add_object(Stream::new(dictionary! {}, b"0 0 d0 0 0 1 1 re f".to_vec()));
        let type3 = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type3",
            "FontBBox" => vec![0.into(), 0.into(), 1.into(), 1.into()],
            "FontMatrix" => vec![1.into(), 0.into(), 0.into(), 1.into(), 0.into(), 0.into()],
            "CharProcs" => dictionary! { "a" => glyph },
            "Encoding" => dictionary! { "Differences" => vec![97.into(), "a".into()] },
            "FirstChar" => 97, "LastChar" => 97, "Widths" => vec![1.into()],
            "Resources" => resources_id,
        });
        doc.objects.insert(
            resources_id,
            Object::Dictionary(dictionary! {
                "Font" => dictionary! { "F1" => font_id, "F3" => type3 },
                "XObject" => dictionary! {
                    "Fx1" => first_form, "Fx3" => third_form, "Im3" => third_image,
                    "Im1" => first_jpeg,
                },
                // `DefaultCMYK` recolors what the first pages paint,
                // without being named; `CS3`, the RGB painting
                // (`DefaultRGB`) and the gray image (`DefaultGray`) are
                // only on the third page.
                "ColorSpace" => dictionary! {
                    "DefaultRGB" => vec!["ICCBased".into(), rgb_profile.into()],
                    "DefaultCMYK" => vec!["ICCBased".into(), cmyk_profile.into()],
                    "DefaultGray" => vec!["ICCBased".into(), gray_profile.into()],
                    "CS3" => vec!["CalRGB".into(), dictionary! {
                        "WhitePoint" => vec![Object::Real(0.9505), 1.into(), Object::Real(1.089)],
                        "Gamma" => vec![Object::Real(1.8), Object::Real(1.8), Object::Real(1.8)],
                    }.into()],
                },
                "ExtGState" => dictionary! {
                    "GS1" => dictionary! { "SMask" => dictionary! {
                        "S" => "Luminosity", "G" => mask_form,
                    } },
                },
            }),
        );
        let associated = |doc: &mut Document, body: &str| -> Object {
            let file = doc.add_object(Stream::new(
                dictionary! { "Type" => "EmbeddedFile" },
                body.as_bytes().to_vec(),
            ));
            let spec = doc.add_object(dictionary! {
                "Type" => "Filespec", "F" => Object::string_literal("data.csv"),
                "EF" => dictionary! { "F" => file },
            });
            vec![spec.into()].into()
        };
        // What rides on objects the kept pages draw, none of it needed to
        // draw them: the first form's associated file, XMP, private data
        // and reference to another file's page (whose file is embedded),
        // the JPEG's XMP and a marked-content property list's associated
        // file.
        let form_af = associated(&mut doc, "form associated body");
        let xmp_of = |doc: &mut Document, body: &str| {
            doc.add_object(Stream::new(
                dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
                body.as_bytes().to_vec(),
            ))
        };
        let form_xmp = xmp_of(&mut doc, "form xmp private");
        let jpeg_xmp = xmp_of(&mut doc, "image xmp private");
        let referenced = doc.add_object(Stream::new(
            dictionary! { "Type" => "EmbeddedFile" },
            b"referenced file body".to_vec(),
        ));
        if let Ok(Object::Stream(form)) = doc.get_object_mut(first_form) {
            form.dict.set("AF", form_af);
            form.dict.set("Metadata", form_xmp);
            form.dict.set(
                "PieceInfo",
                dictionary! { "Maker" => dictionary! {
                    "Private" => Object::string_literal("form maker private"),
                } },
            );
            form.dict.set(
                "Ref",
                dictionary! {
                    "F" => dictionary! {
                        "Type" => "Filespec", "F" => Object::string_literal("other.pdf"),
                        "EF" => dictionary! { "F" => referenced },
                    },
                    "Page" => 0,
                },
            );
        }
        if let Ok(Object::Stream(jpeg)) = doc.get_object_mut(first_jpeg) {
            jpeg.dict.set("Metadata", jpeg_xmp);
        }
        let property_af = associated(&mut doc, "property associated body");
        if let Ok(Object::Dictionary(shared)) = doc.get_object_mut(resources_id) {
            shared.set(
                "Properties",
                dictionary! { "P1" => dictionary! { "AF" => property_af } },
            );
        }
        let mut kids = Vec::new();
        for (i, text) in texts.iter().enumerate() {
            let mut operations = text_ops(text);
            if i == 0 {
                operations.push(Operation::new("BDC", vec!["Span".into(), "P1".into()]));
                operations.push(Operation::new("EMC", vec![]));
                operations.push(Operation::new("gs", vec!["GS1".into()]));
                operations.push(Operation::new("Do", vec!["Fx1".into()]));
                operations.push(Operation::new("Do", vec!["Im1".into()]));
            }
            if i == 1 {
                operations.push(Operation::new("BT", vec![]));
                operations.push(Operation::new("Tf", vec!["F3".into(), 12.into()]));
                operations.push(Operation::new("Tj", vec![Object::string_literal("a")]));
                operations.push(Operation::new("ET", vec![]));
            }
            if i >= 2 {
                operations.push(Operation::new("cs", vec!["CS3".into()]));
                operations.push(Operation::new("rg", vec![1.into(), 0.into(), 0.into()]));
                operations.push(Operation::new("Do", vec!["Fx3".into()]));
                operations.push(Operation::new("Do", vec!["Im3".into()]));
            }
            let content = Content { operations };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let mut page = dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            };
            if i == 0 {
                let note = doc.add_object(dictionary! {
                    "Type" => "Annot", "Subtype" => "Text",
                    "Contents" => Object::string_literal("my private margin note"),
                    "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
                });
                page.set("Annots", vec![note.into()]);
                let page_xmp = doc.add_object(Stream::new(
                    dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
                    b"<x:xmpmeta>page xmp</x:xmpmeta>".to_vec(),
                ));
                page.set("Metadata", page_xmp);
                page.set(
                    "PieceInfo",
                    dictionary! { "Maker" => dictionary! {
                        "Private" => Object::string_literal("maker private data"),
                    } },
                );
                let af = associated(&mut doc, "page associated body");
                page.set("AF", af);
            }
            kids.push(doc.add_object(page).into());
        }
        let count = kids.len() as i64;
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => count, "Resources" => resources_id,
            }),
        );
        let xmp = doc.add_object(Stream::new(
            dictionary! { "Type" => "Metadata", "Subtype" => "XML" },
            b"<x:xmpmeta>secret xmp</x:xmpmeta>".to_vec(),
        ));
        let field = doc.add_object(dictionary! {
            "FT" => "Tx", "T" => Object::string_literal("name"),
            "V" => Object::string_literal("typed form value"),
        });
        let file = doc.add_object(Stream::new(
            dictionary! { "Type" => "EmbeddedFile" },
            b"embedded file body".to_vec(),
        ));
        let document_af = associated(&mut doc, "document associated body");
        let catalog = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "AF" => document_af,
            "Pages" => pages_id,
            "Metadata" => xmp,
            "AcroForm" => dictionary! { "Fields" => vec![field.into()] },
            "Names" => dictionary! { "EmbeddedFiles" => dictionary! {
                "Names" => vec![Object::string_literal("a.txt"), dictionary! { "EF" => dictionary! { "F" => file } }.into()],
            } },
        });
        doc.trailer.set("Root", catalog);
        let info =
            doc.add_object(dictionary! { "Author" => Object::string_literal("ana.private") });
        doc.trailer.set("Info", info);
        let id = Object::string_literal("fileidentity42");
        doc.trailer.set("ID", vec![id.clone(), id]);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn each_page_keeps_its_number_and_the_limit_counts_them_all() {
        let bytes = pages_pdf(&["Page one title", "Page two abstract", "Page three results"]);
        let pages = first_pages_texts(&bytes, 5, 10_000);
        let numbers: Vec<u32> = pages.iter().map(|(n, _)| *n).collect();
        assert_eq!(numbers, [1, 2, 3], "{pages:?}");
        assert!(pages[0].1.contains("Page one title"), "{pages:?}");
        assert!(pages[2].1.contains("Page three results"), "{pages:?}");
        let joined: String = pages.iter().map(|(_, t)| t.as_str()).collect();
        assert_eq!(joined, first_pages_text(&bytes, 5, 10_000));
        // The limit is on all the pages together, not on each one.
        let first = pages[0].1.chars().count();
        let cut = first_pages_texts(&bytes, 5, first + 4);
        assert_eq!(cut.len(), 2, "{cut:?}");
        assert_eq!(cut[1].1.chars().count(), 4);
        assert_eq!(first_pages_texts(&bytes, 1, 10_000).len(), 1);
        assert!(first_pages_texts(b"not a pdf", 5, 100).is_empty());
    }

    #[test]
    fn a_copy_of_the_first_pages_keeps_only_those_pages() {
        let bytes = pages_pdf(&["Page one title", "Page two abstract", "Page three results"]);
        let cut = first_pages_pdf(&bytes, 2).expect("a copy");
        let doc = Document::load_mem(&cut).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        let text = first_pages_text(&cut, 5, 10_000);
        assert!(text.contains("Page one title"), "{text:?}");
        assert!(text.contains("Page two abstract"), "{text:?}");
        assert!(!text.contains("Page three"), "{text:?}");
        // Nothing of the rest rides along in the file's bytes either.
        let raw = String::from_utf8_lossy(&cut);
        for gone in [
            "Page three results",
            "my private margin note",
            "secret xmp",
            "typed form value",
            "embedded file body",
            "ana.private",
            "page xmp",
            "maker private data",
            "fileidentity42",
            // Files associated with the document or a page, through `AF`.
            "document associated body",
            "page associated body",
            // What rides on what the kept pages draw: associated files,
            // XMP, private data and an embedded file another page is
            // taken from.
            "form associated body",
            "form xmp private",
            "form maker private",
            "referenced file body",
            "image xmp private",
            "property associated body",
            // Drawn only on the third page, from resources the pages share.
            "third page secret drawing",
            "imagepayload3",
            // The default RGB and gray spaces apply only to the third
            // page's RGB painting and gray image.
            "rgbprofile3",
            "grayprofile3",
        ] {
            assert!(!raw.contains(gone), "{gone} is still in the copy");
        }
        // What the kept pages draw stays, the first page's form included.
        assert!(
            raw.contains("first page form"),
            "the first page lost its form"
        );
        assert!(raw.contains("mask group"), "the first page lost its mask");
        assert!(raw.contains("jpegpayload1"), "the first page lost its JPEG");
        let pages = doc.get_pages();
        let first = doc.get_dictionary(pages[&1]).unwrap();
        let resources = first.get(b"Resources").unwrap().as_dict().unwrap();
        let xobjects = resources.get(b"XObject").unwrap().as_dict().unwrap();
        assert!(xobjects.has(b"Fx1") && xobjects.has(b"Im1") && !xobjects.has(b"Fx3"));
        // The marked content's property list stays, without its file.
        let properties = resources.get(b"Properties").unwrap().as_dict().unwrap();
        assert!(properties.has(b"P1"));
        // The default CMYK space that recolors what the kept pages paint
        // stays; the spaces used only on the third page do not.
        let spaces = resources.get(b"ColorSpace").unwrap().as_dict().unwrap();
        assert!(!spaces.has(b"DefaultGray") && !spaces.has(b"CS3"));
        assert!(spaces.has(b"DefaultCMYK") && !spaces.has(b"DefaultRGB"));
        assert!(raw.contains("cmykprofile1"), "the first page lost its CMYK");
        assert!(
            resources
                .get(b"Font")
                .unwrap()
                .as_dict()
                .unwrap()
                .has(b"F1")
        );
        // A shorter file keeps all it has.
        let one = first_pages_pdf(&pages_pdf(&["Only page"]), 2).unwrap();
        assert_eq!(Document::load_mem(&one).unwrap().get_pages().len(), 1);
    }

    /// Two pages that share one resource dictionary with an ICC default
    /// gray space ("pagegray"), the first page drawing `first`. `Fx` is a
    /// form with resources of its own, a default RGB ("formrgb") and a
    /// default gray ("formgray"), that paints a square in whatever colors
    /// it is drawn in; `Fi` and `Fs` forms that draw with the page's
    /// resources and only fill or only stroke a square, and `Fw` one that
    /// draws `Fi` in the colors it is drawn in; `Im` an RGB image
    /// and `Mk` an image mask, which paints in the fill color.
    fn gray_pdf(first: &str) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let form_spaces = dictionary! {
            "DefaultRGB" => icc(&mut doc, 3, "formrgb"),
            "DefaultGray" => icc(&mut doc, 1, "formgray"),
        };
        let form = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Form",
                "BBox" => vec![0.into(), 0.into(), 1.into(), 1.into()],
                "Resources" => dictionary! { "ColorSpace" => form_spaces },
            },
            b"0 0 1 1 re f".to_vec(),
        ));
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
            },
            vec![255, 0, 0],
        ));
        let mask = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 1, "Height" => 1,
                "ImageMask" => true, "BitsPerComponent" => 1,
            },
            vec![0],
        ));
        let fills = unit_form(&mut doc, "0 0 1 1 re f");
        let strokes = unit_form(&mut doc, "0 0 1 1 re S");
        let wraps = unit_form(&mut doc, "/Fi Do");
        let page_gray = icc(&mut doc, 1, "pagegray");
        let resources = dictionary! {
            "ColorSpace" => dictionary! { "DefaultGray" => page_gray },
            "XObject" => dictionary! {
                "Fx" => form, "Fi" => fills, "Fs" => strokes, "Fw" => wraps, "Im" => image, "Mk" => mask,
            },
        };
        let mut kids = Vec::new();
        for content in [first, "0 0 1 1 re f"] {
            let content = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
            kids.push(
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages_id, "Contents" => content,
                    "MediaBox" => vec![0.into(), 0.into(), 10.into(), 10.into()],
                })
                .into(),
            );
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => 2, "Resources" => resources,
            }),
        );
        saved_with_catalog(doc, pages_id)
    }

    #[test]
    fn the_default_gray_goes_only_where_a_kept_page_paints_in_gray() {
        let kept = |first: &str| {
            let cut = first_pages_pdf(&gray_pdf(first), 1).expect("a copy");
            String::from_utf8_lossy(&cut).into_owned()
        };
        // Painted in the initial black, which is gray: the default stays.
        assert!(kept("0 0 10 10 re f").contains("pagegray"));
        // `Q` puts the gray back; a stroke left gray paints in gray too.
        assert!(kept("q 1 0 0 rg Q 0 0 10 10 re f").contains("pagegray"));
        assert!(kept("1 0 0 rg 0 0 10 10 re B").contains("pagegray"));
        assert!(kept("1 0 0 RG 0 0 10 10 re b").contains("pagegray"));
        // Switched to RGB before anything is painted, or painting
        // nothing: the default gray used only by the other page stays out.
        for rgb in [
            "1 0 0 rg 0 0 10 10 re f",
            "1 0 0 RG 0 0 10 10 re S",
            "0 0 10 10 re n",
        ] {
            assert!(!kept(rgb).contains("pagegray"), "{rgb}");
        }
        // A form with resources of its own paints in the colors it is drawn
        // in: its own default RGB applies, its default gray does not.
        let drawn = kept("1 0 0 rg 1 0 0 RG /Fx Do");
        assert!(drawn.contains("formrgb") && !drawn.contains("formgray"));
        assert!(!drawn.contains("pagegray"));
        let drawn = kept("/Fx Do");
        assert!(drawn.contains("formgray") && !drawn.contains("formrgb"));
        // A form that only fills does not use the stroke color it was
        // drawn in, whether its resources are its own or the page's.
        let drawn = kept("1 0 0 rg /Fx Do");
        assert!(drawn.contains("formrgb") && !drawn.contains("formgray"));
        assert!(!drawn.contains("pagegray"));
        assert!(!kept("1 0 0 rg /Fi Do").contains("pagegray"));
        assert!(kept("/Fi Do").contains("pagegray"));
        assert!(kept("1 0 0 rg /Fs Do").contains("pagegray"));
        assert!(!kept("1 0 0 RG /Fs Do").contains("pagegray"));
        // Drawn again, through another form, in gray: read again in gray.
        assert!(kept("1 0 0 rg /Fi Do 0 g /Fw Do").contains("pagegray"));
        assert!(!kept("1 0 0 rg /Fi Do /Fw Do").contains("pagegray"));
        // An ordinary image paints in its own space, not in the current
        // colors; an image mask paints in the fill color.
        assert!(!kept("/Im Do").contains("pagegray"));
        assert!(kept("/Mk Do").contains("pagegray"));
        assert!(!kept("1 0 0 rg /Mk Do").contains("pagegray"));
    }

    /// Two pages that share one resource dictionary with a Type 3 font
    /// `T3`, which graphics state `GF` also sets (its `Font` entry); the
    /// first page draws `first`, the second shows glyph `c`. The font has
    /// resources of its own: a default gray ("glyphgray"), a default RGB
    /// ("glyphrgb") and a form ("glyphsecret") that glyph `c` alone draws.
    /// Glyph `a` fills in RGB, glyph `b` in whatever color it starts in.
    fn type3_pdf(first: &str) -> Vec<u8> {
        type3_pdf_with(first, vec![97.into(), "a".into(), "b".into(), "c".into()])
    }

    /// [`type3_pdf`] with the font's own `Differences` encoding array.
    fn type3_pdf_with(first: &str, differences: Vec<Object>) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let gray = icc(&mut doc, 1, "glyphgray");
        let rgb = icc(&mut doc, 3, "glyphrgb");
        let secret = unit_form(&mut doc, "/glyphsecret BMC 0 0 1 1 re f EMC");
        let glyph =
            |doc: &mut Document, ops: &str| doc.add_object(Stream::new(dictionary! {}, ops.into()));
        let a = glyph(&mut doc, "1 0 d0 1 0 0 rg 0 0 1 1 re f");
        let b = glyph(&mut doc, "1 0 d0 0 0 1 1 re f");
        let c = glyph(&mut doc, "1 0 d0 /glyphc BMC /Gx Do EMC");
        let notdef = glyph(&mut doc, "1 0 d0 /glyphnotdef BMC EMC");
        let type3 = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type3",
            "FontBBox" => vec![0.into(), 0.into(), 1.into(), 1.into()],
            "FontMatrix" => vec![1.into(), 0.into(), 0.into(), 1.into(), 0.into(), 0.into()],
            "CharProcs" => dictionary! { "a" => a, "b" => b, "c" => c, ".notdef" => notdef },
            "Encoding" => dictionary! { "Differences" => differences },
            "FirstChar" => 97, "LastChar" => 100,
            "Widths" => vec![1.into(), 1.into(), 1.into(), 1.into()],
            "Resources" => dictionary! {
                "ColorSpace" => dictionary! { "DefaultGray" => gray, "DefaultRGB" => rgb },
                "XObject" => dictionary! { "Gx" => secret },
            },
        });
        let resources = doc.add_object(dictionary! {
            "Font" => dictionary! { "T3" => type3 },
            "ExtGState" => dictionary! {
                "GF" => dictionary! { "Font" => vec![type3.into(), 1.into()] },
            },
        });
        let mut kids = Vec::new();
        for content in [first, "BT /T3 1 Tf (c) Tj ET"] {
            let content = doc.add_object(Stream::new(dictionary! {}, content.into()));
            kids.push(
                doc.add_object(dictionary! {
                    "Type" => "Page", "Parent" => pages_id, "Contents" => content,
                    "Resources" => resources,
                    "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
                })
                .into(),
            );
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2 }),
        );
        saved_with_catalog(doc, pages_id)
    }

    #[test]
    fn a_type3_font_keeps_only_the_glyphs_the_kept_pages_show() {
        let copy = |first: &str| first_pages_pdf(&type3_pdf(first), 1);
        let glyphs = |cut: &[u8]| -> Vec<Vec<u8>> {
            let doc = Document::load_mem(cut).unwrap();
            let font = doc
                .objects
                .values()
                .find_map(|o| o.as_dict().ok().filter(|d| is_type3(d)))
                .expect("the font");
            let procs = font.get(b"CharProcs").unwrap().as_dict().unwrap();
            procs.iter().map(|(name, _)| name.clone()).collect()
        };
        // Shown by `Tf`, by a graphics state's font, in a `TJ` array, or in
        // a rendering mode that strokes: glyphs `a` and `b` stay, each read
        // from the text's state (so `b` paints in the initial gray), and
        // `c`, shown only on the page that is gone, goes with its form.
        for first in [
            "BT /T3 1 Tf (ab) Tj ET",
            "/GF gs BT (ab) Tj ET",
            "BT /T3 1 Tf [(a) -10 (b)] TJ ET",
            "BT /T3 1 Tf 1 0 0 RG 1 Tr (ab) Tj ET",
        ] {
            let cut = copy(first).expect(first);
            let raw = String::from_utf8_lossy(&cut);
            assert_eq!(glyphs(&cut), [b"a".to_vec(), b"b".to_vec()], "{first}");
            assert!(!raw.contains("glyphc"), "{first}");
            assert!(!raw.contains("glyphsecret"), "{first}");
            assert!(
                raw.contains("glyphgray") && raw.contains("glyphrgb"),
                "{first}"
            );
        }
        // Only `a`, which paints in RGB: `b`'s gray is not needed.
        let cut = copy("BT /T3 1 Tf (a) Tj ET").unwrap();
        assert_eq!(glyphs(&cut), [b"a".to_vec()]);
        let raw = String::from_utf8_lossy(&cut);
        assert!(raw.contains("glyphrgb") && !raw.contains("glyphgray"));
        // Text shown before the stream sets a font (`Q` puts the unset one
        // back): which glyphs it shows cannot be told, so no copy.
        assert_eq!(copy("BT (ab) Tj ET"), None);
        assert_eq!(copy("q BT /T3 1 Tf ET Q BT (ab) Tj ET"), None);
        // A code the encoding leaves out: some readers show `.notdef`,
        // others the standard encoding's glyph (`b` for code 98), so no
        // copy. A code it does name still goes.
        let only_a =
            |first: &str| first_pages_pdf(&type3_pdf_with(first, vec![97.into(), "a".into()]), 1);
        assert_eq!(only_a("BT /T3 1 Tf (b) Tj ET"), None);
        assert_eq!(only_a("BT /T3 1 Tf (ab) Tj ET"), None);
        assert_eq!(copy("BT /T3 1 Tf (d) Tj ET"), None);
        let cut = only_a("BT /T3 1 Tf (a) Tj ET").unwrap();
        assert_eq!(glyphs(&cut), [b"a".to_vec()]);
        assert!(!String::from_utf8_lossy(&cut).contains("glyphnotdef"));
        // One code named twice: readers differ on which glyph it shows,
        // so no copy, whichever code the kept page shows.
        let twice = |first: &str| {
            let diffs = vec![97.into(), "a".into(), 97.into(), "b".into(), "c".into()];
            first_pages_pdf(&type3_pdf_with(first, diffs), 1)
        };
        assert_eq!(twice("BT /T3 1 Tf (a) Tj ET"), None);
        assert_eq!(twice("BT /T3 1 Tf (b) Tj ET"), None);
    }

    #[test]
    fn no_copy_of_what_cannot_be_read() {
        assert_eq!(first_pages_pdf(b"not a pdf at all", 2), None);
        assert_eq!(first_pages_pdf(&pages_pdf(&["x"]), 0), None);
    }

    #[test]
    fn a_page_whose_drawing_cannot_be_read_keeps_none_of_the_shared_resources() {
        // Nothing shows which resources the page uses, so none go with it.
        let mut doc = Document::load_mem(&pages_pdf(&["one", "two", "three"])).unwrap();
        let first = doc.get_pages()[&1];
        let content = doc.get_page_contents(first)[0];
        let stream = doc
            .get_object_mut(content)
            .unwrap()
            .as_stream_mut()
            .unwrap();
        stream.dict.set("Filter", "FlateDecode");
        stream.set_content(b"this is not deflate data".to_vec());
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        let cut = first_pages_pdf(&bytes, 2).expect("a copy");
        let raw = String::from_utf8_lossy(&cut);
        assert!(!raw.contains("first page form"), "{raw}");
        assert!(!raw.contains("third page secret drawing"), "{raw}");
        assert!(!raw.contains("imagepayload3"), "{raw}");
    }

    #[test]
    fn a_file_name_in_title_is_not_taken_as_the_title() {
        let d = read_pdf(&pdf(
            &[("Title", "Microsoft Word - rascunho final.docx")],
            None,
            "",
        ));
        assert_eq!(d.reference.title, "");
        let d = read_pdf(&pdf(&[("Title", "scan_0001.pdf")], None, ""));
        assert_eq!(d.reference.title, "");
    }

    #[test]
    fn a_file_that_is_not_a_pdf_gives_nothing_and_does_not_fail() {
        assert_eq!(read_pdf(b"hello"), PdfDetails::default());
        assert_eq!(read_pdf(b"%PDF-1.7\n garbage"), PdfDetails::default());
        assert_eq!(read_pdf(&[]), PdfDetails::default());
        // A cut file: the first half of a real one.
        let full = pdf(&[("Title", "Something long enough")], Some(XMP), "x");
        let _ = read_pdf(&full[..full.len() / 2]);
    }

    #[test]
    fn looks_like_pdf_wants_the_header() {
        assert!(looks_like_pdf(b"%PDF-1.4\n..."));
        assert!(looks_like_pdf(b"\xef\xbb\xbf%PDF-1.4"));
        assert!(!looks_like_pdf(b"PK\x03\x04"));
        assert!(!looks_like_pdf(b""));
    }

    #[test]
    fn xmp_values_handle_the_attribute_form_and_near_names() {
        let x = r#"<rdf:Description prism:doi="10.1/abc" prism:doiX="nope"><prism:doiType>x</prism:doiType></rdf:Description>"#;
        assert_eq!(values(x, "prism:doi"), vec!["10.1/abc".to_string()]);
    }

    #[test]
    fn unescape_reads_entities_and_leaves_stray_ampersands() {
        assert_eq!(
            unescape("a &amp; b &#233; &#xE9; &bogus; & c"),
            "a & b é é &bogus; & c"
        );
    }

    #[test]
    fn info_authors_are_split_by_semicolon_and_or_comma_between_full_names() {
        let fam =
            |s: &str| -> Vec<String> { split_authors(s).into_iter().map(|n| n.family).collect() };
        assert_eq!(fam("A. Smith and B. Jones"), ["Smith", "Jones"]);
        assert_eq!(fam("John Smith, Jane Doe"), ["Smith", "Doe"]);
        assert_eq!(fam("Smith, John"), ["Smith"]);
    }

    #[test]
    fn info_authors_written_family_first_and_joined_by_and_are_two() {
        let names = split_authors("Smith, John and Doe, Jane");
        let got: Vec<_> = names
            .iter()
            .map(|n| (n.family.as_str(), n.given.as_str()))
            .collect();
        assert_eq!(got, [("Smith", "John"), ("Doe", "Jane")]);
        let fam: Vec<_> = split_authors("A. Smith, B. Jones and C. Lee")
            .into_iter()
            .map(|n| n.family)
            .collect();
        assert_eq!(fam, ["Smith", "Jones", "Lee"]);
    }

    #[test]
    fn a_page_that_prints_two_dois_gives_none() {
        // The second is most likely an article the first page cites.
        let d = read_pdf(&pdf(
            &[],
            None,
            "doi:10.1093/nar/gkab123 ... as shown before (doi:10.1038/s41586-020-2649-2).",
        ));
        assert_eq!(d.printed_doi, None);
        assert_eq!(d.reference.doi, "");
        // The same one printed twice is still one.
        let d = read_pdf(&pdf(
            &[],
            None,
            "https://doi.org/10.1093/nar/gkab123 doi:10.1093/NAR/gkab123",
        ));
        assert_eq!(d.printed_doi.as_deref(), Some("10.1093/nar/gkab123"));
        assert_eq!(d.reference.doi, "");
    }

    #[test]
    fn a_metadata_doi_leaves_the_printed_one_unread() {
        let d = read_pdf(&pdf(
            &[("doi", "10.1000/own")],
            None,
            "References: doi:10.1038/s41586-020-2649-2",
        ));
        assert_eq!(d.reference.doi, "10.1000/own");
        assert_eq!(d.doi_source, Some(DoiSource::Metadata));
        assert_eq!(d.printed_doi, None);
    }

    #[test]
    fn lengths_kept_elsewhere_are_counted_however_they_are_written() {
        let lengths = |bytes: &[u8]| indirect_lengths(&mut Scan::new(bytes), usize::MAX).unwrap();
        let bytes = b"<</Length 5 0 R>> <</Len#67th 6 0 R>> <</Length %c\n 7\n0 R>> \
            <</Length 5 0 R>> <</Length 12>> <</LengthX 8 0 R>> <</Length 9 0>>";
        // 5, 6 and 7; 5 again is the same object, and the rest are no
        // references to a length.
        assert_eq!(lengths(bytes), 3);
        assert_eq!(lengths(b"<</Length 12 /Filter /FlateDecode>>"), 0);
        // A comment between the parts, and after it, leaves it a reference.
        assert_eq!(lengths(b"/Length %a\n 4 %b\r 0 %c\r\n R"), 1);
    }

    #[test]
    fn a_comment_full_of_lengths_is_read_in_one_pass() {
        // Each name inside the comment starts a look for a reference that
        // runs into the same comment; read anew each time, the comment
        // would be read once per name. So would it when the look goes on
        // into more comments after it (and keeps the last one read), when
        // it finds a number there and crosses another comment before the
        // next, and when the comment is the last line, with no end of line.
        let lengths = |n: usize| " /Length %".repeat(n);
        let files = [
            format!("%{}\n1 0 obj\n", lengths(5000)),
            format!("%{}\n%later\n1 0 obj\n", lengths(5000)),
            format!("%{}\n%{}\n%later\n1 0 obj\n", lengths(3000), lengths(3000)),
            format!("%{}\n5 %x\n0 %y\nobj\n", lengths(5000)),
            format!("1 0 obj\n%{}", lengths(5000)),
        ];
        for file in files {
            let bytes = file.as_bytes();
            let mut scan = Scan::new(bytes);
            let bound = work_bound(&scan);
            assert_eq!(
                indirect_lengths(&mut scan, bound),
                Some(0),
                "{}",
                &file[..40]
            );
            assert!(
                scan.steps <= 4 * bytes.len(),
                "{} steps for {} bytes: {}",
                scan.steps,
                bytes.len(),
                &file[..40]
            );
        }
    }

    #[test]
    fn a_pass_that_takes_too_long_stops_and_the_limit_gets_stricter() {
        // Past its bound the count of lengths is unknown, never too small.
        let bytes = lengths_elsewhere(10);
        let mut scan = Scan::new(&bytes);
        assert_eq!(indirect_lengths(&mut scan, 0), None);
        let mut scan = Scan::new(&bytes);
        let bound = work_bound(&scan);
        assert_eq!(indirect_lengths(&mut scan, bound), Some(10));

        let total = MAX_LENGTH_INFLATE_TOTAL;
        // Measured under the budget, the usual limit stands either way.
        assert_eq!(share_out(total, None, Some((5, total)), || 1), MAX_INFLATE);
        // Too much to measure: the count of lengths, or else every stream.
        assert_eq!(share_out(total, Some(8), None, || 1000), total / 8);
        assert_eq!(share_out(total, None, None, || 1000), total / 1000);
        // Measured over the budget: the fewer of the two counts.
        assert_eq!(
            share_out(total, None, Some((7, total + 1)), || 1),
            total / 7
        );
        assert_eq!(
            share_out(total, Some(9), Some((20, total + 1)), || 1),
            total / 9
        );
        // Nothing to share out among: the usual limit.
        assert_eq!(share_out(total, None, None, || 0), MAX_INFLATE);
    }

    /// `n` lines that name a different object as a `/Length` each.
    fn lengths_elsewhere(n: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for k in 0..n {
            out.extend_from_slice(format!("<</Length {} 0 R>>\n", 100_000 + k).as_bytes());
        }
        out
    }

    /// An object stream `n 0 obj` holding `plain` bytes, deflated, with its
    /// `/Length` written as `length` (the real one when `None`).
    fn object_stream(n: usize, plain: usize, length: Option<&str>) -> Vec<u8> {
        let mut s = Stream::new(dictionary! {}, vec![b' '; plain]);
        s.compress().unwrap();
        let length = length.map_or_else(|| s.content.len().to_string(), str::to_string);
        let mut out = format!(
            "{n} 0 obj\n<</Type/ObjStm/N 1/First 4/Filter/FlateDecode/Length {length}>>stream\n"
        )
        .into_bytes();
        out.extend_from_slice(&s.content);
        out.extend_from_slice(b"\nendstream\nendobj\n");
        out
    }

    #[test]
    fn lengths_kept_elsewhere_keep_the_limit_when_no_object_stream_could_hold_them() {
        let plain = pdf(&[("Title", "A trial of statins")], None, "");
        assert_eq!(
            each_stream_limit(&plain, MAX_LENGTH_INFLATE_TOTAL),
            MAX_INFLATE
        );
        // Lengths kept elsewhere, but no stream that `lopdf` could open as
        // an object stream to read them.
        let mut many = plain.clone();
        many.extend(lengths_elsewhere(1000));
        assert_eq!(
            each_stream_limit(&many, MAX_LENGTH_INFLATE_TOTAL),
            MAX_INFLATE
        );
        assert_eq!(read_pdf(&plain).reference.title, "A trial of statins");
    }

    #[test]
    fn an_ordinary_object_stream_is_read_beside_many_lengths_kept_elsewhere() {
        // An object stream that inflates past 64 KiB, beside a thousand
        // objects named as a `/Length`: sharing the limit out among those
        // would have refused the stream and, with it, the whole file.
        let mut doc = document(&[("Title", "A trial of statins")], None, "");
        doc.add_object(Object::Array((0..20_000).map(Object::Integer).collect()));
        doc.add_object(Stream::new(dictionary! {}, lengths_elsewhere(1000)));
        let bytes = saved_in_object_streams(&mut doc);
        assert_eq!(
            indirect_lengths(&mut Scan::new(&bytes), usize::MAX),
            Some(1000)
        );
        assert_eq!(
            each_stream_limit(&bytes, MAX_LENGTH_INFLATE_TOTAL),
            MAX_INFLATE
        );
        assert_eq!(read_pdf(&bytes).reference.title, "A trial of statins");
    }

    #[test]
    fn object_streams_too_big_together_share_out_the_limit() {
        let total = MAX_LENGTH_INFLATE_TOTAL;
        let file = |streams: &[Vec<u8>]| {
            let mut out = b"%PDF-1.5\n".to_vec();
            for s in streams.iter() {
                out.extend_from_slice(s);
            }
            out.extend(lengths_elsewhere(1000));
            out
        };
        // Five that inflate to 1 MiB each fit together: the usual limit.
        let small: Vec<_> = (1..=5).map(|n| object_stream(n, 1 << 20, None)).collect();
        assert_eq!(each_stream_limit(&file(&small), total), MAX_INFLATE);
        // Five of 15 MiB do not: each gets a fifth of the budget.
        let big: Vec<_> = (1..=5).map(|n| object_stream(n, 15 << 20, None)).collect();
        assert_eq!(each_stream_limit(&file(&big), total), total / 5);
        // A length kept elsewhere is not known here, so the stream counts
        // the most it may inflate to: four fit, five do not.
        let unknown = |k: usize| -> Vec<_> {
            (1..=k)
                .map(|n| object_stream(n, 1 << 10, Some("900 0 R")))
                .collect()
        };
        assert_eq!(each_stream_limit(&file(&unknown(4)), total), MAX_INFLATE);
        assert_eq!(each_stream_limit(&file(&unknown(5)), total), total / 5);
        // Fewer distinct lengths than streams: shared among the lengths.
        let mut two = file(&big)[..].to_vec();
        two.truncate(two.len() - lengths_elsewhere(1000).len());
        two.extend(lengths_elsewhere(2));
        assert_eq!(each_stream_limit(&two, total), MAX_INFLATE.min(total / 2));
    }

    #[test]
    fn a_stream_dictionary_is_read_as_lopdf_reads_it() {
        let measure = |bytes: &[u8]| length_streams(&mut Scan::new(bytes), 1 << 20);
        // `>>` and `/First` inside a string, a comment, a hexadecimal string
        // and nested objects do not end the dictionary or name a key.
        let quoted = b"1 0 obj <</Note (a >> and /First \\) (here)) /Sub <</A [1 2.5 -.5 <41 42> \
            true null 3 0 R]>> % /First >>\n /Length 5>>stream\nhello\nendstream endobj";
        assert_eq!(measure(quoted), Some((0, 0)));
        // With a `/First`, however it is written, it is measured exactly.
        let named =
            b"1 0 obj <</Note (a >> \\)) /Fir#73t 2 /Length 5>>stream\r\nhello\r\nendstream";
        assert_eq!(measure(named), Some((1, 5)));
        // A dictionary not read here counts the most a stream may take.
        let odd = b"1 0 obj <</First 2 /Length 5 /Odd {}>>stream\nhello\nendstream";
        assert_eq!(measure(odd), Some((1, MAX_INFLATE)));
        // A `/Length` that does not end at `endstream` too.
        let off = b"1 0 obj <</First 2 /Length 3>>stream\nhello\nendstream";
        assert_eq!(measure(off), Some((1, MAX_INFLATE)));
        // Not a stream, or an `obj` not followed by a dictionary: nothing.
        assert_eq!(
            measure(b"1 0 obj <</First 2>> endobj 2 0 obj 7 endobj"),
            Some((0, 0))
        );
    }

    #[test]
    fn xmp_attributes_may_use_single_quotes() {
        let x = "<rdf:Description prism:doi='10.1/abc' dc:x=\"y\">";
        assert_eq!(values(x, "prism:doi"), vec!["10.1/abc".to_string()]);
    }

    #[test]
    fn an_escaped_less_than_stays_in_the_title_and_markup_does_not() {
        assert_eq!(
            values("<dc:title>Na &lt; K &amp; Cl</dc:title>", "dc:title"),
            vec!["Na < K & Cl".to_string()]
        );
        assert!(values("<dc:title><b>bold</b></dc:title>", "dc:title").is_empty());
    }

    #[test]
    fn a_long_run_of_ampersands_is_read_in_one_pass() {
        let s = format!("{}amp;", "&".repeat(1_000_000));
        let t = std::time::Instant::now();
        let out = unescape(&s);
        assert!(t.elapsed().as_secs() < 2, "took {:?}", t.elapsed());
        assert_eq!(out, format!("{}&", "&".repeat(999_999)));
    }

    #[test]
    fn object_streams_share_one_budget() {
        let packed = |n: usize| {
            let mut s = Stream::new(dictionary! { "Type" => "ObjStm" }, vec![b' '; n]);
            s.compress().unwrap();
            Object::Stream(s)
        };
        BUDGET.with(|b| b.set(150));
        let mut first = packed(100);
        assert!(spend_budget((1, 0), &mut first).is_some());
        assert_eq!(BUDGET.with(Cell::get), 50);
        // Handed back inflated, so `lopdf` does not inflate it again.
        let Object::Stream(s) = &first else { panic!() };
        assert!(s.dict.get(b"Filter").is_err());
        assert_eq!(s.content.len(), 100);
        // The second no longer fits: it is left out and the budget is spent.
        let mut second = packed(100);
        assert!(spend_budget((2, 0), &mut second).is_none());
        assert_eq!(BUDGET.with(Cell::get), 0);
        // Anything else passes untouched.
        let mut other = Object::Integer(7);
        assert_eq!(
            spend_budget((3, 0), &mut other),
            Some(((3, 0), Object::Integer(7)))
        );
    }

    #[test]
    fn details_in_an_object_stream_are_read_within_the_budget() {
        let mut doc = document(
            &[("Title", "A trial of statins"), ("Author", "Ana Lima")],
            None,
            "",
        );
        let bytes = saved_in_object_streams(&mut doc);
        assert_eq!(read_pdf(&bytes).reference.title, "A trial of statins");
        // With a budget smaller than the stream that holds them, the
        // details are not read, and nothing fails.
        assert_eq!(read_bounded(&bytes, 16).reference.title, "");
    }

    #[test]
    fn an_encrypted_file_with_too_many_streams_is_not_read() {
        let mut doc = document(&[("Title", "A trial of statins")], None, "");
        let id = Object::string_literal(vec![0x42u8; 16]);
        doc.trailer.set("ID", vec![id.clone(), id]);
        let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V2 {
            document: &doc,
            owner_password: "owner",
            user_password: "",
            key_length: 128,
            permissions: lopdf::Permissions::PRINTABLE,
        })
        .unwrap();
        doc.encrypt(&state).unwrap();
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        assert!(names_encrypt(&bytes));
        let d = read_pdf(&bytes);
        assert!(d.encrypted);
        assert_eq!(d.reference.title, "A trial of statins");
        // Shared out among its streams, a small budget leaves each too
        // little, so the file is kept but not read.
        let d = read_bounded(&bytes, 1024);
        assert!(d.encrypted);
        assert_eq!(d.reference.title, "");
    }

    #[test]
    fn the_encrypt_name_is_found_however_it_is_written() {
        assert!(names_encrypt(b"trailer << /Encrypt 5 0 R >>"));
        assert!(names_encrypt(b"<</Encr#79pt 5 0 R>>"));
        assert!(names_encrypt(b"/Encrypt"));
        assert!(!names_encrypt(b"<< /EncryptMetadata false >>"));
        assert!(!names_encrypt(b"(Encrypt) /Encryp"));
        assert_eq!(count_streams(b"stream\nx\nendstream\nstream\r\n"), 2);
    }
}
