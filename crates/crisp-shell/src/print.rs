//! Printing a page, and making a PDF of it. WebKit lays the page out for the paper in the page's own
//! sandboxed process. For a printer it sends pictures of the pages, which Crisp passes on to Windows;
//! for a PDF it makes the whole file, with real text and links. Crisp never has to read either.
//!
//! Everything here waits in place, with a small box to cancel. A page that calls print() stands still
//! until its call returns, so a page that prints and then closes itself is printed first.

use crate::ask::{Busy, notice};
use crate::browser::{main_hwnd, wk};
use crate::pdf;
use crate::webkit::{PrintPaper, Rect, Ref};
use crate::win32::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::rc::Rc;

const POINTS: f64 = 72.0;
/// Half an inch, unless the printer cannot print that close to the edge or the page asks for something else.
const MARGIN: f64 = 36.0;
/// More would only make the job bigger.
const MAX_DPI: f64 = 600.0;
/// The pages of a PDF are pictures by then; 300 dots per inch is what laser printers show of them.
const PDF_DPI: f64 = 300.0;
/// Pages are drawn in strips of about this many pixels, so that a strip stays below 16 MB.
const STRIP_PIXELS: f64 = 4_000_000.0;
const FAILED: &str = "The page could not be printed.";

thread_local! {
    static RUNNING: Cell<bool> = const { Cell::new(false) };
    /// The printer and its settings chosen last, as Windows' print window gave them.
    static CHOSEN: Cell<(*mut c_void, *mut c_void)> = const { Cell::new((null_mut(), null_mut())) };
}

/// Held while a page is printed or saved. There is one at a time: a page can call print() again and
/// again, and a held key repeats.
pub struct Turn(());

impl Turn {
    pub fn take() -> Option<Turn> {
        (!RUNNING.replace(true)).then_some(Turn(()))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        RUNNING.set(false);
    }
}

/// A page and its frame, kept while they are printed even if the tab goes away.
pub struct Printed {
    page: Ref,
    frame: Ref,
    title: String,
    /// The page's own print() is waiting; WebKit ends printing itself then.
    by_page: bool,
    /// The frame is the viewer of a PDF, which puts its pages on paper one by one.
    pdf: bool,
}

impl Printed {
    pub fn new(page: Ref, frame: Option<Ref>, title: &str) -> Option<Printed> {
        // SAFETY: page is live, and so is a frame that came with a callback.
        unsafe {
            let main = frame.unwrap_or_else(|| (wk().WKPageGetMainFrame)(page));
            if main.is_null() {
                return None;
            }
            (wk().WKRetain)(page);
            (wk().WKRetain)(main);
            Some(Printed { page, frame: main, title: title.to_string(), by_page: frame.is_some(), pdf: false })
        }
    }

    /// The PDF in a frame (null: the main frame), when it shows one.
    pub fn new_pdf(page: Ref, frame: Ref, title: &str) -> Option<Printed> {
        let viewer = pdf::viewer(page, frame)?;
        let mut printed = Self::new(page, Some(viewer), title)?;
        (printed.by_page, printed.pdf) = (false, true);
        Some(printed)
    }

    pub fn page(&self) -> Ref {
        self.page
    }
}

impl Drop for Printed {
    fn drop(&mut self) {
        // SAFETY: both were retained in new.
        unsafe {
            if !self.by_page {
                (wk().WKPageEndPrinting)(self.page);
            }
        }
        if self.pdf {
            pdf::done(self.page, self.frame);
        }
        wk().release(self.frame);
        wk().release(self.page);
    }
}

type Slot<T> = Rc<RefCell<Option<T>>>;

/// Starts something in WebKit and waits for its answer. None when the user cancelled. An answer that
/// comes after that goes to a slot nobody reads.
pub fn wait_for<T>(busy: &mut Busy, start: impl FnOnce(*const c_void)) -> Option<T> {
    let slot: Slot<T> = Rc::default();
    start(Rc::into_raw(slot.clone()).cast());
    busy.wait(|| slot.borrow().is_some());
    slot.take()
}

