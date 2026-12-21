//! The functions of paths: `path.name`, `path.stem`, `path.ext`, `path.parent`,
//! `path.join`, `path.normal`, `path.ancestors`, `path.within` and `path.relative`.
//!
//! Each reads the text of a path and nothing else: no file is looked at, and no link
//! is followed. The parts of a path stand between `/`.

use super::given::{Given, push};
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::{Text, Value};

/// A path without the `/` at its end, where it is more than `/`.
fn without_end(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() && !path.is_empty() {
        "/"
    } else {
        trimmed
    }
}

/// The last part of a path. `/` has none.
fn name_of(path: &str) -> &str {
    let path = without_end(path);
    path.rsplit('/').next().unwrap_or("")
}

/// Where the dot of a name's ending is: one that is neither its first nor its last
/// character, so that `.bashrc` and `..` have no ending.
fn ending_dot(name: &str) -> Option<usize> {
    name.rfind('.').filter(|at| *at > 0 && *at + 1 < name.len())
}

/// The path without its last part: `.` for one part that hangs on nothing, and `/` for
/// what stands directly under it and for itself.
fn parent_of(path: &str) -> &str {
    let path = without_end(path);
    match path.rfind('/') {
        None => ".",
        Some(at) => without_end(&path[..=at]),
    }
}

/// The path of a function, counted as gone through.
fn path<'a>(given: &Given<'a>, at: usize, work: &mut Work) -> Fallible<&'a Text> {
    let path = given.text(at)?;
    work.through_text(path.bytes())?;
    Ok(path)
}

pub(super) fn name(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::text(name_of(path(given, 0, work)?.as_str())))
}

pub(super) fn stem(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let name = name_of(path(given, 0, work)?.as_str());
    Ok(Value::text(
        ending_dot(name).map_or(name, |dot| &name[..dot]),
    ))
}

pub(super) fn ext(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let name = name_of(path(given, 0, work)?.as_str());
    Ok(Value::text(
        ending_dot(name).map_or("", |dot| &name[dot + 1..]),
    ))
}

pub(super) fn parent(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::text(parent_of(path(given, 0, work)?.as_str())))
}

/// Paths as one. Each part stands after what is before it, with a `/` between them; a
/// part that begins at `/` stands in place of what is before it, and an empty part
/// adds nothing. The parts are a path and the path after it, or the paths of a list,
/// with one more after them or not.
pub(super) fn join(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let last = given.may_text(1)?;
    let parts: &[Value] = match given.value(0) {
        Value::List(parts) => parts.as_slice(),
        Value::Text(_) => std::slice::from_ref(given.value(0)),
        _ => return Err(given.wrong(0, "a path, or a list of paths")),
    };
    let last = last.map(|last| Value::Text(last.clone()));
    let mut joined = String::new();
    for part in parts.iter().chain(&last) {
        let Value::Text(part) = part else {
            return Err(given.wrong(0, "a path, or a list of paths"));
        };
        work.through_text(part.bytes())?;
        if part.as_str().starts_with('/') {
            joined.clear();
        } else if !joined.is_empty() && !joined.ends_with('/') && !part.is_empty() {
            joined.push('/');
        }
        joined.push_str(part.as_str());
        work.text_fits(joined.len())?;
    }
    work.make_text(joined.len())?;
    Ok(Value::text(joined))
}

/// The parts of a path without `.` and `..`, and whether it begins at `/`. A `..` that
/// would lead above `/` is dropped, and one at the head of a path that begins
/// elsewhere stays.
fn normal_parts(path: &str) -> (bool, Vec<&str>) {
    let rooted = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => match parts.last() {
                Some(&last) if last != ".." => {
                    parts.pop();
                }
                _ if rooted => {}
                _ => parts.push(".."),
            },
            part => parts.push(part),
        }
    }
    (rooted, parts)
}

