//! A run of a script: the file is read, the words of the command line become the
//! arguments of its entry, the steps are done, and the run ends with a status (RFC
//! 0018, "The file", "The command line", "The run and its end").
//!
//! The host does one step at a time. What a step waits for, a program, a time or a
//! line, is kept in a list, and the host waits for all of the list at once: the first
//! thing that comes is answered. So the uses of a call side by side go on together,
//! and a signal is taken while anything is waited for. Before each thing that it does
//! without a wait, the host asks whether a signal has come, which costs the read of
//! one number.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use cotl_core::{
    ActionHead, Ahead, Code, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Limits,
    Loaded, Needs, Origin, Record, Reply, Run, Said, SaidPlace, Sent, SentFailure, Time, UseApart,
    Used, Value, Waiting, Zone, load, ops,
};
use cotl_std::Standard;

use crate::apart::{self, Again, Handed, Inbox, Report, Shared, Threads, Workers};
use crate::lines::Lines;
use crate::processes::Processes;
use crate::programs::{self, Asked, Errors, GRACE, How, Input, Job, To};
use crate::started::{self, HELD, Started};
use crate::state::State;
use crate::sys::{self, Signals};
use crate::told;
use crate::wire::{self, Frames, ToProcess};
use crate::words::{self, Words};
use crate::{Named, Told, files, host};

/// The options of `cotl run` that stand before the file.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Whether each call is printed on the standard error before it is done.
    pub trace: bool,
    /// The file of the place that the script is read and run at, in the place of
    /// `run`.
    pub place: Option<String>,
    /// Whether the run is worked out and not done: no action is used, each call is
    /// printed on the standard output, and no time is waited.
    pub dry: bool,
    /// What is assumed in such a run: the value that each use of an action gives, or
    /// that a fact is, by the name of the action or the fact.
    pub assume: Vec<(String, Value)>,
    /// How the uses of a call with `parallel` are done.
    pub parallel: Parallel,
}

/// How the uses of an action of the file by a call with `parallel` are done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Parallel {
    /// By threads of the host, one for each use that goes on at a time: each is a
    /// host of its own for the use that it does.
    #[default]
    Threads,
    /// By processes of the tool, as many: each is a host of its own likewise, with
    /// memory of its own, and one that ends by a fault fails its use and not the run.
    Processes,
    /// In the run, in turns, as the uses of a call with `concurrent` are.
    Turns,
}

impl Parallel {
    /// The way that a word of the command line names.
    pub fn named(word: &str) -> Option<Self> {
        match word {
            "threads" => Some(Self::Threads),
            "processes" => Some(Self::Processes),
            "turns" => Some(Self::Turns),
            _ => None,
        }
    }
}

/// The status of a run that failed without a status of its own.
const FAILED: u8 = 1;
/// The status of a script that did not start: an error of the file, or of the command
/// line.
const NOT_STARTED: u8 = 2;
/// How long the deferred steps have after a signal.
const TIDY: Duration = Duration::from_secs(15);
/// How often a `wait until` computes its value again: this host is not told when a
/// file or a variable changes.
const LOOK: Duration = Duration::from_millis(100);

/// The files of the disk, for a file that uses another: the path is taken from the
/// folder of the file that writes it, and a file is known by its whole path, by
/// whatever path it is reached.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

impl Disk {
    /// The name under which a file is known.
    pub fn known_as(path: &Path) -> String {
        let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        whole.to_string_lossy().into_owned()
    }
}

impl Files for Disk {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, String> {
        let wanted = Path::new(from).parent().unwrap_or(Path::new("")).join(path);
        let bytes = std::fs::read(&wanted).map_err(|error| error.to_string())?;
        let text = String::from_utf8(bytes).map_err(|_| "the file is not UTF-8".to_owned())?;
        Ok(Used {
            name: Self::known_as(&wanted),
            text,
        })
    }
}

/// The files of the disk, each kept as it was read. A thread that does uses apart
/// loads the files again, and is given the same texts, whatever the disk holds by
/// then.
#[derive(Debug, Default)]
struct Kept(Vec<((String, String), Used)>);

impl Files for Kept {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, String> {
        let used = Disk.used(from, path)?;
        self.0
            .push(((from.to_owned(), path.to_owned()), used.clone()));
        Ok(used)
    }
}

/// A finding as lines for a person: where it is and what it says, then its hint, the
/// nearest names and its fix.
pub fn shown(file: &str, finding: &Finding) -> String {
    let mut text = format!(
        "{file}:{}:{}: {} {}: {}",
        finding.start.line,
        finding.start.column,
        finding.level.as_str(),
        finding.code.as_str(),
        finding.message
    );
    if let Some(hint) = &finding.hint {
        text.push_str(&format!("\n    hint: {hint}"));
    }
    if !finding.nearest.is_empty() {
        text.push_str(&format!("\n    nearest: {}", finding.nearest.join(", ")));
    }
    match finding.fix.as_deref() {
        Some("") => text.push_str("\n    fix: take it away"),
        Some("\n") => text.push_str("\n    fix: a line feed"),
        Some(fix) => text.push_str(&format!("\n    fix: {fix}")),
        None => {}
    }
    text
}

/// The most bytes that the tool writes of one call or of one value, where it prints
/// what a file made. A value whose parts are held more than once may take more than
/// any memory to write, and a line of this length is read by nobody.
pub const WRITTEN: usize = 64 << 20;

/// `cotl run FILE [WORD …]`: runs a script, and gives the status that the tool ends
/// with.
///
/// A process has one run at a time. It may run one script after another, and the
/// signals of the process, with the pipe through which they wake a run, are those of
/// the run that goes on: two runs that went on side by side would take them from
/// each other.
pub fn run(options: Options, file: &str, words: &[String]) -> u8 {
    // A script says lines, whatever a host of rules of this process was told.
    crate::told::as_json(false);
    let text = match std::fs::read(file) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(_) => return not_started(&format!("cotl run: {file}: the file is not UTF-8")),
        },
        Err(error) => return not_started(&format!("cotl run: {file}: {error}")),
    };
    // Where the script is read: what its first line says, with what the command
    // line says (RFC 0017, "The language: a file that says its place").
    let said = cotl_core::said(&text);
    let named = match &said {
        None => options.place.clone(),
        Some(said) => match place_of_script(Path::new(file), said, options.place.as_deref()) {
            Ok(named) => named,
            Err(finding) => return not_started(&shown(file, &finding)),
        },
    };
    let mut place = None;
    let host = match &named {
        None => host(),
        Some(path) => {
            let read = std::fs::read_to_string(path).map_err(|error| error.to_string());
            match read.and_then(|text| Ok((crate::host_at(&text)?, text))) {
                Ok((host, text)) => {
                    place = Some(text);
                    host
                }
                // The file of a place that the line names is the script's to get
                // right, and the finding stands where the script names it.
                Err(error) => match said.as_ref().map(|said| &said.place) {
                    Some(SaidPlace::File(part)) => {
                        let message = format!(
                            "the file `{}` cannot be taken as a place: {error}",
                            part.text
                        );
                        return not_started(&shown(file, &part.error(Code::NotHere, message)));
                    }
                    _ => return not_started(&format!("cotl run: {path}: {error}")),
                },
            }
        }
    };
    // What is assumed is of a run that is worked out: in a run that is done it
    // would stand in the place of a fact of the machine.
    if !options.dry && !options.assume.is_empty() {
        return not_started("cotl run: what a run assumes is of a run that is worked out");
    }
    // A run that is worked out has a limit of units and of calls at every place.
    let host = if options.dry { host.worked_out() } else { host };
    for (name, _) in &options.assume {
        if !host.has(name) {
            return not_started(&format!(
                "cotl run: --assume {name}: the place `{}` has no action and no fact of that name",
                host.place().name()
            ));
        }
    }
    let known = Disk::known_as(Path::new(file));
    let mut kept = Kept::default();
    let loaded = match load(&known, &text, &host, &mut kept) {
        Ok(loaded) => loaded,
        Err(found) => {
            for finding in found.iter().filter(|finding| finding.is_error()) {
                tell(&shown(file, finding));
            }
            return NOT_STARTED;
        }
    };
    // The examples of the file are computed before anything is done, and one that
    // does not hold is an error of the file.
    let bad = loaded.examples(&text, &host, &Ahead(0));
    if !bad.is_empty() {
        for finding in &bad {
            tell(&shown(file, finding));
        }
        return NOT_STARTED;
    }
    // The name of the script in what is told of it: the last part of its path.
    let name = Path::new(file)
        .file_name()
        .map_or(file.to_owned(), |name| name.to_string_lossy().into_owned());
    let (head, entry, words) = match entry_of(&loaded, &name, words) {
        Ok(found) => found,
        Err(status) => return status,
    };
    let arguments = match words::arguments(head, words) {
        Words::Arguments(arguments) => arguments,
        Words::Help => {
            show(&words::usage(&name, entry, head));
            return 0;
        }
        Words::Wrong(why) => {
            return not_started(&format!(
                "{name}: {why}\n{}",
                words::usage(&name, entry, head).trim_end()
            ));
        }
    };
    let signals = match Signals::take() {
        Ok(signals) => signals,
        Err(error) => {
            return not_started(&format!("cotl run: the signals cannot be taken: {error}"));
        }
    };
    // The uses of a call with `parallel` are done by threads or by processes, as
    // many at a time as the call says and the place lets, whatever the machine has
    // of cores: a use that waits takes none, and the person wrote the number. A
    // run that is worked out does nothing, and one that is held to `units` or to
    // `calls` counts them in one run: neither hands a use over.
    let hands_over = options.parallel != Parallel::Turns && !options.dry && loaded.may_hand_out();
    let workers = hands_over.then(|| {
        let shared = Shared {
            trace: options.trace,
            file: file.to_owned(),
            known: known.clone(),
            text,
            used: kept.0,
            place,
        };
        match options.parallel {
            Parallel::Processes => Workers::Processes(Processes::new(shared)),
            _ => Workers::Threads(Threads::new(shared)),
        }
    });
    let mut script = Script::new(
        options,
        file,
        &known,
        &loaded,
        &host,
        &signals,
        working_folder(),
    );
    script.workers = workers;
    let ended = script.go(&loaded, &head.name, arguments);
    script.tidy();
    let status = script.status(ended);
    script.with_what_runs_on(status)
}

/// Writes a line on the standard error. Where nothing reads it, nothing is told, and
/// the host goes on to its end.
pub(crate) fn tell(line: &str) {
    let _ = writeln!(io::stderr().lock(), "{line}");
}

/// Writes on the standard output, in the same way.
fn show(text: &str) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

fn not_started(message: &str) -> u8 {
    tell(message);
    NOT_STARTED
}

/// The file of the place at which a script is read, or none for the place `run`:
/// what the line of the script says, with the `--place` of the command line. A script
/// is of the place `run` or of a place that has less, and names no pack and no lines.
fn place_of_script(
    file: &Path,
    said: &Said,
    place: Option<&str>,
) -> Result<Option<String>, Box<Finding>> {
    let told = Told {
        place: place.map(|path| Named::File(path.to_owned())),
        ..Told::default()
    };
    let both = crate::agreed(file, said, &told)?;
    let place = match both.place {
        Some(Named::File(path)) => Some(path),
        Some(Named::Name(name)) if name == crate::OF_SERVE => {
            let mut finding = said.place.part().error(
                Code::NotHere,
                "the file says the place `serve`, and `cotl run` reads a script at the place `run`",
            );
            finding.hint = Some("`cotl serve FILE` is the host of a file of rules".to_owned());
            return Err(Box::new(finding));
        }
        Some(Named::Name(name)) if name != crate::OF_RUN => {
            return Err(Box::new(crate::no_such_place(
                said,
                "`cotl run`",
                &[crate::OF_RUN],
            )));
        }
        _ => None,
    };
    if let Some(part) = said.packs.first().or(said.lines.as_ref()) {
        let mut finding = part.error(
            Code::NotHere,
            "a script is read at the place `run`, which has its own packs and no source",
        );
        finding.hint = Some("`cotl serve` is the host of a file of rules".to_owned());
        return Err(Box::new(finding));
    }
    Ok(place)
}

/// Says a line on the standard error for each program that this process was to end
/// and could not, since the system refused the signal, and gives how many they are.
fn say_what_runs_on(file: &str) -> usize {
    let run_on = programs::taken_run_on();
    for what in &run_on {
        tell(&format!(
            "{file}: refused: {what} runs on: the system does not let this host signal it"
        ));
    }
    run_on.len()
}

