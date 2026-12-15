//! The pages of a PDF as pictures (phase 20, deliverable 3d), so the
//! search by meaning can find the figures of an article: a chart, a
//! photo, a diagram that the text around it never names.
//!
//! Two steps, each in its own reader process (see the crate docs), with
//! [hayro], the PDF rasterizer written in Rust that Typst already brings
//! into this reader to put PDF images in a thesis:
//!
//! - [`figure_pages`] goes through the first pages and only *looks*: a
//!   device that draws nothing counts what each page would paint. A page
//!   with a large picture, or with many lines and shapes (a chart, a
//!   diagram, a table drawn with rules), has a figure; a page of plain
//!   text does not, and is never drawn. Like leafing through a journal
//!   for the illustrations before photocopying anything.
//! - [`draw_page`] then draws one such page, with its longest side at
//!   most the size asked for, on white, and hands back the pixels (RGB,
//!   three bytes each, row after row).
//!
//! Text in one of the 14 standard PDF fonts that the file does not carry
//! is drawn with the serif and monospaced fonts this reader already
//! ships for the thesis (see `fontes/LEIAME.md`), so a page that names its
//! axes in Helvetica still shows them. Annotations (form fields, notes,
//! links) are left out, as in the reader on screen.
//!
//! Both catch their own panics: called in process (tests, tools) a file
//! that trips the rasterizer gives the same answer as one that does not
//! parse, nothing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::font::{FontData, FontQuery, Glyph, StandardFont};
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::hayro_syntax::page::Page;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, GlyphDrawMode, Image, InterpreterCache,
    InterpreterSettings, Paint, PathDrawMode, SoftMask, TransformExt, interpret_page,
};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::kurbo::{Affine, BezPath, Rect};
use hayro::{RenderCache, RenderSettings};
use zeroize::Zeroizing;

/// A picture that covers at least this share of the page is a figure
/// (a photo, a scanned chart); smaller ones are logos and icons.
const PICTURE_SHARE: f64 = 0.03;
/// A page that paints at least this many lines and shapes has a figure
/// drawn in vectors (a plot, a diagram, a ruled table). A page of text
/// paints a handful at most: a rule under the header, a box.
const SHAPES: u32 = 30;

/// The serif faces the reader ships, for text in a standard font the file
/// does not carry: regular, bold, italic, bold italic.
const SERIF: [&[u8]; 4] = [
    include_bytes!("../fontes/LibertinusSerif-Regular.otf"),
    include_bytes!("../fontes/LibertinusSerif-Bold.otf"),
    include_bytes!("../fontes/LibertinusSerif-Italic.otf"),
    include_bytes!("../fontes/LibertinusSerif-BoldItalic.otf"),
];
/// The monospaced face, for Courier.
const MONO: &[u8] = include_bytes!("../fontes/DejaVuSansMono.ttf");

/// A page drawn: its size in pixels and its RGB pixels, row after row.
/// The pixels show the person's own document, so they are wiped when the
/// picture is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePicture {
    pub width: u32,
    pub height: u32,
    pub rgb: Zeroizing<Vec<u8>>,
}

/// The numbers (from 1) of the pages, among the first `scan`, that have a
/// figure, at most `most` of them, in order. A file that does not parse
/// has none.
pub fn figure_pages(bytes: Vec<u8>, scan: u32, most: u32) -> Vec<u32> {
    catch_unwind(AssertUnwindSafe(|| find_figures(bytes, scan, most))).unwrap_or_default()
}

/// Page `number` (from 1) drawn with its longest side at most `side`
/// pixels; `None` for a page the file does not have or a file that does
/// not parse.
pub fn draw_page(bytes: Vec<u8>, number: u32, side: u32) -> Option<PagePicture> {
    catch_unwind(AssertUnwindSafe(|| draw(bytes, number, side))).ok()?
}

/// [`figure_pages`], without the catch.
fn find_figures(bytes: Vec<u8>, scan: u32, most: u32) -> Vec<u32> {
    let Ok(pdf) = Pdf::new(bytes) else {
        return Vec::new();
    };
    let settings = settings();
    let cache = InterpreterCache::new();
    let mut found = Vec::new();
    for (i, page) in pdf.pages().iter().enumerate().take(scan as usize) {
        if found.len() >= most as usize {
            break;
        }
        if has_figure(page, &cache, &settings) {
            // `i` is below `scan`, a u32.
            found.push(i as u32 + 1);
        }
    }
    found
}

/// Whether `page` paints a figure: it is read through a device that only
/// counts, so nothing is drawn and no picture is decoded.
fn has_figure<'a>(
    page: &'a Page<'a>,
    cache: &InterpreterCache<'a>,
    settings: &InterpreterSettings,
) -> bool {
    let (width, height) = page.render_dimensions();
    let area = f64::from(width) * f64::from(height);
    if !area.is_finite() || area <= 0.0 {
        return false;
    }
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, f64::from(width), f64::from(height)),
        cache,
        page.xref(),
        settings.clone(),
    );
    let mut counter = Counter::default();
    interpret_page(page, &mut context, &mut counter);
    counter.largest_picture / area >= PICTURE_SHARE || counter.shapes >= SHAPES
}