fn written(rooted: bool, parts: &[&str]) -> String {
    match (rooted, parts.is_empty()) {
        (true, _) => format!("/{}", parts.join("/")),
        (false, true) => ".".to_owned(),
        (false, false) => parts.join("/"),
    }
}

pub(super) fn normal(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (rooted, parts) = normal_parts(path(given, 0, work)?.as_str());
    Ok(Value::text(written(rooted, &parts)))
}

/// The folders above a path, the nearest first, up to `/` or to `.`.
pub(super) fn ancestors(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let mut path = without_end(path(given, 0, work)?.as_str());
    let mut above = Vec::new();
    while !matches!(path, "/" | "." | "") {
        path = parent_of(path);
        // Each is a text that is made: a path of many parts has many folders above it.
        work.through_text(path.len())?;
        push(&mut above, Value::text(path), work)?;
    }
    Ok(Value::list(above))
}

pub(super) fn within(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (path, root) = (
        normal_parts(path(given, 0, work)?.as_str()),
        normal_parts(path(given, 1, work)?.as_str()),
    );
    // A root that leads above where it begins holds what cannot be told from here.
    let known = path.0 == root.0 && root.1.first() != Some(&"..");
    Ok(Value::bool(
        known && path.1.starts_with(&root.1) && path.1.first() != Some(&".."),
    ))
}

/// The path that leads from `root` to a path, with `..` for each part of `root` that
/// the path does not lie under.
pub(super) fn relative(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (path, root) = (
        normal_parts(path(given, 0, work)?.as_str()),
        normal_parts(path(given, 1, work)?.as_str()),
    );
    if path.0 != root.0 {
        return Err(given.fail(
            FailureCode::BadInput,
            "one of the two paths begins at `/` and the other does not",
        ));
    }
    let shared = path
        .1
        .iter()
        .zip(&root.1)
        .take_while(|(a, b)| a == b)
        .count();
    if root.1[shared..].contains(&"..") {
        return Err(given.fail(
            FailureCode::BadInput,
            "`root` leads above where it begins, and the way back is not in its text",
        ));
    }
    let mut parts = vec![".."; root.1.len() - shared];
    parts.extend(&path.1[shared..]);
    Ok(Value::text(written(false, &parts)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_path() {
        for (path, name, stem, ending, parent) in [
            ("/srv/app/api", "api", "api", "", "/srv/app"),
            ("/srv/app/", "app", "app", "", "/srv"),
            ("/srv", "srv", "srv", "", "/"),
            ("/", "", "", "", "/"),
            ("//", "", "", "", "/"),
            ("", "", "", "", "."),
            ("api", "api", "api", "", "."),
            ("src/main.rs", "main.rs", "main", "rs", "src"),
            ("a.tar.gz", "a.tar.gz", "a.tar", "gz", "."),
            ("/home/me/.bashrc", ".bashrc", ".bashrc", "", "/home/me"),
            ("a//b", "b", "b", "", "a"),
            ("..", "..", "..", "", "."),
            ("notes.", "notes.", "notes.", "", "."),
        ] {
            let name_found = name_of(path);
            assert_eq!(name_found, name, "{path}");
            assert_eq!(
                ending_dot(name_found).map_or(name_found, |dot| &name_found[..dot]),
                stem,
                "{path}"
            );
            assert_eq!(
                ending_dot(name_found).map_or("", |dot| &name_found[dot + 1..]),
                ending,
                "{path}"
            );
            assert_eq!(parent_of(path), parent, "{path}");
        }
    }

    #[test]
    fn a_path_made_normal() {
        for (path, normal) in [
            ("/srv/app/../api/./x/", "/srv/api/x"),
            ("/..", "/"),
            ("/", "/"),
            ("", "."),
            ("./a", "a"),
            ("a/..", "."),
            ("../a/../../b", "../../b"),
            ("a//b///c", "a/b/c"),
        ] {
            let (rooted, parts) = normal_parts(path);
            assert_eq!(written(rooted, &parts), normal, "{path}");
        }
    }
}
