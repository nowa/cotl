//! What the rules ask for, and which of it has a request.

use crate::target::Target;

/// What a rule asks an event for: `"GET /users/{id}"`, read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pattern {
    /// As the rule writes it.
    written: String,
    /// Nothing where it takes any.
    method: Option<String>,
    parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    /// This text.
    Is(String),
    /// A text that is not empty: `{name}`.
    One(String),
    /// All that is left, from here to the end: `{name...}`.
    Rest(String),
}

/// What stands on one side only says which of two patterns is to have a request, where a
/// path fits both.
#[derive(Clone, Debug)]
struct Route {
    pattern: Pattern,
    /// Whether the body is bytes, and not a text.
    is_bytes: bool,
    /// The numbers of the watches that ask for it.
    watches: Vec<i64>,
}

/// All that the rules ask for, so that the first that fits a request is the one that has it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Routes(Vec<Route>);

/// Who has a request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Chosen<'r> {
    pub(crate) is_bytes: bool,
    pub(crate) watches: &'r [i64],
    /// The text for each name.
    pub(crate) params: Vec<(&'r str, String)>,
}

/// Why no rule has a request.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Unasked {
    /// No rule asks for the path.
    Path,
    /// Rules ask for it with these methods.
    Method(String),
    /// The rest of the path begins with a `/`, and would be taken for a path from the root.
    Root,
}

impl Routes {
    /// What the watches ask for, each with its number, whether its event gives the body as
    /// bytes, and what it asks the event for.
    ///
    /// The error is a sentence for whoever wrote the rules.
    pub(crate) fn new<'a>(
        watches: impl Iterator<Item = (i64, bool, Option<&'a str>)>,
    ) -> Result<Self, String> {
        let mut routes: Vec<Route> = Vec::new();
        for (watch, is_bytes, asked) in watches {
            let Some(asked) = asked else {
                return Err(
                    "a rule does not say which requests it asks for, as \"GET /users/{id}\""
                        .to_owned(),
                );
            };
            let same = routes
                .iter_mut()
                .find(|route| route.is_bytes == is_bytes && route.pattern.written == asked);
            if let Some(same) = same {
                same.watches.push(watch);
                continue;
            }
            routes.push(Route {
                pattern: Pattern::read(asked).map_err(|why| format!("{asked:?}: {why}"))?,
                is_bytes,
                watches: vec![watch],
            });
        }
        for (at, one) in routes.iter().enumerate() {
            for other in &routes[at + 1..] {
                conflict(one, other, &routes)?;
            }
        }
        // What goes before another goes before all that the other goes before, and so before
        // more: this order has each in front of those that it goes before.
        let before = |one: &Route| {
            let others = routes.iter();
            others
                .filter(|other| one.pattern.goes_before(&other.pattern))
                .count()
        };
        let mut ordered: Vec<(usize, Route)> = routes
            .iter()
            .map(|one| (before(one), one.clone()))
            .collect();
        ordered.sort_by_key(|(before, _)| std::cmp::Reverse(*before));
        Ok(Self(ordered.into_iter().map(|(_, route)| route).collect()))
    }

    /// Who has a request with this method.
    pub(crate) fn choose(&self, method: &str, target: &Target) -> Result<Chosen<'_>, Unasked> {
        let parts = &target.parts;
        let with = |method: &str, is_any: bool| {
            self.0.iter().find(|route| {
                let takes = match &route.pattern.method {
                    Some(own) => own == method,
                    None => is_any,
                };
                takes && route.pattern.fits(parts)
            })
        };
        let chosen = match method {
            "HEAD" => with("HEAD", false).or_else(|| with("GET", true)),
            _ => with(method, true),
        };
        let Some(route) = chosen else {
            return Err(self.unasked(parts));
        };
        let params = route.pattern.params(parts);
        if params.iter().any(|(_, text)| text.starts_with('/')) {
            return Err(Unasked::Root);
        }
        Ok(Chosen {
            is_bytes: route.is_bytes,
            watches: &route.watches,
            params,
        })
    }

    fn unasked(&self, parts: &[String]) -> Unasked {
        let fitting = self.0.iter().filter(|route| route.pattern.fits(parts));
        let mut methods: Vec<&str> = fitting
            .filter_map(|route| route.pattern.method.as_deref())
            .collect();
        if methods.is_empty() {
            return Unasked::Path;
        }
        if methods.contains(&"GET") {
            methods.push("HEAD");
        }
        methods.sort_unstable();
        methods.dedup();
        Unasked::Method(methods.join(", "))
    }
}