/// Hands an answer to the wait_for that started it.
///
/// # Safety
/// `context` is the pointer wait_for<T> gave out, with the same T, and is used once.
pub unsafe fn answer<T>(context: *const c_void, value: T) {
    // SAFETY: as above.
    let slot = unsafe { Rc::from_raw(context.cast::<RefCell<Option<T>>>()) };
    *slot.borrow_mut() = Some(value);
}

/// Bytes of a WKData; null when WebKit could not make them.
pub unsafe extern "C" fn on_data(data: Ref, context: *const c_void) {
    // SAFETY: data is live for this callback; the context is from wait_for<Vec<u8>>.
    unsafe { answer(context, data_bytes(data)) };
}

pub unsafe fn data_bytes(data: Ref) -> Vec<u8> {
    if data.is_null() {
        return Vec::new();
    }
    // SAFETY: data is live and its bytes are as many as it says.
    unsafe {
        let (p, n) = ((wk().WKDataGetBytes)(data), (wk().WKDataGetSize)(data));
        if p.is_null() { Vec::new() } else { std::slice::from_raw_parts(p, n).to_vec() }
    }
}

struct Layout {
    /// In CSS px.
    pages: Vec<Rect>,
    /// Points per CSS px.
    scale: f64,
    /// With the margins to use, which may be the page's own.
    paper: PrintPaper,
}

unsafe extern "C" fn on_layout(rects: *const Rect, count: usize, scale: f64, paper: PrintPaper, context: *const c_void) {
    // SAFETY: the rects are live for this callback; the context is from wait_for<Layout>.
    unsafe {
        let pages = if rects.is_null() { Vec::new() } else { std::slice::from_raw_parts(rects, count).to_vec() };
        answer(context, Layout { pages, scale, paper });
    }
}

fn lay_out(busy: &mut Busy, what: &Printed, paper: PrintPaper) -> Option<Layout> {
    // SAFETY: page and frame are retained.
    wait_for(busy, |context| unsafe { (wk().WKPageLayOutForPaper)(what.page, what.frame, paper, on_layout, context) })
}

/// Part of a page as the printer gets it: without the white around it, and in shades of gray when it has
/// no colour. Most pages are mostly white, and a print job holds these uncompressed.
#[derive(Debug, PartialEq)]
struct Strip {
    /// Where it goes, in pixels of what was drawn.
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    /// The pixels: `columns` in a row, each row padded to 4 bytes.
    columns: usize,
    rows: usize,
    gray: bool,
    data: Vec<u8>,
}

/// `halve` keeps every other dot of coloured parts: pictures gain nothing from the full number.
fn pack(pixels: &[u8], width: usize, height: usize, stride: usize, halve: bool) -> Option<Strip> {
    const WHITE: [u8; 3] = [255, 255, 255];
    let row = |y: usize| pixels[y * stride..][..width * 4].as_chunks::<4>().0.iter();
    let (mut left, mut right, mut top, mut bottom, mut gray) = (width, 0, height, 0, true);
    for y in 0..height {
        let mut row = row(y).enumerate().filter(|(_, p)| p[..3] != WHITE);
        let Some((first, p)) = row.next() else { continue };
        gray &= p[0] == p[1] && p[1] == p[2];
        let last = row.fold(first, |_, (x, p)| {
            gray &= p[0] == p[1] && p[1] == p[2];
            x
        });
        left = left.min(first);
        right = right.max(last + 1);
        top = top.min(y);
        bottom = y + 1;
    }
    if right <= left {
        return None;
    }
    let halve = halve && !gray;
    if halve {
        // Whole pairs, which may stick out by one dot.
        (left, top) = (left & !1, top & !1);
        (right, bottom) = (right.next_multiple_of(2), bottom.next_multiple_of(2));
    }
    let (w, h) = (right - left, bottom - top);
    let (columns, rows) = if halve { (w / 2, h / 2) } else { (w, h) };
    let mut data = Vec::with_capacity(rows * (columns * if gray { 1 } else { 3 }).next_multiple_of(4));
    // Past the edge the last dot counts twice: white there would show as a line between two strips.
    let at = |x: usize, y: usize, c: usize| pixels[y.min(height - 1) * stride + x.min(width - 1) * 4 + c] as u32;
    for y in 0..rows {
        for x in 0..columns {
            if gray {
                data.push(at(left + x, top + y, 0) as u8);
            } else if halve {
                let (x, y) = (left + 2 * x, top + 2 * y);
                data.extend((0..3).map(|c| ((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c) + 2) / 4) as u8));
            } else {
                data.extend((0..3).map(|c| at(left + x, top + y, c) as u8));
            }
        }
        data.resize(data.len().next_multiple_of(4), 0);
    }
    Some(Strip { left, top, width: w, height: h, columns, rows, gray, data })
}

