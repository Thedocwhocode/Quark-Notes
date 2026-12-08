//! The table note (phase 11, deliverable 1): a note made of typed columns
//! and rows, kept in the vault and synced encrypted like any other note.
//!
//! A table lives in the note's element map (the one a board uses), one
//! value per field, so two devices that change different cells, or
//! different fields of the same column, keep both changes:
//!
//! - `title`: the table's title;
//! - `c:<col>:name`, `c:<col>:type`, `c:<col>:opts`, `c:<col>:rank`: a column;
//! - `r:<row>:rank`: a row;
//! - `v:<row>:<col>`: one cell's value;
//! - `c:<col>:gone`, `r:<row>:gone`: a column or row removed for good. The
//!   tombstone stays, so a cell written elsewhere at the same time cannot
//!   bring half of it back.
//!
//! Analogy: a spreadsheet kept as a box of index cards, one card per cell.
//! Two people filling in different cards never clash, and a column pulled
//! out of the box leaves a "removed" card behind, so a late card for it is
//! simply set aside.
//!
//! A column's type only changes how its cells are read: changing it keeps
//! every value, and a value that does not fit the new type reads as empty
//! until the type changes back (no data is ever converted on disk).
//! Columns and rows are ordered by fractional ranks
//! ([`qn_planner::rank`]), like the tasks.

use std::collections::{BTreeMap, HashMap, HashSet};

use qn_planner::{Date, rank};
use qn_store::NoteKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{CoreError, NoteSummary, Result, Workspace};

/// Most columns a table holds.
pub const MAX_TABLE_COLUMNS: usize = 50;
/// Most rows a table holds.
pub const MAX_TABLE_ROWS: usize = 10_000;
/// Longest title, in characters.
pub const MAX_TABLE_TITLE: usize = 200;
/// Longest column name or select option, in characters.
pub const MAX_COLUMN_NAME: usize = 80;
/// Longest text cell, in characters.
pub const MAX_CELL_TEXT: usize = 5_000;
/// Most options a select column offers.
pub const MAX_COLUMN_OPTIONS: usize = 50;
/// Most changes one save may carry (a large paste fits).
pub const MAX_TABLE_OPS: usize = 20_000;
/// Longest id of a column or row: lowercase letters and digits only, so an
/// id can never hold the `:` that separates the parts of a key.
const MAX_ID: usize = 24;
/// The most text of a table the search index takes, in bytes: enough for
/// any table read by a person, and a bound for one of 10 000 full rows.
const MAX_INDEX: usize = 512 * 1024;

/// What a column holds. An unknown type (written by a newer version)
/// reads as text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnType {
    Text,
    Number,
    Date,
    Select,
    Check,
}

impl ColumnType {
    /// The type as stored and as the app names it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Date => "date",
            Self::Select => "select",
            Self::Check => "check",
        }
    }

    /// Reads a stored type; anything unknown is text.
    fn parse(s: &str) -> Self {
        match s {
            "number" => Self::Number,
            "date" => Self::Date,
            "select" => Self::Select,
            "check" => Self::Check,
            _ => Self::Text,
        }
    }
}

/// One column as the editor shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableColumn {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ColumnType,
    /// The choices of a select column (kept, unused, for other types).
    pub options: Vec<String>,
}

/// One row: its cells that hold a value fitting their column, by column id.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableRow {
    pub id: String,
    pub cells: BTreeMap<String, Value>,
}

/// A whole table, columns and rows in their order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TableView {
    pub title: String,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<TableRow>,
}

