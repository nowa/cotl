//! A file that uses another (RFC 0017, "The language: a file that uses another").
//!
//! This crate reaches no file: the host hands over the text of each file that is used.
//! A used file is read at the place of the file that uses it, once, whoever uses it. An
//! error in it is an error of the file that uses it, and two files must not use one
//! another, by any chain.

use crate::ahead::{self, Gives};
use crate::tables::HashMap;
use std::fmt;
use std::rc::Rc;

use crate::CHECKS;
use crate::finding::{Code, Found, Level};
use crate::flow::Flow;
use crate::form::{Form, UseOf};
use crate::host::Host;
use crate::names::{self, Exports, Used as Given};
use crate::parse;
use crate::pattern::Together;
use crate::span::{Lines, Span};
use crate::tree::ItemKind;

/// The files that a file takes with `use`, as its host finds them.
pub trait Files {
    /// The file that `path` names where the file `from` writes it: the path is taken
    /// from the folder of `from`.
    ///
    /// # Errors
    ///
    /// Where the host hands no such file over, with the reason in a few words, as a
    /// file that is not there: the finding at the `use` says them after the path.
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError>;
}

/// Why a host hands no file over for a `use`, in a few words: [`Files::used`].
///
/// A text becomes one with `into` or with `?`, and so does an error of
/// [`std::io`], by what it says of itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UseError {
    message: String,
}

impl UseError {
    /// An error with its reason.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The reason, in a few words.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for UseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UseError {}

impl From<String> for UseError {
    fn from(message: String) -> Self {
        Self { message }
    }
}

impl From<&str> for UseError {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

impl From<std::io::Error> for UseError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

/// A file that another uses.
#[derive(Clone, Debug)]
pub struct Used {
    /// The name under which the host knows the file. One file has one name, by whatever
    /// path it was reached, so that files which use one another are seen.
    pub name: String,
    /// Its text.
    pub text: String,
}

/// How many files may use one another in a row. A longer row is told of, and is not
/// followed: each file in it is read inside the reading of the one before.
const DEEPEST: usize = 64;

/// A used file as it was read.
struct Read {
    exports: Rc<Exports>,
    /// How many errors it has, and the first of them: its code, and where it is and
    /// what it says.
    errors: usize,
    first: Option<(Code, String)>,
}

pub(crate) struct Reader<'h, 'f> {
    host: &'h Host,
    files: Option<&'f mut dyn Files>,
    /// The files that are being read, each inside the one before it.
    open: Vec<String>,
    read: HashMap<String, Rc<Read>>,
    /// The forms of the used files that were made, each before any file that uses it.
    forms: Vec<Form>,
    /// Which kinds of value each of those files gives, by the number of its form.
    gives: Vec<Gives<'h>>,
    /// The types that those files write.
    shapes: ahead::Shapes,
    /// What the patterns of all these files hold.
    patterns: Together,
    /// Whether a file is loaded whatever kinds its values have.
    any_kinds: bool,
    /// The work that is left for the nearest names, where a host has one amount of
    /// it for several files. Without it each text has its own.
    near: Option<&'f mut u64>,
}

impl<'h, 'f> Reader<'h, 'f> {
    pub(crate) fn new(host: &'h Host, files: Option<&'f mut dyn Files>) -> Self {
        Self {
            host,
            files,
            open: Vec::new(),
            read: HashMap::default(),
            forms: Vec::new(),
            gives: Vec::new(),
            shapes: ahead::Shapes::default(),
            patterns: Together::default(),
            any_kinds: false,
            near: None,
        }
    }

    /// Loads a file whose values are of kinds that are never taken where they are used.
    pub(crate) const fn of_any_kinds(mut self) -> Self {
        self.any_kinds = true;
        self
    }

    /// Spends, for the nearest names, what is left of the work that a host has for
    /// several files, and takes from it what was spent.
    pub(crate) fn within(mut self, near: &'f mut u64) -> Self {
        self.near = Some(near);
        self
    }

    /// Reads a file at the place, with the files that it uses, and gives what is found
    /// in it and what it gives to a file that uses it.
    pub(crate) fn file(&mut self, name: &str, source: &str) -> (Vec<Found>, Exports) {
        let (found, exports, _) = self.read_file(name, source, false);
        (found, exports)
    }

