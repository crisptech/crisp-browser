//! A minimal JSON writer, so the report needs no serialization crate.

use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    pub fn obj(pairs: Vec<(&str, J)>) -> J {
        J::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn str(s: impl Into<String>) -> J {
        J::Str(s.into())
    }

    pub fn pretty(&self) -> String {
        let mut s = String::new();
        self.write(&mut s, 0);
        s.push('\n');
        s
    }

    fn write(&self, out: &mut String, ind: usize) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Int(i) => write!(out, "{i}").unwrap(),
            J::Num(n) if n.is_finite() => {
                let r = (n * 100.0).round() / 100.0;
                write!(out, "{r}").unwrap()
            }
            J::Num(_) => out.push_str("null"),
            J::Str(s) => escape(s, out),
            J::Arr(a) if a.is_empty() => out.push_str("[]"),
            J::Arr(a) => {
                out.push_str("[\n");
                for (i, v) in a.iter().enumerate() {
                    out.push_str(&"  ".repeat(ind + 1));
                    v.write(out, ind + 1);
                    out.push_str(if i + 1 < a.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(ind));
                out.push(']');
            }
            J::Obj(o) if o.is_empty() => out.push_str("{}"),
            J::Obj(o) => {
                out.push_str("{\n");
                for (i, (k, v)) in o.iter().enumerate() {
                    out.push_str(&"  ".repeat(ind + 1));
                    escape(k, out);
                    out.push_str(": ");
                    v.write(out, ind + 1);
                    out.push_str(if i + 1 < o.len() { ",\n" } else { "\n" });
                }
                out.push_str(&"  ".repeat(ind));
                out.push('}');
            }
        }
    }
}

fn escape(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_and_nests() {
        let j = J::obj(vec![("a", J::str("q\"\\\n\u{1}")), ("b", J::Arr(vec![J::Int(1), J::Num(2.345), J::Bool(true), J::Null])), ("c", J::Obj(vec![]))]);
        let s = j.pretty();
        assert!(s.contains(r#""a": "q\"\\\n\u0001""#), "{s}");
        assert!(s.contains("2.35") || s.contains("2.34"), "{s}");
        assert!(s.contains("\"c\": {}"));
    }

    #[test]
    fn non_finite_numbers_become_null() {
        assert_eq!(J::Num(f64::NAN).pretty().trim(), "null");
    }
}
