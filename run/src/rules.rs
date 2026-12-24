//! `cotl serve`, a host of cotl for rules: it stays, takes events, and sets off the
//! rules of files (RFC 0019).
//!
//! The host has one loop. A run of a rule has a host of its own, as the run of a
//! script has, which does its steps and holds what they wait for; the loop gives each
//! run a turn, the steps up to the next thing that the run waits for, and waits for
//! all that the runs wait for at once, together with the lines of the source, the
//! times of the clock and the signals. So a run that waits holds no other back, and
//! nothing that the loop does for one run waits: a run that is ended gives up its
//! programs in its turns, and what it leaves behind is looked at with the rest.
//!
//! A source that gives a pack speaks the protocol of [`crate::protocol`]. The host
//! says the watches, takes each event for the rules of the watches that it names,
//! says what the rules answered where the event takes an answer, and asks the
//! source for each use of an action of its pack. What it says is written without a
//! wait, so a source that does not read holds no run back.

use crate::tables::HashMap;
use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::io::{self, Read as _, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cotl_core::{
    Ahead, DataError, Event, Failure, FailureCode, Files, Finding, Host, Limits, Loaded, Mode,
    Pack, Place, Record, Reply, RuleHead, Run, Time, UseError, Used, Value, Work, function_named,
    load,
};

use crate::files;
use crate::place::PlaceError;
use crate::programs::{self, Errors, GRACE, How, Input, To};
use crate::protocol::{self, PROTOCOL, Said, Says};
use crate::script::{
    Came, Disk, Ended, Left, Reads, Script, Shows, kept_errors, note_the_tool, shown,
    working_folder,
};
use crate::started::Started;
use crate::state::State;
use crate::step_files::{Opened, StepFiles};
use crate::sys::{self, Signals};
use crate::told;

/// The place `serve`, as JSON.
pub const SERVE: &str = include_str!("../serve.json");

/// The most that a place of `--place` may have: the place `serve` at level 3, with
/// no limit of units and of calls.
const WIDEST: &str = r#"{
  "place": "serve",
  "level": 3,
  "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
  "only": ["clock.*", "env", "file.*", "proc.*", "out.*", "script.path", "script.dir", "script.cwd", "script.tool", "script.os", "script.arch"],
  "keeps": false,
  "parallel": 64,
  "limits": {"text": 67108864, "list": 1000000}
}"#;

/// The options of `cotl serve`.
#[derive(Clone, Debug, Default)]
pub struct Serve {
    /// Whether each call is printed on the standard error before it is done, and
    /// each rule when a run of it begins.
    pub trace: bool,
    /// The file of the place that the files are read and run at, in the place of
    /// `serve`.
    pub place: Option<String>,
    /// The name of the events of a plain source: each line that it writes is one.
    pub lines: Option<String>,
    /// The file of the pack of a source that speaks the protocol.
    pub pack: Option<String>,
    /// The folder in which the host keeps: with it the place keeps.
    pub state: Option<String>,
    /// Whether every run is worked out and nothing is done: each call that a run
    /// would make is printed on the standard output, and so is each answer.
    pub dry: bool,
    /// What is assumed in such a host: the value that each use of an action gives, or
    /// that a fact has, by its name.
    pub assume: Vec<(String, Value)>,
    /// Whether what the host says on the standard error is lines of JSON.
    pub json: bool,
}

/// The status of a host that did nothing: an error of a file, of the command line or
/// of the source.
const NOT_STARTED: u8 = 2;
/// The status of a host whose source did not end as done.
const SOURCE_FAILED: u8 = 1;
/// How long the deferred steps of the runs have after a signal.
const TIDY: Duration = Duration::from_secs(15);
/// The most lines of the source that are taken before the runs have their turns.
const LINES_A_PASS: usize = 64;
/// How long the host says nothing more of what it said: of a condition of one rule
/// that fails with one code, and of a line that is no event.
const QUIET: Duration = Duration::from_secs(60);
/// How long the host waits for the `hello` of a source that speaks the protocol.
const HELLO: Duration = Duration::from_secs(5);
/// The longest that the host waits where a rule names a time of day: the clock of
/// the wall may be set while the host waits.
const WALL: Duration = Duration::from_secs(60);

/// The pack of a plain source: one event of the name that is given, with any fields,
/// which is asked for nothing and takes no answer.
///
/// # Errors
///
/// The name is no name of an event.
pub fn lines_pack(name: &str) -> Result<Pack, DataError> {
    let is_word = |word: &str| {
        let mut letters = word.chars();
        letters
            .next()
            .is_some_and(|first| first.is_ascii_lowercase())
            && letters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    if !name.split('.').all(is_word) {
        return Err(DataError {
            at: String::new(),
            message: format!(
                "`{name}` is no name of an event: a name is words of small letters, digits and `_`, with dots between them"
            ),
        });
    }
    let pack = format!(
        r#"{{"pack": "source", "version": 0, "events": [{{"name": "{name}", "description": "A line that the source wrote.", "fields": {{"type": "object"}}}}]}}"#
    );
    Pack::from_json(&pack)
}

/// The place `serve` with the packs of this host, and with the pack of a source
/// beside them where one is given. With the text of a place, that place stands for
/// `serve`: it may have less and nothing more, but that its level may be 3 and that
/// it may leave out `units` and `calls`.
///
/// # Errors
///
/// The text is no place, the place does not go with the packs and the source, or
/// it has more than a place of `serve` may have.
pub fn host_of_rules(
    place: Option<&str>,
    source: Option<&Pack>,
    keeps: bool,
) -> Result<Host, PlaceError> {
    let read = |text: &str| {
        let place = Place::from_json(text)?;
        Ok::<_, PlaceError>(if keeps { place.keeping() } else { place })
    };
    let with = |place: Place| {
        let mut packs = crate::packs();
        let place = match source {
            Some(pack) => {
                packs.push(pack.clone());
                place.with_source(pack)
            }
            None => place,
        };
        Host::new(place, packs).map_err(PlaceError::from)
    };
    let Some(text) = place else {
        return with(read(SERVE)?);
    };
    let host = with(read(text)?)?;
    let more = host.more_than(&with(read(WIDEST)?)?);
    if more.is_empty() {
        Ok(host)
    } else if host.more_than(&with(read(WIDEST)?.keeping())?).is_empty() {
        // All that the place has more is that it keeps.
        Err(PlaceError::Keeps)
    } else {
        Err(PlaceError::MoreThanServe(more))
    }
}

/// What the line of a file of rules and the host say together of where the file is
/// read, where `told` is what the command line and the files before it said. A file of
/// rules is of the place `serve` or of a place that has less, and its source is one:
/// the lines of a program, or the one pack that it gives.
fn place_of_rules(
    file: &Path,
    said: &cotl_core::Said,
    told: &crate::Told,
) -> Result<crate::Told, Box<cotl_core::Finding>> {
    use cotl_core::Code;
    let both = crate::agreed(file, said, told)?;
    match &both.place {
        Some(crate::Named::Name(name)) if name == crate::OF_RUN => {
            let mut finding = said.place.part().error(
                Code::NotHere,
                "the file says the place `run`, and `cotl serve` reads its files at the place `serve`",
            );
            finding.hint = Some("`cotl run FILE` runs a script".to_owned());
            return Err(Box::new(finding));
        }
        Some(crate::Named::Name(name)) if name != crate::OF_SERVE => {
            return Err(Box::new(crate::no_such_place(
                said,
                "`cotl serve`",
                &[crate::OF_SERVE],
            )));
        }
        _ => {}
    }
    let one =
        "a host of rules takes one source: the lines of a program, or the one pack that it gives";
    if both.packs.len() > 1 {
        let part = said.packs.last().unwrap_or(&said.line);
        return Err(Box::new(part.error(Code::NotHere, one)));
    }
    if both.lines.is_some() && !both.packs.is_empty() {
        let part = said.lines.as_ref().or(said.packs.first());
        return Err(Box::new(
            part.unwrap_or(&said.line).error(Code::NotHere, one),
        ));
    }
    Ok(both)
}

/// A file of the command line: its path as the person wrote it, the name under which
/// it is loaded, and its text.
struct Read {
    written: String,
    known: String,
    text: String,
}

/// The files of the disk, with the hash of each text that is read: a run that waits is
/// written down with the hashes of its file and of the files that it uses.
struct Hashed(Vec<(String, String)>);

impl Files for Hashed {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let used = Disk.used(from, path)?;
        if !self.0.iter().any(|(name, _)| *name == used.name) {
            let hash = files::sha256_of(used.text.as_bytes());
            self.0.push((used.name.clone(), hash));
        }
        Ok(used)
    }
}

impl Hashed {
    /// The files and their hashes as a value, in the order of their names.
    fn written(mut self) -> Value {
        self.0.sort();
        let files = self.0.into_iter().map(|(name, hash)| {
            let mut file = Record::default();
            file.set("file".into(), Value::text(&name));
            file.set("hash".into(), Value::text(&hash));
            Value::Record(file)
        });
        Value::list(files.collect())
    }
}

/// What is no longer the same between the files that a run was written down with and
/// the files as they are now.
fn no_longer(then: &Value, now: &Value) -> String {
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

/// A rule of a file, with the runs of it.
struct Ruled {
    /// The file, by its place among those of the host, and the rule, by its place
    /// among those of the file.
    file: usize,
    number: usize,
    head: RuleHead,
    /// The runs of it that go on, by their numbers.
    going: Vec<u64>,
    /// With `queue`, the events whose runs wait their turn.
    waiting: VecDeque<Pending>,
    /// With `restart`, the event of the run that begins once the run that goes on
    /// has ended.
    next: Option<Pending>,
}

/// An event that sets a rule off, until the run of the rule has ended: its fields,
/// and of an event of a source that speaks the protocol, what the source calls it
/// and the answer that it waits for.
#[derive(Clone, Default)]
struct Pending {
    /// Its name, which the rules read as `event_name`.
    name: String,
    fields: Record,
    /// The event among those that wait for an answer, by its number.
    of: Option<u64>,
    /// What the source calls the event: a call that its run makes says it.
    event: Option<Value>,
}

/// A run of a rule that goes on, with its host.
struct Going<'l> {
    id: u64,
    rule: usize,
    run: Run,
    script: Script<'l>,
    /// The event that set it off, as [`Pending`] has it.
    of: Option<u64>,
    event: Option<Value>,
}

/// A call of an action of the source that a run waits for.
struct Called {
    /// The run, and the number of what the run asked.
    run: u64,
    ask: u32,
    /// Where the line of the call ends among the bytes that the source was told.
    upto: u64,
}

/// An event of the source that takes an answer, until the answer is said.
struct Asked<'l> {
    number: u64,
    /// What the source calls it.
    id: Value,
    event: &'l Event,
    /// When the answer is said whatever came, where the pack says so.
    until: Option<Instant>,
    /// Whether each rule that the event is for has been looked at.
    looked: bool,
    /// The rules whose runs go on or wait their turn, by their places in the order
    /// of the files and of the lines.
    open: Vec<usize>,
    /// What the runs that have ended answered, each with the place of its rule.
    gave: Vec<(usize, Record)>,
}

impl Asked<'_> {
    /// Whether what the rules gave so far is the event's answer whatever the others
    /// give: an answer that decides by its name; or, where the first rule that
    /// answers has the event, an answer with every rule before it ended.
    fn is_decided(&self) -> bool {
        if self
            .gave
            .iter()
            .any(|(_, answer)| self.event.decides(answer))
        {
            return true;
        }
        let first = self.gave.iter().map(|(place, _)| *place).min();
        self.event.takes_the_first()
            && first.is_some_and(|first| self.open.iter().all(|open| *open > first))
    }
}

/// When an event of the clock comes next.
enum Clock {
    /// `clock.tick`: each time a duration has passed.
    Tick { every: Duration, next: Instant },
    /// `clock.at`: at a time of each day, by the clock of the wall in the zone of the
    /// system. `next` is in seconds from the start of 1970.
    At { hour: u32, minute: u32, next: i64 },
}