/// The entry of a script: `main`, or the action that the first word names. What is
/// given back is its head, the word that named it where one did, and the words that
/// are left for its arguments.
fn entry_of<'a, 'w>(
    loaded: &'a Loaded,
    name: &str,
    words: &'w [String],
) -> Result<(&'a ActionHead, Option<&'w str>, &'w [String]), u8> {
    if let Some(main) = loaded.heads().find(|head| head.name == "main") {
        return Ok((main, None, words));
    }
    let listing = || words::listing(name, loaded.heads());
    match words.split_first() {
        Some((first, rest)) => match loaded.heads().find(|head| head.name == *first) {
            Some(head) => Ok((head, Some(first.as_str()), rest)),
            None if first == "--help" => {
                show(&listing());
                Err(0)
            }
            None => {
                let mut told = String::new();
                for c in first.chars() {
                    if c.is_control() {
                        told.extend(c.escape_default());
                    } else {
                        told.push(c);
                    }
                }
                Err(not_started(&format!(
                    "{name}: no action is named `{told}`\n{}",
                    listing().trim_end()
                )))
            }
        },
        None => Err(not_started(listing().trim_end())),
    }
}

/// What is left of a run that has ended under a loop with many runs, on its way
/// out: the programs that it started and that end with it, and what `file.temp` made
/// for it without `keep`, which is removed once those programs have gone, as it is
/// at the end of a script.
#[derive(Debug)]
pub(crate) struct Left {
    /// The programs that were sent TERM and of which something still runs.
    going: Vec<Started>,
    /// When what still runs of them is sent KILL.
    kill_at: Instant,
    temps: Vec<PathBuf>,
    /// The programs that were started with `stay`: they run on, and the loop awaits
    /// each when it ends, so that the system lets go of it.
    pub(crate) staying: Vec<Started>,
}

impl Left {
    /// Whether nothing is left by now: the programs have gone, and what was made
    /// for a while is removed. At the time for it, or with `hurry`, what still runs
    /// is sent KILL.
    pub(crate) fn gone(&mut self, hurry: bool) -> bool {
        let kill = hurry || Instant::now() >= self.kill_at;
        for mut started in std::mem::take(&mut self.going) {
            if !started.has_left(kill) {
                self.going.push(started);
            } else if started.runs_on() {
                // The system refused its signal: it runs on, and the loop awaits it
                // when it ends, as it does one that stays.
                self.staying.push(started);
            }
        }
        if !self.going.is_empty() {
            return false;
        }
        for path in std::mem::take(&mut self.temps).into_iter().rev() {
            let _ = files::remove(&path.to_string_lossy(), true);
        }
        true
    }

    /// When the loop looks at it again at the latest.
    pub(crate) fn due(&self, now: Instant) -> Instant {
        self.kill_at.min(now + Started::LOOK)
    }
}

/// The zone in which a host shows a time: its fields, and its text. A script shows it
/// in UTC, which is the same on every machine (RFC 0018). The rules of
/// a host that stays show it in the zone of the system, in which their clock is read
/// (RFC 0019, "The place"). What is worked out, by an example or by `cotl try`, is in
/// UTC at either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shows {
    /// In UTC.
    Utc,
    /// In the zone of the system, as its own functions give it for each moment.
    System,
}

impl Zone for Shows {
    fn ahead(&self, at: Time) -> i32 {
        match self {
            Self::Utc => 0,
            Self::System => sys::ahead_at(at.micros().div_euclid(1_000_000)),
        }
    }
}

/// How a run ended.
#[derive(Debug)]
pub(crate) enum Ended {
    /// It is done, and gave this.
    Done(Value),
    Failed(Box<Failure>),
    /// At a signal, with its number: one that the host took, or PIPE where what read
    /// the script's output had gone.
    Signal(i32),
}

/// How far a run came when its host went on with it.
pub(crate) enum Came {
    /// To its end.
    Ended(Ended),
    /// To a wait: it has asked for what is answered later.
    Waits,
}

/// What an action did when it was used.
enum Did {
    /// It is done, and this is the answer.
    Gave(Reply),
    /// It goes on: its answer comes later.
    Waits,
    /// What read the script's output has gone: the run ends as PIPE would end it.
    Broken,
}

/// A use of an action of a pack that a step of the run asks for.
struct Wanted {
    /// The number that the run gave the call.
    id: u32,
    action: String,
    args: Record,
    /// The step that uses it.
    at: Origin,
    /// Whether it is one of a call with `parallel`.
    apart: bool,
    /// Whether a deferred step makes it.
    deferred: bool,
}

/// A time that the run waits for, with the answer that it gets then.
#[derive(Debug)]
struct Timer {
    id: u32,
    at: Instant,
    reply: Reply,
    /// For a `wait until`, when the limit of its step ends: it runs from when the
    /// step first asked.
    at_limit: Option<Instant>,
}

/// What a step waits for, beside the programs of a `proc.run` and a time.
#[derive(Debug)]
enum Waits {
    /// `proc.wait`: the end of a started program, by its place among those of the
    /// run.
    End {
        program: usize,
        ok: Vec<i64>,
        late_at: Option<Instant>,
    },
    /// `proc.stop`: the end of a started program and of what is in its group. At
    /// `kill_at` what still runs is sent KILL, and `killed` says that it was.
    Stop {
        program: usize,
        kill_at: Instant,
        killed: bool,
    },
    /// The next line of a stream.
    Line { stream: u32 },
    /// An action that this host does not do itself: the loop above it has asked the
    /// source of its events for it, and answers when the source has.
    Outside,
}

/// Something that the run asked and that is answered later.
#[derive(Debug)]
struct Ask {
    id: u32,
    waits: Waits,
}

/// Where the lines of a stream come from.
#[derive(Debug)]
enum Source {
    /// `file.lines`: the file, opened for this `for` and read as its lines are taken.
    File {
        file: std::fs::File,
        lines: Lines,
        path: String,
    },
    /// `script.lines`: the standard input. The host holds what was read of it for
    /// every `for`, so the next one goes on where this one left.
    Input,
    /// `proc.lines`: a started program, by its place among those of the run, which
    /// holds what was read of its output in the same way.
    Program(usize),
    /// What a run that is worked out assumes for a stream: its elements, of which
    /// the next is always there.
    Given(VecDeque<Value>),
}

/// Reads the next piece of a file into its lines. It is a function of its own for
/// its room: 64 KiB on the stack, and a frame of that size is touched page by page
/// each time that its function is entered. A line is asked for far more often than a
/// piece is read.
#[inline(never)]
fn read_more(file: &mut std::fs::File, lines: &mut Lines, path: &str) -> Fallible<()> {
    let mut room = [0u8; 65536];
    match file.read(&mut room) {
        Ok(0) => lines.end(),
        Ok(read) => lines.feed(&room[..read]),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
        Err(error) => {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("{path}: {error}"),
            ));
        }
    }
    Ok(())
}

/// Which action starts programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Starts {
    Run,
    Read,
    Start,
}

/// What can be read once a wait has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    Job(usize),
    Input,
    Program(usize),
    /// The file of a stream, by the stream's number: one that gives its bytes as
    /// something writes them, as a pipe with a name.
    File(u32),
}

/// The state of the host while a script runs.
pub(crate) struct Script<'a> {
    options: Options,
    /// The place and its packs.
    host: &'a Host,
    /// The file as the person wrote it, and the name under which it was loaded.
    file: &'a str,
    known: &'a str,
    path: PathBuf,
    cwd: PathBuf,
    limits: Limits,
    standard: Standard,
    /// Whether the script names `script.input` or `script.lines`: a program that is
    /// started without `input` has no standard input then.
    reads_input: bool,
    /// The text of the standard input, once it was read.
    input: Option<Fallible<Value>>,
    /// What was read of the standard input and not given as a line yet.
    stdin: Lines,
    /// The signals of the thread, which the loop that made this host took.
    signals: &'a Signals,
    /// Signals that end a run, taken where the run could not be ended: the loop of
    /// the host has them next.
    early: Vec<sys::Taken>,
    jobs: Vec<Job>,
    timers: Vec<Timer>,
    /// The programs that `proc.start` began, in the order in which they were. None is
    /// taken out before the run ends, so a place in this list names one program.
    started: Vec<Started>,
    asks: Vec<Ask>,
    /// Answers that are made already, for the next times that the run waits.
    answers: VecDeque<(u32, Reply)>,
    /// The streams that are open, each with the number that the run gave it.
    streams: Vec<(u32, Source)>,
    /// When the limit ends of the `wait until` that was just told to look again.
    looking_until: Option<Instant>,
    /// What `file.temp` made without `keep`, in the order in which it was made.
    temps: Vec<PathBuf>,
    /// The signal that ends the run, once one came, and when the deferred steps have
    /// had their time.
    ending: Option<(i32, Instant)>,
    /// The threads or the processes that do the uses of calls with `parallel`, where
    /// this host hands such uses over.
    workers: Option<Workers>,
    /// Whether this is the host of such a thread: the runs that it does are uses
    /// apart from the run of the script, and have nothing that is of that run.
    apart: bool,
    /// Whether a loop above this host has the signals and the waits: that of a
    /// host of rules, which has many runs going on, each with a host as this one.
    hosted: bool,
    /// Under such a loop, the actions that the run asked for and that this host
    /// does not do itself, until the loop takes them.
    outside: Vec<(u32, String, Record)>,
    /// The zone in which the run shows a time.
    zone: Shows,
    /// Under such a loop, the programs of steps that were given up, on their way
    /// out, and when what still runs of them is sent KILL.
    dying: Vec<Job>,
    kill_at: Option<Instant>,
    /// Under such a loop, whether the run is still to be told that it is ended:
    /// it is told once those programs have gone.
    untold: bool,
    /// Under such a loop, whether what read the output of the host has gone.
    broken: bool,
    /// The uses of actions of packs that threads do, by the numbers of what the run
    /// asked. One that the run waits for no longer is taken out, and what its thread
    /// tells of it then is let go.
    handed: Vec<u32>,
    /// Those of them whose thread has told how the use ended, while that answer
    /// waits for its turn. Where this loop ends the run first, the answer is let
    /// go: a run that its host ends awaits no action of a pack.
    reported: Vec<u32>,
    /// What deferred steps asked and the run awaits still, by the numbers of what
    /// it asked. A host that ends the run lets these go on: the run does the
    /// `defer` that it is at to its end (RFC 0017, "The language: steps").
    put_off: Vec<u32>,
    /// Where the host keeps: the kept values of its files, and its runs that wait.
    kept: Option<Rc<RefCell<State>>>,
    /// Under a loop with many runs, the number that the loop gave the run.
    number: u64,
    /// Whether the run began to wait for a time since the loop last asked: a
    /// `wait until` that looks again has not.
    began_to_wait: bool,
    /// Whether the run is written down where it waits, in the folder of the host.
    written: bool,
}

fn bad(message: String) -> Box<Failure> {
    Failure::new(FailureCode::BadArguments, message)
}

/// A text among the arguments of an action.
fn text<'r>(args: &'r Record, name: &str) -> Option<&'r str> {
    match args.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn flag(args: &Record, name: &str) -> bool {
    args.get_str(name).is_some_and(Value::holds)
}

/// A duration among the arguments: as one, or as its seconds.
fn duration(args: &Record, name: &str) -> Fallible<Option<Duration>> {
    let seconds = match args.get_str(name) {
        None | Some(Value::None) => return Ok(None),
        Some(Value::Duration(duration)) => duration.0 as f64 / 1e6,
        Some(Value::Int(seconds)) => *seconds as f64,
        Some(Value::Num(seconds)) => seconds.get(),
        Some(other) => {
            return Err(bad(format!(
                "`{name}` takes a duration, and this is {}",
                other.kind().with_article()
            )));
        }
    };
    // A time of nothing or less is no time, and one past what a clock holds is long.
    Ok(Some(Duration::from_secs_f64(seconds.clamp(0.0, 1e12))))
}

/// The statuses that are no failure: those of `ok`, or 0 alone.
fn statuses(args: &Record) -> Vec<i64> {
    let Some(Value::List(statuses)) = args.get_str("ok") else {
        return vec![0];
    };
    statuses
        .iter()
        .filter_map(|status| match status {
            Value::Int(status) => Some(*status),
            _ => None,
        })
        .collect()
}

/// A command: a list of texts that is not empty.
fn command(value: &Value, what: &str) -> Fallible<Vec<String>> {
    let Value::List(list) = value else {
        return Err(bad(format!("{what} is a list of texts")));
    };
    let mut words = Vec::with_capacity(list.len());
    for word in list.iter() {
        match word {
            Value::Text(word) if !word.as_str().contains('\0') => {
                words.push(word.as_str().to_owned())
            }
            Value::Text(_) => {
                return Err(bad(format!("an element of {what} holds a byte of zero")));
            }
            other => {
                return Err(bad(format!(
                    "an element of {what} is a text, and this is {}",
                    other.kind().with_article()
                )));
            }
        }
    }
    if words.is_empty() || words[0].is_empty() {
        return Err(bad(format!("{what} names no program")));
    }
    Ok(words)
}

/// The folder that the process works in, as the system gives it now.
pub(crate) fn working_folder() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

