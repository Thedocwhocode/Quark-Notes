//! The reader as the app uses it: a separate program, started for each
//! file, giving the same answers as reading in process, and nothing at all
//! when it fails, is killed or answers garbage.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use qn_leitor::{Limits, Reader, TypesetError, try_draw_page, try_figure_pages};

/// The reader program cargo built for these tests.
fn reader() -> Reader {
    Reader::new(PathBuf::from(env!("CARGO_BIN_EXE_qn-leitor")))
}

/// [`padded_article`] with no padding.
fn article(text: &str) -> Vec<u8> {
    padded_article(text, 0)
}

/// A PDF written out by hand, object by object, with its cross-reference
/// table: one page printing `text`, XMP metadata with a title and a DOI,
/// a script that runs when the file opens, and a stream of `pad` bytes
/// nothing points at.
fn padded_article(text: &str, pad: usize) -> Vec<u8> {
    let xmp = "<x:xmpmeta><rdf:RDF><rdf:Description>\
        <dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Sono e glicemia</rdf:li></rdf:Alt></dc:title>\
        <prism:doi>10.5555/sono.2021</prism:doi></rdf:Description></rdf:RDF></x:xmpmeta>";
    let page = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let bodies = [
        "<< /Type /Catalog /Pages 2 0 R /Metadata 6 0 R /OpenAction 7 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_string(),
        format!("<< /Length {} >>\nstream\n{page}\nendstream", page.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!(
            "<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream",
            xmp.len()
        ),
        "<< /S /JavaScript /JS (app.alert\\('aberto'\\)) >>".to_string(),
        format!(
            "<< /Length {pad} >>\nstream\n{}\nendstream",
            "x".repeat(pad)
        ),
    ];
    pdf_of(&bodies)
}

/// A PDF of the objects `bodies` (object 1 the catalog), with its
/// cross-reference table.
fn pdf_of(bodies: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.5\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    let trailer = format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        bodies.len() + 1
    );
    out.extend_from_slice(trailer.as_bytes());
    out
}

#[test]
fn the_reader_answers_what_reading_in_process_answers() {
    let file = article("Texto do artigo sobre sono");
    let r = reader();
    let details = r.read_pdf(&file);
    assert_eq!(details, qn_cite::read_pdf(&file));
    assert_eq!(details.reference.doi, "10.5555/sono.2021");
    assert_eq!(details.reference.title, "Sono e glicemia");
    let texts = r.first_pages_texts(&file, 3, 10_000);
    assert_eq!(texts, qn_cite::first_pages_texts(&file, 3, 10_000));
    assert!(texts[0].1.contains("Texto do artigo"));
    // Cut short, the text still comes back as the in-process reader cuts it.
    assert_eq!(
        r.first_pages_texts(&file, 3, 7),
        qn_cite::first_pages_texts(&file, 3, 7)
    );
    assert!(!r.first_pages_texts(&file, 3, 7).is_empty());
    let copy = r.first_pages_pdf(&file, u32::MAX).expect("a clean copy");
    assert_eq!(Some(copy.clone()), qn_cite::clean_pdf(&file));
    assert!(!String::from_utf8_lossy(&copy).contains("JavaScript"));
}

#[test]
fn a_file_that_is_no_pdf_gives_what_it_gives_in_process() {
    let r = reader();
    // An answer, not a failure: the reader ran and found nothing.
    assert_eq!(
        r.try_read_pdf(b"not a pdf"),
        Some(qn_cite::PdfDetails::default())
    );
    // And the same as reading in process.
    assert_eq!(
        r.try_read_pdf(b"not a pdf"),
        Some(qn_cite::read_pdf(b"not a pdf"))
    );
    assert_eq!(r.try_first_pages_texts(b"not a pdf", 2, 100), Some(vec![]));
    assert_eq!(r.first_pages_pdf(b"not a pdf", 2), None);
}

#[test]
fn a_reader_out_of_memory_gives_nothing_and_the_app_lives_on() {
    // A 24 MB file: more than the reader may hold with this little address
    // space, so it dies on the way in, as it would on a file built to
    // blow up in memory.
    let file = padded_article("Texto do artigo sobre sono", 24 * 1024 * 1024);
    // Only on Linux is the memory limit known to hold (on macOS it depends
    // on the version and is untested; Windows has none), so only there must
    // the starved reader fail.
    #[cfg(target_os = "linux")]
    {
        let starved = reader().with_limits(Limits {
            memory: 4 * 1024 * 1024,
            cpu_secs: 5,
            wall: Duration::from_secs(10),
        });
        assert_eq!(starved.try_read_pdf(&file), None);
        assert_eq!(starved.read_pdf(&file), qn_cite::PdfDetails::default());
        assert_eq!(starved.try_first_pages_texts(&file, 3, 10_000), None);
        assert_eq!(starved.first_pages_pdf(&file, u32::MAX), None);
    }
    // With the usual limits the same file reads: it was the limit.
    assert!(!reader().first_pages_texts(&file, 1, 100).is_empty());
    assert!(reader().first_pages_pdf(&file, 1).is_some());
}

#[test]
fn a_reader_past_its_time_is_killed_and_gives_nothing() {
    let file = article("Texto do artigo sobre sono");
    let hurried = reader().with_limits(Limits {
        wall: Duration::ZERO,
        ..Limits::for_input(file.len())
    });
    assert_eq!(hurried.first_pages_pdf(&file, u32::MAX), None);
    assert!(hurried.first_pages_texts(&file, 3, 10_000).is_empty());
}