impl Clock {
    /// The name of its event.
    const fn event(&self) -> &'static str {
        match self {
            Self::Tick { .. } => "clock.tick",
            Self::At { .. } => "clock.at",
        }
    }
}

/// An event of the clock that rules name, with what it is asked for.
struct Watch {
    clock: Clock,
    rules: Vec<usize>,
}

/// An event of the source that rules name, with what they ask it for. For a source
/// that speaks the protocol these are the watches, with the numbers from 1 in their
/// order.
struct Sourced {
    name: String,
    asked: Option<Value>,
    /// The rules that name it, in the order of the files and of the lines.
    rules: Vec<usize>,
}

/// The source: the program that the host started, whose lines are events.
struct Source {
    program: Started,
    watches: Vec<Sourced>,
}

/// Where the host is on its way.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// It takes events.
    Serving,
    /// The output of the source has ended: no event is taken, and the runs that go
    /// on have their turns until each has ended or waits for a time.
    Draining,
    /// A signal asked the host to end, or what read its output has gone: every run
    /// is ended, with its deferred steps.
    Ending(i32),
}

/// The state of the host while it serves.
struct Serving<'l> {
    trace: bool,
    /// Whether every run is worked out, and nothing is done.
    dry: bool,
    /// What its runs assume, where they are worked out.
    assume: &'l [(String, Value)],
    host: &'l Host,
    files: &'l [Read],
    loaded: &'l [Loaded],
    /// For each file, the hashes of its text and of the texts that it uses.
    hashes: &'l [Value],
    signals: &'l Signals,
    limits: Limits,
    /// The folder that the host works in, as the system gave it when the loop began:
    /// each run of the loop has it from here.
    folder: PathBuf,
    /// What the host keeps, where it was given a folder for it.
    state: Option<Rc<RefCell<State>>>,
    rules: Vec<Ruled>,
    /// A host for each file, for the facts that the conditions of its rules read.
    desks: Vec<Script<'l>>,
    watches: Vec<Watch>,
    going: Vec<Going<'l>>,
    /// The rules of which a run has ended since the loop last looked: the next run
    /// of each may begin.
    freed: Vec<usize>,
    /// What runs that have ended left behind, on its way out.
    left: Vec<Left>,
    /// The programs that runs started with `stay`: each is awaited when it ends.
    staying: Vec<Started>,
    /// How many runs have begun.
    runs: u64,
    /// When the host last said each thing that it does not say again for a while.
    said: HashMap<String, Instant>,
    /// Whether a run found that what read the output of the host has gone.
    broken: bool,
    phase: Phase,
    /// Whether the source speaks the protocol.
    speaks: bool,
    /// Whether the output of the source has ended.
    over: bool,
    /// What the host says to such a source, for as long as the source can be told.
    says: Option<Says>,
    /// What the host has to say to the source, and holds back until what the runs
    /// set before it is in the folder: in the order in which it is said.
    held: String,
    /// Where each of those lines ends in the text that holds them.
    held_ends: Vec<usize>,
    /// The events of the source that wait for the answers of the rules.
    asked: Vec<Asked<'l>>,
    /// How many events have waited for an answer.
    asks: u64,
    /// The calls of actions of the source that runs wait for, by the number that
    /// the source was told.
    calls: HashMap<i64, Called>,
    /// How many calls the source was told.
    called: i64,
}

/// Why a host whose source was started serves nothing.
#[derive(Debug, PartialEq, Eq)]
enum Unserved {
    /// A signal asked the host to end before it served.
    Signal,
    /// The source is none that the host serves, or cannot be told the watches: why.
    Refused(String),
}

/// Whether a file that is not loaded has an error that it has not where the place
/// keeps: the file has a `keep`, and the host was given no folder to keep in.
fn mended_by_keeping(file: &Read, found: &[Finding], keeping: &Host) -> bool {
    let there = load(&file.known, &file.text, keeping, &mut Disk)
        .err()
        .unwrap_or_default();
    found
        .iter()
        .any(|finding| finding.is_error() && !there.contains(finding))
}

/// Tells a source that said `hello` its watches, in one line. A source that has
/// gone by now is told nothing: what it wrote before it went is taken as of any
/// other source.
fn tell_the_watches(says: &mut Says, watches: &[Sourced], limits: Limits) -> Result<(), Unserved> {
    let watches = watches
        .iter()
        .map(|watch| (watch.name.as_str(), watch.asked.as_ref()));
    match protocol::watches(watches, limits) {
        Ok(line) if says.say(&line) || !says.is_open() => Ok(()),
        Ok(_) => Err(Unserved::Refused(
            "the watches are more than a text of the place may be".to_owned(),
        )),
        Err(failure) => Err(Unserved::Refused(format!(
            "the watches cannot be written: {}",
            one_line(&failure.message)
        ))),
    }
}

fn not_started(message: &str) -> u8 {
    told::host(message);
    NOT_STARTED
}

/// A message on one line, whatever a program or a file put into it.
fn one_line(message: &str) -> String {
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

/// The time of the system, in microseconds from the start of 1970.
fn wall() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_micros()).unwrap_or(i64::MAX),
        Err(before) => {
            i64::try_from(before.duration().as_micros()).map_or(i64::MIN, |micros| -micros)
        }
    }
}

