//! `cotl effects --since LIST FILE`: what differs between the list of a file and one
//! that was kept (RFC 0017, "A list that was approved").
//!
//! Both are read from the lines of `cotl effects --json`, also the one of the file as it
//! is now: so what is compared is what a list says, and the two are read in one way. What
//! makes two uses or two sources the same is said in `cotl_core`, for the program that
//! has the language built in as well.

use std::collections::{HashMap, HashSet};
use std::fmt::{self, Write as _};

use cotl_core::tools::LIST_WRITTEN;
use cotl_core::tools::compared::{self, At, Differs, Given, Part, Told, Word, Words};
use cotl_core::{Limits, Record, Since, Value};

use crate::texts::Role;
use crate::{UseLine, fails_line};

/// The most bytes of a list that is read: those of the longest one that the tool
/// writes, with its last line.
pub(crate) const LIST_READ: u64 = LIST_WRITTEN as u64 + 1024;

/// A list, as its lines have it.
#[derive(Default)]
struct List<'t> {
    texts: Vec<Text<'t>>,
    /// Where the first of each name stands among them.
    named: HashMap<String, usize>,
    /// What is compared of its uses and of its failures, and the line of each.
    of: compared::List,
    uses: Vec<&'t str>,
    fails: Vec<&'t str>,
}

/// A file that the list was made from.
struct Text<'t> {
    line: &'t str,
    role: Role,
    file: String,
    /// The path to it from the folder of the file that is listed: empty for that one.
    path: String,
    sha256: String,
}

/// The sources of an argument, or of a use itself, whose argument has no name.
struct Way {
    argument: String,
    /// `from` or `by`.
    word: &'static str,
    sources: Vec<Fields>,
}

impl Way {
    /// What tells it from the others of a use.
    fn number(&self, words: &mut Words) -> Word {
        words.way(&self.argument, self.word)
    }
}

/// An object of a list: its fields, each asked for by its name and as what it is.
struct Fields(Record);

impl Fields {
    /// Reads a line of a list, or says why it is none.
    fn of_line(line: &str) -> Result<Self, String> {
        let mut limits = Limits::default();
        (limits.text, limits.list) = (LIST_READ, u64::MAX);
        match Value::from_json(line, limits) {
            Ok(Value::Record(fields)) => Ok(Self(fields)),
            Ok(_) => Err("it is no object".to_owned()),
            Err(failure) => Err(failure.message.clone()),
        }
    }

    fn text(&self, name: &str) -> Result<&str, String> {
        match self.0.get_str(name) {
            Some(Value::Text(text)) => Ok(text.as_str()),
            _ => Err(format!("its `{name}` is no text")),
        }
    }

    fn number(&self, name: &str) -> Result<i64, String> {
        match self.0.get_str(name) {
            Some(Value::Int(number)) => Ok(*number),
            _ => Err(format!("its `{name}` is no whole number")),
        }
    }

    /// What a use does, where that is known.
    fn effect(&self) -> Result<Option<Vec<String>>, String> {
        match self.0.get_str("effect") {
            Some(Value::None) => Ok(None),
            _ => self.texts("effect").map(Some),
        }
    }

    /// A list of texts, which is empty where the field is left out.
    fn texts(&self, name: &str) -> Result<Vec<String>, String> {
        let none = || format!("its `{name}` is no list of texts");
        match self.0.get_str(name) {
            None => Ok(Vec::new()),
            Some(Value::List(all)) => all
                .iter()
                .map(|one| match one {
                    Value::Text(text) => Ok(text.as_str().to_owned()),
                    _ => Err(none()),
                })
                .collect(),
            Some(_) => Err(none()),
        }
    }

    /// A record, which is empty where the field is left out.
    fn record(&self, name: &str) -> Result<Record, String> {
        match self.0.get_str(name) {
            None => Ok(Record::default()),
            Some(Value::Record(of)) => Ok(of.clone()),
            Some(_) => Err(format!("its `{name}` is no object")),
        }
    }

    /// A list of sources, which is empty where the field is left out.
    fn sources(&self, name: &str) -> Result<Vec<Self>, String> {
        let none = || format!("its `{name}` is no list of sources");
        match self.0.get_str(name) {
            None => Ok(Vec::new()),
            Some(Value::List(all)) => all
                .iter()
                .map(|one| match one {
                    Value::Record(of) => Ok(Self(of.clone())),
                    _ => Err(none()),
                })
                .collect(),
            Some(_) => Err(none()),
        }
    }

