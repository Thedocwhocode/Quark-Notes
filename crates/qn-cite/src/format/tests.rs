//! The ABNT style checked type by type against examples of our own (the
//! works, people and numbers below are invented), plus the safety of the
//! HTML output and of user styles.

use serde_json::{Value, json};

use super::*;
use crate::{Date, Kind, Name};

/// A publication date.
fn date(year: i32, month: Option<u8>, day: Option<u8>) -> Date {
    Date { year, month, day }
}

/// The extra CSL fields of a record, from (key, value) pairs.
fn extra(pairs: &[(&str, Value)]) -> Map<String, Value> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

/// A journal article by two people, with month and DOI.
fn article() -> Reference {
    Reference {
        id: "lima2021".into(),
        kind: Kind::Article,
        title: "Sono e memória em residentes: um estudo de coorte".into(),
        authors: vec![Name::new("Ana Paula", "Lima"), Name::new("Bruno", "Costa")],
        container: "Revista Exemplo de Medicina".into(),
        issued: Some(date(2021, Some(3), None)),
        volume: "12".into(),
        issue: "3".into(),
        pages: "101-110".into(),
        doi: "10.5555/rem.2021.12".into(),
        place: "São Paulo".into(),
        ..Reference::default()
    }
}

/// A book in its third edition, with a subtitle.
fn book() -> Reference {
    Reference {
        id: "souza2019".into(),
        kind: Kind::Book,
        title: "Fisiologia do plantão: guia prático".into(),
        authors: vec![Name::new("Carla", "Souza")],
        issued: Some(date(2019, None, None)),
        publisher: "Editora Exemplo".into(),
        place: "Curitiba".into(),
        extra: extra(&[("edition", json!("3"))]),
        ..Reference::default()
    }
}

/// A chapter in a book an editor organized.
fn chapter() -> Reference {
    Reference {
        id: "melo2020".into(),
        kind: Kind::Chapter,
        title: "Triagem na emergência".into(),
        authors: vec![Name::new("Diego", "Melo")],
        editors: vec![Name::new("Elisa", "Ramos")],
        container: "Manual de pronto-socorro".into(),
        issued: Some(date(2020, None, None)),
        publisher: "Editora Exemplo".into(),
        place: "Recife".into(),
        pages: "45-60".into(),
        ..Reference::default()
    }
}

/// A doctoral thesis.
fn thesis() -> Reference {
    Reference {
        id: "nunes2018".into(),
        kind: Kind::Thesis,
        title: "Fadiga em equipes noturnas".into(),
        authors: vec![Name::new("Fábio", "Nunes")],
        issued: Some(date(2018, None, None)),
        publisher: "Universidade Exemplo".into(),
        place: "Belo Horizonte".into(),
        extra: extra(&[("genre", json!("Tese (Doutorado em Ciências da Saúde)"))]),
        ..Reference::default()
    }
}

/// A web page with its access date.
fn webpage() -> Reference {
    Reference {
        id: "portal2022".into(),
        kind: Kind::Webpage,
        title: "Como organizar notas de estudo".into(),
        authors: vec![Name::new("Gabriela", "Pires")],
        issued: Some(date(2022, None, None)),
        url: "https://exemplo.org/notas".into(),
        extra: extra(&[("accessed", json!({"date-parts": [[2024, 5, 10]]}))]),
        ..Reference::default()
    }
}

/// A technical standard entered by its organization.
fn standard() -> Reference {
    Reference {
        id: "aen2021".into(),
        kind: Kind::Other("standard".into()),
        title: "AEN 123: notas de laboratório: organização".into(),
        authors: vec![Name::literal("Associação Exemplo de Normas")],
        issued: Some(date(2021, None, None)),
        publisher: "AEN".into(),
        place: "São Paulo".into(),
        ..Reference::default()
    }
}

/// A law published in the official gazette.
fn law() -> Reference {
    Reference {
        id: "lei2020".into(),
        kind: Kind::Other("legislation".into()),
        title: "Lei nº 99.999, de 2 de março de 2020".into(),
        authors: vec![Name::literal("Brasil")],
        abstract_: "Dispõe sobre o registro de notas de plantão".into(),
        container: "Diário Oficial da União".into(),
        issued: Some(date(2020, Some(3), Some(3))),
        place: "Brasília, DF".into(),
        extra: extra(&[("section", json!("seção 1"))]),
        pages: "1".into(),
        ..Reference::default()
    }
}