/// One change to a table. `after` places a column or row after the one it
/// names; without it, the column or row goes first.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum TableOp {
    SetTitle {
        title: String,
    },
    AddColumn {
        id: String,
        name: String,
        #[serde(rename = "type")]
        kind: ColumnType,
        #[serde(default)]
        after: Option<String>,
    },
    /// Changes what is given of a column; the rest stays.
    SetColumn {
        id: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default, rename = "type")]
        kind: Option<ColumnType>,
        #[serde(default)]
        options: Option<Vec<String>>,
    },
    MoveColumn {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a column and all its cells, for good.
    RemoveColumn {
        id: String,
    },
    AddRow {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    MoveRow {
        id: String,
        #[serde(default)]
        after: Option<String>,
    },
    /// Removes a row and all its cells, for good.
    RemoveRow {
        id: String,
    },
    /// Sets one cell; `null`, an empty text and an unticked box clear it.
    SetCell {
        row: String,
        col: String,
        value: Value,
    },
}

/// A column as read from the element map.
#[derive(Clone, Debug)]
struct Column {
    name: String,
    kind: ColumnType,
    options: Vec<String>,
    rank: String,
}

/// The keys to write (with their JSON) or remove (`None`) in one save; the
/// last change to a key wins.
type Edits = BTreeMap<String, Option<String>>;

/// A table read from its element map, changed op by op while a save is
/// checked, so every op sees the ones before it.
#[derive(Debug, Default)]
struct Model {
    title: String,
    /// Live columns, by id.
    columns: HashMap<String, Column>,
    /// Live rows: id and rank.
    rows: HashMap<String, String>,
    /// Ids removed for good (tombstones), never reused.
    gone_cols: HashSet<String>,
    gone_rows: HashSet<String>,
    /// Every stored cell, live or not: `(row, col) -> value`.
    cells: HashMap<(String, String), Value>,
}

/// Whether `id` may name a column or row.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// Refuses an op with a short reason, the same way for every check.
fn bad(why: &str) -> CoreError {
    CoreError::Invalid(format!("table: {why}"))
}

/// Refuses a text longer than `max` characters.
fn check_len(s: &str, max: usize, what: &str) -> Result<()> {
    if s.chars().count() > max {
        return Err(bad(&format!("{what} longer than {max} characters")));
    }
    Ok(())
}

/// A select column's options, checked: each non-empty, short enough and
/// listed once.
fn check_options(options: &[String]) -> Result<()> {
    if options.len() > MAX_COLUMN_OPTIONS {
        return Err(bad("too many options"));
    }
    let mut seen = HashSet::new();
    for o in options {
        if o.trim().is_empty() {
            return Err(bad("empty option"));
        }
        check_len(o, MAX_COLUMN_NAME, "option")?;
        if !seen.insert(o.as_str()) {
            return Err(bad("option listed twice"));
        }
    }
    Ok(())
}

/// Reads `value` as a cell of `col`, for display: a value that does not
/// fit reads as empty (`None`), and stays stored, so turning the column
/// back brings it back. Numbers and dates in text cells are read the way a
/// person typed them, so a text column turned into a number or date column
/// keeps every value that already looked like one. A select cell shows
/// only a value among the column's options.
fn coerce(col: &TableColumn, value: &Value) -> Option<Value> {
    match (col.kind, value) {
        (ColumnType::Text, Value::String(s)) if !s.is_empty() => Some(value.clone()),
        (ColumnType::Select, Value::String(s)) if col.options.contains(s) => Some(value.clone()),
        (ColumnType::Text, Value::Number(n)) => Some(Value::String(n.to_string())),
        (ColumnType::Number, Value::Number(_)) | (ColumnType::Check, Value::Bool(true)) => {
            Some(value.clone())
        }
        (ColumnType::Number, Value::String(s)) => {
            let n = s.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
            serde_json::Number::from_f64(n).map(Value::Number)
        }
        (ColumnType::Date, Value::String(s)) => s
            .trim()
            .parse::<Date>()
            .ok()
            .map(|d| Value::String(d.to_string())),
        _ => None,
    }
}

/// Checks a value written to a cell of `col`. `Ok(None)` clears the cell.
fn check_value(col: &Column, value: &Value) -> Result<Option<Value>> {
    let fits = match (col.kind, value) {
        (_, Value::Null) | (ColumnType::Check, Value::Bool(false)) => return Ok(None),
        (ColumnType::Text | ColumnType::Select, Value::String(s)) if s.is_empty() => {
            return Ok(None);
        }
        (ColumnType::Text, Value::String(s)) => {
            check_len(s, MAX_CELL_TEXT, "text")?;
            true
        }
        (ColumnType::Number, Value::Number(_)) | (ColumnType::Check, Value::Bool(true)) => true,
        (ColumnType::Date, Value::String(s)) => {
            s.parse::<Date>().is_ok_and(|d| d.to_string() == *s)
        }
        (ColumnType::Select, Value::String(s)) => col.options.contains(s),
        _ => false,
    };
    if fits {
        Ok(Some(value.clone()))
    } else {
        Err(bad(&format!(
            "value does not fit a {} column",
            col.kind.as_str()
        )))
    }
}

/// A JSON string value, as stored.
fn json_str(s: &str) -> String {
    Value::String(s.to_owned()).to_string()
}

/// Ids in their order: by rank, then by id when two ranks are equal.
fn ordered<'a>(items: impl Iterator<Item = (&'a String, &'a String)>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = items.map(|(id, r)| (id.clone(), r.clone())).collect();
    v.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
    v
}