/// The hour and the minute that a text names, as `"08:30"`.
fn time_of_day(text: &str) -> Option<(u32, u32)> {
    let (hour, minute) = text.split_once(':')?;
    let digits = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(hour) || !digits(minute) {
        return None;
    }
    let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

/// `cotl serve FILE … [-- PROGRAM [ARGUMENT …]]`: reads the files, starts the source,
/// serves until the source's output ends or a signal asks it to end, and gives the
/// status that the tool ends with.
///
/// It has the signals of the process as [`run`](crate::run) has them: one host of
/// a process at a time, a signal that is ignored when it begins stays so, and each
/// signal does again what it did before when the host has ended.
pub fn serve(options: &Serve, files: &[String], source: &[String]) -> u8 {
    told::as_json(options.json);
    // The files, in the order of their names, each once.
    let mut read: Vec<Read> = Vec::new();
    for file in files {
        let text = match crate::read::text_of(file) {
            Ok(text) => text,
            Err(error) => return not_started(&format!("{file}: {error}")),
        };
        let known = Disk::known_as(Path::new(file));
        if !read.iter().any(|other| other.known == known) {
            read.push(Read {
                written: file.clone(),
                known,
                text,
            });
        }
    }
    let name_of = |read: &Read| {
        let name = Path::new(&read.written).file_name();
        name.map_or_else(String::new, |name| name.to_string_lossy().into_owned())
    };
    read.sort_by(|a, b| (name_of(a), &a.written).cmp(&(name_of(b), &b.written)));
    // Where the files are read: what the first line of each says, with what the
    // command line says (RFC 0017, "The language: a file that says its place").
    let mut both = crate::Told {
        place: options.place.clone().map(crate::Named::File),
        packs: options.pack.iter().cloned().collect(),
        lines: options.lines.clone(),
    };
    // The file whose line named the place by a file, the lines, and the pack.
    let (mut place_by, mut lines_by, mut pack_by) = (None, None, None);
    for file in &read {
        let Some(said) = cotl_core::said(&file.text) else {
            continue;
        };
        let wrong = match place_of_rules(Path::new(&file.written), &said, &both) {
            Ok(next) => {
                both = next;
                None
            }
            Err(finding) => Some(finding),
        };
        if let Some(finding) = wrong {
            told::finding(&file.written, &finding);
            return NOT_STARTED;
        }
        if let cotl_core::SaidPlace::File(part) = &said.place {
            place_by.get_or_insert((file.written.clone(), part.clone()));
        }
        if said.lines.is_some() {
            lines_by.get_or_insert(file.written.clone());
        }
        if let Some(part) = said.packs.first() {
            pack_by.get_or_insert((file.written.clone(), part.clone()));
        }
    }
    let place_named = match &both.place {
        Some(crate::Named::File(path)) => Some(path.clone()),
        _ => None,
    };
    let (lines_named, pack_named) = (both.lines.clone(), both.packs.first().cloned());
    // The place, with the pack of the source.
    let pack = match (&lines_named, &pack_named, source.is_empty()) {
        (Some(_), Some(_), _) => {
            return not_started(
                "--lines and --pack are two ways to take the one source: one of them is given",
            );
        }
        (Some(name), None, false) => match lines_pack(name) {
            Ok(pack) => Some(pack),
            Err(why) => return not_started(&format!("--lines {name}: {why}")),
        },
        (None, Some(path), false) => {
            let read = crate::read::text_of(path).map_err(|error| error.to_string());
            let pack = read.and_then(|text| Pack::from_json(&text).map_err(|why| why.to_string()));
            match (pack, &pack_by) {
                (Ok(pack), _) => Some(pack),
                // A pack that a file names is the file's to get right.
                (Err(why), Some((file, part))) => {
                    let message =
                        format!("the file `{}` cannot be taken as a pack: {why}", part.text);
                    told::finding(file, &part.error(cotl_core::Code::NotHere, message));
                    return NOT_STARTED;
                }
                (Err(why), None) => return not_started(&format!("{path}: {why}")),
            }
        }
        (None, None, true) => None,
        (Some(_), None, true) => {
            return not_started(&match &lines_by {
                Some(file) => {
                    format!("{file} names the lines of a program, and none stands after `--`")
                }
                None => "--lines names the events of a program, which stands after `--`".to_owned(),
            });
        }
        (None, Some(_), true) => {
            return not_started(&match &pack_by {
                Some((file, _)) => {
                    format!("{file} names the pack of a program, and none stands after `--`")
                }
                None => "--pack gives the pack of a program, which stands after `--`".to_owned(),
            });
        }
        (None, None, false) => {
            return not_started(
                "the program after `--` is a source: --lines NAME says what its lines are, or --pack FILE gives its pack",
            );
        }
    };
    let speaks = pack_named.is_some();
    let place = match &place_named {
        None => None,
        Some(path) => match crate::read::text_of(path) {
            Ok(text) => Some(text),
            Err(error) => match &place_by {
                Some((file, part)) => {
                    let message = format!(
                        "the file `{}` cannot be taken as a place: {error}",
                        part.text
                    );
                    told::finding(file, &part.error(cotl_core::Code::NotHere, message));
                    return NOT_STARTED;
                }
                None => return not_started(&format!("{path}: {error}")),
            },
        },
    };
    let host = match host_of_rules(place.as_deref(), pack.as_ref(), options.state.is_some()) {
        // A host that works its runs out holds each to the units and the calls of a
        // run that is worked out, where the place sets none.
        Ok(host) if options.dry => host.worked_out(),
        Ok(host) => host,
        Err(why) => match (&place_by, &pack_by) {
            // What a file names is the file's to get right.
            (Some((file, part)), _) | (None, Some((file, part))) => {
                let message = format!("the file `{}` cannot be taken: {why}", part.text);
                told::finding(file, &part.error(cotl_core::Code::NotHere, message));
                return NOT_STARTED;
            }
            (None, None) => {
                let of = place_named.as_deref().unwrap_or("the source");
                return not_started(&format!("{of}: {why}"));
            }
        },
    };
    // In a host that does its runs it would stand in the place of a fact.
    if !options.dry && !options.assume.is_empty() {
        return not_started("what a host assumes is of one that works its runs out");
    }
    if let Some(why) = crate::script::assumes_nothing(&host, &options.assume) {
        return not_started(&why);
    }

    let mut loaded: Vec<Loaded> = Vec::with_capacity(read.len());
    let mut hashes: Vec<Value> = Vec::with_capacity(read.len());
    let mut errors = false;
    // Whether a file has an error that it has not where the place keeps, and the
    // place as it is where it keeps: made for the first file that is not loaded.
    let mut unkept = false;
    let keeping = OnceCell::new();
    for file in &read {
        let own = files::sha256_of(file.text.as_bytes());
        let mut hashed = Hashed(vec![(file.known.clone(), own)]);
        match load(&file.known, &file.text, &host, &mut hashed) {
            Ok(of) => {
                // The examples of a file are computed before anything is done, and
                // one that does not hold is an error of the file.
                for finding in of.examples(&file.text, &host, &Ahead(0)) {
                    told::finding(&file.written, &finding);
                    errors = true;
                }
                note_the_tool(&of);
                loaded.push(of);
                hashes.push(hashed.written());
            }
            Err(found) => {
                for finding in found.iter().filter(|finding| finding.is_error()) {
                    told::finding(&file.written, finding);
                }
                if options.state.is_none() {
                    let keeping = keeping
                        .get_or_init(|| host_of_rules(place.as_deref(), pack.as_ref(), true).ok());
                    unkept |= keeping
                        .as_ref()
                        .is_some_and(|keeping| mended_by_keeping(file, &found, keeping));
                }
                errors = true;
            }
        }
    }
    if unkept {
        told::host("with --state FOLDER the place keeps, in that folder");
    }
    if errors {
        return NOT_STARTED;
    }
    // What the host keeps: the kept values of each file, and of each file that one
    // of them uses, by the names under which they are loaded.
    let state = match &options.state {
        None => None,
        Some(folder) => {
            let mut keeps: Vec<(&str, Vec<&str>)> = Vec::new();
            for file in &read {
                keeps.push((&file.known, Vec::new()));
            }
            for (file, name) in loaded.iter().flat_map(Loaded::keeps) {
                match keeps.iter_mut().find(|(of, _)| *of == file) {
                    Some((_, names)) if names.contains(&name) => {}
                    Some((_, names)) => names.push(name),
                    None => keeps.push((file, vec![name])),
                }
            }
            let most = host.place().limits().kept;
            // A host that works its runs out reads the folder, and neither makes
            // nor takes nor writes it.
            let opened = if options.dry {
                State::look(Path::new(folder), most)
            } else {
                State::open(Path::new(folder), most)
            };
            let opened = opened.and_then(|mut state| {
                for (file, names) in &keeps {
                    state.file(file, names)?;
                }
                Ok(state)
            });
            match opened {
                Ok(state) => Some(Rc::new(RefCell::new(state))),
                Err(why) => {
                    return not_started(&format!("--state {folder}: {why}"));
                }
            }
        }
    };

    // The rules, and the events that they name.
    let (rules, watches, sourced) = match watched(&read, &loaded) {
        Ok(watched) => watched,
        Err(status) => return status,
    };
    if source.is_empty() && watches.is_empty() {
        return not_started(
            "nothing sets a rule of these files off: no rule names an event of the clock, and no source is given",
        );
    }

    let signals = match Signals::take() {
        Ok(signals) => signals,
        Err(error) => {
            return not_started(&format!("the signals cannot be taken: {error}"));
        }
    };
    let limits = host.place().limits();
    // The source is started once the files are read: in a group of its own, with
    // its output taken as lines. A plain source has nothing to read. One that
    // speaks the protocol reads what the host says, from a pipe.
    let mut says = None;
    let source = if source.is_empty() {
        None
    } else {
        let input = if speaks {
            let made = io::pipe().and_then(|(reader, writer)| {
                says = Some(Says::new(writer, limits.text)?);
                Ok(Input::From(reader))
            });
            match made {
                Ok(input) => input,
                Err(error) => {
                    return not_started(&format!("a pipe to the source cannot be made: {error}"));
                }
            }
        } else {
            Input::None
        };
        let how = How {
            commands: vec![source.to_vec()],
            folder: working_folder(),
            env: Vec::new(),
            inherit_env: true,
            input,
            output: To::Take,
            errors: Errors::Show,
            files: StepFiles::default(),
            mask: None,
        };
        let started = Started::start(&how, Opened::default(), false, limits.text);
        // The host's own hold on the end that the source reads is let go: a source
        // that has gone is then one that a write finds gone.
        drop(how);
        match started {
            Ok(program) => Some(Source {
                program,
                watches: sourced,
            }),
            Err(failure) => {
                return not_started(&format!("the source: {}", one_line(&failure.message)));
            }
        }
    };
    let mut source = source;
    // A source that speaks the protocol says `hello` first, and is told the watches.
    let mut unserved: Option<Unserved> = None;
    if let (Some(source), Some(says), Some(pack)) = (&mut source, &mut says, &pack) {
        let greeted = match greeted(&mut source.program, &signals, pack, limits) {
            Greeted::Yes => tell_the_watches(says, &source.watches, limits),
            Greeted::No(why) => Err(Unserved::Refused(why)),
            Greeted::Signal => Err(Unserved::Signal),
        };
        unserved = greeted.err();
    }
    if let (Some(why), Some(source)) = (unserved, &mut source) {
        // Nothing was done, and the source is ended as a program is ended: its
        // input is closed, its group is sent TERM, and what is left of the group a
        // while after is sent KILL, or at once at one more signal.
        drop(says.take());
        source.program.end(&signals, false);
        return match why {
            Unserved::Signal => 0,
            Unserved::Refused(why) => not_started(&format!("the source: {why}")),
        };
    }
    let mut serving = Serving::of(&host, &read, &loaded, &hashes, &signals, rules, watches);
    serving.trace = options.trace;
    serving.dry = options.dry;
    serving.assume = &options.assume;
    serving.desks = read
        .iter()
        .zip(&loaded)
        .map(|(file, of)| {
            let script = serving.script(false, &file.written, &file.known, of);
            script
                .keeps(state.as_ref())
                .worked_out(options.dry, &options.assume)
        })
        .collect();
    serving.state = state;
    serving.speaks = speaks;
    serving.says = says;
    serving.take_up_what_waited();
    let status = serving.serve(source);
    // What the host was to end at its own end and could not.
    say_what_runs_on();
    status
}

/// Says a line for each program that the host was to end and could not, since the
/// system refused the signal (RFC 0018, "The run and its end"). The status of this
/// host is that of its own end, as it is where a run has failed.
fn say_what_runs_on() {
    for what in programs::taken_run_on() {
        told::host(&format!(
            "{what} runs on: the system does not let this host signal it"
        ));
    }
}

/// What a host that was fed lines said.
#[derive(Debug, Default)]
pub struct Fed {
    /// The lines that it said to the source, in their order: the watches first.
    pub said: Vec<String>,
    /// What it said on its standard error, as the lines of `--json`.
    pub told: Vec<String>,
}

/// Why [`fed`] fed its host no line.
#[derive(Debug)]
#[non_exhaustive]
pub enum FedError {
    /// The pack is no source of the place of such a host.
    Place(PlaceError),
    /// The rules are not read: their errors. The error says each as a host shows
    /// it, of the file `rules.cotl`.
    Rules(Vec<Finding>),
    /// The system gave the host no pipe, or no way to hear of a signal. The error
    /// says of itself what the system said.
    Io(io::Error),
}

impl fmt::Display for FedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Place(error) => error.fmt(f),
            Self::Rules(errors) => {
                for (at, finding) in errors.iter().enumerate() {
                    if at > 0 {
                        f.write_str("\n")?;
                    }
                    f.write_str(&shown(FED_FILE, finding))?;
                }
                Ok(())
            }
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl Error for FedError {
    /// What the error of the place or of the system has under it: that error
    /// itself is what this one says, and is not said twice.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Place(error) => error.source(),
            Self::Io(error) => error.source(),
            Self::Rules(_) => None,
        }
    }
}

impl From<PlaceError> for FedError {
    fn from(error: PlaceError) -> Self {
        Self::Place(error)
    }
}

impl From<io::Error> for FedError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// The place of a host that is fed: level 2, with nothing mounted but the pack of
/// its source, so that no run starts a program, writes a file or prints.
const FED: &str = r#"{"place": "fed", "level": 2, "packs": [], "units": 100000, "calls": 100}"#;

/// The name of the file of rules of a host that is fed, in what the host says.
const FED_FILE: &str = "rules.cotl";

/// No file is used by the rules of a host that is fed.
struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("a host that is fed lines reads no file, and `{path}` is one").into())
    }
}

/// A host of rules inside this process, for a test and for the fuzzer (RFC 0019,
/// "Verification"). It starts no program, takes no signal, waits for no time and
/// writes nothing: its one file of rules is a text, its source speaks the protocol
/// and gives the pack, and the place mounts that pack alone.
///
/// The host says the watches. Each line is then taken as a line of the source, and
/// the runs have their turns until none goes on: one that waits for a time, or for
/// what the source says of a call, stays where it is. After the last line the output
/// of the source ends, the host is asked to end as at a signal, and the runs that
/// still wait then are let go, as they are when their time is over.
///
/// What is given back is what the host said to the source and what it said on its
/// standard error.
///
/// # Errors
///
/// The pack is no source of the place, the rules have an error, or the system
/// gives the host no pipe.
pub fn fed(rules: &str, pack: &Pack, lines: &[&str]) -> Result<Fed, FedError> {
    let host = host_of_rules(Some(FED), Some(pack), false)?;
    let read = [Read {
        written: FED_FILE.to_owned(),
        known: "/rules.cotl".to_owned(),
        text: rules.to_owned(),
    }];
    let loaded = match load(&read[0].known, &read[0].text, &host, &mut NoFiles) {
        Ok(loaded) => [loaded],
        Err(found) => {
            let errors = found.into_iter().filter(Finding::is_error);
            return Err(FedError::Rules(errors.collect()));
        }
    };
    let hashes = [Value::None];
    let signals = Signals::quiet()?;
    let limits = host.place().limits();
    told::keep();
    let said = fed_lines(&host, &read, &loaded, &hashes, &signals, limits, lines);
    let told = told::kept();
    said.map(|said| Fed { said, told })
}

/// The host of [`fed`], once its file is read: what it said to the source.
fn fed_lines(
    host: &Host,
    read: &[Read],
    loaded: &[Loaded],
    hashes: &[Value],
    signals: &Signals,
    limits: Limits,
    lines: &[&str],
) -> Result<Vec<String>, FedError> {
    // The one error of the watches is an event of the clock that is asked wrongly,
    // and the place of this host mounts no clock: a source that names an event of
    // the clock is refused with the place, before a rule is read.
    let Ok((rules, watches, sourced)) = watched(read, loaded) else {
        unreachable!("a host that is fed has no event of the clock");
    };
    let made = io::pipe().and_then(|(reader, writer)| {
        sys::no_wait(reader.as_fd())?;
        Ok((reader, Says::new(writer, limits.text)?))
    });
    let (mut reader, mut says) = made?;
    let named = sourced
        .iter()
        .map(|watch| (watch.name.as_str(), watch.asked.as_ref()));
    if let Ok(line) = protocol::watches(named, limits) {
        says.say(&line);
    }
    let mut serving = Serving::of(host, read, loaded, hashes, signals, rules, watches);
    let of = &read[0];
    serving.desks = vec![serving.script(false, &of.written, &of.known, &loaded[0])];
    serving.speaks = true;
    serving.says = Some(says);
    // What the host said, as the bytes that its source would read.
    let mut heard: Vec<u8> = Vec::new();
    for line in lines {
        serving.said_by_the_source(&sourced, line, Instant::now());
        serving.come_to_rest(&mut reader, &mut heard);
    }
    serving.source_is_over();
    serving.come_to_rest(&mut reader, &mut heard);
    // The host is asked to end: the deferred steps of its runs are done as far as
    // they go without a wait, and what still waits then has no time left.
    let now = Instant::now();
    serving.end_runs(sys::TERM, false, now);
    serving.come_to_rest(&mut reader, &mut heard);
    for going in &mut serving.going {
        going.script.hurry(now);
    }
    serving.come_to_rest(&mut reader, &mut heard);
    let heard = String::from_utf8_lossy(&heard);
    Ok(heard.lines().map(str::to_owned).collect())
}