impl<'a> Script<'a> {
    fn new(
        options: Options,
        file: &'a str,
        known: &'a str,
        loaded: &Loaded,
        host: &'a Host,
        signals: &'a Signals,
        cwd: PathBuf,
    ) -> Self {
        let limits = host.place().limits();
        Self {
            options,
            host,
            file,
            known,
            path: PathBuf::from(known),
            standard: Standard::new(&cwd, limits),
            cwd,
            limits,
            reads_input: loaded
                .facts()
                .any(|fact| matches!(fact, "script.input" | "script.lines")),
            input: None,
            stdin: Lines::new(limits.text),
            signals,
            early: Vec::new(),
            jobs: Vec::new(),
            timers: Vec::new(),
            started: Vec::new(),
            asks: Vec::new(),
            answers: VecDeque::new(),
            streams: Vec::new(),
            looking_until: None,
            temps: Vec::new(),
            ending: None,
            workers: None,
            apart: false,
            hosted: false,
            outside: Vec::new(),
            zone: Shows::Utc,
            dying: Vec::new(),
            kill_at: None,
            untold: false,
            broken: false,
            handed: Vec::new(),
            reported: Vec::new(),
            put_off: Vec::new(),
            kept: None,
            number: 0,
            began_to_wait: false,
            written: false,
        }
    }

    /// The host of one run for a loop that has many: the loop has the signals and
    /// the waits, and gives this host its turns. Nothing that it does waits, but the
    /// steps of the run. A program that the run starts has no standard input. The
    /// loop asked the system for its folder once, and each run has it from the loop.
    pub(crate) fn hosted(
        trace: bool,
        file: &'a str,
        known: &'a str,
        loaded: &Loaded,
        host: &'a Host,
        signals: &'a Signals,
        folder: &Path,
    ) -> Self {
        let options = Options {
            trace,
            ..Options::default()
        };
        let cwd = folder.to_path_buf();
        let mut script = Self::new(options, file, known, loaded, host, signals, cwd);
        script.hosted = true;
        // The clock of such a host is that of the wall, and so is what its rules
        // show of a time (RFC 0019, "The place").
        script.zone = Shows::System;
        script
    }

    /// The host keeps: the kept values of the files are read and set there.
    pub(crate) fn keeps(mut self, state: Option<&Rc<RefCell<State>>>) -> Self {
        self.kept = state.cloned();
        self
    }

    /// Under a loop that works every run out and does nothing (`cotl serve --dry`):
    /// each call of the run is printed and gives `none`, no time is waited, and the
    /// steps of an `every` are done once.
    pub(crate) fn worked_out(mut self, dry: bool) -> Self {
        self.options.dry = dry;
        self
    }

    /// The number that the loop above gave the run of this host: the run is written
    /// down under it where it waits.
    pub(crate) fn numbered(mut self, number: u64) -> Self {
        self.number = number;
        self
    }

    /// The run waits no longer where it was written down: what was written of it is
    /// let go. A run that uses an action after that is lost with a host that is
    /// killed, as a run in the middle of its steps is.
    fn gone_on(&mut self) {
        if std::mem::take(&mut self.written)
            && let Some(state) = &self.kept
        {
            state.borrow_mut().goes_on(self.known, self.number);
        }
    }

    /// Whether the run is written down where it waits: it goes on when the host is
    /// started again.
    pub(crate) fn is_written(&self) -> bool {
        self.written
    }

    /// Whether the host holds nothing for the run that ends with the run: no program
    /// that the run started, and no file that it made for a while. Those are the
    /// host's, and nothing of the text says them.
    fn holds_nothing(&self) -> bool {
        self.started.is_empty() && self.temps.is_empty() && self.streams.is_empty()
    }

    /// After a turn of the run: where the run began to wait for a time in it, the
    /// run is written down, with the hashes of its files and the time at which its
    /// wait ends. `wall` is the time of the system now, in microseconds. A run that
    /// would make what is kept for its file more than the place keeps fails with
    /// `limit` where it would have waited (RFC 0017, "The language: limits"): then
    /// `true`, and the run has its next turn at once.
    pub(crate) fn write_down(&mut self, run: &Run, files: &Value, wall: i64) -> bool {
        if !std::mem::take(&mut self.began_to_wait) {
            return false;
        }
        // What was written of the wait before this one is no longer where the run is.
        self.gone_on();
        let Some(state) = self.kept.clone() else {
            return false;
        };
        // A run that is being ended waits in a deferred step, and is not kept.
        if self.ending.is_some() || !(self.waits_for_a_time() && self.holds_nothing()) {
            return false;
        }
        let [timer] = &self.timers[..] else {
            return false;
        };
        let Some(written) = run.written() else {
            return false;
        };
        let ends = timer.at_limit.unwrap_or(timer.at);
        let left = ends.saturating_duration_since(Instant::now());
        let left = i64::try_from(left.as_micros()).unwrap_or(i64::MAX);
        let mut whole = Record::default();
        whole.set("at".into(), Value::Int(wall.saturating_add(left)));
        whole.set("files".into(), files.clone());
        whole.set("run".into(), Value::Record(written));
        let kept = state
            .borrow_mut()
            .waits(self.known, self.number, Value::Record(whole));
        match kept {
            Ok(()) => {
                self.written = true;
                false
            }
            Err(failure) => {
                let timer = self.timers.remove(0);
                self.looking_until = None;
                self.answers.push_back((timer.id, Reply::Failed(failure)));
                true
            }
        }
    }

    /// Takes up a run that was made again from what a host wrote down: it waits as
    /// it waited, and its wait ends `left` from now. A `wait until` looks at once,
    /// since what it waits for may have come while no host ran, and its limit ends
    /// then. `false` where the run waits for nothing that a host answers.
    pub(crate) fn take_up(&mut self, run: &mut Run, left: Duration) -> bool {
        // A signal that ends the host sets a word, which a run that computes finds.
        run.stop_at(sys::stop_word());
        let now = Instant::now();
        let timer = match run.waits() {
            Some(Waiting::Time { id, .. }) => Timer {
                id,
                at: now + left,
                reply: Reply::Go,
                at_limit: None,
            },
            Some(Waiting::Until { id, .. }) => Timer {
                id,
                at: now,
                reply: Reply::Go,
                at_limit: Some(now + left),
            },
            None => return false,
        };
        self.timers.push(timer);
        true
    }

    /// The run that was taken up is written down again, under its number, as it
    /// was written: `false` where the place keeps less by now than the run is.
    pub(crate) fn written_again(&mut self, whole: Value) -> bool {
        let Some(state) = &self.kept else {
            return false;
        };
        let kept = state.borrow_mut().waits(self.known, self.number, whole);
        self.written = kept.is_ok();
        self.written
    }

    /// Begins a run under such a loop, and goes on with it up to its first wait.
    pub(crate) fn begin(&mut self, run: &mut Run) -> Came {
        // A signal that ends the host sets a word, which a run that computes finds.
        run.stop_at(sys::stop_word());
        let zone = self.zone;
        let needs = run.go(None, self, &zone);
        self.advance(run, needs)
    }

    /// A turn of the run under such a loop: where an answer to what it asked is
    /// there by now, the run goes on up to its next wait. Nothing where the run
    /// still waits.
    pub(crate) fn turn(&mut self, run: &mut Run, now: Instant) -> Option<Came> {
        if !self.dying.is_empty() {
            self.dying.retain_mut(|job| !job.has_ended());
            if self.kill_at.is_some_and(|at| now >= at) {
                for mut job in std::mem::take(&mut self.dying) {
                    job.kill();
                }
            }
        }
        if self.untold {
            // The deferred steps have their turn once the programs of the steps
            // have ended.
            if !self.dying.is_empty() {
                return None;
            }
            self.untold = false;
            let zone = self.zone;
            let needs = run.end(self, &zone);
            return Some(self.advance(run, needs));
        }
        let (id, reply) = self.ready(now)?;
        let zone = self.zone;
        let needs = run.go(Some((id, reply)), self, &zone);
        Some(self.advance(run, needs))
    }

    /// The loop ends the run: at a signal that ends the host, or because the rule
    /// of the run was set off again and its `mode` is `restart`. What the steps
    /// wait for is given up. The programs that they wait for are sent `signal`,
    /// where one is given, and have a while to end by it, after which what still
    /// runs is sent KILL; once they have gone, the run is told, and leaves its
    /// blocks with its deferred steps, which have until `until`. Nothing waits
    /// here: all of it comes to pass in the turns of the run. The run then ends as
    /// at the signal `as_signal`.
    pub(crate) fn stop(
        &mut self,
        run: &mut Run,
        signal: Option<i32>,
        as_signal: i32,
        until: Instant,
    ) {
        // A run that is ended is written down no longer.
        self.gone_on();
        if self.ending.is_some() {
            // The run is being ended already: the programs that it gave up before
            // have the signal too, where the system has not sent it to them. What
            // its deferred steps started since is none of them.
            if let Some(signal) = signal {
                for job in &self.dying {
                    job.signal(signal);
                }
            }
            return;
        }
        self.ending = Some((as_signal, until));
        if run.is_stopped() {
            self.give_up_what_was_asked(signal);
            return;
        }
        // What a deferred step asked goes on: the run does that `defer` to its
        // end, and the program that it waits for is not sent the signal.
        let kept = self.put_off_jobs();
        for mut job in std::mem::take(&mut self.jobs) {
            job.let_go_of_output();
            if let Some(signal) = signal {
                job.signal(signal);
            }
            self.dying.push(job);
        }
        self.jobs = kept;
        self.kill_at = Some(Instant::now() + GRACE);
        self.timers.clear();
        let put_off = &self.put_off;
        self.asks.retain(|ask| put_off.contains(&ask.id));
        // What was answered and not handed to the run yet is of things that the
        // run gives up here: handed on later, it would be an answer to nothing.
        self.answers.retain(|(id, _)| put_off.contains(id));
        self.untold = true;
    }

    /// A run that found the word of a signal itself leaves its blocks already, and
    /// is not ended once more: each thing that it had asked is answered as given
    /// up, and the run goes on to its end. The programs of its steps are on their
    /// way out from here, with `signal` where one is given.
    fn give_up_what_was_asked(&mut self, signal: Option<i32>) {
        let given_up = || {
            Reply::Failed(Failure::new(
                FailureCode::Limit,
                "the run is being ended by a signal",
            ))
        };
        for mut job in std::mem::take(&mut self.jobs) {
            job.let_go_of_output();
            if let Some(signal) = signal {
                job.signal(signal);
            }
            self.answers.push_back((job.id, given_up()));
            self.dying.push(job);
        }
        self.kill_at = Some(Instant::now() + GRACE);
        for timer in std::mem::take(&mut self.timers) {
            self.answers.push_back((timer.id, timer.reply));
        }
        for ask in std::mem::take(&mut self.asks) {
            let reply = match ask.waits {
                Waits::Line { stream } => {
                    self.streams.retain(|(number, _)| *number != stream);
                    Reply::Ended
                }
                Waits::End { .. } | Waits::Stop { .. } | Waits::Outside => given_up(),
            };
            self.answers.push_back((ask.id, reply));
        }
    }

    /// The deferred steps of a run that the loop is ending have no longer than
    /// until then.
    pub(crate) fn hurry(&mut self, until: Instant) {
        if let Some((_, at)) = &mut self.ending {
            *at = (*at).min(until);
        }
    }

    /// Whether the deferred steps of a run that the loop is ending have had their
    /// time.
    pub(crate) fn is_overdue(&self, now: Instant) -> bool {
        self.ending.is_some_and(|(_, until)| until <= now)
    }

    /// Whether what read the output of the host has gone, as this run found.
    pub(crate) fn is_broken(&self) -> bool {
        self.broken
    }

    /// Whether the run waits for a time alone: in a `wait`, a `wait until`, or the
    /// `held` or the `every` of its rule. A run that waits for a program goes on.
    pub(crate) fn waits_for_a_time(&self) -> bool {
        !self.untold
            && self.answers.is_empty()
            && self.jobs.is_empty()
            && self.asks.is_empty()
            && !self.timers.is_empty()
    }

    /// The run has ended under such a loop, or the loop lets it go where it stands:
    /// what is left of it, on its way out. The programs of its steps are ended at
    /// once, the programs that it started and that do not stay are sent TERM, and
    /// what it made for a while is removed once they have gone. Nothing waits here.
    pub(crate) fn leave(&mut self) -> Left {
        for mut job in std::mem::take(&mut self.jobs) {
            job.kill();
        }
        for mut job in std::mem::take(&mut self.dying) {
            job.kill();
        }
        self.timers.clear();
        self.asks.clear();
        self.answers.clear();
        self.put_off.clear();
        self.streams.clear();
        let _ = io::stdout().flush();
        let mut left = Left {
            going: Vec::new(),
            kill_at: Instant::now() + GRACE,
            temps: std::mem::take(&mut self.temps),
            staying: Vec::new(),
        };
        // The started programs, the latest first.
        for mut started in std::mem::take(&mut self.started).into_iter().rev() {
            if started.stay {
                started.unread();
                started.look();
                if started.has_ended() {
                    started.let_go();
                } else {
                    left.staying.push(started);
                }
            } else if !started.leave() {
                left.going.push(started);
            } else if started.runs_on() {
                left.staying.push(started);
            }
        }
        left.gone(false);
        left
    }

