//! Typesetting with Typst (phase 17, deliverable 2): Typst source in, PDF
//! out, run inside the same locked child process as the PDF reader.
//!
//! The source is written by the app (`qn_tese`) from the person's notes, so
//! it is not hostile the way an imported PDF can be; but Typst is a large
//! program with a scripting language, and a note's text ends up inside it.
//! Running it in the glovebox means that a flaw in Typst, or text that makes
//! it loop or eat memory, stays in the child.
//!
//! What Typst sees here is a closed world, like a sealed exam room: one
//! source file (`main.typ`), the fonts handed in with it, no other file, no
//! package, no clock (so no date in the PDF but the ones the source writes)
//! and a single worker thread, because the locked child may start no thread
//! of its own.

use std::sync::Once;

use typst::diag::{FileError, FileResult, Severity};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontStyle, FontWeight};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

/// How many error messages a failed run reports at most: the first ones say
/// what went wrong; a hundred more would only repeat it.
const MAX_ERRORS: usize = 8;

/// The world Typst compiles in: one source, the fonts handed in plus the
/// ones that ship with Typst, and nothing else.
struct ClosedWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
    main: Source,
}

impl World for ClosedWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    /// Only `main.typ` exists: an `#import` or `#include` of anything else
    /// is refused.
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    /// No file can be read: `#image`, `#read`, `#json` and the like fail.
    fn file(&self, _id: FileId) -> FileResult<Bytes> {
        Err(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.get(index).cloned()
    }

    /// No clock: `datetime.today()` gives nothing, so the same source always
    /// makes the same PDF.
    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Makes rayon (which Typst uses to lay out in parallel) run everything on
/// the calling thread: the locked child may not start threads. Called once,
/// before the first run; in a process whose pool already started (tests,
/// tools) it changes nothing.
pub fn one_thread() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rayon::ThreadPoolBuilder::new()
            .num_threads(1)
            .use_current_thread()
            .build_global();
    });
}

/// The fonts the app carries for when the one asked for is missing: the
/// text's, the formulas' and the code's (see `fontes/LEIAME.md` for why
/// these and their licences).
const BUNDLED: &[&[u8]] = &[
    include_bytes!("../fontes/LibertinusSerif-Regular.otf"),
    include_bytes!("../fontes/LibertinusSerif-Bold.otf"),
    include_bytes!("../fontes/LibertinusSerif-Italic.otf"),
    include_bytes!("../fontes/LibertinusSerif-BoldItalic.otf"),
    include_bytes!("../fontes/NewCMMath-Regular.otf"),
    include_bytes!("../fontes/DejaVuSansMono.ttf"),
];

/// Typesets `source` with `fonts` (whole font files: TrueType, OpenType or
/// collections) plus the fonts the app carries ([`BUNDLED`]), and gives back the PDF, or
/// the first error messages when Typst refuses the source. Font files that
/// do not parse are skipped. A panic inside Typst counts as a refusal. The
/// fonts are taken by value so their bytes go to Typst without a copy.
pub fn typeset(source: &str, fonts: Vec<Vec<u8>>) -> Result<crate::Typeset, String> {
    std::panic::catch_unwind(move || typeset_unguarded(source, fonts))
        .unwrap_or_else(|_| Err("o Typst parou com um erro interno".into()))
}

/// [`typeset`] without the panic guard.
fn typeset_unguarded(source: &str, fonts: Vec<Vec<u8>>) -> Result<crate::Typeset, String> {
    let mut loaded = Vec::new();
    for data in fonts {
        loaded.extend(Font::iter(Bytes::new(data)));
    }
    // A file handed in counts only when it parsed into an upright regular
    // face: a broken or bold-only set leaves the text in the app's font.
    let regular_font = loaded.iter().any(|font| {
        let variant = font.info().variant;
        variant.style == FontStyle::Normal && variant.weight == FontWeight::REGULAR
    });
    for data in BUNDLED {
        loaded.extend(Font::iter(Bytes::new(*data)));
    }
    let book = FontBook::from_fonts(&loaded);
    let path = VirtualPath::new("main.typ").map_err(|e| e.to_string())?;
    let id = RootedPath::new(VirtualRoot::Project, path).intern();
    let world = ClosedWorld {
        library: LazyHash::new(Library::default()),
        book: LazyHash::new(book),
        fonts: loaded,
        main: Source::new(id, source.to_owned()),
    };
    let document = typst::compile::<typst_layout::PagedDocument>(&world)
        .output
        .map_err(|diagnostics| {
            diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .take(MAX_ERRORS)
                .map(|d| d.message.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        })?;
    let pdf =
        typst_pdf::pdf(&document, &typst_pdf::PdfOptions::default()).map_err(|diagnostics| {
            diagnostics
                .iter()
                .take(MAX_ERRORS)
                .map(|d| d.message.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        })?;
    Ok(crate::Typeset { pdf, regular_font })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_document_comes_out_as_a_pdf() {
        let out = typeset("= Introdução\n\nTexto com $x^2$.", Vec::new()).expect("pdf");
        assert!(out.pdf.starts_with(b"%PDF-"));
        // The app's own fonts are not a font handed in.
        assert!(!out.regular_font);
    }

    #[test]
    fn the_world_is_closed_and_errors_come_back_as_text() {
        for source in [
            "#include \"outro.typ\"",
            "#image(\"/etc/passwd\")",
            "#read(\"main.typ\")",
            "#import \"@preview/pacote:1.0.0\": *",
        ] {
            let err = typeset(source, Vec::new()).expect_err(source);
            assert!(!err.is_empty(), "{source}");
        }
        assert!(typeset("#let x = ", Vec::new()).is_err());
    }

    #[test]
    fn no_date_comes_from_the_clock() {
        let err = typeset("#datetime.today().display()", Vec::new()).expect_err("no clock");
        assert!(!err.is_empty());
    }

    #[test]
    fn a_broken_font_file_is_skipped() {
        let out = typeset("Olá", vec![b"isto nao e uma fonte".to_vec()]).expect("pdf");
        assert!(out.pdf.starts_with(b"%PDF-"));
        assert!(!out.regular_font);
    }

    #[test]
    fn only_a_regular_face_handed_in_counts_as_the_font_found() {
        let regular = include_bytes!("../fontes/LibertinusSerif-Regular.otf").to_vec();
        let bold = include_bytes!("../fontes/LibertinusSerif-Bold.otf").to_vec();
        assert!(typeset("Olá", vec![regular]).expect("pdf").regular_font);
        assert!(!typeset("Olá", vec![bold]).expect("pdf").regular_font);
    }
}