    /// The sources of the arguments and those of the use itself, in the order in which a
    /// list writes them.
    fn ways(&self) -> Result<Vec<Way>, String> {
        let mut ways = Vec::new();
        for (argument, of) in self.record("sources")?.iter() {
            let Value::Record(of) = of else {
                return Err("its `sources` has what is no object".to_owned());
            };
            let of = Self(of.clone());
            for word in ["from", "by"] {
                ways.push(Way {
                    argument: argument.as_str().to_owned(),
                    word,
                    sources: of.sources(word)?,
                });
            }
        }
        ways.push(Way {
            argument: String::new(),
            word: "by",
            sources: self.sources("by")?,
        });
        Ok(ways)
    }
}

/// The place of something in a list: two uses on one line are told apart by the column.
fn place(of: &Fields) -> Result<At<'_>, String> {
    Ok(At {
        file: of.text("file")?,
        line: of.number("line")?,
        nth: of.number("column")?,
    })
}

impl<'t> List<'t> {
    /// Reads the lines that `cotl effects --json` prints for one file: all of them, and
    /// nothing else. The error says which line is none of such a list, and why.
    fn read(text: &'t str, words: &mut Words) -> Result<Self, String> {
        let mut list = Self::default();
        let mut ended = false;
        for (at, line) in text.lines().enumerate() {
            let read = if ended {
                Err("it stands behind the `summary`".to_owned())
            } else {
                list.line(line, words)
            };
            ended = read.map_err(|why| format!("line {}: {why}", at + 1))?;
        }
        if !ended {
            return Err("it does not end with a `summary`".to_owned());
        }
        Ok(list)
    }

    /// Reads one line, and tells whether it is the last.
    fn line(&mut self, line: &'t str, words: &mut Words) -> Result<bool, String> {
        // JSON may have space round it, and the comparison writes a field behind the last
        // one of the object.
        let line = line.trim_matches([' ', '\t', '\r']);
        let of = Fields::of_line(line)?;
        match of.text("kind")? {
            "file" => {
                let text = Text::read(line, &of)?;
                let next = self.texts.len();
                self.named.entry(text.file.clone()).or_insert(next);
                self.texts.push(text);
            }
            "effect" => {
                let read = self.one_use(&of, words)?;
                self.of.uses.push(read);
                self.uses.push(line);
            }
            "fails" => {
                let within = of.text("in")?;
                let sources = of.sources("from")?;
                // All of them come in one way, so that its text says nothing.
                let way = words.way("", "");
                let sources = sources
                    .iter()
                    .map(|source| self.source(source, within, way, words))
                    .collect::<Result<_, _>>()?;
                self.of.fails.push(compared::Fails {
                    within: words.within(within),
                    sources,
                });
                self.fails.push(line);
            }
            "summary" => {
                if of.number("errors")? > 0 {
                    return Err("the file had an error, and has no list".to_owned());
                }
                if of.number("files")? != 1 {
                    return Err("it is of more than one file".to_owned());
                }
                if of.number("effects")? != self.uses.len() as i64 {
                    return Err("its `effects` is not the count of the uses before it".to_owned());
                }
                let named = |role| self.texts.iter().filter(|text| text.role == role).count();
                if named(Role::Named) != 1 || named(Role::Place) > 1 {
                    return Err(
                        "the objects `file` with the hashes of the files are not there: the list \
                         was made by a version of cotl before 0.1.0-alpha.42, or it is not whole"
                            .to_owned(),
                    );
                }
                return Ok(true);
            }
            other => return Err(format!("a list has no object `{other}`")),
        }
        Ok(false)
    }

    fn one_use(&self, of: &Fields, words: &mut Words) -> Result<compared::Use, String> {
        let within = of.text("in")?;
        // What a list for a person writes of it is there, so that it can be written.
        of.effect()?;
        of.text("said")?;
        let mut sources = Vec::new();
        for way in of.ways()? {
            let number = way.number(words);
            for source in &way.sources {
                sources.push(self.source(source, within, number, words)?);
            }
        }
        // A field that this version does not know is compared as any other.
        let not_said = ["kind", "file", "line", "column", "said", "sources", "by"];
        let fields = of.0.iter().map(|(name, value)| (name.as_str(), value));
        let fields = fields.filter(|(name, _)| !not_said.contains(name));
        Ok(compared::Use {
            within: words.within(within),
            said: words.said(fields),
            stands: words.stands(within, place(of)?),
            sources,
        })
    }