/// The one list entry the ABNT style writes for a record.
fn entry(r: Reference) -> Entry {
    let mut list = bibliography(&Style::abnt(), &[r]).expect("formats");
    assert_eq!(list.len(), 1);
    list.remove(0)
}

/// The list entry for one record, as plain text and HTML.
fn one(r: Reference) -> (String, String) {
    let e = entry(r);
    (e.formatted.text, e.formatted.html)
}

#[test]
fn the_built_in_style_parses() {
    assert_eq!(Style::abnt().title(), "ABNT (Quark Notes)");
}

#[test]
fn article_highlights_the_journal() {
    let (text, html) = one(article());
    assert_eq!(
        text,
        "LIMA, Ana Paula; COSTA, Bruno. Sono e memória em residentes: um estudo de coorte. \
         Revista Exemplo de Medicina, São Paulo, v. 12, n. 3, p. 101-110, mar. 2021. \
         DOI: 10.5555/rem.2021.12."
    );
    assert!(html.contains("<b>Revista Exemplo de Medicina</b>, São Paulo"));
    assert!(html.contains("<a href=\"https://doi.org/10.5555/rem.2021.12\">"));
}

#[test]
fn book_highlights_only_the_main_title() {
    let (text, html) = one(book());
    assert_eq!(
        text,
        "SOUZA, Carla. Fisiologia do plantão: guia prático. 3. ed. Curitiba: Editora Exemplo, 2019."
    );
    assert!(html.contains("<b>Fisiologia do plantão</b>: guia prático."));
}

#[test]
fn first_edition_is_left_out() {
    let mut r = book();
    r.extra.insert("edition".into(), json!("1"));
    assert_eq!(
        one(r).0,
        "SOUZA, Carla. Fisiologia do plantão: guia prático. Curitiba: Editora Exemplo, 2019."
    );
}

#[test]
fn chapter_names_the_book_after_in() {
    let (text, html) = one(chapter());
    assert_eq!(
        text,
        "MELO, Diego. Triagem na emergência. In: RAMOS, Elisa (org.). Manual de pronto-socorro. \
         Recife: Editora Exemplo, 2020. p. 45-60."
    );
    assert!(html.contains("<b>Manual de pronto-socorro</b>"));
    assert!(!html.contains("<b>Triagem"));
}

#[test]
fn thesis_gives_kind_school_and_place() {
    assert_eq!(
        one(thesis()).0,
        "NUNES, Fábio. Fadiga em equipes noturnas. 2018. Tese (Doutorado em Ciências da Saúde) – \
         Universidade Exemplo, Belo Horizonte, 2018."
    );
}

#[test]
fn webpage_gives_address_and_access_date() {
    assert_eq!(
        one(webpage()).0,
        "PIRES, Gabriela. Como organizar notas de estudo. 2022. Disponível em: \
         https://exemplo.org/notas. Acesso em: 10 maio 2024."
    );
}

#[test]
fn standard_is_entered_by_its_organization_in_capitals() {
    let (text, html) = one(standard());
    assert_eq!(
        text,
        "ASSOCIAÇÃO EXEMPLO DE NORMAS. AEN 123: notas de laboratório: organização. \
         São Paulo: AEN, 2021."
    );
    assert!(html.contains("<b>AEN 123</b>: notas de laboratório"));
}

#[test]
fn law_gives_summary_and_official_gazette() {
    let (text, html) = one(law());
    assert_eq!(
        text,
        "BRASIL. Lei nº 99.999, de 2 de março de 2020. Dispõe sobre o registro de notas de \
         plantão. Diário Oficial da União: seção 1, Brasília, DF, p. 1, 3 mar. 2020."
    );
    assert!(html.contains("<b>Diário Oficial da União</b>: seção 1"));
}

/// A book with no author or editor, entered by its title.
fn untitled() -> Reference {
    Reference {
        id: "anon2015".into(),
        kind: Kind::Book,
        title: "O peso das notas: memória clínica".into(),
        issued: Some(date(2015, None, None)),
        publisher: "Editora Exemplo".into(),
        place: "Natal".into(),
        ..Reference::default()
    }
}

