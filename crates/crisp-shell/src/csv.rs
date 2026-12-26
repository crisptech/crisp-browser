//! The passwords file (CSV) that browsers and password managers write to move logins from one to the
//! other. Everything in it is plain text, so each copy made here is wiped when it is dropped.
//! Reading is strict: a file that does not add up is refused as a whole, with the line to look at.

use crate::passwords::{self, Login, Secret};
use crate::store::wipe;
use std::collections::HashMap;

/// What the first line calls the columns, in small letters.
const URL: [&str; 4] = ["url", "login_uri", "website", "web site"];
const USER: [&str; 3] = ["username", "login_username", "user name"];
const PASSWORD: [&str; 2] = ["password", "login_password"];
/// Things Crisp has no place for.
const EXTRA: [&str; 7] = ["note", "notes", "extra", "totp", "login_totp", "otpauth", "otp"];

pub struct Entry {
    pub site: String,
    pub user: String,
    pub password: Secret,
    /// When it was changed last, in seconds since 1970, if the file says so.
    pub changed: Option<u64>,
}

#[derive(Default)]
pub struct Found {
    /// One for each site and user name.
    pub entries: Vec<Entry>,
    /// Lines left out: for apps, for pages without encryption, and without a usable password.
    pub apps: usize,
    pub insecure: usize,
    pub unusable: usize,
    /// Lines for a site and user name that came before.
    pub twice: usize,
    /// Lines with a note or a one-time code.
    pub extras: usize,
}

/// The fields of a file, wiped when dropped.
struct Table(Vec<(usize, Vec<String>)>);

impl Drop for Table {
    fn drop(&mut self) {
        for field in self.0.iter_mut().flat_map(|r| r.1.iter_mut()) {
            // SAFETY: zeros are valid UTF-8.
            wipe(unsafe { field.as_bytes_mut() });
        }
    }
}

pub fn read(data: &[u8]) -> Result<Found, String> {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let text = std::str::from_utf8(data).map_err(|_| "This is not a passwords file, or it is not saved as UTF-8 text. Nothing was imported.")?;
    let table = table(text)?;
    let mut rows = table.0.iter();
    let names: Vec<String> = rows.next().map(|r| r.1.iter().map(|n| n.trim().to_lowercase()).collect()).unwrap_or_default();
    let column = |wanted: &[&str]| wanted.iter().find_map(|w| names.iter().position(|n| n == w));
    let (Some(url), Some(user), Some(password)) = (column(&URL), column(&USER), column(&PASSWORD)) else {
        return Err("This is not a passwords file Crisp knows. Its first line has to name the columns, with \"url\", \"username\" and \"password\" among them. Nothing was imported.".to_string());
    };
    let extra: Vec<usize> = (0..names.len()).filter(|&i| EXTRA.contains(&names[i].as_str())).collect();
    let changed = column(&["timepasswordchanged"]);
    let several = names[url] == "login_uri";

    let mut found = Found::default();
    let mut known: HashMap<(String, String), usize> = HashMap::new();
    for (line, row) in rows {
        if row.len() != names.len() {
            return Err(format!("Line {line} of the file has {} columns instead of {}. The file may be cut off or damaged. Nothing was imported.", row.len(), names.len()));
        }
        found.extras += extra.iter().any(|&i| !row[i].trim().is_empty()) as usize;
        let changed = changed.and_then(|i| row[i].trim().parse::<u64>().ok()).map(|ms| ms / 1000);
        let mut sites: Vec<String> = Vec::new();
        for address in addresses(&row[url], several) {
            match site(address) {
                Ok(s) if !sites.contains(&s) => sites.push(s),
                Ok(_) => {}
                Err(Left::App) => found.apps += 1,
                Err(Left::Insecure) => found.insecure += 1,
                Err(Left::Nothing) => found.unusable += 1,
            }
        }
        if !sites.is_empty() && !passwords::fits(&row[user], &row[password]) {
            found.unusable += 1;
            continue;
        }
        for site in sites {
            let entry = Entry { site, user: row[user].clone(), password: Secret::new(row[password].clone()), changed };
            match known.get(&(entry.site.clone(), entry.user.clone())) {
                // The one changed last counts, or the first when the file does not say.
                Some(&at) => {
                    found.twice += 1;
                    if entry.changed > found.entries[at].changed {
                        found.entries[at] = entry;
                    }
                }
                None => {
                    known.insert((entry.site.clone(), entry.user.clone()), found.entries.len());
                    found.entries.push(entry);
                }
            }
        }
    }
    Ok(found)
}

/// Bitwarden puts several addresses into one field, with commas between them.
fn addresses(field: &str, several: bool) -> Vec<&str> {
    let next = |s: &str| s.match_indices(',').map(|m| m.0).find(|&i| s[i + 1..].split(',').next().is_some_and(|n| n.contains("://")));
    let mut out = Vec::new();
    let mut rest = field.trim();
    while let Some(at) = next(rest).filter(|_| several) {
        out.push(rest[..at].trim());
        rest = rest[at + 1..].trim();
    }
    out.push(rest);
    out
}

