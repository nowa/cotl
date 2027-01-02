//! `cotl serve`, a host of cotl for rules: it stays, takes events, and sets off the
//! rules of files (RFC 0019).
//!
//! What a rule means is in the crate `cotl-rules`: when an event sets one off, what a
//! run does next and when a wait is over, what an event is answered, and what is kept.
//! The host here tells it what came and does what it says, in that order. It has one
//! loop, which waits for everything at once: for what the runs asked, the lines of the
//! source, the next time of the rules, and the signals. Each run has a host of its own,
//! as the run of a script has, which does its calls and holds what those wait for. So a
//! run that waits holds no other back, and nothing that the loop does for one run waits:
//! programs that a run gave up are looked after in the turns of the loop, and so is what
//! a run leaves behind.
//!
//! A source that gives a pack speaks the protocol of [`crate::protocol`]. The host
//! says the watches, takes each event for the rules of the watches that it names,
//! says what the rules answered where the event takes an answer, and asks the
//! source for each use of an action of its pack. What it says is written without a
//! wait, so a source that does not read holds no run back.

use crate::tables::HashMap;
use std::cell::{LazyCell, OnceCell};
use std::collections::VecDeque;
use std::error::Error;
use std::fmt;
use std::io::{self, Read as _, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cotl_core::{
    DataError, Event, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Limits, Origin,
    Pack, Place, Record, Reply, Time, UseApart, UseError, Used, Value, Zone as _, load,
};
use cotl_rules::{
    Asker, Awaited, End, Ended, Missed, NotRead, Now, Occurrence, Output, RuleFacts, Rules, Setup,
    Source as RuleFile, Unread,
};

use crate::asked_streams::{self, AskedStreams, Heard};
use crate::changes::{CHANGED, Changes};
use crate::messages::{Message, Messages, Next};
use crate::place::{NamedBy, PlaceError};
use crate::programs::{self, Errors, GRACE, How, Input, To};
use crate::protocol::{self, About, HELLO, Judged, Number, Said, Says};
use crate::recording::SourceFile;
use crate::rules_apart::{self, Crew, OfRules, Told};
use crate::rules_recording::{Book, Came, Noted};
use crate::script::{
    Did, Disk, Kept, Left, Reads, Script, Shows, kept_errors, let_go, note_the_tool, shown,
    working_folder,
};
use crate::started::Started;
use crate::state::State;
use crate::step_files::{Opened, StepFiles};
use crate::sys::{self, Signals};
use crate::told::{self, Seldom, one_line};

/// The place `serve`, as JSON.
pub const SERVE: &str = include_str!("../serve.json");

/// The most that a place of `--place` may have: the place `serve` at level 3, with
/// no limit of units and of calls.
const WIDEST: &str = r#"{
  "place": "serve",
  "level": 3,
  "packs": ["clock", "env", "file", "files", "proc", "out", "script", "http"],
  "only": ["clock.*", "env", "env.names", "file.*", "proc.*", "out.*", "script.path", "script.dir", "script.here", "script.cwd", "script.tool", "script.os", "script.arch", "http.*"],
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
    /// The file into which all is written that the rules go by.
    pub record: Option<String>,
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
/// How long the deferred steps of the runs have that are ended with the host.
const TIDY: Duration = Duration::from_secs(15);
/// The most things that the rules say which are done before the host looks at the rest.
const SAID_A_PASS: usize = 4096;
/// How often a `wait until` and a `held` look again, all of them at one moment: this host is
/// not told when a file or a variable changes.
const LOOK: Duration = Duration::from_millis(100);
/// How long after the rules asked for something they are told of it as of the same moment,
/// where it was there at once. What takes longer has a moment of its own.
const AT_ONCE: Duration = Duration::from_millis(1);
/// The most lines of the source that are taken before the runs have their turns.
const LINES_A_PASS: usize = 64;
/// The longest that the host waits where its rules wait for a time: the clock of the wall
/// may be set while the host waits, and the system's own wait counts no time that the
/// machine sleeps.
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
        return Err(DataError::new(
            "",
            format!(
                "`{name}` is no name of an event: a name is words of small letters, digits and `_`, with dots between them"
            ),
        ));
    }
    let pack = format!(
        r#"{{"pack": "source", "version": 0, "events": [{{"name": "{name}", "description": "A line that the source wrote.", "fields": {{"type": "object"}}}}]}}"#
    );
    Pack::from_json(&pack)
}

/// The place `serve` with the packs of this host, and with the pack of a source
/// beside them where one is given. With the text of a place, that place stands for
/// `serve`: it may have less and nothing more, but that its level may be 3, that its
/// `units` and `calls` may be any number, and that it may leave them out at that level.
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
    host_of_rules_named(place, source, keeps, NamedBy::File)
}

/// [`host_of_rules`], with the limits that the place may have by who names its file (RFC
/// 0018, "The place").
///
/// # Errors
///
/// As [`host_of_rules`] has them.
pub fn host_of_rules_named(
    place: Option<&str>,
    source: Option<&Pack>,
    keeps: bool,
    by: NamedBy,
) -> Result<Host, PlaceError> {
    let read = |text: &str| {
        let place = Place::from_json(text)?;
        Ok::<_, PlaceError>(if keeps { place.keeping() } else { place })
    };
    let with = |place: Place, is_ours: bool| {
        let (place, mut packs) =
            crate::packs_beside(place, source.map_or(&[], std::slice::from_ref), is_ours);
        let place = match source {
            Some(pack) => {
                packs.push(pack.clone());
                cotl_core::tools::with_source(place, pack)
            }
            None => place,
        };
        Host::new(place, packs).map_err(PlaceError::from)
    };
    let Some(text) = place else {
        return with(read(SERVE)?, true);
    };
    let place = read(text)?;
    let widest = by.widest(read(WIDEST)?, &place);
    let host = with(place, false)?;
    let more = cotl_core::tools::more_than(&host, &with(widest.clone(), true)?);
    if more.is_empty() {
        Ok(host)
    } else if cotl_core::tools::more_than(&host, &with(widest.keeping(), true)?).is_empty() {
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

/// A run of a rule that goes on, with what does its calls.
struct Working<'l> {
    id: u64,
    /// The rule, by its number among those of the host.
    rule: usize,
    /// What the source calls the event that set it off, or `none`.
    event: Value,
    script: Script<'l>,
    /// What the run asked and waits for: its number among what this run asked, and the
    /// one under which the rules are told how it ended.
    asked: Vec<(u32, Asked)>,
    /// How many things the run has asked.
    asks: u32,
    /// The streams that it goes through.
    streams: Vec<GoesThrough>,
    /// The calls of its deferred steps that wait until the programs of the steps that
    /// were given up have ended.
    behind: VecDeque<Use>,
    /// What it asked of the source that the source was never told, with the failure that the
    /// run has in its next turn.
    untold: VecDeque<(Asked, Reply)>,
}

/// A stream that a run goes through.
struct GoesThrough {
    /// Its number for the host of the run, which is one of those of what the run asked.
    own: u32,
    /// Its number for the rules.
    stream: u64,
    /// The number by which the source knows it, where the source gives it.
    of_source: Option<i64>,
    /// Why it could not be opened, until that is told.
    failed: Option<Box<Failure>>,
}

/// Something that a run waits for, by its number among what the rules ask.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// The end of a call.
    Call(u64),
    /// The next element of a stream, which has this number for the host of the run.
    Element(u64, u32),
}

/// A use of an action, as the rules ask for it.
struct Use {
    number: u64,
    action: Arc<str>,
    args: Record,
    at: Origin,
    deferred: bool,
}

/// What does the calls of the runs that go on, and reads the facts for them and for the
/// conditions of the rules.
struct Desk<'l> {
    /// A host for each file, for the facts that the conditions of its rules read.
    files: Vec<Script<'l>>,
    /// The file of each rule, by its place among the files.
    file_of: Vec<usize>,
    /// In the order in which they began.
    runs: Vec<Working<'l>>,
    /// The recording, where the host makes one.
    book: Option<Box<Book>>,
    /// As [`Script::missed`] has it, of a fact, with the rule that read it.
    missed: Option<(usize, Box<Failure>)>,
}

impl RuleFacts for Desk<'_> {
    fn fact(&mut self, by: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        // The two are another for each file, and a recording has the name of each.
        let is_written = !matches!(name, "script.path" | "script.dir");
        self.reads(by, is_written.then_some((name, args)), |script| {
            Facts::fact(script, name, args)
        })
    }

    /// What is of a file a recording has not either: it has the name of each.
    fn fact_of_file(&mut self, by: Asker, file: &str, name: &str) -> Fallible<Value> {
        self.reads(by, None, |script| Facts::fact_of_file(script, file, name))
    }
}