#[test]
fn a_program_that_is_no_reader_or_is_missing_gives_nothing() {
    let file = article("Texto do artigo sobre sono");
    // `echo` prints its arguments and exits well: garbage for a reply.
    let echo = Reader::new(PathBuf::from("/bin/echo"));
    assert_eq!(echo.try_read_pdf(&file), None);
    assert_eq!(echo.read_pdf(&file), qn_cite::PdfDetails::default());
    assert_eq!(echo.first_pages_pdf(&file, u32::MAX), None);
    let missing = Reader::new(PathBuf::from("/nao/existe/qn-leitor"));
    assert_eq!(missing.try_first_pages_texts(&file, 3, 10_000), None);
    assert!(missing.first_pages_texts(&file, 3, 10_000).is_empty());
}

/// A source that uses what a thesis does: numbered headings, an outline
/// with page numbers, pt-BR hyphenation, an equation and many pages.
fn thesis_source() -> String {
    let mut source = String::from(
        "#set page(paper: \"a4\", margin: (top: 3cm, left: 3cm, right: 2cm, bottom: 2cm))\n\
         #set text(lang: \"pt\", region: \"br\", size: 12pt)\n\
         #set par(justify: true)\n#set heading(numbering: \"1.1\")\n\
         #outline(title: [SUMÁRIO])\n",
    );
    for chapter in 1..=12 {
        let _ = writeln!(
            source,
            "#pagebreak(weak: true)\n= Capítulo {chapter}\n$ x^2 + y^2 = z^2 $\n#lorem(400)"
        );
    }
    source
}

#[test]
fn the_typesetter_lays_out_a_thesis_inside_the_locked_child() {
    // On Linux this runs under seccomp and Landlock: Typst must lay out the
    // whole document on one thread, with no file, socket or new process.
    let out = reader().typeset(&thesis_source(), &[]).expect("pdf");
    let pdf = out.pdf;
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(!out.regular_font);
    // Every page holds text, so the pages with text are all the pages.
    let pages = qn_cite::first_pages_texts(&pdf, 1000, usize::MAX).len();
    assert!(pages >= 13, "only {pages} pages");
}

#[test]
fn the_typesetter_reports_what_typst_refuses_and_fails_without_crashing_the_app() {
    match reader().typeset("#image(\"/etc/hostname\")", &[]) {
        Err(TypesetError::Refused(message)) => assert!(!message.is_empty()),
        other => panic!("expected a refusal, got {other:?}"),
    }
    // A source that would loop for hours is stopped by the clock (Typst
    // stops a `while` itself, so this loops over long arrays instead).
    let hurried = reader().with_limits(Limits {
        cpu_secs: 2,
        wall: Duration::from_secs(5),
        ..Limits::for_typesetting(0)
    });
    assert_eq!(
        hurried.typeset(
            "#for i in range(100000) { for j in range(100000) { } }",
            &[]
        ),
        Err(TypesetError::Failed)
    );
    // The child says whether the regular face handed in loaded: a broken
    // file is not the font found.
    let regular = include_bytes!("../fontes/LibertinusSerif-Regular.otf").to_vec();
    let found = reader().typeset("Olá", &[regular]).expect("pdf");
    assert!(found.regular_font);
    let broken = reader()
        .typeset("Olá", &[b"isto nao e uma fonte".to_vec()])
        .expect("pdf");
    assert!(!broken.regular_font);
    let echo = Reader::new(PathBuf::from("/bin/echo"));
    assert_eq!(echo.typeset("Olá", &[]), Err(TypesetError::Failed));
}

/// Two A4 pages: one of text, one with a chart of forty bars.
fn article_with_a_chart() -> Vec<u8> {
    let text = "BT /F1 12 Tf 72 720 Td (Metodos) Tj ET".to_string();
    let chart = (0..40)
        .map(|i| format!("{} 100 8 {} re f", 72 + 12 * i, 20 + 5 * i))
        .collect::<Vec<_>>()
        .join("\n");
    let page = |content: usize| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents {content} 0 R \
             /Resources << /Font << /F1 7 0 R >> >> >>"
        )
    };
    let stream = |body: &str| format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len());
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
        page(5),
        page(6),
        stream(&text),
        stream(&chart),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ])
}

#[test]
fn the_locked_reader_finds_and_draws_the_pages_with_figures() {
    let file = article_with_a_chart();
    let r = reader();
    // The same answers as in process (no reader installed in this test).
    assert_eq!(r.try_figure_pages(&file, 10, 10), Some(vec![2]));
    assert_eq!(try_figure_pages(&file, 10, 10), Some(vec![2]));
    let drawn = r
        .try_draw_page(&file, 2, 256)
        .flatten()
        .expect("drawn in the child");
    assert_eq!(Some(Some(drawn.clone())), try_draw_page(&file, 2, 256));
    // A4 is 595 by 842 points: the height takes the 256 pixels.
    assert_eq!((drawn.width, drawn.height), (180, 256));
    assert!(drawn.rgb.as_chunks::<3>().0.contains(&[0, 0, 0]));
    // A page the file does not have, and a file that is no PDF.
    assert_eq!(r.try_draw_page(&file, 3, 256), Some(None));
    assert_eq!(r.try_figure_pages(b"not a pdf", 10, 10), Some(Vec::new()));
}
