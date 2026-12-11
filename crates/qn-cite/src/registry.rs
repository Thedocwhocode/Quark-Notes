//! What Crossref and OpenAlex answer about a DOI, and PubMed about a PMID,
//! read into a [`Reference`].
//!
//! Each registry describes a work in JSON of its own: Crossref close to
//! CSL ("container-title", "date-parts"), OpenAlex in its own words
//! ("authorships", "biblio"), PubMed in its summary format ("authors" as
//! "Silva AB", "pubdate" as "2021 Mar 15"). These readers only translate; they never go
//! on the network. Fetching is done elsewhere (`qn_ask::doi_lookup`), and
//! only when the person asks for it, because a lookup tells the registry
//! which article they are reading.
//!
//! A registry speaks for the identifier it was asked about and no other: a
//! reply whose DOI (or PMID) differs (a typo upstream, a redirect, a mix-up) reads as
//! nothing, so its fields never land on the wrong record.

use serde_json::{Map, Value};

use crate::{Date, Kind, Name, Reference, normalize_doi, normalize_pmid};

/// Crossref's reply to `GET /works/{doi}` (the whole body, or its
/// `message`), when it describes `doi`.
pub fn from_crossref(body: &Value, doi: &str) -> Option<Reference> {
    let m = body.get("message").unwrap_or(body);
    let found = normalize_doi(m.get("DOI")?.as_str()?)?;
    if Some(&found) != normalize_doi(doi).as_ref() {
        return None;
    }
    let issued = ["issued", "published-print", "published-online", "published"]
        .iter()
        .find_map(|k| date_parts(m.get(*k)?));
    let authors = m
        .get("author")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(crossref_name).collect())
        .unwrap_or_default();
    Some(Reference {
        title: first_text(m.get("title")),
        authors,
        container: first_text(m.get("container-title")),
        issued,
        volume: text(m.get("volume")),
        issue: text(m.get("issue")),
        pages: text(m.get("page")),
        publisher: text(m.get("publisher")),
        doi: found,
        ..Default::default()
    })
}

/// OpenAlex's reply to `GET /works/doi:{doi}`, when it describes `doi`.
pub fn from_openalex(body: &Value, doi: &str) -> Option<Reference> {
    let found = normalize_doi(body.get("doi")?.as_str()?)?;
    if Some(&found) != normalize_doi(doi).as_ref() {
        return None;
    }
    let title = match text(body.get("title")) {
        t if t.is_empty() => text(body.get("display_name")),
        t => t,
    };
    let issued = body
        .get("publication_date")
        .and_then(Value::as_str)
        .and_then(Date::parse)
        .or_else(|| {
            body.get("publication_year")
                .and_then(Value::as_i64)
                .and_then(|y| i32::try_from(y).ok())
                .filter(|y| (1000..=9999).contains(y))
                .map(Date::year)
        });
    let authors = body
        .get("authorships")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .map(|a| text(a.pointer("/author/display_name")))
                .filter(|n| !n.is_empty())
                .map(|n| Name::parse(&n))
                .filter(|n| !n.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let source = body.pointer("/primary_location/source");
    let biblio = body.get("biblio");
    let first = text(biblio.and_then(|b| b.get("first_page")));
    let last = text(biblio.and_then(|b| b.get("last_page")));
    let pages = match (first.is_empty(), last.is_empty()) {
        (false, false) if first != last => format!("{first}–{last}"),
        (false, _) => first,
        _ => String::new(),
    };
    Some(Reference {
        title,
        authors,
        container: text(source.and_then(|s| s.get("display_name"))),
        issued,
        volume: text(biblio.and_then(|b| b.get("volume"))),
        issue: text(biblio.and_then(|b| b.get("issue"))),
        pages,
        publisher: text(source.and_then(|s| s.get("host_organization_name"))),
        doi: found,
        ..Default::default()
    })
}

/// PubMed's reply to E-utilities' `esummary` (`db=pubmed`, JSON), when it
/// describes `pmid` and does not say the article is missing. The PMID
/// goes in the record's "PMID", as CSL keeps it; the DOI comes from the
/// article's identifiers when PubMed lists one.
pub fn from_pubmed(body: &Value, pmid: &str) -> Option<Reference> {
    let pmid = normalize_pmid(pmid)?;
    let doc = body.get("result")?.get(&pmid)?;
    if doc.get("error").is_some() || normalize_pmid(&text(doc.get("uid"))).as_ref() != Some(&pmid) {
        return None;
    }
    // MEDLINE ends every title with a period; the record shows the title
    // alone (a "?" or "!" the authors wrote stays).
    let title = text(doc.get("title"));
    let title = title
        .strip_suffix('.')
        .unwrap_or(&title)
        .trim_end()
        .to_owned();
    let authors = doc
        .get("authors")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(pubmed_name).collect())
        .unwrap_or_default();
    let container = match text(doc.get("fulljournalname")) {
        t if t.is_empty() => text(doc.get("source")),
        t => t,
    };
    let issued =
        pubmed_date(&text(doc.get("pubdate"))).or_else(|| pubmed_date(&text(doc.get("epubdate"))));
    let doi = doc
        .get("articleids")
        .and_then(Value::as_array)
        .and_then(|ids| {
            ids.iter()
                .filter(|id| text(id.get("idtype")) == "doi")
                .find_map(|id| normalize_doi(&text(id.get("value"))))
        })
        .unwrap_or_default();
    let mut extra = Map::new();
    extra.insert("PMID".into(), Value::String(pmid));
    Some(Reference {
        kind: Kind::Article,
        title,
        authors,
        container,
        issued,
        volume: text(doc.get("volume")),
        issue: text(doc.get("issue")),
        pages: full_pages(&text(doc.get("pages"))),
        doi,
        extra,
        ..Default::default()
    })
}

