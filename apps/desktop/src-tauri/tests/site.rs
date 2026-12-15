//! "Exportar como site" (phase 19, deliverable 2) through the window's
//! command, with the real engine: the pages hold the chosen notes' text,
//! links between them as links to their pages, and nothing of a private
//! note but the fixed words that stand for it.

mod common;

use common::backend;

#[test]
fn the_engine_renders_each_page_with_its_links_rewritten() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let folder = b.create_folder("PASTA-SEGREDO-71", None).unwrap();
    let private = b.create_note(None, "doc").unwrap();
    b.set_note_text(&private.id, "TITULO-PRIVADO-52\nCORPO-PRIVADO-19")
        .unwrap();
    let c = b.create_note(Some(&folder.id), "doc").unwrap();
    b.set_note_text(&c.id, "Página C\nConteúdo da página C.")
        .unwrap();
    let a = b.create_note(Some(&folder.id), "doc").unwrap();
    b.set_note_text(
        &a.id,
        &format!(
            "Página A\n\nVeja [[qn:{}]] e também [[qn:{}]].\n\n$ x^2 $",
            c.id, private.id
        ),
    )
    .unwrap();

    let pages = b
        .site_pages(&[a.id, c.id], "uma nota não publicada", "Sem título")
        .unwrap();
    assert_eq!(pages.len(), 2);
    let all = format!(
        "{:?}",
        pages
            .iter()
            .map(|p| (&p.file, &p.title, &p.html, &p.css))
            .collect::<Vec<_>>()
    );
    for secret in [
        "PASTA-SEGREDO-71",
        "TITULO-PRIVADO-52",
        "CORPO-PRIVADO-19",
        private.id.as_str(),
    ] {
        assert!(!all.contains(secret), "{secret} leaked");
    }
    let page_a = &pages[0];
    assert_eq!(page_a.file, "pagina-a.html");
    assert!(
        page_a.html.contains("href=\"pagina-c.html\""),
        "{}",
        page_a.html
    );
    assert!(
        page_a.html.contains("uma nota não publicada"),
        "{}",
        page_a.html
    );
    // The window typesets the math from the engine's marker.
    assert!(page_a.html.contains("data-tex"), "{}", page_a.html);
}

#[test]
fn a_note_that_is_not_text_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let canvas = b.create_note(None, "canvas").unwrap();
    assert!(b.site_pages(&[canvas.id], "x", "y").is_err());
    assert!(b.site_pages(&[], "x", "y").is_err());
}

#[test]
fn a_note_the_engine_reads_with_an_error_stops_the_export() {
    let tmp = tempfile::tempdir().unwrap();
    let b = backend(tmp.path());
    let good = b.create_note(None, "doc").unwrap();
    b.set_note_text(&good.id, "Página boa\nTexto.").unwrap();
    let bad = b.create_note(None, "doc").unwrap();
    b.set_note_text(&bad.id, "Página com erro\n\n.funcaoquenaoexiste {x}")
        .unwrap();
    let e = b.site_pages(&[good.id, bad.id], "x", "y").unwrap_err();
    assert_eq!(e.code, "site_page_error");
    let shown = format!("{e:?}");
    assert!(shown.contains("Página com erro"), "{shown}");
}