/// The heights at which a page `height` CSS px high is cut into strips of whole CSS px.
fn cuts(width: f64, height: f64, dots: f64) -> Vec<f64> {
    let step = (STRIP_PIXELS / (width * dots).max(1.0) / dots).floor().max(1.0);
    let mut at: Vec<f64> = (0..).map(|i| i as f64 * step).take_while(|&y| y < height).collect();
    at.push(height);
    at
}

/// What came of a strip: None when it could not be drawn, Some(None) when it is white.
type Drawn = Option<Option<Strip>>;

unsafe extern "C" fn on_drawn<const HALVE: bool>(pixels: *const u8, width: u32, height: u32, stride: u32, context: *const c_void) {
    let (w, h, s) = (width as usize, height as usize, stride as usize);
    // SAFETY: WebKit checked that there are height rows of stride bytes; the context is from
    // wait_for<Drawn>.
    unsafe {
        let drawn: Drawn = (!pixels.is_null() && s >= w * 4).then(|| pack(std::slice::from_raw_parts(pixels, s * h), w, h, s, HALVE));
        answer(context, drawn);
    }
}

/// The sheet as the printer describes it.
struct Sheet {
    dpi: (f64, f64),
    /// The whole sheet and the edge that cannot be printed on, in the printer's dots.
    size: (f64, f64),
    offset: (f64, f64),
    printable: (f64, f64),
}

impl Sheet {
    unsafe fn of(dc: HDC) -> Sheet {
        // SAFETY: a live printer device context.
        let cap = |i| unsafe { GetDeviceCaps(dc, i) } as f64;
        Sheet {
            dpi: (cap(LOGPIXELSX).max(1.0), cap(LOGPIXELSY).max(1.0)),
            size: (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT)),
            offset: (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY)),
            printable: (cap(HORZRES), cap(VERTRES)),
        }
    }

    fn paper(&self) -> PrintPaper {
        let points = |dots: f64, dpi: f64| dots / dpi * POINTS;
        let edge = |dots: f64, dpi: f64| points(dots, dpi).max(MARGIN) as f32;
        PrintPaper {
            width: points(self.size.0, self.dpi.0) as f32,
            height: points(self.size.1, self.dpi.1) as f32,
            top: edge(self.offset.1, self.dpi.1),
            right: edge(self.size.0 - self.offset.0 - self.printable.0, self.dpi.0),
            bottom: edge(self.size.1 - self.offset.1 - self.printable.1, self.dpi.1),
            left: edge(self.offset.0, self.dpi.0),
        }
    }
}