/// [`draw_page`], without the catch.
fn draw(bytes: Vec<u8>, number: u32, side: u32) -> Option<PagePicture> {
    let pdf = Pdf::new(bytes).ok()?;
    let index = usize::try_from(number.checked_sub(1)?).ok()?;
    let page = pdf.pages().get(index)?;
    let (width, height) = page.render_dimensions();
    let longest = width.max(height);
    if !longest.is_finite() || longest <= 0.0 || side == 0 {
        return None;
    }
    // The longest side becomes `side` pixels (or fewer), never zero; worked
    // out in f64 so the longest side lands on `side` exactly.
    let side = side.min(u32::from(u16::MAX));
    let scale = f64::from(side) / f64::from(longest);
    let fit = |points: f32| ((f64::from(points) * scale).floor() as u32).clamp(1, side);
    let (w, h) = (fit(width), fit(height));
    let render = RenderSettings {
        x_scale: scale as f32,
        y_scale: scale as f32,
        // Both fit a u16: they are at most `side`, held to u16::MAX above.
        width: Some(w as u16),
        height: Some(h as u16),
        bg_color: WHITE,
    };
    let pixmap = hayro::render(page, &RenderCache::new(), &settings(), &render);
    if (u32::from(pixmap.width()), u32::from(pixmap.height())) != (w, h) {
        return None;
    }
    // Premultiplied RGBA laid over white: a pixel left with some
    // transparency (there should be none, the page starts white) shows the
    // white through, as on paper.
    let rgba = pixmap.data_as_u8_slice();
    // Sized up front, so it never grows and leaves an unwiped copy behind.
    let mut rgb = Zeroizing::new(Vec::with_capacity(rgba.len() / 4 * 3));
    for px in rgba.as_chunks::<4>().0 {
        let white = 255 - px[3];
        rgb.extend_from_slice(&[
            px[0].saturating_add(white),
            px[1].saturating_add(white),
            px[2].saturating_add(white),
        ]);
    }
    Some(PagePicture {
        width: w,
        height: h,
        rgb,
    })
}

/// How the reader reads a page: the standard fonts from the ones it
/// ships, annotations left out.
fn settings() -> InterpreterSettings {
    InterpreterSettings {
        font_resolver: Arc::new(standard_font),
        render_annotations: false,
        ..InterpreterSettings::default()
    }
}

/// A font for text whose font the file does not carry: the monospaced
/// face for Courier (and for any font that says it is fixed pitch), a
/// serif face of the same weight and slant for the others, none for the
/// two symbol fonts (whose glyphs these faces do not have).
fn standard_font(query: &FontQuery) -> Option<(FontData, u32)> {
    let (mono, bold, italic) = match query {
        FontQuery::Standard(font) => {
            use StandardFont::*;
            match font {
                Symbol | ZapfDingBats => return None,
                Courier | CourierBold | CourierOblique | CourierBoldOblique => (true, false, false),
                TimesRoman | Helvetica => (false, false, false),
                TimesBold | HelveticaBold => (false, true, false),
                TimesItalic | HelveticaOblique => (false, false, true),
                TimesBoldItalic | HelveticaBoldOblique => (false, true, true),
            }
        }
        FontQuery::Fallback(f) => (f.is_fixed_pitch, f.is_bold, f.is_italic),
    };
    let data: &'static [u8] = if mono {
        MONO
    } else {
        SERIF[usize::from(bold) + 2 * usize::from(italic)]
    };
    let data: FontData = Arc::new(data);
    Some((data, 0))
}

/// A device that draws nothing and counts what a page paints: the lines
/// and shapes, and the area of the largest picture (in the page's own
/// units, squared).
#[derive(Default)]
struct Counter {
    shapes: u32,
    largest_picture: f64,
}

