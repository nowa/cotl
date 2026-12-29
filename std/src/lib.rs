//! The standard packs of cotl: `clock`, `env` and `file` (RFC 0017, "The standard
//! packs").
//!
//! A pack is data: [`CLOCK`], [`ENV`] and [`FILE`] are the three as JSON, as a host
//! declares them, and [`packs`] is what they are read as. [`Standard`] gives their
//! facts. A host mounts each of the three or not, and gives the events of the clock
//! itself, where it takes rules: this crate keeps no time.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cotl_core::{Failure, FailureCode, Fallible, Limits, Pack, Time, Value};

/// The pack `clock`, as JSON.
pub const CLOCK: &str = include_str!("../packs/clock.json");
/// The pack `env`, as JSON.
pub const ENV: &str = include_str!("../packs/env.json");
/// The pack `file`, as JSON.
pub const FILE: &str = include_str!("../packs/file.json");

/// The three packs, as their JSON is read. No start reads it: the build script of this
/// crate did, and wrote down the Rust that makes what it found (`build.rs`).
pub fn packs() -> Vec<Pack> {
    packs_ready()
}

/// The pack `clock`: the fact `clock.now`, and the events `clock.at` and `clock.tick`. A
/// host that mounts it gives the fact ([`Standard::fact`] does) and sets off the events.
/// One that has rules through the crate `cotl-rules`, and gives no `clock.now`, mounts
/// `cotl_rules::clock()` in its place, which has the events alone.
pub fn clock() -> Pack {
    named("clock")
}

/// The pack `env`: the variables of the environment.
pub fn env() -> Pack {
    named("env")
}

/// The pack `file`: what a file reads of the files of the host.
pub fn file() -> Pack {
    named("file")
}

fn named(name: &str) -> Pack {
    let mut packs = packs_ready().into_iter();
    let pack = packs.find(|pack| pack.name() == name);
    pack.expect("the packs of this crate have these names")
}

include!(concat!(env!("OUT_DIR"), "/ready.rs"));

/// The facts of the standard packs, as a host gives them.
#[derive(Clone, Debug)]
pub struct Standard {
    /// Where a path that does not begin with `/` is taken from.
    folder: PathBuf,
    limits: Limits,
}

impl Standard {
    /// The facts for a host whose paths are taken from `folder`, at a place with
    /// these limits: what a fact gives is no larger than they let a value be.
    ///
    /// They bound neither the folder nor the variables. A host that gives a file only some of
    /// the variables looks at the name itself before it asks for `env`, and leaves the other
    /// names out of what `env.names` gives.
    pub fn new(folder: impl Into<PathBuf>, limits: Limits) -> Self {
        Self {
            folder: folder.into(),
            limits,
        }
    }

    /// The path that a text names: itself where it begins with `/`, and else from the
    /// folder of the host. An empty text names nothing, as it does for the system, and
    /// not that folder.
    pub fn path(&self, written: &str) -> PathBuf {
        if written.is_empty() {
            return PathBuf::new();
        }
        self.folder.join(written)
    }

    /// The value of a fact of the three packs, with its arguments in the order of its
    /// parameters, or nothing where the name is none of theirs.
    pub fn fact(&self, name: &str, args: &[Value]) -> Option<Fallible<Value>> {
        Some(match name {
            "clock.now" => now(),
            "env" => text_of(name, args).and_then(variable),
            "env.names" => self.variables(),
            "file.exists" => text_of(name, args).and_then(|path| exists(&self.path(path))),
            "file.read" => {
                let (path, invalid) = args.split_at(args.len().min(1));
                let replaces = matches!(invalid, [Value::Text(way)] if way.as_str() == "replace");
                text_of(name, path).and_then(|path| self.read(path, replaces))
            }
            "file.list" => text_of(name, args).and_then(|path| self.list(path)),
            _ => return None,
        })
    }