/// Does nothing. With a hook Windows 11 shows its classic print window, in this process; its new one is an
/// app of its own that is not always there.
unsafe extern "system" fn classic(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> usize {
    0
}

/// Windows' own print window. Gives the printer to draw on and the pages asked for.
fn choose_printer() -> Option<(HDC, Option<(usize, usize)>)> {
    const PAGENUMS: u32 = 0x2;
    const NOSELECTION: u32 = 0x4;
    const RETURNDC: u32 = 0x100;
    const ENABLEPRINTHOOK: u32 = 0x1000;
    /// The printer makes the copies.
    const USEDEVMODECOPIESANDCOLLATE: u32 = 0x4_0000;
    const HIDEPRINTTOFILE: u32 = 0x10_0000;
    crate::browser::leave_full_screen();
    let f = system_function("comdlg32.dll", "PrintDlgW\0")?;
    let (mode, names) = CHOSEN.get();
    // SAFETY: an all-zero PRINTDLGW is valid; the handles are null or what this function gave before.
    unsafe {
        let mut d: PRINTDLGW = std::mem::zeroed();
        d.lStructSize = size_of::<PRINTDLGW>() as u32;
        d.hwndOwner = main_hwnd();
        (d.hDevMode, d.hDevNames) = (mode, names);
        d.Flags = NOSELECTION | RETURNDC | ENABLEPRINTHOOK | USEDEVMODECOPIESANDCOLLATE | HIDEPRINTTOFILE;
        d.lpfnPrintHook = classic as *const c_void;
        (d.nFromPage, d.nToPage, d.nMinPage, d.nMaxPage) = (1, 1, 1, 9_999);
        let f: unsafe extern "system" fn(*mut PRINTDLGW) -> i32 = std::mem::transmute(f);
        let ok = f(&mut d) != 0;
        CHOSEN.set((d.hDevMode, d.hDevNames));
        if d.hDC.is_null() {
            return None;
        }
        if !ok {
            DeleteDC(d.hDC);
            return None;
        }
        Some((d.hDC, (d.Flags & PAGENUMS != 0).then_some((d.nFromPage as usize, d.nToPage as usize))))
    }
}

/// Test builds print to the virtual printer named by CRISP_TEST_PRINTER, into CRISP_TEST_PRINT_FILE,
/// without a window.
#[cfg(feature = "automation")]
fn test_printer() -> Option<(HDC, String)> {
    let (printer, file) = (std::env::var("CRISP_TEST_PRINTER").ok()?, std::env::var("CRISP_TEST_PRINT_FILE").ok()?);
    let (driver, printer) = (wide("WINSPOOL"), wide(printer));
    // SAFETY: NUL-terminated names; no output and no settings.
    let dc = unsafe { CreateDCW(driver.as_ptr(), printer.as_ptr(), null(), null()) };
    (!dc.is_null()).then_some((dc, file))
}

#[cfg(not(feature = "automation"))]
fn test_printer() -> Option<(HDC, String)> {
    None
}

/// Asks for a printer and prints.
pub fn print(what: &Printed) {
    let (dc, range, file) = match test_printer() {
        Some((dc, file)) => (dc, None, Some(file)),
        None => match choose_printer() {
            Some((dc, range)) => (dc, range, None),
            None => return,
        },
    };
    let result = print_on(dc, what, range, file.as_deref());
    // SAFETY: the device context is ours and nothing uses it any more.
    unsafe { DeleteDC(dc) };
    if let Err(e) = result {
        notice(main_hwnd(), e);
    }
}

/// Ok when it was printed or the user cancelled.
fn print_on(dc: HDC, what: &Printed, range: Option<(usize, usize)>, file: Option<&str>) -> Result<(), &'static str> {
    let Some(mut busy) = Busy::new("Print", "Preparing the pages...") else { return Err(FAILED) };
    // SAFETY: dc is a live printer device context throughout, and the texts outlive StartDocW.
    unsafe {
        let sheet = Sheet::of(dc);
        let (from, to) = range.unwrap_or((1, usize::MAX));
        if what.pdf {
            return print_pdf(dc, &sheet, what, (from, to), file, &mut busy);
        }
        let Some(layout) = lay_out(&mut busy, what, sheet.paper()) else { return Ok(()) };
        let pages: Vec<Rect> = layout.pages.iter().copied().skip(from.saturating_sub(1)).take((to.saturating_add(1)).saturating_sub(from)).collect();
        if pages.is_empty() {
            return Err("The page does not have the pages you asked for.");
        }
        if !start(dc, what, file)? {
            return Ok(());
        }
        for (i, page) in pages.iter().enumerate() {
            busy.set(&format!("Printing page {} of {}...", i + 1, pages.len()));
            let done = if StartPage(dc) > 0 { print_page(dc, &sheet, &layout, page, what, &mut busy) } else { Err(FAILED) };
            if done != Ok(true) || EndPage(dc) <= 0 {
                AbortDoc(dc);
                return if done == Ok(false) { Ok(()) } else { Err(FAILED) };
            }
        }
        if EndDoc(dc) <= 0 { Err(FAILED) } else { Ok(()) }
    }
}

