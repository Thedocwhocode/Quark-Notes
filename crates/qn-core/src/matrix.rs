//! The extraction matrix (phase 16, deliverable 2): a note with one row per
//! article of the library and one column per variable (sample,
//! intervention, outcome, result), where each cell keeps what the article
//! says for that variable and the page and words that back it up. Kept in
//! the vault and synced encrypted like any other note.
//!
//! A matrix lives in the note's element map, one value per field, as the
//! table does ([`crate::table`]), so two devices that fill different cells
//! keep both:
//!
//! - `title`: the matrix's title;
//! - `c:<col>:name`, `c:<col>:ask`, `c:<col>:rank`: a variable, with what
//!   it asks of each article (said to whoever fills it in);
//! - `r:<row>:note`, `r:<row>:rank`: a row and the article note it is for;
//! - `v:<row>:<col>`: what a reading of the article found for the cell
//!   (`{text, page, quote}`);
//! - `m:<row>:<col>`: the person's entry for the cell (`{text, page,
//!   quote}`), which shows over the reading;
//! - `c:<col>:gone`, `r:<row>:gone`: a variable or row removed for good.
//!
//! The reading and the person's entry are kept apart, as in the structured
//! summary ([`crate::summary`]): a new reading never overwrites what the
//! person wrote, and a reading on one device and a correction on another
//! both survive a sync. An entry with no text is "not found": the person
//! looked and the article does not say it.
//!
//! Analogy: the reading table of a systematic review, where each article
//! is a card in a row of pigeonholes. Each hole holds a slip with the
//! answer and, clipped to it, the photocopied line and its page, so the
//! committee can check any answer against the article itself.
//!
//! The matrix exports to CSV and to a spreadsheet (`.xlsx`), see
//! [`Workspace::matrix_export`].

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::keyed::prelude::*;
use crate::sheet::{Cell, csv, xlsx};
use crate::summary::{MAX_PAGE, MAX_QUOTE, clip};

/// Most variables a matrix holds.
pub const MAX_MATRIX_COLUMNS: usize = 40;
/// Most articles a matrix holds: as many as one import brings.
pub const MAX_MATRIX_ROWS: usize = crate::library::MAX_IMPORT_REFS;
/// Longest title, in characters.
pub const MAX_MATRIX_TITLE: usize = 200;
/// Longest variable name, in characters.
pub const MAX_VARIABLE_NAME: usize = 80;
/// Longest description of what a variable asks, in characters.
pub const MAX_VARIABLE_ASK: usize = 300;
/// Longest text of a cell, in characters.
pub const MAX_MATRIX_CELL: usize = 2_000;
/// Most changes one save may carry.
pub const MAX_MATRIX_OPS: usize = 5_000;

/// One variable as the editor shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatrixColumn {
    pub id: String,
    pub name: String,
    /// What the variable asks of each article; may be empty.
    pub ask: String,
}

/// One cell as the editor shows it: the person's entry if there is one,
/// else what the reading found.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MatrixCell {
    /// What the article says; empty when it was looked for and not found.
    pub text: String,
    /// The page of the article that prints it (the first is 1).
    pub page: Option<u32>,
    /// The words of that page it comes from.
    pub quote: String,
    /// The person wrote this cell.
    pub by_person: bool,
    /// A reading also filled this cell, under the person's entry: the
    /// editor offers to go back to it.
    pub has_reading: bool,
}

/// The article a row is for, as the matrix names it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct MatrixArticle {
    /// The article's title (the record's, else the note's).
    pub title: String,
    /// The key a citation uses for it (`@key`), if the record has one.
    pub key: String,
    /// The year it came out, if the record says.
    pub year: Option<i32>,
    pub doi: String,
    /// The note is in the trash or no longer on this device.
    pub missing: bool,
    /// The article's note is guarded, marked itself or in a marked folder
    /// (phase 20, 8b2b): the row shows a lock, and an export leaves it out
    /// unless the person says to put it in.
    pub guarded: bool,
    /// Held back: guarded and read while the drawer is closed. Only the
    /// note's own title shows, which the note list shows anyway; the
    /// record's details and the row's cells are not sent.
    pub held: bool,
}

impl MatrixArticle {
    /// The article's first cells in an exported file (matrix or screening):
    /// title, citation key, year (as a number) and DOI.
    pub(crate) fn cells(&self) -> [Cell; 4] {
        [
            Cell::Text(self.title.clone()),
            Cell::Text(self.key.clone()),
            self.year
                .map_or(Cell::Empty, |y| Cell::Number(i64::from(y))),
            Cell::Text(self.doi.clone()),
        ]
    }
}

/// One row: the article note it is for and its cells that hold something,
/// by variable id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatrixRow {
    pub id: String,
    pub note: String,
    pub article: MatrixArticle,
    pub cells: BTreeMap<String, MatrixCell>,
}

/// A whole matrix, variables and rows in their order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatrixView {
    pub title: String,
    pub columns: Vec<MatrixColumn>,
    pub rows: Vec<MatrixRow>,
}

/// One change to a matrix. `after` places a variable or row after the one
/// it names; without it, it goes first.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum MatrixOp {
    SetTitle {
        title: String,
    },
    AddColumn {
        id: String,
        name: String,
        #[serde(default)]
        ask: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Changes what is given of a variable; the rest stays.
    SetColumn {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        ask: Option<String>,
    },
    MoveColumn {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a variable and all its cells, for good.
    RemoveColumn {
        id: String,
    },
    /// Adds a row for article note `note`, which the matrix must not have
    /// yet.
    AddRow {
        id: String,
        note: String,
        #[serde(default)]
        after: Option<String>,
    },
    MoveRow {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a row and all its cells, for good. The article stays.
    RemoveRow {
        id: String,
    },
    /// The person's entry for a cell: its text (empty for "not found"),
    /// and the page that prints it, with the words if they copy them. An
    /// excerpt needs its page.
    SetCell {
        row: String,
        col: String,
        text: String,
        #[serde(default)]
        page: Option<u32>,
        #[serde(default)]
        quote: String,
    },
    /// Drops the person's entry: the cell shows what the reading found
    /// again, or nothing.
    ResetCell {
        row: String,
        col: String,
    },
    /// What a reading of the article found for a cell (deliverable 2b):
    /// the answer, the page that prints it and the words of that page.
    /// Only the app writes it, once the model's answer was checked against
    /// the page (`extract` in the `qn-ask` crate); it is never read from a
    /// window's JSON, so a window cannot pass its own text off as a
    /// checked reading. It goes under the person's entry, never over it.
    #[serde(skip_deserializing)]
    Reading {
        row: String,
        col: String,
        text: String,
        page: u32,
        quote: String,
    },
}

/// A cell's entry as stored, the reading's or the person's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    #[serde(default)]
    text: String,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    quote: String,
}

/// A variable as read from the element map.
#[derive(Clone, Debug)]
struct Column {
    name: String,
    ask: String,
    rank: String,
}

/// A row as read from the element map.
#[derive(Clone, Debug)]
struct Row {
    note: String,
    rank: String,
}

/// A cell's place: row and variable ids.
type Place = (String, String);

/// A matrix read from its element map, changed op by op while a save is
/// checked, so every op sees the ones before it.
#[derive(Debug, Default)]
struct Model {
    title: String,
    columns: HashMap<String, Column>,
    rows: HashMap<String, Row>,
    /// Ids removed for good (tombstones), never reused.
    gone_cols: HashSet<String>,
    gone_rows: HashSet<String>,
    /// Every stored reading and entry, live or not.
    read: HashMap<Place, Entry>,
    mine: HashMap<Place, Entry>,
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("{}: {why}", Model::NAME))
}

/// A stored entry held to the limits when read: a page out of range points
/// nowhere, and an excerpt with no page (or no text) goes with it.
fn tidy(e: Entry) -> Entry {
    let text = clip(&e.text, MAX_MATRIX_CELL);
    let page = e.page.filter(|p| (1..=MAX_PAGE).contains(p));
    let quote = match page {
        Some(_) if !text.is_empty() => clip(&e.quote, MAX_QUOTE),
        _ => String::new(),
    };
    Entry {
        page: page.filter(|_| !text.is_empty()),
        text,
        quote,
    }
}

