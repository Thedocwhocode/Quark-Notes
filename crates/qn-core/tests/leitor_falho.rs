//! A PDF the isolated reader fails on (here: the reader program is
//! missing) is refused and nothing is kept, so trying again reads it again;
//! its passages come back as "unknown", not as "none".
//!
//! A test binary of its own: naming the reader is for the whole process.

mod common;

use common::{fresh, note, pdf};
use qn_core::*;

#[test]
fn a_failed_reader_keeps_nothing_and_says_so() {
    qn_leitor::use_helper("/nao/existe/qn-leitor".into());
    let (_dir, mut ws) = fresh();
    let id = note(&mut ws, "Artigo sobre sono");
    let file = pdf(&["Texto do artigo sobre sono"]);
    assert!(matches!(
        ws.attach_pdf(&id, "artigo.pdf", &file),
        Err(CoreError::Attachment(AttachmentError::ReaderFailed))
    ));
    assert!(matches!(
        ws.add_pdf(None, "artigo.pdf", &file),
        Err(CoreError::Attachment(AttachmentError::ReaderFailed))
    ));
    assert!(ws.attachments(&id).unwrap().is_empty());
    assert_eq!(pdf_passages(&file), None);
    // Its figures too: unknown, so the file is set aside, not marked read.
    assert_eq!(pdf_figure_pictures(&file), None);
}