/// Starts the print job. Ok(false) when the user cancelled, which printers that make files allow.
unsafe fn start(dc: HDC, what: &Printed, file: Option<&str>) -> Result<bool, &'static str> {
    const ERROR_CANCELLED: i32 = 1223;
    let name = wide(if what.title.is_empty() { "Web page" } else { &what.title });
    let file = file.map(wide);
    let doc = DOCINFOW { cbSize: size_of::<DOCINFOW>() as i32, lpszDocName: name.as_ptr(), lpszOutput: file.as_ref().map_or(null(), |f| f.as_ptr()), lpszDatatype: null(), fwType: 0 };
    // SAFETY: a live printer device context, and the texts outlive the call.
    match unsafe { StartDocW(dc, &doc) } {
        1.. => Ok(true),
        _ if std::io::Error::last_os_error().raw_os_error() == Some(ERROR_CANCELLED) => Ok(false),
        _ => Err("The printer did not take the page."),
    }
}

/// Prints the pages of a PDF as they are. Only one is held at a time, so a long file needs no more memory.
unsafe fn print_pdf(dc: HDC, sheet: &Sheet, what: &Printed, (from, to): (usize, usize), file: Option<&str>, busy: &mut Busy) -> Result<(), &'static str> {
    let Some(count) = pdf::pages(busy, what.page, what.frame) else { return Ok(()) };
    let (from, to) = (from.max(1), to.min(count));
    if from > to {
        return Err("The page does not have the pages you asked for.");
    }
    let paper = PrintPaper { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0, ..sheet.paper() };
    let dpi = sheet.dpi.0.min(sheet.dpi.1).min(PDF_DPI);
    // SAFETY: dc is a live printer device context throughout.
    unsafe {
        if !start(dc, what, file)? {
            return Ok(());
        }
        for number in from..=to {
            busy.set(&format!("Printing page {} of {}...", number + 1 - from, to + 1 - from));
            let mut page = || -> Result<bool, &'static str> {
                match pdf::put_on_paper(busy, what.page, what.frame, number - 1, &paper, dpi) {
                    None => return Ok(false),
                    Some(ready) => ready.then_some(()).ok_or(FAILED)?,
                }
                let Some(layout) = lay_out(busy, what, paper) else { return Ok(false) };
                let rect = *layout.pages.first().ok_or(FAILED)?;
                if StartPage(dc) <= 0 {
                    return Err(FAILED);
                }
                let done = print_page(dc, sheet, &layout, &rect, what, busy)?;
                (!done || EndPage(dc) > 0).then_some(done).ok_or(FAILED)
            };
            let done = page();
            if done != Ok(true) {
                AbortDoc(dc);
                return done.map(|_| ());
            }
        }
        if EndDoc(dc) <= 0 { Err(FAILED) } else { Ok(()) }
    }
}