/// A PubMed author: a person as "family initials" ("Silva AB", "van der
/// Berg J") or a group ("CollectiveName"). Other entries (none today) are
/// left out.
fn pubmed_name(v: &Value) -> Option<Name> {
    let name = text(v.get("name"));
    let name = match text(v.get("authtype")).as_str() {
        "CollectiveName" => Name::literal(&name),
        "Author" | "" => match name.rsplit_once(' ') {
            // The initials come last, in capitals and without dots; written
            // "A. B." as a record's given name is.
            Some((family, initials))
                if !initials.is_empty()
                    && initials.chars().count() <= 4
                    && initials.chars().all(char::is_uppercase) =>
            {
                let given: Vec<String> = initials.chars().map(|c| format!("{c}.")).collect();
                Name::new(&given.join(" "), family)
            }
            // No initials (a single name): kept as written.
            _ => Name::literal(&name),
        },
        _ => return None,
    };
    (!name.is_empty()).then_some(name)
}

/// PubMed's "2021 Mar 15", "2021 Mar-Apr", "2021 Spring" or "2021": the
/// year, the month when one is named in English, the day when it follows
/// a month.
fn pubmed_date(s: &str) -> Option<Date> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut words = s.split_whitespace();
    let year = words
        .next()?
        .parse::<i32>()
        .ok()
        .filter(|y| (1000..=9999).contains(y))?;
    let month = words.next().and_then(|w| {
        let w = w.get(..3)?.to_ascii_lowercase();
        let i = MONTHS.iter().position(|m| *m == w)?;
        u8::try_from(i + 1).ok()
    });
    let day = month
        .and_then(|_| words.next())
        .and_then(|w| w.parse::<u8>().ok())
        .filter(|d| (1..=31).contains(d));
    Some(Date { year, month, day })
}