/// Whether a request fits both, and nothing says which of them has it.
fn conflict(one: &Route, other: &Route, all: &[Route]) -> Result<(), String> {
    let (a, b) = (&one.pattern, &other.pattern);
    if a.goes_before(b) || b.goes_before(a) {
        return Ok(());
    }
    let method = match (&a.method, &b.method) {
        (Some(one), Some(other)) if one != other => return Ok(()),
        // `HEAD` is asked for by itself before it is taken for a `GET`.
        (Some(named), None) | (None, Some(named)) if named == "HEAD" => return Ok(()),
        (Some(named), _) | (None, Some(named)) => Some(named.clone()),
        (None, None) => None,
    };
    let Some(parts) = both(&a.parts, &b.parts) else {
        return Ok(());
    };
    let shared = Pattern {
        written: String::new(),
        method,
        parts,
    };
    // A third one has every request that fits both, and goes before each of them.
    let is_settled = all.iter().any(|third| {
        let third = &third.pattern;
        third.goes_before(a) && third.goes_before(b) && third.has_all_of(&shared)
    });
    if is_settled {
        return Ok(());
    }
    let example = shared.example();
    Err(match a.written == b.written {
        true => format!(
            "{:?} is asked for with its body as a text and as bytes: a request as {example:?} has it as one of them",
            a.written
        ),
        false => format!(
            "{:?} and {:?} both fit a request as {example:?}, and neither says more of its path than the other",
            a.written, b.written
        ),
    })
}

impl Pattern {
    fn read(written: &str) -> Result<Self, String> {
        // A space behind a `/` is one of the path.
        let (method, path) = match written.split_once(' ') {
            Some((method, path)) if !written.starts_with('/') => (Some(method), path),
            _ => (None, written),
        };
        if let Some(method) = method {
            let may_stand = |letter: char| {
                letter.is_ascii_uppercase() || letter.is_ascii_digit() || "-_".contains(letter)
            };
            if method.is_empty() || !method.chars().all(may_stand) {
                return Err(format!(
                    "the method {method:?} is not of capital letters, as GET, with one space behind it"
                ));
            }
            if method == "CONNECT" {
                return Err("a request with CONNECT has no path".to_owned());
            }
        }
        let Some(path) = path.strip_prefix('/') else {
            return Err("the path does not begin with a /".to_owned());
        };
        let mut parts = Vec::new();
        let mut names: Vec<&str> = Vec::new();
        let mut written_parts = path.split('/').peekable();
        while let Some(part) = written_parts.next() {
            let Some(name) = part
                .strip_prefix('{')
                .and_then(|part| part.strip_suffix('}'))
            else {
                parts.push(Part::Is(text(part)?));
                continue;
            };
            let (name, is_rest) = match name.strip_suffix("...") {
                Some(name) => (name, true),
                None => (name, false),
            };
            if !is_name(name) {
                return Err(format!(
                    "{part:?} has no name: it is letters, digits and _, as {{id}} or {{path...}}"
                ));
            }
            if names.contains(&name) {
                return Err(format!("the name {name:?} is there twice"));
            }
            names.push(name);
            if is_rest && written_parts.peek().is_some() {
                return Err(format!(
                    "{part:?} is the rest of the path, and something follows it"
                ));
            }
            parts.push(match is_rest {
                true => Part::Rest(name.to_owned()),
                false => Part::One(name.to_owned()),
            });
        }
        Ok(Self {
            written: written.to_owned(),
            method: method.map(str::to_owned),
            parts,
        })
    }

    fn fits(&self, parts: &[String]) -> bool {
        for (at, part) in self.parts.iter().enumerate() {
            let fits = match (part, parts.get(at)) {
                (Part::Rest(_), Some(_)) => return true,
                (Part::Is(text), Some(given)) => text == given,
                (Part::One(_), Some(given)) => !given.is_empty(),
                (_, None) => false,
            };
            if !fits {
                return false;
            }
        }
        self.parts.len() == parts.len()
    }

    /// The text for each name, of a path that fits.
    fn params(&self, parts: &[String]) -> Vec<(&str, String)> {
        let with_text = self
            .parts
            .iter()
            .zip(0..)
            .filter_map(|(part, at)| match part {
                Part::Is(_) => None,
                Part::One(name) => Some((name.as_str(), parts[at].clone())),
                Part::Rest(name) => Some((name.as_str(), parts[at..].join("/"))),
            });
        with_text.collect()
    }