    /// Reads a file with the files that it uses, and makes the forms that are run
    /// where it has no error: those of the files that it uses, each before any file
    /// that uses it, and its own last.
    pub(crate) fn load(&mut self, name: &str, source: &str) -> (Vec<Found>, Option<Vec<Form>>) {
        let (found, _, form) = self.read_file(name, source, true);
        let forms = form.map(|(form, _)| {
            let mut forms = std::mem::take(&mut self.forms);
            // Most files use no other, and a `push` alone would take room for four.
            forms.reserve_exact(1);
            forms.push(form);
            forms
        });
        (found, forms)
    }

    /// Reads one file, with the files that it uses. Where it has no error its form comes
    /// with it, and which kinds of value it gives. `is_run` says that the kinds are worked out
    /// for the engine too, and for the files that it uses with what it asks of them.
    fn read_file(
        &mut self,
        name: &str,
        source: &str,
        is_run: bool,
    ) -> (Vec<Found>, Exports, Option<(Form, Gives<'h>)>) {
        let limit = usize::try_from(self.host.place().limits().file).unwrap_or(usize::MAX);
        let parsed = parse::parse(source, limit);
        // Names are looked for once the text is of the grammar.
        if !parsed.whole {
            return (parsed.findings, Exports::default(), None);
        }
        let mut found = parsed.findings;
        let mut used: Vec<Given<'_>> = Vec::new();
        // The files that were read, each with where its `use` stands.
        let mut uses: Vec<UseOf> = Vec::new();
        self.open.push(name.to_owned());
        for item in &parsed.file.items {
            let ItemKind::Use {
                path,
                path_span,
                name: word,
                ..
            } = &item.kind
            else {
                continue;
            };
            let exports = match self.files.as_mut().map(|files| files.used(name, path)) {
                // No host hands files over: what is taken from them is not checked.
                None => None,
                Some(Err(why)) => {
                    found.push(Found::syntax(
                        *path_span,
                        format!("the file `{path}` cannot be used: {why}"),
                    ));
                    None
                }
                Some(Ok(file)) => self.used(file, path, *path_span, &mut found),
            };
            if let Some(form) = exports.as_ref().and_then(|exports| exports.form) {
                uses.push(UseOf {
                    span: *path_span,
                    path: path.clone(),
                    form,
                });
            }
            used.push((&word.text, exports));
        }
        self.open.pop();
        // The work for the nearest names is that of the text, or what is left of the work
        // that a host has for several texts.
        let mut of_the_text = names::NEAR_WORK;
        let near = self.near.as_deref_mut().unwrap_or(&mut of_the_text);
        let limits = self.host.place().limits();
        let (records, found) =
            names::records::declared(&parsed.file, source, limits, &used, found, near);
        let lines = Lines::new(source);
        let (mut found, held, of_run, reach) = names::find(
            &parsed.file,
            &lines,
            self.host,
            &used,
            &records,
            found,
            near,
        );
        let fine = |found: &[Found]| found.iter().all(|found| found.level != Level::Error);
        // A file with an error is not loaded. Its form is the next of those that are
        // made: the files that it uses have theirs.
        let own = self.forms.len() as u32;
        let mut form = None;
        if fine(&found) {
            let mut made =
                names::lower::lower(&parsed.file, &lines, self.host, &used, &records, own);
            made.name = name.into();
            made.hash = crate::same::Hash::of(name, source);
            made.uses = uses;
            made.line_starts = lines.starts().into();
            for pattern in &mut made.patterns {
                pattern.hold_within(&self.patterns);
            }
            // Which kinds a value may have is looked at once every name is something:
            // not where a file that is used was not read.
            let mut gives = Gives::default();
            let mut kinds = None;
            if names::were_read(&used) {
                let flow = Flow::of(&made);
                let (told, apart);
                (told, gives, apart) = ahead::look(
                    &flow,
                    self.host,
                    &self.forms,
                    &self.gives,
                    &self.shapes,
                    source,
                    found,
                );
                found = told;
                if is_run && apart.is_empty() && (self.any_kinds || fine(&found)) {
                    kinds = Some(crate::kinds::worked_out(&flow, &self.forms));
                }
                made.settle(apart);
            }
            if CHECKS {
                made.ahead = ahead::of_nodes(&made, own);
            }
            if self.any_kinds {
                found.retain(|found| found.level != Level::Error);
            }
            if fine(&found) {
                match kinds {
                    Some(kinds) => kinds.put(&mut made, &mut self.forms),
                    // The tests of a `match` are others since then, or nothing was looked at.
                    None if is_run => crate::kinds::work_out(&mut made, &mut self.forms),
                    None => {}
                }
                form = Some((made, gives));
            }
        }
        let mut exports = names::exports(&parsed.file, &records, &used);
        exports.held = held;
        exports.of_run = of_run;
        exports.reach = reach;
        short(name).clone_into(&mut exports.reach.file);
        (found, exports, form)
    }

    /// Reads a file that is used, unless it was read before, and tells of what is wrong
    /// with it at the `use` that names it.
    fn used(
        &mut self,
        file: Used,
        path: &str,
        at: Span,
        found: &mut Vec<Found>,
    ) -> Option<Rc<Exports>> {
        if let Some(from) = self.open.iter().position(|open| *open == file.name) {
            let mut chain: Vec<&str> = self.open[from..].iter().map(|name| short(name)).collect();
            chain.push(short(&file.name));
            let message = format!("the files use one another: {}", chain.join(" → "));
            found.push(Found::error(Code::Cycle, at, message));
            return None;
        }
        if self.open.len() >= DEEPEST {
            let message = format!(
                "more than {DEEPEST} files use one another in a row, and `{path}` is not read"
            );
            found.push(Found::syntax(at, message));
            return None;
        }
        let read = match self.read.get(&file.name) {
            Some(read) => Rc::clone(read),
            None => {
                let (inside, mut exports, form) = self.read_file(&file.name, &file.text, true);
                exports.form = form.map(|(form, gives)| {
                    // Each file has its kinds before any file that uses it.
                    self.forms.push(form);
                    self.gives.push(gives);
                    self.forms.len() as u32 - 1
                });
                let lines = Lines::new(&file.text);
                let mut errors = inside
                    .into_iter()
                    .filter(|found| found.level == Level::Error);
                let first = errors.next().map(|found| {
                    let position = lines.position(found.span.start);
                    (
                        found.code,
                        format!("{}:{}: {}", position.line, position.column, found.message),
                    )
                });
                let errors = usize::from(first.is_some()) + errors.count();
                let read = Rc::new(Read {
                    exports: Rc::new(exports),
                    errors,
                    first,
                });
                self.read.insert(file.name, Rc::clone(&read));
                read
            }
        };
        if let Some((code, first)) = &read.first {
            let message = match read.errors {
                1 => format!("the file `{path}` has an error, at {first}"),
                count => format!("the file `{path}` has {count} errors, the first at {first}"),
            };
            found.push(Found::error(*code, at, message));
        }
        Some(Rc::clone(&read.exports))
    }
}

/// The last part of the name of a file, for a message.
fn short(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pack, Place, check, check_file};