/// Draws one page. Ok(false) when the user cancelled.
unsafe fn print_page(dc: HDC, sheet: &Sheet, layout: &Layout, page: &Rect, what: &Printed, busy: &mut Busy) -> Result<bool, &'static str> {
    const COLORONCOLOR: i32 = 3;
    const SRCCOPY: u32 = 0x00CC_0020;
    let draw_dpi = sheet.dpi.0.min(sheet.dpi.1).min(if what.pdf { PDF_DPI } else { MAX_DPI });
    let on_drawn = if draw_dpi > MAX_DPI / 2.0 { on_drawn::<true> } else { on_drawn::<false> };
    // Pixels drawn per CSS px, and the printer's dots per pixel drawn.
    let dots = layout.scale * draw_dpi / POINTS;
    let (zx, zy) = (sheet.dpi.0 / draw_dpi, sheet.dpi.1 / draw_dpi);
    let left = layout.paper.left as f64 / POINTS * sheet.dpi.0 - sheet.offset.0;
    let top = layout.paper.top as f64 / POINTS * sheet.dpi.1 - sheet.offset.1;
    let width = (page.width * dots).round().max(1.0);
    for cut in cuts(page.width, page.height, dots).windows(2) {
        let (y0, y1) = ((cut[0] * dots).round(), (cut[1] * dots).round());
        if y1 <= y0 {
            continue;
        }
        let part = Rect { x: page.x, y: page.y + cut[0], width: page.width, height: cut[1] - cut[0] };
        // SAFETY: page and frame are retained.
        let drawn = wait_for::<Drawn>(busy, |context| unsafe {
            (wk().WKPageDrawPrintedRect)(what.page, what.frame, layout.paper, part, width as u32, (y1 - y0) as u32, on_drawn, context)
        });
        let Some(drawn) = drawn else { return Ok(false) };
        let Some(s) = drawn.ok_or(FAILED)? else { continue };
        let place = |origin: f64, zoom: f64, at: f64| (origin + at * zoom).round() as i32;
        let (l, t) = (place(left, zx, s.left as f64), place(top, zy, y0 + s.top as f64));
        let (r, b) = (place(left, zx, (s.left + s.width) as f64), place(top, zy, y0 + (s.top + s.height) as f64));
        let mut info = BITMAPINFO::top_down(s.columns as i32, s.rows as i32, if s.gray { 8 } else { 24 });
        for (i, c) in info.colors.iter_mut().enumerate() {
            *c = i as u32 * 0x01_0101;
        }
        // SAFETY: the data has as many rows and columns as the header says.
        let put = unsafe {
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchDIBits(dc, l, t, r - l, b - t, 0, 0, s.columns as i32, s.rows as i32, s.data.as_ptr().cast(), &info, 0, SRCCOPY)
        };
        if put <= 0 {
            return Err(FAILED);
        }
    }
    Ok(!busy.cancelled())
}

/// The paper people use here: A4, or Letter where that is the custom.
fn usual_paper() -> PrintPaper {
    const LOCALE_IPAPERSIZE: u32 = 0x100A;
    let mut text = [0u16; 4];
    // SAFETY: the buffer's length is passed; a null name is the user's locale.
    unsafe { GetLocaleInfoEx(null(), LOCALE_IPAPERSIZE, text.as_mut_ptr(), text.len() as i32) };
    let (width, height) = if text[0] == b'1' as u16 { (612.0, 792.0) } else { (595.28, 841.89) };
    let m = MARGIN as f32;
    PrintPaper { width, height, top: m, right: m, bottom: m, left: m }
}