    fn source(
        &self,
        of: &Fields,
        within: &str,
        way: Word,
        words: &mut Words,
    ) -> Result<Given, String> {
        // What a list for a person writes of it is there, so that it can be written.
        let (said, kind) = (of.text("said")?, of.text("kind")?);
        let name = match kind {
            "any" => "",
            _ => of.text("name")?,
        };
        let from = match kind {
            "fact" | "answer" => compared::From::Use(place(of)?),
            "kept" => {
                let file = of.text("file")?;
                let of_file = self.named.get(file);
                let of_file = of_file.ok_or("a source is of a file that the list does not have")?;
                compared::From::File(&self.texts[*of_file].path)
            }
            "argument" | "event" | "any" => compared::From::Caller,
            _ => compared::From::Unknown,
        };
        let told = Told {
            kind,
            name,
            fields: of.texts("fields")?,
            said,
            from,
        };
        Ok(words.given(way, within, &told))
    }
}

impl<'t> Text<'t> {
    fn read(line: &'t str, of: &Fields) -> Result<Self, String> {
        let role = of.text("role")?;
        let role = Role::of_name(role).ok_or_else(|| format!("a file has no role `{role}`"))?;
        let path = match role {
            Role::Named => String::new(),
            _ => of.text("path")?.to_owned(),
        };
        Ok(Self {
            line,
            role,
            file: of.text("file")?.to_owned(),
            path,
            sha256: of.text("sha256")?.to_owned(),
        })
    }
}

/// The sign before what differs, in a list for a person.
const fn mark(since: Since) -> char {
    match since {
        Since::Gone => '-',
        Since::Added => '+',
        _ => '~',
    }
}

/// The object of a list with the field that says how it stands to the other list.
fn with_since(since: Since, line: &str) -> String {
    let line = line.strip_suffix('}').unwrap_or(line);
    format!("{line}, \"since\": \"{}\"}}", since.as_str())
}

/// The texts that are others: those of the list as it is now in its order, and then
/// those that only the kept one has.
fn other_texts<'a, 't>(kept: &'a List<'t>, now: &'a List<'t>) -> Vec<(Since, &'a Text<'t>)> {
    // There is one file that is listed and one place at the most, whatever they are
    // called. The others are known by their paths.
    let key = |text: &'a Text<'t>| match text.role {
        Role::Named | Role::Place => (text.role, ""),
        Role::Used | Role::Pack => (text.role, text.path.as_str()),
    };
    let mut had: HashMap<_, _> = kept.texts.iter().map(|text| (key(text), text)).collect();
    let mut others = Vec::new();
    for text in &now.texts {
        match had.remove(&key(text)) {
            None => others.push((Since::Added, text)),
            Some(old) if old.sha256 != text.sha256 => others.push((Since::Other, text)),
            Some(_) => {}
        }
    }
    let gone = kept
        .texts
        .iter()
        .filter(|text| had.contains_key(&key(text)));
    others.extend(gone.map(|text| (Since::Gone, text)));
    others
}

/// What the comparison prints, and whether the list and every text are the same.
pub(crate) struct Answer {
    pub(crate) lines: String,
    pub(crate) is_same: bool,
}

/// Why two lists were not compared.
pub(crate) enum Unread {
    /// The kept one is none.
    Kept(String),
    /// That of the file as it is now cannot be read again.
    Now(String),
}

/// Compares the list of a file with the one that was kept, both as `cotl effects --json`
/// prints them.
pub(crate) fn compare(kept: &str, now: &str, json: bool) -> Result<Answer, Unread> {
    let mut words = Words::default();
    let kept = List::read(kept, &mut words).map_err(Unread::Kept)?;
    let now = List::read(now, &mut words).map_err(Unread::Now)?;
    let differs = compared::compare(&kept.of, &now.of);
    let mut out = Out {
        words: &mut words,
        json,
        lines: String::new(),
    };
    let counts = out.all(&kept, &now, &differs)?;
    Ok(Answer {
        is_same: counts.is_same_list() && counts.texts == 0,
        lines: out.lines,
    })
}