/// The rules of the files, the events of the clock that they name, and the events
/// of a source that they name.
type Watched = (Vec<Ruled>, Vec<Watch>, Vec<Sourced>);

/// Reads the heads of the rules: which events set each off, and what each event is
/// asked for. An event of the clock that is asked wrongly is told, and gives the
/// status of a host that did not start.
fn watched(read: &[Read], loaded: &[Loaded]) -> Result<Watched, u8> {
    let mut rules: Vec<Ruled> = Vec::new();
    for (file, of) in loaded.iter().enumerate() {
        for (number, head) in of.rules().into_iter().enumerate() {
            rules.push(Ruled {
                file,
                number,
                head,
                going: Vec::new(),
                waiting: VecDeque::new(),
                next: None,
            });
        }
    }
    let now = Instant::now();
    let mut watches: Vec<(String, Option<Value>, Watch)> = Vec::new();
    let mut sourced: Vec<Sourced> = Vec::new();
    // Whether two rules ask an event for the same.
    let same = |asked: &Option<Value>, other: &Option<Value>| match (asked, other) {
        (Some(a), Some(b)) => a.equals(b),
        (None, None) => true,
        _ => false,
    };
    for (at, rule) in rules.iter().enumerate() {
        for watched in &rule.head.events {
            let is_clock = matches!(watched.event.as_str(), "clock.tick" | "clock.at");
            if !is_clock {
                // The place mounts the events of the source beside those of the
                // clock: each with what it is asked for is a watch. A rule that
                // names one twice is set off by it once.
                let known = sourced.iter_mut().find(|watch| {
                    watch.name == watched.event && same(&watch.asked, &watched.asked)
                });
                match known {
                    Some(watch) if watch.rules.contains(&at) => {}
                    Some(watch) => watch.rules.push(at),
                    None => sourced.push(Sourced {
                        name: watched.event.clone(),
                        asked: watched.asked.clone(),
                        rules: vec![at],
                    }),
                }
                continue;
            }
            let known = watches
                .iter_mut()
                .find(|(event, asked, _)| *event == watched.event && same(asked, &watched.asked));
            if let Some((_, _, watch)) = known {
                if !watch.rules.contains(&at) {
                    watch.rules.push(at);
                }
                continue;
            }
            let wrong = |what: &str| -> Result<Watched, u8> {
                let file = &read[rule.file].written;
                let text = format!("{}: {what}", rule.head.said);
                let fields = vec![("message", Value::text(&text))];
                told::at("host", file, Some(i64::from(rule.head.line)), &text, fields);
                Err(NOT_STARTED)
            };
            let clock = match (watched.event.as_str(), &watched.asked) {
                ("clock.tick", Some(Value::Duration(every))) if every.0 > 0 => {
                    let every = Duration::from_micros(every.0 as u64);
                    Clock::Tick {
                        every,
                        next: now + every,
                    }
                }
                ("clock.tick", _) => {
                    return wrong(
                        "`clock.tick` is asked for a duration of more than nothing, as `clock.tick 5m`",
                    );
                }
                (_, Some(Value::Text(text))) => {
                    let Some((hour, minute)) = time_of_day(text.as_str()) else {
                        return wrong(
                            "`clock.at` is asked for a time of day, as `clock.at \"08:30\"`",
                        );
                    };
                    let Some(next) = sys::next_at(hour, minute, wall().div_euclid(1_000_000))
                    else {
                        return wrong("the system does not say when that time of day comes next");
                    };
                    Clock::At { hour, minute, next }
                }
                _ => {
                    return wrong("`clock.at` is asked for a time of day, as `clock.at \"08:30\"`");
                }
            };
            let watch = Watch {
                clock,
                rules: vec![at],
            };
            watches.push((watched.event.clone(), watched.asked.clone(), watch));
        }
    }
    let watches: Vec<Watch> = watches.into_iter().map(|(_, _, watch)| watch).collect();
    Ok((rules, watches, sourced))
}

/// How the `hello` of a source came.
enum Greeted {
    Yes,
    /// It did not come, or is not that of this host and of the pack: why.
    No(String),
    /// A signal asked the host to end while it waited.
    Signal,
}

/// Waits for the first line of a source that speaks the protocol: its `hello`, with
/// the number of the protocol and the name and the version of the pack that the
/// host was given.
fn greeted(program: &mut Started, signals: &Signals, pack: &Pack, limits: Limits) -> Greeted {
    let until = Instant::now() + HELLO;
    let line = loop {
        match program.line() {
            Some(Reply::Gave(Value::Text(line))) => break line,
            Some(Reply::Failed(failure)) => {
                return Greeted::No(format!(
                    "its first line is no `hello`: {}",
                    one_line(&failure.message)
                ));
            }
            Some(_) => return Greeted::No("its output ended before its `hello`".to_owned()),
            None => {}
        }
        if signals.came().iter().any(|taken| taken.ends) {
            return Greeted::Signal;
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Greeted::No(format!("no `hello` came within {} s", HELLO.as_secs()));
        }
        let mut waited = vec![signals.fd()];
        waited.extend(program.reads());
        let millis = left.as_micros().div_ceil(1000) as u64;
        let ready = sys::wait(&waited, Some(millis));
        drop(waited);
        if ready.get(1) == Some(&true) {
            program.read();
        }
    };
    let shown = |value: &Value| {
        let mut written = String::new();
        if !cotl_core::ops::write_most(value, &mut written, 80) {
            written.push('…');
        }
        written
    };
    match protocol::read(line.as_str(), limits) {
        Ok(Said::Hello {
            protocol,
            pack: named,
            version,
        }) => {
            if !protocol.equals(&Value::Int(PROTOCOL)) {
                return Greeted::No(format!(
                    "it speaks the protocol {}, and this host speaks {PROTOCOL}",
                    shown(&protocol)
                ));
            }
            if !named.equals(&Value::text(pack.name())) {
                return Greeted::No(format!(
                    "it gives the pack {}, and the file of the pack is of `{}`",
                    shown(&named),
                    pack.name()
                ));
            }
            if !version.equals(&Value::Int(pack.version())) {
                return Greeted::No(format!(
                    "it gives version {} of the pack `{}`, and the file of the pack is of version {}",
                    shown(&version),
                    pack.name(),
                    pack.version()
                ));
            }
            Greeted::Yes
        }
        Ok(_) => Greeted::No("its first line is no `hello`".to_owned()),
        Err(passed) => Greeted::No(format!("its first line is no `hello`: {}", passed.why)),
    }
}

impl<'l> Serving<'l> {
    /// The state of a host of these files before anything came. It traces nothing,
    /// keeps nothing, does its runs, and has no source that it speaks to, until its
    /// fields say otherwise; the hosts for the conditions of its files are still to
    /// be given.
    fn of(
        host: &'l Host,
        files: &'l [Read],
        loaded: &'l [Loaded],
        hashes: &'l [Value],
        signals: &'l Signals,
        rules: Vec<Ruled>,
        watches: Vec<Watch>,
    ) -> Self {
        Self {
            trace: false,
            dry: false,
            assume: &[],
            host,
            files,
            loaded,
            hashes,
            signals,
            limits: host.place().limits(),
            folder: working_folder(),
            state: None,
            rules,
            desks: Vec::new(),
            watches,
            going: Vec::new(),
            freed: Vec::new(),
            left: Vec::new(),
            staying: Vec::new(),
            runs: 0,
            said: HashMap::default(),
            broken: false,
            phase: Phase::Serving,
            speaks: false,
            over: false,
            says: None,
            held: String::new(),
            held_ends: Vec::new(),
            asked: Vec::new(),
            asks: 0,
            calls: HashMap::default(),
            called: 0,
        }
    }