impl<'a> Device<'a> for Counter {
    fn set_soft_mask(&mut self, _: Option<SoftMask<'a>>) {}
    fn set_blend_mode(&mut self, _: BlendMode) {}
    fn draw_path(&mut self, _: &BezPath, _: Affine, _: &Paint<'a>, _: &PathDrawMode) {
        self.shapes = self.shapes.saturating_add(1);
    }
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    fn draw_glyph(
        &mut self,
        _: &Glyph<'a>,
        _: Affine,
        _: Affine,
        _: &Paint<'a>,
        _: &GlyphDrawMode,
    ) {
    }
    fn draw_image(&mut self, image: Image<'a, '_>, transform: Affine) {
        // `transform` takes the picture's pixels to the page, so one pixel
        // covers the determinant's size and the picture that times its
        // pixel count.
        let pixels = f64::from(image.width()) * f64::from(image.height());
        let area = transform.determinant().abs() * pixels;
        if area.is_finite() && area > self.largest_picture {
            self.largest_picture = area;
        }
    }
    fn pop_clip_path(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PDF of US Letter pages, each with `contents` as its content
    /// stream and Helvetica (not embedded) as font F1, written by hand
    /// with its cross-reference table.
    pub(crate) fn pdf_with_pages(contents: &[&str]) -> Vec<u8> {
        let n = contents.len();
        // Objects: 1 catalog, 2 page tree, 3 font, then a page and its
        // content for each page.
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            format!(
                "<< /Type /Pages /Count {n} /Kids [{}] >>",
                (0..n)
                    .map(|i| format!("{} 0 R", 4 + 2 * i))
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ];
        for (i, content) in contents.iter().enumerate() {
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * i
            ));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ));
        }
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    /// A page of plain text.
    pub(crate) const TEXT: &str = "BT /F1 12 Tf 72 720 Td (Resultados e discussao) Tj ET";
    /// A chart drawn in vectors: forty bars.
    pub(crate) fn chart() -> String {
        (0..40)
            .map(|i| format!("{} 100 8 {} re f", 72 + 12 * i, 20 + 5 * i))
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// A photo: a 2 by 2 picture stretched over 300 by 300 points.
    pub(crate) const PHOTO: &str = "q 300 0 0 300 150 250 cm BI /W 2 /H 2 /CS /RGB /BPC 8 ID \
         \u{0}\u{0}\u{0}\u{7f}\u{7f}\u{7f}\u{7f}\u{7f}\u{7f}\u{0}\u{0}\u{0} EI Q";
    /// A logo: the same picture at 20 by 20 points.
    pub(crate) const LOGO: &str = "q 20 0 0 20 72 740 cm BI /W 2 /H 2 /CS /RGB /BPC 8 ID \
         \u{0}\u{0}\u{0}\u{7f}\u{7f}\u{7f}\u{7f}\u{7f}\u{7f}\u{0}\u{0}\u{0} EI Q";

    #[test]
    fn only_pages_with_a_figure_are_picked() {
        let chart = chart();
        let pdf = pdf_with_pages(&[TEXT, &chart, LOGO, PHOTO, TEXT]);
        assert_eq!(figure_pages(pdf.clone(), 10, 10), vec![2, 4]);
        // Only the first pages are looked at, and only so many are kept.
        assert_eq!(figure_pages(pdf.clone(), 3, 10), vec![2]);
        assert_eq!(figure_pages(pdf, 10, 1), vec![2]);
    }

    /// A gray picture of `pixels` by `pixels` drawn over `points` by
    /// `points` of the page.
    fn gray_picture(pixels: u32, points: u32) -> String {
        let data = "@".repeat(usize::try_from(pixels * pixels).expect("fits"));
        format!(
            "q {points} 0 0 {points} 150 250 cm BI /W {pixels} /H {pixels} /CS /G /BPC 8 ID \
             {data} EI Q"
        )
    }

    #[test]
    fn a_picture_is_measured_on_the_page_whatever_its_pixel_count() {
        // A photo of ordinary resolution: 100 by 100 pixels over 150 by
        // 150 points, near 5% of the page.
        let photo = gray_picture(100, 150);
        // A sharp logo: 400 by 400 pixels squeezed into 20 by 20 points.
        let logo = gray_picture(400, 20);
        let pdf = pdf_with_pages(&[&logo, &photo]);
        assert_eq!(figure_pages(pdf, 10, 10), vec![2]);
    }

    #[test]
    fn garbage_has_no_figures_and_no_pages() {
        assert!(figure_pages(b"not a pdf".to_vec(), 10, 10).is_empty());
        assert_eq!(draw_page(b"not a pdf".to_vec(), 1, 100), None);
    }

    #[test]
    fn a_page_is_drawn_within_the_side_asked_for() {
        let chart = chart();
        let pdf = pdf_with_pages(&[TEXT, &chart]);
        let picture = draw_page(pdf.clone(), 2, 200).expect("drawn");
        // Letter is 612 by 792 points: the height takes the 200 pixels.
        assert_eq!((picture.width, picture.height), (154, 200));
        assert_eq!(picture.rgb.len(), 154 * 200 * 3);
        // White paper with black bars on it.
        assert!(picture.rgb.contains(&255));
        assert!(picture.rgb.as_chunks::<3>().0.contains(&[0, 0, 0]));
        // No page 0, no page past the last, no side of 0.
        assert_eq!(draw_page(pdf.clone(), 0, 200), None);
        assert_eq!(draw_page(pdf.clone(), 3, 200), None);
        assert_eq!(draw_page(pdf, 2, 0), None);
    }

    #[test]
    fn text_in_a_standard_font_the_file_lacks_is_still_drawn() {
        let page = "BT /F1 60 Tf 72 400 Td (Figura 1) Tj ET";
        let picture = draw_page(pdf_with_pages(&[page]), 1, 300).expect("drawn");
        assert!(picture.rgb.as_chunks::<3>().0.iter().any(|p| p[0] < 128));
    }
}