/// New ranks for placing `id` after `after` (first when `None`) in `order`
/// (ids and ranks, `id` already left out or not there yet). Returns the
/// rank keys to write: usually one, or every item's when the gap between
/// the neighbors ran out and the list is spread anew.
fn place(
    order: &[(String, String)],
    id: &str,
    after: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let at = match after {
        None => 0,
        Some(a) => {
            order
                .iter()
                .position(|(o, _)| o == a)
                .ok_or_else(|| bad("unknown place"))?
                + 1
        }
    };
    let prev = at.checked_sub(1).map(|i| order[i].1.as_str());
    let next = order.get(at).map(|(_, r)| r.as_str());
    let fresh = rank::between(prev, next);
    if prev != next && rank::has_room(&fresh) {
        return Ok(vec![(id.to_owned(), fresh)]);
    }
    let mut ids: Vec<&str> = order.iter().map(|(o, _)| o.as_str()).collect();
    ids.insert(at, id);
    Ok(ids
        .into_iter()
        .map(str::to_owned)
        .zip(rank::spread(order.len() + 1))
        .collect())
}

impl Model {
    /// Reads a table from its element map. Anything malformed (a bad id, a
    /// bad rank, JSON that is not what the key holds) is left out, so a
    /// table written by a newer version, or damaged, still opens.
    fn read(elements: &[(String, String)]) -> Self {
        let mut m = Self::default();
        let mut names: HashMap<String, String> = HashMap::new();
        let mut kinds: HashMap<String, ColumnType> = HashMap::new();
        let mut opts: HashMap<String, Vec<String>> = HashMap::new();
        let mut col_ranks: HashMap<String, String> = HashMap::new();
        for (key, json) in elements {
            let Ok(value) = serde_json::from_str::<Value>(json) else {
                continue;
            };
            let parts: Vec<&str> = key.split(':').collect();
            match (parts.as_slice(), &value) {
                (["title"], Value::String(s)) => m.title.clone_from(s),
                (["c", id, field], _) if valid_id(id) => {
                    let id = (*id).to_owned();
                    match (*field, &value) {
                        ("name", Value::String(s)) => {
                            names.insert(id, s.clone());
                        }
                        ("type", Value::String(s)) => {
                            kinds.insert(id, ColumnType::parse(s));
                        }
                        ("opts", Value::Array(a)) => {
                            let list = a.iter().filter_map(|o| o.as_str().map(str::to_owned));
                            opts.insert(id, list.collect());
                        }
                        ("rank", Value::String(r)) if rank::is_valid(r) => {
                            col_ranks.insert(id, r.clone());
                        }
                        ("gone", _) => {
                            m.gone_cols.insert(id);
                        }
                        _ => {}
                    }
                }
                (["r", id, "rank"], Value::String(r)) if valid_id(id) && rank::is_valid(r) => {
                    m.rows.insert((*id).to_owned(), r.clone());
                }
                (["r", id, "gone"], _) if valid_id(id) => {
                    m.gone_rows.insert((*id).to_owned());
                }
                (["v", row, col], _) if valid_id(row) && valid_id(col) => {
                    m.cells
                        .insert(((*row).to_owned(), (*col).to_owned()), value);
                }
                _ => {}
            }
        }
        m.rows.retain(|id, _| !m.gone_rows.contains(id));
        for (id, rank) in col_ranks {
            if m.gone_cols.contains(&id) {
                continue;
            }
            let column = Column {
                name: names.remove(&id).unwrap_or_default(),
                kind: kinds.get(&id).copied().unwrap_or(ColumnType::Text),
                options: opts.remove(&id).unwrap_or_default(),
                rank,
            };
            m.columns.insert(id, column);
        }
        m
    }

    /// Columns in their order, as `(id, rank)`.
    fn column_order(&self) -> Vec<(String, String)> {
        ordered(self.columns.iter().map(|(id, c)| (id, &c.rank)))
    }

    /// Rows in their order, as `(id, rank)`.
    fn row_order(&self) -> Vec<(String, String)> {
        ordered(self.rows.iter())
    }

    /// The table as the editor shows it.
    fn view(&self) -> TableView {
        let order = self.column_order();
        let columns = order
            .iter()
            .map(|(id, _)| {
                let c = &self.columns[id];
                TableColumn {
                    id: id.clone(),
                    name: c.name.clone(),
                    kind: c.kind,
                    options: c.options.clone(),
                }
            })
            .collect::<Vec<_>>();
        let rows = self
            .row_order()
            .into_iter()
            .map(|(row, _)| {
                let cells = columns
                    .iter()
                    .filter_map(|c| {
                        let raw = self.cells.get(&(row.clone(), c.id.clone()))?;
                        Some((c.id.clone(), coerce(c, raw)?))
                    })
                    .collect();
                TableRow { id: row, cells }
            })
            .collect();
        TableView {
            title: self.title.clone(),
            columns,
            rows,
        }
    }