    /// Does the steps of the entry, to the end of the run.
    fn go(&mut self, loaded: &Loaded, entry: &str, arguments: Record) -> Ended {
        let Some(mut run) = loaded.start(entry, arguments) else {
            return Ended::Failed(Failure::new(
                FailureCode::NotThere,
                format!("the script has no action `{entry}`"),
            ));
        };
        if let Some(workers) = &self.workers {
            run.apart(workers.most());
        }
        self.drive(&mut run)
    }

    /// Does a use that the run of the script handed over, to its end, and says how
    /// it ended. Once this thread knows that the run is being ended, a use is ended
    /// before it begins.
    fn does_apart(&mut self, loaded: &Loaded, of: UseApart) -> apart::How {
        if let Some((signal, _)) = self.ending {
            return apart::How::Signal(signal);
        }
        let Some(mut run) = loaded.start_apart(of) else {
            let failure = Failure::new(
                FailureCode::Refused,
                "the files of the thread are not those of the run",
            );
            return apart::How::Failed(SentFailure::of(&failure));
        };
        let ended = self.drive(&mut run);
        self.tidy_use();
        match ended {
            Ended::Done(_) if run.has_stopped() => apart::How::Stopped,
            Ended::Done(gave) => apart::How::Gave(Sent::of(&gave)),
            Ended::Failed(failure) => apart::How::Failed(SentFailure::of(&failure)),
            Ended::Signal(signal) => apart::How::Signal(signal),
        }
    }

    /// Does an action of a pack that the run of the script handed over: one that is
    /// done at once.
    fn does_call(&mut self, action: &str, args: Sent) -> apart::How {
        if let Some((signal, _)) = self.ending {
            return apart::How::Signal(signal);
        }
        let did = match args.value() {
            Value::Record(args) => self.call(0, action, &args, true),
            _ => Did::Waits,
        };
        match did {
            Did::Gave(Reply::Gave(gave)) => apart::How::Gave(Sent::of(&gave)),
            Did::Gave(Reply::Failed(failure)) => apart::How::Failed(SentFailure::of(&failure)),
            // No action that is handed over waits or prints.
            _ => {
                self.tidy_use();
                let failure = Failure::new(
                    FailureCode::Refused,
                    format!("{action} is not done apart from the run"),
                );
                apart::How::Failed(SentFailure::of(&failure))
            }
        }
    }

    /// A use that this thread did has ended: nothing that it waited for is left.
    /// What it made for a while is the run's, which removes it at its end.
    fn tidy_use(&mut self) {
        for mut job in std::mem::take(&mut self.jobs) {
            job.kill();
        }
        self.timers.clear();
        self.asks.clear();
        self.answers.clear();
        self.put_off.clear();
        self.streams.clear();
        self.looking_until = None;
        let _ = io::stdout().flush();
    }

    /// Does the steps of a run, to its end.
    fn drive(&mut self, run: &mut Run) -> Ended {
        let zone = self.zone;
        // A signal that ends a run sets a word, which the run looks at while it
        // computes and asks its host for nothing.
        run.stop_at(sys::stop_word());
        let mut needs = run.go(None, self, &zone);
        loop {
            if let Came::Ended(ended) = self.advance(run, needs) {
                return ended;
            }
            needs = match self.wait() {
                Woke::Answer(id, reply) => run.go(Some((id, reply)), self, &zone),
                Woke::Signal(signal) => {
                    self.end(signal);
                    run.end(self, &zone)
                }
                // The deferred steps have had their time, or a second signal came:
                // the run is let go where it stands.
                Woke::GiveUp => return self.ended_at_a_signal(),
            };
        }
    }

    /// Goes on with a run from what it needs, one thing after another, each answered
    /// at once where it can be, until the run has ended or waits for an answer that
    /// is not there yet.
    fn advance(&mut self, run: &mut Run, mut needs: Needs) -> Came {
        let zone = self.zone;
        loop {
            // A run that asks its host for one thing after another, each answered
            // at once, never comes to a wait: a signal is looked for here as well.
            // One that came after the run had said how it ended ends nothing, unless
            // the run ended by the word of that signal. Where a loop above this
            // host has the signals, it looks for them between the turns of its runs.
            let over = matches!(needs, Needs::Done(_) | Needs::Failed(_) | Needs::Stopped);
            if self.hosted && self.ending.is_none() && run.is_stopped() {
                // The run found the word of a signal before the loop above took the
                // signal, and leaves its blocks already. What it had asked until
                // here is given up now, before a deferred step starts anything: so
                // what such a step starts is not taken for what was given up, when
                // the loop comes to end the run.
                self.ending = Some((sys::TERM, Instant::now() + TIDY));
                self.give_up_what_was_asked(None);
            }
            if !self.hosted && (!over || run.is_stopped()) {
                match self.interrupted(run.is_stopped()) {
                    None => {}
                    // A run that found the word leaves its blocks already, and is
                    // not ended once more: what its other uses had asked is given
                    // up, and answered.
                    Some(Woke::Signal(signal)) if over || run.is_stopped() => {
                        self.end_of_stopped(signal);
                    }
                    Some(Woke::Signal(signal)) => {
                        self.end(signal);
                        let ended = run.end(self, &zone);
                        match needs {
                            // A deferred step asked for what the host has in
                            // hand: the run does that `defer` to its end, and
                            // awaits the call still. The host does it now, and
                            // its answer has its turn with the others.
                            Needs::Call {
                                id,
                                action,
                                args,
                                at,
                                apart,
                                deferred: true,
                            } => {
                                let wanted = Wanted {
                                    id,
                                    action,
                                    args,
                                    at,
                                    apart,
                                    deferred: true,
                                };
                                match self.does(run, wanted) {
                                    Did::Gave(reply) => self.answers.push_back((id, reply)),
                                    Did::Waits => {}
                                    // Nobody reads what the step wrote: it is
                                    // let go, and the step is done.
                                    Did::Broken => self.answers.push_back((id, let_go())),
                                }
                            }
                            // A use that the run hands over, and that no thread
                            // has yet: the run awaits it as each use that a
                            // thread does. It is answered as a thread answers
                            // a use that it has not begun: ended with the run.
                            Needs::Use { id, .. } => {
                                self.answers.push_back((id, Reply::Ended));
                            }
                            _ => {}
                        }
                        needs = ended;
                        continue;
                    }
                    Some(_) => return Came::Ended(self.ended_at_a_signal()),
                }
            }
            // A run that does more than wait is no longer where it was written down:
            // what was written of it is let go before anything is done for the run,
            // so that a host which is killed after that does not do the steps a
            // second time.
            let waits = matches!(
                needs,
                Needs::Wait { .. } | Needs::Until { .. } | Needs::Answers
            );
            if !waits && self.written {
                self.gone_on();
                if let Some(state) = &self.kept {
                    state.borrow_mut().written();
                }
            }
            needs = match needs {
                Needs::Call {
                    id,
                    action,
                    args,
                    at,
                    apart,
                    deferred,
                } => {
                    let wanted = Wanted {
                        id,
                        action,
                        args,
                        at,
                        apart,
                        deferred,
                    };
                    match self.does(run, wanted) {
                        Did::Gave(reply) => run.go(Some((id, reply)), self, &zone),
                        Did::Waits => run.go(None, self, &zone),
                        // What read the output has gone, and the run is being
                        // ended already: what a deferred step writes is let go,
                        // and the step is done, so that the rest of its `defer`
                        // is done as well.
                        Did::Broken if deferred && self.ending.is_some() => {
                            self.broken = true;
                            run.go(Some((id, let_go())), self, &zone)
                        }
                        // Under a loop with many runs, the loop ends them all, as
                        // PIPE would: this one first, in its next turns.
                        Did::Broken if self.hosted && self.ending.is_some() => {
                            self.broken = true;
                            run.end(self, &zone)
                        }
                        Did::Broken if self.hosted => {
                            self.broken = true;
                            self.stop(run, Some(sys::PIPE), sys::PIPE, Instant::now() + TIDY);
                            // A deferred step wrote: the run awaits it still, and
                            // does that `defer` to its end.
                            if deferred {
                                self.answers.push_back((id, let_go()));
                            }
                            return Came::Waits;
                        }
                        Did::Broken => {
                            // The run ends as PIPE would end it, and the programs
                            // that its steps wait for are sent that signal: not
                            // the program that a deferred step waits for. Where a
                            // deferred step wrote, the run awaits it still, and
                            // does that `defer` to its end.
                            for job in &self.jobs {
                                if !self.put_off.contains(&job.id) {
                                    job.signal(sys::PIPE);
                                }
                            }
                            self.end(sys::PIPE);
                            if deferred {
                                self.answers.push_back((id, let_go()));
                            }
                            run.end(self, &zone)
                        }
                    }
                }
                // In a run that is worked out no time is waited: a wait counts as
                // passed, and a `wait until` whose value does not hold is at its limit.
                // The wait of a rule's `every` ends what is worked out: the steps
                // are done once (RFC 0017, a rule that is worked out). The block of
                // those steps is left by then, so nothing is put off still.
                Needs::Wait { again: true, .. } if self.options.dry => {
                    return Came::Ended(Ended::Done(Value::None));
                }
                Needs::Wait { id, .. } if self.options.dry => {
                    run.go(Some((id, Reply::Go)), self, &zone)
                }
                Needs::Until { id, .. } if self.options.dry => {
                    run.go(Some((id, Reply::AtLimit)), self, &zone)
                }
                Needs::Wait { id, time, .. } => {
                    let time = Duration::from_micros(u64::try_from(time.0).unwrap_or(0));
                    self.timers.push(Timer {
                        id,
                        at: Instant::now() + time,
                        reply: Reply::Go,
                        at_limit: None,
                    });
                    self.began_to_wait = true;
                    run.go(None, self, &zone)
                }
                Needs::Until { id, limit, again } => {
                    let now = Instant::now();
                    let limit = Duration::from_micros(u64::try_from(limit.0).unwrap_or(0));
                    let running = self.looking_until.take().filter(|_| again);
                    // A step that asks for the first time begins to wait: one that
                    // looks again waits as it did.
                    self.began_to_wait |= running.is_none();
                    let at_limit = running.unwrap_or(now + limit);
                    let (at, reply) = if at_limit <= now + LOOK {
                        (at_limit, Reply::AtLimit)
                    } else {
                        (now + LOOK, Reply::Go)
                    };
                    self.timers.push(Timer {
                        id,
                        at,
                        reply,
                        at_limit: Some(at_limit),
                    });
                    run.go(None, self, &zone)
                }
                Needs::Next { id, stream, opens } => {
                    let opened = match opens {
                        Some((fact, args)) => self.open(stream, &fact, &args),
                        None => Ok(()),
                    };
                    // A line that is there is given at once, and one that is still
                    // to come is waited for with everything else.
                    match opened.map(|()| self.line(stream)) {
                        Err(failure) => run.go(Some((id, Reply::Failed(failure))), self, &zone),
                        Ok(Some(reply)) => run.go(Some((id, reply)), self, &zone),
                        Ok(None) => {
                            self.asks.push(Ask {
                                id,
                                waits: Waits::Line { stream },
                            });
                            run.go(None, self, &zone)
                        }
                    }
                }
                Needs::Close { id, stream } => {
                    self.streams.retain(|(number, _)| *number != stream);
                    run.go(Some((id, Reply::Go)), self, &zone)
                }
                // A thread does the use, and its answer comes with the others.
                Needs::Use { id, of } => match &mut self.workers {
                    Some(workers) => {
                        workers.hand(id, Handed::Use(of));
                        run.go(None, self, &zone)
                    }
                    None => {
                        let failure = Failure::new(
                            FailureCode::Refused,
                            "this host does no use apart from the run",
                        );
                        run.go(Some((id, Reply::Failed(failure))), self, &zone)
                    }
                },
                Needs::Answers => return Came::Waits,
                Needs::Done(gave) => {
                    return Came::Ended(match self.ending {
                        Some(_) => self.ended_at_a_signal(),
                        None => Ended::Done(gave),
                    });
                }
                Needs::Failed(failure) => {
                    // A run that this loop ends hears of nothing that it did not ask:
                    // in a build that checks itself, such an answer is a fault here.
                    // Another failure with the code `refused` is none: the loop
                    // refuses a call that it cannot hand on, and so may a source.
                    debug_assert!(
                        self.ending.is_none() || failure.message != cotl_core::NOT_ASKED,
                        "the host answered a run that it was ending: {}",
                        failure.message
                    );
                    return Came::Ended(match self.ending {
                        Some(_) => self.ended_at_a_signal(),
                        None => Ended::Failed(failure),
                    });
                }
                Needs::Stopped => return Came::Ended(self.ended_at_a_signal()),
            };
        }
    }