#[test]
fn work_without_author_is_entered_by_title() {
    let (text, html) = one(untitled());
    assert_eq!(
        text,
        "O PESO das notas: memória clínica. Natal: Editora Exemplo, 2015."
    );
    assert!(
        !html.contains("<b>"),
        "the title stands for the author and is not highlighted"
    );
    let r = untitled();
    let c = citation(
        &Style::abnt(),
        &[Cite {
            reference: &r,
            page: None,
        }],
    )
    .expect("cites");
    assert_eq!(c.text, "(O peso..., 2015)");
}

#[test]
fn four_or_more_authors_become_et_al() {
    let r = Reference {
        authors: vec![
            Name::new("Ana", "Alves"),
            Name::new("Beto", "Braga"),
            Name::new("Caio", "Cruz"),
            Name::new("Dora", "Dias"),
        ],
        ..article()
    };
    assert!(one(r.clone()).0.starts_with("ALVES, Ana et al. Sono"));
    let c = citation(
        &Style::abnt(),
        &[Cite {
            reference: &r,
            page: None,
        }],
    )
    .expect("cites");
    assert_eq!(c.text, "(Alves et al., 2021)");
}

#[test]
fn unknown_place_publisher_and_date_are_marked() {
    let r = Reference {
        issued: None,
        publisher: String::new(),
        place: String::new(),
        ..book()
    };
    assert_eq!(
        one(r).0,
        "SOUZA, Carla. Fisiologia do plantão: guia prático. 3. ed. [S. l.: s. n.], [s. d.]."
    );
}

#[test]
fn citation_keeps_names_in_normal_case_and_pages_as_typed() {
    let (a, b, l) = (article(), book(), law());
    let c = citation(
        &Style::abnt(),
        &[
            Cite {
                reference: &a,
                page: Some("15-17"),
            },
            Cite {
                reference: &b,
                page: Some("  "),
            },
            Cite {
                reference: &l,
                page: None,
            },
        ],
    )
    .expect("cites");
    assert_eq!(
        c.text,
        "(Brasil, 2020; Lima; Costa, 2021, p. 15-17; Souza, 2019)"
    );
    assert_eq!(c.html, c.text);
}

#[test]
fn same_author_and_year_get_letters() {
    let a = article();
    let b = Reference {
        id: "lima2021b".into(),
        title: "Outro estudo".into(),
        ..article()
    };
    let c = citation(
        &Style::abnt(),
        &[
            Cite {
                reference: &a,
                page: None,
            },
            Cite {
                reference: &b,
                page: None,
            },
        ],
    )
    .expect("cites");
    // ABNT would join the years with ", "; see the note in abnt.csl.
    assert_eq!(c.text, "(Lima; Costa, 2021a; 2021b)");
}

#[test]
fn a_document_letters_works_alike_in_the_text_and_in_the_list() {
    // Cited in separate marks, the two works of Lima of 2021 still get
    // their letters, the same ones the list gives them; a work without
    // author keeps its short title in the mark and its capitals in the list.
    let a = article();
    let b = Reference {
        id: "lima2021b".into(),
        title: "Outro estudo".into(),
        ..article()
    };
    let anon = untitled();
    let doc = document(&Style::abnt(), &[vec![&a], vec![&b, &anon], vec![&a]]).expect("formats");
    let marks: Vec<&str> = doc.marks.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(
        marks,
        [
            "(Lima; Costa, 2021a)",
            "(Lima; Costa, 2021b; O peso..., 2015)",
            "(Lima; Costa, 2021a)"
        ]
    );
    let list: Vec<&str> = doc.list.iter().map(|e| e.formatted.text.as_str()).collect();
    assert_eq!(list.len(), 3, "{list:?}");
    assert!(
        list.iter().any(|e| e.starts_with("O PESO das notas")),
        "{list:?}"
    );
    assert!(
        list.iter()
            .filter(|e| e.contains("2021a") || e.contains("2021b"))
            .count()
            == 2,
        "{list:?}"
    );
}