    /// The host of a run of this loop, or of the level of a file.
    fn script(&self, trace: bool, file: &'l str, known: &'l str, loaded: &Loaded) -> Script<'l> {
        let (host, signals) = (self.host, self.signals);
        Script::hosted(trace, file, known, loaded, host, signals, &self.folder)
    }

    /// For a host that is fed: the runs have their turns until none goes on, and
    /// what the host says is read as its source would read it, into `heard`. Nothing
    /// is waited for.
    fn come_to_rest(&mut self, reader: &mut io::PipeReader, heard: &mut Vec<u8>) {
        // A run ends within the units and the calls of its place, and a host has
        // as many runs as it was fed lines: the turns are bounded all the same.
        for _ in 0..10_000 {
            let now = Instant::now();
            let mut went = self.give_turns(now);
            went |= self.answer_what_is_late(now);
            went |= self.begin_what_waits(now);
            let mut bytes = [0u8; 4096];
            while let Ok(read @ 1..) = reader.read(&mut bytes) {
                heard.extend(&bytes[..read]);
                went = true;
            }
            if let Some(says) = &mut self.says {
                says.write();
                went |= says.waiting().is_some();
            }
            if !went {
                break;
            }
        }
    }

    /// The loop of the host, to its end, and the status that the tool ends with.
    fn serve(&mut self, mut source: Option<Source>) -> u8 {
        let stdin = io::stdin();
        loop {
            let now = Instant::now();
            // Whether something came to pass in this turn of the loop: the next
            // turn then comes at once, and nothing is waited for.
            let mut went = false;

            // A signal asks the host to end; a second one ends it at once.
            for taken in self.signals.came() {
                if !taken.ends {
                    continue;
                }
                if matches!(self.phase, Phase::Ending(_)) {
                    return self.end_at_once(source, taken.signal);
                }
                self.end_runs(taken.signal, taken.by_a_process, now);
                went = true;
            }

            if self.listens() {
                went |= self.take_lines(&mut source, now);
            }
            if self.phase == Phase::Serving {
                went |= self.look_at_the_clock(now);
            }
            went |= self.give_turns(now);
            went |= self.answer_what_is_late(now);
            // A run found that what read the output of the host has gone: the host
            // ends as PIPE would end it.
            self.broken |= self.going.iter().any(|going| going.script.is_broken());
            if self.broken && !matches!(self.phase, Phase::Ending(_)) {
                self.end_runs(sys::PIPE, false, now);
                went = true;
            }
            went |= self.begin_what_waits(now);
            self.left.retain_mut(|left| !left.gone(false));
            // A program that a run was to end and that the system keeps from the
            // host runs on: the host says so, and awaits it with those that stay.
            say_what_runs_on();
            self.staying.retain_mut(|started| {
                started.look();
                let ended = started.has_ended();
                if ended {
                    started.let_go();
                }
                !ended
            });
            if self.phase == Phase::Draining {
                // The host does not stay for a run that waits for a time. One that
                // is written down stays so, and goes on when the host is started
                // again; another is ended as stopped, with its deferred steps.
                let mut at = 0;
                while at < self.going.len() {
                    let going = &mut self.going[at];
                    if !going.script.waits_for_a_time() {
                        at += 1;
                        continue;
                    }
                    went = true;
                    if going.script.is_written() {
                        self.stays(at, now);
                    } else {
                        going
                            .script
                            .stop(&mut going.run, None, sys::TERM, now + TIDY);
                        at += 1;
                    }
                }
            }
            let waits = self
                .rules
                .iter()
                .any(|rule| !rule.waiting.is_empty() || rule.next.is_some());
            let over = match self.phase {
                Phase::Serving => false,
                Phase::Draining => self.going.is_empty() && self.left.is_empty() && !waits,
                Phase::Ending(_) => self.going.is_empty() && self.left.is_empty(),
            };
            self.keep(now);
            if over {
                return self.end_source(source);
            }
            if went {
                continue;
            }

            // The wait: for what the runs wait for, the lines of the source, the
            // times of the clock, what is on its way out, and the signals.
            let mut due: Option<Instant> = None;
            let mut by = |at: Instant| due = Some(due.map_or(at, |due: Instant| due.min(at)));
            for going in &self.going {
                if let Some(at) = going.script.due(now) {
                    by(at);
                }
            }
            for left in &self.left {
                by(left.due(now));
            }
            for asked in &self.asked {
                if let Some(until) = asked.until {
                    by(until);
                }
            }
            if self.phase == Phase::Serving {
                for watch in &self.watches {
                    match watch.clock {
                        Clock::Tick { next, .. } => by(next),
                        Clock::At { next, .. } => {
                            let left = next.saturating_mul(1_000_000).saturating_sub(wall());
                            let left = Duration::from_micros(u64::try_from(left).unwrap_or(0));
                            by(now + left.min(WALL));
                        }
                    }
                }
            }
            let millis = due.map(|due| {
                let left = due.saturating_duration_since(now);
                // A part of a millisecond is waited as a whole one, so that the time
                // has passed when the wait ends.
                left.as_micros().div_ceil(1000) as u64
            });
            let mut waited: Vec<BorrowedFd<'_>> = vec![self.signals.fd()];
            let lines = match &source {
                Some(source) if self.listens() => source.program.reads(),
                _ => None,
            };
            let of_source = lines.is_some();
            waited.extend(lines);
            let mut readers: Vec<(usize, Reads)> = Vec::new();
            for (at, going) in self.going.iter().enumerate() {
                for from in going.script.reads() {
                    if let Some(file) = going.script.file_of(from, &stdin) {
                        waited.push(file);
                        readers.push((at, from));
                    }
                }
            }
            // What the host says to the source and the source has not read yet.
            let told = self.says.as_ref().and_then(Says::waiting);
            let is_told = told.is_some();
            // And what the steps of the runs write to the programs that they started.
            let scripts = self.going.iter().map(|going| &going.script);
            let to_programs = scripts.flat_map(|script| script.writes());
            let writes: Vec<BorrowedFd<'_>> = told.into_iter().chain(to_programs).collect();
            let ready = sys::wait_for(&waited, &writes, millis);
            let reads = waited.len();
            let can_be_told = is_told && ready[reads];
            drop(writes);
            drop(waited);
            if can_be_told && let Some(says) = &mut self.says {
                says.write();
                // A write that finds the source's input closed lets the pipe go.
                self.fail_what_was_not_told();
            }
            let ready = &ready[..reads];
            let first = 1 + usize::from(of_source);
            if of_source
                && ready[1]
                && let Some(source) = &mut source
            {
                source.program.read();
            }
            for ((at, from), _) in readers
                .into_iter()
                .zip(&ready[first..])
                .filter(|(_, ready)| **ready)
            {
                self.going[at].script.take(from, &stdin);
            }
        }
    }

    /// Whether the lines of the source are taken: while the host serves. Those of a
    /// source that speaks the protocol are taken while the host ends at a signal as
    /// well, since a deferred step may wait for what the source says of a call. An
    /// event that comes then is refused.
    fn listens(&self) -> bool {
        let ends = self.speaks && matches!(self.phase, Phase::Ending(_));
        !self.over && (self.phase == Phase::Serving || ends)
    }

    /// Takes the lines that the source wrote, a few at a time, each as an event.
    /// Whether something came.
    fn take_lines(&mut self, source: &mut Option<Source>, now: Instant) -> bool {
        let Some(source) = source else {
            return false;
        };
        let mut went = false;
        for _ in 0..LINES_A_PASS {
            let line = match source.program.line() {
                None => break,
                Some(Reply::Gave(Value::Text(line))) => line,
                // A line that is no text, or longer than a text may be here.
                Some(Reply::Failed(failure)) => {
                    self.no_event(&failure, now);
                    went = true;
                    continue;
                }
                // The output of the source has ended: no more events are taken.
                Some(_) => {
                    self.source_is_over();
                    return true;
                }
            };
            went = true;
            if self.speaks {
                self.said_by_the_source(&source.watches, line.as_str(), now);
                continue;
            }
            match self.fields_of(line.as_str()) {
                Ok(fields) => {
                    let mut rules: Vec<usize> = Vec::new();
                    for watch in &source.watches {
                        rules.extend(&watch.rules);
                    }
                    rules.sort_unstable();
                    rules.dedup();
                    let event = Pending {
                        // Every watch is of the one event that the lines are.
                        name: source
                            .watches
                            .first()
                            .map_or_else(String::new, |of| of.name.clone()),
                        fields,
                        ..Pending::default()
                    };
                    self.came(&rules, &event, now);
                }
                Err(failure) => self.no_event(&failure, now),
            }
        }
        went
    }

    /// The output of the source has ended: no event is taken any more. A source
    /// that speaks the protocol says nothing of a call any more either, so each call
    /// that a run waits for fails. Its input stays open: what the rules answer to
    /// its last events is said still, for as long as it reads.
    fn source_is_over(&mut self) {
        self.over = true;
        if self.phase == Phase::Serving {
            self.phase = Phase::Draining;
        }
        for (_, call) in self.calls.drain() {
            if let Some(going) = self.going.iter_mut().find(|going| going.id == call.run) {
                let failure = Failure::new(
                    FailureCode::Refused,
                    "the output of the source ended before it said what became of the call",
                );
                going
                    .script
                    .answer_outside(call.ask, Reply::Failed(failure));
            }
        }
    }

    /// The input of the source was closed, by the host or by the source: a call
    /// whose line the pipe had not taken as a whole never came to the source, and
    /// fails. One that the pipe took may have been read, and is waited for.
    fn fail_what_was_not_told(&mut self) {
        let Some(says) = &self.says else {
            return;
        };
        if says.is_open() || self.calls.is_empty() {
            return;
        }
        let taken = says.taken();
        let lost: Vec<i64> = self
            .calls
            .iter()
            .filter(|(_, call)| call.upto > taken)
            .map(|(number, _)| *number)
            .collect();
        for number in lost {
            let Some(call) = self.calls.remove(&number) else {
                continue;
            };
            if let Some(going) = self.going.iter_mut().find(|going| going.id == call.run) {
                let failure = Failure::new(
                    FailureCode::Refused,
                    "the source was not told the call: its input was closed before it took the line",
                );
                going
                    .script
                    .answer_outside(call.ask, Reply::Failed(failure));
            }
        }
    }

    /// A line of a source that speaks the protocol.
    fn said_by_the_source(&mut self, watches: &[Sourced], line: &str, now: Instant) {
        match protocol::read(line, self.limits) {
            Ok(Said::Event(event)) => self.event(watches, event, now),
            Ok(Said::Done { call, gives }) => self.call_is_over(call, Reply::Gave(gives), now),
            Ok(Said::Failed { call, failure }) => {
                self.call_is_over(call, Reply::Failed(failure), now);
            }
            Ok(Said::Hello { .. }) => {
                let line = "a line of the source is passed over: a `hello` is its first line alone";
                self.say_once("line hello".to_owned(), line, now);
            }
            Err(passed) => {
                let line = format!(
                    "a line of the source is passed over: {}",
                    one_line(&passed.why)
                );
                self.say_once(format!("line {}", passed.of), &line, now);
                // An event that is refused is answered with nothing, where it could
                // be read so far as what the source calls it: unless its name says
                // that it takes no answer.
                if let Some((id, name)) = passed.event {
                    let event = name.as_deref().and_then(|name| self.host.event_named(name));
                    if event.is_none_or(Event::takes_answers) {
                        self.answer(&id, None, now);
                    }
                }
            }
        }
    }

    /// An event that the source said. The rules of its watches are looked at, each
    /// rule once; and where the event takes an answer, the answer of the rules is
    /// said once it is known.
    fn event(&mut self, watches: &[Sourced], event: protocol::Event, now: Instant) {
        let named = self.host.event_named(&event.name);
        if self.phase != Phase::Serving {
            // The host ends, and takes no more events: one that takes an answer is
            // answered with nothing.
            if let Some(id) = &event.id
                && named.is_none_or(Event::takes_answers)
            {
                self.answer(id, None, now);
            }
            return;
        }
        let Some(of) = named.filter(|_| self.host.of_source(&event.name)) else {
            let line = format!(
                "an event of the source is refused: `{}` is no event of its pack",
                one_line(&event.name)
            );
            self.say_once("event name".to_owned(), &line, now);
            if let Some(id) = &event.id {
                self.answer(id, None, now);
            }
            return;
        };
        let mut rules: Vec<usize> = Vec::new();
        match &event.watches {
            None => {
                for watch in watches.iter().filter(|watch| watch.name == event.name) {
                    rules.extend(&watch.rules);
                }
            }
            Some(numbers) => {
                for number in numbers {
                    let at = usize::try_from(*number)
                        .ok()
                        .and_then(|at| at.checked_sub(1));
                    let watch = at.and_then(|at| watches.get(at));
                    match watch.filter(|watch| watch.name == event.name) {
                        Some(watch) => rules.extend(&watch.rules),
                        None => {
                            let line = format!(
                                "an event `{}` of the source names the watch {number}, which is no watch of that event",
                                event.name
                            );
                            self.say_once("event watch".to_owned(), &line, now);
                        }
                    }
                }
            }
        }
        rules.sort_unstable();
        rules.dedup();
        let number = match (of.takes_answers(), &event.id) {
            (false, _) => None,
            (true, None) => {
                let line = format!(
                    "an event `{}` of the source takes an answer, and has no `event` by which it could be answered",
                    event.name
                );
                self.say_once("event id".to_owned(), &line, now);
                None
            }
            (true, Some(id)) => {
                self.asks += 1;
                let within = of
                    .within()
                    .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
                self.asked.push(Asked {
                    number: self.asks,
                    id: id.clone(),
                    event: of,
                    until: within.and_then(|within| now.checked_add(within)),
                    looked: false,
                    open: Vec::new(),
                    gave: Vec::new(),
                });
                Some(self.asks)
            }
        };
        let pending = Pending {
            name: event.name,
            fields: event.fields,
            of: number,
            event: event.id,
        };
        self.came(&rules, &pending, now);
        if let Some(number) = number {
            if let Some(asked) = self.asked.iter_mut().find(|asked| asked.number == number) {
                asked.looked = true;
            }
            self.settle(number, now);
        }
    }

    /// A run of a rule goes on, or waits its turn, for an event that waits for an
    /// answer.
    fn opens(&mut self, of: Option<u64>, rule: usize) {
        let asked = self.asked.iter_mut().find(|asked| Some(asked.number) == of);
        if let Some(asked) = asked {
            asked.open.push(rule);
        }
    }

    /// Such a run has ended, or waits its turn no more: with the answer that it
    /// gave, where it gave one.
    fn closes(&mut self, of: Option<u64>, rule: usize, answer: Option<Record>, now: Instant) {
        let Some(asked) = self.asked.iter_mut().find(|asked| Some(asked.number) == of) else {
            // The answer was said before: what comes after it is dropped.
            return;
        };
        if let Some(at) = asked.open.iter().position(|open| *open == rule) {
            asked.open.remove(at);
        }
        if let Some(answer) = answer {
            asked.gave.push((rule, answer));
        }
        let number = asked.number;
        self.settle(number, now);
    }

    /// Says the answer of an event once it is known: when an answer decides it, when
    /// every run that the event set off has ended, and at the event's time whatever
    /// came.
    fn settle(&mut self, number: u64, now: Instant) {
        let Some(at) = self.asked.iter().position(|asked| asked.number == number) else {
            return;
        };
        let asked = &self.asked[at];
        let late = asked.until.is_some_and(|until| until <= now);
        // An answer that decides is known whatever the rules give that have not
        // been looked at yet: they stand after those that have. That no run goes
        // on says something only once each rule has been looked at.
        let known = late || asked.is_decided() || (asked.looked && asked.open.is_empty());
        if !known {
            return;
        }
        let asked = self.asked.remove(at);
        let places = asked.gave.iter().map(|(place, answer)| (*place, answer));
        let place = asked.event.joined(places);
        let answer = asked.gave.iter().find(|(of, _)| Some(*of) == place);
        self.answer(&asked.id, answer.map(|(_, answer)| answer), now);
    }

    /// Says the answers of the events whose time has passed. Whether one was said.
    fn answer_what_is_late(&mut self, now: Instant) -> bool {
        let late = |asked: &Asked<'_>| asked.until.is_some_and(|until| until <= now);
        let numbers: Vec<u64> = self
            .asked
            .iter()
            .filter(|asked| late(asked))
            .map(|asked| asked.number)
            .collect();
        for number in &numbers {
            self.settle(*number, now);
        }
        !numbers.is_empty()
    }

    /// Says to the source what the rules answered to an event. A host that works
    /// its runs out prints that line on its standard output, and says to the source
    /// that nothing was answered: so the source waits for nothing, and does what it
    /// does where no rule answers.
    fn answer(&mut self, id: &Value, answer: Option<&Record>, now: Instant) {
        if self.dry {
            if let Ok(line) = protocol::answer(id, answer, self.limits) {
                let mut out = io::stdout().lock();
                let printed = out
                    .write_all(format!("{line}\n").as_bytes())
                    .and_then(|()| out.flush());
                // What read the output has gone: the host ends as PIPE would end it.
                self.broken |= printed.is_err();
            }
            if let Ok(line) = protocol::answer(id, None, self.limits) {
                self.say(&line, now);
            }
            return;
        }
        let line = protocol::answer(id, answer, self.limits).or_else(|failure| {
            let line = format!(
                "an answer cannot be written, and nothing is answered: {}: {}",
                failure.code.as_str(),
                one_line(&failure.message)
            );
            self.say_once(format!("answer {}", failure.code.as_str()), &line, now);
            protocol::answer(id, None, self.limits)
        });
        if let Ok(line) = line {
            self.say(&line, now);
        }
    }

    /// Says a line to the source, once what the runs set before it is in the folder
    /// (RFC 0019, "State"): while something is owed there, the line is held, and
    /// those after it behind it, until the folder is written. Whether the line was
    /// taken, which a line that is held counts as.
    fn say(&mut self, line: &str, now: Instant) -> bool {
        if self.says.is_none() {
            return false;
        }
        let owed = self
            .state
            .as_ref()
            .is_some_and(|state| state.borrow().owes());
        if owed || !self.held_ends.is_empty() {
            self.held.push_str(line);
            self.held_ends.push(self.held.len());
            return true;
        }
        self.tell(line, now)
    }

    /// Says a line to the source now. Whether it was taken: a source that does not
    /// read what it is told, so that more waits than a text of the place may be, is
    /// told nothing more, and reads the end of its input.
    fn tell(&mut self, line: &str, now: Instant) -> bool {
        let Some(says) = &mut self.says else {
            return false;
        };
        if says.say(line) {
            return true;
        }
        if says.is_open() {
            says.close();
            let line = "the source does not read what the host says: its input is closed";
            self.say_once("source reads".to_owned(), line, now);
        }
        self.fail_what_was_not_told();
        false
    }

    /// The actions of the source that a run asked for in its last turn: the source
    /// is asked for each, as a call with a number, and the run waits for what the
    /// source says of it.
    fn ask_the_source(&mut self, at: usize, now: Instant) {
        for (id, action, args) in self.going[at].script.asked_outside() {
            if self.over {
                let failure = Failure::new(
                    FailureCode::Refused,
                    format!(
                        "the output of the source has ended: it can say nothing of a call of `{action}`"
                    ),
                );
                self.going[at]
                    .script
                    .answer_outside(id, Reply::Failed(failure));
                continue;
            }
            self.called += 1;
            let event = self.going[at].event.clone();
            let line = protocol::call(self.called, &action, &args, event.as_ref(), self.limits);
            // The run wrote the folder before it asked for the action. What was held
            // for the source is said first, and then the call, which the host must
            // know to be told or not.
            self.keep(now);
            let failure = match line {
                Ok(line) if self.tell(&line, now) => {
                    let call = Called {
                        run: self.going[at].id,
                        ask: id,
                        upto: self.says.as_ref().map_or(0, Says::said),
                    };
                    self.calls.insert(self.called, call);
                    continue;
                }
                Ok(_) => Failure::new(
                    FailureCode::Refused,
                    format!(
                        "the source can be told no call of `{action}`: it reads its input no more"
                    ),
                ),
                Err(failure) => failure,
            };
            self.going[at]
                .script
                .answer_outside(id, Reply::Failed(failure));
        }
    }

    /// The source said what became of a call. One that no run waits for is passed
    /// over. Of a call that the host made there is nothing to tell: its run was
    /// ended, or the source said it before. A call that the host never made is told.
    fn call_is_over(&mut self, call: i64, reply: Reply, now: Instant) {
        let waits = self.calls.remove(&call);
        let going = waits.and_then(|call| {
            let going = self.going.iter_mut().find(|going| going.id == call.run)?;
            Some((going, call.ask))
        });
        match going {
            Some((going, id)) => going.script.answer_outside(id, reply),
            None if (1..=self.called).contains(&call) => {}
            None => {
                let line = "a line of the source is passed over: it says what became of a call that the host did not make";
                self.say_once("line call".to_owned(), line, now);
            }
        }
    }

    /// The fields of the event that a line of a plain source is: those of the
    /// object where the line is one of JSON, and the field `line` otherwise.
    fn fields_of(&self, line: &str) -> Result<Record, Box<Failure>> {
        if line.trim_start().starts_with('{') {
            let json = function_named("json.parse").expect("a function of the language");
            let mut work = Work::new(None, self.limits);
            match json.call(&[Value::text(line)], None, &Ahead(0), &mut work) {
                Ok(Value::Record(fields)) => return Ok(fields),
                // An object that is more than a value of the place may be.
                Err(failure) if failure.code == FailureCode::Limit => return Err(failure),
                _ => {}
            }
        }
        let mut fields = Record::default();
        fields.set("line".into(), Value::text(line));
        Ok(fields)
    }

    /// Says that a line of the source is no event, and why: once in a while.
    fn no_event(&mut self, failure: &Failure, now: Instant) {
        let line = format!(
            "a line of the source is no event: {}: {}",
            failure.code.as_str(),
            one_line(&failure.message)
        );
        self.say_once(format!("no event {}", failure.code.as_str()), &line, now);
    }

    /// Says something of the host on the standard error, unless the same thing was
    /// said within the last while.
    fn say_once(&mut self, what: String, line: &str, now: Instant) {
        if self.is_new(what, now) {
            told::host(line);
        }
    }

    /// Whether a thing was not said within the last while: it counts as said from
    /// here.
    fn is_new(&mut self, what: String, now: Instant) -> bool {
        // What is kept is bounded, whatever codes a file makes up.
        if self.said.len() >= 1024 {
            self.said.retain(|_, at| now.duration_since(*at) < QUIET);
            if self.said.len() >= 1024 {
                self.said.clear();
            }
        }
        match self.said.get(&what) {
            Some(at) if now.duration_since(*at) < QUIET => false,
            _ => {
                self.said.insert(what, now);
                true
            }
        }
    }

    /// Says that a run failed, or the condition of a rule: once for each line of
    /// the standard error, with what the source calls the event where it does.
    fn say_failed(file: &str, line: u32, event: Option<&Value>, failure: &Failure) {
        let message = one_line(&failure.message);
        let code = failure.code.as_str();
        let mut fields = Vec::new();
        fields.extend(event.map(|event| ("event", event.clone())));
        fields.push(("ended", Value::text("failed")));
        fields.push(("code", Value::text(code)));
        fields.push(("message", Value::text(&message)));
        let errors = kept_errors(failure).and_then(told::errors);
        fields.extend(errors.map(|errors| ("errors", errors)));
        let text = format!("failed: {code}: {message}");
        told::at("run", file, Some(i64::from(line)), &text, fields);
    }

    /// Sets off the events of the clock whose time has come. One whose time passed
    /// more than once while the host did a turn is not made up for. Whether one
    /// came.
    fn look_at_the_clock(&mut self, now: Instant) -> bool {
        let mut went = false;
        for at in 0..self.watches.len() {
            let came = match &mut self.watches[at].clock {
                Clock::Tick { every, next } => {
                    let came = *next <= now;
                    if came {
                        let late = now.duration_since(*next);
                        let passed = late.as_nanos() / every.as_nanos().max(1) + 1;
                        let passed = u32::try_from(passed).unwrap_or(u32::MAX);
                        *next = next
                            .checked_add(every.saturating_mul(passed))
                            .unwrap_or(now + *every);
                    }
                    came
                }
                Clock::At { hour, minute, next } => {
                    let seconds = wall().div_euclid(1_000_000);
                    let came = *next <= seconds;
                    if came {
                        // Where the system says no next time, the same time of
                        // the next day stands for it.
                        *next = sys::next_at(*hour, *minute, seconds).unwrap_or(*next + 86_400);
                    }
                    came
                }
            };
            if came {
                let mut fields = Record::default();
                if let Some(time) = Time::at(wall()) {
                    fields.set("time".into(), Value::Time(time));
                }
                let rules = self.watches[at].rules.clone();
                let event = Pending {
                    name: self.watches[at].clock.event().to_owned(),
                    fields,
                    ..Pending::default()
                };
                self.came(&rules, &event, now);
                went = true;
            }
        }
        went
    }

    /// An event came for these rules: each is looked at, in the order of the files
    /// and of the lines, and is set off where its `when` holds, by its `mode`.
    fn came(&mut self, rules: &[usize], event: &Pending, now: Instant) {
        let fields = &event.fields;
        for &at in rules {
            let (file, number) = (self.rules[at].file, self.rules[at].number);
            let desk = &mut self.desks[file];
            let holds =
                self.loaded[file].holds(number, Some(&event.name), fields, desk, &Shows::System);
            match holds {
                Some(Ok(true)) => {}
                Some(Ok(false)) | None => continue,
                // A condition that fails does not hold, and the host says so.
                Some(Err(failure)) => {
                    if self.is_new(format!("{at} {}", failure.code.as_str()), now) {
                        let of = &self.files[file].written;
                        let line = self.rules[at].head.line;
                        Self::say_failed(of, line, event.event.as_ref(), &failure);
                    }
                    continue;
                }
            }
            let rule = &mut self.rules[at];
            let busy = rule.going.len();
            match rule.head.mode {
                Mode::Single if busy == 0 => self.begin(at, event.clone(), now),
                Mode::Single => {}
                Mode::Restart if busy == 0 => self.begin(at, event.clone(), now),
                // The run that goes on is ended, and the new one begins once its
                // deferred steps are done. Of several events that come until then,
                // the last has the run, and the others have answered nothing.
                Mode::Restart => {
                    let before = rule.next.replace(event.clone());
                    let ids = rule.going.clone();
                    self.opens(event.of, at);
                    if let Some(before) = before {
                        self.closes(before.of, at, None, now);
                    }
                    for going in &mut self.going {
                        if ids.contains(&going.id) {
                            let far = now + Duration::from_secs(3_153_600_000);
                            going
                                .script
                                .stop(&mut going.run, Some(sys::TERM), sys::TERM, far);
                        }
                    }
                }
                Mode::Queue(_) if busy == 0 && rule.waiting.is_empty() => {
                    self.begin(at, event.clone(), now);
                }
                Mode::Queue(most) => {
                    if rule.waiting.len() < most as usize {
                        rule.waiting.push_back(event.clone());
                        self.opens(event.of, at);
                    }
                }
                Mode::Parallel(most) => {
                    if busy < most as usize {
                        self.begin(at, event.clone(), now);
                    }
                }
            }
        }
    }

    /// A run of a rule begins, and goes on up to its first wait. Where its event
    /// waits for an answer, the run is one of those that the answer waits for: an
    /// event that waited its turn is one of them already.
    fn begin(&mut self, at: usize, event: Pending, now: Instant) {
        let (file, number) = (self.rules[at].file, self.rules[at].number);
        let waited = self
            .asked
            .iter()
            .any(|asked| Some(asked.number) == event.of && asked.open.contains(&at));
        let Some(mut run) = self.loaded[file].set_off(number, Some(&event.name), event.fields)
        else {
            if waited {
                self.closes(event.of, at, None, now);
            }
            return;
        };
        if !waited {
            self.opens(event.of, at);
        }
        let of = &self.files[file];
        if self.trace {
            let head = &self.rules[at].head;
            let fields = vec![("rule", Value::text(&head.said))];
            let line = Some(i64::from(head.line));
            told::at("rule", &of.written, line, &head.said, fields);
        }
        let script = self.script(self.trace, &of.written, &of.known, &self.loaded[file]);
        self.runs += 1;
        let id = self.runs;
        let script = script.keeps(self.state.as_ref()).numbered(id);
        let mut script = script.worked_out(self.dry, self.assume);
        let mut came = script.begin(&mut run);
        // A run that would have waited, and is not written down since it would pass
        // what the place keeps, has failed there: it has its next turn at once, so
        // that the next event finds the rule as that turn leaves it.
        while matches!(came, Came::Waits) && script.write_down(&run, &self.hashes[file], wall()) {
            match script.turn(&mut run, now) {
                Some(next) => came = next,
                None => break,
            }
        }
        self.rules[at].going.push(id);
        self.going.push(Going {
            id,
            rule: at,
            run,
            script,
            of: event.of,
            event: event.event,
        });
        let last = self.going.len() - 1;
        match came {
            Came::Ended(ended) => self.ended(last, ended, now),
            Came::Waits => self.ask_the_source(last, now),
        }
    }

    /// Writes what the turns set of the kept values, and the runs where their turns
    /// left them at a wait, and then says to the source what was held back for it
    /// (RFC 0019, "State"). The folder is written once for all the turns since the
    /// last time: a run writes it itself before it uses an action, and the host
    /// before it says an answer and before it waits. Where the folder cannot be
    /// written, the host has said so, and what was held is said all the same.
    fn keep(&mut self, now: Instant) {
        if let Some(state) = &self.state {
            state.borrow_mut().written();
        }
        if self.held_ends.is_empty() {
            return;
        }
        let mut held = std::mem::take(&mut self.held);
        let mut ends = std::mem::take(&mut self.held_ends);
        let mut from = 0;
        for &end in &ends {
            self.tell(&held[from..end], now);
            from = end;
        }
        // The two keep their room for the lines of the next pass, which are about as
        // many: nothing was held meanwhile, since the folder owes nothing.
        if self.held_ends.is_empty() {
            held.clear();
            ends.clear();
            self.held = held;
            self.held_ends = ends;
        }
    }

    /// Takes up the runs that waited when the host before this one ended (RFC 0017,
    /// "The language: rules"). Each is made again against its file as it is loaded
    /// now, and waits on: the time that passed while no host ran counts as passed.
    /// A run whose files are no longer the same, or that this host cannot make
    /// again, is let go, with its deferred steps not done, and the host says so.
    fn take_up_what_waited(&mut self) {
        // A host that works its runs out leaves the runs that wait to the host
        // whose runs they are.
        if self.dry {
            return;
        }
        let Some(state) = self.state.clone() else {
            return;
        };
        for file in 0..self.files.len() {
            let waited = state.borrow_mut().waited(&self.files[file].known);
            for whole in waited {
                if let Err((line, why)) = self.take_up(file, &whole) {
                    let of = &self.files[file].written;
                    let why = one_line(&why);
                    let text = format!("a run that waited is let go: {why}");
                    let fields = vec![
                        ("ended", Value::text("let go")),
                        ("message", Value::text(&why)),
                    ];
                    told::at("run", of, line, &text, fields);
                }
            }
        }
        self.keep(Instant::now());
    }

    /// Makes one run again from what was written of it, as one of the runs that go
    /// on. What is wrong is told with the line of the rule, where that was read.
    fn take_up(&mut self, file: usize, whole: &Value) -> Result<(), (Option<i64>, String)> {
        let not_ours = || {
            (
                None,
                "it is not written as this host writes a run".to_owned(),
            )
        };
        let Value::Record(record) = whole else {
            return Err(not_ours());
        };
        let (Some(Value::Int(at)), Some(files), Some(Value::Record(written))) = (
            record.get_str("at"),
            record.get_str("files"),
            record.get_str("run"),
        ) else {
            return Err(not_ours());
        };
        let line = match written.get_str("line") {
            Some(Value::Int(line)) => Some(*line),
            _ => None,
        };
        if !files.equals(&self.hashes[file]) {
            return Err((line, no_longer(files, &self.hashes[file])));
        }
        let mut run = self.loaded[file]
            .resume(written)
            .map_err(|why| (line, why.to_string()))?;
        let rule = run.rule().and_then(|number| {
            let same = |rule: &Ruled| rule.file == file && rule.number == number;
            self.rules.iter().position(same)
        });
        let Some(rule) = rule else {
            return Err((line, "it is the run of no rule".to_owned()));
        };
        self.runs += 1;
        let id = self.runs;
        let of = &self.files[file];
        let script = self.script(self.trace, &of.written, &of.known, &self.loaded[file]);
        let mut script = script.keeps(self.state.as_ref()).numbered(id);
        let left = Duration::from_micros(u64::try_from(at.saturating_sub(wall())).unwrap_or(0));
        if !script.take_up(&mut run, left) {
            return Err((line, "it waits for nothing that a host answers".to_owned()));
        }
        if !script.written_again(whole.clone()) {
            let why = "the place keeps less for a file by now than the run is";
            return Err((line, why.to_owned()));
        }
        if self.trace {
            let head = &self.rules[rule].head;
            let fields = vec![
                ("rule", Value::text(&head.said)),
                ("goes_on", Value::bool(true)),
            ];
            let line = Some(i64::from(head.line));
            let text = "a run that waited goes on";
            told::at("rule", &of.written, line, text, fields);
        }
        self.rules[rule].going.push(id);
        self.going.push(Going {
            id,
            rule,
            run,
            script,
            of: None,
            event: None,
        });
        Ok(())
    }

    /// The host ends, and a run that is written down where it waits stays so: it is
    /// let go where it stands, with none of its deferred steps done, and goes on
    /// when the host is started again. The event that set it off has no answer of
    /// it, and what waited its turn behind it has answered nothing: a host that is
    /// started again takes up runs, and no events.
    fn stays(&mut self, at: usize, now: Instant) {
        let mut going = self.going.remove(at);
        self.calls.retain(|_, call| call.run != going.id);
        let rule = &mut self.rules[going.rule];
        rule.going.retain(|id| *id != going.id);
        let behind: Vec<Pending> = rule.waiting.drain(..).chain(rule.next.take()).collect();
        self.broken |= going.script.is_broken();
        let mut left = going.script.leave();
        self.staying.append(&mut left.staying);
        if !left.gone(false) {
            self.left.push(left);
        }
        for event in behind {
            self.closes(event.of, going.rule, None, now);
        }
        self.closes(going.of, going.rule, None, now);
    }

    /// Gives each run a turn, in the order in which they began. Whether one went on.
    fn give_turns(&mut self, now: Instant) -> bool {
        let mut went = false;
        let mut at = 0;
        while at < self.going.len() {
            let going = &mut self.going[at];
            // The deferred steps of a run that the host ends have had their time:
            // the run is let go where it stands.
            if going.script.is_overdue(now) {
                self.ended(at, Ended::Signal(sys::TERM), now);
                went = true;
                continue;
            }
            let mut came = going.script.turn(&mut going.run, now);
            let files = &self.hashes[self.rules[going.rule].file];
            // As where a run begins: a wait that failed at the limit of the place is
            // over, and the run has its next turn at once.
            while matches!(came, Some(Came::Waits))
                && going.script.write_down(&going.run, files, wall())
            {
                match going.script.turn(&mut going.run, now) {
                    Some(next) => came = Some(next),
                    None => break,
                }
            }
            match came {
                None => at += 1,
                Some(Came::Waits) => {
                    went = true;
                    self.ask_the_source(at, now);
                    at += 1;
                }
                Some(Came::Ended(ended)) => {
                    went = true;
                    self.ended(at, ended, now);
                }
            }
        }
        went
    }

    /// A run has ended: a failure is told, what the run started and made for a while
    /// is on its way out, and the next run of its rule may begin. What it gave is its
    /// answer to the event that set it off, where that event waits for one; and what
    /// the source says of a call of it from here on is passed over.
    fn ended(&mut self, at: usize, ended: Ended, now: Instant) {
        let mut going = self.going.remove(at);
        self.calls.retain(|_, call| call.run != going.id);
        let answer = match &ended {
            Ended::Done(Value::Record(answer))
                if matches!(answer.get_str("answer"), Some(Value::Text(_))) =>
            {
                Some(answer.clone())
            }
            _ => None,
        };
        let rule = &mut self.rules[going.rule];
        rule.going.retain(|id| *id != going.id);
        if let Ended::Failed(failure) = &ended {
            let of = &self.files[rule.file];
            // The step that failed, or the rule where no step did.
            let (file, line) = match &failure.at {
                Some(at) if *at.file == *of.known => (of.written.as_str(), at.line),
                Some(at) => (&*at.file, at.line),
                None => (of.written.as_str(), rule.head.line),
            };
            Self::say_failed(file, line, going.event.as_ref(), failure);
        }
        self.broken |= going.script.is_broken();
        let mut left = going.script.leave();
        self.staying.append(&mut left.staying);
        if !left.gone(false) {
            self.left.push(left);
        }
        self.freed.push(going.rule);
        self.closes(going.of, going.rule, answer, now);
    }

    /// The runs that waited for the end of another begin: the next of a `queue`, and
    /// the run of a `restart`. A host that a signal ends begins none. Whether one
    /// began.
    fn begin_what_waits(&mut self, now: Instant) -> bool {
        let mut went = false;
        while let Some(at) = self.freed.pop() {
            let rule = &mut self.rules[at];
            if matches!(self.phase, Phase::Ending(_)) || !rule.going.is_empty() {
                continue;
            }
            let event = rule.next.take().or_else(|| rule.waiting.pop_front());
            if let Some(event) = event {
                self.begin(at, event, now);
                went = true;
            }
        }
        went
    }

    /// The host is asked to end: it takes no more events, no run waits its turn any
    /// more, and each run that goes on is ended, with its deferred steps. The
    /// programs that the steps wait for have the signal: from the system, or sent
    /// on here where a process sent it to the host alone.
    fn end_runs(&mut self, signal: i32, by_a_process: bool, now: Instant) {
        self.phase = Phase::Ending(signal);
        // What waited its turn has answered nothing.
        let mut waited: Vec<(Option<u64>, usize)> = Vec::new();
        for (at, rule) in self.rules.iter_mut().enumerate() {
            let events = rule.waiting.drain(..).chain(rule.next.take());
            waited.extend(events.map(|event| (event.of, at)));
        }
        for (of, at) in waited {
            self.closes(of, at, None, now);
        }
        let sent = by_a_process.then_some(signal);
        let mut at = 0;
        while at < self.going.len() {
            // A run that is written down where it waits is not ended: it stays so.
            if self.going[at].script.is_written() {
                self.stays(at, now);
                continue;
            }
            let going = &mut self.going[at];
            // A run that the host was ending already, for its `restart`, has the
            // time of the others from here.
            going.script.stop(&mut going.run, sent, signal, now + TIDY);
            going.script.hurry(now + TIDY);
            at += 1;
        }
    }

    /// A second signal: nothing more is done. What runs is ended at once, and the
    /// status is 128 and the number of the signal.
    fn end_at_once(&mut self, source: Option<Source>, signal: i32) -> u8 {
        for mut going in std::mem::take(&mut self.going) {
            let mut left = going.script.leave();
            left.gone(true);
        }
        for left in &mut self.left {
            left.gone(true);
        }
        if let Some(mut source) = source
            && !source.program.leave()
        {
            source.program.has_left(true);
        }
        128u8.saturating_add(signal as u8)
    }

    /// The runs have ended: the source is ended, and the host gives its status.
    ///
    /// A source whose output ended has a while to end by itself, and its status is
    /// then the host's. A plain source that the host ends at a signal has nothing to
    /// read that could tell it so, and is sent TERM at once. One that speaks the
    /// protocol reads the end of its input, and has the same while to end by that.
    /// What is left of its group a while after TERM is sent KILL. One more signal
    /// ends it at once.
    fn end_source(&mut self, source: Option<Source>) -> u8 {
        // What the source has not read yet of what it was told is written while it
        // reads, and then its input is closed: when TERM is sent at the latest.
        let mut says = self.says.take();
        // Whether the host was asked to end, and its status then: 0, and that of
        // PIPE where what read its output has gone, as `cotl run` has it.
        let mut asked = matches!(self.phase, Phase::Ending(_));
        let at_a_signal = match self.phase {
            Phase::Ending(sys::PIPE) => 128u8.saturating_add(sys::PIPE as u8),
            _ => 0,
        };
        let Some(mut source) = source else {
            return at_a_signal;
        };
        let program = &mut source.program;
        // What the source writes from here on is read and let go: a source that
        // writes on its way out is not held by a pipe that nothing reads.
        program.drop_written();
        // The status of the host, once it is known.
        let mut status = asked.then_some(at_a_signal);
        let at_once = asked && !self.speaks;
        let mut term_at = Instant::now() + if at_once { Duration::ZERO } else { GRACE };
        // When TERM was sent to what was left of the group.
        let mut sent: Option<Instant> = None;
        loop {
            let now = Instant::now();
            program.look();
            if let Some(told) = &mut says {
                told.write();
                if told.waiting().is_none() || now >= term_at || program.has_ended() {
                    says = None;
                }
            }
            if sent.is_none() && (now >= term_at || program.has_ended()) {
                // A source that ended by itself gives its status. One that the host
                // ends, after its output had ended, has done nothing wrong.
                let failed =
                    program.has_ended() && matches!(program.outcome(&[0]), Reply::Failed(_));
                status.get_or_insert(if failed { SOURCE_FAILED } else { 0 });
                sent = Some(now);
                if program.leave() {
                    return status.unwrap_or(at_a_signal);
                }
            }
            if let Some(since) = sent
                && program.has_left(now >= since + GRACE)
            {
                return status.unwrap_or(at_a_signal);
            }
            let due = sent.map_or(term_at, |since| since + GRACE);
            let left = due.saturating_duration_since(now).min(Started::LOOK);
            let millis = left.as_micros().div_ceil(1000) as u64;
            let told = says.as_ref().and_then(Says::waiting);
            let writes: Vec<BorrowedFd<'_>> = told.into_iter().collect();
            let mut waited = vec![self.signals.fd()];
            waited.extend(program.reads());
            let ready = sys::wait_for(&waited, &writes, Some(millis));
            let wrote = waited.len() == 2 && ready.get(1) == Some(&true);
            drop(writes);
            drop(waited);
            if wrote {
                program.read();
            }
            let Some(taken) = self.signals.came().into_iter().find(|taken| taken.ends) else {
                continue;
            };
            if asked {
                // One more signal: what is left is ended at once.
                if sent.is_some() || !program.leave() {
                    program.has_left(true);
                }
                return 128u8.saturating_add(taken.signal as u8);
            }
            // A signal while the source had its time to end by itself: it is ended
            // now, and the host was asked to end.
            asked = true;
            status.get_or_insert(0);
            term_at = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_of_day_is_two_digits_a_colon_and_two_digits() {
        assert_eq!(time_of_day("08:30"), Some((8, 30)));
        assert_eq!(time_of_day("00:00"), Some((0, 0)));
        assert_eq!(time_of_day("23:59"), Some((23, 59)));
        for text in [
            "8:30", "08:3", "24:00", "12:60", "0830", "08:30:00", "+8:30", " 8:30", "ab:cd", "",
        ] {
            assert_eq!(time_of_day(text), None, "{text}");
        }
    }

    #[test]
    fn the_widest_place_is_the_place_with_level_3_and_no_limit_of_work() {
        // What a place of a file may have at most differs from the place `serve` in
        // these alone, so that the two cannot part unseen.
        let narrow = SERVE
            .replace("\"level\": 2", "\"level\": 3")
            .replace("  \"units\": 10000000,\n", "")
            .replace("  \"calls\": 10000,\n", "");
        assert_ne!(narrow, SERVE);
        assert_eq!(
            Place::from_json(&narrow).expect("the place"),
            Place::from_json(WIDEST).expect("the widest place")
        );
    }

    /// A source whose event takes an answer, with an action and an event that takes
    /// none.
    const ASKS: &str = r#"{
      "pack": "asks", "version": 1,
      "actions": [
        {"name": "note.add", "main": "text",
         "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
      ],
      "events": [
        {"name": "job", "fields": {"type": "object"},
         "answers": [
           {"name": "done", "main": "count",
            "params": {"type": "object", "properties": {"count": {"type": "integer"}}, "required": ["count"]}}
         ],
         "combine": "first"},
        {"name": "beat", "fields": {"type": "object"}}
      ]
    }"#;

    const COUNTS: &str = "keep count = 0\n\n\
        on job when event.counted {\n  set count += 1\n  return done(count)\n}\n\n\
        on job when not event.counted => done(0)\n\n\
        on beat {\n  set count += 10\n  note.add \"beat\"\n}\n";

    #[test]
    fn what_the_rules_answered_is_said_once_the_folder_is_written_and_it_is_written_once() {
        let folder = std::env::temp_dir().join(format!("cotl-rules-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let pack = Pack::from_json(ASKS).expect("the pack");
        let host = host_of_rules(Some(FED), Some(&pack), true).expect("the host");
        let read = [Read {
            written: "rules.cotl".to_owned(),
            known: "/rules.cotl".to_owned(),
            text: COUNTS.to_owned(),
        }];
        let loaded = [load(&read[0].known, &read[0].text, &host, &mut NoFiles).expect("read")];
        let hashes = [Value::None];
        let signals = Signals::quiet().expect("signals");
        let (rules, watches, sourced) = watched(&read, &loaded).expect("watched");
        let (mut reader, writer) = io::pipe().expect("a pipe");
        sys::no_wait(reader.as_fd()).expect("no wait");
        let mut state = State::open(&folder, host.place().limits().kept).expect("the folder");
        state.file("/rules.cotl", &["count"]).expect("the file");
        let state = Rc::new(RefCell::new(state));
        let mut serving = Serving::of(&host, &read, &loaded, &hashes, &signals, rules, watches);
        serving.desks = vec![serving.script(false, "rules.cotl", "/rules.cotl", &loaded[0])];
        serving.speaks = true;
        serving.says = Some(Says::new(writer, host.place().limits().text).expect("says"));
        serving.state = Some(Rc::clone(&state));
        // What the source has been told so far, as the lines that it would read.
        let mut heard = |serving: &mut Serving<'_>| {
            if let Some(says) = &mut serving.says {
                says.write();
            }
            let (mut all, mut bytes) = (Vec::new(), [0u8; 4096]);
            while let Ok(read @ 1..) = reader.read(&mut bytes) {
                all.extend(&bytes[..read]);
            }
            let all = String::from_utf8(all).expect("text");
            all.lines().map(str::to_owned).collect::<Vec<String>>()
        };
        let job = |id: u32, counted: bool| {
            format!(
                r#"{{"kind": "event", "event": {id}, "name": "job", "fields": {{"counted": {counted}}}}}"#
            )
        };
        let now = Instant::now();

        // An answer behind which nothing was set is said at once.
        serving.said_by_the_source(&sourced, &job(1, false), now);
        assert_eq!(
            heard(&mut serving),
            [r#"{"kind": "answer", "event": 1, "answer": "done", "with": {"count": 0}}"#]
        );
        assert_eq!(state.borrow().writes(), 0);

        // Three events that came together: each rule sets and answers. Nothing is
        // said while the folder has not got what they set, also not the answer of
        // an event that set nothing and came after them.
        for id in 2..=4 {
            serving.said_by_the_source(&sourced, &job(id, true), now);
        }
        serving.said_by_the_source(&sourced, &job(5, false), now);
        assert!(heard(&mut serving).is_empty());
        assert!(state.borrow().owes());
        assert_eq!(state.borrow().writes(), 0);
        // The folder is written once for them, and then the answers are said, in
        // the order in which they were given.
        serving.keep(now);
        assert_eq!(state.borrow().writes(), 1);
        assert!(!state.borrow().owes());
        let answer = |id: u32, count: u32| {
            format!(
                r#"{{"kind": "answer", "event": {id}, "answer": "done", "with": {{"count": {count}}}}}"#
            )
        };
        assert_eq!(
            heard(&mut serving),
            [answer(2, 1), answer(3, 2), answer(4, 3), answer(5, 0)]
        );

        // A rule that sets and then uses an action: the run writes the folder
        // before the action, and what was held for the source is said before the
        // call, so that the source reads the lines in the order of what happened.
        serving.said_by_the_source(&sourced, &job(6, true), now);
        serving.said_by_the_source(
            &sourced,
            r#"{"kind": "event", "name": "beat", "fields": {}}"#,
            now,
        );
        assert_eq!(state.borrow().writes(), 2);
        assert!(!state.borrow().owes());
        assert_eq!(
            heard(&mut serving),
            [
                answer(6, 4),
                r#"{"kind": "call", "call": 1, "do": "note.add", "with": {"text": "beat"}}"#
                    .to_owned(),
            ]
        );

        // A second host reads from the folder what the first one set.
        drop(serving);
        drop(state);
        let mut next =
            crate::state::open_let_go(&folder, host.place().limits().kept).expect("the folder");
        next.file("/rules.cotl", &["count"]).expect("the file");
        assert!(matches!(
            next.kept("/rules.cotl", "count"),
            Some(Value::Int(14))
        ));
        drop(next);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn watches_that_a_source_cannot_be_told_refuse_it() {
        let watches = [Sourced {
            name: "http.get".to_owned(),
            asked: Some(Value::text("/health")),
            rules: Vec::new(),
        }];
        let limits = Limits::default();
        let line = r#"{"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}]}"#;
        let with_end = line.len() as u64 + 1;
        // A source that reads is told them in one line.
        let (mut reader, writer) = io::pipe().expect("a pipe");
        let mut says = Says::new(writer, with_end).expect("says");
        assert_eq!(tell_the_watches(&mut says, &watches, limits), Ok(()));
        drop(says);
        let mut heard = String::new();
        reader.read_to_string(&mut heard).expect("the line is read");
        assert_eq!(heard, format!("{line}\n"));
        // A line that is a byte more than may wait is not said, and the source is
        // refused: a signal did not end the host.
        let (_reader, writer) = io::pipe().expect("a pipe");
        let mut says = Says::new(writer, with_end - 1).expect("says");
        assert_eq!(
            tell_the_watches(&mut says, &watches, limits),
            Err(Unserved::Refused(
                "the watches are more than a text of the place may be".to_owned()
            ))
        );
        // A line that is more than a text of the place cannot be written at all.
        let small = Limits { text: 16, ..limits };
        let Err(Unserved::Refused(why)) = tell_the_watches(&mut says, &watches, small) else {
            panic!("the source is refused");
        };
        assert!(
            why.starts_with("the watches cannot be written: a text of "),
            "{why}"
        );
        assert!(why.ends_with(" bytes is over the limit of 16"), "{why}");
        // A source that has gone is told nothing, and is served as any other. It
        // must be gone at once: no program is started beside.
        let _alone = sys::alone();
        let (reader, writer) = io::pipe().expect("a pipe");
        drop(reader);
        let mut says = Says::new(writer, with_end).expect("says");
        assert_eq!(tell_the_watches(&mut says, &watches, limits), Ok(()));
        assert!(!says.is_open());
    }

    #[test]
    fn a_message_is_told_on_one_line() {
        assert_eq!(one_line("a\nb\tc\u{1b}[0m"), "a\\nb\\tc\\u{1b}[0m");
    }
}