enum Left {
    App,
    Insecure,
    Nothing,
}

fn site(address: &str) -> Result<String, Left> {
    if address.is_empty() {
        return Err(Left::Nothing);
    }
    let Some((scheme, _)) = address.split_once("://") else {
        // Password managers let people type an address without "https://".
        let host = address.split('/').next().unwrap_or_default();
        return if host.contains('.') { passwords::site(&format!("https://{address}")).ok_or(Left::Nothing) } else { Err(Left::Nothing) };
    };
    passwords::site(address).ok_or(match scheme.to_ascii_lowercase().as_str() {
        "http" => Left::Insecure,
        "https" => Left::Nothing,
        _ => Left::App,
    })
}

/// Splits the text into lines and fields, with the number of the line each one starts on.
fn table(text: &str) -> Result<Table, String> {
    let bytes = text.as_bytes();
    let mut table = Table(Vec::new());
    let (mut at, mut line) = (0, 1);
    while at < bytes.len() {
        let (first, mut row) = (line, Vec::new());
        loop {
            let (field, next, breaks) = field(text, at).ok_or_else(|| {
                // What was read so far is wiped with the table.
                table.0.push((first, std::mem::take(&mut row)));
                format!("Line {first} of the file has a quotation mark that does not belong there or is never closed. The file may be cut off or damaged. Nothing was imported.")
            })?;
            row.push(field);
            line += breaks;
            at = next;
            match bytes.get(at) {
                Some(b',') => at += 1,
                _ => break,
            }
        }
        // The end of the line: CR LF, LF or CR.
        at += match &bytes[at..] {
            [b'\r', b'\n', ..] => 2,
            [] => 0,
            _ => 1,
        };
        line += 1;
        let blank = row.len() == 1 && row[0].is_empty();
        if !blank {
            table.0.push((first, row));
        }
    }
    Ok(table)
}

/// The field that starts at `at`, where it ends, and how many line breaks are in it. Each is allocated
/// once at its full size, so that no half-filled copy stays behind in memory.
fn field(text: &str, at: usize) -> Option<(String, usize, usize)> {
    let rest = &text[at..];
    let Some(quoted) = rest.strip_prefix('"') else {
        let end = rest.find([',', '\r', '\n']).unwrap_or(rest.len());
        return (!rest[..end].contains('"')).then(|| (rest[..end].to_string(), at + end, 0));
    };
    // Two marks stand for one; a single one closes the field.
    let bytes = quoted.as_bytes();
    let mut end = 0;
    loop {
        match (bytes.get(end)?, bytes.get(end + 1)) {
            (b'"', Some(b'"')) => end += 2,
            (b'"', None | Some(b',' | b'\r' | b'\n')) => break,
            (b'"', _) => return None,
            _ => end += 1,
        }
    }
    let mut out = String::with_capacity(end);
    let mut parts = quoted[..end].split("\"\"");
    out.push_str(parts.next()?);
    for part in parts {
        out.push('"');
        out.push_str(part);
    }
    let breaks = bytes[..end].iter().enumerate().filter(|&(i, b)| *b == b'\n' || *b == b'\r' && bytes.get(i + 1) != Some(&b'\n')).count();
    Some((out, at + end + 2, breaks))
}