    /// A file, open to be read, with the failures of `file.read` where it cannot be:
    /// for a host that reads a file in another way, as line by line.
    pub fn open(&self, written: &str) -> Fallible<std::fs::File> {
        let path = self.path(written);
        let file = std::fs::File::open(&path).map_err(|error| refused(written, &error))?;
        // A folder opens on some systems, and is no file.
        if file.metadata().is_ok_and(|about| about.is_dir()) {
            return Err(not_there(written, "is a folder, and no file"));
        }
        Ok(file)
    }

    /// `file.read`: the text of a file, up to the limit of a text.
    fn read(&self, written: &str, replaces: bool) -> Fallible<Value> {
        let file = self.open(written)?;
        let mut bytes = Vec::new();
        // One byte past the limit is enough to know that the file is longer.
        file.take(self.limits.text.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| refused(written, &error))?;
        let most = self.limits.text;
        let too_long = || {
            Failure::new(
                FailureCode::Limit,
                format!("{written} is longer than a text may be here, {most} bytes"),
            )
        };
        if bytes.len() as u64 > most {
            return Err(too_long());
        }
        match String::from_utf8(bytes) {
            Ok(text) => Ok(Value::text(text)),
            Err(wrong) if replaces => replaced(wrong.as_bytes(), most)
                .map(Value::text)
                .ok_or_else(too_long),
            Err(_) => Err(Failure::new(
                FailureCode::BadInput,
                format!("{written} is not UTF-8"),
            )),
        }
    }

    /// `env.names`: the names that `env` takes and of which there is a variable, in the
    /// order of their bytes.
    fn variables(&self) -> Fallible<Value> {
        let names = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
        let mut names: Vec<String> = names.filter(|name| is_name(name)).collect();
        names.sort_unstable();
        names.dedup();
        if names.len() as u64 > self.limits.list {
            return Err(Failure::new(
                FailureCode::Limit,
                format!(
                    "the environment holds more names than a list may hold here, {}",
                    self.limits.list
                ),
            ));
        }
        Ok(Value::list(names.into_iter().map(Value::text).collect()))
    }

    /// `file.list`: the names in a folder, in the order of their bytes.
    fn list(&self, written: &str) -> Fallible<Value> {
        let entries =
            std::fs::read_dir(self.path(written)).map_err(|error| refused(written, &error))?;
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| refused(written, &error))?;
            let name = entry.file_name().into_string().map_err(|_| {
                Failure::new(
                    FailureCode::BadInput,
                    format!("a name in {written} is not UTF-8"),
                )
            })?;
            if names.len() as u64 >= self.limits.list {
                return Err(Failure::new(
                    FailureCode::Limit,
                    format!(
                        "{written} holds more names than a list may hold here, {}",
                        self.limits.list
                    ),
                ));
            }
            names.push(name);
        }
        names.sort_unstable();
        Ok(Value::list(names.into_iter().map(Value::text).collect()))
    }
}

/// Bytes as a text of `most` bytes at most, with U+FFFD for what is no UTF-8: one for a
/// character that was begun and not completed, and one for each other byte. It is what
/// `file.read` gives with `invalid="replace"`, for a host that reads a file in another
/// way, as line by line. Nothing where the text would be longer, and no more of it is made
/// then.
///
/// ```
/// use cotl_std::replaced;
///
/// assert_eq!(replaced(b"a\xffb", 5).as_deref(), Some("a\u{fffd}b"));
/// // U+FFFD is three bytes, so the text is one of five.
/// assert_eq!(replaced(b"a\xffb", 4), None);
/// ```
#[must_use]
pub fn replaced(bytes: &[u8], most: u64) -> Option<String> {
    let mut text = String::new();
    for chunk in bytes.utf8_chunks() {
        for piece in [
            chunk.valid(),
            if chunk.invalid().is_empty() {
                ""
            } else {
                "\u{fffd}"
            },
        ] {
            if (text.len() + piece.len()) as u64 > most {
                return None;
            }
            text.push_str(piece);
        }
    }
    Some(text)
}

/// `clock.now`: the time of the system.
fn now() -> Fallible<Value> {
    let micros = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_micros()).ok(),
        Err(before) => i64::try_from(before.duration().as_micros())
            .ok()
            .map(|micros| -micros),
    };
    micros.and_then(Time::at).map(Value::Time).ok_or_else(|| {
        Failure::new(
            FailureCode::OutOfRange,
            "the clock of the system is outside the years 0000 to 9999",
        )
    })
}

