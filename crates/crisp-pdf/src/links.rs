//! Links of a page: to an address, or to another page of the same file. Everything else a PDF can ask
//! for (starting programs, scripts, sending forms, opening other files) is not even read.

use hayro::hayro_syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as PdfString};
use hayro::hayro_syntax::{Pdf, page::Page};
use hayro::kurbo::{Affine, Point};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Address(String),
    /// A page, and how far down on it in points, when the file says so.
    Page(usize, Option<f64>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub target: Target,
}

const MOST: usize = 5000;

/// Only these may leave a PDF.
fn allowed(address: &str) -> bool {
    let scheme = address.split(':').next().unwrap_or("").to_ascii_lowercase();
    address.len() <= 8192 && ["http", "https", "mailto"].contains(&scheme.as_str()) && !address.chars().any(char::is_control)
}

/// Which page each object is, in the order hayro counts them.
pub type Pages = HashMap<ObjectIdentifier, usize>;

pub fn pages(pdf: &Pdf) -> Pages {
    let (mut found, mut count, mut seen) = (Pages::new(), 0, HashSet::new());
    let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id()).and_then(|r| r.get::<Dict<'_>>(b"Pages"));
    let mut open: Vec<_> = root.and_then(|r| r.get::<Array<'_>>(b"Kids")).map(|k| k.items()).into_iter().collect();
    while let Some(kids) = open.last_mut() {
        let Some(kid) = kids.next() else {
            open.pop();
            continue;
        };
        let id = kid.ref_id();
        if id.is_some_and(|id| !seen.insert(id)) {
            continue;
        }
        let node = match (id, kid) {
            (Some(id), _) => pdf.xref().get::<Dict<'_>>(id),
            (None, MaybeRef::NotRef(o)) => o.cast::<Dict<'_>>(),
            _ => None,
        };
        let Some(node) = node else { continue };
        if node.get::<Name<'_>>(b"Type").is_some_and(|t| t.as_bytes() == b"Pages") {
            open.extend(node.get::<Array<'_>>(b"Kids").map(|k| k.items()));
        } else {
            if let Some(id) = id {
                found.insert(id, count);
            }
            count += 1;
        }
    }
    // hayro read a damaged file another way: then no link may lead to a wrong page.
    if count == pdf.pages().len() { found } else { Pages::new() }
}

pub fn of(pdf: &Pdf, pages: &Pages, page: &Page<'_>) -> Vec<Link> {
    let place = Affine::new(page.initial_transform(true).as_coeffs());
    let Some(notes) = page.raw().get::<Array<'_>>(b"Annots") else { return Vec::new() };
    let mut links = Vec::new();
    for note in notes.filter_iter::<Dict<'_>>().take(MOST) {
        if note.get::<Name<'_>>(b"Subtype").is_none_or(|n| n.as_bytes() != b"Link") {
            continue;
        }
        let Some([x0, y0, x1, y1]) = note.get::<[f32; 4]>(b"Rect") else { continue };
        let action = note.get::<Dict<'_>>(b"A");
        let kind = action.as_ref().and_then(|a| a.get::<Name<'_>>(b"S")).map(|n| n.as_bytes().to_vec());
        let target = match kind.as_deref() {
            Some(b"URI") => action.and_then(|a| a.get::<PdfString<'_>>(b"URI")).map(|s| String::from_utf8_lossy(s.as_bytes()).trim().to_string()).filter(|a| allowed(a)).map(Target::Address),
            Some(b"GoTo") => action.and_then(|a| a.get::<Object<'_>>(b"D")).and_then(|d| destination(pdf, pages, d, 0)),
            Some(_) => None,
            None => note.get::<Object<'_>>(b"Dest").and_then(|d| destination(pdf, pages, d, 0)),
        };
        let (a, b) = (place * Point::new(x0 as f64, y0 as f64), place * Point::new(x1 as f64, y1 as f64));
        let (x, y, width, height) = (a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs());
        if let Some(target) = target
            && [x, y, width, height].iter().all(|n| n.is_finite())
        {
            links.push(Link { x, y, width, height, target });
        }
    }
    links
}

/// Where a destination leads: [page ...], or the name of one.
fn destination(pdf: &Pdf, pages: &Pages, d: Object<'_>, depth: u32) -> Option<Target> {
    if depth > 4 {
        return None;
    }
    match d {
        Object::Array(a) => {
            let wanted = a.get_raw(0)?;
            let number = match wanted.ref_id() {
                Some(id) => *pages.get(&id)?,
                None => a.get::<u32>(0)? as usize,
            };
            let page = pdf.page(number)?;
            let kind = a.get::<Name<'_>>(1);
            let top = match kind.as_ref().map(|k| k.as_bytes()) {
                Some(b"XYZ") => a.get::<f32>(3),
                Some(b"FitH" | b"FitBH") => a.get::<f32>(2),
                _ => None,
            };
            let down = top.map(|t| (Affine::new(page.initial_transform(true).as_coeffs()) * Point::new(0.0, t as f64)).y).filter(|y| y.is_finite()).map(|y| y.max(0.0));
            Some(Target::Page(number, down))
        }
        Object::Dict(dict) => destination(pdf, pages, dict.get::<Object<'_>>(b"D")?, depth + 1),
        Object::Name(n) => named(pdf, pages, n.as_bytes(), depth),
        Object::String(s) => named(pdf, pages, s.as_bytes(), depth),
        _ => None,
    }
}

fn named(pdf: &Pdf, pages: &Pages, name: &[u8], depth: u32) -> Option<Target> {
    let root = pdf.xref().get::<Dict<'_>>(pdf.xref().root_id())?;
    if let Some(d) = root.get::<Dict<'_>>(b"Dests").and_then(|d| d.get::<Object<'_>>(name)) {
        return destination(pdf, pages, d, depth + 1);
    }
    let tree = root.get::<Dict<'_>>(b"Names")?.get::<Dict<'_>>(b"Dests")?;
    let mut steps = 0;
    destination(pdf, pages, in_tree(&tree, name, 0, &mut steps)?, depth + 1)
}

/// A name tree: branches say from which to which name they go.
fn in_tree<'a>(node: &Dict<'a>, name: &[u8], depth: u32, steps: &mut u32) -> Option<Object<'a>> {
    *steps += 1;
    if depth > 32 || *steps > 2000 {
        return None;
    }
    if let Some(limits) = node.get::<Array<'_>>(b"Limits")
        && let (Some(from), Some(to)) = (limits.get::<PdfString<'_>>(0), limits.get::<PdfString<'_>>(1))
        && (name < from.as_bytes() || name > to.as_bytes())
    {
        return None;
    }
    if let Some(names) = node.get::<Array<'a>>(b"Names") {
        let all: Vec<Object<'a>> = names.iter::<Object<'a>>().collect();
        return all.as_chunks::<2>().0.iter().find(|p| matches!(&p[0], Object::String(s) if s.as_bytes() == name)).map(|p| p[1].clone());
    }
    node.get::<Array<'a>>(b"Kids")?.filter_iter::<Dict<'a>>().find_map(|kid| in_tree(&kid, name, depth + 1, steps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mail_addresses_leave() {
        for good in ["https://a.test/x?y=1", "HTTP://a.test", "mailto:a@b.test"] {
            assert!(allowed(good), "{good}");
        }
        for bad in ["javascript:alert(1)", "file:///C:/x.exe", "data:text/html,x", "ms-settings:", "//a.test", "", "https://a.test/\nx", "webkit-pdfjs-viewer://pdf/viewer.html"] {
            assert!(!allowed(bad), "{bad}");
        }
    }
}