    /// Whether this one has the requests that fit both: every path that fits it fits the
    /// other, and not the other way round; or the paths are the same, and it alone names
    /// its method.
    fn goes_before(&self, other: &Self) -> bool {
        if !is_within(&self.parts, &other.parts) {
            return false;
        }
        !is_within(&other.parts, &self.parts) || (self.method.is_some() && other.method.is_none())
    }

    /// Whether every request that fits the other fits this one.
    fn has_all_of(&self, other: &Self) -> bool {
        (self.method.is_none() || self.method == other.method)
            && is_within(&other.parts, &self.parts)
    }

    /// A request that fits.
    fn example(&self) -> String {
        let parts = self.parts.iter().map(|part| match part {
            Part::Is(text) | Part::One(text) | Part::Rest(text) => text.as_str(),
        });
        let path = parts.collect::<Vec<_>>().join("/");
        format!("{} /{path}", self.method.as_deref().unwrap_or("GET"))
    }
}

/// Whether every path that fits the first fits the second.
fn is_within(first: &[Part], second: &[Part]) -> bool {
    for at in 0.. {
        return match (first.get(at), second.get(at)) {
            (Some(_), Some(Part::Rest(_))) | (None, None) => true,
            (Some(Part::Is(one)), Some(Part::Is(other))) if one == other => continue,
            (Some(Part::Is(text)), Some(Part::One(_))) if !text.is_empty() => continue,
            (Some(Part::One(_)), Some(Part::One(_))) => continue,
            _ => false,
        };
    }
    false
}

/// The paths that fit both, which are those of one pattern again, or none.
fn both(first: &[Part], second: &[Part]) -> Option<Vec<Part>> {
    let mut parts = Vec::new();
    for at in 0.. {
        let part = match (first.get(at), second.get(at)) {
            (None, None) => break,
            (Some(Part::Rest(_)), Some(_)) => {
                parts.extend_from_slice(&second[at..]);
                break;
            }
            (Some(_), Some(Part::Rest(_))) => {
                parts.extend_from_slice(&first[at..]);
                break;
            }
            (Some(Part::Is(one)), Some(Part::Is(other))) if one == other => Part::Is(one.clone()),
            (Some(Part::Is(text)), Some(Part::One(_)))
            | (Some(Part::One(_)), Some(Part::Is(text)))
                if !text.is_empty() =>
            {
                Part::Is(text.clone())
            }
            (Some(Part::One(name)), Some(Part::One(_))) => Part::One(name.clone()),
            _ => return None,
        };
        parts.push(part);
    }
    Some(parts)
}

/// A part that is a text, as a request has it once its `%XX` are read.
fn text(part: &str) -> Result<String, String> {
    if part == "." || part == ".." {
        return Err(format!("no request has the part {part:?} in its path"));
    }
    if part.contains(['{', '}']) {
        return Err(format!(
            "{part:?} has a name beside a text: a {{name}} is a whole part"
        ));
    }
    if part.contains('%') {
        return Err(format!(
            "{part:?} has a %, and the path is written as it reads, as /a b"
        ));
    }
    let bad = |letter: char| letter.is_control() || "?#".contains(letter);
    if part.contains(bad) {
        return Err(format!("{part:?} has a character that no path has"));
    }
    Ok(part.to_owned())
}

