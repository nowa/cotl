//! The files of the rules: read, held to their examples, and hashed.

use std::fmt;

use cotl_core::tools::sha256;
use cotl_core::{Ahead, Files, Finding, Host, Loaded, Record, UseError, Used, Value, load};

use crate::state::Unread;

/// A file of rules, as its host has it.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The name under which it is loaded. What is kept for it is kept under this name.
    pub name: &'a str,
    /// Its text.
    pub text: &'a str,
}

/// Why no rule is set off: nothing was done, and nothing that is kept was changed.
#[derive(Debug)]
#[non_exhaustive]
pub enum NotRead {
    /// Files have errors, each named with its findings. An example that does not hold
    /// is an error of its file.
    Files(Vec<(String, Vec<Finding>)>),
    /// A rule asks an event of the clock for what it does not take.
    #[non_exhaustive]
    Clock {
        /// The file.
        file: String,
        /// The line of the rule.
        line: u32,
        /// What is wrong.
        message: String,
    },
    /// Two files have this name: two of those that are given, or a file that keeps
    /// something and another that is given or used. By its name a file has its state, and
    /// by it the host is told of the file.
    SameName(String),
    /// The state of a file is not read.
    #[non_exhaustive]
    State {
        /// The file.
        file: String,
        /// Why.
        why: Unread,
    },
}

impl fmt::Display for NotRead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Files(files) => {
                let mut first = true;
                for (file, findings) in files {
                    for finding in findings.iter().filter(|finding| finding.is_error()) {
                        if !std::mem::take(&mut first) {
                            writeln!(f)?;
                        }
                        let (line, column) = (finding.start.line, finding.start.column);
                        write!(f, "{file}:{line}:{column}: {}", finding.message)?;
                    }
                }
                Ok(())
            }
            Self::Clock {
                file,
                line,
                message,
            } => write!(f, "{file}:{line}: {message}"),
            Self::SameName(file) => write!(
                f,
                "two files have the name {file}: a file has its state by its name, so each needs one of its own"
            ),
            Self::State { file, why } => write!(f, "the state of {file} is not read: {why}"),
        }
    }
}

impl std::error::Error for NotRead {}

/// A file that was read, with the hash of its text and of each text that it uses: a run
/// that waits is kept with them, and goes on with the same texts alone.
#[derive(Debug)]
pub(crate) struct Read {
    pub(crate) name: String,
    pub(crate) loaded: Loaded,
    pub(crate) hashes: Value,
}

impl Read {
    /// The hash of the text that was read under this name.
    pub(crate) fn hash_of(&self, name: &str) -> Option<&str> {
        let Value::List(files) = &self.hashes else {
            return None;
        };
        let is_it = |of: &&Record| matches!(of.get_str("file"), Some(Value::Text(file)) if file.as_str() == name);
        let mut files = files.iter().filter_map(|file| match file {
            Value::Record(file) => Some(file),
            _ => None,
        });
        match files.find(is_it)?.get_str("hash") {
            Some(Value::Text(hash)) => Some(hash.as_str()),
            _ => None,
        }
    }
}

/// Reads the files. Each with an error is told, and then none is read.
pub(crate) fn read(
    sources: &[Source<'_>],
    host: &Host,
    files: &mut dyn Files,
) -> Result<Vec<Read>, NotRead> {
    for (at, source) in sources.iter().enumerate() {
        if sources[..at].iter().any(|of| of.name == source.name) {
            return Err(NotRead::SameName(source.name.to_owned()));
        }
    }
    let mut read = Vec::with_capacity(sources.len());
    let mut wrong = Vec::new();
    for source in sources {
        let mut hashed = Hashed {
            files: &mut *files,
            hashes: vec![(source.name.to_owned(), sha256(source.text.as_bytes()))],
        };
        let loaded = load(source.name, source.text, host, &mut hashed);
        let loaded = loaded.and_then(|loaded| {
            let failed = loaded.examples(source.text, host, &Ahead(0));
            if failed.iter().any(Finding::is_error) {
                Err(failed)
            } else {
                Ok(loaded)
            }
        });
        match loaded {
            Ok(loaded) => read.push(Read {
                name: source.name.to_owned(),
                loaded,
                hashes: hashed.value(),
            }),
            Err(findings) => wrong.push((source.name.to_owned(), findings)),
        }
    }
    if wrong.is_empty() {
        Ok(read)
    } else {
        Err(NotRead::Files(wrong))
    }
}

/// The files of the host, with the hash of each text that is read.
struct Hashed<'a> {
    files: &'a mut dyn Files,
    hashes: Vec<(String, String)>,
}

impl Files for Hashed<'_> {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let used = self.files.used(from, path)?;
        if !self.hashes.iter().any(|(name, _)| *name == used.name) {
            let hash = sha256(used.text.as_bytes());
            self.hashes.push((used.name.clone(), hash));
        }
        Ok(used)
    }
}

impl Hashed<'_> {
    /// The files and their hashes, in the order of their names.
    fn value(mut self) -> Value {
        self.hashes.sort();
        let files = self.hashes.into_iter().map(|(name, hash)| {
            let mut file = Record::default();
            file.set("file".into(), Value::text(name));
            file.set("hash".into(), Value::text(hash));
            Value::Record(file)
        });
        Value::list(files.collect())
    }
}

/// What is no longer the same between the files with which a run was kept and the files
/// as they are now.
pub(crate) fn no_longer(then: &Value, now: &Value) -> String {
    let pairs = |files: &Value| -> Vec<(String, String)> {
        let Value::List(files) = files else {
            return Vec::new();
        };
        let pair = |file: &Value| {
            let Value::Record(file) = file else {
                return None;
            };
            match (file.get_str("file"), file.get_str("hash")) {
                (Some(Value::Text(name)), Some(Value::Text(hash))) => {
                    Some((name.as_str().to_owned(), hash.as_str().to_owned()))
                }
                _ => None,
            }
        };
        files.iter().filter_map(pair).collect()
    };
    let (then, now) = (pairs(then), pairs(now));
    for (file, hash) in &then {
        match now.iter().find(|(name, _)| name == file) {
            Some((_, same)) if same == hash => {}
            Some(_) => return format!("the file {file} is no longer the same"),
            None => return format!("the file {file} is no longer used"),
        }
    }
    "the files that it uses are no longer the same".to_owned()
}