/// MEDLINE shortens the last page to the digits that change ("100-9" for
/// 100 to 109); the record keeps both pages whole. Anything else (an
/// article number, "e123") stays as written.
fn full_pages(pages: &str) -> String {
    let Some((first, last)) = pages.split_once('-') else {
        return pages.to_owned();
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(first) && digits(last) && last.len() < first.len() {
        format!("{first}-{}{last}", &first[..first.len() - last.len()])
    } else {
        pages.to_owned()
    }
}

/// A Crossref person: "given" and "family", or an organisation's "name".
fn crossref_name(v: &Value) -> Option<Name> {
    let family = text(v.get("family"));
    let given = text(v.get("given"));
    let name = if family.is_empty() {
        let literal = text(v.get("name"));
        if literal.is_empty() {
            // A lone given name is still someone.
            Name::parse(&given)
        } else {
            Name::literal(&literal)
        }
    } else {
        let mut n = Name::new(&given, &family);
        n.suffix = text(v.get("suffix"));
        n
    };
    (!name.is_empty()).then_some(name)
}

/// `{"date-parts": [[2021, 3, 9]]}`, with a plausible year.
fn date_parts(v: &Value) -> Option<Date> {
    let parts = v.get("date-parts")?.as_array()?.first()?.as_array()?;
    let num = |i: usize| parts.get(i).and_then(Value::as_i64);
    let year = i32::try_from(num(0)?)
        .ok()
        .filter(|y| (1000..=9999).contains(y))?;
    let small = |i: usize| num(i).and_then(|n| u8::try_from(n).ok());
    let month = small(1).filter(|m| (1..=12).contains(m));
    let day = month
        .and_then(|_| small(2))
        .filter(|d| (1..=31).contains(d));
    Some(Date { year, month, day })
}

/// A string field, or the first of a list of them (Crossref puts titles
/// in lists).
fn first_text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Array(list)) => list
            .iter()
            .map(|x| text(Some(x)))
            .find(|t| !t.is_empty())
            .unwrap_or_default(),
        other => text(other),
    }
}

/// A field as plain text on one line: registries keep the markup of the
/// publisher's XML in titles ("<i>E. coli</i>", "&amp;"), which a record
/// shows as words.
fn text(v: Option<&Value>) -> String {
    let raw = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return String::new(),
    };
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('>').filter(|&end| is_tag(&after[..end])) {
            Some(end) => rest = &after[end + 1..],
            // "<65 years": a sign in the text, not markup.
            None => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    decode(&out)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Character references read once, left to right, so "&amp;lt;" stays
/// "&lt;": the named ones a publisher's XML uses and the numeric ones
/// ("&#946;", "&#x03B2;"). Anything else, an external entity included,
/// stays as it is written.
fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let found = after
            .char_indices()
            .take(12)
            .find(|&(_, c)| c == ';')
            .and_then(|(end, _)| reference(&after[..end]).map(|c| (end, c)));
        match found {
            Some((end, c)) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character `name` (between "&" and ";") stands for, if it is one a
/// title may hold: no NUL, no control characters but blanks.
fn reference(name: &str) -> Option<char> {
    let c = match name {
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "amp" => '&',
        "nbsp" => ' ',
        _ => {
            let num = name.strip_prefix('#')?;
            let code = match num.strip_prefix(['x', 'X']) {
                Some(hex) if !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()) => {
                    u32::from_str_radix(hex, 16).ok()?
                }
                None if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) => {
                    num.parse().ok()?
                }
                Some(_) | None => return None,
            };
            char::from_u32(code)?
        }
    };
    (!c.is_control() || c.is_whitespace()).then_some(c)
}