/// The cell shown for one place: the person's entry over the reading. The
/// person's entry with no page keeps the reading's page and words, so the
/// person still sees where the reading found it; one with no text is
/// "not found" and points nowhere.
fn merge(read: Option<&Entry>, mine: Option<&Entry>) -> Option<MatrixCell> {
    let has_reading = read.is_some_and(|r| !r.text.is_empty());
    match (read, mine) {
        (_, Some(m)) if m.text.is_empty() => Some(MatrixCell {
            by_person: true,
            has_reading,
            ..MatrixCell::default()
        }),
        (r, Some(m)) => {
            let (page, quote) = match (m.page, r) {
                (Some(p), _) => (Some(p), m.quote.clone()),
                (None, Some(r)) if has_reading => (r.page, r.quote.clone()),
                _ => (None, String::new()),
            };
            Some(MatrixCell {
                text: m.text.clone(),
                page,
                quote,
                by_person: true,
                has_reading,
            })
        }
        (Some(r), None) if has_reading => Some(MatrixCell {
            text: r.text.clone(),
            page: r.page,
            quote: r.quote.clone(),
            by_person: false,
            has_reading,
        }),
        _ => None,
    }
}

impl Model {
    /// Reads a matrix from its element map. Anything malformed is left out,
    /// so a matrix written by a newer version, or damaged, still opens.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let (title, cols, rows) = read_grid(elements, |kind, place, value| {
            let into = match kind {
                "v" => &mut m.read,
                "m" => &mut m.mine,
                _ => return,
            };
            if let Ok(entry) = serde_json::from_value::<Entry>(value) {
                into.insert(place, tidy(entry));
            }
        });
        m.title = title;
        for (id, rank) in cols.live() {
            let text = |field| cols.text(id, field).unwrap_or_default().to_owned();
            let (name, ask, rank) = (text("name"), text("ask"), rank.clone());
            m.columns.insert(id.clone(), Column { name, ask, rank });
        }
        // A row with no article cannot say what it is for: it is left out.
        for (id, rank) in rows.live() {
            if let Some(note) = rows.text(id, "note").filter(|n| valid_note(n)) {
                let (note, rank) = (note.to_owned(), rank.clone());
                m.rows.insert(id.clone(), Row { note, rank });
            }
        }
        m.gone_cols = cols.gone;
        m.gone_rows = rows.gone;
        m
    }

    /// The variables (`"c"`) or the rows (`"r"`) in their order, as
    /// `(id, rank)`.
    fn order(&self, prefix: &str) -> Vec<(String, String)> {
        if prefix == "c" {
            ordered(self.columns.iter().map(|(id, c)| (id, &c.rank)))
        } else {
            ordered(self.rows.iter().map(|(id, r)| (id, &r.rank)))
        }
    }

    /// The live rows of `id`'s article, `id` included, smallest id first.
    /// Two devices that add the same article while apart each make a row;
    /// once their saves meet, both rows are stored. The first of them is
    /// the one shown (see [`Model::view`]); a removal or a reset acts on
    /// all of them, so neither comes back.
    fn twins(&self, id: &str) -> Vec<String> {
        let Some(note) = self.rows.get(id).map(|r| &r.note) else {
            return Vec::new();
        };
        let mut ids: Vec<String> = self
            .rows
            .iter()
            .filter(|(_, r)| r.note == *note)
            .map(|(i, _)| i.clone())
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The matrix as the editor shows it, every article named by `name`.
    /// An article with twin rows (see [`Model::twins`]) shows once, at the
    /// place of its first row, each cell taken from the first row the
    /// person filled (else the first a reading filled), so the answers
    /// given on either device are kept.
    fn view(&self, mut name: impl FnMut(&str) -> MatrixArticle) -> MatrixView {
        let columns: Vec<MatrixColumn> = self
            .order("c")
            .into_iter()
            .map(|(id, _)| {
                let c = &self.columns[&id];
                MatrixColumn {
                    id,
                    name: c.name.clone(),
                    ask: c.ask.clone(),
                }
            })
            .collect();
        let rows = self
            .order("r")
            .into_iter()
            .filter_map(|(id, _)| {
                let twins = self.twins(&id);
                (twins.first() == Some(&id)).then_some((id, twins))
            })
            .map(|(id, twins)| {
                let cells = columns
                    .iter()
                    .filter_map(|c| {
                        // A twin the person filled comes before one only
                        // a reading filled, as within one row.
                        let places: Vec<Place> = twins
                            .iter()
                            .map(|row| (row.clone(), c.id.clone()))
                            .collect();
                        let place = places
                            .iter()
                            .find(|p| self.mine.contains_key(*p))
                            .or_else(|| places.iter().find(|p| self.read.contains_key(*p)))?;
                        let cell = merge(self.read.get(place), self.mine.get(place))?;
                        Some((c.id.clone(), cell))
                    })
                    .collect();
                let note = self.rows[&id].note.clone();
                MatrixRow {
                    article: name(&note),
                    id,
                    note,
                    cells,
                }
            })
            .collect();
        MatrixView {
            title: self.title.clone(),
            columns,
            rows,
        }
    }

    /// Refuses a variable name or description that does not fit.
    fn check_column(name: Option<&str>, ask: Option<&str>) -> Result<()> {
        if let Some(n) = name {
            check_label(Self::NAME, n, MAX_VARIABLE_NAME, "variable name")?;
        }
        if ask.is_some_and(|a| too_long(a, MAX_VARIABLE_ASK)) {
            return Err(bad(&format!(
                "description longer than {MAX_VARIABLE_ASK} characters"
            )));
        }
        Ok(())
    }

    /// The live place `(row, col)`, refused if either is unknown.
    fn place(&self, row: &str, col: &str) -> Result<Place> {
        if !self.rows.contains_key(row) {
            return Err(bad("unknown row"));
        }
        if !self.columns.contains_key(col) {
            return Err(bad("unknown variable"));
        }
        Ok((row.to_owned(), col.to_owned()))
    }

    /// New ranks for moving variable (`prefix` "c") or row ("r") `id` after
    /// `after`, recorded in the save. The item may already be in place
    /// (a move) or not yet (an addition).
    fn move_to(
        &self,
        prefix: &str,
        id: &str,
        after: Option<&str>,
        edits: &mut Edits,
    ) -> Result<Vec<(String, String)>> {
        let ranks = reorder(Self::NAME, self.order(prefix), id, after)?;
        for (i, r) in &ranks {
            edits.insert(format!("{prefix}:{i}:rank"), Some(json_str(r)));
        }
        Ok(ranks)
    }

    /// The row a cell of `row`'s article is written on: the article's
    /// shown row, its first twin (see [`Model::twins`]). The same cell's
    /// reading (`prefix` "v") or entry ("m") leaves the other twins, so an
    /// editor still naming a twin that another device's row now stands in
    /// front of saves where the answer will show.
    fn shown_twin(&mut self, row: &str, col: &str, prefix: &str, edits: &mut Edits) -> String {
        let twins = self.twins(row);
        let shown = twins.first().map_or_else(|| row.to_owned(), Clone::clone);
        let cells = if prefix == "v" {
            &mut self.read
        } else {
            &mut self.mine
        };
        for twin in twins.iter().filter(|t| **t != shown) {
            if cells.remove(&(twin.clone(), col.to_owned())).is_some() {
                edits.insert(format!("{prefix}:{twin}:{col}"), None);
            }
        }
        shown
    }

    /// Removes every stored reading and entry that `pick` selects, from the
    /// model and on disk.
    fn drop_cells(&mut self, pick: impl Fn(&Place) -> bool, edits: &mut Edits) {
        for (prefix, cells) in [("v", &mut self.read), ("m", &mut self.mine)] {
            let picked: Vec<Place> = cells.keys().filter(|k| pick(k)).cloned().collect();
            for k in picked {
                edits.insert(format!("{prefix}:{}:{}", k.0, k.1), None);
                cells.remove(&k);
            }
        }
    }

    /// Checks one op against the matrix as the earlier ops left it, then
    /// records it in the model and in `edits`.
    fn apply(&mut self, op: &MatrixOp, edits: &mut Edits) -> Result<()> {
        match op {
            MatrixOp::SetTitle { title } => {
                check_label(Self::NAME, title, MAX_MATRIX_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            MatrixOp::AddColumn {
                id,
                name,
                ask,
                after,
            } => {
                let used = (self.columns.contains_key(id), self.gone_cols.contains(id));
                let room = (self.columns.len(), MAX_MATRIX_COLUMNS);
                check_new_item(Self::NAME, id, used, room, "variables")?;
                Self::check_column(Some(name), Some(ask))?;
                let ranks = self.move_to("c", id, after.as_deref(), edits)?;
                edits.insert(format!("c:{id}:name"), Some(json_str(name)));
                edits.insert(format!("c:{id}:ask"), Some(json_str(ask)));
                let column = |rank| Column {
                    name: name.clone(),
                    ask: ask.clone(),
                    rank,
                };
                for (i, r) in ranks {
                    match self.columns.get_mut(&i) {
                        Some(c) => c.rank = r,
                        None => {
                            self.columns.insert(i, column(r));
                        }
                    }
                }
            }
            MatrixOp::SetColumn { id, name, ask } => {
                Self::check_column(name.as_deref(), ask.as_deref())?;
                let c = self
                    .columns
                    .get_mut(id)
                    .ok_or_else(|| bad("unknown variable"))?;
                if let Some(n) = name {
                    edits.insert(format!("c:{id}:name"), Some(json_str(n)));
                    c.name.clone_from(n);
                }
                if let Some(a) = ask {
                    edits.insert(format!("c:{id}:ask"), Some(json_str(a)));
                    c.ask.clone_from(a);
                }
            }
            MatrixOp::MoveColumn { id, after } => {
                if !self.columns.contains_key(id) {
                    return Err(bad("unknown variable"));
                }
                let ranks = self.move_to("c", id, after.as_deref(), edits)?;
                for (i, r) in ranks {
                    if let Some(c) = self.columns.get_mut(&i) {
                        c.rank = r;
                    }
                }
            }
            MatrixOp::RemoveColumn { id } => {
                let items = (&mut self.columns, &mut self.gone_cols);
                let fields = ["name", "ask", "rank"];
                remove_item(Self::NAME, items, edits, ("c", id, "variable"), &fields)?;
                self.drop_cells(|(_, col)| col == id, edits);
            }
            MatrixOp::AddRow { id, note, after } => {
                let used = (self.rows.contains_key(id), self.gone_rows.contains(id));
                let room = (self.rows.len(), MAX_MATRIX_ROWS);
                check_new_item(Self::NAME, id, used, room, "articles")?;
                if !valid_note(note) {
                    return Err(bad("malformed note id"));
                }
                if self.rows.values().any(|r| r.note == *note) {
                    return Err(bad("the article is already in the matrix"));
                }
                let ranks = self.move_to("r", id, after.as_deref(), edits)?;
                edits.insert(format!("r:{id}:note"), Some(json_str(note)));
                for (i, rank) in ranks {
                    let note = self
                        .rows
                        .get(&i)
                        .map_or_else(|| note.clone(), |r| r.note.clone());
                    self.rows.insert(i, Row { note, rank });
                }
            }
            MatrixOp::MoveRow { id, after } => {
                if !self.rows.contains_key(id) {
                    return Err(bad("unknown row"));
                }
                let ranks = self.move_to("r", id, after.as_deref(), edits)?;
                for (i, r) in ranks {
                    if let Some(row) = self.rows.get_mut(&i) {
                        row.rank = r;
                    }
                }
            }
            MatrixOp::RemoveRow { id } => {
                // The twins go too: left, one of them would show again.
                let twins = self.twins(id);
                let gone = if twins.is_empty() {
                    vec![id.clone()]
                } else {
                    twins
                };
                for row in &gone {
                    let items = (&mut self.rows, &mut self.gone_rows);
                    remove_item(
                        Self::NAME,
                        items,
                        edits,
                        ("r", row, "row"),
                        &["rank", "note"],
                    )?;
                }
                self.drop_cells(|(row, _)| gone.contains(row), edits);
            }
            MatrixOp::SetCell {
                row,
                col,
                text,
                page,
                quote,
            } => {
                self.place(row, col)?;
                if too_long(text, MAX_MATRIX_CELL) {
                    return Err(bad(&format!(
                        "text longer than {MAX_MATRIX_CELL} characters"
                    )));
                }
                if too_long(quote, MAX_QUOTE) {
                    return Err(bad(&format!("excerpt longer than {MAX_QUOTE} characters")));
                }
                if page.is_some_and(|p| !(1..=MAX_PAGE).contains(&p)) {
                    return Err(bad("page out of range"));
                }
                let entry = Entry {
                    text: clip(text, MAX_MATRIX_CELL),
                    page: *page,
                    quote: clip(quote, MAX_QUOTE),
                };
                if entry.text.is_empty() && (entry.page.is_some() || !entry.quote.is_empty()) {
                    return Err(bad("a cell with no text points at no page"));
                }
                if entry.page.is_none() && !entry.quote.is_empty() {
                    return Err(bad("an excerpt needs its page"));
                }
                let shown = self.shown_twin(row, col, "m", edits);
                edits.insert(
                    format!("m:{shown}:{col}"),
                    Some(serde_json::to_string(&entry)?),
                );
                self.mine.insert((shown, col.clone()), entry);
            }
            MatrixOp::Reading {
                row,
                col,
                text,
                page,
                quote,
            } => {
                self.place(row, col)?;
                if text.trim().is_empty() || quote.trim().is_empty() {
                    return Err(bad("a reading needs its text and excerpt"));
                }
                if !(1..=MAX_PAGE).contains(page) {
                    return Err(bad("page out of range"));
                }
                let entry = Entry {
                    text: clip(text, MAX_MATRIX_CELL),
                    page: Some(*page),
                    quote: clip(quote, MAX_QUOTE),
                };
                let shown = self.shown_twin(row, col, "v", edits);
                edits.insert(
                    format!("v:{shown}:{col}"),
                    Some(serde_json::to_string(&entry)?),
                );
                self.read.insert((shown, col.clone()), entry);
            }
            MatrixOp::ResetCell { row, col } => {
                self.place(row, col)?;
                // The person's entry goes from every twin row, so none of
                // theirs shows in its place.
                for twin in self.twins(row) {
                    edits.insert(format!("m:{twin}:{col}"), None);
                    self.mine.remove(&(twin, col.clone()));
                }
            }
        }
        Ok(())
    }
}

/// The article notes a matrix's rows are about: the notes whose words its
/// cells may quote (phase 20, 8d). `None` when a reading or an entry is
/// kept for a row that is not there (removed on one device while a cell
/// was set on another): what it quotes can no longer be told, so the
/// matrix counts as guarded, like a page torn from its binder.
pub(crate) fn matrix_articles(elements: &[(String, String)]) -> Option<Vec<String>> {
    let model = Model::read(elements);
    let orphan = model
        .read
        .keys()
        .chain(model.mine.keys())
        .any(|(row, _)| !model.rows.contains_key(row));
    if orphan {
        return None;
    }
    let view = model.view(|_| MatrixArticle::default());
    Some(view.rows.into_iter().map(|r| r.note).collect())
}

/// A matrix's title, excerpt and search text, for the note list and the
/// search index: the title (or, untitled, the first variable's name), the
/// variable names as the excerpt, and every cell's text and excerpt but
/// those of a row whose article `guarded` names (phase 20, 8b2b3): those
/// cells quote a sensitive article, so a search never finds the matrix by
/// them nor shows them in a passage, whatever the drawer, as a binder's
/// index leaves out the pages kept face down.
pub(crate) fn matrix_summary(
    elements: &[(String, String)],
    guarded: impl Fn(&str) -> bool,
) -> (String, String, String) {
    let view = Model::read(elements).view(|_| MatrixArticle::default());
    let names: Vec<&str> = view.columns.iter().map(|c| c.name.as_str()).collect();
    let (title, excerpt, mut index) = grid_heading(&view.title, &names);
    for cell in view
        .rows
        .iter()
        .filter(|r| !guarded(&r.note))
        .flat_map(|r| r.cells.values())
    {
        index.add(&cell.text);
        index.add(&cell.quote);
    }
    (title, excerpt, index.finish())
}

impl Workspace {
    /// Whether article note `note` counts as guarded for a matrix's search
    /// text: marked, in a marked folder, gone from this device (whether it
    /// was cannot be read any more) or not readable at all, since in doubt
    /// the cells stay out.
    pub(crate) fn article_guarded(&self, note: &str) -> bool {
        self.note_guarded_or_gone(note).unwrap_or(true)
    }

    /// Remakes the search text of every matrix whose stored one no longer
    /// fits the marks (phase 20, 8b2b3). A matrix leaves out the cells of
    /// a guarded article ([`matrix_summary`]), so a mark set or taken off,
    /// a note moved into or out of a marked folder, an article erased, or
    /// any of these arriving from another device changes what the matrices
    /// may be found by. Called after each of those; a matrix whose text
    /// already fits is left alone. The change that called it is kept
    /// either way; a matrix that cannot be remade now leaves the search
    /// whole (its words, passages and vectors), so its old text is never
    /// found meanwhile, and stays owed, remade at its next save or when
    /// the vault next opens.
    pub(crate) fn matrices_follow_guards(&mut self) {
        let Ok(ids) = self.store.note_ids_of_kind(NoteKind::Matrix) else {
            return;
        };
        for id in ids {
            // One held out of the search is remade even when its stored
            // text fits again (the mark taken off): only a remade summary
            // lets it back in.
            if !self.search_withheld.contains(&id) && matches!(self.matrix_text_fits(&id), Ok(true))
            {
                continue;
            }
            let made = self.summarize(&id, false);
            if made.is_err() {
                // A failed load must not be cached as if it were the note.
                self.docs.remove(&id);
                // Its old text may hold a guarded article's cells: out of
                // the search until it is remade, like a binder taken off
                // the shelf until its index is redone. Held out in memory
                // first, so a failed removal from the store still leaves
                // it unfound; the removal keeps it out after a restart
                // too, and is tried again then if it failed.
                self.search_withheld.insert(id.clone());
                let _ = self.unindex_matrix(&id);
                self.forget_vectors(&id);
            }
            self.mark_owed(&id, made.is_err());
        }
    }

    /// Takes matrix `id`'s text, passages and vectors out of the store's
    /// search.
    fn unindex_matrix(&mut self, id: &str) -> Result<()> {
        #[cfg(test)]
        if std::mem::take(&mut self.fail_unindex) {
            return Err(CoreError::Invalid("test: unindex".into()));
        }
        Ok(self.store.unindex(id)?)
    }

    /// Whether matrix `id`'s stored search text is the one its cells and
    /// the marks give now.
    fn matrix_text_fits(&mut self, id: &str) -> Result<bool> {
        self.doc(id)?;
        let Some(doc) = self.docs.get(id) else {
            return Ok(false);
        };
        let parts = self.index_parts(NoteKind::Matrix, doc);
        let hash = qn_semantic::chunk::text_hash(&parts.title, &parts.body);
        Ok(self.store.has_text_hash(id, &hash)?)
    }
}

impl KeyedNote for Model {
    type Op = MatrixOp;
    const KIND: NoteKind = NoteKind::Matrix;
    const NAME: &'static str = "matrix";
    const MAX_OPS: usize = MAX_MATRIX_OPS;

    fn from_elements(elements: &[(String, String)]) -> Self {
        Model::read(elements)
    }

    fn check(&mut self, op: &MatrixOp, edits: &mut Edits) -> Result<()> {
        self.apply(op, edits)
    }
}

/// A matrix written as a file: the matrix's title (empty when it has none)
/// for naming the file, the file's bytes, and how many rows of guarded
/// articles were left out of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatrixExport {
    pub title: String,
    pub bytes: Vec<u8>,
    pub left_out: usize,
}

/// The file formats a matrix exports to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatrixFormat {
    Csv,
    Xlsx,
}