impl<'l> Desk<'l> {
    /// What the condition of a rule or a run reads. A recording has it where `written`
    /// gives the name and the arguments.
    fn reads(
        &mut self,
        by: Asker,
        written: Option<(&str, &[Value])>,
        read: impl Fn(&mut Script<'l>) -> Fallible<Value>,
    ) -> Fallible<Value> {
        let of = by.run;
        let run = of.and_then(|of| self.runs.iter_mut().find(|run| run.id == of));
        let script = match run {
            Some(run) => &mut run.script,
            None => &mut self.files[self.file_of[by.rule]],
        };
        // Nothing is read once a use came for which nothing is assumed.
        if let Some((_, missed)) = &self.missed {
            return Err(missed.clone());
        }
        let mut read = || {
            let gave = read(script);
            if let Some(missed) = script.missed.take() {
                self.missed = Some((by.rule, missed));
            }
            gave
        };
        match (&mut self.book, written) {
            (Some(book), Some((name, args))) => book.fact(name, args, read),
            _ => read(),
        }
    }
}

/// A call of an action of the source that a run waits for.
struct Called {
    /// The run, and the number under which the rules are told how the call ended.
    run: u64,
    number: u64,
    /// The name of the action, by which the pack says what it gives.
    action: Box<str>,
    /// Where the line of the call ends among the bytes that the source was told.
    upto: u64,
}

/// An event of the source that rules name, with what they ask it for. For a source
/// that speaks the protocol these are the watches, with the numbers from 1 in their
/// order.
struct Sourced {
    name: String,
    asked: Option<Value>,
    /// The same as it goes to a source that speaks the protocol.
    told: Option<Value>,
    /// The rules that name it, in the order of the files and of the lines.
    rules: Vec<usize>,
}

/// The source: the program that the host started, whose lines are events.
struct Source {
    program: Started,
    /// What it writes, where it speaks the protocol.
    messages: Messages,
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
    signals: &'l Signals,
    limits: Limits,
    /// The folder that the host works in, as the system gave it when the loop began:
    /// each run of the loop has it from here.
    folder: PathBuf,
    /// What the host keeps, where it was given a folder for it.
    state: Option<State>,
    /// The rules, with the runs of them that go on.
    rules: Rules,
    /// When they were last told something, which has a time of its own each time.
    told_at: Now,
    /// How many things they have said since, and whether they have nothing more to say.
    heard: (usize, bool),
    /// When they look again at what they wait for, where a run waits for a value.
    look_at: Option<i64>,
    desk: Desk<'l>,
    /// What runs that have ended left behind, on its way out.
    left: Vec<Left>,
    /// The programs that runs started with `stay`: each is awaited when it ends.
    staying: Vec<Started>,
    /// When the host last said each thing that it does not say again for a while.
    said: Seldom,
    /// Whether a run found that what read the output of the host has gone.
    broken: bool,
    phase: Phase,
    /// The signal for the programs of a run that is ended, where the host sends one.
    sent: Option<i32>,
    /// Where the host ends, when the deferred steps of its runs have had their time.
    until: Option<Instant>,
    /// The files that the rules ask for, for as long as the host takes events.
    changes: Option<Changes>,
    /// Whether the source speaks the protocol.
    speaks: bool,
    /// Whether the output of the source has ended.
    over: bool,
    /// What the host says to such a source, for as long as the source can be told.
    says: Option<Says>,
    /// What the host has to say to the source, and holds back until what the runs
    /// set before it is in the folder: in the order in which it is said.
    held: Vec<u8>,
    /// Whether the source and the host both said that bytes go behind a line as they are.
    bytes: bool,
    /// Where each of those lines ends in the text that holds them.
    held_ends: Vec<usize>,
    /// The calls of actions of the source that runs wait for, by the number that
    /// the source was told.
    calls: HashMap<i64, Called>,
    /// How many calls the source was told.
    called: i64,
    /// The streams of the source that runs go through. Who waits for an element of one is the
    /// run, with what it asked.
    streams: AskedStreams<(u64, Asked)>,
    /// The threads that do uses of calls with `parallel` apart from their runs, where the host
    /// has them.
    crew: Option<Crew>,
    /// Until when the host waits at the latest for uses that no run waits for any longer.
    crew_until: Option<Instant>,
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
fn mended_by_keeping(file: &Read, found: &[Finding], host: &Host, keeping: &Host) -> bool {
    let errors = |host: &Host| load(&file.known, &file.text, host, &mut Disk).err();
    // A file that is read has an example that does not hold.
    if errors(host).is_none() {
        return false;
    }
    let there = errors(keeping).unwrap_or_default();
    found
        .iter()
        .any(|finding| finding.is_error() && !there.contains(finding))
}

/// Tells a source that said `hello` its watches, in one line. A source that has
/// gone by now is told nothing: what it wrote before it went is taken as of any
/// other source.
fn tell_the_watches(
    says: &mut Says,
    watches: &[Sourced],
    bytes: bool,
    limits: Limits,
) -> Result<(), Unserved> {
    let watches = watches
        .iter()
        .map(|watch| (watch.name.as_str(), watch.told.as_ref()));
    match protocol::watches(watches, bytes, limits) {
        // It is the first line that the source is told, and nothing waits before it: it is
        // taken, unless the source has gone.
        Ok(line) => {
            says.say(&line);
            Ok(())
        }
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

/// The time of the system, in microseconds from the start of 1970.
fn wall() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(since) => i64::try_from(since.as_micros()).unwrap_or(i64::MAX),
        Err(before) => {
            i64::try_from(before.duration().as_micros()).map_or(i64::MIN, |micros| -micros)
        }
    }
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
        own: &[crate::OF_SERVE],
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
    let mut pack_text = String::new();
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
            let pack = read.and_then(|text| {
                let pack = crate::pack_of_source(&text).map_err(|why| why.to_string());
                pack_text = text;
                pack
            });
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
    // Where the command line names the place, a line that leads to the same file adds nothing.
    let by = NamedBy::of(options.place.is_some());
    let keeps = options.state.is_some();
    let host = match host_of_rules_named(place.as_deref(), pack.as_ref(), keeps, by) {
        // A host that works its runs out holds each to the units and the calls of a
        // run that is worked out, where the place sets none.
        Ok(host) if options.dry => host.worked_out(),
        Ok(host) => host,
        Err(why) => match (&place_by, &pack_by) {
            // What a file names is the file's to get right.
            (Some((file, part)), _) | (None, Some((file, part))) => {
                let message = format!("the file `{}` cannot be taken: {why}", part.text);
                let mut finding = part.error(cotl_core::Code::NotHere, message);
                finding.hint = why.hint().map(str::to_owned);
                told::finding(file, &finding);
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
    if options.dry && options.record.is_some() {
        return not_started("a host that works its runs out has nothing to record");
    }

    // What the host keeps: the kept values of each file, and of each file that one of them
    // uses, by the names under which they are loaded. A host that works its runs out
    // reads the folder, and neither makes nor takes nor writes it.
    let folder = options.state.as_deref().map(Path::new);
    let mut used = Kept::default();
    let now = now();
    let zone = Rc::new(Noted::new(
        Shows::System,
        options.record.is_some(),
        now.wall,
    ));
    // The uses of a call with `parallel` are done by threads, in a host that does its runs. One
    // that works them out or writes them down does them in turns, so that they come to the
    // same each time.
    let hands_over = !options.dry && options.record.is_none();
    let apart = if hands_over { rules_apart::MOST } else { 0 };
    let made = rules_of(
        &read,
        &host,
        (folder, options.dry),
        apart,
        &zone,
        now,
        &mut used,
    );
    let Began {
        rules,
        state,
        states,
    } = match made {
        Ok(began) => began,
        Err(NotReady::State(why)) => {
            let folder = options.state.as_deref().unwrap_or_default();
            return not_started(&format!("--state {folder}: {why}"));
        }
        Err(NotReady::Rules(NotRead::Files(files))) => {
            // Whether a file has an error that it has not where the place keeps, and the
            // place as it is where it keeps: made for the first file that is not loaded.
            let mut unkept = false;
            let keeping = OnceCell::new();
            for (known, found) in &files {
                let Some(file) = read.iter().find(|file| file.known == *known) else {
                    continue;
                };
                for finding in found.iter().filter(|finding| finding.is_error()) {
                    told::finding(&file.written, finding);
                }
                if options.state.is_none() {
                    let keeping = keeping.get_or_init(|| {
                        host_of_rules_named(place.as_deref(), pack.as_ref(), true, by).ok()
                    });
                    unkept |= keeping
                        .as_ref()
                        .is_some_and(|keeping| mended_by_keeping(file, found, &host, keeping));
                }
            }
            if unkept {
                told::host("with --state FOLDER the place keeps, in that folder");
            }
            return NOT_STARTED;
        }
        Err(NotReady::Rules(NotRead::Clock {
            file,
            line,
            message,
            ..
        })) => {
            let of = read.iter().find(|of| of.known == file);
            let of = of.map_or(&*file, |of| of.written.as_str());
            let fields = vec![("message", Value::text(&message))];
            told::at("host", of, Some(i64::from(line)), &message, fields);
            return NOT_STARTED;
        }
        Err(NotReady::Rules(why)) => return not_started(&one_line(&why.to_string())),
    };
    for loaded in read.iter().filter_map(|file| rules.loaded(&file.known)) {
        note_the_tool(loaded);
    }
    let sourced = sourced(&rules, &host);
    let mut heads = rules.rules().iter().flat_map(|rule| &rule.head.events);
    if source.is_empty() && !heads.any(|watched| is_of_the_host(&host, &watched.event)) {
        return not_started(
            "nothing sets a rule of these files off: no rule names an event of the clock or `file.changed`, and no source is given",
        );
    }
    let changes = if cotl_core::tools::of_source(&host, CHANGED) {
        Ok(None)
    } else {
        Changes::of(&rules)
    };
    let changes = match changes {
        Ok(changes) => changes,
        Err(why) => {
            let head = &rules.rules()[why.rule];
            let of = read.iter().find(|of| *of.known == *head.file);
            let of = of.map_or(&*head.file, |of| of.written.as_str());
            let fields = vec![("message", Value::text(&why.message))];
            let line = Some(i64::from(head.head.line));
            told::at("host", of, line, &why.message, fields);
            return NOT_STARTED;
        }
    };

    // The recording has its first line before anything is started.
    let mut book = None;
    if let Some(path) = &options.record {
        let ahead = Shows::System.ahead(now.wall);
        let mut files: Vec<(SourceFile, String)> = Vec::new();
        let mut has = |role: &str, known: &str, text: &str| {
            let way = crate::files::path_from(&read[0].known, known);
            let file = (SourceFile::new(role, Some(way), text), known.to_owned());
            if !files.contains(&file) {
                files.push(file);
            }
        };
        for file in &read {
            has("named", &file.known, &file.text);
        }
        for (_, used) in &used.0 {
            has("used", &used.name, &used.text);
        }
        let known = |path: &String| Disk::known_as(Path::new(path));
        if let (Some(path), Some(text)) = (&place_named, &place) {
            has("place", &known(path), text);
        }
        if let Some(path) = &pack_named {
            has("pack", &known(path), &pack_text);
        }
        let of = |name: &str| files.iter().position(|(_, known)| known == name);
        let states = states.iter().filter_map(|(name, bytes)| {
            let state = cotl_rules::State::from_bytes(bytes).ok()?;
            Some((of(name)?, state.to_record()))
        });
        let kept: Option<Vec<_>> = options.state.is_some().then(|| states.collect());
        let began = (now.passed.0, now.wall);
        match Book::begin(path, began, zone, ahead, &files, kept.as_deref()) {
            Ok(begun) => book = Some(Box::new(begun)),
            Err(why) => return not_started(&format!("{path}: {why}")),
        }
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
            replaces: false,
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
                messages: Messages::default(),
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
    let mut bytes = false;
    if let (Some(source), Some(says), Some(pack)) = (&mut source, &mut says, &pack) {
        let greeted = match greeted(source, &signals, pack, limits) {
            Greeted::Yes { bytes: both } => {
                bytes = both;
                tell_the_watches(says, &source.watches, bytes, limits)
            }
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
    let mut serving = Serving::of(&host, &read, rules, &signals, now);
    serving.does_its_runs(options.trace, options.dry, &options.assume);
    serving.desk.book = book;
    serving.state = state;
    serving.speaks = speaks;
    serving.says = says;
    serving.bytes = bytes;
    serving.changes = changes;
    if hands_over {
        let files = read.iter().map(|file| rules_apart::File {
            written: file.written.clone(),
            known: file.known.clone(),
            text: file.text.clone(),
        });
        let of_source = (lines_named, pack_named.is_some().then_some(pack_text));
        serving.crew = Some(Crew::new(OfRules {
            trace: options.trace,
            files: files.collect(),
            used: used.0,
            folder: serving.folder.clone(),
            host: Box::new(move || {
                let pack = match &of_source {
                    (Some(lines), _) => Some(lines_pack(lines).map_err(|why| why.to_string())?),
                    (None, Some(text)) => {
                        Some(crate::pack_of_source(text).map_err(|why| why.to_string())?)
                    }
                    (None, None) => None,
                };
                host_of_rules_named(place.as_deref(), pack.as_ref(), keeps, by)
                    .map_err(|why| why.to_string())
            }),
        }));
    }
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
pub(crate) struct NoFiles;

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
    let now = now();
    let zone = Rc::new(Noted::new(Shows::System, false, now.wall));
    let rules = match rules_of(&read, &host, (None, false), 0, &zone, now, &mut NoFiles) {
        Ok(began) => began.rules,
        Err(NotReady::Rules(NotRead::Files(files))) => {
            let found = files.into_iter().flat_map(|(_, found)| found);
            return Err(FedError::Rules(found.filter(Finding::is_error).collect()));
        }
        // An event of the clock that is asked wrongly, or a state: the place of this host
        // mounts no clock and keeps nothing.
        Err(NotReady::Rules(_) | NotReady::State(_)) => {
            unreachable!("a host that is fed has no event of the clock and no state")
        }
    };
    let signals = Signals::quiet()?;
    told::keep();
    let said = fed_lines(&host, &read, (rules, now), &signals, lines);
    let told = told::kept();
    said.map(|said| Fed { said, told })
}

/// The host of [`fed`], once its file is read: what it said to the source.
fn fed_lines(
    host: &Host,
    read: &[Read],
    (rules, now): (Rules, Now),
    signals: &Signals,
    lines: &[&str],
) -> Result<Vec<String>, FedError> {
    let limits = host.place().limits();
    let sourced = sourced(&rules, host);
    let made = io::pipe().and_then(|(reader, writer)| {
        sys::no_wait(reader.as_fd())?;
        Ok((reader, Says::new(writer, limits.text)?))
    });
    let (mut reader, mut says) = made?;
    let named = sourced
        .iter()
        .map(|watch| (watch.name.as_str(), watch.told.as_ref()));
    if let Ok(line) = protocol::watches(named, false, limits) {
        says.say(&line);
    }
    let mut serving = Serving::of(host, read, rules, signals, now);
    serving.speaks = true;
    serving.says = Some(says);
    // What the host said, as the bytes that its source would read.
    let mut heard: Vec<u8> = Vec::new();
    for line in lines {
        serving.said_by_the_source(&sourced, Message::of(line, limits), Instant::now());
        serving.come_to_rest(&mut reader, &mut heard);
    }
    serving.source_is_over(Instant::now());
    serving.come_to_rest(&mut reader, &mut heard);
    // The host is asked to end: the deferred steps of its runs are done as far as
    // they go without a wait, and what still waits then has no time left.
    let now = Instant::now();
    serving.end_runs(sys::TERM, false, now);
    serving.come_to_rest(&mut reader, &mut heard);
    serving.until = Some(now);
    serving.come_to_rest(&mut reader, &mut heard);
    let heard = String::from_utf8_lossy(&heard);
    Ok(heard.lines().map(str::to_owned).collect())
}

/// Why there are no rules to serve.
enum NotReady {
    Rules(NotRead),
    /// A file of the folder is not read: why.
    State(String),
}

/// The rules of the files, as they begin.
struct Began {
    rules: Rules,
    /// The folder in which the host keeps, where it was given one.
    state: Option<State>,
    /// What the folder had of each file that has something kept, by its name.
    states: Vec<(String, Vec<u8>)>,
}

/// What the clocks of the system show.
fn now() -> Now {
    Now {
        passed: cotl_core::Duration(sys::passed()),
        wall: Time::at(wall()).unwrap_or(Time::FIRST),
    }
}

/// Reads the rules of the files, and then what is kept for them in the folder, which a host
/// that is `dry` only looks at. The examples of a file are computed before anything is done,
/// and one that does not hold is an error of the file.
fn rules_of(
    read: &[Read],
    host: &Host,
    (folder, dry): (Option<&Path>, bool),
    apart: u32,
    zone: &Rc<Noted<Shows>>,
    now: Now,
    files: &mut dyn Files,
) -> Result<Began, NotReady> {
    let sources: Vec<RuleFile<'_>> = read
        .iter()
        .map(|file| RuleFile {
            name: &file.known,
            text: &file.text,
        })
        .collect();
    let mut state = None;
    let mut had = Vec::new();
    // The rules ask for this once every file is read without an error.
    let mut states = |file: &str| {
        let Some(folder) = folder else {
            return Ok(None);
        };
        if state.is_none() {
            state = Some(if dry {
                State::look(folder)?
            } else {
                State::open(folder)?
            });
        }
        let bytes = match &mut state {
            Some(state) => state.of(file),
            None => Ok(None),
        };
        if let Ok(Some(bytes)) = &bytes {
            had.push((file.to_owned(), bytes.clone()));
        }
        bytes
    };
    // The clock of such a host is that of the wall, and so is what its rules show of a
    // time (RFC 0019, "The place"). When they look again at a value, the loop says.
    let setup = Setup::new(host.clone(), zone.clone(), files, &mut states)
        .stop_at(sys::stop_word())
        .worked_out(dry)
        .apart(apart);
    match Rules::new(&sources, setup, now) {
        Ok(rules) => Ok(Began {
            rules,
            state,
            states: had,
        }),
        // The folder has said why, and which file of it is meant.
        Err(NotRead::State {
            why: Unread::ByTheHost(why),
            ..
        }) => Err(NotReady::State(why)),
        Err(why) => Err(NotReady::Rules(why)),
    }
}

/// Whether an event is one of the clock, which the rules see to themselves, or one that this
/// host sets off.
fn is_of_the_host(host: &Host, event: &str) -> bool {
    matches!(event, "clock.tick" | "clock.at")
        || event == CHANGED && !cotl_core::tools::of_source(host, event)
}

/// The events of the source that the rules name. The place mounts them beside those of
/// the host: each with what it is asked for is a watch, and a rule that names one twice
/// is set off by it once.
fn sourced(rules: &Rules, host: &Host) -> Vec<Sourced> {
    let mut sourced: Vec<Sourced> = Vec::new();
    // Whether two rules ask an event for the same.
    let same = |asked: &Option<Value>, other: &Option<Value>| match (asked, other) {
        (Some(a), Some(b)) => a.equals(b),
        (None, None) => true,
        _ => false,
    };
    for (at, rule) in rules.rules().iter().enumerate() {
        let events = rule.head.events.iter();
        for watched in events.filter(|watched| !is_of_the_host(host, &watched.event)) {
            let known = sourced
                .iter_mut()
                .find(|watch| watch.name == watched.event && same(&watch.asked, &watched.asked));
            match known {
                Some(watch) if watch.rules.contains(&at) => {}
                Some(watch) => watch.rules.push(at),
                None => {
                    let event = host.event_named(&watched.event);
                    let schema = event.and_then(|event| cotl_core::tools::heard(event).1);
                    let told = |asked: &Value| {
                        schema.map_or_else(|| asked.clone(), |schema| schema.to_wire(asked))
                    };
                    sourced.push(Sourced {
                        name: watched.event.clone(),
                        asked: watched.asked.clone(),
                        told: watched.asked.as_ref().map(told),
                        rules: vec![at],
                    });
                }
            }
        }
    }
    sourced
}

/// How the `hello` of a source came.
enum Greeted {
    /// It did. With `bytes` the source and the host can have bytes behind a line.
    Yes { bytes: bool },
    /// It did not come, or is not that of this host and of the pack: why.
    No(String),
    /// A signal asked the host to end while it waited.
    Signal,
}

/// Waits for the first line of a source that speaks the protocol: its `hello`, with
/// the number of the protocol and the name and the version of the pack that the
/// host was given.
fn greeted(source: &mut Source, signals: &Signals, pack: &Pack, limits: Limits) -> Greeted {
    let until = Instant::now() + HELLO;
    let program = &mut source.program;
    let hello = loop {
        match program.message(&mut source.messages, limits) {
            Some(Next::Message(message)) => break message,
            Some(Next::Lost { failure, .. }) => {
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
    match protocol::greeting(hello, pack, limits) {
        Ok(bytes) => {
            if bytes {
                program.agree(&mut source.messages);
            }
            Greeted::Yes { bytes }
        }
        Err(why) => Greeted::No(why),
    }
}

impl<'l> Serving<'l> {
    /// A host of these rules before anything came. It traces nothing, keeps nothing, does
    /// its runs, and has no source that it speaks to, until its fields say otherwise.
    fn of(host: &'l Host, files: &'l [Read], rules: Rules, signals: &'l Signals, now: Now) -> Self {
        let file_of = rules.rules().iter().map(|rule| {
            let of = files.iter().position(|file| *file.known == *rule.file);
            of.expect("a rule is of one of the files")
        });
        let mut serving = Self {
            trace: false,
            dry: false,
            assume: &[],
            host,
            files,
            signals,
            limits: host.place().limits(),
            folder: working_folder(),
            state: None,
            desk: Desk {
                files: Vec::new(),
                file_of: file_of.collect(),
                runs: Vec::new(),
                book: None,
                missed: None,
            },
            rules,
            told_at: now,
            heard: (0, false),
            look_at: None,
            left: Vec::new(),
            staying: Vec::new(),
            said: Seldom::default(),
            broken: false,
            phase: Phase::Serving,
            sent: Some(sys::TERM),
            until: None,
            changes: None,
            speaks: false,
            over: false,
            says: None,
            held: Vec::new(),
            bytes: false,
            held_ends: Vec::new(),
            calls: HashMap::default(),
            called: 0,
            streams: AskedStreams::default(),
            crew: None,
            crew_until: None,
        };
        serving.does_its_runs(false, false, &[]);
        serving
    }

    /// Whether each run is traced, and whether the runs are only worked out, with what is
    /// assumed for their calls then.
    fn does_its_runs(&mut self, trace: bool, dry: bool, assume: &'l [(String, Value)]) {
        (self.trace, self.dry, self.assume) = (trace, dry, assume);
        self.desk.files = (0..self.files.len()).map(|at| self.script(at)).collect();
    }

    /// What does the calls of a run of a file, or reads the facts for its conditions.
    fn script(&self, file: usize) -> Script<'l> {
        let (host, signals) = (self.host, self.signals);
        let of = &self.files[file];
        let loaded = self.rules.loaded(&of.known).expect("a file of the rules");
        let script = Script::hosted(
            self.trace,
            &of.written,
            &of.known,
            loaded,
            host,
            signals,
            &self.folder,
        );
        script.worked_out(self.dry, self.assume)
    }

    /// The rules are about to be told something: the time that they are told with it, which
    /// is a later one each time. So a recording has the order of all that they were told.
    fn time(&mut self, came: &Came<'_>) -> Now {
        let last = self.told_at.passed.0;
        let passed = sys::passed().max(last.saturating_add(1));
        let mut wall = wall();
        if let Some(book) = &mut self.desk.book {
            wall = book.wall(passed, wall);
            let due = self.rules.wake_at().map(|at| passed.saturating_sub(at.0));
            let late = due.filter(|late| *late >= 0);
            let (said, rest) = self.heard;
            book.comes((passed, wall), late, (!rest).then_some(said), came);
        }
        self.heard = (0, false);
        self.told_at = Now {
            passed: cotl_core::Duration(passed),
            wall: Time::at(wall).unwrap_or(Time::FIRST),
        };
        self.told_at
    }

    /// For a host that is fed: what the rules say is done until nothing more comes of it,
    /// and what the host says is read as its source would read it, into `heard`. Nothing
    /// is waited for.
    fn come_to_rest(&mut self, reader: &mut io::PipeReader, heard: &mut Vec<u8>) {
        // A run ends within the units and the calls of its place, and a host has
        // as many runs as it was fed lines: the turns are bounded all the same.
        for _ in 0..10_000 {
            let now = Instant::now();
            let mut went = self.does_what_the_rules_say(now);
            went |= self.give_turns(now);
            went |= self.look_at_the_time(now);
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
        let stdin = LazyCell::new(io::stdin as fn() -> io::Stdin);
        // The runs that waited go on from where they were before anything comes.
        self.does_what_the_rules_say(Instant::now());
        loop {
            // The time is taken anew each time round: how long the turns below took
            // counts for what is waited for.
            let now = Instant::now();
            let mut went = false;

            if let Some((rule, missed)) = self.desk.missed.take() {
                let (file, line) = self.stands(rule, &missed);
                let why = one_line(&missed.message);
                let fields = vec![("message", Value::text(&why))];
                let text = format!("not_assumed: {why}");
                told::at("host", file, Some(i64::from(line)), &text, fields);
                self.lets_all_go(source);
                return NOT_STARTED;
            }

            // The signals that ask the host to end.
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

            // What the source said since the last time, the times that have come, and a
            // turn for each run.
            if self.listens() {
                went |= self.take_lines(&mut source, now);
            }
            went |= self.look_at_the_files(now);
            went |= self.look_at_the_time(now);
            went |= self.give_turns(now);
            went |= self.take_what_the_crew_tells(now);
            went |= self.does_what_the_rules_say(now);
            // What read the output of the host has gone: the host ends as PIPE would
            // end it, and as at a signal, with the deferred steps of its runs.
            if self.broken && !matches!(self.phase, Phase::Ending(_)) {
                self.end_runs(sys::PIPE, false, now);
                went = true;
            }
            // What the runs that ended left behind.
            self.left.retain_mut(|left| !left.gone(false));
            say_what_runs_on();
            self.staying.retain_mut(|started| {
                started.look();
                let ended = started.has_ended();
                if ended {
                    started.let_go();
                }
                !ended
            });
            let over =
                !went && self.rules.is_over() && self.left.is_empty() && !self.awaits_the_crew(now);
            // What the turns set is written once for all of them, before anything is
            // waited for, and then what was held for the source is said.
            self.keep(now);
            if over {
                if let Some(book) = &mut self.desk.book {
                    book.ends(sys::passed());
                }
                return self.end_source(source);
            }
            // What the source was not told is told to the runs that waited for it.
            if went || self.desk.runs.iter().any(|run| !run.untold.is_empty()) {
                continue;
            }

            // The source has ended, and the runs that are left only do their deferred steps:
            // the host does not stay for them longer than at a signal.
            if self.phase == Phase::Draining && self.until.is_none() && self.rules.leaves_runs() {
                self.until = Some(now + TIDY);
            }

            // Nothing goes on by itself: the host waits for what comes first.
            let mut due: Option<Instant> = self.until;
            let mut by = |at: Instant| due = Some(due.map_or(at, |due: Instant| due.min(at)));
            if let Some(at) = self.crew_until {
                by(at);
            }
            for run in &self.desk.runs {
                if let Some(at) = run.script.due(now) {
                    by(at);
                }
            }
            for left in &self.left {
                by(left.due(now));
            }
            if let Some(at) = self.changes.as_ref().and_then(Changes::due) {
                by(at);
            }
            let wakes = self.rules.wake_at().map(|at| at.0);
            if let Some(at) = wakes.into_iter().chain(self.look_at).min() {
                // The system's wait counts no time that the machine sleeps, and the clock
                // of the wall may be set: the host looks again after a while.
                let left = at.saturating_sub(sys::passed()).max(0);
                let left = Duration::from_micros(left as u64);
                by(now + left.min(WALL));
            }
            if let Some(book) = &mut self.desk.book {
                book.rests();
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
            let changed = self.changes.as_ref().and_then(Changes::waits_for);
            let of_files = changed.is_some();
            waited.extend(changed);
            let mut readers: Vec<(usize, Reads)> = Vec::new();
            for (at, run) in self.desk.runs.iter().enumerate() {
                for from in run.script.reads() {
                    if let Some(file) = run.script.file_of(from, &stdin) {
                        waited.push(file);
                        readers.push((at, from));
                    }
                }
            }
            // The pipe of the source, where more waits to be told, stands before the
            // pipes that the runs write to.
            let told = self.says.as_ref().and_then(Says::waiting);
            let is_told = told.is_some();
            let scripts = self.desk.runs.iter().map(|run| &run.script);
            let to_programs = scripts.flat_map(|script| script.writes());
            let writes: Vec<BorrowedFd<'_>> = told.into_iter().chain(to_programs).collect();
            let ready = sys::wait_for(&waited, &writes, millis);
            let reads = waited.len();
            let can_be_told = is_told && ready[reads];
            drop(writes);
            drop(waited);
            if can_be_told && let Some(says) = &mut self.says {
                says.write();
                self.fail_what_was_not_told();
            }
            let ready = &ready[..reads];
            let first = 1 + usize::from(of_source) + usize::from(of_files);
            if of_files
                && ready[first - 1]
                && let Some(changes) = &mut self.changes
            {
                changes.is_told(now);
            }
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
                self.desk.runs[at].script.take(from, &stdin);
            }
        }
    }

    /// Whether the host reads the lines of the source. At a signal it takes no more
    /// events, and goes on reading a source that speaks the protocol: that says what
    /// became of the calls of deferred steps.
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
        // A source that speaks the protocol answers calls, and what it started and left
        // behind answers none. A plain source may be a shell that left its lines to
        // others, so its output ends where the last of them lets go of it.
        if self.speaks {
            source.program.ends_with_its_program();
        }
        let mut went = false;
        for _ in 0..LINES_A_PASS {
            if self.speaks {
                match source.program.message(&mut source.messages, self.limits) {
                    None => break,
                    Some(Next::Message(message)) => {
                        self.said_by_the_source(&source.watches, message, now);
                    }
                    // Such a line may say what became of a call.
                    Some(Next::Lost { head, failure }) => self.lost_a_line(&head, &failure, now),
                    Some(Next::Astray(why)) => {
                        self.goes_astray(&why, now);
                        return true;
                    }
                    Some(Next::Ended { short }) => {
                        if short {
                            let line = "the output of the source ended before the bytes of its last line had come: the line is passed over";
                            self.say_once("line short".to_owned(), line, now);
                        }
                        self.source_is_over(now);
                        return true;
                    }
                }
                went = true;
                continue;
            }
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
                    self.source_is_over(now);
                    return true;
                }
            };
            went = true;
            match self.fields_of(line.as_str()) {
                Ok(fields) => {
                    let mut rules: Vec<usize> = Vec::new();
                    for watch in &source.watches {
                        rules.extend(&watch.rules);
                    }
                    rules.sort_unstable();
                    rules.dedup();
                    // Every watch is of the one event that the lines are.
                    if let Some(of) = source.watches.first() {
                        let rules = (rules, None, false);
                        self.came(of.name.clone(), fields, None, rules, now);
                    }
                }
                Err(failure) => self.no_event(&failure, now),
            }
        }
        went
    }

    /// The output of the source has ended: no event is taken any more. A source
    /// that speaks the protocol says nothing of a call any more either, so each call
    /// that a run waits for fails. Its input stays open: what the rules answer to
    /// its last events is said still, for as long as it reads. Each run goes on until it
    /// has ended or waits for a time.
    fn source_is_over(&mut self, now: Instant) {
        self.over = true;
        if self.phase == Phase::Serving {
            self.phase = Phase::Draining;
        }
        let why = "the output of the source ended before it said what became of the call";
        for call in self.lost_calls(|_| true) {
            let failure = Failure::new(FailureCode::Refused, why);
            self.call_is_over(call, Reply::Failed(failure), now);
        }
        let why = "the output of the source ended before it gave the next element";
        for (_, who) in self.streams.lost(|_| true) {
            let failure = Failure::new(FailureCode::Refused, why);
            self.is_told(who, Reply::Failed(failure), now);
        }
        let time = self.time(&Came::End("as_they_wait"));
        self.rules.end(End::AsTheyWait, time);
        self.does_what_the_rules_say(now);
    }

    /// The source wrote a line of which nobody knows how many bytes follow it. What stands
    /// there may be what another person gave, and would be taken for lines of the source: so
    /// nothing more of it is read, and the source is told so by the end of its input.
    fn goes_astray(&mut self, why: &str, now: Instant) {
        let line = format!(
            "{}: {}. The source is taken as ended",
            protocol::ASTRAY,
            one_line(why)
        );
        self.say_once("line astray".to_owned(), &line, now);
        if let Some(says) = &mut self.says {
            says.close();
        }
        self.source_is_over(now);
    }

    /// The calls of the source that this names, in the order in which they were made.
    fn lost_calls(&self, lost: impl Fn(&Called) -> bool) -> Vec<i64> {
        let calls = self.calls.iter().filter(|(_, call)| lost(call));
        let mut numbers: Vec<i64> = calls.map(|(number, _)| *number).collect();
        numbers.sort_unstable();
        numbers
    }

    /// The input of the source was closed, by the host or by the source: a call
    /// whose line the pipe had not taken as a whole never came to the source, and
    /// fails, which its run is told in its next turn, and so does a stream of which the source
    /// was not asked for the next element. One that the pipe took may have been
    /// read, and is waited for.
    fn fail_what_was_not_told(&mut self) {
        let Some(says) = &self.says else {
            return;
        };
        if says.is_open() || self.calls.is_empty() && !self.streams.is_waited_for() {
            return;
        }
        let taken = says.taken();
        let why = "the source was not asked for the next element: its input was closed before it took the line";
        for (_, (run, asked)) in self.streams.lost(|upto| upto > taken) {
            if let Some(run) = self.desk.runs.iter_mut().find(|of| of.id == run) {
                run.asked.retain(|(_, of)| *of != asked);
                let failure = Failure::new(FailureCode::Refused, why);
                run.untold.push_back((asked, Reply::Failed(failure)));
            }
        }
        let why = "the source was not told the call: its input was closed before it took the line";
        for call in self.lost_calls(|call| call.upto > taken) {
            let Some(Called { run, number, .. }) = self.calls.remove(&call) else {
                continue;
            };
            if let Some(run) = self.desk.runs.iter_mut().find(|of| of.id == run) {
                let asked = Asked::Call(number);
                run.asked.retain(|(_, of)| *of != asked);
                let failure = Failure::new(FailureCode::Refused, why);
                run.untold.push_back((asked, Reply::Failed(failure)));
            }
        }
    }

    /// A line of a source that speaks the protocol was longer than a text may be, or no
    /// text. The call or the stream that its beginning names fails, and each that waits where
    /// the beginning does not say what the line is about.
    fn lost_a_line(&mut self, head: &str, failure: &Failure, now: Instant) {
        let mut streams = Vec::new();
        let lost: Vec<i64> = match protocol::about(head, self.limits) {
            About::Number(Number::Call(call)) => vec![call],
            About::Number(Number::Stream(stream)) => {
                if let Heard::For(who, _) = self.streams.heard(stream) {
                    streams.push((stream, who));
                }
                Vec::new()
            }
            About::Any => {
                streams = self.streams.lost(|_| true);
                self.lost_calls(|_| true)
            }
            About::Nothing => Vec::new(),
        };
        if lost.is_empty() && streams.is_empty() {
            self.no_event(failure, now);
        }
        for call in lost {
            let failure = protocol::lost("the source", failure);
            self.call_is_over(call, Reply::Failed(failure), now);
        }
        for (stream, who) in streams {
            // The source may go on with it, and is told that nobody takes what it gives.
            self.streams.closes(stream);
            self.closes_at_the_source(stream, now);
            let failure = protocol::lost("the source", failure);
            self.is_told(who, Reply::Failed(failure), now);
        }
    }

    /// A message of a source that speaks the protocol.
    fn said_by_the_source(&mut self, watches: &[Sourced], message: Message, now: Instant) {
        match protocol::said(message, self.limits) {
            Ok(Said::Event(event)) => self.event(watches, event, now),
            // An event that is answered by now is no matter: a cancel and an answer may
            // cross.
            Ok(Said::Cancel { event }) => {
                if self.rules.awaits_answer(&event) {
                    let time = self.time(&Came::Cancel(&event));
                    self.rules.cancel(&event, time);
                    self.does_what_the_rules_say(now);
                }
            }
            Ok(Said::Done {
                call,
                gives,
                pieces,
            }) => {
                // A time and bytes come as their text, and are that by what the pack says.
                let called = self.calls.get(&call);
                let schema = called.and_then(|called| self.host.gives(&called.action));
                let gives = protocol::came(schema, gives, pieces.as_deref());
                self.call_is_over(call, gives.map_or_else(Reply::Failed, Reply::Gave), now);
            }
            Ok(Said::Failed { call, failure }) => {
                self.call_is_over(call, Reply::Failed(failure), now);
            }
            Ok(Said::Element {
                stream,
                gives,
                pieces,
            }) => match self.streams.heard(stream) {
                Heard::For(who, fact) => {
                    let of = cotl_core::tools::fact_in(self.host, &fact).map(|(_, gives)| gives);
                    let element = protocol::element(&fact, of, gives, pieces.as_deref());
                    self.element_came(stream, who, element, now);
                }
                heard => self.is_for_nobody(&heard, now),
            },
            Ok(Said::NoMore { stream, failure }) => {
                match self.streams.ends(stream, asked_streams::end(failure)) {
                    (Heard::For(who, _), Some(how)) => self.is_told(who, how, now),
                    (Heard::Unasked, _) => {}
                    (heard, _) => self.is_for_nobody(&heard, now),
                }
            }
            Ok(Said::Hello { .. }) => {
                let line = "a line of the source is passed over: a `hello` is its first line alone";
                self.say_once("line hello".to_owned(), line, now);
            }
            // What became of the call, or the element, is more than a value may be here.
            Err(protocol::Passed {
                of_number: Some(number),
                why,
                ..
            }) => {
                let failure = Failure::new(FailureCode::Limit, format!("the source: {why}"));
                match number {
                    Number::Call(call) => self.call_is_over(call, Reply::Failed(failure), now),
                    Number::Stream(stream) => match self.streams.heard(stream) {
                        Heard::For(who, _) => self.element_came(stream, who, Err(failure), now),
                        heard => self.is_for_nobody(&heard, now),
                    },
                }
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
                        self.answer(&id, None, Judged::Refused, now);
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
                self.answer(id, None, Judged::Refused, now);
            }
            return;
        }
        let Some(of) = named.filter(|_| cotl_core::tools::of_source(self.host, &event.name)) else {
            let line = format!(
                "an event of the source is refused: `{}` is no event of its pack",
                one_line(&event.name)
            );
            self.say_once("event name".to_owned(), &line, now);
            if let Some(id) = &event.id {
                self.answer(id, None, Judged::Refused, now);
            }
            return;
        };
        // What the pack calls bytes and is no base64 would be a text to the rules.
        let fields = match &event.pieces {
            Some(pieces) => cotl_core::tools::event_with(of, event.fields, pieces),
            None => of.read_wire(event.fields),
        };
        let fields = match fields {
            Ok(fields) => fields,
            Err(failure) => {
                let name = &event.name;
                let line = format!(
                    "an event `{name}` of the source is refused: {}",
                    one_line(&failure.message)
                );
                self.say_once(format!("event bytes {name}"), &line, now);
                if let Some(id) = &event.id {
                    self.answer(id, None, Judged::Refused, now);
                }
                return;
            }
        };
        let mut rules: Vec<usize> = Vec::new();
        let mut asks: Vec<Value> = Vec::new();
        let mut is_of = |watch: &Sourced| {
            rules.extend(&watch.rules);
            asks.push(watch.asked.clone().unwrap_or(Value::None));
        };
        match &event.watches {
            None => {
                let of_name = watches.iter().filter(|watch| watch.name == event.name);
                of_name.for_each(is_of);
            }
            Some(numbers) => {
                for number in numbers {
                    let at = usize::try_from(*number)
                        .ok()
                        .and_then(|at| at.checked_sub(1));
                    let watch = at.and_then(|at| watches.get(at));
                    match watch.filter(|watch| watch.name == event.name) {
                        Some(watch) => is_of(watch),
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
        if of.takes_answers() && event.id.is_none() {
            let line = format!(
                "an event `{}` of the source takes an answer, and has no `event` by which it could be answered",
                event.name
            );
            self.say_once("event id".to_owned(), &line, now);
        }
        let nothing = !asks.is_empty() && asks.iter().all(|asked| matches!(asked, Value::None));
        let asks = (!nothing).then_some(asks);
        self.came(event.name, fields, event.id, (rules, asks, false), now);
    }

    /// Tells the rules which files have changed, where it is time to. Whether any has.
    fn look_at_the_files(&mut self, now: Instant) -> bool {
        if self.phase != Phase::Serving {
            self.changes = None;
        }
        let Some(changes) = &mut self.changes else {
            return false;
        };
        let came = changes.come(now, told::host);
        let of = |(set, paths): (usize, Vec<String>)| {
            let set = &changes.sets[set];
            (set.rules.clone(), set.asks.clone(), paths)
        };
        let came: Vec<_> = came.into_iter().map(of).collect();
        let any = !came.is_empty();
        for (rules, asks, paths) in came {
            let mut fields = Record::default();
            let time = Time::at(wall()).unwrap_or(Time::FIRST);
            fields.set("time".into(), Value::Time(time));
            let paths = paths.into_iter().map(Value::text).collect();
            fields.set("paths".into(), Value::list(paths));
            let rules = (rules, Some(asks), true);
            self.came(CHANGED.to_owned(), fields, None, rules, now);
        }
        any
    }

    /// Tells the rules an event, and does what comes of it. It is for these rules, which ask
    /// for this where any of them asks for something: each for one of them, or for all of them
    /// and for nothing else.
    fn came(
        &mut self,
        name: String,
        fields: Record,
        id: Option<Value>,
        (rules, asks, just): (Vec<usize>, Option<Vec<Value>>, bool),
        now: Instant,
    ) {
        let event = self.host.event_named(&name);
        let takes_answers = event.is_some_and(Event::takes_answers);
        let time = self.time(&Came::Event {
            name: &name,
            fields: &fields,
            asks,
            just,
            unawaited: id.is_none() && takes_answers,
            id: id.as_ref().filter(|_| takes_answers),
        });
        let came = Occurrence::new(name, fields)
            .awaited(id.is_some())
            .id(id.unwrap_or(Value::None))
            .for_rules(rules);
        // The name is one that the place has, since a rule names it or it was looked for.
        let _ = self.rules.event(came, time);
        self.does_what_the_rules_say(now);
    }

    /// Tells the rules the time, where something of theirs waits for it. Whether it did.
    fn look_at_the_time(&mut self, now: Instant) -> bool {
        if let Some(until) = self.until
            && until <= now
        {
            // The deferred steps have had their time: what is left of the runs is let go
            // where it stands.
            self.until = None;
            let time = self.time(&Came::End("at_once"));
            self.rules.end(End::AtOnce, time);
            self.does_what_the_rules_say(now);
            return true;
        }
        let passed = sys::passed();
        let is_due = self.rules.wake_at().is_some_and(|at| at.0 <= passed);
        // The clock of the wall may have been set since they were told.
        let told_at = self.told_at.passed.0;
        if is_due || passed.saturating_sub(told_at) >= WALL.as_micros() as i64 {
            let time = self.time(&Came::Time);
            self.rules.time_passed(time);
            self.does_what_the_rules_say(now);
        }
        is_due | self.look_again(now)
    }

    /// Lets every run that waits for a value look at it again, once in a while. Whether they
    /// did.
    fn look_again(&mut self, now: Instant) -> bool {
        let mut awaits = self.rules.awaits();
        if !awaits.any(|(_, of)| matches!(of, Awaited::Until(_))) {
            self.look_at = None;
            return false;
        }
        drop(awaits);
        let every = LOOK.as_micros() as i64;
        let next = self.told_at.passed.0.saturating_add(every);
        if sys::passed() < *self.look_at.get_or_insert(next) {
            return false;
        }
        let records = self.desk.book.is_some();
        let before: Option<Vec<_>> = records.then(|| self.rules.awaits().collect());
        let time = self.time(&Came::Look);
        self.look_at = Some(time.passed.0.saturating_add(every));
        self.rules.facts_changed(time);
        self.does_what_the_rules_say(now);
        // A `held` that begins to hold says nothing, and waits for something else by then.
        if let Some(before) = before
            && !self.rules.awaits().eq(before)
            && let Some(book) = &mut self.desk.book
        {
            book.brings();
        }
        true
    }

    /// Tells whoever looks after the rules something about one of them.
    fn says_of_a_rule(&self, rule: usize, text: &str, fields: Vec<(&str, Value)>) {
        let of = &self.files[self.desk.file_of[rule]].written;
        let line = self.rules.rules()[rule].head.line;
        told::at("rule", of, Some(line.into()), text, fields);
    }

    /// Does what the rules say, one after the other, a great many at the most, and tells
    /// them what is there by then of what they asked: before anything else comes to them, a
    /// step that took a while is done, as one that took no time is. Whether there was
    /// something.
    fn does_what_the_rules_say(&mut self, now: Instant) -> bool {
        for done in 0..SAID_A_PASS {
            // Rules that ask for one thing after another, each done at once, may not come
            // to rest for long: a signal is looked for here.
            if sys::stop_is_set() {
                return true;
            }
            let output = self.rules.next_output(&mut self.desk);
            // What the rules ask once nothing is assumed for what they read is not done.
            if self.has_missed() {
                self.places_missed(output);
                return true;
            }
            let Some(output) = output else {
                self.heard.1 = true;
                return done > 0;
            };
            self.heard.0 += 1;
            if let Some(book) = &mut self.desk.book {
                book.brings();
            }
            self.does(output, now);
        }
        true
    }

    /// Whether a use came for which nothing is assumed, where something is for others of its
    /// name: the host, which does nothing of what its runs do, ends then.
    fn has_missed(&mut self) -> bool {
        if self.dry && self.desk.missed.is_none() {
            let mut runs = self.desk.runs.iter_mut();
            self.desk.missed = runs.find_map(|run| Some((run.rule, run.script.missed.take()?)));
        }
        self.desk.missed.is_some()
    }

    /// Notes the step at which a run read the fact for which nothing is assumed: that of the
    /// failure with which the run ends, once what its deferred steps ask is refused. Where a
    /// condition read it, no run ends so, and the rule is its place.
    fn places_missed(&mut self, mut output: Option<Output>) {
        let Some(missed) = self.desk.missed.as_ref().map(|(_, missed)| missed.clone()) else {
            return;
        };
        for _ in 0..SAID_A_PASS {
            let now = now();
            match output {
                _ if missed.at.is_some() => return,
                Some(Output::Call { number, .. }) => {
                    self.rules.call_ended(number, Err(missed.clone()), now);
                }
                Some(Output::Next { number, .. }) => {
                    self.rules.next_element(number, Err(missed.clone()), now);
                }
                Some(Output::Ended {
                    how: Ended::Failed(failure),
                    ..
                }) if failure.message == missed.message => {
                    if let Some((_, missed)) = &mut self.desk.missed {
                        missed.at = failure.at;
                    }
                    return;
                }
                Some(_) => {}
                None => return,
            }
            output = self.rules.next_output(&mut self.desk);
        }
    }

    fn does(&mut self, output: Output, now: Instant) {
        match output {
            Output::Keep { file, state, .. } => {
                if let Some(folder) = &mut self.state {
                    folder.gives(&file, state);
                }
            }
            Output::Began {
                run,
                rule,
                event,
                goes_on,
                ..
            } => self.begins(run, rule, event, goes_on),
            Output::Call {
                number,
                run,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                if let Some(book) = &mut self.desk.book {
                    book.calls(number, &action, &args);
                }
                let Some(of) = self.desk.runs.iter().position(|of| of.id == run) else {
                    return;
                };
                let asked = Use {
                    number,
                    action,
                    args,
                    at,
                    deferred,
                };
                // The programs of the steps that were given up end first.
                if self.desk.runs[of].script.waits_for_the_dying() {
                    self.desk.runs[of].behind.push_back(asked);
                } else {
                    self.uses(of, asked, true, now);
                }
            }
            Output::Open {
                stream,
                run,
                fact,
                args,
                ..
            } => {
                if let Some(book) = &mut self.desk.book {
                    book.opens(stream, &fact, &args);
                }
                if let Some(at) = self.desk.runs.iter().position(|of| of.id == run) {
                    self.opens(at, stream, &fact, &args, now);
                }
            }
            Output::Next { number, stream, .. } => self.asks_a_stream(number, stream, now),
            Output::Close { stream, .. } => {
                if let Some(book) = &mut self.desk.book {
                    book.closes(stream);
                }
                let mut of_source = None;
                for run in &mut self.desk.runs {
                    if let Some(at) = run.streams.iter().position(|of| of.stream == stream) {
                        let closed = run.streams.remove(at);
                        run.script.close(closed.own);
                        of_source = closed.of_source;
                    }
                }
                if let Some(stream) = of_source
                    && self.streams.closes(stream)
                {
                    self.closes_at_the_source(stream, now);
                }
            }
            Output::Use {
                number, run, of, ..
            } => self.hands_over(number, run, of, now),
            Output::EndUse { number, .. } => {
                // As the programs of a step that is given up: each has the signal from the
                // system, or from here.
                let (signal, goes_on) = match (self.sent, self.phase) {
                    (Some(signal), _) => (signal, true),
                    (None, Phase::Ending(signal)) => (signal, false),
                    (None, _) => (sys::TERM, true),
                };
                let over = self
                    .crew
                    .as_mut()
                    .and_then(|crew| crew.end(number, signal, goes_on));
                if let Some(reply) = over {
                    let time = self.time(&Came::Time);
                    self.rules.use_ended(number, reply, time);
                }
            }
            Output::GiveUp { number, .. } => {
                if let Some(crew) = &mut self.crew
                    && crew.give_up(number)
                {
                    self.crew_until
                        .get_or_insert(now + GRACE + Duration::from_secs(1));
                    return;
                }
                if let Some(book) = &mut self.desk.book {
                    book.gives_up(number);
                }
                let is_it = |asked: &Asked| matches!(asked, Asked::Call(of) | Asked::Element(of, _) if *of == number);
                for run in &mut self.desk.runs {
                    run.untold.retain(|(asked, _)| !is_it(asked));
                    if let Some(at) = run.asked.iter().position(|(_, asked)| is_it(asked)) {
                        let (id, _) = run.asked.remove(at);
                        run.script.gives_up(id, self.sent);
                    }
                }
            }
            Output::Answer {
                event,
                name,
                number,
                answer,
                missed,
                ..
            } => {
                if let Some(book) = &mut self.desk.book {
                    book.answers(&event, number);
                }
                let of = self.host.event_named(&name);
                let mut pieces = Vec::new();
                // What is printed of a host that works its runs out has bytes as their text.
                let apart = self.bytes && !self.dry;
                let answer = answer.map(|answer| match of {
                    Some(of) if apart => cotl_core::tools::answer_with(of, &answer, &mut pieces),
                    Some(of) => of.answer_to_wire(&answer),
                    None => answer,
                });
                let answer = answer.as_ref().map(|answer| (answer, &pieces[..]));
                self.answer(&event, answer, Judged::ByRules(missed), now);
            }
            Output::Ended { run, rule, how, .. } => self.ended(run, rule, how),
            Output::ConditionFailed {
                rule,
                event,
                failure,
                ..
            } => {
                // A condition that fails does not hold, and the host says so.
                let what = format!("{rule} {}", failure.code.as_str());
                if self.said.is_new(what, now) {
                    let of = &self.files[self.desk.file_of[rule]].written;
                    let line = self.rules.rules()[rule].head.line;
                    Self::say_failed(of, line, &event, &failure);
                }
            }
            Output::LetGo {
                file, line, why, ..
            } => {
                let of = self.files.iter().find(|of| *of.known == *file);
                let of = of.map_or(&*file, |of| of.written.as_str());
                let why = one_line(&why);
                let text = format!("a run that waited is let go: {why}");
                let fields = vec![
                    ("ended", Value::text("let go")),
                    ("message", Value::text(&why)),
                ];
                told::at("run", of, line, &text, fields);
            }
            Output::Circles { rule, elements, .. } => {
                let Value::List(list) = &elements else { return };
                let shown = list.iter().take(5).map(crate::changes::written);
                let mut shown = shown.collect::<Vec<_>>().join(", ");
                if list.len() > 5 {
                    shown.push_str(&format!(" and {} more", list.len() - 5));
                }
                let text = format!(
                    "five runs were set off by {shown}, each by a change that came while the one before it went on: the rule may set itself off"
                );
                self.says_of_a_rule(rule, &text, vec![("elements", elements)]);
            }
            Output::Overfull { rule, most, .. } => {
                let text = format!(
                    "an event that waits for the end of a run lists {most} elements, as many as a list may have here: the others are passed over"
                );
                let most = i64::try_from(most).unwrap_or(i64::MAX);
                self.says_of_a_rule(rule, &text, vec![("most", Value::Int(most))]);
            }
            // What a later version of the rules says beside these is nothing to do.
            _ => {}
        }
    }

    /// A run of a rule begins, or goes on from where a host before this one left it.
    fn begins(&mut self, id: u64, rule: usize, event: Value, goes_on: bool) {
        let file = self.desk.file_of[rule];
        let script = self.script(file);
        if self.trace {
            let head = &self.rules.rules()[rule].head;
            let mut fields = vec![("rule", Value::text(&head.said))];
            let mut text = head.said.as_str();
            if goes_on {
                fields.push(("goes_on", Value::bool(true)));
                text = "a run that waited goes on";
            }
            let line = Some(i64::from(head.line));
            told::at("rule", &self.files[file].written, line, text, fields);
        }
        self.desk.runs.push(Working {
            id,
            rule,
            event,
            script,
            asked: Vec::new(),
            asks: 0,
            streams: Vec::new(),
            behind: VecDeque::new(),
            untold: VecDeque::new(),
        });
    }

    /// Does a use of an action, or begins it. What the runs set before it is in the folder
    /// by then, and what was held for the source is said. `at_once` says that the rules
    /// have asked for it just now.
    fn uses(&mut self, at: usize, asked: Use, at_once: bool, now: Instant) {
        self.keep(now);
        let Use {
            number,
            action,
            args,
            at: step,
            deferred,
        } = asked;
        let run = &mut self.desk.runs[at];
        run.asks += 1;
        let id = run.asks;
        match run.script.does_for_a_rule(id, action, args, step) {
            Did::Gave(reply) => self.is_there(at, Asked::Call(number), reply, at_once),
            Did::Waits => {
                run.asked.push((id, Asked::Call(number)));
                for (_, action, args) in run.script.asked_outside() {
                    let failed = self.ask_the_source(at, number, &action, &args, now);
                    if let Some(failure) = failed {
                        let asked = Asked::Call(number);
                        self.desk.runs[at].asked.retain(|(_, of)| *of != asked);
                        self.is_there(at, asked, Reply::Failed(failure), at_once);
                    }
                }
            }
            // What read the output has gone. The loop ends every run, this one among
            // them, and the call is given up with it. What a deferred step writes is let
            // go, and the step is done, so that the rest of its `defer` is done as well.
            Did::Broken => {
                self.broken = true;
                if deferred {
                    self.is_there(at, Asked::Call(number), let_go(), at_once);
                }
            }
        }
    }

    /// A run begins to go through a stream. One of the source is opened there, unless the host
    /// assumes its elements.
    fn opens(&mut self, at: usize, stream: u64, fact: &str, args: &[Value], now: Instant) {
        let of_source = cotl_core::tools::of_source(self.host, fact);
        let run = &mut self.desk.runs[at];
        run.asks += 1;
        let own = run.asks;
        let opened = match of_source {
            true => run.script.opens_as_assumed(own, fact, args),
            false => run.script.open(own, fact, args).map(|()| true),
        };
        let opened = match opened {
            Ok(true) => Ok(None),
            Ok(false) => self.opens_at_the_source(at, fact, args, now).map(Some),
            Err(failure) => Err(failure),
        };
        let (of_source, failed) = match opened {
            Ok(of_source) => (of_source, None),
            Err(failure) => (None, Some(failure)),
        };
        self.desk.runs[at].streams.push(GoesThrough {
            own,
            stream,
            of_source,
            failed,
        });
    }

    /// Opens a stream of the source: the number by which the source knows it. What the run set
    /// before it is in the folder by then, as before a call.
    fn opens_at_the_source(
        &mut self,
        at: usize,
        fact: &str,
        args: &[Value],
        now: Instant,
    ) -> Fallible<i64> {
        if self.over {
            return Err(self.gives_nothing_more(fact));
        }
        self.keep(now);
        let event = Some(&self.desk.runs[at].event).filter(|event| !matches!(event, Value::None));
        let params = cotl_core::tools::fact_in(self.host, fact).and_then(|(params, _)| params);
        let stream = self.streams.opens(fact);
        let line = protocol::open(stream, (fact, params), args, event, self.bytes, self.limits);
        let told = line.and_then(|line| match self.tell(&line, now) {
            true => Ok(stream),
            false => Err(Self::hears_nothing_more(fact)),
        });
        if told.is_err() {
            self.streams.closes(stream);
        }
        told
    }

    /// Asks the source for the next element of one of its streams, for this run. What is given
    /// is how the stream ended, where that is known without the source.
    fn asks_the_source(
        &mut self,
        stream: i64,
        who: (u64, Asked),
        now: Instant,
    ) -> Result<(), Reply> {
        if let Some(ended) = self.streams.has_ended(stream) {
            return Err(ended);
        }
        let fact = self.streams.fact(stream).unwrap_or_default().to_owned();
        let failure = if self.over {
            self.gives_nothing_more(&fact)
        } else {
            self.keep(now);
            match protocol::next(stream, self.limits) {
                Ok(line) if self.tell(&line, now) => {
                    let upto = self.says.as_ref().map_or(0, Says::said);
                    self.streams.waits(stream, who, upto);
                    return Ok(());
                }
                Ok(_) => Self::hears_nothing_more(&fact),
                Err(failure) => failure,
            }
        };
        self.streams.closes(stream);
        Err(Reply::Failed(failure))
    }

    /// Why a stream gives nothing once the output of the source has ended.
    fn gives_nothing_more(&self, fact: &str) -> Box<Failure> {
        debug_assert!(self.over, "the source may say more");
        Failure::new(
            FailureCode::Refused,
            format!("the output of the source has ended: it can give no element of `{fact}`"),
        )
    }

    /// Why a stream gives nothing once the source reads no more.
    fn hears_nothing_more(fact: &str) -> Box<Failure> {
        Failure::new(
            FailureCode::Refused,
            format!(
                "the source can be asked for no element of `{fact}`: it reads its input no more"
            ),
        )
    }

    /// Tells the source that one of its streams is not needed any more.
    fn closes_at_the_source(&mut self, stream: i64, now: Instant) {
        if self.over {
            return;
        }
        self.keep(now);
        if let Ok(line) = protocol::close(stream, self.limits) {
            self.tell(&line, now);
        }
    }

    /// The next element of a stream of the source came, or something that is none: then the
    /// stream is over, and the source is told so.
    fn element_came(
        &mut self,
        stream: i64,
        who: (u64, Asked),
        element: Fallible<Value>,
        now: Instant,
    ) {
        if element.is_err() && self.streams.closes(stream) {
            self.closes_at_the_source(stream, now);
        }
        self.is_told(who, element.map_or_else(Reply::Failed, Reply::Gave), now);
    }

    /// Tells a run what came of what it asked the source, where it still goes on.
    fn is_told(&mut self, (run, asked): (u64, Asked), reply: Reply, now: Instant) {
        if let Some(at) = self.desk.runs.iter().position(|of| of.id == run) {
            self.desk.runs[at].asked.retain(|(_, of)| *of != asked);
            self.is_done(at, asked, reply);
            self.does_what_the_rules_say(now);
        }
    }

    /// The source said something of a stream for which no run waits. What the source says of a
    /// stream and the end of it may cross on their way, so nothing is told of that.
    fn is_for_nobody(&mut self, heard: &Heard<(u64, Asked)>, now: Instant) {
        if let Some(why) = heard.why_it_is_passed_over() {
            let line = format!("a line of the source is passed over: {why}");
            self.say_once(format!("line stream {why}"), &line, now);
        }
    }

    /// The next element of a stream: one that is there is given at once, and one that is
    /// still to come is waited for with everything else.
    fn asks_a_stream(&mut self, number: u64, stream: u64, now: Instant) {
        let of = |run: &Working<'_>| run.streams.iter().position(|of| of.stream == stream);
        let mut runs = self.desk.runs.iter().enumerate();
        let Some((at, of)) = runs.find_map(|(at, run)| Some((at, of(run)?))) else {
            return;
        };
        let run = &mut self.desk.runs[at];
        let through = &mut run.streams[of];
        let own = through.own;
        let asked = Asked::Element(number, own);
        let reply = match (through.failed.take(), through.of_source) {
            (Some(failure), _) => Some(Reply::Failed(failure)),
            (None, None) => run.script.line(own),
            (None, Some(of_source)) => {
                let who = (run.id, asked);
                match self.asks_the_source(of_source, who, now) {
                    Err(reply) => Some(reply),
                    Ok(()) => {
                        let run = &mut self.desk.runs[at];
                        run.asks += 1;
                        run.asked.push((run.asks, asked));
                        return;
                    }
                }
            }
        };
        match reply {
            Some(reply) => self.is_there(at, asked, reply, true),
            None => {
                let run = &mut self.desk.runs[at];
                run.asks += 1;
                run.script.waits_for_a_line(run.asks, own);
                run.asked.push((run.asks, asked));
            }
        }
    }

    /// Something that a run asked is there without a wait, and the rules are told so before
    /// they say anything more: as of the same moment where they have just asked for it, and
    /// with a time of its own where it took a while.
    fn is_there(&mut self, at: usize, asked: Asked, reply: Reply, at_once: bool) {
        let since = sys::passed().saturating_sub(self.told_at.passed.0);
        if at_once && since < AT_ONCE.as_micros() as i64 {
            self.tells_the_rules(at, asked, reply, true);
        } else {
            self.is_done(at, asked, reply);
        }
    }

    /// Tells the rules what became of something that a run asked, with a time of its own.
    fn is_done(&mut self, at: usize, asked: Asked, reply: Reply) {
        self.tells_the_rules(at, asked, reply, false);
    }

    fn tells_the_rules(&mut self, at: usize, asked: Asked, reply: Reply, at_once: bool) {
        let time = |serving: &mut Self, came: &Came<'_>| {
            if !at_once {
                return serving.time(came);
            }
            if let Some(book) = &mut serving.desk.book {
                book.is_there(came);
            }
            serving.told_at
        };
        let run = &mut self.desk.runs[at];
        match asked {
            Asked::Call(number) => {
                let how = match reply {
                    Reply::Gave(gave) => Ok(gave),
                    Reply::Failed(failure) => Err(failure),
                    _ => Ok(Value::None),
                };
                let holds = self.state.is_some() && !run.script.holds_nothing();
                if self.state.is_some() {
                    self.rules.holds(run.id, holds);
                }
                let came = Came::Ended {
                    number,
                    how: &how,
                    holds,
                };
                let now = time(self, &came);
                self.rules.call_ended(number, how, now);
            }
            Asked::Element(number, own) => {
                let element = match reply {
                    Reply::Gave(element) => Ok(Some(element)),
                    Reply::Failed(failure) => Err(failure),
                    _ => Ok(None),
                };
                let of = run.streams.iter().find(|of| of.own == own);
                let stream = of.map_or(0, |of| of.stream);
                let is_over = !matches!(element, Ok(Some(_)));
                if is_over {
                    // The stream is over, and the rules do not close it.
                    run.streams.retain(|of| of.own != own);
                }
                let came = Came::Next {
                    stream,
                    next: &element,
                };
                let now = time(self, &came);
                if is_over && let Some(book) = &mut self.desk.book {
                    book.closes(stream);
                }
                self.rules.next_element(number, element, now);
            }
        }
    }

    /// Says to the source what the rules answered to an event. A host that works
    /// its runs out prints that line on its standard output, and says to the source
    /// that nothing was answered: so the source waits for nothing, and does what it
    /// does where no rule answers. The answer has the bytes with it that go behind its line.
    fn answer(
        &mut self,
        id: &Value,
        answer: Option<(&Record, &[Value])>,
        judged: Judged,
        now: Instant,
    ) {
        let (answer, pieces) = answer.map_or((None, &[][..]), |(of, pieces)| (Some(of), pieces));
        if self.dry {
            if let Ok(line) = protocol::answer(id, answer, judged, pieces, self.limits) {
                let mut out = io::stdout().lock();
                let printed = out.write_all(&line).and_then(|()| out.flush());
                // What read the output has gone: the host ends as PIPE would end it.
                self.broken |= printed.is_err();
            }
            let nothing = Judged::ByRules(Missed::default());
            if let Ok(line) = protocol::answer(id, None, nothing, &[], self.limits) {
                self.say(&line, now);
            }
            return;
        }
        let line = protocol::answer(id, answer, judged, pieces, self.limits);
        let line = line.or_else(|failure| {
            let line = format!(
                "an answer cannot be written, and nothing is answered: {}: {}",
                failure.code.as_str(),
                one_line(&failure.message)
            );
            self.say_once(format!("answer {}", failure.code.as_str()), &line, now);
            // The rule that gave it said something, and nobody hears it.
            let judged = match judged {
                Judged::ByRules(mut missed) => {
                    missed.failed += 1;
                    Judged::ByRules(missed)
                }
                Judged::Refused => judged,
            };
            protocol::answer(id, None, judged, &[], self.limits)
        });
        if let Ok(line) = line {
            self.say(&line, now);
        }
    }

    /// Says a line to the source, once what the runs set before it is in the folder
    /// (RFC 0019, "State"): while something is owed there, the line is held, and
    /// those after it behind it, until the folder is written. Whether the line was
    /// taken, which a line that is held counts as.
    fn say(&mut self, line: &[u8], now: Instant) -> bool {
        if self.says.is_none() {
            return false;
        }
        let owed = self.state.as_ref().is_some_and(State::owes);
        if owed || !self.held_ends.is_empty() {
            self.held.extend_from_slice(line);
            self.held_ends.push(self.held.len());
            return true;
        }
        self.tell(line, now)
    }

    /// Says a line to the source now. Whether it was taken: a source that does not
    /// read what it is told, so that more waits than a text of the place may be, is
    /// told nothing more, and reads the end of its input.
    fn tell(&mut self, line: &[u8], now: Instant) -> bool {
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

    /// The source is asked for one of its actions, as a call with a number, and the run
    /// waits for what the source says of it. Where it cannot be asked, this is why.
    fn ask_the_source(
        &mut self,
        at: usize,
        number: u64,
        action: &str,
        args: &Record,
        now: Instant,
    ) -> Option<Box<Failure>> {
        let run = &mut self.desk.runs[at];
        Some(if self.over {
            Failure::new(
                FailureCode::Refused,
                format!(
                    "the output of the source has ended: it can say nothing of a call of `{action}`"
                ),
            )
        } else {
            self.called += 1;
            let event = Some(&run.event).filter(|event| !matches!(event, Value::None));
            let run = run.id;
            let params = self.host.params(action);
            let of = (action, params);
            match protocol::call(self.called, of, args, event, self.bytes, self.limits) {
                Ok(line) if self.tell(&line, now) => {
                    let call = Called {
                        run,
                        number,
                        action: action.into(),
                        upto: self.says.as_ref().map_or(0, Says::said),
                    };
                    self.calls.insert(self.called, call);
                    return None;
                }
                Ok(_) => Failure::new(
                    FailureCode::Refused,
                    format!(
                        "the source can be told no call of `{action}`: it reads its input no more"
                    ),
                ),
                Err(failure) => failure,
            }
        })
    }

    /// The source said what became of a call. One that no run waits for is passed
    /// over. Of a call that the host made there is nothing to tell: its run was
    /// ended, or the source said it before. A call that the host never made is told.
    fn call_is_over(&mut self, call: i64, reply: Reply, now: Instant) {
        match self.calls.remove(&call) {
            Some(Called { run, number, .. }) => {
                self.is_told((run, Asked::Call(number)), reply, now);
            }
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
            match Record::from_json(line, self.limits) {
                Ok(fields) => return Ok(fields),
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
        if self.said.is_new(what, now) {
            told::host(line);
        }
    }

    /// Says that a run failed, or the condition of a rule: once for each line of
    /// the standard error, with what the source calls the event where it does.
    fn say_failed(file: &str, line: u32, event: &Value, failure: &Failure) {
        let message = one_line(&failure.message);
        let code = failure.code.as_str();
        let mut fields = Vec::new();
        if !matches!(event, Value::None) {
            fields.push(("event", event.clone()));
        }
        fields.push(("ended", Value::text("failed")));
        fields.push(("code", Value::text(code)));
        fields.push(("message", Value::text(&message)));
        fields.push(("by", Value::text(failure.by.as_str())));
        let about = failure.about.as_ref();
        fields.extend(about.map(|about| ("about", about.to_value())));
        let errors = kept_errors(failure).and_then(told::errors);
        fields.extend(errors.map(|errors| ("errors", errors)));
        let text = format!("failed: {code}: {message}");
        told::at("run", file, Some(i64::from(line)), &text, fields);
    }

    /// Hands a use of a call with `parallel` to a thread. What the run set before it is in the
    /// folder by then, as before an action.
    fn hands_over(&mut self, number: u64, run: u64, of: UseApart, now: Instant) {
        self.keep(now);
        let working = self.desk.runs.iter().find(|working| working.id == run);
        if let (Some(working), Some(crew)) = (working, &mut self.crew) {
            crew.hand(run, number, self.desk.file_of[working.rule], of);
        }
    }

    /// Takes what the threads tell of the uses that they have done: each run has what its use
    /// gave, and what the use made for a while. Whether something came.
    fn take_what_the_crew_tells(&mut self, now: Instant) -> bool {
        let Some(crew) = &mut self.crew else {
            return false;
        };
        let (told, broken) = crew.told();
        // The loop ends every run then, and those that wait for such a use hear of it so.
        self.broken |= broken;
        let went = !told.is_empty();
        for Told { run, reply, temps } in told {
            match self.desk.runs.iter_mut().find(|working| working.id == run) {
                Some(working) => {
                    working.script.takes_temps(temps);
                    if self.state.is_some() {
                        let holds = !working.script.holds_nothing();
                        self.rules.holds(run, holds);
                    }
                }
                None => crate::files::remove_temps(temps),
            }
            if let Some((number, reply)) = reply {
                let time = self.time(&Came::Time);
                self.rules.use_ended(number, reply, time);
                self.does_what_the_rules_say(now);
            }
        }
        went
    }

    /// Whether the host stays for uses that no run waits for any longer: they are being ended,
    /// and have a while for it.
    fn awaits_the_crew(&self, now: Instant) -> bool {
        self.crew.as_ref().is_some_and(Crew::is_busy)
            && self.crew_until.is_none_or(|until| now < until)
    }

    /// Waits for the threads of the uses that were ended at once, for a while, so that
    /// nothing is left of what they made. One more signal ends the wait.
    fn awaits_the_last_of_the_crew(&mut self) {
        let until = Instant::now() + GRACE + Duration::from_secs(1);
        while let Some(crew) = &mut self.crew {
            let (told, _) = crew.told();
            for Told { temps, .. } in told {
                crate::files::remove_temps(temps);
            }
            let left = until.saturating_duration_since(Instant::now());
            if !crew.is_busy() || left.is_zero() {
                break;
            }
            let millis = left.as_micros().div_ceil(1000) as u64;
            sys::wait(&[self.signals.fd()], Some(millis));
            if self.signals.came().iter().any(|taken| taken.ends) {
                break;
            }
        }
    }

    /// Writes what the runs set of the kept values, and those of them that wait, and then
    /// says to the source what was held back for it (RFC 0019, "State"). The folder is
    /// written once for all the turns since the last time: before a run uses an action,
    /// before the host says an answer, and before it waits. Where the folder cannot be
    /// written, the host has said so, and what was held is said all the same.
    fn keep(&mut self, now: Instant) {
        if let Some(state) = &mut self.state {
            state.written();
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

    /// Gives each run a turn, in the order in which they began: where an answer to
    /// something that it asked is there by now, the rules are told, and the run goes on.
    /// Whether one did.
    fn give_turns(&mut self, now: Instant) -> bool {
        let mut went = false;
        let mut at = 0;
        while let Some(run) = self.desk.runs.get_mut(at) {
            let id = run.id;
            run.script.looks_at_the_dying(now);
            while !self.desk.runs[at].script.waits_for_the_dying()
                && let Some(asked) = self.desk.runs[at].behind.pop_front()
            {
                self.uses(at, asked, false, now);
                went = true;
            }
            if let Some((asked, reply)) = self.desk.runs[at].untold.pop_front() {
                self.is_done(at, asked, reply);
                self.does_what_the_rules_say(now);
                went = true;
                at = self.desk.runs.partition_point(|run| run.id < id);
                continue;
            }
            let run = &mut self.desk.runs[at];
            if let Some((id, reply)) = run.script.ready(now)
                && let Some(of) = run.asked.iter().position(|(of, _)| *of == id)
            {
                let (_, asked) = run.asked.remove(of);
                self.is_done(at, asked, reply);
                went = true;
            }
            if went {
                self.does_what_the_rules_say(now);
            }
            // The run may have ended by that, and others before it.
            at = self.desk.runs.partition_point(|run| run.id <= id);
        }
        went
    }

    /// A run has ended: a failure is told, and what the run started and made for a while
    /// is on its way out. What the source says of a call of it from here on is passed
    /// over.
    fn ended(&mut self, id: u64, rule: usize, how: Ended) {
        let Some(at) = self.desk.runs.iter().position(|run| run.id == id) else {
            return;
        };
        let mut run = self.desk.runs.remove(at);
        self.calls.retain(|_, call| call.run != id);
        if let Ended::Failed(failure) = &how {
            let (file, line) = self.stands(rule, failure);
            Self::say_failed(file, line, &run.event, failure);
        }
        let mut left = run.script.leave();
        self.staying.append(&mut left.staying);
        if !left.gone(false) {
            self.left.push(left);
        }
    }

    /// Where a failure of a rule stands: the step that failed, or the rule where no step is
    /// known.
    fn stands<'f>(&'f self, rule: usize, failure: &'f Failure) -> (&'f str, u32) {
        let of = &self.files[self.desk.file_of[rule]];
        match &failure.at {
            Some(at) if *at.file == *of.known => (of.written.as_str(), at.line),
            Some(at) => (&*at.file, at.line),
            None => (of.written.as_str(), self.rules.rules()[rule].head.line),
        }
    }

    /// The host is asked to end: it takes no more events, no run waits its turn any
    /// more, and each run that goes on is ended, with its deferred steps, unless it is
    /// written down where it waits. The programs that the steps wait for have the signal:
    /// from the system, or sent on here where a process sent it to the host alone.
    fn end_runs(&mut self, signal: i32, by_a_process: bool, now: Instant) {
        self.phase = Phase::Ending(signal);
        self.sent = by_a_process.then_some(signal);
        self.until = Some(now + TIDY);
        if let Some(signal) = self.sent {
            // Those that a `restart` had ended already are told as well.
            for run in &mut self.desk.runs {
                run.script.tells_the_dying(signal);
            }
        }
        let time = self.time(&Came::End("with_defer"));
        self.rules.end(End::WaitingStand, time);
        self.does_what_the_rules_say(now);
    }

    /// A second signal: nothing more is done. What runs is ended at once, and the
    /// status is 128 and the number of the signal.
    fn end_at_once(&mut self, source: Option<Source>, signal: i32) -> u8 {
        self.lets_all_go(source);
        128u8.saturating_add(signal as u8)
    }

    /// Ends what runs, and the source, at once.
    fn lets_all_go(&mut self, source: Option<Source>) {
        self.time(&Came::End("at_once"));
        if let Some(book) = &mut self.desk.book {
            book.ends(sys::passed());
        }
        if let Some(crew) = &mut self.crew {
            crew.give_up_all();
        }
        for mut run in std::mem::take(&mut self.desk.runs) {
            let mut left = run.script.leave();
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
        self.awaits_the_last_of_the_crew();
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

    fn message(line: &str) -> Message {
        Message::of(line, Limits::default())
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
        let signals = Signals::quiet().expect("signals");
        let begins = super::now();
        let zone = Rc::new(Noted::new(Shows::System, false, begins.wall));
        let made = rules_of(
            &read,
            &host,
            (Some(&folder), false),
            0,
            &zone,
            begins,
            &mut NoFiles,
        );
        let Began { rules, state, .. } = made.unwrap_or_else(|_| panic!("the rules"));
        let sourced = sourced(&rules, &host);
        let (mut reader, writer) = io::pipe().expect("a pipe");
        sys::no_wait(reader.as_fd()).expect("no wait");
        let mut serving = Serving::of(&host, &read, rules, &signals, begins);
        serving.speaks = true;
        serving.says = Some(Says::new(writer, host.place().limits().text).expect("says"));
        serving.state = state;
        let writes = |serving: &Serving<'_>| serving.state.as_ref().map(State::writes);
        let owes = |serving: &Serving<'_>| serving.state.as_ref().is_some_and(State::owes);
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
        serving.said_by_the_source(&sourced, message(&job(1, false)), now);
        assert_eq!(
            heard(&mut serving),
            [r#"{"kind": "answer", "event": 1, "answer": "done", "with": {"count": 0}}"#]
        );
        assert_eq!(writes(&serving), Some(0));

        // Three events that came together: each rule sets and answers. Nothing is
        // said while the folder has not got what they set, also not the answer of
        // an event that set nothing and came after them.
        for id in 2..=4 {
            serving.said_by_the_source(&sourced, message(&job(id, true)), now);
        }
        serving.said_by_the_source(&sourced, message(&job(5, false)), now);
        assert!(heard(&mut serving).is_empty());
        assert!(owes(&serving));
        assert_eq!(writes(&serving), Some(0));
        // The folder is written once for them, and then the answers are said, in
        // the order in which they were given.
        serving.keep(now);
        assert_eq!(writes(&serving), Some(1));
        assert!(!owes(&serving));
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
        serving.said_by_the_source(&sourced, message(&job(6, true)), now);
        serving.said_by_the_source(
            &sourced,
            message(r#"{"kind": "event", "name": "beat", "fields": {}}"#),
            now,
        );
        assert_eq!(writes(&serving), Some(2));
        assert!(!owes(&serving));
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
        drop(crate::state::open_let_go(&folder).expect("the folder"));
        let begins = super::now();
        let zone = Rc::new(Noted::new(Shows::System, false, begins.wall));
        let made = rules_of(
            &read,
            &host,
            (Some(&folder), false),
            0,
            &zone,
            begins,
            &mut NoFiles,
        );
        let Began { rules, state, .. } = made.unwrap_or_else(|_| panic!("the rules"));
        let (mut reader, writer) = io::pipe().expect("a pipe");
        let mut serving = Serving::of(&host, &read, rules, &signals, begins);
        serving.speaks = true;
        serving.says = Some(Says::new(writer, host.place().limits().text).expect("says"));
        serving.state = state;
        serving.said_by_the_source(&sourced, message(&job(7, true)), now);
        serving.keep(now);
        drop(serving);
        let mut said = String::new();
        reader.read_to_string(&mut said).expect("read");
        assert_eq!(said.trim_end(), answer(7, 15));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn watches_that_a_source_cannot_be_told_refuse_it() {
        let watches = [Sourced {
            name: "http.get".to_owned(),
            asked: Some(Value::text("/health")),
            told: Some(Value::text("/health")),
            rules: Vec::new(),
        }];
        let limits = Limits::default();
        let line = r#"{"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}]}"#;
        let with_end = line.len() as u64 + 1;
        // A source that reads is told them in one line.
        let (mut reader, writer) = io::pipe().expect("a pipe");
        let mut says = Says::new(writer, with_end).expect("says");
        assert_eq!(tell_the_watches(&mut says, &watches, false, limits), Ok(()));
        drop(says);
        let mut heard = String::new();
        reader.read_to_string(&mut heard).expect("the line is read");
        assert_eq!(heard, format!("{line}\n"));
        // So is a line that is a byte more than may wait, as nothing waits before it.
        let (mut reader, writer) = io::pipe().expect("a pipe");
        let mut says = Says::new(writer, with_end - 1).expect("says");
        assert_eq!(tell_the_watches(&mut says, &watches, false, limits), Ok(()));
        drop(says);
        heard.clear();
        reader.read_to_string(&mut heard).expect("the line is read");
        assert_eq!(heard, format!("{line}\n"));
        // A line that is more than a text of the place cannot be written at all.
        let mut small = limits;
        small.text = 16;
        let (_reader, writer) = io::pipe().expect("a pipe");
        let mut says = Says::new(writer, with_end).expect("says");
        let Err(Unserved::Refused(why)) = tell_the_watches(&mut says, &watches, false, small)
        else {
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
        assert_eq!(tell_the_watches(&mut says, &watches, false, limits), Ok(()));
        assert!(!says.is_open());
    }

    #[test]
    fn a_message_is_told_on_one_line() {
        assert_eq!(one_line("a\nb\tc\u{1b}[0m"), "a\\nb\\tc\\u{1b}[0m");
    }
}