/// `env(name)`: a variable of the environment, or none.
fn variable(name: &str) -> Fallible<Value> {
    if !is_name(name) {
        return Ok(Value::None);
    }
    match std::env::var(name) {
        Ok(value) => Ok(Value::text(value)),
        Err(std::env::VarError::NotPresent) => Ok(Value::None),
        Err(std::env::VarError::NotUnicode(_)) => Err(Failure::new(
            FailureCode::BadInput,
            format!("the variable {name} is not UTF-8"),
        )),
    }
}

/// Whether a variable can have the name: the system would refuse another.
fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['=', '\0'])
}

/// `file.exists(path)`: whether a file or a folder is there. A link that leads nowhere
/// is nothing that is there.
fn exists(path: &Path) -> Fallible<Value> {
    match path.try_exists() {
        Ok(there) => Ok(Value::bool(there)),
        // A name that is longer than the system takes, or a part of the path that is
        // a file: nothing can be there.
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotADirectory | ErrorKind::InvalidFilename | ErrorKind::InvalidInput
            ) =>
        {
            Ok(Value::bool(false))
        }
        Err(error) => Err(Failure::new(
            FailureCode::Refused,
            format!("{}: {error}", path.display()),
        )),
    }
}

/// The one argument of a fact, which is a text.
fn text_of<'a>(name: &str, args: &'a [Value]) -> Fallible<&'a str> {
    match args {
        [Value::Text(text)] => Ok(text.as_str()),
        [other] => Err(Failure::new(
            FailureCode::WrongKind,
            format!(
                "{name} takes a text, and this is {}",
                other.kind().with_article()
            ),
        )),
        _ => Err(Failure::new(
            FailureCode::BadArguments,
            format!("{name} takes one argument"),
        )),
    }
}

fn not_there(written: &str, why: &str) -> Box<Failure> {
    Failure::new(FailureCode::NotThere, format!("{written} {why}"))
}