impl MatrixFormat {
    /// The file name's ending, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
        }
    }
}

/// The headings an export writes, in the person's language: the window
/// sends them. A variable's own columns are its name, then its name with
/// `page` and with `quote` after it. `none` is what a cell found not to be
/// in the article says, so the file tells it apart from a cell not filled.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MatrixLabels {
    pub article: String,
    pub key: String,
    pub year: String,
    pub doi: String,
    pub page: String,
    pub quote: String,
    pub none: String,
}

/// The matrix as a grid: a heading row, then one row per article with its
/// title, key, year and DOI, and for each variable its text, page and
/// excerpt. A cell not filled is blank; one found not to be in the article
/// says so (`labels.none`).
fn grid(view: &MatrixView, labels: &MatrixLabels) -> Vec<Vec<Cell>> {
    let mut head: Vec<Cell> = [&labels.article, &labels.key, &labels.year, &labels.doi]
        .into_iter()
        .map(|l| Cell::Text(l.clone()))
        .collect();
    for c in &view.columns {
        let name = c.name.trim();
        head.push(Cell::Text(name.to_owned()));
        head.push(Cell::Text(format!("{name} ({})", labels.page)));
        head.push(Cell::Text(format!("{name} ({})", labels.quote)));
    }
    let mut out = vec![head];
    for row in &view.rows {
        let mut line = row.article.cells().to_vec();
        for c in &view.columns {
            let cell = row.cells.get(&c.id);
            let text = match cell {
                Some(x) if x.text.is_empty() => labels.none.clone(),
                Some(x) => x.text.clone(),
                None => String::new(),
            };
            line.push(Cell::Text(text));
            line.push(
                cell.and_then(|x| x.page)
                    .map_or(Cell::Empty, |p| Cell::Number(i64::from(p))),
            );
            line.push(Cell::Text(
                cell.map(|x| x.quote.clone()).unwrap_or_default(),
            ));
        }
        out.push(line);
    }
    out
}