    /// Files by their names, as a host with one folder has them.
    struct Folder(Vec<(&'static str, &'static str)>);

    impl Files for Folder {
        fn used(&mut self, _from: &str, path: &str) -> Result<Used, UseError> {
            match self.0.iter().find(|(name, _)| *name == path) {
                Some((name, text)) => Ok(Used {
                    name: (*name).to_owned(),
                    text: (*text).to_owned(),
                }),
                None => Err("no file is there".into()),
            }
        }
    }

    const VER: &str = "let limit = 3\nlet _hidden = 1\nfn parse(t, strict: bool = false) = split(t, \".\")\nfn _own() = 1\naction tag(name, force: bool = false) {\n  notify name\n}\naction _clean() {\n  stop\n}\n";

    fn host() -> Host {
        let pack = r#"{"pack": "p", "actions": [{"name": "notify", "main": "text",
            "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}"#;
        let place = r#"{"place": "rules", "level": 2, "packs": ["p"], "units": 1000, "calls": 10}"#;
        Host::new(
            Place::from_json(place).unwrap(),
            vec![Pack::from_json(pack).unwrap()],
        )
        .unwrap()
    }

    fn found(files: &[(&'static str, &'static str)], source: &str) -> Vec<String> {
        check_file("main.cotl", source, &host(), &mut Folder(files.to_vec()))
            .iter()
            .map(|finding| {
                format!(
                    "{}:{} {} {}",
                    finding.start.line,
                    finding.start.column,
                    finding.code.as_str(),
                    finding.message
                )
            })
            .collect()
    }

