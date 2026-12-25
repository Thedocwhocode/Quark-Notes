//! CSL-JSON, the record format the vault keeps and the one Zotero and
//! citation processors read. Unknown fields are kept in `extra`.

use serde_json::{Map, Value, json};

use crate::{
    CiteError, Date, Kind, Name, Reference, Result, join_keywords, normalize_doi, split_keywords,
};

/// Fields this module reads into named struct fields; everything else goes
/// to `extra`.
const KNOWN: &[&str] = &[
    "id",
    "type",
    "title",
    "author",
    "editor",
    "container-title",
    "issued",
    "volume",
    "issue",
    "page",
    "DOI",
    "URL",
    "ISBN",
    "ISSN",
    "publisher",
    "publisher-place",
    "abstract",
    "keyword",
    "language",
];

/// Reads a CSL-JSON array (what Zotero exports) or a single item.
pub fn from_csl_json(text: &str) -> Result<Vec<Reference>> {
    // A byte order mark (Windows Notepad, some exporters) is not JSON.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let value: Value = serde_json::from_str(text).map_err(|e| CiteError::Csl {
        line: Some(e.line()),
        why: e.to_string(),
    })?;
    let items = match value {
        Value::Array(items) => items,
        item @ Value::Object(_) => vec![item],
        _ => {
            return Err(CiteError::Csl {
                line: None,
                why: "expected an array of items".into(),
            });
        }
    };
    items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            item.as_object()
                .map(item_to_reference)
                .ok_or_else(|| CiteError::Csl {
                    line: None,
                    why: format!("item {i} is not an object"),
                })
        })
        .collect()
}

/// One reference as a compact CSL-JSON item: what a note keeps.
pub fn to_csl_item(r: &Reference) -> String {
    reference_to_item(r).to_string()
}

/// Writes the references as a pretty CSL-JSON array.
pub fn to_csl_json(refs: &[Reference]) -> String {
    let items: Vec<Value> = refs.iter().map(reference_to_item).collect();
    serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".into())
}

