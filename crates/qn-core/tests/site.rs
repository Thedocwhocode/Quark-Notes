//! Exporting notes as a site (phase 19, deliverable 2): only the text of
//! the chosen notes leaves the vault. Phrases planted everywhere else (a
//! folder's name, a comment, a suggestion, an earlier version of the text,
//! an attachment's name, a private note that is linked to) must never be
//! found in what the export gives the window.

mod common;

use common::{fresh, note_in, pdf, stretch};
use qn_core::*;

const UNPUBLISHED: &str = "uma nota não publicada";
const UNTITLED: &str = "Sem título";

#[test]
fn nothing_but_the_chosen_texts_leaves_the_vault() {
    let (_dir, mut ws) = fresh();
    let folder = ws.create_folder("PASTA-SEGREDO-71", None).unwrap();
    let private = note_in(
        &mut ws,
        None,
        "TITULO-PRIVADO-52\nCORPO-PRIVADO-19 que ninguém deve ler",
    );
    let c = note_in(&mut ws, Some(&folder.id), "Página C\nConteúdo da página C.");
    let a = note_in(
        &mut ws,
        Some(&folder.id),
        "Rascunho\nHISTORICO-SEGREDO-33 apagado depois",
    );
    ws.set_note_text(
        &a,
        &format!("Página A\nVeja [[qn:{c}]] e também [[qn:{private}]].\nTexto público."),
    )
    .unwrap();

    let at = ws.read_note(&a).unwrap().version;
    let (from, to) = stretch(&mut ws, &a, "Texto público");
    ws.comments_apply(
        &a,
        vec![CommentOp::Comment {
            id: "c1".into(),
            from,
            to,
            text: "COMENTARIO-SEGREDO-88".into(),
            seen: None,
        }],
        &at,
    )
    .unwrap();
    let at = ws.read_note(&a).unwrap().version;
    ws.comments_apply(
        &a,
        vec![CommentOp::Suggest {
            id: "s1".into(),
            from,
            to,
            text: "SUGESTAO-SEGREDO-64".into(),
            seen: None,
        }],
        &at,
    )
    .unwrap();
    ws.attach_pdf(&a, "ANEXO-SEGREDO-27.pdf", &pdf(&["PDF-SEGREDO-45"]))
        .unwrap();

    let site = ws
        .site_sources(&[a.clone(), c], UNPUBLISHED, UNTITLED)
        .unwrap();
    let all = format!("{site:?}");
    for secret in [
        "PASTA-SEGREDO-71",
        "TITULO-PRIVADO-52",
        "CORPO-PRIVADO-19",
        "HISTORICO-SEGREDO-33",
        "COMENTARIO-SEGREDO-88",
        "SUGESTAO-SEGREDO-64",
        "ANEXO-SEGREDO-27",
        "PDF-SEGREDO-45",
        private.as_str(),
        "qn:",
    ] {
        assert!(!all.contains(secret), "{secret} leaked: {all}");
    }

    assert_eq!(site.len(), 2);
    assert_eq!(site[0].file, "pagina-a.html");
    assert_eq!(site[0].title, "Página A");
    assert_eq!(site[1].file, "pagina-c.html");
    assert!(
        site[0].source.contains("[Página C](pagina-c.html)"),
        "{}",
        site[0].source
    );
    assert!(site[0].source.contains(UNPUBLISHED), "{}", site[0].source);
    assert!(site[0].source.contains("Texto público."));
}

#[test]
fn a_title_never_carries_another_notes_title() {
    let (_dir, mut ws) = fresh();
    let private = note_in(&mut ws, None, "TITULO-PRIVADO-52\nx");
    let shown = note_in(&mut ws, None, "Página B\ny");
    let a = note_in(
        &mut ws,
        None,
        &format!("Sobre [[qn:{private}]] e [[qn:{shown}]]\nz"),
    );
    let site = ws.site_sources(&[a, shown], UNPUBLISHED, UNTITLED).unwrap();
    assert!(!format!("{site:?}").contains("TITULO-PRIVADO-52"));
    // Even an exported note's title is not lent to the page that names it.
    assert_eq!(
        site[0].title,
        format!("Sobre {UNPUBLISHED} e {UNPUBLISHED}")
    );
}

#[test]
fn only_text_notes_outside_the_trash_become_pages() {
    let (_dir, mut ws) = fresh();
    let a = note_in(&mut ws, None, "A\n");
    let empty = ws.create_note(None, NoteKind::Doc).unwrap().id;
    let canvas = ws.create_note(None, NoteKind::Canvas).unwrap().id;
    let gone = note_in(&mut ws, None, "Lixo\n");
    ws.trash_note(&gone).unwrap();

    assert!(ws.site_sources(&[], UNPUBLISHED, UNTITLED).is_err());
    assert!(ws.site_sources(&[canvas], UNPUBLISHED, UNTITLED).is_err());
    assert!(ws.site_sources(&[gone], UNPUBLISHED, UNTITLED).is_err());
    let too_many = vec![a.clone(); MAX_SITE_NOTES + 1];
    // The same note asked many times is one page.
    let once = ws.site_sources(&too_many, UNPUBLISHED, UNTITLED).unwrap();
    assert_eq!(once.len(), 1);

    let site = ws.site_sources(&[a, empty], UNPUBLISHED, UNTITLED).unwrap();
    assert_eq!(site[1].title, UNTITLED);
    assert_eq!(site[1].file, "sem-titulo.html");
}