    /// Refuses an id that is malformed or already used (live or removed).
    fn check_new_id(id: &str, live: bool, gone: bool) -> Result<()> {
        if !valid_id(id) {
            return Err(bad("malformed id"));
        }
        if live || gone {
            return Err(bad("id already used"));
        }
        Ok(())
    }

    /// The live column `id`.
    fn column(&self, id: &str) -> Result<&Column> {
        self.columns.get(id).ok_or_else(|| bad("unknown column"))
    }

    /// Records new column ranks in the model and the save.
    fn set_column_ranks(&mut self, ranks: Vec<(String, String)>, edits: &mut Edits) {
        for (id, r) in ranks {
            edits.insert(format!("c:{id}:rank"), Some(json_str(&r)));
            if let Some(c) = self.columns.get_mut(&id) {
                c.rank = r;
            }
        }
    }

    /// Records new row ranks in the model and the save.
    fn set_row_ranks(&mut self, ranks: Vec<(String, String)>, edits: &mut Edits) {
        for (id, r) in ranks {
            edits.insert(format!("r:{id}:rank"), Some(json_str(&r)));
            self.rows.insert(id, r);
        }
    }

    /// Removes every stored cell that `pick` selects, from the model and on
    /// disk.
    fn drop_cells(&mut self, pick: impl Fn(&(String, String)) -> bool, edits: &mut Edits) {
        let picked: Vec<(String, String)> =
            self.cells.keys().filter(|k| pick(k)).cloned().collect();
        for k in picked {
            edits.insert(format!("v:{}:{}", k.0, k.1), None);
            self.cells.remove(&k);
        }
    }

    /// Checks one op against the table as the earlier ops left it, then
    /// records it in the model and in `edits`.
    fn apply(&mut self, op: &TableOp, edits: &mut Edits) -> Result<()> {
        match op {
            TableOp::SetTitle { title } => {
                check_len(title, MAX_TABLE_TITLE, "title")?;
                edits.insert("title".into(), Some(json_str(title)));
                self.title.clone_from(title);
            }
            TableOp::AddColumn {
                id,
                name,
                kind,
                after,
            } => {
                let live = self.columns.contains_key(id);
                Self::check_new_id(id, live, self.gone_cols.contains(id))?;
                if self.columns.len() >= MAX_TABLE_COLUMNS {
                    return Err(bad("too many columns"));
                }
                check_len(name, MAX_COLUMN_NAME, "column name")?;
                let ranks = place(&self.column_order(), id, after.as_deref())?;
                self.columns.insert(
                    id.clone(),
                    Column {
                        name: name.clone(),
                        kind: *kind,
                        options: Vec::new(),
                        rank: String::new(),
                    },
                );
                edits.insert(format!("c:{id}:name"), Some(json_str(name)));
                edits.insert(format!("c:{id}:type"), Some(json_str(kind.as_str())));
                self.set_column_ranks(ranks, edits);
            }
            TableOp::SetColumn {
                id,
                name,
                kind,
                options,
            } => {
                self.column(id)?;
                if let Some(n) = name {
                    check_len(n, MAX_COLUMN_NAME, "column name")?;
                }
                if let Some(o) = options {
                    check_options(o)?;
                }
                let c = self
                    .columns
                    .get_mut(id)
                    .ok_or_else(|| bad("unknown column"))?;
                if let Some(n) = name {
                    edits.insert(format!("c:{id}:name"), Some(json_str(n)));
                    c.name.clone_from(n);
                }
                if let Some(k) = kind {
                    edits.insert(format!("c:{id}:type"), Some(json_str(k.as_str())));
                    c.kind = *k;
                }
                if let Some(o) = options {
                    edits.insert(
                        format!("c:{id}:opts"),
                        Some(Value::from(o.clone()).to_string()),
                    );
                    c.options.clone_from(o);
                }
            }
            TableOp::MoveColumn { id, after } => {
                self.column(id)?;
                if after.as_deref() == Some(id.as_str()) {
                    return Err(bad("a column cannot follow itself"));
                }
                let order: Vec<_> = self
                    .column_order()
                    .into_iter()
                    .filter(|(o, _)| o != id)
                    .collect();
                let ranks = place(&order, id, after.as_deref())?;
                self.set_column_ranks(ranks, edits);
            }
            TableOp::RemoveColumn { id } => {
                self.column(id)?;
                self.columns.remove(id);
                self.gone_cols.insert(id.clone());
                for field in ["name", "type", "opts", "rank"] {
                    edits.insert(format!("c:{id}:{field}"), None);
                }
                edits.insert(format!("c:{id}:gone"), Some("true".into()));
                self.drop_cells(|(_, col)| col == id, edits);
            }
            TableOp::AddRow { id, after } => {
                let live = self.rows.contains_key(id);
                Self::check_new_id(id, live, self.gone_rows.contains(id))?;
                if self.rows.len() >= MAX_TABLE_ROWS {
                    return Err(bad("too many rows"));
                }
                let ranks = place(&self.row_order(), id, after.as_deref())?;
                self.set_row_ranks(ranks, edits);
            }
            TableOp::MoveRow { id, after } => {
                if !self.rows.contains_key(id) {
                    return Err(bad("unknown row"));
                }
                if after.as_deref() == Some(id.as_str()) {
                    return Err(bad("a row cannot follow itself"));
                }
                let order: Vec<_> = self
                    .row_order()
                    .into_iter()
                    .filter(|(o, _)| o != id)
                    .collect();
                let ranks = place(&order, id, after.as_deref())?;
                self.set_row_ranks(ranks, edits);
            }
            TableOp::RemoveRow { id } => {
                if self.rows.remove(id).is_none() {
                    return Err(bad("unknown row"));
                }
                self.gone_rows.insert(id.clone());
                edits.insert(format!("r:{id}:rank"), None);
                edits.insert(format!("r:{id}:gone"), Some("true".into()));
                self.drop_cells(|(row, _)| row == id, edits);
            }
            TableOp::SetCell { row, col, value } => {
                if !self.rows.contains_key(row) {
                    return Err(bad("unknown row"));
                }
                let key = format!("v:{row}:{col}");
                let cell = (row.clone(), col.clone());
                match check_value(self.column(col)?, value)? {
                    Some(v) => {
                        edits.insert(key, Some(v.to_string()));
                        self.cells.insert(cell, v);
                    }
                    None => {
                        edits.insert(key, None);
                        self.cells.remove(&cell);
                    }
                }
            }
        }
        Ok(())
    }
}

