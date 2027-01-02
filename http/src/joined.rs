//! An address that is written from another one.

/// The address that a `location` stands for in the answer to a request of `base`, as RFC 3986
/// completes it (section 5.2). `base` is the whole address that was asked. What comes out is
/// held to nothing: who goes there reads it as an address first.
#[must_use]
pub fn joined(base: &str, location: &str) -> String {
    let base = &base[..base.find('#').unwrap_or(base.len())];
    if has_scheme(location) {
        return location.to_owned();
    }
    let scheme = base.find(':').map_or(0, |colon| colon + 1);
    if location.starts_with("//") {
        return format!("{}{location}", &base[..scheme]);
    }
    let host = scheme
        + if base[scheme..].starts_with("//") {
            2
        } else {
            0
        };
    let path = base[host..]
        .find(['/', '?'])
        .map_or(base.len(), |at| host + at);
    let query = base[path..].find('?').map_or(base.len(), |at| path + at);
    // What stands before the path that is then written.
    let (root, of_base) = (&base[..path], &base[path..query]);
    let end = location.find(['?', '#']).unwrap_or(location.len());
    let (of_location, behind) = location.split_at(end);
    match of_location.chars().next() {
        None if behind.starts_with('?') => format!("{root}{of_base}{behind}"),
        None => format!("{base}{behind}"),
        Some('/') => format!("{root}{}{behind}", without_dots(of_location)),
        Some(_) => {
            let folder = &of_base[..of_base.rfind('/').map_or(0, |at| at + 1)];
            let folder = if folder.is_empty() { "/" } else { folder };
            format!(
                "{root}{}{behind}",
                without_dots(&format!("{folder}{of_location}"))
            )
        }
    }
}

fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    scheme.starts_with(|first: char| first.is_ascii_alphabetic())
        && (scheme.bytes())
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
}

/// A path that begins with `/`, with its `.` and `..` done.
fn without_dots(path: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut parts = path[1..].split('/').peekable();
    while let Some(part) = parts.next() {
        let is_last = parts.peek().is_none();
        match part {
            "." | ".." => {
                if part == ".." {
                    kept.pop();
                }
                // A folder stays one.
                if is_last {
                    kept.push("");
                }
            }
            part => kept.push(part),
        }
    }
    format!("/{}", kept.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples of RFC 3986, sections 5.4.1 and 5.4.2.
    #[test]
    fn a_location_is_completed_as_rfc_3986_says() {
        for (location, address) in [
            ("g:h", "g:h"),
            ("g", "http://a/b/c/g"),
            ("./g", "http://a/b/c/g"),
            ("g/", "http://a/b/c/g/"),
            ("/g", "http://a/g"),
            ("//g", "http://g"),
            ("?y", "http://a/b/c/d;p?y"),
            ("g?y", "http://a/b/c/g?y"),
            ("#s", "http://a/b/c/d;p?q#s"),
            ("g#s", "http://a/b/c/g#s"),
            ("g?y#s", "http://a/b/c/g?y#s"),
            (";x", "http://a/b/c/;x"),
            ("g;x", "http://a/b/c/g;x"),
            ("g;x?y#s", "http://a/b/c/g;x?y#s"),
            ("", "http://a/b/c/d;p?q"),
            (".", "http://a/b/c/"),
            ("./", "http://a/b/c/"),
            ("..", "http://a/b/"),
            ("../", "http://a/b/"),
            ("../g", "http://a/b/g"),
            ("../..", "http://a/"),
            ("../../", "http://a/"),
            ("../../g", "http://a/g"),
            ("../../../g", "http://a/g"),
            ("../../../../g", "http://a/g"),
            ("/./g", "http://a/g"),
            ("/../g", "http://a/g"),
            ("g.", "http://a/b/c/g."),
            (".g", "http://a/b/c/.g"),
            ("g..", "http://a/b/c/g.."),
            ("..g", "http://a/b/c/..g"),
            ("./../g", "http://a/b/g"),
            ("./g/.", "http://a/b/c/g/"),
            ("g/./h", "http://a/b/c/g/h"),
            ("g/../h", "http://a/b/c/h"),
            ("g;x=1/./y", "http://a/b/c/g;x=1/y"),
            ("g;x=1/../y", "http://a/b/c/y"),
            ("g?y/./x", "http://a/b/c/g?y/./x"),
            ("g?y/../x", "http://a/b/c/g?y/../x"),
            ("g#s/./x", "http://a/b/c/g#s/./x"),
            ("g#s/../x", "http://a/b/c/g#s/../x"),
        ] {
            assert_eq!(
                joined("http://a/b/c/d;p?q", location),
                address,
                "{location}"
            );
        }
    }

    #[test]
    fn a_base_may_have_no_path_and_a_location_may_be_anything() {
        for (base, location, address) in [
            ("https://a:1", "g", "https://a:1/g"),
            ("https://a?b", "g", "https://a/g"),
            ("https://a?b/c", "?d", "https://a?d"),
            ("https://a#b/c", "", "https://a"),
            ("https://a/b/", "http://c/d", "http://c/d"),
            ("https://a/b//c", "../d", "https://a/b/d"),
            // No scheme stands before this colon.
            ("https://a/b", "1:2", "https://a/1:2"),
            ("https://a/b", "ä b", "https://a/ä b"),
            ("", "", ""),
            ("ä", "ö/..", "ä/"),
        ] {
            assert_eq!(joined(base, location), address, "{base} {location}");
        }
    }
}