/// The logins as Chromium browsers write and read them. None when Windows does not open one of the
/// passwords: a file with a gap in it would be taken for complete.
pub fn render(logins: &[Login]) -> Option<Secret> {
    const FIRST: &str = "name,url,username,password,note\r\n";
    let room = |l: &Login| 4 * l.site.len() + 2 * l.user.len() + 2 * l.sealed_len() + 16;
    let mut out = Secret::new(String::with_capacity(FIRST.len() + logins.iter().map(room).sum::<usize>()));
    out.push(FIRST);
    for l in logins {
        let password = l.password()?;
        let url = format!("{}/", l.site);
        for (text, end) in [(passwords::shown(&l.site), ","), (&url, ","), (&l.user, ","), (password.text(), ",\r\n")] {
            let quote = text.contains(['"', ',', '\r', '\n']) || text.trim() != text;
            if quote {
                out.push("\"");
            }
            for (i, part) in text.split('"').enumerate() {
                out.push(if i > 0 { "\"\"" } else { "" });
                out.push(part);
            }
            out.push(if quote { "\"" } else { "" });
            out.push(end);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<(String, String, String)> {
        read(text.as_bytes()).unwrap_or_else(|e| panic!("{e}")).entries.iter().map(|e| (e.site.clone(), e.user.clone(), e.password.text().to_string())).collect()
    }

    fn one(site: &str, user: &str, password: &str) -> Vec<(String, String, String)> {
        vec![(site.to_string(), user.to_string(), password.to_string())]
    }

    #[test]
    fn files_of_other_programs() {
        let a = one("https://a.example", "ann", "pass 1");
        assert_eq!(all("name,url,username,password,note\r\na.example,https://a.example/login?x=1,ann,pass 1,\r\n"), a, "Chromium");
        assert_eq!(all("\u{FEFF}name,url,username,password\nA,https://a.example/,ann,pass 1"), a, "a mark in front, no line end");
        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\
            \"https://a.example\",\"ann\",\"pass 1\",,\"https://a.example\",\"{1}\",\"1700000000000\",\"1700000000000\",\"1700000001000\"\n";
        assert_eq!(all(firefox), a, "Firefox");
        assert_eq!(read(firefox.as_bytes()).unwrap().entries[0].changed, Some(1_700_000_001));
        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,A,,,0,a.example,ann,pass 1,\n,,note,Secret,my note,,0,,,,\n";
        assert_eq!(all(bitwarden), a, "Bitwarden, an address without https and a note of its own");
        let f = read(bitwarden.as_bytes()).unwrap();
        assert_eq!((f.unusable, f.extras), (1, 1));
        assert_eq!(all("\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\"\n\"Root\",\"A\",\"ann\",\"pass 1\",\"https://a.example\",\"\",\"\"\n"), a, "KeePassXC");
    }

    #[test]
    fn several_addresses_in_one_field() {
        let text = "login_uri,login_username,login_password\n\"https://a.example/x,y,https://b.example,androidapp://c.example\",ann,p\n";
        let sites: Vec<String> = all(text).into_iter().map(|e| e.0).collect();
        assert_eq!(sites, ["https://a.example", "https://b.example"]);
        assert_eq!(read(text.as_bytes()).unwrap().apps, 1);
    }

    #[test]
    fn marks_commas_and_line_breaks() {
        let text = "url,username,password,note\n\"https://a.example/?a,b\",\"an\"\"n\",\"p,\"\"q\"\" \",\"two\r\nlines\"\n\nhttps://b.example,,\u{FC}\u{1F511},\n";
        assert_eq!(all(text), [one("https://a.example", "an\"n", "p,\"q\" "), one("https://b.example", "", "\u{FC}\u{1F511}")].concat());
        assert_eq!(read(text.as_bytes()).unwrap().extras, 1);
    }

    #[test]
    fn damaged_files_are_refused_as_a_whole() {
        let good = "url,username,password\nhttps://a.example,ann,p\n";
        for (tail, says) in [
            ("https://b.example,bob", "Line 3 of the file has 2 columns instead of 3"),
            ("https://b.example,bob,p,q\n", "Line 3 of the file has 4 columns"),
            ("https://b.example,bob,\"zebra", "Line 3 of the file has a quotation mark"),
            ("https://b.example,b\"ob,p\n", "Line 3 of the file has a quotation mark"),
            ("https://b.example,\"bob\"x,p\n", "Line 3 of the file has a quotation mark"),
            ("\"https://b.example\n\n\",bob,p\nhttps://c.example,cat\n", "Line 6 of the file has 2 columns"),
        ] {
            let e = read(format!("{good}{tail}").as_bytes()).err().unwrap();
            assert!(e.starts_with(says) && e.ends_with("Nothing was imported."), "{tail}: {e}");
            assert!(!e.contains("bob") && !e.contains("zebra"), "nothing of the file in a message");
        }
        for (other, says) in [(&b""[..], "first line"), (b"\n\n", "first line"), (b"<html>", "first line"), (b"site,name\na,b\n", "first line"), (b"url,username,password\nhttps://a.example,\xFF,p", "UTF-8"), (b"u\0r\0l\0", "first line")] {
            let e = read(other).err().unwrap();
            assert!(e.contains(says), "{e}");
        }
    }

    #[test]
    fn what_is_left_out_is_counted() {
        let long = "x".repeat(3_000);
        let text = format!(
            "url,username,password\nandroid://key@app.example/,ann,p\nchrome://FirefoxAccounts,ann,p\nhttp://a.example,ann,p\nhttps://a.example,ann,\nhttps://a.example,ann,{long}\n,ann,p\nlocalapp,ann,p\nhttp://127.0.0.1:81/x,ann,p\n"
        );
        let f = read(text.as_bytes()).unwrap();
        assert_eq!((f.entries.len(), f.apps, f.insecure, f.unusable), (1, 2, 1, 4));
        assert_eq!(f.entries[0].site, "http://127.0.0.1:81", "servers on this PC, as for saving");
    }

    #[test]
    fn the_same_login_twice() {
        let text = "url,username,password,timePasswordChanged\nhttps://a.example/1,ann,old,1000000\nhttps://a.example/2,ann,new,2000000\nhttps://a.example/3,ann,oldest,500000\n";
        assert_eq!(all(text), one("https://a.example", "ann", "new"));
        assert_eq!(read(text.as_bytes()).unwrap().twice, 2);
        assert_eq!(all("url,username,password\nhttps://a.example/1,ann,one\nhttps://a.example/2,ann,two\n"), one("https://a.example", "ann", "one"), "no dates: the first");
    }

    #[test]
    fn cut_anywhere_never_panics() {
        let text = "url,username,password\n\"https://a.example\",\"\u{E4}\"\"nn\",\"p\r\nq\"\r\nhttps://b.example,b,p";
        for end in 0..text.len() {
            let _ = read(&text.as_bytes()[..end]);
            let _ = read(&text.as_bytes()[end..]);
        }
    }
}
