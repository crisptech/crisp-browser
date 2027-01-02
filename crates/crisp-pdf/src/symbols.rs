//! PDFs may use the characters of two old printer fonts, ZapfDingbats (ticks, crosses, arrows) and Symbol, without
//! bringing them. Windows' "Segoe UI Symbol" has these characters, but PDFs ask for them by names that it does not
//! know. So it gets them here, in memory: the names of ZapfDingbats in its table of names, and Symbol's own places
//! for signs such as (R) and for the pieces of tall brackets in its table of characters.

use skrifa::raw::ps::agl::name_to_char;
use skrifa::{FontRef, MetadataProvider};
use std::collections::BTreeMap;

/// Signs that Symbol names in a way of its own, and where Unicode has them.
const SIGNS: [(&str, u32); 29] = [
    ("registerserif", 0xAE), ("copyrightserif", 0xA9), ("trademarkserif", 0x2122),
    ("registersans", 0xAE), ("copyrightsans", 0xA9), ("trademarksans", 0x2122),
    ("arrowvertex", 0x2502), ("arrowhorizex", 0x2500), ("integralex", 0x23AE),
    ("parenlefttp", 0x239B), ("parenleftex", 0x239C), ("parenleftbt", 0x239D),
    ("parenrighttp", 0x239E), ("parenrightex", 0x239F), ("parenrightbt", 0x23A0),
    ("bracketlefttp", 0x23A1), ("bracketleftex", 0x23A2), ("bracketleftbt", 0x23A3),
    ("bracketrighttp", 0x23A4), ("bracketrightex", 0x23A5), ("bracketrightbt", 0x23A6),
    ("bracelefttp", 0x23A7), ("braceleftmid", 0x23A8), ("braceleftbt", 0x23A9), ("braceex", 0x23AA),
    ("bracerighttp", 0x23AB), ("bracerightmid", 0x23AC), ("bracerightbt", 0x23AD), ("radicalex", 0x203E),
];
/// The glyphs of ZapfDingbats are called a1 to a206.
const DINGBATS: std::ops::RangeInclusive<u32> = 1..=206;

/// The same font with the names; None when the file is not what we expect.
pub fn with_names(data: &[u8]) -> Option<Vec<u8>> {
    let font = FontRef::new(data).ok()?;
    let charmap = font.charmap();
    let mut characters: BTreeMap<u32, u32> = charmap.mappings().map(|(c, g)| (c, g.to_u32())).collect();
    for (name, unicode) in SIGNS {
        if let (Some(place), Some(&glyph)) = (name_to_char(name), characters.get(&unicode)) {
            characters.entry(place as u32).or_insert(glyph);
        }
    }
    let mut names = BTreeMap::new();
    for n in DINGBATS {
        let name = format!("a{n}");
        if let Some(&glyph) = name_to_char(&name).and_then(|c| characters.get(&(c as u32))) {
            names.entry(u16::try_from(glyph).ok()?).or_insert(name);
        }
    }

    let glyphs = u16::from_be_bytes(table(data, b"maxp")?.get(4..6)?.try_into().ok()?);
    let old = table(data, b"post")?;
    replace(data, &[(*b"cmap", character_table(&characters)), (*b"post", name_table(old.get(..32)?, glyphs, &names))])
}

/// Where the tables are: tag, place, length.
fn directory(data: &[u8]) -> Option<Vec<([u8; 4], usize, usize)>> {
    let count = u16::from_be_bytes(data.get(4..6)?.try_into().ok()?) as usize;
    let number = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    (0..count).map(|i| 12 + i * 16).map(|at| Some((data.get(at..at + 4)?.try_into().ok()?, number(at + 8)?, number(at + 12)?))).collect()
}

fn table<'a>(data: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let (_, at, length) = directory(data)?.into_iter().find(|t| &t.0 == tag)?;
    data.get(at..at.checked_add(length)?)
}

