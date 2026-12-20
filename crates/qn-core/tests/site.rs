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
        .site_sources(&[a.clone(), c], UNPUBLISHED, UNTITLED, true)
        .unwrap()
        .pages;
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
    let site = ws
        .site_sources(&[a, shown], UNPUBLISHED, UNTITLED, true)
        .unwrap()
        .pages;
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

    assert!(ws.site_sources(&[], UNPUBLISHED, UNTITLED, true).is_err());
    assert!(
        ws.site_sources(&[canvas], UNPUBLISHED, UNTITLED, true)
            .is_err()
    );
    assert!(
        ws.site_sources(&[gone], UNPUBLISHED, UNTITLED, true)
            .is_err()
    );
    let too_many = vec![a.clone(); MAX_SITE_NOTES + 1];
    // The same note asked many times is one page.
    let once = ws
        .site_sources(&too_many, UNPUBLISHED, UNTITLED, true)
        .unwrap();
    assert_eq!(once.pages.len(), 1);

    let site = ws
        .site_sources(&[a, empty], UNPUBLISHED, UNTITLED, true)
        .unwrap()
        .pages;
    assert_eq!(site[1].title, UNTITLED);
    assert_eq!(site[1].file, "sem-titulo.html");
}

/// A sensitive note (phase 20, 8b2b) gets a page only when the person asks
/// for it: otherwise it is listed apart, never read, and a link to it reads
/// as one to any other note left out, so neither its words nor its title
/// reach the site. A note in a marked folder counts too.
#[test]
fn a_sensitive_note_stays_out_of_the_site_unless_asked_for() {
    let (_dir, mut ws) = fresh();
    let secret = note_in(&mut ws, None, "TITULO-SENSIVEL-31\nCORPO-SENSIVEL-47");
    ws.set_note_sensitive(&secret, true).unwrap();
    let folder = ws.create_folder("Pacientes", None).unwrap();
    let filed = note_in(&mut ws, Some(&folder.id), "Caso\nCORPO-PASTA-58");
    ws.set_folder_sensitive(&folder.id, true).unwrap();
    let a = note_in(
        &mut ws,
        None,
        &format!("Página A\nVeja [[qn:{secret}]].\nTexto público."),
    );
    let ids = [secret.clone(), a, filed.clone()];

    let site = ws.site_sources(&ids, UNPUBLISHED, UNTITLED, false).unwrap();
    assert_eq!(site.left_out, vec![secret.clone(), filed]);
    assert_eq!(site.pages.len(), 1);
    let all = format!("{:?}", site.pages);
    for leak in [
        "TITULO-SENSIVEL-31",
        "CORPO-SENSIVEL-47",
        "CORPO-PASTA-58",
        "qn:",
    ] {
        assert!(!all.contains(leak), "{leak} leaked: {all}");
    }
    assert!(site.pages[0].source.contains(UNPUBLISHED), "{all}");

    // Asked for, it is a page like any other, and the link reaches it.
    let asked = ws.site_sources(&ids, UNPUBLISHED, UNTITLED, true).unwrap();
    assert!(asked.left_out.is_empty());
    assert_eq!(asked.pages.len(), 3);
    assert!(
        asked.pages[1].source.contains("(titulo-sensivel-31.html)"),
        "{}",
        asked.pages[1].source
    );
    // Only sensitive notes chosen: no page, all listed apart.
    let none = ws
        .site_sources(std::slice::from_ref(&secret), UNPUBLISHED, UNTITLED, false)
        .unwrap();
    assert_eq!((none.pages.len(), none.left_out.len()), (0, 1));
}