/// A string field that some exporters write as a number.
fn text(item: &Map<String, Value>, key: &str) -> String {
    match item.get(key) {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        // Some exporters write a list ("ISSN": ["1234-5678", "8765-4321"]).
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| match v {
                Value::String(s) => Some(s.trim().to_string()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

/// The name keys read into a Name's own fields; the rest go to its `extra`.
const NAME_KEYS: &[&str] = &[
    "family",
    "given",
    "non-dropping-particle",
    "dropping-particle",
    "suffix",
    "literal",
];

/// The people under `key` (author, editor): a `literal` name stays whole, and keys
/// this app does not read are kept in the name's `extra`. Empty names are dropped.
fn names(item: &Map<String, Value>, key: &str) -> Vec<Name> {
    let Some(Value::Array(list)) = item.get(key) else {
        return Vec::new();
    };
    list.iter()
        .filter_map(Value::as_object)
        .map(|n| {
            let get = |k: &str| {
                n.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            let extra: Map<String, Value> = n
                .iter()
                .filter(|(k, _)| !NAME_KEYS.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            let literal = get("literal");
            if !literal.is_empty() {
                return Name {
                    extra,
                    ..Name::literal(&literal)
                };
            }
            Name {
                family: get("family"),
                given: get("given"),
                particle: get("non-dropping-particle"),
                dropping: get("dropping-particle"),
                suffix: get("suffix"),
                literal: String::new(),
                extra,
            }
        })
        .filter(|n| !n.is_empty())
        .collect()
}

/// The issued date of an item; see [`csl_date`].
fn date(item: &Map<String, Value>) -> Option<Date> {
    csl_date(item.get("issued")?)
}

/// A CSL date value: from `date-parts` (a month or day out of range is
/// dropped), or else read from `raw` or `literal`. None when it holds no
/// date that can be read.
pub(crate) fn csl_date(issued: &Value) -> Option<Date> {
    let num = |v: &Value| -> Option<i64> {
        v.as_i64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
    };
    // An empty or unreadable "date-parts" falls back to "raw" or "literal".
    if let Some(parts) = issued
        .get("date-parts")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_array)
        && let Some(year) = parts
            .first()
            .and_then(num)
            .and_then(|y| i32::try_from(y).ok())
    {
        let month = parts.get(1).and_then(num).filter(|m| (1..=12).contains(m));
        let day = parts.get(2).and_then(num).filter(|d| (1..=31).contains(d));
        return Some(Date {
            year,
            month: month.map(|m| m as u8),
            day: month.and(day).map(|d| d as u8),
        });
    }
    ["raw", "literal"]
        .iter()
        .find_map(|k| issued.get(*k).and_then(Value::as_str).and_then(Date::parse))
}

/// One CSL-JSON item as a Reference; unknown keys, and an issued date written in a
/// way the Reference cannot hold, are kept in `extra`.
fn item_to_reference(item: &Map<String, Value>) -> Reference {
    let keywords = split_keywords(&text(item, "keyword"));
    let issued = date(item);
    let doi_raw = text(item, "DOI");
    Reference {
        id: text(item, "id"),
        kind: Kind::from_csl(&text(item, "type")),
        title: text(item, "title"),
        authors: names(item, "author"),
        editors: names(item, "editor"),
        container: text(item, "container-title"),
        issued,
        volume: text(item, "volume"),
        issue: text(item, "issue"),
        pages: text(item, "page"),
        doi: normalize_doi(&doi_raw).unwrap_or(doi_raw),
        url: text(item, "URL"),
        isbn: text(item, "ISBN"),
        issn: text(item, "ISSN"),
        publisher: text(item, "publisher"),
        place: text(item, "publisher-place"),
        abstract_: text(item, "abstract"),
        keywords,
        language: text(item, "language"),
        extra: {
            let mut extra: Map<String, Value> = item
                .iter()
                .filter(|(k, _)| !KNOWN.contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            // A date written another way ("raw", a season, a range) is kept
            // as written, and goes back out while the date is unchanged. One
            // that is no date at all ("in press") is kept too.
            if let Some(original) = item.get("issued")
                && Some(original) != issued.map(date_value).as_ref()
            {
                extra.insert(ORIGINAL_ISSUED.into(), original.clone());
            }
            extra
        },
    }
}

/// Where `extra` keeps the issued date as the source wrote it. Not a CSL
/// field: it is written back as "issued", never under this name.
const ORIGINAL_ISSUED: &str = "issued";

/// A date as CSL-JSON writes it: `{"date-parts": [[year, month, day]]}`,
/// with the month and the day only when they are valid.
pub(crate) fn date_value(d: Date) -> Value {
    let mut parts = vec![json!(d.year)];
    if let Some(m) = d.valid_month() {
        parts.push(json!(m));
        if let Some(day) = d.valid_day() {
            parts.push(json!(day));
        }
    }
    json!({ "date-parts": [parts] })
}

/// A name as CSL-JSON: a literal alone, or its parts, plus the keys kept in `extra`.
fn name_value(n: &Name) -> Value {
    let mut m = Map::new();
    if !n.literal.is_empty() {
        m.insert("literal".into(), Value::String(n.literal.clone()));
    }
    let parts = if n.literal.is_empty() {
        vec![
            ("family", &n.family),
            ("given", &n.given),
            ("non-dropping-particle", &n.particle),
            ("dropping-particle", &n.dropping),
            ("suffix", &n.suffix),
        ]
    } else {
        Vec::new()
    };
    for (k, v) in parts {
        if !v.is_empty() {
            m.insert(k.into(), Value::String(v.clone()));
        }
    }
    for (k, v) in &n.extra {
        if !NAME_KEYS.contains(&k.as_str()) {
            m.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    Value::Object(m)
}

/// A Reference as a CSL-JSON item: empty fields left out, the issued date as the
/// source wrote it while it still says the same, and `extra` added for keys not set.
fn reference_to_item(r: &Reference) -> Value {
    let mut item = Map::new();
    let mut put = |k: &str, v: &str| {
        if !v.is_empty() {
            item.insert(k.into(), Value::String(v.into()));
        }
    };
    put("id", &r.id);
    put("type", r.kind.csl());
    put("title", &r.title);
    put("container-title", &r.container);
    put("volume", &r.volume);
    put("issue", &r.issue);
    put("page", &r.pages);
    put("DOI", &r.doi);
    put("URL", &r.url);
    put("ISBN", &r.isbn);
    put("ISSN", &r.issn);
    put("publisher", &r.publisher);
    put("publisher-place", &r.place);
    put("abstract", &r.abstract_);
    put("keyword", &join_keywords(&r.keywords));
    put("language", &r.language);
    if !r.authors.is_empty() {
        item.insert("author".into(), r.authors.iter().map(name_value).collect());
    }
    if !r.editors.is_empty() {
        item.insert("editor".into(), r.editors.iter().map(name_value).collect());
    }
    if let Some(d) = r.issued {
        // The date as the source wrote it, while it still says the same.
        let original = r
            .extra
            .get(ORIGINAL_ISSUED)
            .filter(|v| {
                let mut one = Map::new();
                one.insert("issued".into(), (*v).clone());
                date(&one) == Some(d)
            })
            .cloned();
        item.insert("issued".into(), original.unwrap_or_else(|| date_value(d)));
    } else if let Some(original) = r.extra.get(ORIGINAL_ISSUED) {
        // No date was read from it, so it still says what it said; a date
        // the user removed is not brought back.
        let mut one = Map::new();
        one.insert("issued".into(), original.clone());
        if date(&one).is_none() {
            item.insert("issued".into(), original.clone());
        }
    }
    for (k, v) in r.extra.iter().filter(|(k, _)| *k != ORIGINAL_ISSUED) {
        item.entry(k.clone()).or_insert_with(|| v.clone());
    }
    Value::Object(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ZOTERO_STYLE: &str = r#"[
      {
        "id": "http://zotero.org/users/1/items/ABCD1234",
        "type": "article-journal",
        "title": "Exercício e sono em adultos",
        "container-title": "Revista de Saúde",
        "volume": 12,
        "issue": "3",
        "page": "101-110",
        "DOI": "https://doi.org/10.5555/RS.2021.12",
        "author": [
          {"family": "Silva", "given": "Ana"},
          {"family": "Berg", "given": "Jan", "non-dropping-particle": "van der"},
          {"literal": "Grupo de Estudos do Sono"}
        ],
        "issued": {"date-parts": [["2021", 3]]},
        "keyword": "sono, exercício",
        "note": "lido em março",
        "accessed": {"date-parts": [[2022, 1, 5]]}
      },
      {"type": "book", "title": "Sem data", "issued": {"raw": "c2019"}}
    ]"#;

    #[test]
    fn reads_what_zotero_writes() {
        let refs = from_csl_json(ZOTERO_STYLE).unwrap();
        let a = &refs[0];
        assert_eq!(a.kind, Kind::Article);
        assert_eq!(a.volume, "12");
        assert_eq!(a.doi, "10.5555/rs.2021.12");
        assert_eq!(
            a.authors[1],
            Name {
                particle: "van der".into(),
                ..Name::new("Jan", "Berg")
            }
        );
        assert_eq!(a.authors[2], Name::literal("Grupo de Estudos do Sono"));
        assert_eq!(
            a.issued,
            Some(Date {
                year: 2021,
                month: Some(3),
                day: None
            })
        );
        assert_eq!(a.keywords, ["sono", "exercício"]);
        assert_eq!(a.extra["note"], "lido em março");
        assert_eq!(refs[1].kind, Kind::Book);
        assert_eq!(refs[1].issued, Some(Date::year(2019)));
    }

    #[test]
    fn a_round_trip_keeps_everything() {
        let refs = from_csl_json(ZOTERO_STYLE).unwrap();
        let again = from_csl_json(&to_csl_json(&refs)).unwrap();
        assert_eq!(refs, again);
        let out = to_csl_json(&refs);
        assert!(out.contains("\"accessed\""), "unknown fields survive");
        assert!(!out.contains("\"ISBN\""), "empty fields are not written");
    }

    #[test]
    fn a_single_item_and_bad_input() {
        assert_eq!(
            from_csl_json(r#"{"title":"Só um"}"#).unwrap()[0].title,
            "Só um"
        );
        assert!(from_csl_json("[1]").is_err());
        assert!(from_csl_json("não é json").is_err());
        assert!(from_csl_json("\"texto\"").is_err());
    }

    #[test]
    fn unknown_kinds_survive() {
        let refs = from_csl_json(r#"[{"type":"legal_case","title":"X"}]"#).unwrap();
        assert_eq!(refs[0].kind, Kind::Other("legal_case".into()));
        assert!(to_csl_json(&refs).contains("legal_case"));
    }

    #[test]
    fn subtypes_names_keywords_and_dates_are_written_back_as_read() {
        let input = r#"[{
          "type": "article-newspaper",
          "title": "X",
          "author": [
            {"family": "Gaulle", "given": "Charles", "dropping-particle": "de"},
            {"family": "King", "given": "Martin", "suffix": "Jr."},
            {"family": "Berg", "given": "Jan", "non-dropping-particle": "van der"}
          ],
          "keyword": "sono, REM; adultos",
          "issued": {"date-parts": [[2020]], "season": 1}
        }]"#;
        let refs = from_csl_json(input).unwrap();
        assert_eq!(refs[0].kind.base(), Kind::Article);
        assert_eq!(refs[0].keywords, ["sono, REM", "adultos"]);
        let out: Value = serde_json::from_str(&to_csl_json(&refs)).unwrap();
        let want: Value = serde_json::from_str(input).unwrap();
        for k in ["type", "author", "issued"] {
            assert_eq!(out[0][k], want[0][k], "{k}");
        }
        assert_eq!(out[0]["keyword"], "sono, REM; adultos");
    }

    #[test]
    fn backslashes_in_another_programs_keywords_are_kept() {
        let input = r#"[{"title":"X","keyword":"\\\\server\\share, C:\\"}]"#;
        let refs = from_csl_json(input).unwrap();
        assert_eq!(refs[0].keywords, ["\\\\server\\share", "C:\\"]);
        let out: Value = serde_json::from_str(&to_csl_json(&refs)).unwrap();
        assert_eq!(out[0]["keyword"], "\\\\server\\share, C:\\");
    }

    #[test]
    fn a_changed_date_is_written_as_the_new_date() {
        let mut refs = from_csl_json(r#"[{"title":"X","issued":{"raw":"c2019"}}]"#).unwrap();
        assert!(to_csl_json(&refs).contains("c2019"));
        refs[0].issued = Some(Date::year(2020));
        let out = to_csl_json(&refs);
        assert!(!out.contains("c2019"), "{out}");
        assert_eq!(
            from_csl_json(&out).unwrap()[0].issued,
            Some(Date::year(2020))
        );
        refs[0].issued = None;
        assert!(
            !to_csl_json(&refs).contains("issued"),
            "a removed date stays removed"
        );
    }

    #[test]
    fn lists_undated_issued_and_empty_date_parts() {
        let text = r#"[
          {"id": "a", "type": "article-journal", "title": "Lista",
           "ISSN": ["1234-5678", "8765-4321"],
           "issued": {"literal": "no prelo"}},
          {"id": "b", "type": "book", "title": "Sem partes",
           "issued": {"date-parts": [[]], "raw": "2019-04"}}
        ]"#;
        let refs = from_csl_json(text).unwrap();
        assert_eq!(refs[0].issn, "1234-5678, 8765-4321");
        assert_eq!(refs[0].issued, None);
        assert_eq!(refs[1].issued, Date::parse("2019-04"));
        let out = to_csl_json(&refs);
        assert!(out.contains("no prelo"), "{out}");
        assert_eq!(from_csl_json(&out).unwrap(), refs);
        // A real date the user removed stays removed.
        let mut dated = refs[1].clone();
        dated.issued = None;
        assert!(!to_csl_json(&[dated]).contains("2019"));
    }

    #[test]
    fn name_options_stay_with_their_name() {
        let text = r#"[{"id": "a", "type": "book", "title": "Nomes",
          "author": [
            {"family": "Mao", "given": "Zedong", "static-ordering": true},
            {"family": "King", "given": "Martin", "suffix": "Jr.", "comma-suffix": true},
            {"literal": "OMS", "isInstitution": true}
          ]}]"#;
        let refs = from_csl_json(text).unwrap();
        assert_eq!(refs[0].authors[0].extra["static-ordering"], true);
        let mut moved = refs[0].clone();
        moved.authors.swap(0, 1);
        let item: Value = serde_json::from_str(&to_csl_json(&[moved])).unwrap();
        let authors = &item[0]["author"];
        assert_eq!(authors[0]["comma-suffix"], true);
        assert_eq!(authors[1]["static-ordering"], true);
        assert_eq!(authors[1].get("comma-suffix"), None);
        assert_eq!(authors[2]["isInstitution"], true);
        assert_eq!(from_csl_json(&to_csl_json(&refs)).unwrap(), refs);
    }

    #[test]
    fn a_year_too_large_falls_back_to_raw() {
        let text = r#"{"id": "a", "title": "Ano",
          "issued": {"date-parts": [[2147483648]], "raw": "2019-04"}}"#;
        let refs = from_csl_json(text).unwrap();
        assert_eq!(refs[0].issued, Date::parse("2019-04"));
    }
}