/// A table's title, excerpt and search text, for the note list and the
/// search index: the title (or, untitled, the first column's name), the
/// column names as the excerpt, and every cell that reads as text.
pub(crate) fn table_summary(elements: &[(String, String)]) -> (String, String, String) {
    let view = Model::read(elements).view();
    let names: Vec<&str> = view
        .columns
        .iter()
        .map(|c| c.name.trim())
        .filter(|n| !n.is_empty())
        .collect();
    let title = match view.title.trim() {
        "" => names.first().copied().unwrap_or_default(),
        t => t,
    };
    let title: String = title.chars().take(80).collect();
    let excerpt: String = names.join(" · ").chars().take(160).collect();
    let mut index = format!("{}\n{}", view.title, names.join("\n"));
    // Each distinct text once, so a column that repeats a few values
    // (a status, a year) costs its values once, not once per row. A cell
    // that no longer fits is skipped, and smaller ones after it still go
    // in, until the cap (`MAX_INDEX`, stated in the changelog).
    let mut seen: HashSet<String> = HashSet::new();
    for row in &view.rows {
        for v in row.cells.values() {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => continue,
            };
            if index.len() + text.len() < MAX_INDEX && seen.insert(text.clone()) {
                index.push('\n');
                index.push_str(&text);
            }
        }
    }
    (title, excerpt, index)
}

impl Workspace {
    /// Refuses a note that is not a table.
    fn ensure_table(&self, id: &str) -> Result<()> {
        if self.store.note(id)?.kind != NoteKind::Table {
            return Err(CoreError::Invalid(format!("note {id} is not a table")));
        }
        Ok(())
    }

    /// A table note as the editor shows it: columns and rows in order, each
    /// cell read as its column's type.
    pub fn table_read(&mut self, id: &str) -> Result<TableView> {
        self.ensure_table(id)?;
        Ok(Model::read(&self.doc(id)?.canvas_elements()).view())
    }

