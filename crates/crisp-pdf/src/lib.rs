//! Reads PDF files for the viewer. One copy of this module holds one file; when a file makes it hang
//! or fail, the viewer throws the whole copy away.

mod fonts;
mod host;
pub mod links;
mod symbols;
pub mod text;

use hayro::hayro_interpret::{Context, InterpreterCache, InterpreterSettings, RenderContent, interpret_page};
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::{Affine, Rect};
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit, color::palette::css::WHITE};
use hayro::{RenderCache, RenderSettings};
use std::cell::OnceCell;
use std::fmt::Write;
use std::sync::Arc;

pub const WRONG_PASSWORD: i32 = -1;
pub const UNKNOWN_ENCRYPTION: i32 = -2;
pub const NOT_A_PDF: i32 = -3;

/// Pages larger than this are drawn in parts.
const MAX_SIDE: u32 = 8192;

pub struct Document {
    pdf: &'static Pdf,
    cache: RenderCache<'static>,
    /// The fonts again, for reading the text.
    fonts: InterpreterCache<'static>,
    numbers: OnceCell<links::Pages>,
    settings: InterpreterSettings,
}

impl Document {
    /// The file stays in memory until the module goes.
    pub fn open(data: Vec<u8>, password: &str) -> Result<Self, i32> {
        let pdf = Pdf::new_with_password(data, password).map_err(|e| match e {
            LoadPdfError::Decryption(DecryptionError::PasswordProtected) => WRONG_PASSWORD,
            LoadPdfError::Decryption(_) => UNKNOWN_ENCRYPTION,
            LoadPdfError::Invalid => NOT_A_PDF,
        })?;
        let mut settings = InterpreterSettings::default();
        if !cfg!(feature = "builtin-fonts") {
            settings.font_resolver = Arc::new(fonts::resolve);
        }
        Ok(Self { pdf: Box::leak(Box::new(pdf)), cache: RenderCache::new(), fonts: InterpreterCache::new(), numbers: OnceCell::new(), settings })
    }

    pub fn pages(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Width and height of a page in points, as it is shown.
    pub fn size(&self, page: usize) -> Option<(f32, f32)> {
        self.pdf.page(page).map(|p| p.render_dimensions())
    }

    /// Draws the part of a page that starts at `x`, `y` and is `width` by `height` pixels, with
    /// `scale` pixels to the point, on white.
    pub fn draw(&self, page: usize, scale: f32, x: u32, y: u32, width: u32, height: u32) -> Option<Pixmap> {
        if !(scale > 0.0 && scale <= 100.0) || width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return None;
        }
        let page = self.pdf.page(page)?;
        let (width, height) = (width as u16, height as u16);
        let mut context = RenderContext::new(width, height);
        let place = Affine::translate((-(x as f64), -(y as f64))) * Affine::scale(scale as f64);
        let transform = place * Affine::new(page.initial_transform(true).as_coeffs());
        hayro::render_into(&page, &self.cache, &self.settings, &RenderSettings::default(), &mut context, transform);
        context.flush();
        let mut picture = Pixmap::new(width, height);
        context.render_with(&mut picture, &mut Resources::default(), RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..Default::default() });
        Some(picture)
    }

    pub fn text(&self, page: usize) -> Vec<text::Piece> {
        let Some(page) = self.pdf.page(page) else { return Vec::new() };
        let (width, height) = page.render_dimensions();
        let (place, whole) = (Affine::new(page.initial_transform(true).as_coeffs()), Rect::new(0.0, 0.0, width as f64, height as f64));
        let settings = InterpreterSettings { render_content: RenderContent::all(), ..self.settings.clone() };
        let mut context = Context::new(place, whole, &self.fonts, page.xref(), settings);
        let mut reader = text::Reader::default();
        interpret_page(&page, &mut context, &mut reader);
        reader.pieces()
    }

    pub fn links(&self, page: usize) -> Vec<links::Link> {
        self.pdf.page(page).map_or_else(Vec::new, |p| links::of(self.pdf, self.numbers.get_or_init(|| links::pages(self.pdf)), &p))
    }

    /// Text and links of a page for the viewer, as JSON:
    /// {"text": [[words, x, y, length, size, angle, new line], ...], "links": [[x, y, width, height, address or page, down], ...]}
    pub fn words(&self, page: usize) -> String {
        let mut out = String::from("{\"text\":[");
        for (i, p) in self.text(page).iter().enumerate() {
            let _ = write!(out, "{}[", if i > 0 { "," } else { "" });
            quote(&mut out, &p.text);
            let _ = write!(out, ",{:.2},{:.2},{:.2},{:.2},{:.4},{}]", p.x, p.y, p.length, p.size, p.angle, p.line as u8);
        }
        out.push_str("],\"links\":[");
        for (i, l) in self.links(page).iter().enumerate() {
            let _ = write!(out, "{}[{:.2},{:.2},{:.2},{:.2},", if i > 0 { "," } else { "" }, l.x, l.y, l.width, l.height);
            match &l.target {
                links::Target::Address(a) => quote(&mut out, a),
                links::Target::Page(n, down) => drop(write!(out, "{n},{:.2}", down.unwrap_or(0.0))),
            }
            out.push(']');
        }
        out.push_str("]}");
        out
    }
}