/// Whether `inner`, between "<" and ">", is a whole tag of the markup
/// registries keep: an HTML inline element ("i", "/sub", "span
/// class=\"x\"") or one with a namespace ("jats:italic", "mml:mi"), with
/// only quoted attributes. Never "65 years and " nor "y and z", a
/// comparison in the text.
fn is_tag(inner: &str) -> bool {
    const HTML: &[&str] = &[
        "a", "b", "br", "div", "em", "font", "i", "p", "sc", "small", "span", "strong", "sub",
        "sup", "tt", "u",
    ];
    let (closing, body) = match inner.strip_prefix('/') {
        Some(b) => (true, b),
        None => (false, inner),
    };
    let body = body.strip_suffix('/').unwrap_or(body);
    let end = body.find(char::is_whitespace).unwrap_or(body.len());
    let (name, mut attrs) = body.split_at(end);
    let mut chars = name.chars();
    let named = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'));
    let known = name.contains(':') || HTML.contains(&name.to_ascii_lowercase().as_str());
    if !named || !known || inner.contains('<') {
        return false;
    }
    // Attributes: name="value" or name='value', apart by blanks; a closing
    // tag has none.
    loop {
        attrs = attrs.trim_start();
        if attrs.is_empty() {
            return true;
        }
        if closing {
            return false;
        }
        let Some(eq) = attrs.find('=') else {
            return false;
        };
        let key = &attrs[..eq];
        if key.is_empty()
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'))
        {
            return false;
        }
        let value = &attrs[eq + 1..];
        let Some(quote) = value.chars().next().filter(|q| matches!(q, '"' | '\'')) else {
            return false;
        };
        let Some(close) = value[1..].find(quote) else {
            return false;
        };
        attrs = &value[close + 2..];
        if !attrs.is_empty() && !attrs.starts_with(char::is_whitespace) {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn crossref() -> Value {
        json!({
            "status": "ok",
            "message-type": "work",
            "message": {
                "DOI": "10.5555/Statins.2021",
                "type": "journal-article",
                "title": ["Statins and <i>stroke</i>: a trial &amp; its\n  follow-up"],
                "author": [
                    { "given": "Ana Maria", "family": "Silva", "sequence": "first" },
                    { "given": "John", "family": "King", "suffix": "Jr." },
                    { "name": "WHO Statin Group" },
                    { "affiliation": [] }
                ],
                "container-title": ["Journal of Cardiology"],
                "published-print": { "date-parts": [[2020]] },
                "issued": { "date-parts": [[2021, 3, 9]] },
                "volume": "12",
                "issue": "3",
                "page": "101-110",
                "publisher": "Cardio Press",
                "ISSN": ["1234-5678"]
            }
        })
    }

    #[test]
    fn a_crossref_work_reads_as_a_record() {
        let r = from_crossref(&crossref(), "https://doi.org/10.5555/statins.2021").unwrap();
        assert_eq!(r.title, "Statins and stroke: a trial & its follow-up");
        assert_eq!(r.authors.len(), 3, "the empty author is no one");
        assert_eq!(r.authors[0].family, "Silva");
        assert_eq!(r.authors[0].given, "Ana Maria");
        assert_eq!(r.authors[1].suffix, "Jr.");
        assert_eq!(r.authors[2].literal, "WHO Statin Group");
        assert_eq!(r.container, "Journal of Cardiology");
        assert_eq!(
            r.issued,
            Some(Date {
                year: 2021,
                month: Some(3),
                day: Some(9)
            }),
            "\"issued\" comes first"
        );
        assert_eq!(
            (r.volume.as_str(), r.issue.as_str(), r.pages.as_str()),
            ("12", "3", "101-110")
        );
        assert_eq!(r.publisher, "Cardio Press");
        assert_eq!(r.doi, "10.5555/statins.2021");
    }

    #[test]
    fn a_sign_in_a_title_is_not_taken_for_markup() {
        let mut body = crossref();
        body["message"]["title"] =
            json!(["Statins in adults <65 years and >40 kg: <jats:italic>a</jats:italic> trial"]);
        let r = from_crossref(&body, "10.5555/statins.2021").unwrap();
        assert_eq!(r.title, "Statins in adults <65 years and >40 kg: a trial");
        body["message"]["title"] = json!(["Doses of <5 mg"]);
        let r = from_crossref(&body, "10.5555/statins.2021").unwrap();
        assert_eq!(r.title, "Doses of <5 mg", "an unclosed sign keeps the rest");
    }

    /// Each Crossref title on the left reads as the one on the right.
    fn titles_read_as(cases: &[(&str, &str)]) {
        let mut body = crossref();
        for (raw, want) in cases {
            body["message"]["title"] = json!([raw]);
            let r = from_crossref(&body, "10.5555/statins.2021").unwrap();
            assert_eq!(r.title, *want, "{raw}");
        }
    }

    #[test]
    fn a_comparison_that_starts_with_a_letter_is_kept() {
        titles_read_as(&[
            ("Bounds with x<y and z>w", "Bounds with x<y and z>w"),
            ("When x<y>w holds", "When x<y>w holds"),
            // An unquoted attribute is no XML: that "tag" is text.
            ("A <b class=x>bold</b> claim", "A <b class=x>bold claim"),
            (
                "<span class=\"t\" lang='en'>A</span> <i>B</i><br/> <mml:mi>x</mml:mi>",
                "A B x",
            ),
        ]);
    }

    #[test]
    fn character_references_are_read_once() {
        titles_read_as(&[
            ("A &#x03B2;-blocker &#946; trial", "A β-blocker β trial"),
            (
                "Tom &amp; Jerry &amp;lt;3 &amp;#39;",
                "Tom & Jerry &lt;3 &#39;",
            ),
            (
                "&lt;i&gt; &quot;q&quot; it&apos;s it&#39;s",
                "<i> \"q\" it's it's",
            ),
            (
                "Kept: &foo; &#xZZ; &#0; &#x1; &#1114112; & alone",
                "Kept: &foo; &#xZZ; &#0; &#x1; &#1114112; & alone",
            ),
        ]);
    }

    #[test]
    fn a_crossref_work_without_issued_takes_the_printed_date() {
        let mut body = crossref();
        body["message"].as_object_mut().unwrap().remove("issued");
        let r = from_crossref(&body, "10.5555/statins.2021").unwrap();
        assert_eq!(r.issued, Some(Date::year(2020)));
    }

    #[test]
    fn a_reply_about_another_doi_reads_as_nothing() {
        assert!(from_crossref(&crossref(), "10.5555/statins.2022").is_none());
        let mut body = crossref();
        body["message"].as_object_mut().unwrap().remove("DOI");
        assert!(from_crossref(&body, "10.5555/statins.2021").is_none());
        let alex = json!({ "doi": "https://doi.org/10.1/other", "title": "X" });
        assert!(from_openalex(&alex, "10.1/mine").is_none());
        assert!(from_openalex(&json!({ "title": "X" }), "10.1/mine").is_none());
    }

    #[test]
    fn implausible_dates_are_left_out() {
        let mut body = crossref();
        body["message"]["issued"] = json!({ "date-parts": [[null]] });
        body["message"]["published-print"] = json!({ "date-parts": [[20210, 1]] });
        body["message"]["published-online"] = json!({ "date-parts": [[2019, 13, 40]] });
        let r = from_crossref(&body, "10.5555/statins.2021").unwrap();
        assert_eq!(
            r.issued,
            Some(Date::year(2019)),
            "a month past December is no month, and its day goes with it"
        );
    }

    #[test]
    fn an_openalex_work_reads_as_a_record() {
        let body = json!({
            "id": "https://openalex.org/W1",
            "doi": "https://doi.org/10.5555/STATINS.2021",
            "title": null,
            "display_name": "Statins and stroke",
            "publication_year": 2021,
            "publication_date": "2021-03-09",
            "authorships": [
                { "author": { "display_name": "Ana Maria da Silva" } },
                { "author": { "display_name": "" } },
                { "author": {} }
            ],
            "primary_location": {
                "source": {
                    "display_name": "Journal of Cardiology",
                    "host_organization_name": "Cardio Press"
                }
            },
            "biblio": { "volume": "12", "issue": "3", "first_page": "101", "last_page": "110" }
        });
        let r = from_openalex(&body, "10.5555/statins.2021").unwrap();
        assert_eq!(r.title, "Statins and stroke");
        assert_eq!(r.authors.len(), 1);
        assert_eq!(r.authors[0].family, "Silva");
        assert_eq!(r.authors[0].particle, "da");
        assert_eq!(r.container, "Journal of Cardiology");
        assert_eq!(r.issued.map(|d| (d.year, d.month)), Some((2021, Some(3))));
        assert_eq!(r.pages, "101–110");
        assert_eq!(r.publisher, "Cardio Press");
        assert_eq!(r.doi, "10.5555/statins.2021");
    }

    #[test]
    fn an_openalex_work_with_little_on_it_keeps_what_there_is() {
        let body = json!({
            "doi": "10.5555/x",
            "title": "Only a title",
            "publication_year": 2020,
            "primary_location": null,
            "biblio": { "first_page": "7", "last_page": "7" }
        });
        let r = from_openalex(&body, "10.5555/x").unwrap();
        assert_eq!(r.title, "Only a title");
        assert!(r.authors.is_empty());
        assert_eq!(r.container, "");
        assert_eq!(r.issued, Some(Date::year(2020)));
        assert_eq!(r.pages, "7", "one page is not a range");
    }

    /// An `esummary` reply about one invented article.
    fn pubmed_reply(pmid: &str, doc: Value) -> Value {
        json!({ "header": { "type": "esummary" }, "result": { "uids": [pmid], pmid: doc } })
    }

    #[test]
    fn pubmed_summary_fills_a_journal_article() {
        let body = pubmed_reply(
            "4242",
            json!({
                "uid": "4242",
                "title": "Sono e plant&#245;es: um estudo <i>invented</i>.",
                "authors": [
                    { "name": "Moreira CA", "authtype": "Author" },
                    { "name": "van der Lima J", "authtype": "Author" },
                    { "name": "Grupo Inventado de Estudo", "authtype": "CollectiveName" }
                ],
                "source": "Rev Inv",
                "fulljournalname": "Revista Inventada",
                "pubdate": "2019 Mar-Apr",
                "volume": "7",
                "issue": "2",
                "pages": "1188-92",
                "articleids": [
                    { "idtype": "pubmed", "value": "4242" },
                    { "idtype": "doi", "value": "10.9999/INV.42" }
                ]
            }),
        );
        let r = from_pubmed(&body, "PMID: 4242").unwrap();
        assert_eq!(r.kind, Kind::Article);
        assert_eq!(r.title, "Sono e plantões: um estudo invented");
        assert_eq!(r.authors[0], Name::new("C. A.", "Moreira"));
        assert_eq!(r.authors[1], Name::new("J.", "van der Lima"));
        assert_eq!(r.authors[2], Name::literal("Grupo Inventado de Estudo"));
        assert_eq!(r.container, "Revista Inventada");
        assert_eq!(
            r.issued,
            Some(Date {
                year: 2019,
                month: Some(3),
                day: None
            })
        );
        assert_eq!((r.volume.as_str(), r.issue.as_str()), ("7", "2"));
        assert_eq!(r.pages, "1188-1192");
        assert_eq!(r.doi, "10.9999/inv.42");
        assert_eq!(r.pmid().as_deref(), Some("4242"));
    }

    #[test]
    fn pubmed_speaks_only_for_the_pmid_asked() {
        let doc = json!({ "uid": "4242", "title": "Uma obra." });
        assert!(from_pubmed(&pubmed_reply("4242", doc.clone()), "4243").is_none());
        // A reply that names another article under the asked key.
        let mixed = pubmed_reply("4243", json!({ "uid": "4242", "title": "Outra." }));
        assert!(from_pubmed(&mixed, "4243").is_none());
        // PubMed's way of saying it has no such article.
        let missing = pubmed_reply(
            "4243",
            json!({ "uid": "4243", "error": "cannot get document summary" }),
        );
        assert!(from_pubmed(&missing, "4243").is_none());
        assert!(from_pubmed(&pubmed_reply("4242", doc), "não é pmid").is_none());
    }

    #[test]
    fn pubmed_dates_names_and_pages_read_as_far_as_they_go() {
        assert_eq!(
            pubmed_date("2021 Mar 15"),
            Some(Date {
                year: 2021,
                month: Some(3),
                day: Some(15)
            })
        );
        assert_eq!(pubmed_date("2021 Spring"), Some(Date::year(2021)));
        assert_eq!(pubmed_date("2021"), Some(Date::year(2021)));
        assert_eq!(pubmed_date("Mar 2021"), None);
        assert_eq!(pubmed_date(""), None);
        assert_eq!(full_pages("100-9"), "100-109");
        assert_eq!(full_pages("100-109"), "100-109");
        assert_eq!(full_pages("e123"), "e123");
        assert_eq!(full_pages("S12-S15"), "S12-S15");
        // A single name, with no initials, stays whole.
        assert_eq!(
            pubmed_name(&json!({ "name": "Platão", "authtype": "Author" })),
            Some(Name::literal("Platão"))
        );
        assert_eq!(
            pubmed_name(&json!({ "name": "Silva AB", "authtype": "Editor" })),
            None
        );
        // The epub date stands in when the print date says nothing.
        let body = pubmed_reply(
            "7",
            json!({ "uid": "7", "title": "T.", "pubdate": "", "epubdate": "2020 Jan 2" }),
        );
        assert_eq!(
            from_pubmed(&body, "7").unwrap().issued,
            Some(Date {
                year: 2020,
                month: Some(1),
                day: Some(2)
            })
        );
    }
}