    fn ended_at_a_signal(&self) -> Ended {
        Ended::Signal(self.ending.map_or(sys::TERM, |(signal, _)| signal))
    }

    /// Does what a step of the run asks for, or begins it. What a deferred step
    /// asks and is not answered at once is noted: a host that ends the run awaits
    /// it still, since the run does the `defer` that it is at to its end.
    fn does(&mut self, run: &Run, wanted: Wanted) -> Did {
        let Wanted {
            id,
            action,
            args,
            at,
            apart,
            deferred,
        } = wanted;
        // What the run set of its kept values is written before the action is
        // used: the order of a `set` and a call in the text is their order for a
        // host that is killed between them.
        if let Some(state) = &self.kept {
            state.borrow_mut().written();
        }
        if self.options.trace && !self.options.dry {
            self.trace(&at, &action, &args);
        }
        let did = if self.options.dry {
            self.would_call(&at, &action, &args)
        } else if self.apart && self.host.of_run(&action) {
            Did::Gave(Reply::Failed(of_run(&action)))
        } else if let Some(workers) = &mut self.workers
            && apart
            && !deferred
            && self.ending.is_none()
            && takes_a_while(&action)
        {
            // One of a call with `parallel`, which is done at once and may take a
            // while: a thread does it, so that the uses of the call are done at
            // the same time. What a deferred step asks is done here: a thread
            // that is told of the end of the run begins nothing after that.
            let args = Sent::of(&Value::Record(args));
            workers.hand(id, Handed::Call { action, args });
            self.handed.push(id);
            Did::Waits
        } else {
            // A use apart is one of several that go on side by side, and so is a
            // run among many.
            let beside = run.side_by_side() || self.apart || self.hosted;
            self.call(id, &action, &args, beside)
        };
        if deferred && matches!(did, Did::Waits) {
            self.put_off.push(id);
        }
        did
    }

