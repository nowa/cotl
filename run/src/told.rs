//! What a host of rules says on its standard error (RFC 0019, "The command line"): a
//! line for a person, or with `--json` an object of JSON on one line, with `kind`.
//!
//! How the host says things is set once, before it says anything, and holds for the
//! process, as the standard error is the process's. A script of `cotl run` says
//! lines.
//!
//! | `kind` | Its fields | What it says |
//! |---|---|---|
//! | `finding` | Those of `cotl check --json` | An error of a file: the host does not start. |
//! | `host` | `message`, and `file` and `line` where it is of a rule | Something of the host itself: why it did not start, what it passed over or refused, what it could not write. |
//! | `rule` | `file`, `line`, `rule` | With `--trace`: a run of the rule begins, or with `goes_on` a run that waited goes on. |
//! | `call` | `file`, `line`, `call` | With `--trace`: a call, before it is done. |
//! | `run` | `file`, `line`, `event`, `ended`, `code`, `message`, `errors` | A run that ended as failed and a condition that failed, with `ended` as `failed`; and a run that waited and is let go, with `ended` as `let go`. |

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cotl_core::{Ahead, Finding, Limits, Record, Value, Work, function_named};

use crate::script::{shown, tell, tell_errors};
use crate::tables::HashMap;

/// How long a host says nothing more of what it said: of a condition of one rule that
/// fails with one code, and of a line of a program that is none that it takes.
const QUIET: Duration = Duration::from_secs(60);

/// When a host last said each thing that it does not say again for a while.
#[derive(Debug, Default)]
pub(crate) struct Seldom(HashMap<String, Instant>);

impl Seldom {
    /// Whether a thing was not said within the last while: it counts as said from
    /// here.
    pub(crate) fn is_new(&mut self, what: String, now: Instant) -> bool {
        // What is kept is bounded, whatever codes a file makes up.
        if self.0.len() >= 1024 {
            self.0.retain(|_, at| now.duration_since(*at) < QUIET);
            if self.0.len() >= 1024 {
                self.0.clear();
            }
        }
        match self.0.get(&what) {
            Some(at) if now.duration_since(*at) < QUIET => false,
            _ => {
                self.0.insert(what, now);
                true
            }
        }
    }
}

/// A message on one line, whatever a program or a file put into it.
pub(crate) fn one_line(message: &str) -> String {
    let mut line = String::with_capacity(message.len());
    for c in message.chars() {
        if c.is_control() {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
    }
    line
}

static JSON: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// What a host of this thread said, where it is kept and not written: for a
    /// host that is driven inside a process whose standard error is another's.
    static KEPT: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// Sets how the host says things from here on.
pub(crate) fn as_json(json: bool) {
    JSON.store(json, Ordering::Relaxed);
}

/// From here on, what a host of this thread says is kept, as the lines of `--json`,
/// and nothing of it is written.
pub(crate) fn keep() {
    KEPT.with(|kept| *kept.borrow_mut() = Some(Vec::new()));
}

/// What was kept since [`keep`]: from here on, a host of this thread writes again.
pub(crate) fn kept() -> Vec<String> {
    KEPT.with(|kept| kept.borrow_mut().take().unwrap_or_default())
}

fn is_json() -> bool {
    JSON.load(Ordering::Relaxed) || KEPT.with(|kept| kept.borrow().is_some())
}

/// Says a line: on the standard error, or among what is kept.
fn say(line: &str) {
    let is_kept = KEPT.with(|kept| match &mut *kept.borrow_mut() {
        Some(kept) => {
            kept.push(line.to_owned());
            true
        }
        None => false,
    });
    if !is_kept {
        tell(line);
    }
}

/// An object as one line of JSON, as `json.text` writes it: its `kind` first, then
/// its fields in their order.
fn object(kind: &str, fields: Vec<(&str, Value)>) -> String {
    let mut object = Record::default();
    object.set("kind".into(), Value::text(kind));
    for (name, value) in fields {
        object.set(name.into(), value);
    }
    let json = function_named("json.text").expect("a function of the language");
    let mut work = Work::new(None, Limits::default());
    match json.call(&[Value::Record(object)], None, &Ahead(0), &mut work) {
        Ok(Value::Text(text)) => text.as_str().to_owned(),
        // What is more than a text may be is not said in parts.
        _ => r#"{"kind": "host", "message": "what the host says here is more than a text may be"}"#
            .to_owned(),
    }
}

/// Something of the host itself. The line for a person begins with the name of the
/// tool, and the object has the message alone.
pub(crate) fn host(message: &str) {
    if is_json() {
        say(&object("host", vec![("message", Value::text(message))]));
    } else {
        say(&format!("cotl serve: {message}"));
    }
}

/// A finding of a file.
pub(crate) fn finding(file: &str, finding: &Finding) {
    if is_json() {
        say(&finding.to_json(file));
    } else {
        say(&shown(file, finding));
    }
}

/// The most bytes of kept errors that an object of `--json` holds: a line that would be
/// longer than a text may be is not said at all.
const ERRORS: usize = 64 << 10;

/// The errors that a step kept and that nobody took (RFC 0018, "The pack proc"), where
/// the host is about to say that the run failed. For a person they are written here, as
/// the programs wrote them. An object of `--json` has them as a field, so that the
/// standard error stays lines of JSON: this is its value, the end of a long text.
pub(crate) fn errors(errors: &str) -> Option<Value> {
    if !is_json() {
        tell_errors(errors);
        return None;
    }
    let from = errors.ceil_char_boundary(errors.len().saturating_sub(ERRORS));
    Some(Value::text(&errors[from..]))
}

/// Something at a line of a file, or of the file where no line is known. For a
/// person it is `FILE:LINE: ` and the text; as JSON it is an object of the kind with
/// `file`, `line` and the fields.
pub(crate) fn at(
    kind: &str,
    file: &str,
    line: Option<i64>,
    text: &str,
    fields: Vec<(&str, Value)>,
) {
    if is_json() {
        let mut all = vec![("file", Value::text(file))];
        all.extend(line.map(|line| ("line", Value::Int(line))));
        all.extend(fields);
        say(&object(kind, all));
    } else {
        match line {
            Some(line) => say(&format!("{file}:{line}: {text}")),
            None => say(&format!("{file}: {text}")),
        }
    }
}