impl Workspace {
    /// How a row names its article: the record's title, key, year and DOI,
    /// or the note's title when it has no record. A note in the trash or
    /// gone from this device is named "missing". With `hold`, a guarded
    /// article is named by its note's title alone and marked held, its
    /// record not even read. A note gone from this device counts as
    /// guarded, as in [`Workspace::note_guarded_or_gone`]: whether it was
    /// can no longer be read, and the cells about it may quote it.
    pub(crate) fn matrix_article(&mut self, note: &str, hold: bool) -> MatrixArticle {
        let Ok(row) = self.store.note(note) else {
            return MatrixArticle {
                missing: true,
                guarded: true,
                held: hold,
                ..MatrixArticle::default()
            };
        };
        if hold && row.guarded {
            return MatrixArticle {
                title: row.title,
                missing: row.trashed_at.is_some(),
                guarded: true,
                held: true,
                ..MatrixArticle::default()
            };
        }
        let reference = self.reference(note).ok().flatten();
        let title = reference
            .as_ref()
            .map(|r| r.title.trim().to_owned())
            .filter(|t| !t.is_empty())
            .unwrap_or(row.title);
        MatrixArticle {
            title,
            key: reference
                .as_ref()
                .and_then(|r| r.usable_key().map(str::to_owned))
                .unwrap_or_default(),
            year: reference.as_ref().and_then(|r| r.issued.map(|d| d.year)),
            doi: reference.map(|r| r.doi).unwrap_or_default(),
            missing: row.trashed_at.is_some(),
            guarded: row.guarded,
            held: false,
        }
    }

    /// A matrix note as the editor shows it: variables and rows in order,
    /// each row with its article named, each cell the person's entry over
    /// the reading.
    pub fn matrix_read(&mut self, id: &str) -> Result<MatrixView> {
        self.matrix_read_held(id, false)
    }

    /// [`Workspace::matrix_read`], with each guarded article's row held
    /// back when `hold` (the drawer is closed, phase 20, 8b2b): the row
    /// stays, named by its note's title, so the person sees the matrix has
    /// it, but its record and its cells (the readings quote the article's
    /// PDF) stay in the vault, like a page of a binder turned face down.
    pub fn matrix_read_held(&mut self, id: &str, hold: bool) -> Result<MatrixView> {
        let model = self.read_keyed::<Model>(id)?;
        let mut view = model.view(|note| self.matrix_article(note, hold));
        for row in view.rows.iter_mut().filter(|r| r.article.held) {
            row.cells.clear();
        }
        Ok(view)
    }