/// Writes the font again with some of its tables replaced. Nobody here checks the tables' sums, so they stay 0.
fn replace(data: &[u8], new: &[([u8; 4], Vec<u8>)]) -> Option<Vec<u8>> {
    let tables = directory(data)?;
    let mut out = data.get(..12)?.to_vec();
    out.resize(12 + tables.len() * 16, 0);
    for (i, (tag, at, length)) in tables.iter().enumerate() {
        let body = match new.iter().find(|n| n.0 == *tag) {
            Some((_, body)) => body,
            None => data.get(*at..at.checked_add(*length)?)?,
        };
        let entry = 12 + i * 16;
        out[entry..entry + 4].copy_from_slice(tag);
        let place = u32::try_from(out.len()).ok()?;
        out[entry + 8..entry + 12].copy_from_slice(&place.to_be_bytes());
        out[entry + 12..entry + 16].copy_from_slice(&u32::try_from(body.len()).ok()?.to_be_bytes());
        out.extend_from_slice(body);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Some(out)
}

/// A table of characters in format 12: runs of characters with glyphs that follow each other.
fn character_table(characters: &BTreeMap<u32, u32>) -> Vec<u8> {
    let mut runs: Vec<[u32; 3]> = Vec::new();
    for (&c, &glyph) in characters {
        match runs.last_mut() {
            Some([first, last, start]) if *last + 1 == c && *start + (c - *first) == glyph => *last = c,
            _ => runs.push([c, c, glyph]),
        }
    }
    let mut out = Vec::new();
    // Version 0, one table: for Windows, all of Unicode, at byte 12.
    for n in [0u16, 1, 3, 10, 0, 12, 12, 0] {
        out.extend(n.to_be_bytes());
    }
    for n in [16 + runs.len() as u32 * 12, 0, runs.len() as u32].into_iter().chain(runs.into_iter().flatten()) {
        out.extend(n.to_be_bytes());
    }
    out
}

/// A table of names in version 2; `start` is the start of the old one, which stays.
fn name_table(start: &[u8], glyphs: u16, names: &BTreeMap<u16, String>) -> Vec<u8> {
    let mut out = 0x0002_0000u32.to_be_bytes().to_vec();
    out.extend(&start[4..]);
    out.extend(glyphs.to_be_bytes());
    let mut next = 258u16; // the numbers below are names every font shares; 0 is "no such glyph"
    for glyph in 0..glyphs {
        let number = if names.contains_key(&glyph) { next += 1; next - 1 } else { 0 };
        out.extend(number.to_be_bytes());
    }
    for name in names.values() {
        out.push(name.len() as u8);
        out.extend(name.as_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbol_font_learns_its_names() {
        let data = crate::host::font(12).expect("Windows has seguisym.ttf");
        let new = with_names(&data).expect("it can be read");
        let (old, font) = (FontRef::new(&data).unwrap(), FontRef::new(&new).unwrap());
        // Every character it had is still there, with the same glyph.
        let (before, after) = (old.charmap(), font.charmap());
        assert!(before.mappings().count() > 5000);
        assert!(before.mappings().all(|(c, g)| after.map(c) == Some(g)));
        // And all names lead somewhere.
        let missing: Vec<_> = SIGNS.iter().filter(|(n, _)| name_to_char(n).and_then(|c| after.map(c)).is_none()).map(|s| s.0).collect();
        assert!(missing.is_empty(), "{missing:?}");
        let names: Vec<String> = font.glyph_names().iter().map(|(_, n)| n.to_string()).collect();
        let missing: Vec<_> = DINGBATS.map(|n| format!("a{n}")).filter(|n| name_to_char(n).is_some() && !names.contains(n)).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    #[test]
    fn damaged_fonts_are_refused() {
        let data = crate::host::font(12).expect("Windows has seguisym.ttf");
        for n in [0, 3, 11, 12, 40, 300, 5000] {
            assert!(with_names(&data[..n]).is_none());
        }
    }
}