#[test]
fn list_is_sorted_by_author_and_lists_each_record_once() {
    let list =
        bibliography(&Style::abnt(), &[webpage(), article(), book(), article()]).expect("formats");
    let keys: Vec<&str> = list.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["lima2021", "portal2022", "souza2019"]);
    assert!(list[0].formatted.text.starts_with("LIMA"));
}

#[test]
fn html_escapes_text_and_links_only_web_addresses() {
    let r = Reference {
        title: "<script>alert(1)</script> & \"x\" 'y'".into(),
        url: "javascript:alert(1)".into(),
        ..webpage()
    };
    let (text, html) = one(r);
    assert!(text.contains("<script>alert(1)</script> & \"x\" 'y'"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;x&quot; &#39;y&#39;"));
    assert!(!html.contains("<script"));
    assert!(
        !html.contains("href=\"javascript"),
        "only http(s) addresses become links"
    );
}

#[test]
fn a_date_range_keeps_its_first_day() {
    let mut r = webpage();
    r.extra.insert(
        "accessed".into(),
        json!({"date-parts": [[2024, 5, 10], [2024, 6, 1]]}),
    );
    assert!(one(r).0.ends_with("Acesso em: 10 maio 2024."));
}

#[test]
fn an_unreadable_date_is_dropped_not_fatal() {
    for bad in [
        json!({"date-parts": [[]]}),
        json!({"date-parts": [[2024, 0, 40]]}),
        json!({"date-parts": [[2023, 2, 29]]}),
        json!({"raw": "2024-25-01"}),
        json!({"literal": "sem data"}),
    ] {
        let mut r = webpage();
        r.extra.insert("accessed".into(), bad.clone());
        let (text, _) = one(r);
        assert!(
            text.ends_with("Disponível em: https://exemplo.org/notas."),
            "{bad}: {text}"
        );
    }
}

#[test]
fn a_raw_date_and_a_leap_day_are_read() {
    let mut r = webpage();
    r.extra
        .insert("accessed".into(), json!({"raw": "2024-02-29/2024-03-01"}));
    assert!(one(r).0.ends_with("Acesso em: 29 fev. 2024."));
}

#[test]
fn a_literal_publication_date_gives_no_date_mark() {
    let r = Reference {
        issued: None,
        extra: extra(&[
            ("edition", json!("3")),
            ("issued", json!({"literal": "no prelo"})),
        ]),
        ..book()
    };
    assert_eq!(
        one(r).0,
        "SOUZA, Carla. Fisiologia do plantão: guia prático. 3. ed. Curitiba: Editora Exemplo, [s. d.]."
    );
}

#[test]
fn an_extension_object_does_not_cost_the_entry() {
    let mut r = book();
    r.extra.insert("custom".into(), json!({"a": 1}));
    r.extra.insert("flag".into(), json!(true));
    assert_eq!(one(r).0, one(book()).0);
}

#[test]
fn a_work_without_author_files_under_its_title() {
    let alves = Reference {
        id: "alves2018".into(),
        authors: vec![Name::new("Ana", "Alves")],
        ..book()
    };
    let zoo = Reference {
        id: "zoo2010".into(),
        title: "Zoologia".into(),
        ..untitled()
    };
    let anat = Reference {
        id: "anat2011".into(),
        title: "Anatomia".into(),
        ..untitled()
    };
    let list = bibliography(&Style::abnt(), &[zoo, alves, anat]).expect("formats");
    let keys: Vec<&str> = list.iter().map(|e| e.key.as_str()).collect();
    assert_eq!(keys, ["alves2018", "anat2011", "zoo2010"]);
}

#[test]
fn title_lead_keeps_an_article_with_its_word() {
    assert_eq!(title_lead("O peso das notas"), ("O peso", " das notas"));
    assert_eq!(title_lead("Notas de plantão"), ("Notas", " de plantão"));
    assert_eq!(title_lead("Uma"), ("Uma", ""));
    assert_eq!(title_lead("  Ética médica"), ("Ética", " médica"));
}

/// A minimal independent style of our own, to check user styles are taken.
const PLAIN_STYLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
  <info><title>Teste simples</title><id>teste</id><updated>2026-01-01T00:00:00+00:00</updated></info>
  <citation><layout prefix="[" suffix="]"><text variable="title"/></layout></citation>
  <bibliography><layout><text variable="title"/></layout></bibliography>
</style>"#;

#[test]
fn a_user_style_formats_without_the_abnt_preparation() {
    let style = Style::from_csl(PLAIN_STYLE).expect("independent style");
    assert_eq!(style.title(), "Teste simples");
    let list = bibliography(&style, &[book()]).expect("formats");
    assert_eq!(
        list[0].formatted.text,
        "Fisiologia do plantão: guia prático"
    );
    let b = book();
    let c = citation(
        &style,
        &[Cite {
            reference: &b,
            page: None,
        }],
    )
    .expect("cites");
    assert_eq!(c.text, "[Fisiologia do plantão: guia prático]");
}

#[test]
fn dependent_too_large_and_broken_styles_are_refused() {
    let dependent = r#"<?xml version="1.0" encoding="utf-8"?>
<style xmlns="http://purl.org/net/xbiblio/csl" class="in-text" version="1.0">
  <info><title>Dep</title><id>dep</id>
    <link href="http://www.zotero.org/styles/apa" rel="independent-parent"/>
    <updated>2026-01-01T00:00:00+00:00</updated></info>
</style>"#;
    assert_eq!(
        Style::from_csl(dependent).err(),
        Some(FormatError::DependentStyle)
    );
    let big = " ".repeat(MAX_STYLE_BYTES + 1);
    assert_eq!(
        Style::from_csl(&big).err(),
        Some(FormatError::StyleTooLarge)
    );
    assert!(matches!(
        Style::from_csl("<not-csl/>"),
        Err(FormatError::BadStyle(_))
    ));
    assert!(matches!(
        Style::from_csl("não é xml"),
        Err(FormatError::BadStyle(_))
    ));
}

#[test]
fn runs_carry_the_look_and_join_like_neighbours() {
    let e = entry(book());
    let bold: Vec<&str> = e
        .formatted
        .runs
        .iter()
        .filter(|r| r.bold)
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(bold, ["Fisiologia do plantão"]);
    // Plain neighbours are one run: "SOUZA, Carla. " then the bold title, then the rest.
    assert_eq!(e.formatted.runs.len(), 3);
    let (text, html) = one(article());
    let runs = entry(article()).formatted.runs;
    assert_eq!(
        runs.iter().map(|r| r.text.as_str()).collect::<String>(),
        text
    );
    let link = runs.iter().find_map(|r| r.link.as_deref());
    assert_eq!(link, Some("https://doi.org/10.5555/rem.2021.12"));
    assert!(html.contains("<b>Revista"));
}

#[test]
fn a_style_with_a_crowded_tag_is_refused_before_parsing() {
    let attrs: String = (0..=MAX_STYLE_ATTRIBUTES)
        .map(|i| format!(" a{i}=\"x\""))
        .collect();
    let crowded = PLAIN_STYLE.replacen("<citation>", &format!("<citation{attrs}>"), 1);
    assert_eq!(
        Style::from_csl(&crowded).err(),
        Some(FormatError::TooManyAttributes)
    );
    // Namespace declarations are attributes too.
    let spaces: String = (0..=MAX_STYLE_ATTRIBUTES)
        .map(|i| format!(" xmlns:n{i}=\"u\""))
        .collect();
    let crowded = PLAIN_STYLE.replacen("<info>", &format!("<info{spaces}>"), 1);
    assert_eq!(
        Style::from_csl(&crowded).err(),
        Some(FormatError::TooManyAttributes)
    );
}

#[test]
fn attribute_count_ignores_quotes_comments_and_cdata() {
    assert_eq!(most_attributes(r#"<a x="1=2" y='3'>t=u</a>"#), 2);
    assert_eq!(most_attributes("<!-- a=1 b=2 c=3 --><a/>"), 0);
    assert_eq!(most_attributes("<a><![CDATA[ <b x=1 y=2> ]]></a>"), 0);
    assert_eq!(most_attributes("<!-- never closed a=1 b=2"), 0);
    // A quote inside a processing instruction must not hide the tag after it.
    assert_eq!(most_attributes("<?probe '?><a x=\"1\" y=\"2\"/>"), 2);
    // The built-in style stays well under the limit.
    assert!(most_attributes(ABNT_XML) <= MAX_STYLE_ATTRIBUTES);
}