/// The failure of a file or a folder that the system does not give: `not_there` where
/// nothing of that kind is there, and `refused` for everything else that the system
/// says, with its words.
fn refused(written: &str, error: &std::io::Error) -> Box<Failure> {
    match error.kind() {
        // The last two are of a path that the system cannot take, as one with a
        // byte of zero in it: nothing is there.
        ErrorKind::NotFound
        | ErrorKind::NotADirectory
        | ErrorKind::IsADirectory
        | ErrorKind::InvalidFilename
        | ErrorKind::InvalidInput => not_there(written, "is not there"),
        _ => Failure::new(FailureCode::Refused, format!("{written}: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pack_is_had_by_its_name() {
        assert_eq!([clock(), env(), file()].to_vec(), packs());
    }

    /// A folder of this test alone, which is removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("cotl-std-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn fact(standard: &Standard, name: &str, arg: &str) -> Fallible<Value> {
        standard.fact(name, &[Value::text(arg)]).unwrap()
    }

    fn code(result: Fallible<Value>) -> String {
        result.unwrap_err().code.as_str().to_owned()
    }

    #[test]
    fn the_packs_that_are_held_ready_are_what_their_json_is_read_as() {
        let ready = packs();
        assert_eq!(ready.len(), 3);
        for (ready, text) in ready.iter().zip([CLOCK, ENV, FILE]) {
            let read = Pack::from_json(text).expect("a pack of this crate is read");
            assert!(
                *ready == read,
                "the pack `{}` is not what its JSON is read as",
                read.name()
            );
        }
    }

    #[test]
    fn the_packs_are_read_and_say_what_the_specification_says() {
        let packs = packs();
        let names: Vec<&str> = packs.iter().map(Pack::name).collect();
        assert_eq!(names, ["clock", "env", "file"]);
        assert!(packs.iter().all(|pack| pack.version() == 0));
        // Every fact of the packs is one that this crate gives.
        let place = cotl_core::Place::from_json(
            r#"{"place": "all", "level": 3, "packs": ["clock", "env", "file"]}"#,
        )
        .unwrap();
        let host = cotl_core::Host::new(place, packs).unwrap();
        let lines = host.described_json();
        let facts: Vec<&str> = lines
            .iter()
            .filter(|line| line.starts_with("{\"kind\": \"fact\""))
            .map(|line| line.split('"').nth(11).unwrap())
            .collect();
        assert_eq!(
            facts,
            [
                "clock.now",
                "env",
                "env.names",
                "file.exists",
                "file.read",
                "file.list"
            ]
        );
        let standard = Standard::new("/", Limits::default());
        for name in facts {
            let args: &[Value] = if ["clock.now", "env.names"].contains(&name) {
                &[]
            } else {
                &[Value::text("x")]
            };
            assert!(standard.fact(name, args).is_some(), "{name}");
        }
        assert!(standard.fact("file.stat", &[Value::text("x")]).is_none());
        let events = lines
            .iter()
            .filter(|line| line.starts_with("{\"kind\": \"event\""))
            .count();
        assert_eq!(events, 2);
    }

    #[test]
    fn the_clock_gives_a_time_of_now() {
        let standard = Standard::new("/", Limits::default());
        let Ok(Value::Time(now)) = standard.fact("clock.now", &[]).unwrap() else {
            panic!("no time");
        };
        // After this was written, and before the year 2100.
        assert!(now.micros() > 1_764_000_000_000_000 && now.micros() < 4_102_444_800_000_000);
    }

    #[test]
    fn a_variable_is_its_text_or_none() {
        let standard = Standard::new("/", Limits::default());
        let path = fact(&standard, "env", "PATH").unwrap();
        assert!(matches!(path, Value::Text(text) if !text.is_empty()));
        for name in ["COTL_STD_NO_SUCH_VARIABLE", "", "A=B", "A\0B"] {
            assert!(
                matches!(fact(&standard, "env", name), Ok(Value::None)),
                "{name:?}"
            );
        }
        let wrong = standard.fact("env", &[Value::Int(1)]).unwrap();
        assert_eq!(code(wrong), "wrong_kind");
    }

    #[test]
    fn the_names_of_the_variables_are_those_that_have_a_value() {
        let standard = Standard::new("/", Limits::default());
        let Ok(Value::List(names)) = standard.fact("env.names", &[]).unwrap() else {
            panic!("no list");
        };
        let names: Vec<String> = (names.iter())
            .map(|name| match name {
                Value::Text(name) => name.as_str().to_owned(),
                other => panic!("the name {other:?}"),
            })
            .collect();
        assert!(names.iter().any(|name| name == "PATH"));
        assert!(names.is_sorted() && !names.iter().any(|name| name.contains('=')));
        for name in &names {
            assert!(
                !matches!(fact(&standard, "env", name), Ok(Value::None)),
                "{name}"
            );
        }
    }

    #[test]
    fn a_file_is_read_listed_and_looked_for() {
        let scratch = Scratch::new("files");
        std::fs::write(scratch.0.join("b.txt"), "two\nlines\n").unwrap();
        std::fs::write(scratch.0.join("a.bin"), [0xff, 0xfe]).unwrap();
        std::fs::create_dir(scratch.0.join("sub")).unwrap();
        let standard = Standard::new(&scratch.0, Limits::default());
        let holds =
            |name: &str| matches!(fact(&standard, "file.exists", name), Ok(value) if value.holds());

        assert!(holds("b.txt") && holds("sub") && holds(scratch.0.to_str().unwrap()));
        assert!(!holds("c.txt") && !holds("b.txt/inside") && !holds(""));
        assert!(!holds(&"n".repeat(5000)));

        let text = fact(&standard, "file.read", "b.txt").unwrap();
        assert!(matches!(text, Value::Text(text) if text.as_str() == "two\nlines\n"));
        assert_eq!(code(fact(&standard, "file.read", "c.txt")), "not_there");
        assert_eq!(code(fact(&standard, "file.read", "sub")), "not_there");
        assert_eq!(
            code(fact(&standard, "file.read", "b.txt/inside")),
            "not_there"
        );
        assert_eq!(code(fact(&standard, "file.read", "a.bin")), "bad_input");
        for nothing in ["", "b.txt\0", &"n".repeat(5000)] {
            assert_eq!(code(fact(&standard, "file.read", nothing)), "not_there");
            assert_eq!(code(fact(&standard, "file.list", nothing)), "not_there");
            assert!(!holds(nothing));
        }

        let names = fact(&standard, "file.list", ".").unwrap();
        let Value::List(names) = names else {
            panic!("no list")
        };
        let names: Vec<String> = names
            .iter()
            .map(|name| match name {
                Value::Text(text) => text.as_str().to_owned(),
                _ => panic!("no text"),
            })
            .collect();
        assert_eq!(names, ["a.bin", "b.txt", "sub"]);
        assert_eq!(code(fact(&standard, "file.list", "nothing")), "not_there");
        assert_eq!(code(fact(&standard, "file.list", "b.txt")), "not_there");
    }

    #[test]
    fn what_a_fact_gives_is_within_the_limits_of_the_place() {
        let scratch = Scratch::new("limits");
        std::fs::write(scratch.0.join("eight"), "12345678").unwrap();
        std::fs::write(scratch.0.join("nine"), "123456789").unwrap();
        let mut limits = Limits::default();
        (limits.text, limits.list) = (8, 2);
        let standard = Standard::new(&scratch.0, limits);
        assert!(fact(&standard, "file.read", "eight").is_ok());
        assert_eq!(code(fact(&standard, "file.read", "nine")), "limit");
        assert!(fact(&standard, "file.list", ".").is_ok());
        std::fs::write(scratch.0.join("ten"), "").unwrap();
        assert_eq!(code(fact(&standard, "file.list", ".")), "limit");
        // Every environment in which the tests are run has more variables than one.
        let mut names = |list| {
            limits.list = list;
            let standard = Standard::new(&scratch.0, limits);
            standard.fact("env.names", &[]).expect("a fact of a pack")
        };
        assert_eq!(code(names(1)), "limit");
        assert!(names(100_000).is_ok());
    }

    /// U+FFFD is three bytes, and the limit is of the text that has it.
    #[test]
    fn a_file_is_read_with_what_is_no_utf_8_replaced_where_it_is_asked_for() {
        let scratch = Scratch::new("replaced");
        // Two bytes that begin nothing, and a character that is not completed.
        std::fs::write(scratch.0.join("a.log"), b"a\xff\xffb\xe4\xb8c").unwrap();
        let read = |limit: u64, way: Value| {
            let mut limits = Limits::default();
            limits.text = limit;
            let standard = Standard::new(&scratch.0, limits);
            let read = standard.fact("file.read", &[Value::text("a.log"), way]);
            read.expect("a fact of the packs")
        };
        let replaced = Value::text("a\u{fffd}\u{fffd}b\u{fffd}c");
        assert!(read(12, Value::text("replace")).unwrap().equals(&replaced));
        assert_eq!(code(read(11, Value::text("replace"))), "limit");
        // Its bytes alone are past it.
        assert_eq!(code(read(6, Value::text("replace"))), "limit");
        for way in [Value::text("fail"), Value::None] {
            assert_eq!(code(read(12, way)), "bad_input");
        }
    }

    #[cfg(unix)]
    #[test]
    fn what_the_system_does_not_let_a_fact_read_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = Scratch::new("refused");
        let secret = scratch.0.join("secret");
        std::fs::write(&secret, "x").unwrap();
        std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Who may read every file, as root, is refused nothing: there is nothing to
        // tell then. Where every test is asked for, as `make code` asks, the test
        // fails: one that gave up is not counted as one that passed.
        if std::fs::read(&secret).is_ok() {
            assert!(
                std::env::var_os("COTL_EVERY_TEST").is_none(),
                "COTL_EVERY_TEST asks for every test, and this one is not run: \
                 who runs it may read every file"
            );
            eprintln!("not run: who runs this test may read every file");
            return;
        }
        let standard = Standard::new(&scratch.0, Limits::default());
        assert_eq!(code(fact(&standard, "file.read", "secret")), "refused");
    }
}