    /// Checks `ops` in order against the table and saves them all as one
    /// change, or none of them: a refused op keeps the table as it was.
    pub fn table_apply(&mut self, id: &str, ops: &[TableOp]) -> Result<NoteSummary> {
        self.ensure_table(id)?;
        if ops.len() > MAX_TABLE_OPS {
            return Err(bad("too many changes at once"));
        }
        let mut model = Model::read(&self.doc(id)?.canvas_elements());
        let mut edits = Edits::new();
        for op in ops {
            model.apply(op, &mut edits)?;
        }
        let mut puts = Vec::new();
        let mut removes = Vec::new();
        for (key, value) in edits {
            match value {
                Some(json) => puts.push((key, json)),
                None => removes.push(key),
            }
        }
        self.canvas_apply(id, &puts, &removes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model read from nothing, with the given ops applied.
    fn built(ops: &[TableOp]) -> Result<(Model, Edits)> {
        let mut m = Model::read(&[]);
        let mut e = Edits::new();
        for op in ops {
            m.apply(op, &mut e)?;
        }
        Ok((m, e))
    }

    /// Adds a column of `kind`.
    fn col(id: &str, kind: ColumnType, after: Option<&str>) -> TableOp {
        TableOp::AddColumn {
            id: id.into(),
            name: id.to_uppercase(),
            kind,
            after: after.map(Into::into),
        }
    }

    /// Adds a row.
    fn row(id: &str, after: Option<&str>) -> TableOp {
        TableOp::AddRow {
            id: id.into(),
            after: after.map(Into::into),
        }
    }

    /// Sets a cell.
    fn cell(row: &str, col: &str, value: Value) -> TableOp {
        TableOp::SetCell {
            row: row.into(),
            col: col.into(),
            value,
        }
    }

    /// The stored elements a save would leave, from nothing.
    fn stored(edits: &Edits) -> Vec<(String, String)> {
        edits
            .iter()
            .filter_map(|(k, v)| v.clone().map(|v| (k.clone(), v)))
            .collect()
    }

    #[test]
    fn columns_and_rows_keep_their_order() {
        let (m, e) = built(&[
            col("a", ColumnType::Text, None),
            col("c", ColumnType::Text, Some("a")),
            col("b", ColumnType::Text, Some("a")),
            row("r1", None),
            row("r3", Some("r1")),
            row("r2", Some("r1")),
            row("r0", None),
        ])
        .unwrap();
        let v = m.view();
        let ids: Vec<_> = v.columns.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        let rows: Vec<_> = v.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(rows, ["r0", "r1", "r2", "r3"]);
        // What was saved reads back the same.
        assert_eq!(Model::read(&stored(&e)).view(), v);
    }

    #[test]
    fn values_must_fit_their_column() {
        let base = [
            col("t", ColumnType::Text, None),
            col("n", ColumnType::Number, None),
            col("d", ColumnType::Date, None),
            col("s", ColumnType::Select, None),
            col("k", ColumnType::Check, None),
            TableOp::SetColumn {
                id: "s".into(),
                name: None,
                kind: None,
                options: Some(vec!["sim".into(), "não".into()]),
            },
            row("r", None),
        ];
        let try_cell = |c: &str, v: Value| {
            let mut ops = base.to_vec();
            ops.push(cell("r", c, v));
            built(&ops).map(|(m, _)| m.view().rows[0].cells.get(c).cloned())
        };
        assert_eq!(try_cell("t", "oi".into()).unwrap(), Some("oi".into()));
        assert_eq!(try_cell("n", 3.5.into()).unwrap(), Some(3.5.into()));
        assert!(try_cell("n", "3.5".into()).is_err());
        assert_eq!(
            try_cell("d", "2026-02-28".into()).unwrap(),
            Some("2026-02-28".into())
        );
        assert!(try_cell("d", "2026-02-30".into()).is_err());
        assert!(try_cell("d", "2026-2-3".into()).is_err());
        assert_eq!(try_cell("s", "sim".into()).unwrap(), Some("sim".into()));
        assert!(try_cell("s", "talvez".into()).is_err());
        assert_eq!(try_cell("k", true.into()).unwrap(), Some(true.into()));
        // Clearing: null, an empty text, an unticked box.
        assert_eq!(try_cell("t", "".into()).unwrap(), None);
        assert_eq!(try_cell("k", false.into()).unwrap(), None);
        assert_eq!(try_cell("n", Value::Null).unwrap(), None);
        assert!(try_cell("t", "x".repeat(MAX_CELL_TEXT + 1).into()).is_err());
        assert!(try_cell("zz", "x".into()).is_err());
    }

    #[test]
    fn a_type_change_keeps_the_values() {
        let (mut m, mut e) = built(&[
            col("a", ColumnType::Text, None),
            row("r", None),
            cell("r", "a", "42".into()),
        ])
        .unwrap();
        let to = |m: &mut Model, e: &mut Edits, kind| {
            m.apply(
                &TableOp::SetColumn {
                    id: "a".into(),
                    name: None,
                    kind: Some(kind),
                    options: None,
                },
                e,
            )
            .unwrap();
            m.view().rows[0].cells.get("a").cloned()
        };
        assert_eq!(to(&mut m, &mut e, ColumnType::Number), Some(42.0.into()));
        assert_eq!(to(&mut m, &mut e, ColumnType::Check), None);
        // A select cell shows only one of the column's options.
        assert_eq!(to(&mut m, &mut e, ColumnType::Select), None);
        m.apply(
            &TableOp::SetColumn {
                id: "a".into(),
                name: None,
                kind: None,
                options: Some(vec!["42".into()]),
            },
            &mut e,
        )
        .unwrap();
        assert_eq!(m.view().rows[0].cells["a"], Value::from("42"));
        assert_eq!(to(&mut m, &mut e, ColumnType::Text), Some("42".into()));
        assert_eq!(e.get("v:r:a"), Some(&Some("\"42\"".to_string())));
    }

    #[test]
    fn removing_leaves_a_tombstone_and_drops_the_cells() {
        let (mut m, mut e) = built(&[
            col("a", ColumnType::Text, None),
            col("b", ColumnType::Text, Some("a")),
            row("r", None),
            row("s", Some("r")),
            cell("r", "a", "1".into()),
            cell("s", "b", "2".into()),
        ])
        .unwrap();
        m.apply(&TableOp::RemoveColumn { id: "a".into() }, &mut e)
            .unwrap();
        m.apply(&TableOp::RemoveRow { id: "s".into() }, &mut e)
            .unwrap();
        assert_eq!(e.get("v:r:a"), Some(&None));
        assert_eq!(e.get("v:s:b"), Some(&None));
        assert_eq!(e.get("c:a:gone"), Some(&Some("true".into())));
        // A removed id is never used again, and its row takes no cell.
        assert!(m.apply(&col("a", ColumnType::Text, None), &mut e).is_err());
        assert!(m.apply(&row("s", None), &mut e).is_err());
        assert!(m.apply(&cell("s", "b", "3".into()), &mut e).is_err());
        // A cell written elsewhere to the removed column stays set aside.
        let mut late = stored(&e);
        late.push(("v:r:a".into(), "\"tarde\"".into()));
        late.push(("c:a:name".into(), "\"A\"".into()));
        let v = Model::read(&late).view();
        assert_eq!(v.columns.len(), 1);
        assert!(v.rows[0].cells.is_empty());
    }

    #[test]
    fn moves_and_spreads_when_the_gap_runs_out() {
        let (mut m, mut e) = built(&[row("a", None), row("b", Some("a"))]).unwrap();
        // Always inserting right after "a" narrows the gap until the list
        // has to be spread anew; the order still holds.
        let mut expected = vec!["a".to_string()];
        for i in 0..80 {
            let id = format!("n{i}");
            m.apply(&row(&id, Some("a")), &mut e).unwrap();
            expected.insert(1, id);
        }
        expected.push("b".into());
        let got: Vec<_> = m.view().rows.into_iter().map(|r| r.id).collect();
        assert_eq!(got, expected);
        assert!(m.rows.values().all(|r| rank::has_room(r)));
        m.apply(
            &TableOp::MoveRow {
                id: "b".into(),
                after: None,
            },
            &mut e,
        )
        .unwrap();
        assert_eq!(m.view().rows[0].id, "b");
        let self_follow = TableOp::MoveRow {
            id: "b".into(),
            after: Some("b".into()),
        };
        assert!(m.apply(&self_follow, &mut e).is_err());
    }

    #[test]
    fn bad_ids_options_and_limits_are_refused() {
        assert!(built(&[col("A", ColumnType::Text, None)]).is_err());
        assert!(built(&[col("a:b", ColumnType::Text, None)]).is_err());
        assert!(built(&[col(&"a".repeat(MAX_ID + 1), ColumnType::Text, None)]).is_err());
        assert!(
            built(&[
                col("a", ColumnType::Text, None),
                col("a", ColumnType::Text, None)
            ])
            .is_err()
        );
        assert!(built(&[row("a", Some("zz"))]).is_err());
        let opts = |o: Vec<&str>| {
            built(&[
                col("s", ColumnType::Select, None),
                TableOp::SetColumn {
                    id: "s".into(),
                    name: None,
                    kind: None,
                    options: Some(o.into_iter().map(Into::into).collect()),
                },
            ])
        };
        assert!(opts(vec!["a", "b"]).is_ok());
        assert!(opts(vec!["a", "a"]).is_err());
        assert!(opts(vec![" "]).is_err());
        let many: Vec<TableOp> = (0..=MAX_TABLE_COLUMNS)
            .map(|i| col(&format!("c{i}"), ColumnType::Text, None))
            .collect();
        assert!(built(&many).is_err());
        assert!(
            built(&[TableOp::SetTitle {
                title: "x".repeat(MAX_TABLE_TITLE + 1)
            }])
            .is_err()
        );
    }

    #[test]
    fn junk_in_the_map_is_left_out() {
        let elements = vec![
            ("title".to_string(), "\"Leituras\"".to_string()),
            ("c:a:rank".into(), "\"V\"".into()),
            ("c:a:type".into(), "\"hologram\"".into()),
            ("c:BAD:rank".into(), "\"V\"".into()),
            ("c:b:rank".into(), "\"0\"".into()),
            ("r:r:rank".into(), "\"V\"".into()),
            ("v:r:a".into(), "not json".into()),
            ("x:y".into(), "1".into()),
        ];
        let v = Model::read(&elements).view();
        assert_eq!(v.title, "Leituras");
        assert_eq!(v.columns.len(), 1);
        assert_eq!(v.columns[0].kind, ColumnType::Text);
        assert_eq!(v.rows.len(), 1);
        assert!(v.rows[0].cells.is_empty());
    }

    #[test]
    fn ops_read_from_the_app() {
        let ops: Vec<TableOp> = serde_json::from_str(
            r#"[{"op":"addColumn","id":"a","name":"Autor","type":"select"},
                {"op":"setColumn","id":"a","options":["X"]},
                {"op":"addRow","id":"r"},
                {"op":"setCell","row":"r","col":"a","value":"X"}]"#,
        )
        .unwrap();
        let (m, _) = built(&ops).unwrap();
        assert_eq!(m.view().rows[0].cells["a"], Value::from("X"));
    }

    #[test]
    fn the_summary_names_the_table() {
        let (_, e) = built(&[
            col("a", ColumnType::Text, None),
            col("b", ColumnType::Number, Some("a")),
            row("r", None),
            cell("r", "a", "Kuhn".into()),
            cell("r", "b", 1962.into()),
        ])
        .unwrap();
        let (title, excerpt, index) = table_summary(&stored(&e));
        assert_eq!(title, "A");
        assert_eq!(excerpt, "A · B");
        assert!(index.contains("Kuhn") && index.contains("1962"));
        let mut titled = stored(&e);
        titled.push(("title".into(), "\"Leituras\"".into()));
        assert_eq!(table_summary(&titled).0, "Leituras");
    }

    /// A repeated value goes into the search text once, and a cell too big
    /// for what is left of the cap does not keep smaller ones out.
    #[test]
    fn the_search_text_skips_repeats_and_keeps_going_past_a_big_cell() {
        let mut ops = vec![col("a", ColumnType::Text, None)];
        let big = "x".repeat(MAX_CELL_TEXT - 3);
        let mut last = None;
        for i in 0..120 {
            let id = format!("r{i}");
            ops.push(row(&id, last.as_deref()));
            let text = if i < 110 {
                format!("{big}{i}")
            } else {
                "Lakatos".into()
            };
            ops.push(cell(&id, "a", text.into()));
            last = Some(id);
        }
        ops.push(row("z", last.as_deref()));
        ops.push(cell("z", "a", "Lakatos".into()));
        let (_, e) = built(&ops).unwrap();
        let (_, _, index) = table_summary(&stored(&e));
        assert!(index.len() <= MAX_INDEX);
        assert_eq!(index.matches("Lakatos").count(), 1);
    }

    /// A change the store could not keep is gone from memory too, so the
    /// same change can be made again once the store takes writes.
    #[test]
    fn a_change_the_store_refused_can_be_made_again() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, _) = Workspace::create(
            dir.path(),
            "correct horse battery staple 42",
            qn_crypto::KdfParams::insecure_fast(),
        )
        .unwrap();
        let id = ws.create_note(None, NoteKind::Table).unwrap().id;
        ws.table_apply(&id, &[row("r", None)]).unwrap();
        ws.store
            .run_sql_for_tests(
                "CREATE TEMP TRIGGER no_updates BEFORE INSERT ON note_updates \
                 BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
            .unwrap();
        assert!(ws.table_apply(&id, &[row("s", Some("r"))]).is_err());
        assert_eq!(ws.table_read(&id).unwrap().rows.len(), 1);
        ws.store
            .run_sql_for_tests("DROP TRIGGER no_updates;")
            .unwrap();
        ws.table_apply(&id, &[row("s", Some("r"))]).unwrap();
        assert_eq!(ws.table_read(&id).unwrap().rows.len(), 2);
    }
}