    /// Takes the programs that deferred steps wait for out of those of the steps:
    /// they go on where the others are given up.
    fn put_off_jobs(&mut self) -> Vec<Job> {
        let put_off = &self.put_off;
        let (kept, others) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|job| put_off.contains(&job.id));
        self.jobs = others;
        kept
    }

    /// A signal ends the run: what the steps wait for is given up, and the deferred
    /// steps have their time once the programs of the steps have ended. What a
    /// deferred step asked goes on: the run does that `defer` to its end first.
    fn end(&mut self, signal: i32) {
        // Those that do uses end them, each as this loop ends the run.
        if let Some(workers) = &mut self.workers {
            workers.tell(signal);
        }
        let kept = self.put_off_jobs();
        self.give_up_jobs(false);
        self.jobs = kept;
        if self.ending.is_none() {
            self.ending = Some((signal, Instant::now() + TIDY));
        }
        self.timers.clear();
        let put_off = &self.put_off;
        self.asks.retain(|ask| put_off.contains(&ask.id));
        // What a thread does of an action of a pack is awaited no longer, and what
        // one has told of such an action is let go: the run that is ended has given
        // up what it asked, and takes no answer to it.
        self.handed.clear();
        let reported = std::mem::take(&mut self.reported);
        self.answers.retain(|(id, _)| !reported.contains(id));
    }

    /// The programs that the steps waited for are waited for no longer. Each has the
    /// signal that ends the run, from the system or sent on by the host, and has a
    /// while to end by it, as a program that is ended has after TERM: what still runs
    /// then is sent KILL. With `hurry`, and once a second signal comes, KILL is sent
    /// at once. What a deferred step starts is waited for anew.
    fn give_up_jobs(&mut self, hurry: bool) {
        for job in &mut self.jobs {
            job.let_go_of_output();
        }
        let kill_at = Instant::now() + GRACE;
        loop {
            self.jobs.retain_mut(|job| !job.has_ended());
            let left = kill_at.saturating_duration_since(Instant::now());
            if hurry || self.jobs.is_empty() || left.is_zero() {
                break;
            }
            // The end of a program wakes the wait through the signals.
            let millis = left.as_micros().div_ceil(1000) as u64;
            let _ = sys::wait(&[self.signals.fd()], Some(millis));
            let came = self.signals.came();
            let before = self.early.len();
            // What the host told a thread says that the run is being ended, which
            // is why the programs are given up: it is no signal more.
            let more = came.into_iter().filter(|taken| taken.ends && !taken.told);
            self.early.extend(more);
            if self.early.len() > before {
                // One more signal: it ends the deferred steps as well, which the
                // loop of the host sees at its next turn.
                break;
            }
        }
        for mut job in std::mem::take(&mut self.jobs) {
            job.kill();
        }
    }

    /// A signal that ends the run was taken inside a fact that waited, where the host
    /// cannot end the run: the fact fails, and the run ends by that failure.
    ///
    /// The signal is kept for the loop of the host, which has it next, and the fact
    /// fails as [`files::ended`] says.
    fn ended_inside(&mut self, taken: sys::Taken) -> Box<Failure> {
        self.early.push(taken);
        sys::stop_again();
        Failure::new(FailureCode::Limit, "the run is being ended by a signal")
    }

    /// A signal ends a run that found the word of the host itself. Such a run leaves
    /// its blocks, and awaits what its other uses side by side had asked: each of
    /// those things is given up here and answered at once, so that its use goes on
    /// and is ended in its turn, with its deferred steps.
    fn end_of_stopped(&mut self, signal: i32) {
        if let Some(workers) = &mut self.workers {
            workers.tell(signal);
        }
        if self.ending.is_none() {
            self.ending = Some((signal, Instant::now() + TIDY));
        }
        let given_up = || {
            Reply::Failed(Failure::new(
                FailureCode::Limit,
                "the run is being ended by a signal",
            ))
        };
        let jobs: Vec<u32> = self.jobs.iter().map(|job| job.id).collect();
        self.give_up_jobs(false);
        for id in jobs {
            self.answers.push_back((id, given_up()));
        }
        // An action of a pack that a thread does is given up as a program is: what
        // the thread tells of it later is let go.
        for id in std::mem::take(&mut self.handed) {
            self.answers.push_back((id, given_up()));
        }
        for timer in std::mem::take(&mut self.timers) {
            self.answers.push_back((timer.id, timer.reply));
        }
        for ask in std::mem::take(&mut self.asks) {
            let reply = match ask.waits {
                // The stream is over, for the run and for the host.
                Waits::Line { stream } => {
                    self.streams.retain(|(number, _)| *number != stream);
                    Reply::Ended
                }
                Waits::End { .. } | Waits::Stop { .. } | Waits::Outside => given_up(),
            };
            self.answers.push_back((ask.id, reply));
        }
    }

    /// Whether the run is to be ended here: a signal has come, or the deferred steps
    /// have had their time. `stopped` says that the run found the word of a signal
    /// itself.
    fn interrupted(&mut self, stopped: bool) -> Option<Woke> {
        if (sys::pending() || !self.early.is_empty())
            && let Some(woke) = self.taken(stopped)
        {
            return Some(woke);
        }
        let (_, until) = self.ending?;
        if until > Instant::now() {
            return None;
        }
        // The deferred steps have had their time. A program that one of them still
        // waits for is ended as one is at its `within`: TERM, and KILL after a while.
        for job in &self.jobs {
            job.signal(sys::TERM);
        }
        self.give_up_jobs(false);
        Some(Woke::GiveUp)
    }

    /// Takes the signals that have come. One that ends a run is sent on to the
    /// programs that the steps wait for, where a process sent it and the system has
    /// not sent it to them already. The first ends the run, and one after it ends the
    /// deferred steps at once. `stopped` says that the run found the word of a
    /// signal itself.
    fn taken(&mut self, stopped: bool) -> Option<Woke> {
        let mut came = std::mem::take(&mut self.early);
        came.extend(self.signals.came());
        // What the host told a thread, and what a thread told the loop, says that
        // the run is being ended. Where a signal says so as well, or this loop ends
        // its run already, that is nothing new; and it is said once.
        let known = self.ending.is_some() || came.iter().any(|taken| taken.ends && !taken.told);
        let mut said = known;
        came.retain(|taken| !taken.told || !std::mem::replace(&mut said, true));
        let mut ends = came.iter().filter(|taken| taken.ends);
        let first = *ends.next()?;
        let second = ends.next().is_some();
        if first.by_a_process {
            // The run does the `defer` that it is at to its end: the program that
            // a deferred step waits for is not sent the signal. One more signal
            // ends the deferred steps at once, and that program with them. A run
            // that found the word gives up what its deferred steps wait for with
            // the rest, so that program is sent the signal as the others are.
            for job in &self.jobs {
                if stopped || !self.put_off.contains(&job.id) {
                    job.signal(first.signal);
                }
            }
        }
        if self.ending.is_some() {
            return Some(Woke::GiveUp);
        }
        if second {
            self.give_up_jobs(true);
            self.end(first.signal);
            return Some(Woke::GiveUp);
        }
        Some(Woke::Signal(first.signal))
    }

    /// The value that a run that is worked out assumes for an action or a fact.
    fn assumed(&self, name: &str) -> Option<&Value> {
        let assumed = self.options.assume.iter().rev();
        assumed
            .clone()
            .find(|(of, _)| of == name)
            .map(|(_, value)| value)
    }

    /// A call of a run that is worked out: it is printed on the standard output as a
    /// file writes it, with its file and line, and gives what is assumed for its
    /// action, or `none`. `script.fail` fails as in a run, since it uses nothing, and
    /// so does every action that never gives, of whatever pack (RFC 0017, "Packs").
    fn would_call(&mut self, at: &Origin, action: &str, args: &Record) -> Did {
        // A run that is worked out ends, whatever its file makes: a call that is too
        // long to print fails with the limit that it passed.
        let Some(call) = self.host.written_most(action, args, WRITTEN) else {
            let failure = Failure::new(
                FailureCode::Limit,
                format!("the call takes more than {} MiB to write", WRITTEN >> 20),
            );
            return Did::Gave(Reply::Failed(failure));
        };
        let line = format!("{}:{}: {call}\n", self.told(&at.file), at.line);
        let mut out = io::stdout().lock();
        match out.write_all(line.as_bytes()).and_then(|()| out.flush()) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return Did::Broken,
            Err(error) => {
                let failure = files::io_failure(format!("the standard output: {error}"));
                return Did::Gave(Reply::Failed(failure));
            }
        }
        if action == "script.fail" {
            return Did::Gave(Reply::Failed(script_fail(args)));
        }
        if let Some(failure) = self.host.never_gives(action, args) {
            return Did::Gave(Reply::Failed(failure));
        }
        Did::Gave(Reply::Gave(
            self.assumed(action).cloned().unwrap_or(Value::None),
        ))
    }

    /// Whether a run that is worked out reads no standard input: at a terminal it
    /// would wait for a person who was asked for nothing.
    fn no_input(&self) -> bool {
        self.options.dry && io::stdin().is_terminal()
    }

    /// Begins a stream: the fact that gives it, with its arguments.
    fn open(&mut self, stream: u32, fact: &str, args: &[Value]) -> Fallible<()> {
        if self.apart && self.host.of_run(fact) {
            return Err(of_run(fact));
        }
        // In a run that is worked out, a stream that is assumed gives the elements
        // of the list that is assumed for it, and the lines of a program are none,
        // since no program is started.
        let given = match self.assumed(fact) {
            Some(Value::List(list)) => {
                Some((0..list.len()).filter_map(|at| list.get(at)).collect())
            }
            Some(other) => {
                return Err(Failure::new(
                    FailureCode::WrongKind,
                    format!(
                        "what is assumed for the stream `{fact}` is a list, and this is {}",
                        other.kind().with_article()
                    ),
                ));
            }
            None if self.options.dry && fact == "proc.lines" => Some(VecDeque::new()),
            None if fact == "script.lines" && self.no_input() => Some(VecDeque::new()),
            None => None,
        };
        if let Some(given) = given {
            self.streams.push((stream, Source::Given(given)));
            return Ok(());
        }
        let source = match (fact, args) {
            ("file.lines", [Value::Text(path)]) => Source::File {
                file: self.standard.open(path.as_str())?,
                lines: Lines::new(self.limits.text),
                path: path.as_str().to_owned(),
            },
            ("script.lines", []) => Source::Input,
            ("proc.lines", [program]) => match self.program(program) {
                Some(at) if self.started[at].is_read() => Source::Program(at),
                _ => {
                    return Err(Failure::new(
                        FailureCode::NotThere,
                        "proc.lines gives the lines of a program that proc.start began \
                         in this run with output=\"read\", and this is none",
                    ));
                }
            },
            _ => {
                return Err(Failure::new(
                    FailureCode::NotThere,
                    format!("this host has no stream `{fact}`"),
                ));
            }
        };
        self.streams.push((stream, source));
        Ok(())
    }

    /// The next line of a stream; that it has ended; a failure; or nothing, where
    /// the line is still to come.
    fn line(&mut self, stream: u32) -> Option<Reply> {
        let Some(at) = self
            .streams
            .iter()
            .position(|(number, _)| *number == stream)
        else {
            return Some(Reply::Ended);
        };
        let reply = match &mut self.streams[at].1 {
            Source::File { file, lines, path } => loop {
                if let Some(reply) = lines.next(path) {
                    break Some(reply);
                }
                // A file on a disk can always be read. One that has nothing yet, as
                // a pipe with a name, is waited for with everything else.
                let ready = sys::wait(&[file.as_fd()], Some(0));
                if !ready.is_ok_and(|ready| ready[0]) {
                    break None;
                }
                if let Err(failure) = read_more(file, lines, path) {
                    break Some(Reply::Failed(failure));
                }
            },
            Source::Input => self.stdin.next("the standard input"),
            Source::Program(program) => self.started[*program].line(),
            Source::Given(given) => Some(given.pop_front().map_or(Reply::Ended, Reply::Gave)),
        };
        // A stream whose end or whose failure was told is over.
        if matches!(reply, Some(Reply::Ended | Reply::Failed(_))) {
            self.streams.remove(at);
        }
        reply
    }

    /// The started program that a value names: what `proc.start` gave in this run,
    /// by its place among the programs of the run.
    fn program(&self, value: &Value) -> Option<usize> {
        let Value::Record(record) = value else {
            return None;
        };
        let Some(Value::Int(pid)) = record.get_str("pid") else {
            return None;
        };
        // The latest with that number: the system gives a number again once the
        // program that had it was awaited.
        self.started
            .iter()
            .rposition(|started| i64::from(started.pid) == *pid)
    }

    /// The started program of the argument `program`.
    fn program_of(&self, args: &Record) -> Fallible<usize> {
        args.get_str("program")
            .and_then(|program| self.program(program))
            .ok_or_else(started::not_started)
    }

    /// Prints a call on the standard error before it is done, with its file and
    /// line, as a file writes the call.
    fn trace(&self, at: &Origin, action: &str, args: &Record) {
        let written = self.host.written_most(action, args, WRITTEN);
        let call = written.unwrap_or_else(|| format!("{action} …"));
        let line = Some(i64::from(at.line));
        let fields = vec![("call", Value::text(&call))];
        told::at("call", self.told(&at.file), line, &call, fields);
    }

    /// The name of a file in what is told of it: the script as the person wrote it,
    /// and a file that it uses by its whole path.
    fn told<'f>(&self, file: &'f str) -> &'f str
    where
        'a: 'f,
    {
        if file == self.known { self.file } else { file }
    }

    /// Uses an action of a pack. `beside` says that a use of a call with `parallel`
    /// asks for it.
    fn call(&mut self, id: u32, action: &str, args: &Record, beside: bool) -> Did {
        let done = |done: Fallible<()>| match done {
            Ok(()) => Did::Gave(Reply::Gave(Value::None)),
            Err(failure) => Did::Gave(Reply::Failed(failure)),
        };
        let path = |name: &str| text(args, name).unwrap_or("");
        match action {
            "out.print" | "out.error" => self.print(action == "out.error", args),
            "script.fail" => Did::Gave(Reply::Failed(script_fail(args))),
            "file.write" => done(files::write(
                path("path"),
                path("text"),
                flag(args, "append"),
                text(args, "mode"),
            )),
            "file.copy" => done(files::copy(path("from"), path("to"))),
            "file.move" => done(files::rename(path("from"), path("to"))),
            "file.remove" => done(files::remove(path("path"), flag(args, "recursive"))),
            "file.mkdir" => done(files::mkdir(path("path"), text(args, "mode"))),
            "file.temp" => {
                let made = files::temp(
                    flag(args, "dir"),
                    text(args, "prefix").unwrap_or("cotl-"),
                    text(args, "under"),
                );
                match made {
                    Ok(path) => {
                        let told = path.to_string_lossy().into_owned();
                        if !flag(args, "keep") {
                            self.temps.push(path);
                        }
                        Did::Gave(Reply::Gave(Value::text(told)))
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.run" | "proc.read" => {
                let starts = if action == "proc.read" {
                    Starts::Read
                } else {
                    Starts::Run
                };
                let started = self.asked(starts, args, beside).and_then(|asked| {
                    // What the script has written so far stands before what the
                    // program writes.
                    let _ = io::stdout().flush();
                    Job::start(id, asked)
                });
                match started {
                    Ok(job) => {
                        self.jobs.push(job);
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.start" => {
                let started = self.how(Starts::Start, args, beside).and_then(|how| {
                    let _ = io::stdout().flush();
                    Started::start(&how, flag(args, "stay"), self.limits.text)
                });
                match started {
                    Ok(started) => {
                        let given = started.given();
                        self.started.push(started);
                        Did::Gave(Reply::Gave(given))
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.wait" => {
                let asked = self.program_of(args).and_then(|program| {
                    let within = duration(args, "within")?;
                    Ok((program, within.map(|within| Instant::now() + within)))
                });
                match asked {
                    Ok((program, late_at)) => {
                        // What the program wrote and no `for` took is let go, so
                        // that the program never waits for a reader.
                        self.started[program].drop_written();
                        self.asks.push(Ask {
                            id,
                            waits: Waits::End {
                                program,
                                ok: statuses(args),
                                late_at,
                            },
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.stop" => {
                let asked = self.program_of(args).and_then(|program| {
                    let signal = match text(args, "signal") {
                        None => sys::TERM,
                        Some(name) => sys::number(name)
                            .ok_or_else(|| bad("`signal` names no signal".to_owned()))?,
                    };
                    let within = duration(args, "within")?.unwrap_or(GRACE);
                    Ok((program, signal, Instant::now() + within))
                });
                match asked {
                    Ok((program, signal, kill_at)) => {
                        let started = &mut self.started[program];
                        started.drop_written();
                        if let Some(refused) = started.stop(signal) {
                            return Did::Gave(refused);
                        }
                        self.asks.push(Ask {
                            id,
                            waits: Waits::Stop {
                                program,
                                kill_at,
                                killed: false,
                            },
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            // An action of the source of a host of rules: the loop above asks the
            // source for it, and the run waits for what the source says.
            other if self.hosted && self.host.of_source(other) => {
                self.outside.push((id, other.to_owned(), args.clone()));
                self.asks.push(Ask {
                    id,
                    waits: Waits::Outside,
                });
                Did::Waits
            }
            other => Did::Gave(Reply::Failed(Failure::new(
                FailureCode::Refused,
                format!("{other} is not built in this host yet"),
            ))),
        }
    }

    /// The actions that the run asked for and that this host does not do itself,
    /// since the loop last took them: each with the number of what the run asked,
    /// its name and its arguments.
    pub(crate) fn asked_outside(&mut self) -> Vec<(u32, String, Record)> {
        std::mem::take(&mut self.outside)
    }

    /// The loop answers such an action. Nothing where the run awaits it no longer:
    /// it was ended, and the action was given up.
    pub(crate) fn answer_outside(&mut self, id: u32, reply: Reply) {
        let asked = |ask: &Ask| ask.id == id && matches!(ask.waits, Waits::Outside);
        if let Some(at) = self.asks.iter().position(asked) {
            self.asks.remove(at);
            self.answers.push_back((id, reply));
        }
    }

    /// `out.print` and `out.error`: the value as a text with values writes it, and
    /// then `end`.
    fn print(&mut self, to_errors: bool, args: &Record) -> Did {
        let mut written = String::new();
        let value = args.get_str("text").unwrap_or(&Value::None);
        if let Err(failure) = ops::show(value, &self.zone, &mut written) {
            return Did::Gave(Reply::Failed(failure));
        }
        written.push_str(text(args, "end").unwrap_or("\n"));
        let wrote = if to_errors {
            io::stderr().lock().write_all(written.as_bytes())
        } else {
            let mut out = io::stdout().lock();
            out.write_all(written.as_bytes()).and_then(|()| out.flush())
        };
        match wrote {
            Ok(()) => Did::Gave(Reply::Gave(Value::None)),
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Did::Broken,
            Err(error) => Did::Gave(Reply::Failed(files::io_failure(format!(
                "the standard {}: {error}",
                if to_errors { "error" } else { "output" }
            )))),
        }
    }

    /// What `proc.run` or `proc.read` was asked for, from its arguments.
    fn asked(&self, starts: Starts, args: &Record, beside: bool) -> Fallible<Asked> {
        Ok(Asked {
            how: self.how(starts, args, beside)?,
            ok: statuses(args),
            within: duration(args, "within")?,
            raw: flag(args, "raw"),
            limit: self.limits.text,
        })
    }

    /// How the programs of a step are started, from its arguments.
    fn how(&self, starts: Starts, args: &Record, beside: bool) -> Fallible<How> {
        let mut commands = vec![command(
            args.get_str("command").unwrap_or(&Value::None),
            "`command`",
        )?];
        if let Some(Value::List(pipe)) = args.get_str("pipe") {
            for after in pipe.iter() {
                commands.push(command(after, "a command of `pipe`")?);
            }
        }
        let mut env = Vec::new();
        if let Some(Value::Record(variables)) = args.get_str("env") {
            for (name, value) in variables.iter() {
                let name = name.as_str();
                if name.is_empty() || name.contains(['=', '\0']) {
                    return Err(bad(format!("`{name}` of `env` is no name of a variable")));
                }
                env.push((
                    name.to_owned(),
                    match value {
                        Value::None => None,
                        Value::Text(value) if !value.as_str().contains('\0') => {
                            Some(value.as_str().to_owned())
                        }
                        other => {
                            return Err(bad(format!(
                                "`{name}` of `env` takes a text or none, and this is {}: text(…) makes a text of it",
                                other.kind().with_article()
                            )));
                        }
                    },
                ));
            }
        }
        let output = match (text(args, "to"), text(args, "output")) {
            _ if starts == Starts::Read => To::Take,
            (Some(path), None) => To::File {
                path: PathBuf::from(path),
                append: flag(args, "append"),
            },
            (Some(_), Some(_)) => {
                return Err(bad(
                    "`to` stands in place of `output`: one of the two".to_owned()
                ));
            }
            (None, Some("drop")) => To::Drop,
            // The run takes it, line by line, with `proc.lines`.
            (None, Some("read")) if starts == Starts::Start => To::Take,
            (None, _) => To::Show,
        };
        Ok(How {
            folder: text(args, "folder").map_or_else(|| self.cwd.clone(), PathBuf::from),
            env,
            input: match text(args, "input") {
                Some(text) => Input::Text(text.to_owned()),
                // The script's own, for a program that is run and shown: unless
                // the script reads its input itself, and unless the program is one
                // of several that go on side by side.
                None if starts == Starts::Run && !self.reads_input && !beside => Input::Script,
                None => Input::None,
            },
            output,
            errors: match text(args, "errors") {
                Some("drop") => Errors::Drop,
                Some("output") => Errors::Output,
                Some("pipe") if commands.len() > 1 => Errors::Pipe,
                Some("pipe") => {
                    return Err(bad(
                        "`errors=\"pipe\"` sends what a program writes to its standard error into \
                         the program after it, and this step has no `pipe`"
                            .to_owned(),
                    ));
                }
                _ => Errors::Show,
            },
            mask: text(args, "mask").map(files::mask_of).transpose()?,
            commands,
        })
    }

    /// Waits for the first of the things that the run waits for.
    fn wait(&mut self) -> Woke {
        let stdin = io::stdin();
        loop {
            // What the threads tell comes before a signal is looked for: a use that
            // ended because what read the output had gone ends the run as well.
            self.take_reports();
            // A run that waits here has not found the word of a signal.
            if let Some(woke) = self.interrupted(false) {
                return woke;
            }
            let now = Instant::now();
            if let Some((id, reply)) = self.ready(now) {
                return Woke::Answer(id, reply);
            }
            let busy = self.workers.as_ref().is_some_and(Workers::is_busy);
            if self.awaits_nothing() && !busy {
                // The run waits, and nothing that this host knows of can answer it.
                return Woke::GiveUp;
            }
            let due = self.due(now);
            let millis = due.map(|due| {
                let left = due.saturating_duration_since(now);
                // A part of a millisecond is waited as a whole one, so that the time
                // has passed when the wait ends.
                (left.as_micros().div_ceil(1000)) as u64
            });
            let mut waited: Vec<BorrowedFd<'_>> = vec![self.signals.fd()];
            let mut readers = Vec::new();
            for from in self.reads() {
                if let Some(file) = self.file_of(from, &stdin) {
                    waited.push(file);
                    readers.push(from);
                }
            }
            // And what the processes that do uses tell.
            let links = waited.len();
            if let Some(workers) = &self.workers {
                waited.extend(workers.links());
            }
            let ready = sys::wait(&waited, millis).unwrap_or_else(|_| vec![false; waited.len()]);
            let signalled = ready[0];
            let told = ready[links..].to_vec();
            let ready: Vec<Reads> = readers
                .into_iter()
                .zip(&ready[1..links])
                .filter(|(_, ready)| **ready)
                .map(|(from, _)| from)
                .collect();
            if let Some(workers) = &mut self.workers {
                workers.read(&told);
            }
            for from in ready {
                self.take(from, &stdin);
            }
            if signalled {
                // The end of a program came through the same pipe: what came is
                // taken, and a signal that ends the run is kept for the next turn.
                let came = self.signals.came();
                self.early
                    .extend(came.into_iter().filter(|taken| taken.ends));
            }
        }
    }

    /// The answer to something that the run asked, where one is there by now: one
    /// that was made already, the end of the programs of a step, what a started
    /// program or a stream was asked for, or a time that has come.
    fn ready(&mut self, now: Instant) -> Option<(u32, Reply)> {
        let (id, reply) = self.next_ready(now)?;
        self.put_off.retain(|asked| *asked != id);
        Some((id, reply))
    }

    fn next_ready(&mut self, now: Instant) -> Option<(u32, Reply)> {
        if let Some((id, reply)) = self.answers.pop_front() {
            self.reported.retain(|told| *told != id);
            return Some((id, reply));
        }
        for at in 0..self.jobs.len() {
            if let Some(reply) = self.jobs[at].turn(now) {
                let job = self.jobs.remove(at);
                return Some((job.id, reply));
            }
        }
        for started in &mut self.started {
            started.look();
        }
        self.hold_few();
        for at in 0..self.asks.len() {
            if let Some(reply) = self.answer(at, now) {
                let ask = self.asks.remove(at);
                return Some((ask.id, reply));
            }
        }
        let at = self.timers.iter().position(|timer| timer.at <= now)?;
        let timer = self.timers.remove(at);
        if matches!(timer.reply, Reply::Go) {
            self.looking_until = timer.at_limit;
        }
        Some((timer.id, timer.reply))
    }

    /// Whether the run waits for nothing that this loop answers: no program, no
    /// time, and nothing that was asked of a started program or of a stream.
    fn awaits_nothing(&self) -> bool {
        self.jobs.is_empty() && self.timers.is_empty() && self.asks.is_empty()
    }

    /// When the host looks again at the latest, where nothing can be read before:
    /// the first of the times that it holds.
    pub(crate) fn due(&self, now: Instant) -> Option<Instant> {
        self.jobs
            .iter()
            .filter_map(Job::due)
            .chain(self.timers.iter().map(|timer| timer.at))
            .chain(self.asks.iter().filter_map(|ask| match &ask.waits {
                Waits::End { late_at, .. } => *late_at,
                Waits::Stop {
                    program,
                    kill_at,
                    killed,
                } => Some(self.started[*program].stopping_due(now, *kill_at, *killed)),
                Waits::Line { .. } | Waits::Outside => None,
            }))
            .chain(self.ending.map(|(_, until)| until))
            .chain(self.kill_at.filter(|_| !self.dying.is_empty()))
            .min()
    }

    /// What is read while the run waits: the output that a step takes, the standard
    /// input and the output of a started program where a `for` waits for a line of
    /// it, and the output of a started program that is let go as it comes.
    pub(crate) fn reads(&self) -> Vec<Reads> {
        let mut reads: Vec<Reads> = Vec::new();
        for at in 0..self.jobs.len() {
            reads.push(Reads::Job(at));
        }
        for ask in &self.asks {
            let Waits::Line { stream } = ask.waits else {
                continue;
            };
            let source = self.streams.iter().find(|(number, _)| *number == stream);
            let from = match source {
                Some((_, Source::Input)) => Reads::Input,
                Some((_, Source::Program(program))) => Reads::Program(*program),
                Some((_, Source::File { .. })) => Reads::File(stream),
                // What is given is never waited for.
                Some((_, Source::Given(_))) | None => continue,
            };
            if !reads.contains(&from) {
                reads.push(from);
            }
        }
        for (at, started) in self.started.iter().enumerate() {
            if started.drains() && !reads.contains(&Reads::Program(at)) {
                reads.push(Reads::Program(at));
            }
        }
        reads
    }

    /// The file to wait on for one of those, where there may be more of it.
    pub(crate) fn file_of<'s>(
        &'s self,
        from: Reads,
        stdin: &'s io::Stdin,
    ) -> Option<BorrowedFd<'s>> {
        match from {
            Reads::Job(at) => self.jobs[at].reads(),
            Reads::Input if self.stdin.has_ended() => None,
            Reads::Input => Some(stdin.as_fd()),
            Reads::Program(at) => self.started[at].reads(),
            Reads::File(stream) => self
                .streams
                .iter()
                .find_map(|(number, source)| match source {
                    Source::File { file, .. } if *number == stream => Some(file.as_fd()),
                    _ => None,
                }),
        }
    }

    /// Takes what one of those gives, once its file can be read.
    pub(crate) fn take(&mut self, from: Reads, stdin: &io::Stdin) {
        match from {
            Reads::Job(at) => self.jobs[at].read(),
            Reads::Input => self.read_input(stdin),
            Reads::Program(at) => self.started[at].read(),
            // The next turn asks the stream for its line, which reads.
            Reads::File(_) => {}
        }
    }

    /// The answer to something that was asked, where there is one by now.
    fn answer(&mut self, at: usize, now: Instant) -> Option<Reply> {
        match &mut self.asks[at].waits {
            Waits::End {
                program,
                ok,
                late_at,
            } => {
                let started = &self.started[*program];
                if started.has_ended() {
                    Some(started.outcome(ok))
                } else if late_at.is_some_and(|late_at| now >= late_at) {
                    // The program runs on.
                    Some(Reply::Failed(programs::late(started.name())))
                } else {
                    None
                }
            }
            Waits::Stop {
                program,
                kill_at,
                killed,
            } => self.started[*program].stopping(now, *kill_at, killed),
            Waits::Line { stream } => {
                let stream = *stream;
                self.line(stream)
            }
            // The loop above this host answers it.
            Waits::Outside => None,
        }
    }

    /// Past [`HELD`] started programs that have ended and are held, the oldest are
    /// let go.
    fn hold_few(&mut self) {
        let held = self
            .started
            .iter()
            .filter(|started| started.is_held())
            .count();
        let over = held.saturating_sub(HELD);
        let oldest = self.started.iter_mut().filter(|started| started.is_held());
        for started in oldest.take(over) {
            started.let_go();
        }
    }

    /// Reads what there is of the standard input, once it can be read.
    fn read_input(&mut self, stdin: &io::Stdin) {
        let mut room = [0u8; 65536];
        // With this much room the standard library keeps nothing back: what the
        // system gave is here, and the next wait asks the system again.
        match stdin.lock().read(&mut room) {
            Ok(0) => self.stdin.end(),
            Ok(read) => self.stdin.feed(&room[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => self.stdin.end(),
        }
    }

    /// What the threads have told: each use that one has done is answered, and what
    /// it made for a while is the run's from here.
    fn take_reports(&mut self) {
        let Some(workers) = &mut self.workers else {
            return;
        };
        for Report {
            id,
            how,
            temps,
            call,
            ..
        } in workers.reports()
        {
            self.temps.extend(temps);
            if call {
                // A use of an action of a pack that the run waits for no longer.
                let Some(at) = self.handed.iter().position(|handed| *handed == id) else {
                    continue;
                };
                if let apart::How::Signal(signal) = how {
                    // The thread knew that the run is being ended before this loop
                    // did, and has not begun the action. The run is ended next, and
                    // the action is given up with what else it asked: an action of
                    // a pack is never answered as ended.
                    self.met(signal);
                    continue;
                }
                self.handed.swap_remove(at);
                self.reported.push(id);
            }
            let reply = match how {
                apart::How::Gave(gave) => Reply::Gave(gave.value()),
                apart::How::Failed(failure) => Reply::Failed(failure.failure()),
                apart::How::Stopped => Reply::Stopped,
                apart::How::Signal(signal) => {
                    self.met(signal);
                    Reply::Ended
                }
            };
            self.answers.push_back((id, reply));
        }
    }

    /// A thread ended a use as the run is being ended. Where this loop does not
    /// end the run yet, the thread met what ends it first: what read the output of
    /// the script has gone. The run ends as that signal would end it, and the
    /// programs that the steps wait for are sent it: not the program that a
    /// deferred step waits for, which goes on.
    fn met(&mut self, signal: i32) {
        if self.ending.is_some() {
            return;
        }
        for job in &self.jobs {
            if !self.put_off.contains(&job.id) {
                job.signal(signal);
            }
        }
        self.early.push(sys::Taken {
            signal,
            by_a_process: false,
            ends: true,
            told: true,
        });
    }

    /// The run has ended, and threads may still do uses of it: at a second signal,
    /// and when the deferred steps have had their time. Each ends its use as this
    /// loop ended the run, and is waited for, for a while: what it made for a while
    /// is removed with the rest. One more signal ends the wait.
    fn await_workers(&mut self) {
        let until = Instant::now() + GRACE + Duration::from_secs(1);
        if let Some(workers) = &mut self.workers
            && workers.is_busy()
        {
            workers.give_up();
        }
        loop {
            self.take_reports();
            let busy = self.workers.as_ref().is_some_and(Workers::is_busy);
            let left = until.saturating_duration_since(Instant::now());
            if !busy || left.is_zero() {
                break;
            }
            let millis = left.as_micros().div_ceil(1000) as u64;
            let mut waited = vec![self.signals.fd()];
            if let Some(workers) = &self.workers {
                waited.extend(workers.links());
            }
            let ready = sys::wait(&waited, Some(millis)).unwrap_or_default();
            if let (Some(workers), Some(told)) = (&mut self.workers, ready.get(1..)) {
                let told = told.to_vec();
                workers.read(&told);
            }
            let came = self.signals.came();
            let more: Vec<sys::Taken> = came
                .into_iter()
                .filter(|taken| taken.ends && !taken.told)
                .collect();
            if !more.is_empty() {
                self.early.extend(more);
                break;
            }
        }
        self.answers.clear();
    }

    /// The run has ended: nothing that it started and nothing that it made for a
    /// while is left.
    fn tidy(&mut self) {
        self.await_workers();
        for mut job in std::mem::take(&mut self.jobs) {
            job.kill();
        }
        self.asks.clear();
        self.streams.clear();
        // The started programs, the latest first. A signal that would end a run
        // and comes now makes the rest short: what still runs is sent KILL.
        let mut hurry = !self.early.is_empty();
        for mut started in std::mem::take(&mut self.started).into_iter().rev() {
            if !started.stay {
                hurry = started.end(self.signals, hurry);
            }
        }
        for path in std::mem::take(&mut self.temps).into_iter().rev() {
            let _ = files::remove(&path.to_string_lossy(), true);
        }
        let _ = io::stdout().flush();
    }

    /// The status of a run that has ended and was tidied, with a line on the standard
    /// error for each program that the host was to end and could not, since the
    /// system refused the signal. A run that left such a program has not ended as
    /// done: where it would end with 0, it ends as failed.
    fn with_what_runs_on(&self, status: u8) -> u8 {
        if say_what_runs_on(self.file) > 0 && status == 0 {
            FAILED
        } else {
            status
        }
    }

    /// The status of a run that has ended, with the line for a failure on the
    /// standard error.
    fn status(&self, ended: Ended) -> u8 {
        let failure = match ended {
            Ended::Done(_) => return 0,
            // 128 and the signal's number, and nothing is printed.
            Ended::Signal(signal) => return 128u8.saturating_add(signal as u8),
            Ended::Failed(failure) => failure,
        };
        let field = |name: &str| match &failure.result {
            Value::Record(result) => result.get_str(name).cloned(),
            _ => None,
        };
        let (status, quiet) = match (field("exit_status"), field("signal")) {
            (Some(Value::Int(status)), _) if (1..=255).contains(&status) => (status as u8, false),
            (_, Some(Value::Text(name))) if failure.code.as_str() == "signal" => {
                match sys::number(name.as_str()) {
                    Some(signal) => (128u8.saturating_add(signal as u8), signal == sys::PIPE),
                    None => (FAILED, false),
                }
            }
            _ => (FAILED, false),
        };
        if !failure.message.is_empty() && !quiet {
            let mut line = String::new();
            if let Some(at) = &failure.at {
                line.push_str(&format!("{}:{}: ", self.told(&at.file), at.line));
            } else {
                line.push_str(&format!("{}: ", self.file));
            }
            line.push_str(&format!("{}: ", failure.code.as_str()));
            // The message stays one line, whatever a program or a file put into it.
            for c in failure.message.chars() {
                if c.is_control() {
                    line.extend(c.escape_default());
                } else {
                    line.push(c);
                }
            }
            tell(&line);
        }
        status
    }

    /// The text of the standard input, to its end: read at the first use, and kept.
    /// The lines that a `for` took before are not in it, and after it there are none.
    fn input(&mut self) -> Fallible<Value> {
        if let Some(read) = &self.input {
            return read.clone();
        }
        let limit = self.limits.text;
        let mut bytes = self.stdin.rest();
        let stdin = io::stdin();
        let given = loop {
            if bytes.len() as u64 > limit {
                break Err(Failure::new(
                    FailureCode::Limit,
                    format!("the standard input is longer than a text may be here, {limit} bytes"),
                ));
            }
            if self.stdin.has_ended() {
                break String::from_utf8(bytes).map(Value::text).map_err(|_| {
                    Failure::new(FailureCode::BadInput, "the standard input is not UTF-8")
                });
            }
            // The input is waited for together with the signals, so that a person
            // can end a script that waits for what they type.
            let waited = [self.signals.fd(), stdin.as_fd()];
            let ready = sys::wait(&waited, None).unwrap_or_else(|_| vec![false, true]);
            if ready[0] {
                let (came, word) = self.signals.came_with_word();
                let ends = came.into_iter().find(|taken| taken.ends);
                match ends {
                    Some(taken) if word => {
                        // What was read stays for whatever reads next.
                        self.stdin.feed(&bytes);
                        return Err(self.ended_inside(taken));
                    }
                    // The run had found the word of this signal and does its
                    // deferred steps, of which this reading is one: the signal ends
                    // nothing more, and is kept for the loop of the host.
                    Some(taken) => self.early.push(taken),
                    None => {}
                }
            }
            if ready[1] {
                let mut room = [0u8; 65536];
                match stdin.lock().read(&mut room) {
                    Ok(0) => self.stdin.end(),
                    Ok(read) => bytes.extend_from_slice(&room[..read]),
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(error) => {
                        break Err(Failure::new(
                            FailureCode::Refused,
                            format!("the standard input: {error}"),
                        ));
                    }
                }
            }
        };
        // Whatever it gave, the input is over: a `for` after this has no line.
        self.stdin.end();
        self.input = Some(given.clone());
        given
    }
}

/// The answer to a deferred step that wrote where what read the output of the
/// host has gone: what it wrote is let go, and the step is done. The run is being
/// ended as PIPE would end it, and does that `defer` to its end.
fn let_go() -> Reply {
    Reply::Gave(Value::None)
}

/// What a use apart is told where it comes to something that is of the run. The
/// reader refuses a file that could: this stands for what a host is handed otherwise.
fn of_run(name: &str) -> Box<Failure> {
    Failure::new(
        FailureCode::Refused,
        format!("`{name}` is of the run, and a use of a call with `parallel` is apart from it"),
    )
}

/// Whether an action of a pack is one that a thread does, where a call with
/// `parallel` uses it: one that is done at once and may take a while. One that waits
/// for a program is waited for by the loop, with every other, and one that takes no
/// time is done where it is asked.
fn takes_a_while(action: &str) -> bool {
    matches!(
        action,
        "file.write" | "file.copy" | "file.move" | "file.remove"
    )
}

/// The next use that a thread is handed. Until one comes the thread waits on its
/// signals, by which the loop of the host wakes it. A signal that ends the run is
/// kept: every use that comes after it is ended before it begins.
fn next_use(
    inbox: &Inbox,
    signals: &Signals,
    ending: &mut Option<(i32, Instant)>,
) -> (u32, Handed) {
    loop {
        let handed = inbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop_front();
        if let Some(handed) = handed {
            return handed;
        }
        let _ = sys::wait(&[signals.fd()], None);
        for taken in signals.came() {
            if taken.ends && ending.is_none() {
                *ending = Some((taken.signal, Instant::now() + TIDY));
            }
        }
    }
}

/// Does the uses that are handed over, one after another, apart from the run of the
/// script: a thread of the host does so, and so does a process of the tool. The files
/// are loaded here, as they were read when the script was loaded, and then each use
/// is done and `tell` says how it ended. This goes on for as long as the host lives,
/// or until it is handed the end.
pub(crate) fn serve(
    shared: &Shared,
    signals: Signals,
    inbox: &Inbox,
    tell: &mut dyn FnMut(Report),
) {
    signals.sit();
    let host = match &shared.place {
        None => Ok(host()),
        Some(place) => crate::host_at(place),
    };
    let loaded =
        host.and_then(
            |host| match load(&shared.known, &shared.text, &host, &mut Again(shared)) {
                Ok(loaded) => Ok((host, loaded)),
                Err(found) => Err(found
                    .iter()
                    .find(|finding| finding.is_error())
                    .map_or_else(String::new, |finding| finding.message.clone())),
            },
        );
    let (host, loaded) = match loaded {
        Ok(loaded) => loaded,
        // The files were loaded once, so this does not come to pass: every use
        // that is handed over fails with what was found.
        Err(why) => {
            let mut ending = None;
            loop {
                let (id, handed) = next_use(inbox, &signals, &mut ending);
                if matches!(handed, Handed::Quit) {
                    return;
                }
                let failure = Failure::new(
                    FailureCode::Refused,
                    format!("the files could not be loaded for a use apart: {why}"),
                );
                tell(Report {
                    thread: 0,
                    id,
                    how: apart::How::Failed(SentFailure::of(&failure)),
                    temps: Vec::new(),
                    call: matches!(handed, Handed::Call { .. }),
                });
            }
        }
    };
    let options = Options {
        trace: shared.trace,
        ..Options::default()
    };
    let mut script = Script::new(
        options,
        &shared.file,
        &shared.known,
        &loaded,
        &host,
        &signals,
        working_folder(),
    );
    script.apart = true;
    loop {
        let (id, handed) = next_use(inbox, &signals, &mut script.ending);
        let (how, call) = match handed {
            Handed::Use(of) => (script.does_apart(&loaded, of), false),
            Handed::Call { action, args } => (script.does_call(&action, args), true),
            Handed::Quit => return,
        };
        tell(Report {
            thread: 0,
            id,
            how,
            temps: std::mem::take(&mut script.temps),
            call,
        });
    }
}

/// `cotl run --serve`: a process that does uses for a host of this tool, which
/// started it with a socket as its standard input. It is no command for a person.
///
/// The first frame says what the process has of the run. After it a thread reads
/// what the host writes, so that the host is heard while a use is done: a use to do,
/// the word that the run is being ended, and that the host waits no longer. A
/// socket that has ended says that the host is gone: the use that goes on is ended
/// as at a signal, and the process ends.
pub fn serve_process() -> u8 {
    let link = io::stdin().as_fd().try_clone_to_owned();
    let Ok(mut link) = link.map(std::os::unix::net::UnixStream::from) else {
        return NOT_STARTED;
    };
    // A person who types the words has a terminal there, or a file, and would wait
    // for a frame that never comes.
    if link.peer_addr().is_err() {
        return not_started(
            "cotl run: --serve is what `cotl run` starts for itself, with a socket of its host as the standard input",
        );
    }
    let Ok(signals) = Signals::take() else {
        return NOT_STARTED;
    };
    let mut frames = Frames::default();
    let mut room = [0u8; 65536];
    let shared = loop {
        if let Some(frame) = frames.next() {
            match ToProcess::read(&frame) {
                Some(ToProcess::Shared(shared)) => break shared,
                _ => return NOT_STARTED,
            }
        }
        match link.read(&mut room) {
            Ok(0) => return NOT_STARTED,
            Ok(read) => frames.feed(&room[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return NOT_STARTED,
        }
    };
    let inbox: std::sync::Arc<Inbox> = std::sync::Arc::default();
    let Ok(mut heard) = link.try_clone() else {
        return NOT_STARTED;
    };
    let handed = inbox.clone();
    let reader = std::thread::Builder::new()
        .name("the host".to_owned())
        .spawn(move || {
            let hand = |id: u32, of: Handed| {
                handed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push_back((id, of));
                sys::nudge(0);
            };
            let mut room = [0u8; 65536];
            loop {
                while let Some(frame) = frames.next() {
                    match ToProcess::read(&frame) {
                        Some(ToProcess::Handed(id, of)) => hand(id, of),
                        Some(ToProcess::End(signal)) => sys::tell(0, signal),
                        Some(ToProcess::GiveUp) => sys::press(0, sys::TERM),
                        // What is no frame of the host is as a host that is gone.
                        Some(ToProcess::Shared(_)) | None => {
                            sys::press(0, sys::TERM);
                            return hand(0, Handed::Quit);
                        }
                    }
                }
                let gone = match heard.read(&mut room) {
                    Ok(0) => true,
                    Ok(read) => {
                        frames.feed(&room[..read]);
                        false
                    }
                    Err(error) => error.kind() != io::ErrorKind::Interrupted,
                };
                if gone {
                    sys::press(0, sys::TERM);
                    return hand(0, Handed::Quit);
                }
            }
        });
    if reader.is_err() {
        return NOT_STARTED;
    }
    // A report that cannot be written is one that nobody waits for: the host is
    // gone, which the thread that reads it hears.
    let mut tell = |report: Report| {
        let _ = wire::send(&mut link, &report.written());
    };
    serve(&shared, signals, &inbox, &mut tell);
    // A worker is a host of its own for its uses, and says such a line itself: the
    // status of the run is its host's, which is not told.
    say_what_runs_on(&shared.known);
    0
}

/// What ended a wait.
enum Woke {
    Answer(u32, Reply),
    Signal(i32),
    GiveUp,
}

/// `script.fail`: it always fails, with the message and the status that it is given.
fn script_fail(args: &Record) -> Box<Failure> {
    let status = match args.get_str("status") {
        None | Some(Value::None) => 1,
        Some(Value::Int(status)) if (1..=255).contains(status) => *status,
        Some(_) => return bad("`status` is a whole number from 1 to 255".to_owned()),
    };
    let mut failure = Failure::new(FailureCode::Failed, text(args, "message").unwrap_or(""));
    let mut result = Record::default();
    result.set("exit_status".into(), Value::Int(status));
    failure.result = Value::Record(result);
    failure.is_final = true;
    failure
}

/// `proc.which(name)`: the path of the program that a command with that name would
/// start, or none.
fn which(name: &str) -> Value {
    use std::os::unix::fs::PermissionsExt;
    let runs = |path: &Path| {
        std::fs::metadata(path)
            .is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
    };
    if name.is_empty() {
        return Value::None;
    }
    if name.contains('/') {
        return if runs(Path::new(name)) {
            Value::text(name)
        } else {
            Value::None
        };
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&folders)
        .map(|folder| folder.join(name))
        .find(|path| runs(path))
        .and_then(|path| path.into_os_string().into_string().ok())
        .map_or(Value::None, Value::text)
}

impl Facts for Script<'_> {
    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        self.kept.as_ref()?.borrow().kept(file, name)
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        self.kept.as_ref()?.borrow().kept_past(file, name)
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        match &self.kept {
            Some(state) => state.borrow_mut().keep(file, name, value, size),
            None => Err(Failure::new(
                FailureCode::Refused,
                format!("this host keeps nothing, and `{name}` is a kept value"),
            )),
        }
    }

    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if self.apart && self.host.of_run(name) {
            return Err(of_run(name));
        }
        // What a run that is worked out assumes for a fact holds for any arguments.
        if let Some(assumed) = self.assumed(name) {
            return Ok(assumed.clone());
        }
        if name == "script.input" && self.no_input() {
            return Ok(Value::text(""));
        }
        if let Some(given) = self.standard.fact(name, args) {
            return given;
        }
        let one = || match args {
            [Value::Text(text)] => Ok(text.as_str()),
            _ => Err(Failure::new(
                FailureCode::WrongKind,
                format!("{name} takes a text"),
            )),
        };
        let path = |path: &Path| Value::text(path.to_string_lossy().into_owned());
        Ok(match name {
            "file.is_dir" => files::is_dir(one()?),
            "file.stat" => files::stat(one()?)?,
            "file.glob" => files::glob(one()?, self.limits)?,
            "file.sha256" => files::sha256(one()?)?,
            "proc.which" => which(one()?),
            "script.path" => path(&self.path),
            "script.dir" => path(self.path.parent().unwrap_or(Path::new("/"))),
            "script.cwd" => path(&self.cwd),
            "script.os" => Value::text(if cfg!(target_os = "macos") {
                "macos"
            } else {
                "linux"
            }),
            "script.arch" => Value::text(if cfg!(target_arch = "aarch64") {
                "aarch64"
            } else {
                "x86_64"
            }),
            "script.terminal" => Value::bool(io::stdout().is_terminal()),
            "script.input" => self.input()?,
            other => {
                return Err(Failure::new(
                    FailureCode::NotThere,
                    format!("this host has no fact `{other}`"),
                ));
            }
        })
    }
}
