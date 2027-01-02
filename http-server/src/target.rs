//! What a request asks for: its path and what follows the `?`.

use std::collections::BTreeMap;

/// The target of a request, read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    /// What stands between the `/`, one at least. None has a `/`, and none is `.` or `..`.
    pub(crate) parts: Vec<String>,
    /// Of each name its texts, in the order in which the names came first.
    pub(crate) query: Vec<(String, Vec<String>)>,
}

impl Target {
    /// Reads a target, of which nothing is taken that two programs could read in two ways.
    /// The host is what the header of that name says.
    pub(crate) fn read(target: &str, host: &str) -> Option<Self> {
        let path = match target.starts_with('/') {
            true => target,
            // A whole address, as a proxy is asked with. It names the host that it is for.
            false => {
                let (scheme, behind) = target.split_once("://")?;
                let is_known = ["http", "https"]
                    .iter()
                    .any(|one| one.eq_ignore_ascii_case(scheme));
                let end = behind.find(['/', '?']).unwrap_or(behind.len());
                let (of_address, path) = behind.split_at(end);
                if !is_known || !of_address.eq_ignore_ascii_case(host) {
                    return None;
                }
                path
            }
        };
        if path.contains('#') {
            return None;
        }
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let parts = path.strip_prefix('/').unwrap_or(path).split('/');
        Some(Self {
            parts: parts.map(part).collect::<Option<_>>()?,
            query: query_of(query)?,
        })
    }

    /// The path as the rules see it.
    pub(crate) fn path(&self) -> String {
        format!("/{}", self.parts.join("/"))
    }
}

/// A part of a path. One with a `/` would be two parts for another program, and `..` would
/// lead another where it opens a file.
fn part(written: &str) -> Option<String> {
    let part = decoded(written.as_bytes())?;
    (!part.contains('/') && part != "." && part != "..").then_some(part)
}

fn query_of(written: &str) -> Option<Vec<(String, Vec<String>)>> {
    let mut query: Vec<(String, Vec<String>)> = Vec::new();
    // Where each name is, since a request may have thousands.
    let mut places: BTreeMap<String, usize> = BTreeMap::new();
    for pair in written.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        let spaced = |text: &str| decoded(text.replace('+', " ").as_bytes());
        let (name, value) = (spaced(name)?, spaced(value)?);
        let at = *places.entry(name).or_insert_with_key(|name| {
            query.push((name.clone(), Vec::new()));
            query.len() - 1
        });
        query[at].1.push(value);
    }
    Some(query)
}

/// The text with each `%XX` as its byte. It is UTF-8 and has no NUL, which would end it for
/// another program.
fn decoded(written: &[u8]) -> Option<String> {
    let digit = |byte: Option<&u8>| char::from(*byte?).to_digit(16);
    let mut bytes = Vec::with_capacity(written.len());
    let mut at = 0;
    while let Some(byte) = written.get(at) {
        if *byte == b'%' {
            let (high, low) = (digit(written.get(at + 1))?, digit(written.get(at + 2))?);
            bytes.push((high * 16 + low) as u8);
            at += 3;
        } else {
            bytes.push(*byte);
            at += 1;
        }
    }
    let text = String::from_utf8(bytes).ok()?;
    (!text.contains('\0')).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(target: &str) -> Option<String> {
        let target = Target::read(target, "a.example:80")?;
        Some(format!("{} {:?}", target.path(), target.query))
    }

    #[test]
    fn a_path_and_a_query_are_read() {
        for (target, wanted) in [
            ("/", "/ []"),
            ("/a/b", "/a/b []"),
            ("/a/", "/a/ []"),
            ("//a", "//a []"),
            ("/%E4%BB%B7%e6%a0%bc/a%20b", "/价格/a b []"),
            ("/a+b", "/a+b []"),
            ("/a%3Fb%23c%25", "/a?b#c% []"),
            // Read once: what is there then is a text.
            ("/%252e%252E", "/%2e%2E []"),
            ("/...", "/... []"),
            ("/a?", "/a []"),
            (
                "/?a=1&b&a=2&=c&a=",
                r#"/ [("a", ["1", "2", ""]), ("b", [""]), ("", ["c"])]"#,
            ),
            (
                "/?a=b=c&&d+e=%2F+%2B",
                r#"/ [("a", ["b=c"]), ("d e", ["/ +"])]"#,
            ),
            ("/?a?b", r#"/ [("a?b", [""])]"#),
            // The form that a proxy is asked with.
            ("http://A.example:80/b?c", r#"/b [("c", [""])]"#),
            ("HTTPS://a.example:80", "/ []"),
            ("http://a.example:80?c=d", r#"/ [("c", ["d"])]"#),
        ] {
            assert_eq!(read(target).as_deref(), Some(wanted), "{target}");
        }
    }

    #[test]
    fn what_another_program_could_read_otherwise_is_refused() {
        for target in [
            "*",
            "a.example:80",
            "a",
            "",
            "http://b.example/",
            "http://a.example/",
            "http://x@a.example:80/",
            "ftp://a.example:80/",
            "/a#b",
            "/a?b#c",
            "/%",
            "/%4",
            "/%4g",
            "/%+4",
            "/?a=%",
            "/?%zz=a",
            "/%00",
            "/?a=%00",
            "/%ff",
            "/?a=%C3",
            "/a%2Fb",
            "/a%2fb",
            "/.",
            "/..",
            "/a/../b",
            "/a/%2e%2E/b",
            "/a/%2e",
            "/./a",
        ] {
            assert_eq!(read(target), None, "{target}");
        }
    }
}