    /// Checks `ops` in order against the matrix and saves them all as one
    /// change, or none of them. A row may only be added for a note of the
    /// library: a text note, not in the trash, with a reference record.
    pub fn matrix_apply(&mut self, id: &str, ops: &[MatrixOp]) -> Result<NoteSummary> {
        self.check_new_rows(ops)?;
        self.apply_keyed::<Model>(id, ops)
    }

    /// Saves `ops` like [`Workspace::matrix_apply`], but counts them done
    /// once stored: a title or search text that could not be remade stays
    /// owed (the next save of the matrix, or the vault's next open,
    /// remakes it).
    /// An error always means nothing was stored. For the model's readings,
    /// whose job ends with the write: telling a stored fill from a refused
    /// one must not hang on reading the matrix back, where a reading synced
    /// from another device in the meantime would look the same.
    pub fn matrix_apply_kept(&mut self, id: &str, ops: &[MatrixOp]) -> Result<()> {
        self.check_new_rows(ops)?;
        self.apply_keyed_kept::<Model>(id, ops).map(drop)
    }

    /// Refuses `ops` when one adds a row for a note that is not an article
    /// of the library: a text note, not in the trash, with a reference.
    fn check_new_rows(&mut self, ops: &[MatrixOp]) -> Result<()> {
        for op in ops {
            if let MatrixOp::AddRow { note, .. } = op {
                let article = self
                    .store
                    .note(note)
                    .ok()
                    .filter(|n| n.kind == NoteKind::Doc && n.trashed_at.is_none());
                if article.is_none() || self.reference(note)?.is_none() {
                    return Err(bad("not an article of the library"));
                }
            }
        }
        Ok(())
    }

