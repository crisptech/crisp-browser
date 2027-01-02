//! Files made here, letter by letter, so every answer is known.

use crisp_pdf::{Document, WRONG_PASSWORD, links::Target};

/// A PDF of the given objects, with a correct table at its end.
fn pdf(objects: &[&str]) -> Vec<u8> {
    let (mut out, mut places) = (b"%PDF-1.7\n".to_vec(), Vec::new());
    for (i, o) in objects.iter().enumerate() {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    places.iter().for_each(|p| out.extend(format!("{p:010} 00000 n \n").bytes()));
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF", objects.len() + 1).bytes());
    out
}

fn content(text: &str) -> String {
    format!("<< /Length {} >>\nstream\n{text}\nendstream", text.len())
}

fn two_pages() -> Vec<u8> {
    let words = content("BT /F 20 Tf 100 700 Td (Hello) Tj 60 0 Td (world) Tj -60 -30 Td (Second line) Tj ET");
    pdf(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Kids [ << /Limits [(a) (m)] /Names [(here) [3 0 R /Fit]] >> << /Limits [(n) (z)] /Names [(there) [4 0 R /XYZ 0 500 0]] >> ] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 600 800] /Resources << /Font << /F 6 0 R >> >> >>",
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R /Annots [
            << /Subtype /Link /Rect [100 690 200 720] /A << /S /URI /URI (https://example.test/a?b=1) >> >>
            << /Subtype /Link /Rect [0 0 10 10] /A << /S /URI /URI (javascript:alert\\(1\\)) >> >>
            << /Subtype /Link /Rect [0 0 10 10] /A << /S /Launch /F (calc.exe) >> >>
            << /Subtype /Link /Rect [0 0 10 10] /A << /S /JavaScript /JS (app.alert\\(1\\)) >> >>
            << /Subtype /Link /Rect [300 100 400 120] /Dest [4 0 R /XYZ 0 600 null] >>
            << /Subtype /Link /Rect [300 200 400 220] /A << /S /GoTo /D (there) >> >>
            << /Subtype /Link /Rect [300 300 400 320] /Dest (nowhere) >> ] >>",
        "<< /Type /Page /Parent 2 0 R /Rotate 90 /Contents 5 0 R >>",
        &words,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ])
}

#[test]
fn words_and_their_places() {
    let d = Document::open(two_pages(), "").ok().unwrap();
    assert_eq!((d.pages(), d.size(0), d.size(1)), (2, Some((600.0, 800.0)), Some((800.0, 600.0))));
    let text = d.text(0);
    assert_eq!(text.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("|"), "Hello world|Second line");
    assert!((text[0].x - 100.0).abs() < 0.01 && (text[0].y - 100.0).abs() < 0.01 && (text[0].size - 20.0).abs() < 0.01 && text[0].angle == 0.0);
    assert!(text[0].length > 90.0 && text[0].length < 120.0, "{}", text[0].length);
    let turned = d.text(1);
    assert!((turned[0].angle - std::f64::consts::FRAC_PI_2).abs() < 0.001, "{turned:?}");
}

#[test]
fn links_lead_to_pages_and_the_web_only() {
    let d = Document::open(two_pages(), "").ok().unwrap();
    let links = d.links(0);
    assert_eq!(links.iter().map(|l| l.target.clone()).collect::<Vec<_>>(), [Target::Address("https://example.test/a?b=1".into()), Target::Page(1, Some(0.0)), Target::Page(1, Some(0.0))]);
    assert_eq!((links[0].x, links[0].y, links[0].width, links[0].height), (100.0, 80.0, 100.0, 30.0));
}

#[test]
fn drawing_has_ink_where_the_words_are() {
    let d = Document::open(two_pages(), "").ok().unwrap();
    let ink = |x, y, w, h| d.draw(0, 1.0, x, y, w, h).unwrap().data_as_u8_slice().chunks(4).filter(|p| p[0] < 128).count();
    assert!(ink(100, 80, 110, 25) > 100);
    assert_eq!(ink(0, 200, 600, 600), 0);
    assert!(d.draw(0, 1.0, 0, 0, 0, 10).is_none() && d.draw(9, 1.0, 0, 0, 10, 10).is_none() && d.draw(0, f32::NAN, 0, 0, 10, 10).is_none());
}

#[test]
fn not_a_pdf() {
    for bad in [&b""[..], b"hello", b"%PDF-1.7"] {
        assert!(matches!(Document::open(bad.to_vec(), ""), Err(e) if e != WRONG_PASSWORD));
    }
}

#[test]
fn the_json_is_json() {
    let words = Document::open(two_pages(), "").ok().unwrap().words(0);
    assert!(words.starts_with("{\"text\":[[\"Hello world\",100.00,100.00,"), "{words}");
    assert!(words.contains("\"https://example.test/a?b=1\"]") && words.ends_with(",1,0.00]]}"), "{words}");
}

/// PDFs rarely bring these two fonts. Ticks and crosses in forms are ZapfDingbats.
#[test]
fn every_sign_of_the_symbol_fonts_is_drawn() {
    for (font, count) in [("ZapfDingbats", 188), ("Symbol", 188)] {
        // Codes 0x21 to 0x7E and 0xA1 to 0xFE, one in each field of 30 points.
        let codes: Vec<u8> = (0x21..=0x7E).chain(0xA1..=0xFE).collect();
        let field = |i: usize| (10 + i % 16 * 30, 10 + i / 16 * 30);
        let text: String = codes.iter().enumerate().map(|(i, c)| (field(i), c)).map(|((x, y), c)| format!("BT /F 16 Tf {x} {} Td <{c:02x}> Tj ET\n", 780 - y)).collect();
        let d = Document::open(
            pdf(&[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>",
                "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>",
                &content(&text),
                &format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} >>"),
            ]),
            "",
        );
        let (d, mut missing) = (d.ok().unwrap(), Vec::new());
        for (i, c) in codes.iter().enumerate() {
            let (x, y) = field(i);
            let picture = d.draw(0, 2.0, x as u32 * 2 - 8, y as u32 * 2, 56, 56).unwrap();
            if !picture.data_as_u8_slice().chunks(4).any(|p| p[0] < 160) {
                missing.push(format!("{c:02x}"));
            }
        }
        // F0 is not a sign in ZapfDingbats, and Apple's logo in Symbol.
        assert_eq!(missing, ["f0"], "{font}: {} of {count} there", codes.len() - missing.len());
    }
}