    fn step(step: &str) -> Vec<String> {
        found(
            &[("ver.cotl", VER)],
            &format!("use \"ver.cotl\" as ver\naction a() {{\n  {step}\n}}\n"),
        )
    }

    #[test]
    fn the_patterns_of_a_file_and_of_those_that_it_uses_are_held_together() {
        let lib = "fn has(t) = t matches re\"a+b\"\n";
        let main = "use \"lib.cotl\" as lib\nlet a = lib.has(\"ab\") and \"x\" matches re\"x+\"\n";
        let load = || {
            let mut folder = Folder(vec![("lib.cotl", lib)]);
            crate::load("main.cotl", main, &host(), &mut folder).unwrap()
        };
        let (one, other) = (load(), load());
        let patterns = |loaded: &crate::Loaded| -> Vec<crate::pattern::Pattern> {
            let files = loaded.files().iter();
            files.flat_map(|form| form.patterns.clone()).collect()
        };
        let (one, other) = (patterns(&one), patterns(&other));
        assert_eq!(one.len(), 2);
        assert!(one[0].is_held_with(&one[1]));
        assert!(!one[0].is_held_with(&other[0]));
    }

    #[test]
    fn what_a_used_file_gives_is_taken_under_its_name() {
        assert_eq!(
            step(
                "let n = ver.limit + len(ver.parse(\"1.2\", strict=true))\n  ver.tag \"v2\" force=true"
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            step("let n = ver.limt"),
            ["3:11 no_fact the file that `ver` names gives no `limt`"]
        );
        assert_eq!(
            step("let n = ver.parse"),
            [
                "3:11 no_fact `ver.parse` is a function, and stands with its arguments: `ver.parse(…)`"
            ]
        );
        assert_eq!(
            step("let n = ver.parse()"),
            ["3:11 bad_arguments `ver.parse` needs `t`"]
        );
        assert_eq!(
            step("let n = ver.parse(\"1\", strict=1)"),
            ["3:33 bad_arguments `strict` of `ver.parse` takes a bool, and this is an int"]
        );
        assert_eq!(
            step("let n = ver.pars(\"1\")"),
            ["3:11 no_function the file that `ver` names gives no function `pars`"]
        );
        assert_eq!(
            step("let n = ver.tag(\"1\")"),
            [
                "3:11 no_function `ver.tag` is an action: it is a step of its own, and stands in no value"
            ]
        );
        assert_eq!(
            step("ver.tag 5"),
            ["3:11 bad_arguments `name` of `ver.tag` takes a text, and this is an int"]
        );
        assert_eq!(
            step("ver.tagg \"x\""),
            ["3:3 no_action the file that `ver` names gives no action `tagg`"]
        );
        assert_eq!(
            step("ver.parse \"x\""),
            [
                "3:3 no_action `ver.parse` is a function: it gives a value, and a step uses an action"
            ]
        );
        // A name that begins with `_` is the used file's own.
        assert_eq!(
            step("let n = ver._hidden"),
            [
                "3:11 no_fact `_hidden` is the own name of the file that `ver` names, and is not taken from it"
            ]
        );
        assert_eq!(
            step("let n = ver._own()"),
            [
                "3:11 no_function `_own` is the own function of the file that `ver` names, and is not taken from it"
            ]
        );
        assert_eq!(
            step("ver._clean"),
            [
                "3:3 no_action `_clean` is the own action of the file that `ver` names, and is not taken from it"
            ]
        );
        let source = "use \"ver.cotl\" as ver\nlet a = ver.pares(\"1\")\n";
        let near = check_file(
            "main.cotl",
            source,
            &host(),
            &mut Folder(vec![("ver.cotl", VER)]),
        );
        assert_eq!(near[0].nearest, ["ver.parse"]);
    }

    #[test]
    fn a_files_name_for_another_may_begin_names_of_the_place() {
        // The place has a fact and an action behind the same first word.
        let pack = r#"{"pack": "p",
            "facts": [{"name": "ver.limit", "type": {"type": "string"}}, {"name": "ver.now"}],
            "actions": [{"name": "ver.tag"}, {"name": "notify", "main": "text",
              "params": {"type": "object", "properties": {"text": {"type": "string"}}}}]}"#;
        let place = r#"{"place": "rules", "level": 2, "packs": ["p"], "units": 1000, "calls": 10}"#;
        let packs = vec![Pack::from_json(pack).unwrap()];
        let host = Host::new(Place::from_json(place).unwrap(), packs).unwrap();
        let found = |source: &str| -> Vec<String> {
            let mut files = Folder(vec![("ver.cotl", VER)]);
            let found = check_file("main.cotl", source, &host, &mut files);
            let shown = found.iter().map(|finding| {
                let (line, code) = (finding.start.line, finding.code);
                format!("{line} {code} {}", finding.message)
            });
            shown.collect()
        };
        // Without a `use` they are the place's.
        assert_eq!(
            found("let a = upper(ver.limit)\naction a() { ver.tag }\n"),
            Vec::<String>::new()
        );
        // With one they are the file's: `limit` is an int, and `tag` takes a name.
        assert_eq!(
            found(
                "use \"ver.cotl\" as ver\naction a() { ver.tag \"v2\" }\nexample ver.limit gives 3\n"
            ),
            Vec::<String>::new()
        );
        assert_eq!(
            found("use \"ver.cotl\" as ver\nlet a = ver.now\n"),
            ["2 no_fact the file that `ver` names gives no `now`"]
        );
        // So it is with a word that begins functions of the language.
        assert_eq!(
            found(
                "use \"ver.cotl\" as json\nlet a = json.parse(\"1.2\", strict=true)\naction b() { json.tag \"v2\" }\nexample json.limit gives 3\n"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn what_a_files_name_for_another_hides_is_told_with_its_file() {
        let pack = r#"{"pack": "p",
            "facts": [{"name": "ver.now"}, {"name": "ver.of", "params": {"type": "object",
              "properties": {"t": {"type": "string"}}, "required": ["t"]}}],
            "actions": [{"name": "ver.push"}, {"name": "notify", "main": "text",
              "params": {"type": "object", "properties": {"text": {"type": "string"}}}}]}"#;
        let place = r#"{"place": "rules", "level": 2, "packs": ["p"], "units": 1000, "calls": 10}"#;
        let packs = vec![Pack::from_json(pack).unwrap()];
        let host = Host::new(Place::from_json(place).unwrap(), packs).unwrap();
        let hint = |source: &str| -> Option<String> {
            let mut files = Folder(vec![("ver.cotl", VER)]);
            let mut found = check_file("main.cotl", source, &host, &mut files);
            assert_eq!(found.len(), 1, "{found:?}");
            found.remove(0).hint
        };
        let hides = |name: &str, whole: &str, whose: &str| {
            Some(format!(
                "`{name}` is this file's name for `ver.cotl`, which hides `{whole}` of {whose}: with another name after `as`, this file has both"
            ))
        };
        let of_place = "the place `rules`";
        assert_eq!(
            hint("use \"ver.cotl\" as json\nlet a = json.text(1)\n"),
            hides("json", "json.text", "the language")
        );
        assert_eq!(
            hint("use \"ver.cotl\" as ver\nlet a = ver.of(\"x\")\n"),
            hides("ver", "ver.of", of_place)
        );
        assert_eq!(
            hint("use \"ver.cotl\" as ver\nlet a = ver.now\n"),
            hides("ver", "ver.now", of_place)
        );
        assert_eq!(
            hint("use \"ver.cotl\" as ver\naction a() { ver.push }\n"),
            hides("ver", "ver.push", of_place)
        );
        // What nobody has is hidden from nobody.
        assert_eq!(hint("use \"ver.cotl\" as ver\nlet a = ver.gone(1)\n"), None);
        assert_eq!(
            hint("use \"ver.cotl\" as json\nlet a = json.gone(1)\n"),
            None
        );
        // A function of the language behind a parameter that has the name.
        assert_eq!(
            hint("use \"ver.cotl\" as ver\nfn f(ver) = ver.split(\"/\")\n").as_deref(),
            Some("`split(ver, \"/\")`")
        );
    }

    /// A value is not called, so a parameter does not stand between brackets and the
    /// function of a used file. Before, the function of the language was used.
    #[test]
    fn a_parameter_hides_no_function_of_a_used_file() {
        struct NoFacts;
        impl crate::Facts for NoFacts {
            fn fact(&mut self, name: &str, _: &[crate::Value]) -> crate::Fallible<crate::Value> {
                panic!("no fact is asked for, and `{name}` was")
            }
        }
        for source in [
            "use \"ver.cotl\" as json\nfn decode(json: text) = json.parse(json)\nlet it = decode(\"1.2\")\n",
            "use \"ver.cotl\" as json\nlet it = [json.parse(json) for json in [\"1.2\"]][0]\n",
            "use \"ver.cotl\" as json\nlet it = (let json = \"1.2\"\n  json.parse(json))\n",
        ] {
            let mut files = Folder(vec![("ver.cotl", VER)]);
            let loaded = crate::load("main.cotl", source, &host(), &mut files).expect("the file");
            for by_reference in [false, true] {
                let (facts, ahead) = (&mut NoFacts, &crate::Ahead(0));
                let computed = if by_reference {
                    loaded.compute_by_reference("it", facts, ahead)
                } else {
                    loaded.compute("it", facts, ahead)
                };
                let mut shown = String::new();
                crate::ops::write(&computed.unwrap().value.unwrap(), &mut shown);
                assert_eq!(shown, r#"["1", "2"]"#, "{source}");
            }
        }
    }

    #[test]
    fn an_error_in_a_used_file_is_an_error_of_the_file_that_uses_it() {
        assert_eq!(
            found(
                &[("bad.cotl", "let a = nothing\n")],
                "use \"bad.cotl\" as bad\nlet b = bad.a\n"
            ),
            [
                "1:5 no_fact the file `bad.cotl` has an error, at 1:9: nothing is named `nothing`: no name of these lines, none of the file, and no fact of the place `rules`"
            ]
        );
        assert_eq!(
            found(
                &[("bad.cotl", "let a = (\nlet b = )\n")],
                "use \"bad.cotl\" as bad\n"
            )
            .len(),
            1
        );
        assert_eq!(
            found(&[], "use \"gone.cotl\" as gone\nlet b = gone.a\n"),
            ["1:5 syntax the file `gone.cotl` cannot be used: no file is there"]
        );
        // A warning in a used file is none of the file that uses it.
        assert_eq!(
            found(
                &[("w.cotl", "let a = '\\n'\n")],
                "use \"w.cotl\" as w\nlet b = w.a\n"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn two_files_do_not_use_one_another() {
        let files = [
            ("main.cotl", "use \"other.cotl\" as other\n"),
            ("other.cotl", "use \"main.cotl\" as main\nlet a = 1\n"),
        ];
        assert_eq!(
            found(&files, "use \"other.cotl\" as other\nlet b = other.a\n"),
            [
                "1:5 cycle the file `other.cotl` has an error, at 1:5: the files use one another: main.cotl → other.cotl → main.cotl"
            ]
        );
        assert_eq!(
            found(&[("main.cotl", "")], "use \"main.cotl\" as me\n"),
            ["1:5 cycle the files use one another: main.cotl → main.cotl"]
        );
        // One file that two use is read once, and is no chain that closes.
        let files = [
            ("a.cotl", "use \"base.cotl\" as base\nlet a = base.n\n"),
            ("b.cotl", "use \"base.cotl\" as base\nlet b = base.n\n"),
            ("base.cotl", "let n = 1\n"),
        ];
        assert_eq!(
            found(
                &files,
                "use \"a.cotl\" as a\nuse \"b.cotl\" as b\nlet c = a.a + b.b\n"
            ),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_examples_of_a_used_file_are_computed_with_the_file_that_uses_it() {
        const LIB: &str = "fn two() = 2\nexample two() gives 3\n";
        const USES: &str = "use \"lib.cotl\" as lib\nlet a = lib.two()\n";
        // An example of a used file that does not hold is an error of the file that
        // uses it, told where the `use` stands, with where the example is.
        assert_eq!(
            found(&[("lib.cotl", LIB)], USES),
            [
                "1:5 bad_example the file `lib.cotl` has an example that does not hold, at 2:1: the example gives 2, and not 3"
            ]
        );
        // One that holds is nothing.
        let holds = "fn two() = 2\nexample two() gives 2\n";
        assert_eq!(found(&[("lib.cotl", holds)], USES), Vec::<String>::new());
        // Several are counted, and the first is the first of the text. The example of
        // an action is worked out in its own file, and a column counts characters.
        const MORE: &str = "fn two() = 2\naction tag(name) {\n  notify name\n}\n# 名字\n  example {name: \"a\"} gives []\nexample two() gives 5\n";
        assert_eq!(
            found(&[("lib.cotl", MORE)], USES),
            [
                "1:5 bad_example the file `lib.cotl` has 2 examples that do not hold, the first at 6:3: the example of `tag` uses [\"notify\"], and not []"
            ]
        );
        // A file that only a used file uses is told of where the `use` stands that
        // reaches it, by its name.
        const MID: &str =
            "use \"lib.cotl\" as lib\nfn three() = lib.two() + 1\nexample three() gives 3\n";
        let files = [("lib.cotl", LIB), ("mid.cotl", MID)];
        assert_eq!(
            found(&files, "use \"mid.cotl\" as mid\nlet a = mid.three()\n"),
            [
                "1:5 bad_example the file `lib.cotl`, which is used through `mid.cotl`, has an example that does not hold, at 2:1: the example gives 2, and not 3"
            ]
        );
        // A file that is named as well is told of where it is named, and once.
        assert_eq!(
            found(
                &files,
                "use \"mid.cotl\" as mid\nuse \"lib.cotl\" as lib\nuse \"lib.cotl\" as again\nlet a = mid.three()\n"
            ),
            [
                "2:5 bad_example the file `lib.cotl` has an example that does not hold, at 2:1: the example gives 2, and not 3"
            ]
        );
        // The examples of the file itself stand after those, in the order of the text.
        assert_eq!(
            found(
                &files,
                "use \"lib.cotl\" as lib\naction go() {\n  notify \"x\"\n}\nexample {} gives []\nexample lib.two() gives 1\n"
            ),
            [
                "1:5 bad_example the file `lib.cotl` has an example that does not hold, at 2:1: the example gives 2, and not 3",
                "5:1 bad_example the example of `go` uses [\"notify\"], and not []",
                "6:1 bad_example the example gives 2, and not 1",
            ]
        );
    }

    /// Files by their names, which a test makes.
    struct Made(HashMap<String, String>);

    impl Files for Made {
        fn used(&mut self, _from: &str, path: &str) -> Result<Used, UseError> {
            match self.0.get(path) {
                Some(text) => Ok(Used {
                    name: path.to_owned(),
                    text: text.clone(),
                }),
                None => Err("no file is there".into()),
            }
        }
    }

    #[test]
    fn a_file_that_many_chains_reach_has_its_examples_computed_once() {
        // Forty rows of two files, each of which uses both files of the row before it:
        // the two at the top reach the first row by 2^40 chains. One file of the first
        // row has an example that does not hold. No example goes down the rows, which
        // a value would do once for each chain.
        let mut files = HashMap::default();
        files.insert(
            "a0.cotl".to_owned(),
            "fn v() = 1\nexample v() gives 2\n".to_owned(),
        );
        files.insert(
            "b0.cotl".to_owned(),
            "fn v() = 1\nexample v() gives 1\n".to_owned(),
        );
        for row in 1..40 {
            for name in ["a", "b"] {
                let below = row - 1;
                files.insert(
                    format!("{name}{row}.cotl"),
                    format!(
                        "use \"a{below}.cotl\" as a\nuse \"b{below}.cotl\" as b\nfn w() = a.v() + b.v()\nfn v() = 1\nexample v() gives 1\n"
                    ),
                );
            }
        }
        let source = "use \"a39.cotl\" as a\nuse \"b39.cotl\" as b\nlet n = a.v() + b.v()\n";
        let found = check_file("main.cotl", source, &host(), &mut Made(files));
        let told: Vec<&str> = found.iter().map(|found| &*found.message).collect();
        assert_eq!(
            told,
            [
                "the file `a0.cotl`, which is used through `a39.cotl`, has an example that does not hold, at 2:1: the example gives 1, and not 2"
            ]
        );
    }

    #[test]
    fn without_its_files_what_is_taken_is_not_checked() {
        let source =
            "use \"ver.cotl\" as ver\naction a() {\n  ver.anything ver.at_all(1) + nothing\n}\n";
        let all = check(source, &host());
        assert_eq!(all.len(), 1);
        assert!(all[0].message.starts_with("nothing is named `nothing`"));
    }
}
