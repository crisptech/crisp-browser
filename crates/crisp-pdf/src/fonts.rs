//! Fonts for PDFs that name one without bringing it. They come from Windows' own font folder, and
//! only these files can be asked for.

use hayro::hayro_interpret::font::{FallbackFontQuery, FontData, FontQuery, StandardFont};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// The files, by number. The viewer has the same list.
#[cfg(not(target_arch = "wasm32"))]
pub const FILES: [&str; 17] = [
    "arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf", "cour.ttf", "courbd.ttf", "couri.ttf", "courbi.ttf", "times.ttf",
    "timesbd.ttf", "timesi.ttf", "timesbi.ttf", "seguisym.ttf", "msgothic.ttc", "msyh.ttc", "msjh.ttc", "malgun.ttf",
];
const SYMBOL: usize = 12;

static LOADED: Mutex<Option<HashMap<usize, Option<FontData>>>> = Mutex::new(None);

fn load(file: usize) -> Option<FontData> {
    let mut all = LOADED.lock().ok()?;
    all.get_or_insert_default().entry(file).or_insert_with(|| {
        let data = crate::host::font(file)?;
        let named = if file == SYMBOL { crate::symbols::with_names(&data) } else { None };
        Some(Arc::new(named.unwrap_or(data)) as FontData)
    }).clone()
}

fn standard(font: StandardFont) -> usize {
    match font {
        StandardFont::Helvetica => 0,
        StandardFont::HelveticaBold => 1,
        StandardFont::HelveticaOblique => 2,
        StandardFont::HelveticaBoldOblique => 3,
        StandardFont::Courier => 4,
        StandardFont::CourierBold => 5,
        StandardFont::CourierOblique => 6,
        StandardFont::CourierBoldOblique => 7,
        StandardFont::TimesRoman => 8,
        StandardFont::TimesBold => 9,
        StandardFont::TimesItalic => 10,
        StandardFont::TimesBoldItalic => 11,
        StandardFont::Symbol | StandardFont::ZapfDingBats => SYMBOL,
    }
}

/// Japanese, Chinese (simplified, traditional) and Korean have a file each.
fn east_asian(query: &FallbackFontQuery) -> Option<usize> {
    let family = format!("{:?}", query.character_collection.as_ref()?.family);
    [("AdobeJapan1", 13), ("AdobeGB1", 14), ("AdobeCNS1", 15), ("AdobeKorea1", 16)].iter().find(|(n, _)| *n == family).map(|(_, f)| *f)
}

pub fn resolve(query: &FontQuery) -> Option<(FontData, u32)> {
    let file = match query {
        FontQuery::Standard(font) => standard(*font),
        FontQuery::Fallback(query) => match east_asian(query) {
            Some(file) => return load(file).map(|d| (d, 0)),
            None => standard(query.pick_standard_font()),
        },
    };
    // Without the right file, letters in another shape are better than none.
    load(file).or_else(|| load(0)).map(|d| (d, 0))
}