/// The page as a PDF file. None when the user cancelled.
pub fn pdf(what: &Printed) -> Option<Result<Vec<u8>, &'static str>> {
    let mut busy = Busy::new("Save as PDF", "Making the PDF...")?;
    let paper = usual_paper();
    lay_out(&mut busy, what, paper)?;
    // SAFETY: page and frame are retained.
    let data: Vec<u8> = wait_for(&mut busy, |context| unsafe { (wk().WKPageDrawPaperToPDF)(what.page, what.frame, paper, 0, u32::MAX, on_data, context) })?;
    Some(if data.starts_with(b"%PDF-") { Ok(data) } else { Err("The PDF could not be made.") })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: usize, h: usize, dots: &[(usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut p = vec![255u8; w * h * 4];
        for &(x, y, c) in dots {
            p[(y * w + x) * 4..][..3].copy_from_slice(&c);
        }
        p
    }

    #[test]
    fn halving_leaves_no_seam() {
        // Red all over, with an odd number of rows and columns: the next strip goes on right below it.
        let red: Vec<u8> = [0, 0, 255, 255].repeat(5 * 7);
        let s = pack(&red, 5, 7, 20, true).unwrap();
        assert_eq!((s.columns, s.rows, s.width, s.height), (3, 4, 6, 8));
        assert!(s.data.chunks(12).all(|row| row[..9] == [0, 0, 255, 0, 0, 255, 0, 0, 255]), "{:?}", s.data);
    }

    #[test]
    fn white_is_left_out() {
        assert_eq!(pack(&canvas(8, 8, &[]), 8, 8, 32, false), None);
        let s = pack(&canvas(8, 8, &[(2, 3, [0; 3]), (4, 5, [9; 3])]), 8, 8, 32, true).unwrap();
        assert_eq!((s.left, s.top, s.width, s.height, s.gray), (2, 3, 3, 3, true));
        assert_eq!(s.data, [0, 255, 255, 0, 255, 255, 255, 0, 255, 255, 9, 0], "rows are padded to 4 bytes");
    }

    #[test]
    fn colour_is_kept() {
        let p = canvas(5, 5, &[(3, 3, [10, 20, 30]), (4, 4, [0; 3])]);
        let s = pack(&p, 5, 5, 20, false).unwrap();
        assert_eq!((s.left, s.top, s.columns, s.rows, s.gray), (3, 3, 2, 2, false));
        assert_eq!(s.data[..6], [10, 20, 30, 255, 255, 255]);
        // Halved: whole pairs from an even place; the last dot counts for what sticks out.
        let s = pack(&p, 5, 5, 20, true).unwrap();
        assert_eq!((s.left, s.top, s.width, s.height, s.columns, s.rows), (2, 2, 4, 4, 2, 2));
        assert_eq!(s.data[..3], [194, 196, 199]);
        assert_eq!(s.data[8..14], [255, 255, 255, 0, 0, 0]);
    }

    #[test]
    fn strips_cover_the_page_once() {
        let c = cuts(717.0, 1046.0, 6.25);
        assert_eq!((c[0], *c.last().unwrap()), (0.0, 1046.0));
        assert!(c.windows(2).all(|w| w[0] < w[1] && w[0].fract() == 0.0));
        assert!(c.windows(2).all(|w| (w[1] - w[0]) * 6.25 * 717.0 * 6.25 <= STRIP_PIXELS));
        assert_eq!(cuts(1.0, 1.0, 1.0), [0.0, 1.0]);
        assert!(cuts(1e9, 3.0, 6.0).len() == 4, "never less than one CSS px");
    }

    #[test]
    fn margins_are_never_closer_than_the_printer_can() {
        let sheet = Sheet { dpi: (600.0, 600.0), size: (4960.0, 7016.0), offset: (100.0, 400.0), printable: (4760.0, 6416.0) };
        let p = sheet.paper();
        assert!((p.width - 595.2).abs() < 0.01 && (p.height - 841.92).abs() < 0.01);
        assert_eq!((p.left, p.right, p.top, p.bottom), (36.0, 36.0, 48.0, 36.0));
    }

    #[test]
    fn one_at_a_time() {
        let turn = Turn::take();
        assert!(turn.is_some() && Turn::take().is_none());
        drop(turn);
        assert!(Turn::take().is_some());
    }
}