    /// The matrix as a file in `format`, with the headings in `labels`.
    /// The rows of guarded articles go in only with `guarded`, which the
    /// person says yes to (phase 20, 8b2b): without it they are left out,
    /// and the count left out comes back so the window can say so.
    pub fn matrix_export(
        &mut self,
        id: &str,
        format: MatrixFormat,
        labels: &MatrixLabels,
        guarded: bool,
    ) -> Result<MatrixExport> {
        let mut view = self.matrix_read(id)?;
        let before = view.rows.len();
        if !guarded {
            view.rows.retain(|r| !r.article.guarded);
        }
        let left_out = before - view.rows.len();
        let rows = grid(&view, labels);
        let bytes = match format {
            MatrixFormat::Csv => csv(&rows).into_bytes(),
            MatrixFormat::Xlsx => xlsx(&view.title, &rows),
        };
        Ok(MatrixExport {
            title: view.title,
            bytes,
            left_out,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyed::{built, elements, stored};

    fn col(id: &str, name: &str, after: Option<&str>) -> MatrixOp {
        MatrixOp::AddColumn {
            id: id.into(),
            name: name.into(),
            ask: String::new(),
            after: after.map(Into::into),
        }
    }

    fn row(id: &str, note: &str, after: Option<&str>) -> MatrixOp {
        MatrixOp::AddRow {
            id: id.into(),
            note: note.into(),
            after: after.map(Into::into),
        }
    }

    fn set(row: &str, col: &str, text: &str, page: Option<u32>, quote: &str) -> MatrixOp {
        MatrixOp::SetCell {
            row: row.into(),
            col: col.into(),
            text: text.into(),
            page,
            quote: quote.into(),
        }
    }

    fn view_of(edits: &Edits) -> MatrixView {
        Model::read(&stored(edits)).view(|n| MatrixArticle {
            title: format!("article {n}"),
            ..MatrixArticle::default()
        })
    }

    /// A vault holding one article and a matrix titled "Revisão" with one
    /// variable ("pop") and a row ("a") for that article.
    fn vault_with_a_matrix() -> (tempfile::TempDir, Workspace, String) {
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::create(
            d.path(),
            "senha-de-teste-longa",
            crate::KdfParams::insecure_fast(),
        )
        .unwrap()
        .0;
        let bib = "@article{lima2023,\n  title = {Caminhada e glicemia},\n  \
                   author = {Lima, Clara},\n  year = {2023}\n}";
        let article = w.import_references(None, bib).unwrap().added[0].id.clone();
        let id = w.create_note(None, NoteKind::Matrix).unwrap().id;
        w.matrix_apply(
            &id,
            &[
                MatrixOp::SetTitle {
                    title: "Revisão".into(),
                },
                col("pop", "Sample", None),
                row("a", &article, None),
            ],
        )
        .unwrap();
        (d, w, id)
    }

    /// The model's reading of the sample size in row "a".
    fn sample_reading() -> MatrixOp {
        reading("a", "pop", "84 adultos", 2, "foram incluídos 84 adultos")
    }

    /// The model's readings are stored, but the matrix can't remake its
    /// title just then: the fill counts as written, the title stays owed,
    /// and the vault's next open remakes it, with no save of the matrix
    /// in between (a full row is never filled again).
    #[test]
    fn kept_readings_count_as_written_when_the_title_is_late() {
        let (d, mut w, id) = vault_with_a_matrix();
        w.fail_summarize_of = Some(id.clone());
        w.matrix_apply_kept(&id, &[sample_reading()]).unwrap();
        assert_eq!(w.fail_summarize_of, None, "the matrix was saved");
        assert!(w.summaries_owed.contains(&id));
        let cell = &w.matrix_read(&id).unwrap().rows[0].cells["pop"];
        assert!(cell.has_reading && !cell.by_person);
        // A refused fill is an error and stores nothing.
        let gone = MatrixOp::Reading {
            row: "nao-existe".into(),
            col: "pop".into(),
            text: "x".into(),
            page: 1,
            quote: "x".into(),
        };
        assert!(w.matrix_apply_kept(&id, &[gone]).is_err());
        assert!(w.summaries_owed.contains(&id));
        // The owed mark outlives the vault being closed; the next open
        // remakes the title and settles it.
        let found = |w: &Workspace| w.search("adultos").unwrap().iter().any(|h| h.note.id == id);
        assert!(!found(&w), "the answer is not searchable yet");
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(w.summaries_owed.is_empty());
        assert!(found(&w), "the reopened vault remade the search text");
    }

    /// The owed mark is written with the readings, in one transaction:
    /// when the mark can't be written, the readings aren't either (an
    /// error, nothing kept), and a later failure to clear the mark only
    /// makes the next open remake a title once more. So a kept fill never
    /// leaves a stale title known only to memory.
    #[test]
    fn kept_readings_and_their_owed_mark_land_together() {
        let (d, mut w, id) = vault_with_a_matrix();
        // An empty cell has no entry at all.
        let has_reading = |w: &mut Workspace| {
            w.matrix_read(&id).unwrap().rows[0]
                .cells
                .get("pop")
                .is_some_and(|c| c.has_reading)
        };
        // The mark can't be written: the readings aren't kept either.
        w.fail_owed_writes = true;
        assert!(w.matrix_apply_kept(&id, &[sample_reading()]).is_err());
        assert!(!has_reading(&mut w), "nothing was kept");
        assert!(!w.summaries_owed.contains(&id));
        // Kept with its mark; the title is late.
        w.fail_owed_writes = false;
        w.fail_summarize_of = Some(id.clone());
        w.matrix_apply_kept(&id, &[sample_reading()]).unwrap();
        assert!(has_reading(&mut w));
        assert!(w.summaries_owed.contains(&id));
        // The title is made by a later save, but clearing the mark in the
        // store fails: memory says settled, the store still lists it.
        w.fail_owed_writes = true;
        w.matrix_apply(
            &id,
            &[MatrixOp::SetTitle {
                title: "Revisão final".into(),
            }],
        )
        .unwrap();
        assert!(w.summaries_owed.is_empty());
        drop(w);
        // The next open remakes it once more and clears the list.
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(w.summaries_owed.is_empty());
        assert!(w.search("adultos").unwrap().iter().any(|h| h.note.id == id));
        let stored = w
            .store
            .meta(Workspace::OWED_KEY)
            .unwrap()
            .unwrap_or_default();
        assert!(stored.is_empty(), "the stored list was cleared");
    }

    #[test]
    fn variables_and_articles_keep_their_order() {
        let (_, edits) = built::<Model>(&[
            col("pop", "Sample", None),
            col("out", "Outcome", Some("pop")),
            col("int", "Intervention", Some("pop")),
            row("a", "note-a", None),
            row("b", "note-b", Some("a")),
            MatrixOp::MoveRow {
                id: "b".into(),
                after: None,
            },
            MatrixOp::MoveColumn {
                id: "out".into(),
                after: None,
            },
        ])
        .unwrap();
        let v = view_of(&edits);
        let cols: Vec<&str> = v.columns.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(cols, ["Outcome", "Sample", "Intervention"]);
        let rows: Vec<&str> = v.rows.iter().map(|r| r.note.as_str()).collect();
        assert_eq!(rows, ["note-b", "note-a"]);
        assert_eq!(v.rows[0].article.title, "article note-b");
    }

    #[test]
    fn a_cell_keeps_its_page_and_words() {
        let (_, edits) = built::<Model>(&[
            col("pop", "Sample", None),
            row("a", "note-a", None),
            set(
                "a",
                "pop",
                "  120 adults\n\n with  asthma ",
                Some(3),
                "120 adults",
            ),
        ])
        .unwrap();
        let cell = &view_of(&edits).rows[0].cells["pop"];
        assert_eq!(cell.text, "120 adults\nwith asthma");
        assert_eq!((cell.page, cell.quote.as_str()), (Some(3), "120 adults"));
        assert!(cell.by_person && !cell.has_reading);
    }

    #[test]
    fn cells_that_cannot_point_anywhere_are_refused() {
        let start = [col("pop", "Sample", None), row("a", "note-a", None)];
        let refused = |op: MatrixOp| {
            let mut ops = start.to_vec();
            ops.push(op);
            built::<Model>(&ops).is_err()
        };
        assert!(refused(set("a", "pop", "x", None, "words")));
        assert!(refused(set("a", "pop", "", Some(2), "")));
        assert!(refused(set("a", "pop", "x", Some(0), "")));
        assert!(refused(set("a", "pop", "x", Some(MAX_PAGE + 1), "")));
        assert!(refused(set(
            "a",
            "pop",
            &"x".repeat(MAX_MATRIX_CELL + 1),
            None,
            ""
        )));
        assert!(refused(set("a", "nope", "x", None, "")));
        assert!(refused(set("zz", "pop", "x", None, "")));
        assert!(refused(row("b", "note-a", None)));
        assert!(refused(row("b", "../x", None)));
        assert!(refused(row("a", "note-b", None)));
        assert!(refused(col("pop", "Again", None)));
        assert!(refused(MatrixOp::SetTitle {
            title: "two\nlines".into()
        }));
        // A page alone is fine: the person says where, without copying.
        assert!(!refused(set("a", "pop", "x", Some(2), "")));
        // So is "not found".
        assert!(!refused(set("a", "pop", "", None, "")));
    }

    #[test]
    fn the_persons_entry_shows_over_the_reading_and_can_be_dropped() {
        let (_, mut edits) = built::<Model>(&[
            col("pop", "Sample", None),
            col("out", "Outcome", Some("pop")),
            row("a", "note-a", None),
        ])
        .unwrap();
        let reading = r#"{"text":"120 adults","page":3,"quote":"we enrolled 120 adults"}"#;
        edits.insert("v:a:pop".into(), Some(reading.into()));
        edits.insert("v:a:out".into(), Some(reading.into()));
        let mut m = Model::read(&stored(&edits));
        let cells = m.view(|_| MatrixArticle::default()).rows[0].cells.clone();
        assert!(!cells["pop"].by_person && cells["pop"].has_reading);
        let mut more = Edits::new();
        m.apply(&set("a", "pop", "118 adults", None, ""), &mut more)
            .unwrap();
        m.apply(&set("a", "out", "", None, ""), &mut more).unwrap();
        let cells = m.view(|_| MatrixArticle::default()).rows[0].cells.clone();
        // The correction keeps where the reading found it.
        assert_eq!(cells["pop"].text, "118 adults");
        assert_eq!(cells["pop"].page, Some(3));
        assert!(cells["pop"].by_person && cells["pop"].has_reading);
        // "Not found" points nowhere.
        assert_eq!(cells["out"].text, "");
        assert_eq!(cells["out"].page, None);
        m.apply(
            &MatrixOp::ResetCell {
                row: "a".into(),
                col: "pop".into(),
            },
            &mut more,
        )
        .unwrap();
        assert_eq!(more.get("m:a:pop"), Some(&None));
        let cells = m.view(|_| MatrixArticle::default()).rows[0].cells.clone();
        assert_eq!(cells["pop"].text, "120 adults");
        assert!(!cells["pop"].by_person);
    }

    #[test]
    fn an_article_added_on_two_devices_shows_once_with_both_answers() {
        let base = [
            col("pop", "Sample", None),
            col("out", "Outcome", Some("pop")),
        ];
        let apart = |rest: &[MatrixOp]| {
            let ops: Vec<MatrixOp> = base.iter().cloned().chain(rest.iter().cloned()).collect();
            built::<Model>(&ops).unwrap().1
        };
        // Each device adds the same article, with its own row, and fills
        // a different cell; then the saves meet.
        let mut met = apart(&[
            row("a", "note-x", None),
            set("a", "pop", "40 adults", Some(2), ""),
        ]);
        met.extend(apart(&[
            row("b", "note-x", None),
            set("b", "out", "lower HbA1c", None, ""),
            set("b", "pop", "41 adults", None, ""),
        ]));
        let mut m = Model::read(&stored(&met));
        let v = m.view(|_| MatrixArticle::default());
        assert_eq!(v.rows.len(), 1);
        assert_eq!(v.rows[0].id, "a");
        // The first row's answer wins where both answered.
        assert_eq!(v.rows[0].cells["pop"].text, "40 adults");
        assert_eq!(v.rows[0].cells["out"].text, "lower HbA1c");
        // An answer saved on the hidden twin lands on the shown row and
        // leaves the twin, so it is the one shown.
        let mut more = Edits::new();
        m.apply(&set("b", "pop", "42 adults", None, ""), &mut more)
            .unwrap();
        assert!(more.get("m:a:pop").is_some_and(Option::is_some));
        assert_eq!(more.get("m:b:pop"), Some(&None));
        let v = m.view(|_| MatrixArticle::default());
        assert_eq!(v.rows[0].cells["pop"].text, "42 adults");
        // Going back on a cell clears it on every twin.
        let reset = MatrixOp::ResetCell {
            row: "a".into(),
            col: "out".into(),
        };
        m.apply(&reset, &mut more).unwrap();
        assert_eq!(more.get("m:b:out"), Some(&None));
        let v = m.view(|_| MatrixArticle::default());
        assert!(!v.rows[0].cells.contains_key("out"));
        // Removing the article takes both rows, so neither comes back.
        m.apply(&MatrixOp::RemoveRow { id: "a".into() }, &mut more)
            .unwrap();
        assert_eq!(more.get("r:b:gone"), Some(&Some("true".into())));
        assert_eq!(more.get("m:b:pop"), Some(&None));
        assert!(m.view(|_| MatrixArticle::default()).rows.is_empty());
    }

    #[test]
    fn removing_a_variable_or_row_takes_its_cells_for_good() {
        let (mut m, mut edits) = built::<Model>(&[
            col("pop", "Sample", None),
            row("a", "note-a", None),
            set("a", "pop", "x", Some(1), "x is here"),
        ])
        .unwrap();
        m.apply(&MatrixOp::RemoveColumn { id: "pop".into() }, &mut edits)
            .unwrap();
        assert_eq!(edits.get("m:a:pop"), Some(&None));
        assert_eq!(edits.get("c:pop:gone"), Some(&Some("true".into())));
        // A late cell written elsewhere for the removed variable stays out.
        edits.insert("m:a:pop".into(), Some(r#"{"text":"late"}"#.into()));
        edits.insert("c:pop:rank".into(), Some(json_str("m")));
        let v = view_of(&edits);
        assert!(v.columns.is_empty() && v.rows[0].cells.is_empty());
        assert!(m.apply(&col("pop", "Again", None), &mut edits).is_err());
        m.apply(&MatrixOp::RemoveRow { id: "a".into() }, &mut edits)
            .unwrap();
        assert!(view_of(&edits).rows.is_empty());
        // The article can come back, in a new row.
        m.apply(&row("b", "note-a", None), &mut edits).unwrap();
        assert_eq!(view_of(&edits).rows.len(), 1);
    }

    /// The articles a matrix quotes are its rows' notes; a cell kept for a
    /// row that is not there (or has no article) makes them unknown.
    #[test]
    fn a_cell_with_no_row_leaves_the_articles_unknown() {
        let rows = [
            ("r:a:rank", r#""m""#),
            ("r:a:note", r#""note-a""#),
            ("m:a:pop", r#"{"text":"x"}"#),
        ];
        assert_eq!(
            matrix_articles(&elements(&rows)),
            Some(vec!["note-a".to_owned()])
        );
        for orphan in [
            ("m:b:pop", r#"{"text":"84 adultos"}"#),
            ("v:b:pop", r#"{"text":"84"}"#),
        ] {
            let mut with = rows.to_vec();
            with.push(orphan);
            assert_eq!(matrix_articles(&elements(&with)), None, "{orphan:?}");
        }
    }

    #[test]
    fn a_damaged_matrix_still_opens() {
        let v = Model::read(&elements(&[
            ("title", r#""Review""#),
            ("c:pop:name", r#""Sample""#),
            ("c:pop:rank", r#""m""#),
            ("c:BAD:rank", r#""m""#),
            ("r:a:rank", r#""m""#),
            ("r:a:note", r#""note-a""#),
            // A row with no article is left out.
            ("r:b:rank", r#""n""#),
            ("r:c:rank", r#""o""#),
            ("r:c:note", r#""../etc""#),
            ("v:a:pop", "not json"),
            ("m:a:pop", r#"{"text":"x","page":99999,"quote":"q"}"#),
        ]))
        .view(|_| MatrixArticle::default());
        assert_eq!(v.title, "Review");
        assert_eq!(v.columns.len(), 1);
        assert_eq!(v.rows.len(), 1);
        // A page out of range points nowhere, and its words go with it.
        let cell = &v.rows[0].cells["pop"];
        assert_eq!((cell.page, cell.quote.as_str()), (None, ""));
    }

    #[test]
    fn the_grid_has_a_page_and_an_excerpt_column_per_variable() {
        let (_, edits) = built::<Model>(&[
            col("pop", "Sample", None),
            row("a", "note-a", None),
            row("b", "note-b", Some("a")),
            set("a", "pop", "120", Some(3), "120 adults"),
            set("b", "pop", "", None, ""),
        ])
        .unwrap();
        let labels = MatrixLabels {
            article: "Article".into(),
            key: "Key".into(),
            year: "Year".into(),
            doi: "DOI".into(),
            page: "page".into(),
            quote: "excerpt".into(),
            none: "Not stated".into(),
        };
        let g = grid(&view_of(&edits), &labels);
        assert_eq!(g.len(), 3);
        assert_eq!(
            g[0][4..],
            [
                Cell::Text("Sample".into()),
                Cell::Text("Sample (page)".into()),
                Cell::Text("Sample (excerpt)".into()),
            ]
        );
        assert_eq!(
            g[1][4..],
            [
                Cell::Text("120".into()),
                Cell::Number(3),
                Cell::Text("120 adults".into()),
            ]
        );
        // Found not to be in the article: said so, with no page.
        assert_eq!(g[2][4], Cell::Text("Not stated".into()));
        assert_eq!(g[2][5], Cell::Empty);
    }

    /// A checked reading for `row`'s cell in `col`, as the app writes it.
    fn reading(row: &str, col: &str, text: &str, page: u32, quote: &str) -> MatrixOp {
        MatrixOp::Reading {
            row: row.into(),
            col: col.into(),
            text: text.into(),
            page,
            quote: quote.into(),
        }
    }

    #[test]
    fn a_reading_fills_the_cell_under_the_persons_entry() {
        let start = [
            col("pop", "Sample", None),
            col("out", "Outcome", Some("pop")),
            row("a", "note-a", None),
        ];
        let mut ops = start.to_vec();
        ops.push(set("a", "out", "", None, ""));
        ops.push(reading(
            "a",
            "pop",
            "240 adults",
            1,
            "We enrolled 240 adults",
        ));
        ops.push(reading("a", "out", "31.5% died", 2, "Mortality was 31.5%"));
        let (_, edits) = built::<Model>(&ops).unwrap();
        let cells = &view_of(&edits).rows[0].cells;
        let pop = &cells["pop"];
        assert_eq!((pop.text.as_str(), pop.page), ("240 adults", Some(1)));
        assert!(!pop.by_person && pop.has_reading);
        // The person's "not found" stays over the reading, which waits under it.
        assert!(cells["out"].by_person && cells["out"].text.is_empty());
        assert!(cells["out"].has_reading);
        assert!(edits.contains_key("v:a:out") && edits.contains_key("m:a:out"));

        let refused = |op: MatrixOp| {
            let mut ops = start.to_vec();
            ops.push(op);
            built::<Model>(&ops).is_err()
        };
        assert!(refused(reading("a", "pop", "", 1, "words")));
        assert!(refused(reading("a", "pop", "x", 1, " ")));
        assert!(refused(reading("a", "pop", "x", 0, "words")));
        assert!(refused(reading("a", "pop", "x", MAX_PAGE + 1, "words")));
        assert!(refused(reading("a", "nope", "x", 1, "words")));
        assert!(refused(reading("zz", "pop", "x", 1, "words")));
    }

    #[test]
    fn a_window_cannot_send_a_reading() {
        let sent =
            r#"{"op":"reading","row":"a","col":"pop","text":"made up","page":1,"quote":"made up"}"#;
        assert!(serde_json::from_str::<MatrixOp>(sent).is_err());
        let cell = r#"{"op":"setCell","row":"a","col":"pop","text":"mine"}"#;
        assert!(serde_json::from_str::<MatrixOp>(cell).is_ok());
    }

    /// Whether matrix `id` is found by "incluídos", a word only the
    /// reading's excerpt in row "a" holds.
    fn found_by_its_cell(w: &Workspace, id: &str) -> bool {
        w.search("incluídos")
            .unwrap()
            .iter()
            .any(|h| h.note.id == id)
    }

    /// A mark that reached the store without the matrices being remade
    /// (a vault an older version indexed, or a crash in between) is caught
    /// when the vault next opens (phase 20, 8b2b3).
    #[test]
    fn the_next_open_takes_a_guarded_articles_cells_out_of_the_search() {
        let (d, mut w, id) = vault_with_a_matrix();
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        assert!(found_by_its_cell(&w, &id));
        let article = w.matrix_read(&id).unwrap().rows[0].note.clone();
        let mut row = w.store.note(&article).unwrap();
        row.sensitive = true;
        w.store.put_note(&row).unwrap();
        assert!(found_by_its_cell(&w, &id), "nothing remade the matrix yet");
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(!found_by_its_cell(&w, &id));
    }

    /// A mark that came from another device, in the manifest, takes the
    /// cells out as one made here does; its removal brings them back.
    #[test]
    fn a_mark_from_another_device_takes_the_cells_out_of_the_search() {
        let (_d, mut w, id) = vault_with_a_matrix();
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        let article = w.matrix_read(&id).unwrap().rows[0].note.clone();
        let mark = |w: &mut Workspace, on: bool| {
            let mut n = w.manifest_note(&article).unwrap();
            n.sensitive = on;
            w.write_manifest(|_, m| m.put_note(&n)).unwrap();
            w.project_manifest().unwrap();
        };
        mark(&mut w, true);
        assert!(w.note_guarded(&article).unwrap());
        assert!(!found_by_its_cell(&w, &id));
        mark(&mut w, false);
        assert!(found_by_its_cell(&w, &id));
    }

    /// A matrix that cannot be remade when its article is marked leaves
    /// the search until it is: its old text holds the article's cells.
    #[test]
    fn a_matrix_not_remade_after_a_mark_leaves_the_search_until_it_is() {
        let (d, mut w, id) = vault_with_a_matrix();
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        let article = w.matrix_read(&id).unwrap().rows[0].note.clone();
        w.fail_summarize_of = Some(id.clone());
        w.set_note_sensitive(&article, true).unwrap();
        assert_eq!(w.fail_summarize_of, None, "the matrix was tried");
        assert!(w.summaries_owed.contains(&id));
        assert!(!found_by_its_cell(&w, &id));
        let by_title = |w: &Workspace| w.search("Revisão").unwrap().iter().any(|h| h.note.id == id);
        assert!(!by_title(&w), "the old text stayed in the search");
        // Remade at the next open: found again by what it may show.
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(by_title(&w));
        assert!(!found_by_its_cell(&w, &id));
    }

    /// The same when taking its old text out of the store fails too: held
    /// out of every search and question until it is remade.
    #[test]
    fn a_matrix_whose_old_text_stays_in_the_store_is_still_not_found() {
        let (d, mut w, id) = vault_with_a_matrix();
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        let article = w.matrix_read(&id).unwrap().rows[0].note.clone();
        let asked = |w: &mut Workspace| {
            w.ask_passages("incluídos", None, crate::Guarded::Searched)
                .unwrap()
                .iter()
                .any(|p| p.note_id == id)
        };
        // By meaning too: its passages are read into vectors, not loaded
        // into memory yet, so only the store holds them. A text note with
        // the same words has it among its link suggestions.
        let model = qn_semantic::HashEmbedder::ID;
        let embedder = qn_semantic::HashEmbedder::default();
        let twin = twin_of(&mut w);
        index_all(&mut w);
        let query = qn_semantic::Embedder::embed_query(&embedder, "incluídos").unwrap();
        let by_meaning = |w: &mut Workspace| {
            let qv = crate::QueryVector {
                model,
                vector: &query,
                window: qn_semantic::Embedder::score_window(&embedder),
                images: None,
            };
            let passages = w
                .ask_passages("incluídos", Some(qv), crate::Guarded::Searched)
                .unwrap();
            let hits = w
                .search_hybrid("incluídos", Some(qv), crate::Guarded::Searched)
                .unwrap();
            passages.iter().any(|p| p.note_id == id) || hits.iter().any(|h| h.note.id == id)
        };
        let suggested = |w: &mut Workspace| suggested_beside(w, &twin, &id);
        assert!(found_by_its_cell(&w, &id));
        assert!(asked(&mut w));
        assert!(by_meaning(&mut w));
        assert!(suggested(&mut w));
        w.vectors = None;
        w.fail_summarize_of = Some(id.clone());
        w.fail_unindex = true;
        w.set_note_sensitive(&article, true).unwrap();
        assert!(!w.fail_unindex, "taking the text out was tried");
        let in_store = w.store.search("incluídos", 50).unwrap();
        assert!(
            in_store.iter().any(|(n, _)| *n == id),
            "the old text is still in the store"
        );
        assert!(!found_by_its_cell(&w, &id));
        assert!(!asked(&mut w));
        assert!(!by_meaning(&mut w));
        assert!(!suggested(&mut w));
        let by_title = |w: &Workspace| w.search("Revisão").unwrap().iter().any(|h| h.note.id == id);
        assert!(!by_title(&w), "found by its title beside its old text");
        // Remade at its next save: found again by what it may show.
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        assert!(w.search_withheld.is_empty());
        assert!(by_title(&w));
        assert!(!found_by_its_cell(&w, &id));
        assert!(!asked(&mut w));
        // And at the next open, when it could not be remade before.
        w.fail_summarize_of = Some(id.clone());
        w.fail_unindex = true;
        w.set_note_sensitive(&article, false).unwrap();
        assert!(!w.fail_unindex, "taking the text out was tried");
        drop(w);
        let w = Workspace::unlock(d.path(), "senha-de-teste-longa").unwrap();
        assert!(by_title(&w));
        assert!(
            found_by_its_cell(&w, &id),
            "an article no longer marked shows again"
        );
        assert!(w.search_withheld.is_empty());
    }

    /// A text note with the matrix's words, which has the matrix among
    /// its link suggestions once both are read by meaning.
    fn twin_of(w: &mut Workspace) -> String {
        let twin = w.create_note(None, NoteKind::Doc).unwrap().id;
        w.set_note_text(&twin, "Revisão\nforam incluídos 84 adultos")
            .unwrap();
        twin
    }

    /// The vectors of `job` made by the hashing stand-in.
    fn vectors_for(job: &crate::SemanticJob) -> Vec<Vec<f32>> {
        let embedder = qn_semantic::HashEmbedder::default();
        qn_semantic::Embedder::embed_passages(&embedder, &job.chunks).unwrap()
    }

    /// Reads every note waiting to be read by meaning, with the stand-in.
    fn index_all(w: &mut Workspace) {
        let model = qn_semantic::HashEmbedder::ID;
        for job in w.semantic_jobs(model, 8).unwrap() {
            w.semantic_save(model, &job, vectors_for(&job)).unwrap();
        }
    }

    /// Whether matrix `id` is among `twin`'s link suggestions.
    fn suggested_beside(w: &mut Workspace, twin: &str, id: &str) -> bool {
        let model = qn_semantic::HashEmbedder::ID;
        let floor = qn_semantic::Embedder::related_floor(&qn_semantic::HashEmbedder::default());
        let related = w.related_notes(twin, model, floor).unwrap();
        related.notes.iter().any(|r| r.note.id == id)
    }

    /// A matrix held out of the search comes back when its mark is taken
    /// off, though its stored text fits again (nothing to remake by the
    /// text alone), with its vectors read again; vectors of its old text
    /// that arrive while it is held out are thrown away.
    #[test]
    fn a_held_out_matrix_comes_back_whole_and_takes_no_late_vectors() {
        let (_d, mut w, id) = vault_with_a_matrix();
        w.matrix_apply(&id, &[sample_reading()]).unwrap();
        let article = w.matrix_read(&id).unwrap().rows[0].note.clone();
        let twin = twin_of(&mut w);
        index_all(&mut w);
        assert!(
            suggested_beside(&mut w, &twin, &id),
            "the vectors are in memory"
        );
        let hold_out = |w: &mut Workspace, marked: bool| {
            w.fail_summarize_of = Some(id.clone());
            w.fail_unindex = true;
            w.set_note_sensitive(&article, marked).unwrap();
            assert!(w.search_withheld.contains(&id));
        };
        hold_out(&mut w, true);
        assert!(!suggested_beside(&mut w, &twin, &id));
        // Unmarked: its old text fits again, but it is remade to come back.
        w.set_note_sensitive(&article, false).unwrap();
        assert!(w.search_withheld.is_empty());
        assert!(w.search("Revisão").unwrap().iter().any(|h| h.note.id == id));
        assert!(found_by_its_cell(&w, &id));
        assert!(
            suggested_beside(&mut w, &twin, &id),
            "its vectors are read again"
        );

        // A new cell to read; the job is taken, then the matrix is held out
        // before its vectors arrive.
        w.matrix_apply(
            &id,
            &[
                col("out", "Outcome", Some("pop")),
                reading("a", "out", "glicemia", 3, "foram incluídos e medidos"),
            ],
        )
        .unwrap();
        let model = qn_semantic::HashEmbedder::ID;
        let jobs = w.semantic_jobs(model, 8).unwrap();
        let job = jobs
            .iter()
            .find(|j| j.note_id == id)
            .expect("the matrix waits to be read");
        hold_out(&mut w, true);
        assert!(
            w.semantic_jobs(model, 8)
                .unwrap()
                .iter()
                .all(|j| j.note_id != id),
            "not offered while held out"
        );
        assert!(!w.semantic_save(model, job, vectors_for(job)).unwrap());
        assert!(!suggested_beside(&mut w, &twin, &id));
        assert!(!w.store.semantic_current(&id, model).unwrap(), "nor stored");
    }
}