/// How many uses there are of each kind, of the other sources of failures, and of the
/// texts that are others.
#[derive(Default)]
struct Counts {
    added: usize,
    gone: usize,
    other: usize,
    same: usize,
    fails: usize,
    texts: usize,
}

impl Counts {
    const fn is_same_list(&self) -> bool {
        self.added + self.gone + self.other + self.fails == 0
    }
}

/// The lines, as they are made.
struct Out<'c> {
    words: &'c mut Words,
    json: bool,
    lines: String,
}

impl Out<'_> {
    fn line(&mut self, line: fmt::Arguments<'_>) {
        // A text takes what is written to it.
        let _ = writeln!(self.lines, "{line}");
    }

    fn all(
        &mut self,
        kept: &List<'_>,
        now: &List<'_>,
        differs: &Differs,
    ) -> Result<Counts, Unread> {
        let texts = other_texts(kept, now);
        let mut counts = Counts {
            same: differs.same,
            texts: texts.len(),
            ..Counts::default()
        };
        if self.json {
            for (since, text) in &texts {
                self.line(format_args!("{}", with_since(*since, text.line)));
            }
        }
        for part in &differs.parts {
            let (Part::Use { since, .. } | Part::Fails { since, .. }) = *part;
            let list = if since == Since::Gone { kept } else { now };
            let written = match part {
                Part::Use { at, others, .. } => {
                    match since {
                        Since::Gone => counts.gone += 1,
                        Since::Added => counts.added += 1,
                        _ => counts.other += 1,
                    }
                    self.one_use(since, list.uses[*at], others)
                }
                Part::Fails { at, sources, .. } => {
                    counts.fails += sources.len();
                    self.fails(since, list.fails[*at], sources)
                }
            };
            written.map_err(|why| match since {
                Since::Gone => Unread::Kept(why),
                _ => Unread::Now(why),
            })?;
        }
        self.last(&counts, &texts);
        Ok(counts)
    }

    /// A use that is gone, added or of other answers, which come by the ways `others`.
    fn one_use(&mut self, since: Since, line: &str, others: &[Word]) -> Result<(), String> {
        if self.json {
            self.line(format_args!("{}", with_since(since, line)));
            return Ok(());
        }
        let of = Fields::of_line(line)?;
        let is_deferred = matches!(of.0.get_str("deferred"), Some(deferred) if deferred.holds());
        let effect = of.effect()?;
        let line = UseLine {
            file: of.text("file")?,
            line: of.number("line")?,
            effect: effect.as_deref(),
            used: of.text("said")?,
            within: of.text("in")?,
            times: of.number("times").ok(),
            is_deferred,
            program: &of.texts("program")?,
        };
        self.line(format_args!("{} {line}", mark(since)));
        for way in of.ways()? {
            // Of a use whose answers are others the lines that say so.
            let is_said =
                since != Since::Other || others.binary_search(&way.number(self.words)).is_ok();
            if is_said && !way.sources.is_empty() {
                let said = said_once(&way.sources)?;
                let words = [way.argument.as_str(), way.word, said.as_str()];
                let words = &words[usize::from(way.argument.is_empty())..];
                self.line(format_args!("    {}", words.join(" ")));
            }
        }
        Ok(())
    }

    /// The sources of what makes an action or a rule fail that only one of the lists has:
    /// `at` are their numbers in the object.
    fn fails(&mut self, since: Since, line: &str, at: &[usize]) -> Result<(), String> {
        let of = Fields::of_line(line)?;
        let (file, number, within) = (of.text("file")?, of.number("line")?, of.text("in")?);
        let all = of.sources("from")?.into_iter().enumerate();
        let only = all.filter(|(nth, _)| at.binary_search(nth).is_ok());
        let only: Vec<Fields> = only.map(|(_, of)| of).collect();
        if self.json {
            let from = Value::list(only.into_iter().map(|of| Value::Record(of.0)).collect());
            let line = fails_line(file, number, within, &from);
            self.line(format_args!("{}", with_since(since, &line)));
        } else {
            let said = said_once(&only)?;
            self.line(format_args!(
                "{} {file}:{number}: fails: {within}",
                mark(since)
            ));
            self.line(format_args!("    by {said}"));
        }
        Ok(())
    }

    /// The counts, and what is said where only the list or only a text is another.
    fn last(&mut self, counts: &Counts, texts: &[(Since, &Text<'_>)]) {
        let &Counts {
            added,
            gone,
            other,
            same,
            ..
        } = counts;
        if self.json {
            self.line(format_args!(
                "{{\"kind\": \"summary\", \"files\": 1, \"added\": {added}, \"gone\": {gone}, \
                 \"other\": {other}, \"same\": {same}, \"texts\": {}, \"errors\": 0}}",
                counts.texts
            ));
            return;
        }
        match (counts.is_same_list(), texts.is_empty()) {
            (true, false) => self.line(format_args!(
                "the list is the same, and the text is not: a condition, a number or the order \
                 of the steps may be another"
            )),
            (false, true) => self.line(format_args!(
                "every text is the same, and the list is not: it was made by another version of \
                 cotl, or with other options"
            )),
            _ => {}
        }
        let names: Vec<&str> = texts.iter().map(|(_, text)| text.file.as_str()).collect();
        let names = if names.is_empty() {
            String::new()
        } else {
            format!("; other text: {}", names.join(", "))
        };
        self.line(format_args!(
            "{added} added, {gone} gone, {other} with other answers, {same} the same{names}"
        ));
    }
}

/// Several sources as a list for a person writes them: each that is written the same once.
fn said_once(all: &[Fields]) -> Result<String, String> {
    let mut seen = HashSet::new();
    let mut said = Vec::with_capacity(all.len());
    for of in all {
        let one = of.text("said")?;
        if seen.insert(one) {
            said.push(one);
        }
    }
    Ok(said.join(", "))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use cotl_core::{
        ChangedUse, Host, Limits, Listed, Pack, Place, Source, SourcePlace, Value, changes, load,
    };
    use cotl_made::Numbers;
    use cotl_made::flows::{self, PACK, PLACE, Program};

    use super::{Answer, Unread, compare, with_since};
    use crate::texts::Texts;
    use crate::{ListOfFile, effects_summary, fails_line, use_as_json};

    /// A folder of one test, which goes with it, also where the test fails.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("cotl-both-{}", std::process::id()));
            std::fs::create_dir(&path).expect("the folder is new");
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The list of a file in both forms: as the command prints it, and as a program is
    /// given it.
    struct Both {
        texts: Texts,
        listed: Vec<Listed>,
        printed: String,
    }

    impl Both {
        /// Nothing where the program has an error.
        fn of(file: &std::path::Path, made: &Program, host: &Host) -> Option<Self> {
            std::fs::write(file.with_file_name("lib.cotl"), &made.lib).expect("it is written");
            let name = file.to_str().expect("a name");
            let mut texts = Texts::of(name, &made.source);
            let known = texts.known().to_owned();
            let loaded = load(&known, &made.source, host, &mut texts).ok()?;
            let listed = loaded.listed(host, name).expect("a list");
            let mut list = ListOfFile::default();
            for action in &listed {
                let added = list.add_json(action, name, host, &texts);
                added.expect("it is a short list");
            }
            let files: Vec<String> = texts.lines().collect();
            let summary = effects_summary(1, list.uses, 0);
            Some(Self {
                printed: format!("{}\n{}{summary}\n", files.join("\n"), list.lines),
                texts,
                listed,
            })
        }

        fn since(&self, now: &Self, json: bool) -> String {
            match compare(&self.printed, &now.printed, json) {
                Ok(Answer { lines, .. }) => lines,
                Err(_) => panic!("{}\n{}", self.printed, now.printed),
            }
        }
    }

    /// The lines of a use with other answers that say which they are, as the command
    /// prints them.
    fn others(change: &ChangedUse<'_>) -> Vec<String> {
        let line = |of: &cotl_core::OtherSources<'_>| {
            let mut said: Vec<&str> = Vec::new();
            for source in of.sources {
                if !said.contains(&&*source.said) {
                    said.push(&source.said);
                }
            }
            let argument = of.argument.map_or(String::new(), |name| format!("{name} "));
            let word = if of.decides { "by" } else { "from" };
            format!("    {argument}{word} {}", said.join(", "))
        };
        change.others.iter().map(line).collect()
    }

    /// What the command prints of two lists that it reads is what a program is given of
    /// them.
    /// The list of a file with these lines between its first and its last.
    fn list(lines: &[String]) -> String {
        let uses = lines
            .iter()
            .filter(|line| line.contains(r#""kind": "effect""#));
        let (first, last) = (
            r#"{"kind": "file", "file": "it.cotl", "role": "named", "sha256": "0"}"#,
            format!(
                r#"{{"kind": "summary", "files": 1, "effects": {}, "errors": 0}}"#,
                uses.count()
            ),
        );
        format!("{first}\n{}\n{last}\n", lines.join("\n"))
    }

    fn compared(kept: &str, now: &str) -> String {
        match compare(kept, now, true) {
            Ok(answer) => answer.lines,
            Err(Unread::Kept(why) | Unread::Now(why)) => panic!("{why}"),
        }
    }

    /// How many lines of a kind the long lists have: a small part of the most that is read.
    const MANY: usize = 40_000;

    /// Compares a list with itself, which takes seconds here where the time is in proportion
    /// to the list, and minutes where it is as the square of it.
    fn is_compared_soon(lines: &[String]) {
        let text = list(lines);
        let began = worked();
        assert_eq!(compared(&text, &text).lines().count(), 1);
        let took = worked().saturating_sub(began);
        assert!(took < Duration::from_secs(20), "{took:?}");
    }

    /// How long this thread has worked: what else the machine does adds next to nothing to it.
    /// Where the system does not say so, it is the time on the wall.
    fn worked() -> Duration {
        static BEGAN: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let said = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
        let said = said.and_then(|said| said.split(' ').next()?.parse().ok());
        said.map_or_else(
            || BEGAN.get_or_init(Instant::now).elapsed(),
            Duration::from_nanos,
        )
    }

    #[test]
    fn a_list_of_many_actions_that_may_fail_is_compared_soon() {
        let fails = |at| {
            format!(
                r#"{{"kind": "fails", "file": "it.cotl", "line": 1, "in": "a{at}", "from": []}}"#
            )
        };
        is_compared_soon(&(0..MANY).map(fails).collect::<Vec<_>>());
    }

    #[test]
    fn a_list_of_many_files_and_kept_values_is_compared_soon() {
        let file = |at| {
            format!(
                r#"{{"kind": "file", "file": "{at}.cotl", "role": "used", "path": "{at}", "sha256": "0"}}"#
            )
        };
        let mut lines: Vec<String> = (0..MANY).map(file).collect();
        let last = MANY - 1;
        let source =
            format!(r#"{{"said": "k", "kind": "kept", "name": "k", "file": "{last}.cotl"}}"#);
        lines.push(format!(
            r#"{{"kind": "fails", "file": "it.cotl", "line": 1, "in": "a", "from": [{}]}}"#,
            vec![source; MANY].join(", ")
        ));
        is_compared_soon(&lines);
    }

    /// Of a use whose answers are others the lines of those are printed, and no other.
    #[test]
    fn the_arguments_with_another_answer_are_printed() {
        let uses = |asked: &str| {
            let of = r#""file": "it.cotl", "column": 1, "in": "a", "effect": ["asks"]"#;
            let from = |line| {
                format!(
                    r#"{{"from": [{{"said": "the answer {line}", "kind": "answer", "name": "ask", "file": "it.cotl", "line": {line}, "column": 1}}]}}"#
                )
            };
            list(&[
                format!(
                    r#"{{"kind": "effect", {of}, "line": 1, "said": "ask", "with": "{asked}"}}"#
                ),
                format!(r#"{{"kind": "effect", {of}, "line": 2, "said": "ask", "with": "same"}}"#),
                format!(
                    r#"{{"kind": "effect", {of}, "line": 3, "said": "do", "sources": {{"b": {}, "c": {}, "d": {}}}}}"#,
                    from(1),
                    from(2),
                    from(1)
                ),
            ])
        };
        let Ok(answer) = compare(&uses("one"), &uses("two"), false) else {
            panic!("they are lists");
        };
        let printed: Vec<&str> = answer.lines.lines().collect();
        let of_arguments = printed.iter().filter(|line| line.starts_with("    "));
        assert_eq!(
            of_arguments.collect::<Vec<_>>(),
            [&"    b from the answer 1", &"    d from the answer 1"],
            "{printed:?}"
        );
    }

    #[test]
    fn what_is_printed_of_a_line_with_space_round_it_is_json() {
        let of = |said: &str| {
            format!(
                r#"{{"kind": "effect", "file": "it.cotl", "line": 1, "column": 1, "in": "a", "said": "{said}", "effect": [], "with": "{said}"}}"#
            )
        };
        let kept = list(&[format!(" \t{} \t\r", of("one"))]);
        let printed = compared(&kept, &list(&[of("two")]));
        let read: Vec<Value> = printed
            .lines()
            .map(|line| Value::from_json(line, Limits::default()).expect(line))
            .collect();
        assert_eq!(read.len(), 3, "{printed}");
        assert!(
            printed.contains(r#""with": "one", "since": "gone"}"#),
            "{printed}"
        );
        // The space is no part of what is compared.
        assert_eq!(compared(&kept, &list(&[of("one")])).lines().count(), 1);
    }

    #[test]
    fn a_program_is_given_what_the_command_prints() {
        let folder = Folder::new();
        let file = folder.0.join("it.cotl");
        let pack = Pack::from_json(PACK).expect("the pack");
        let place = Place::from_json(PLACE).expect("the place");
        let host = Host::new(place, vec![pack]).expect("the host");
        let (mut same, mut different, mut other, mut fails) = (0, 0, 0, 0);
        for number in 0..60_u64 {
            let made = flows::program(Numbers(number));
            let Some(kept) = Both::of(&file, &made, &host) else {
                continue;
            };
            // Itself further down, two without one of its lines, and one that
            // has nothing to do with it.
            let mut later = vec![Program {
                source: format!("# Later.\n\n{}", made.source),
                ..made.clone()
            }];
            let lines: Vec<&str> = made.source.lines().collect();
            for nth in 0..2 {
                let mut lines = lines.clone();
                lines.remove((number as usize * 7 + nth * 5) % lines.len());
                later.push(Program {
                    source: lines.join("\n") + "\n",
                    ..made.clone()
                });
            }
            later.push(flows::program(Numbers(number + 1)));
            for later in later {
                let Some(now) = Both::of(&file, &later, &host) else {
                    continue;
                };
                let given = changes(&kept.listed, &now.listed);
                let of = |since| {
                    let gone = since == cotl_core::Since::Gone;
                    if gone { &kept.texts } else { &now.texts }
                };
                let mut uses = Vec::new();
                let mut marked = Vec::new();
                for change in &given.uses {
                    let line = use_as_json(change.listed, &host, of(change.since));
                    let line = line.expect("no use here is as long as a list may be");
                    uses.push(with_since(change.since, &line));
                    if change.since == cotl_core::Since::Other {
                        marked.extend(others(change));
                        other += 1;
                    }
                }
                let of_fails = |change: &cotl_core::ChangedFails<'_>| {
                    let column = |place: &SourcePlace| of(change.since).column(place);
                    let sources: Vec<Source> = change.sources.iter().copied().cloned().collect();
                    let from = cotl_core::tools::sources_as_value(&sources, &column);
                    let (within, line) = (&change.listed.within, i64::from(change.listed.line));
                    let line = fails_line(&change.listed.file, line, within, &from);
                    with_since(change.since, &line)
                };
                fails += given.fails.len();
                let of_fails: Vec<String> = given.fails.iter().map(of_fails).collect();
                let printed = kept.since(&now, true);
                let of_kind = |kind: &str| -> Vec<&str> {
                    let kind = format!("{{\"kind\": \"{kind}\"");
                    let lines = printed.lines();
                    lines.filter(|line| line.starts_with(&kind)).collect()
                };
                assert_eq!(of_kind("effect"), uses, "{}\n{}", made.source, later.source);
                assert_eq!(
                    of_kind("fails"),
                    of_fails,
                    "{}\n{}",
                    made.source,
                    later.source
                );
                let count = format!("\"same\": {},", given.same);
                assert!(printed.contains(&count), "{count}\n{printed}");
                let shown = kept.since(&now, false);
                let mut is_other = false;
                let of_others = shown.lines().filter(|line| {
                    if !line.starts_with(' ') {
                        is_other = line.starts_with('~');
                    }
                    is_other && line.starts_with(' ')
                });
                assert_eq!(of_others.collect::<Vec<_>>(), marked, "{shown}");
                if given.is_empty() {
                    same += 1;
                } else {
                    different += 1;
                }
            }
        }
        // The programs differ in each of the ways that are told.
        let counts = [same, different, other, fails];
        assert!(counts.iter().all(|count| *count >= 5), "{counts:?}");
    }
}