fn is_name(text: &str) -> bool {
    let mut letters = text.chars();
    let is_first = |letter: char| letter.is_ascii_alphabetic() || letter == '_';
    letters.next().is_some_and(is_first)
        && letters.all(|letter| is_first(letter) || letter.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes(asked: &[&str]) -> Result<Routes, String> {
        let watches =
            asked
                .iter()
                .zip(1..)
                .map(|(asked, watch)| match asked.strip_prefix("bytes ") {
                    Some(asked) => (watch, true, Some(asked)),
                    None => (watch, false, Some(*asked)),
                });
        Routes::new(watches)
    }

    fn chosen(asked: &[&str], request: &str) -> String {
        let (method, target) = request.split_once(' ').expect("a request");
        let target = Target::read(target, "").expect("a target");
        match routes(asked).expect("routes").choose(method, &target) {
            Ok(Chosen {
                is_bytes,
                watches,
                params,
            }) => {
                let bytes = if is_bytes { " bytes" } else { "" };
                format!("{watches:?}{bytes} {params:?}")
            }
            Err(why) => format!("{why:?}"),
        }
    }

    #[test]
    fn a_path_fits_part_by_part() {
        for (asked, request, wanted) in [
            ("GET /", "GET /", "[1] []"),
            ("GET /", "GET /a", "Path"),
            ("/a", "PATCH /a", "[1] []"),
            ("/a", "GET /a/", "Path"),
            ("/a/", "GET /a", "Path"),
            ("/a/", "GET /a/", "[1] []"),
            ("/价格", "GET /%E4%BB%B7%E6%A0%BC", "[1] []"),
            ("/a b", "GET /a%20b", "[1] []"),
            ("/users/{id}", "GET /users/7", "[1] [(\"id\", \"7\")]"),
            ("/users/{id}", "GET /users/", "Path"),
            ("/users/{id}", "GET /users/7/", "Path"),
            ("/users/{id}", "GET /users", "Path"),
            (
                "/{a}/x/{b}",
                "GET /1/x/2",
                "[1] [(\"a\", \"1\"), (\"b\", \"2\")]",
            ),
            ("/files/{path...}", "GET /files/", "[1] [(\"path\", \"\")]"),
            (
                "/files/{path...}",
                "GET /files/a/b",
                "[1] [(\"path\", \"a/b\")]",
            ),
            (
                "/files/{path...}",
                "GET /files/a//b/",
                "[1] [(\"path\", \"a//b/\")]",
            ),
            ("/files/{path...}", "GET /files", "Path"),
            // From the root of the machine, where it is put behind a folder.
            ("/files/{path...}", "GET /files//etc/passwd", "Root"),
            ("/files/{path...}", "GET /files//", "Root"),
            ("/{all...}", "GET /", "[1] [(\"all\", \"\")]"),
            (
                "/{all...}",
                "GET /files//a",
                "[1] [(\"all\", \"files//a\")]",
            ),
            ("bytes PUT /a", "PUT /a", "[1] bytes []"),
            ("GET /a", "get /a", "Method(\"GET, HEAD\")"),
        ] {
            assert_eq!(chosen(&[asked], request), wanted, "{asked}: {request}");
        }
    }

    #[test]
    fn what_says_more_of_the_path_goes_before() {
        let asked = [
            "/{all...}",
            "GET /users/{rest...}",
            "GET /users/{id}",
            "GET /users/me",
            "/users/me",
            "POST /users/{id}",
            "HEAD /{all...}",
            "GET /users/me",
        ];
        for (request, wanted) in [
            ("GET /users/me", "[4, 8] []"),
            ("PUT /users/me", "[5] []"),
            ("POST /users/me", "[5] []"),
            ("GET /users/7", "[3] [(\"id\", \"7\")]"),
            ("POST /users/7", "[6] [(\"id\", \"7\")]"),
            ("PUT /users/7", "[1] [(\"all\", \"users/7\")]"),
            ("GET /users/7/a", "[2] [(\"rest\", \"7/a\")]"),
            ("GET /b", "[1] [(\"all\", \"b\")]"),
            // One that names `HEAD` goes before every one that does not.
            ("HEAD /users/me", "[7] [(\"all\", \"users/me\")]"),
        ] {
            assert_eq!(chosen(&asked, request), wanted, "{request}");
            // The order of the rules is of no account.
            let turned: Vec<&str> = asked.iter().rev().copied().collect();
            let params = |said: &str| said.split_once("] ").map(|(_, params)| params.to_owned());
            assert_eq!(
                params(&chosen(&turned, request)),
                params(wanted),
                "{request}"
            );
        }
        assert_eq!(chosen(&["GET /a", "/a"], "HEAD /a"), "[1] []");
        assert_eq!(chosen(&["/a"], "HEAD /a"), "[1] []");
    }

    #[test]
    fn a_path_without_the_method_says_which_there_are() {
        let asked = ["POST /a", "GET /{b}", "HEAD /a", "DELETE /c", "HEAD /d"];
        for (request, wanted) in [
            ("PUT /a", "Method(\"GET, HEAD, POST\")"),
            ("PUT /b", "Method(\"GET, HEAD\")"),
            ("GET /c", "[2] [(\"b\", \"c\")]"),
            ("PUT /c", "Method(\"DELETE, GET, HEAD\")"),
            ("PUT /a/b", "Path"),
        ] {
            assert_eq!(chosen(&asked, request), wanted, "{request}");
        }
        assert_eq!(chosen(&["HEAD /d"], "GET /d"), "Method(\"HEAD\")");
    }

    #[test]
    fn two_that_fit_one_request_need_an_order() {
        for (asked, example) in [
            (
                &["GET /posts/{id}", "GET /{kind}/latest"][..],
                Some("GET /posts/latest"),
            ),
            (
                &["/posts/{id}", "/{kind}/latest"],
                Some("GET /posts/latest"),
            ),
            (
                &["/posts/{id}", "POST /{kind}/latest"],
                Some("POST /posts/latest"),
            ),
            (&["/a/{x...}", "/{y}/b"], Some("GET /a/b")),
            (&["/{x}/b/{r...}", "/a/{y}/c"], Some("GET /a/b/c")),
            (&["/{x}/b/{r...}", "/a/{s...}"], Some("GET /a/b/r")),
            // The same requests by other names.
            (&["/users/{id}", "/users/{name}"], Some("GET /users/id")),
            (&["/{a...}", "/{b...}"], Some("GET /b")),
            (&["GET /a", "bytes GET /a"], Some("GET /a")),
            (&["GET /posts/{id}", "POST /{kind}/latest"], None),
            (&["/posts/{id}", "/{kind}/latest/"], None),
            (&["/posts/{id}", "/{kind}/"], None),
            (&["/a/{b}", "/a"], None),
            (&["/a/{b...}", "/a"], None),
            (&["/a/{b...}", "/a/{c}"], None),
            (&["GET /users/{id}", "/users/{name}"], None),
            (&["GET /a", "bytes /a"], None),
            (&["GET /a", "bytes POST /a"], None),
            (&["HEAD /posts/{id}", "/{kind}/latest"], None),
            (&["HEAD /posts/{id}", "GET /{kind}/latest"], None),
            (
                &["HEAD /posts/{id}", "HEAD /{kind}/latest"],
                Some("HEAD /posts/latest"),
            ),
            // A third one has all that fits both.
            (&["/posts/{id}", "/{kind}/latest", "/posts/latest"], None),
            (
                &["/posts/{id}", "/{kind}/latest", "GET /posts/latest"],
                Some("GET /posts/latest"),
            ),
            (
                &["GET /posts/{id}", "/{kind}/latest", "GET /posts/latest"],
                None,
            ),
            (&["/a/{x}/{r...}", "/{y}/b/{s...}", "/a/b/{t...}"], None),
            (
                &["/a/{x}/{r...}", "/{y}/b/{s...}", "/a/b/{t}"],
                Some("GET /a/b/s"),
            ),
        ] {
            let found = routes(asked).map(drop);
            match example {
                Some(example) => {
                    let error = found.expect_err("no order");
                    let example = format!("{example:?}");
                    assert!(error.contains(&example), "{asked:?}: {error}");
                }
                None => assert_eq!(found, Ok(()), "{asked:?}"),
            }
        }
    }

    #[test]
    fn what_is_no_pattern_is_told() {
        for (asked, said) in [
            ("", "does not begin with a /"),
            ("GET", "does not begin with a /"),
            ("GET users", "does not begin with a /"),
            ("get /a", "the method \"get\""),
            (" /a", "the method \"\""),
            ("GET  /a", "does not begin with a /"),
            ("CONNECT /a", "CONNECT has no path"),
            ("/a%20b", "has a %"),
            ("/a?b", "has a character that no path has"),
            ("/a#b", "has a character that no path has"),
            ("/a\tb", "has a character that no path has"),
            ("/a/../b", "no request has the part \"..\""),
            ("/./b", "no request has the part \".\""),
            ("/{}", "has no name"),
            ("/{...}", "has no name"),
            ("/{1a}", "has no name"),
            ("/{a-b}", "has no name"),
            ("/{a}/{a}", "the name \"a\" is there twice"),
            ("/{a}/{a...}", "the name \"a\" is there twice"),
            ("/{a...}/b", "something follows it"),
            ("/{a...}/", "something follows it"),
            ("/v{a}", "a {name} is a whole part"),
            ("/{a}.json", "a {name} is a whole part"),
        ] {
            let error = routes(&[asked]).map(drop).expect_err("no pattern");
            assert!(error.contains(said), "{asked}: {error}");
        }
        let error = Routes::new([(1, false, None)].into_iter()).map(drop);
        assert!(
            error
                .expect_err("nothing asked")
                .contains("does not say which requests")
        );
    }
}