fn quote(out: &mut String, text: &str) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if (c as u32) < 32 => drop(write!(out, "\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(target_arch = "wasm32")]
mod exports {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static OPEN: RefCell<Option<Document>> = const { RefCell::new(None) };
        static PICTURE: RefCell<Option<Pixmap>> = const { RefCell::new(None) };
        static WORDS: RefCell<String> = const { RefCell::new(String::new()) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn give(size: usize) -> *mut u8 {
        Box::leak(vec![0u8; size].into_boxed_slice()).as_mut_ptr()
    }

    /// # Safety
    /// `data` and `password` come from `give` with the same sizes, and are not used again.
    unsafe fn take(data: *mut u8, size: usize) -> Vec<u8> {
        unsafe { Vec::from_raw_parts(data, size, size) }
    }

    /// The number of pages, or what is wrong as a negative number.
    #[unsafe(no_mangle)]
    pub extern "C" fn open(data: *mut u8, size: usize, password: *mut u8, password_size: usize) -> i32 {
        let (data, password) = unsafe { (take(data, size), take(password, password_size)) };
        match Document::open(data, &String::from_utf8_lossy(&password)) {
            Ok(d) => {
                let pages = d.pages() as i32;
                OPEN.set(Some(d));
                pages
            }
            Err(e) => e,
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn page_width(page: usize) -> f32 {
        OPEN.with_borrow(|d| d.as_ref().and_then(|d| d.size(page)).map_or(0.0, |s| s.0))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn page_height(page: usize) -> f32 {
        OPEN.with_borrow(|d| d.as_ref().and_then(|d| d.size(page)).map_or(0.0, |s| s.1))
    }

    /// Where the picture is (RGBA), 0 when there is none. It stays until the next call.
    #[unsafe(no_mangle)]
    pub extern "C" fn draw(page: usize, scale: f32, x: u32, y: u32, width: u32, height: u32) -> *const u8 {
        PICTURE.set(None);
        let picture = OPEN.with_borrow(|d| d.as_ref().and_then(|d| d.draw(page, scale, x, y, width, height)));
        PICTURE.set(picture);
        PICTURE.with_borrow(|p| p.as_ref().map_or(std::ptr::null(), |p| p.data_as_u8_slice().as_ptr()))
    }

    /// The size of the JSON with text and links of a page; `words_at` says where it is.
    #[unsafe(no_mangle)]
    pub extern "C" fn words(page: usize) -> usize {
        let words = OPEN.with_borrow(|d| d.as_ref().map_or_else(String::new, |d| d.words(page)));
        WORDS.replace(words);
        WORDS.with_borrow(String::len)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn words_at() -> *const u8 {
        WORDS.with_borrow(|w| w.as_ptr())
    }
}
