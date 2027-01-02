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

use std::cell::LazyCell;
use std::collections::VecDeque;
use std::io::{self, IsTerminal, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use cotl_core::tools::{self, Assumed, nearest_line, ops};
use cotl_core::{
    ActionHead, Ahead, Code, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Limits,
    Loaded, Needs, Origin, Pack, Part, Record, Reply, Run, Said, SaidPlace, Sent, SentFailure,
    Text, Time, UseApart, UseError, Used, Value, Zone, load,
};
use cotl_std::Standard;

use crate::apart::{self, Again, Handed, Inbox, Report, Shared, Threads, Workers};
use crate::asks::{self, Question};
use crate::files::ToRead;
use crate::http::Exchange;
use crate::lines::Lines;
use crate::pack_programs::{self, PackProgram};
use crate::processes::Processes;
use crate::programs::{self, Asked, Errors, GRACE, Gives, How, Input, Job, To, Which};
use crate::recording::{self, Head, Recorder, Rows, SourceFile, plain};
use crate::started::{self, HELD, Started, Wrote};
use crate::step_files::{Opened, Opening, StepFiles};
use crate::sys::{self, Hold, Signals};
use crate::told;
use crate::wire::{self, Frames, ToProcess};
use crate::words::{self, Words};
use crate::{Named, NamedBy, Told, files, replay};
use std::fmt::Write as _;

/// The options of `cotl run` that stand before the file.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Whether each call is printed on the standard error before it is done.
    pub trace: bool,
    /// The file of the place that the script is read and run at, in the place of
    /// `run`.
    pub place: Option<String>,
    /// The files of the packs whose actions programs do, beside those that the line
    /// of the script names (RFC 0018, "Packs from a program").
    pub packs: Vec<String>,
    /// What is done of the run.
    pub mode: RunMode,
    /// What is assumed in such a run: the value that each use of an action gives, or
    /// that a fact is, by the name of the action or the fact.
    pub assume: Vec<(String, Value)>,
    /// How the uses of a call with `parallel` are done.
    pub parallel: Parallel,
    /// The text of the script, where it is given without a file: `cotl run -` and
    /// `cotl run -e` (RFC 0018, "A script without a file"). What is told of it names it by
    /// what is given in the place of its file.
    pub text: Option<GivenText>,
}

/// The text of a script that has no file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GivenText {
    /// The text.
    pub text: String,
    /// Whether it was read from the standard input. The script has no input then, and one
    /// that reads its input is not started.
    pub from_input: bool,
}

/// What is done of a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum RunMode {
    /// All of it.
    #[default]
    Run,
    /// It is worked out and not done: no action is used, each call is printed on the
    /// standard output, and no time is waited.
    DryRun,
    /// It is done, and what it asks and what it is answered is written to this file. The
    /// uses of `parallel` take turns in such a run.
    Record(String),
    /// The run that was recorded in this file is done again from it: nothing is done
    /// outside.
    Replay(String),
}

impl Options {
    /// Whether the run is worked out and not done.
    fn is_dry(&self) -> bool {
        self.mode == RunMode::DryRun
    }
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

/// More than any run takes.
const A_LONG_TIME: Duration = Duration::from_secs(10 * 365 * 86_400);
/// How often a `wait until` computes its value again: this host is not told when a
/// file or a variable changes.
const LOOK: Duration = Duration::from_millis(100);
/// How many elements of streams a run takes before the host looks at what else it waits for:
/// where a use goes through a stream that has always one more, the uses beside it wait for
/// their programs and their times.
const IN_A_ROW: u32 = 1000;

/// The files of the disk, for a file that uses another: the path is taken from the
/// folder of the file that writes it, and a file is known by its whole path, by
/// whatever path it is reached.
#[derive(Clone, Copy, Debug, Default)]
pub struct Disk;

/// The last part of the name under which a script without a file is known, in the folder
/// that it is run in. The name of a file that the system gives has no `//`, so no file which
/// the script uses is taken for the script.
const NO_FILE: &str = "//-";

impl Disk {
    /// The name under which a text is known that is given without a file, as the script of
    /// `cotl run -`: the paths in it begin in the folder in which the process runs.
    pub fn known_without_file() -> String {
        let folder = Self::known_as(Path::new("."));
        format!("{}{NO_FILE}", folder.trim_end_matches('/'))
    }

    /// The name under which a file is known.
    pub fn known_as(path: &Path) -> String {
        let whole = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        whole.to_string_lossy().into_owned()
    }
}

impl Files for Disk {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let wanted = Path::new(from).parent().unwrap_or(Path::new("")).join(path);
        let text = crate::read::text_of(&wanted)?;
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
pub(crate) struct Kept(pub(crate) Vec<((String, String), Used)>);

impl Files for Kept {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let used = Disk.used(from, path)?;
        self.0
            .push(((from.to_owned(), path.to_owned()), used.clone()));
        Ok(used)
    }
}

/// A finding as lines for a person: where it is and what it says, then its hint, the
/// nearest names and its fix.
pub fn shown(file: &str, finding: &Finding) -> String {
    with_the_rest(format!("{file}:{finding}"), finding)
}

/// The lines of a finding whose fix `cotl check --fix` put in: as the finding is
/// shown, with `fixed` where its level stands.
pub fn shown_fixed(file: &str, finding: &Finding) -> String {
    with_the_rest(format!("{file}:{}", tools::fixed_line(finding)), finding)
}

/// The first line of a finding with the lines of its hint, its nearest names and
/// its fix after it.
fn with_the_rest(mut text: String, finding: &Finding) -> String {
    if let Some(hint) = &finding.hint {
        let _ = write!(text, "\n    hint: {hint}");
    }
    text.push_str(&nearest_line(&finding.nearest));
    match finding.fix.as_deref() {
        Some("") => text.push_str("\n    fix: take it away"),
        Some("\n") => text.push_str("\n    fix: a line feed"),
        Some(fix) => {
            let _ = write!(text, "\n    fix: {fix}");
        }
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
/// A process has one run at a time, and may run one script after another. A run
/// takes the signals CHLD, INT, TERM and HUP of the process, with the pipe through
/// which they wake it, and gives them back when it has ended: each signal does
/// again what it did before. A run that is begun while another goes on, or while
/// [`serve`](crate::serve) does, is not started and gives the status 2: the two
/// would take the signals from each other.
///
/// One of INT, TERM and HUP that is ignored when the run begins stays ignored, for
/// the run and for the programs that it starts. Whoever started the process said
/// so, as `nohup` does.
pub fn run(options: Options, file: &str, words: &[String]) -> u8 {
    done(options, file, words, |_| {})
}

/// Runs a script as [`run()`] does, and ends the process with its status.
///
/// What the run was made of is not taken apart first: the system takes back the memory
/// of a process that ends, and a tenth of the start of a small script went into giving
/// back each piece of it.
pub fn run_and_exit(options: Options, file: &str, words: &[String]) -> ! {
    let status = done(options, file, words, |status| {
        std::process::exit(i32::from(status))
    });
    std::process::exit(i32::from(status))
}

/// Runs a script, and says its status to `at_end` when all that the run did is over and
/// its place and its file are still there.
fn done(mut options: Options, file: &str, words: &[String], at_end: impl FnOnce(u8)) -> u8 {
    // A script says lines, whatever a host of rules of this process was told.
    crate::told::as_json(false);
    let given = options.text.take();
    let from_input = given.as_ref().is_some_and(|given| given.from_input);
    let known = match &given {
        Some(_) => Disk::known_without_file(),
        None => Disk::known_as(Path::new(file)),
    };
    let text = match given {
        Some(given) => given.text,
        None => match crate::read::text_of(file) {
            Ok(text) => text,
            Err(error) => return not_started(&format!("cotl run: {file}: {error}")),
        },
    };
    if matches!(options.mode, RunMode::Replay(_)) && !words.is_empty() {
        return not_started(
            "cotl run: a replay has the entry and the arguments of its recording, and no word \
             stands behind the script",
        );
    }
    let recording = match &options.mode {
        RunMode::Replay(path) => match Rows::open(path) {
            Ok(recording) => Some((path, recording)),
            Err(why) => return not_started(&format!("cotl run: {path}: {why}")),
        },
        _ => None,
    };
    // Where the script is read: what its first line says, with what the command
    // line says (RFC 0017, "The language: a file that says its place").
    let At {
        host,
        place,
        packs,
        programs,
        paths,
    } = match at_place(&options, file, &text) {
        Ok(at) => at,
        Err(why) => return not_started(&why),
    };
    let from = |path: &str| Some(files::path_from(&known, &Disk::known_as(Path::new(path))));
    let of_place = || {
        let all = paths.iter();
        all.map(|(role, path, text)| SourceFile::new(role, from(path), text))
            .collect::<Vec<_>>()
    };
    if let Some((path, (head, _))) = &recording
        && let Some(why) = lacks(head, &of_place())
    {
        return not_started(&format!("cotl run: {path}: {why}"));
    }
    // What is assumed is of a run that is worked out: in a run that is done it
    // would stand in the place of a fact of the machine.
    if !options.is_dry() && !options.assume.is_empty() {
        return not_started("cotl run: what a run assumes is of a run that is worked out");
    }
    // A run that is worked out has a limit of units and of calls at every place.
    let host = if options.is_dry() {
        host.worked_out()
    } else {
        host
    };
    if let Some(why) = assumes_nothing(&host, &options.assume) {
        return not_started(&format!("cotl run: {why}"));
    }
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
    // The script came out of the standard input, and nothing is left there for it. In a
    // replay its input is that of the recording.
    if from_input
        && recording.is_none()
        && let Some(why) = reads_its_input(file, &text, &kept, &loaded, &host)
    {
        return not_started(&why);
    }
    let sources = || {
        let mut sources = vec![SourceFile::new("named", None, &text)];
        for (_, used) in &kept.0 {
            let source = SourceFile::new(
                "used",
                Some(files::path_from(&known, &used.name)),
                &used.text,
            );
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        sources.extend(of_place());
        sources
    };
    if let Some((path, (head, rows))) = recording {
        let of = replay::Of {
            path,
            file,
            known: &known,
            host: &host,
            loaded: &loaded,
            trace: options.trace,
        };
        return replay::run(&of, head, rows, &sources());
    }
    // The name of the script in what is told of it: the last part of its path.
    let name = Path::new(file)
        .file_name()
        .map_or(file.to_owned(), |name| name.to_string_lossy().into_owned());
    let (head, entry, words) = match entry_of(&loaded, &name, words) {
        Ok(found) => found,
        Err(status) => return status,
    };
    let words = match words::arguments(head, words) {
        // What is in a declared record is known to the file alone.
        Words::Arguments(arguments) => {
            match cotl_core::tools::refused(&loaded, &head.name, &arguments) {
                Some(failure) => Words::Wrong(failure.message.to_string()),
                None => Words::Arguments(arguments),
            }
        }
        words => words,
    };
    let arguments = match words {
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
    let records = matches!(options.mode, RunMode::Record(_));
    let hands_over = options.parallel != Parallel::Turns
        && !options.is_dry()
        && !records
        && loaded.may_hand_out();
    let sources = records.then(sources);
    let workers = hands_over.then(|| {
        let shared = Shared {
            trace: options.trace,
            file: file.to_owned(),
            known: known.clone(),
            text,
            used: kept.0,
            place,
            packs,
        };
        match options.parallel {
            Parallel::Processes => Workers::Processes(Processes::new(shared)),
            _ => Workers::Threads(Threads::new(shared)),
        }
    });
    let assume = std::mem::take(&mut options.assume);
    let mut script = Script::new(
        options,
        file,
        &known,
        &loaded,
        &host,
        &signals,
        working_folder(),
    );
    script.assumes(assume);
    script.workers = workers;
    script.programs = programs;
    // No program that the script starts reads on where the script itself was read.
    script.reads_input |= from_input;
    if let Some(sources) = sources
        && let Err(why) = script.records(sources, &head.name, &arguments)
    {
        return not_started(&format!("cotl run: {why}"));
    }
    let ended = script.go(&loaded, &head.name, arguments);
    script.tidy();
    let how = ended.how();
    let status = match script.missed.take() {
        Some(missed) => not_assumed(&missed, file, &known),
        None => status_of(ended, file, &known),
    };
    let runs_on = programs::taken_run_on();
    let status = with_what_runs_on(file, &runs_on, status);
    if let Some(mut recorder) = script.recorder.take() {
        recorder.end(how, status, script.let_go, &runs_on);
    }
    // These two have an end of their own: the workers, and what the signals did before.
    drop(script);
    drop(signals);
    at_end(status);
    status
}

/// The failure of `script.path` in a script without a file.
pub(crate) fn no_path() -> Box<Failure> {
    let message = "`script.path`: the script was given without a file, so it has no path";
    Failure::new(FailureCode::NotThere, message.to_owned())
}

/// The facts that take the standard input of a script.
const OF_THE_INPUT: [&str; 3] = ["script.input", "script.bytes", "script.lines"];

/// What is told of a script that was read from the standard input and reads its input
/// there: the first place that names it, in the script or in a file that it uses.
fn reads_its_input(
    file: &str,
    text: &str,
    kept: &Kept,
    loaded: &Loaded,
    host: &Host,
) -> Option<String> {
    let fact = loaded.facts().find(|fact| OF_THE_INPUT.contains(fact))?;
    let known = Disk::known_without_file();
    let used = kept.0.iter().map(|(_, used)| {
        let from_here = files::path_from(&known, &used.name);
        (from_here, &*used.text)
    });
    let at = std::iter::once((file.to_owned(), text))
        .chain(used)
        .find_map(|(file, text)| {
            let marks = tools::marks(text, host).marks;
            let from = marks.iter().find_map(|mark| {
                let (from, to) = (mark.bytes.0 as usize, mark.bytes.1 as usize);
                let is_one =
                    mark.what == tools::What::Fact && OF_THE_INPUT.contains(&&text[from..to]);
                is_one.then_some(from)
            })?;
            let line = text[..from].matches('\n').count() + 1;
            Some(format!("{file}:{line}: "))
        });
    Some(format!(
        "{}`{fact}` reads the standard input, which the script itself was read from: \
         give the script with -e, or as a file",
        at.unwrap_or_else(|| "cotl run: ".to_owned())
    ))
}

/// What a recording has of the files of the host and the command line has not, where
/// there is some: a script is replayed at the place at which it was run. A file that is
/// given is known by its path, and by its text where it lies elsewhere now. Of one that is
/// known by neither nothing says for which it stands, so it is taken for the first that is
/// left.
fn lacks(head: &Head, given: &[SourceFile]) -> Option<String> {
    for role in ["place", "pack"] {
        let mut had: Vec<&SourceFile> = head.files.iter().filter(|of| of.role == role).collect();
        let given = given.iter().filter(|of| of.role == role);
        for one in given {
            let by_path = had.iter().position(|of| of.path == one.path);
            let at = by_path.or_else(|| had.iter().position(|of| of.sha256 == one.sha256));
            if !had.is_empty() {
                had.remove(at.unwrap_or(0));
            }
        }
        if let Some(missing) = had.first() {
            let path = plain(missing.path.as_deref().unwrap_or(""));
            return Some(format!(
                "the run was recorded with the file of a {role}, `{path}` from the folder of the \
                 script: `--{role} FILE` names it"
            ));
        }
    }
    None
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

/// Where a script is read and run.
struct At {
    host: Host,
    /// The text of the file of the place, where it is not `run`.
    place: Option<String>,
    /// The texts of the packs that come from programs.
    packs: Vec<String>,
    /// The programs of those packs, none of which is started.
    programs: Vec<PackProgram>,
    /// The files of the place and of the packs: what each is, its path and its text.
    paths: Vec<(&'static str, String, String)>,
}

/// The place of a script and the packs that it takes from programs: what the line of
/// the script says, with what the command line says. The error is what is told of a
/// script that is not started.
fn at_place(options: &Options, file: &str, text: &str) -> Result<At, String> {
    let said = cotl_core::said(text);
    let told = Told {
        place: options.place.clone().map(Named::File),
        packs: options.packs.clone(),
        lines: None,
        own: &[crate::OF_RUN],
    };
    let both = match &said {
        None => told,
        Some(said) => {
            said_with(Path::new(file), said, &told).map_err(|finding| shown(file, &finding))?
        }
    };
    // A file that the line names is the script's to get right, and the finding stands
    // where the script names it. What the command line names is told by its path.
    let by_line = |part: Option<&Part>, what: &str, path: &str, why: String, hint| match part {
        Some(part) => {
            let message = format!(
                "the file `{}` cannot be taken as a {what}: {why}",
                part.text
            );
            let mut finding = part.error(Code::NotHere, message);
            finding.hint = Option::map(hint, str::to_owned);
            shown(file, &finding)
        }
        None => format!("cotl run: {path}: {why}"),
    };
    let place = match &both.place {
        Some(Named::File(path)) => {
            let text = crate::read::text_of(path).map_err(|error| {
                by_line(
                    said.as_ref().and_then(place_file),
                    "place",
                    path,
                    error.to_string(),
                    None,
                )
            })?;
            Some((path, text))
        }
        _ => None,
    };
    let (mut packs, mut texts, mut programs) = (Vec::new(), Vec::new(), Vec::new());
    for path in &both.packs {
        let read = crate::read::text_of(path).map_err(|error| error.to_string());
        let pack = read.and_then(|text| {
            let pack = crate::pack_of_program(&text).map_err(|error| error.to_string())?;
            Ok((pack, text))
        });
        let (pack, text) = pack.map_err(|why| {
            let part = said.as_ref();
            let part = part.and_then(|said| crate::part_of_pack(Path::new(file), said, path));
            by_line(part, "pack", path, why, None)
        })?;
        programs.push(PackProgram::new(&pack, Path::new(path)));
        packs.push(pack);
        texts.push(text);
    }
    let written = place.as_ref().map(|(_, text)| text.as_str());
    let host = crate::host_named(written, &packs, NamedBy::of(options.place.is_some()));
    let host = host.map_err(|why| match &place {
        Some((path, _)) => by_line(
            said.as_ref().and_then(place_file),
            "place",
            path,
            why.to_string(),
            why.hint(),
        ),
        // The packs do not go with this host or with one another.
        None => match said.as_ref().and_then(|said| said.packs.first()) {
            Some(part) => shown(file, &part.error(Code::NotHere, why.to_string())),
            None => format!("cotl run: {why}"),
        },
    })?;
    let of_place = place
        .iter()
        .map(|(path, text)| ("place", (*path).clone(), text.clone()));
    let of_packs = both.packs.iter().zip(&texts);
    let of_packs = of_packs.map(|(path, text)| ("pack", path.clone(), text.clone()));
    let paths = of_place.chain(of_packs).collect();
    Ok(At {
        host,
        place: place.map(|(_, text)| text),
        packs: texts,
        programs,
        paths,
    })
}

/// The part of a line that names the file of a place, where it names one.
fn place_file(said: &Said) -> Option<&Part> {
    match &said.place {
        SaidPlace::File(part) => Some(part),
        SaidPlace::Name(_) => None,
    }
}

/// What the line of a script says, with what the command line says. A script is of the
/// place `run` or of a place that has less, and has no source.
fn said_with(file: &Path, said: &Said, told: &Told) -> Result<Told, Box<Finding>> {
    let both = crate::agreed(file, said, told)?;
    match &both.place {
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
        _ => {}
    }
    if let Some(part) = &said.lines {
        let mut finding = part.error(
            Code::NotHere,
            "a script has no source, and takes no `lines`",
        );
        finding.hint = Some("`cotl serve` is the host of a file of rules".to_owned());
        return Err(Box::new(finding));
    }
    if crate::brings_packs(said, told) {
        let part = &said.packs[0];
        let message = format!(
            "the file `{}` cannot be taken as a pack: {}",
            part.text,
            crate::BROUGHT
        );
        let mut finding = part.error(Code::NotHere, message);
        finding.hint = Some("`--pack FILE` names it on the command line".to_owned());
        return Err(Box::new(finding));
    }
    Ok(both)
}

/// Says a line on the standard error for each program that this process was to end
/// and could not, since the system refused the signal, and gives how many they are.
fn say_what_runs_on(file: &str, run_on: &[String]) -> usize {
    for what in run_on {
        tell(&format!(
            "{file}: refused: {what} runs on: the system does not let this host signal it"
        ));
    }
    run_on.len()
}

/// The status of a run that has ended and was tidied, with such a line for each program
/// that it left. A run that left one has not ended as done: where it would end with 0,
/// it ends as failed.
pub(crate) fn with_what_runs_on(file: &str, run_on: &[String], status: u8) -> u8 {
    if say_what_runs_on(file, run_on) > 0 && status == 0 {
        FAILED
    } else {
        status
    }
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
        files::remove_temps(std::mem::take(&mut self.temps));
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

impl Ended {
    /// The word for it, as a recording and `--json` write it.
    pub(crate) const fn how(&self) -> &'static str {
        match self {
            Self::Done(_) => "done",
            Self::Failed(_) => "failed",
            Self::Signal(_) => "signal",
        }
    }
}

/// How far a run came when its host went on with it.
pub(crate) enum Came {
    /// To its end.
    Ended(Ended),
    /// To a wait: it has asked for what is answered later.
    Waits,
}

/// What an action did when it was used.
pub(crate) enum Did {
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
    action: Arc<str>,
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
        /// Whether it gives what no `for` took of the output, and then whether raw.
        rest: Option<bool>,
    },
    /// `proc.stop`: the end of a started program and of what is in its group. At
    /// `kill_at` what still runs is sent KILL, and `killed` says that it was.
    Stop {
        program: usize,
        kill_at: Instant,
        killed: bool,
        /// As for `End`.
        rest: Option<bool>,
    },
    /// `proc.stop_pid`: the end of a process that this run did not start. At `kill_at` it
    /// is sent KILL, and `killed` says that it was.
    StopPid {
        process: Hold,
        pid: u32,
        kill_at: Instant,
        killed: bool,
    },
    /// `proc.wait_pid`: the end of a process that this run did not start, which goes on past
    /// `late_at`. It is waited for `since` then.
    EndPid {
        process: Hold,
        pid: u32,
        since: Instant,
        late_at: Option<Instant>,
    },
    /// The next line of a stream. One with a time gives `none` at `idle_at`, where no
    /// line has come by then.
    Line {
        stream: u32,
        idle_at: Option<Instant>,
    },
    /// `proc.write`: until the system has taken all that is given for the standard input
    /// of a started program, of which it has `wrote` bytes by now.
    Write {
        program: usize,
        /// A text or bytes.
        given: Value,
        wrote: usize,
        close: bool,
        late_at: Option<Instant>,
    },
    /// A step that starts programs, of which a file is a pipe with a name: until the
    /// other end of that is opened. The programs are started then.
    Files {
        opening: Opening,
        then: Box<Then>,
        late_at: Option<Instant>,
    },
    /// `ask.confirm` and `ask.text`: the line of the person at the terminal.
    Answer(Question),
    /// A step of the pack `http`: the answer to its request.
    Http(Box<Exchange>),
    /// An action that this host does not do itself. The program of its pack was asked
    /// for it; or, under a loop with many runs, the loop has asked the source of its
    /// events. The answer comes when that has said what became of it.
    Outside,
}

/// What a step does once the files that it names are open.
#[derive(Debug)]
enum Then {
    /// `proc.run` and `proc.read`.
    Job(Asked),
    /// `proc.start`, and whether the program stays.
    Start(How, bool),
}

impl Then {
    fn how(&self) -> &How {
        match self {
            Self::Job(asked) => &asked.how,
            Self::Start(how, _) => how,
        }
    }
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
        raw: bool,
    },
    /// `script.lines`: the standard input. The host holds what was read of it for
    /// every `for`, so the next one goes on where this one left, whether that one took
    /// the lines with their ends or not. With `idle` a `for` that has waited so long for
    /// a line is given `none`.
    Input { idle: Option<Duration>, raw: bool },
    /// `proc.lines`: a started program, by its place among those of the run, which
    /// holds what was read of its output in the same way.
    Program {
        program: usize,
        idle: Option<Duration>,
        raw: bool,
    },
    /// What a run that is worked out assumes for a stream: its elements, of which
    /// the next is always there.
    Given(VecDeque<Value>),
    /// A stream of a pack that comes from a program: the program, by its place among those of
    /// the packs, and the number under which it knows the stream.
    Asked { program: usize, of: i64 },
}

/// Reads the next piece of a file into its lines, and says whether there was one, which may be
/// its end. Another reader of a pipe may have taken what was there. It is a function of its own for
/// its room: 64 KiB on the stack, and a frame of that size is touched page by page
/// each time that its function is entered. A line is asked for far more often than a
/// piece is read.
#[inline(never)]
fn read_more(file: &mut std::fs::File, lines: &mut Lines, path: &str) -> Fallible<bool> {
    let mut room = [0u8; 65536];
    match file.read(&mut room) {
        Ok(0) => lines.end(),
        Ok(read) => lines.feed(&room[..read]),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
        Err(error) => {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("{path}: {error}"),
            ));
        }
    }
    Ok(true)
}

/// Which action starts programs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Starts {
    Run,
    Read,
    Bytes,
    Start,
}

impl Starts {
    /// Whether the step gives what its programs write to their standard output, and
    /// nothing beside it.
    fn gives_output(self) -> bool {
        matches!(self, Self::Read | Self::Bytes)
    }
}

/// What can be read once a wait has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reads {
    /// One of the texts that a step takes of its programs.
    Job(usize, Which),
    Input,
    Program(usize),
    /// The file of a stream, by the stream's number: one that gives its bytes as
    /// something writes them, as a pipe with a name.
    File(u32),
    /// The word that the files of a step are open, by the number of what was asked.
    Files(u32),
    /// The end of a process that the run did not start, by the number of what was asked.
    End(u32),
    /// The terminal at which the run has asked, by the number of what was asked.
    Terminal(u32),
    /// What a step of the pack `http` reads, by the number of what was asked.
    Http(u32),
    /// What the program of a pack wrote, by its place among those of the run.
    Pack(usize),
}

/// The standard input that was read to its end, as bytes and as a text: each once it was
/// asked for, or why it is not to be had.
#[derive(Debug, Default)]
struct InputRead {
    bytes: Option<Fallible<Value>>,
    text: Option<Fallible<Value>>,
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
    /// What a run that is worked out assumes for calls with certain arguments.
    of_calls: Assumed,
    /// The first use for which nothing is assumed, where something is for others of its name,
    /// with the place of its step where that is known. Nothing is read or asked from then on.
    pub(crate) missed: Option<Box<Failure>>,
    /// Whether the script names `script.input`, `script.bytes` or `script.lines`: a program that is
    /// started without `input` has no standard input then.
    reads_input: bool,
    /// The text of the standard input, once it was read.
    input: InputRead,
    /// What was read of the standard input and not given as a line yet.
    stdin: Lines,
    /// The signals of the thread, which the loop that made this host took.
    signals: &'a Signals,
    /// Signals that end a run, taken where the run could not be ended: the loop of
    /// the host has them next.
    early: Vec<sys::Taken>,
    /// How many elements of streams the run took since the host looked at all that it
    /// waits for.
    in_a_row: u32,
    jobs: Vec<Job>,
    timers: Vec<Timer>,
    /// The programs that `proc.start` began, in the order in which they were. None is
    /// taken out before the run ends, so a place in this list names one program.
    started: Vec<Started>,
    /// The programs of the packs that the script takes from programs, in the order in
    /// which the packs were named. Each is started by the first use of its pack.
    programs: Vec<PackProgram>,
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
    /// Whether one more signal came after that: what is left is ended at once.
    twice: bool,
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
    /// Where the run is recorded, what writes the recording.
    recorder: Option<Recorder>,
    /// Whether the run was let go at a signal before its deferred steps were done.
    let_go: bool,
}

fn bad(message: String) -> Box<Failure> {
    Failure::new(FailureCode::BadArguments, message)
}

/// Why something that is assumed is assumed for nothing: the place has no action and no
/// fact of its name, or what is assumed for calls is none that it takes.
pub(crate) fn assumes_nothing(host: &Host, assume: &[(String, Value)]) -> Option<String> {
    let mut names = assume.iter().map(|(name, _)| tools::given_name(name));
    if let Some(name) = names.find(|name| !name.ends_with(')') && !host.has(name)) {
        return Some(format!(
            "--assume {name}: the place `{}` has no action and no fact of that name",
            host.place().name()
        ));
    }
    let why = assumed_of_calls(host, assume).err()?;
    Some(format!("--assume: {why}"))
}

/// What is assumed for calls with certain arguments.
fn assumed_of_calls(host: &Host, assume: &[(String, Value)]) -> Result<Assumed, String> {
    let mut record = Record::default();
    for (name, value) in assume {
        record.set(name.as_str().into(), value.clone());
    }
    Assumed::read(&record, host)
}

/// A run that was worked out came to a use for which nothing is assumed, though something is
/// for other uses of that name: the line that says so, and the status.
fn not_assumed(missed: &Failure, file: &str, known: &str) -> u8 {
    let at = match &missed.at {
        Some(at) if &*at.file == known => format!("{file}:{}", at.line),
        Some(at) => format!("{}:{}", at.file, at.line),
        None => file.to_owned(),
    };
    tell(&format!("{at}: not_assumed: {}", plain(&missed.message)));
    NOT_STARTED
}

/// A text among the arguments of an action.
fn text<'r>(args: &'r Record, name: &str) -> Option<&'r str> {
    match args.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

/// The bytes of an argument that is a text or bytes.
fn given_bytes<'r>(args: &'r Record, name: &str) -> Option<&'r [u8]> {
    match args.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str().as_bytes()),
        Some(Value::Bytes(bytes)) => Some(bytes.as_slice()),
        _ => None,
    }
}

fn flag(args: &Record, name: &str) -> bool {
    args.get_str(name).is_some_and(Value::holds)
}

/// Whether what is no UTF-8 is replaced, by an argument `invalid`. The pack lets no text
/// through but the two that it names.
fn replaces(invalid: Option<&Value>) -> bool {
    matches!(invalid, Some(Value::Text(way)) if way.as_str() == "replace")
}

/// A duration among the arguments: as one, or as its seconds.
pub(crate) fn duration(given: Option<&Value>, name: &str) -> Fallible<Option<Duration>> {
    let seconds = seconds(given, name)?;
    // A time of nothing or less is no time, and one past `LONG` is that.
    Ok(seconds.map(|seconds| Duration::from_secs_f64(seconds.clamp(0.0, LONG))))
}

/// The signal that a `proc.stop` or a `proc.stop_pid` sends first, and when it sends KILL.
fn stops_by(args: &Record) -> Fallible<(i32, Instant)> {
    let signal = match text(args, "signal") {
        None => sys::TERM,
        Some(name) => {
            sys::number(name).ok_or_else(|| bad("`signal` names no signal".to_owned()))?
        }
    };
    let within = duration(args.get_str("within"), "within")?.unwrap_or(GRACE);
    Ok((signal, Instant::now() + within))
}

/// The `idle` of a stream. A `for` that never waits would be a loop that does nothing else.
/// A time that is less than a clock counts is none either.
fn idles_for(given: Option<&Value>) -> Fallible<Option<Duration>> {
    let idle = duration(given, "idle")?;
    if idle.is_some_and(|idle| idle.is_zero()) {
        return Err(bad("`idle` takes a time of more than nothing".to_owned()));
    }
    Ok(idle)
}

/// Whether a stream gives its lines as they came, with their ends.
fn given_raw(given: Option<&Value>) -> bool {
    given.is_some_and(Value::holds)
}

/// Whether a `proc.wait` or a `proc.stop` gives what no `for` took of the output of its
/// program, and then whether raw.
fn gives_the_rest(args: &Record, started: &Started) -> Fallible<Option<bool>> {
    if text(args, "output").is_none() {
        if !matches!(args.get_str("raw"), None | Some(Value::None)) {
            return Err(bad(
                "`raw` is of the text that the step gives, and this one keeps none: \
                 `output=\"keep\"` keeps it"
                    .to_owned(),
            ));
        }
        return Ok(None);
    }
    if !started.is_read() {
        return Err(bad(format!(
            "`output=\"keep\"` gives what no `for` took of the output, and that of {} is \
             not read: proc.start takes `output=\"read\"` for that",
            started.name()
        )));
    }
    Ok(Some(flag(args, "raw")))
}

/// The number that a `proc.stop_pid` or a `proc.wait_pid` names a process by, which is not
/// this host itself.
fn number_of_process(args: &Record) -> Fallible<u32> {
    let pid = match args.get_str("pid") {
        Some(Value::Int(pid)) => u32::try_from(*pid).ok(),
        _ => None,
    };
    // The numbers below 2 and above that of a process are held off by the pack.
    let pid = pid.ok_or_else(|| bad("`pid` is no number of a process".to_owned()))?;
    if sys::is_the_host(pid) {
        return Err(bad(format!("process {pid} is this host itself")));
    }
    Ok(pid)
}

/// Takes hold of the process with a number, where one runs that has it.
fn holds(pid: u32) -> Fallible<Option<Hold>> {
    Hold::of(pid).map_err(|error| files::io_failure(format!("process {pid}: {error}")))
}

/// `proc.stop_pid`: takes hold of the process and sends it the first signal. It gives what
/// the step waits for then, or nothing where no such process runs.
fn stops_pid(args: &Record) -> Fallible<Option<Waits>> {
    let pid = number_of_process(args)?;
    let (signal, kill_at) = stops_by(args)?;
    let Some(process) = holds(pid)? else {
        return Ok(None);
    };
    match process.signal(signal) {
        sys::Sent::Taken => Ok(Some(Waits::StopPid {
            process,
            pid,
            kill_at,
            killed: false,
        })),
        sys::Sent::Gone => Ok(None),
        sys::Sent::Refused => Err(programs::refused(&format!("process {pid}"))),
    }
}

/// `proc.wait_pid`: takes hold of the process. It gives what the step waits for then, or
/// nothing where no such process runs.
fn waits_for_pid(args: &Record) -> Fallible<Option<Waits>> {
    let pid = number_of_process(args)?;
    let within = duration(args.get_str("within"), "within")?;
    let since = Instant::now();
    Ok(holds(pid)?.map(|process| Waits::EndPid {
        process,
        pid,
        since,
        late_at: within.map(|within| since + within),
    }))
}

/// The seconds of a duration that is as long as any: a hundred years. A clock may hold
/// no more than some hundreds.
const LONG: f64 = 3_153_600_000.0;

/// The seconds of a duration, which is given as one or as its seconds.
fn seconds(given: Option<&Value>, name: &str) -> Fallible<Option<f64>> {
    Ok(Some(match given {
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
    }))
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

/// The path of the program of this process, as the system gave it at first.
static TOOL: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Asks the system for the path of the tool, for files that read `script.tool`, before a
/// run of theirs begins: an update may move the tool away meanwhile and put another file
/// there, and the system then names the one that was moved.
pub(crate) fn note_the_tool(loaded: &Loaded) {
    if loaded.facts().any(|fact| fact == "script.tool") {
        TOOL.get_or_init(|| std::env::current_exe().ok());
    }
}

/// What the standard error is told of a run that ends by a failure which nobody took,
/// before the line of the failure: the errors of the step's programs, which the step
/// kept with `errors="keep"` and showed nowhere (RFC 0018, "The pack proc").
pub(crate) fn kept_errors(failure: &Failure) -> Option<&str> {
    // The failures of such a step. A record of a file's own that `fail` was handed has
    // `errors` of its own meaning.
    if !matches!(
        failure.code.as_str(),
        "exit" | "signal" | "late" | "limit" | "not_text"
    ) {
        return None;
    }
    let Value::Record(result) = &failure.result else {
        return None;
    };
    match result.get_str("errors") {
        Some(Value::Text(errors)) if !errors.as_str().is_empty() => Some(errors.as_str()),
        _ => None,
    }
}

/// Writes such errors as the programs wrote them, from the beginning of a line to the
/// end of one.
pub(crate) fn tell_errors(errors: &str) {
    let mut out = io::stderr().lock();
    let _ = out.write_all(errors.as_bytes());
    if !errors.ends_with('\n') {
        let _ = out.write_all(b"\n");
    }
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
        note_the_tool(loaded);
        Self {
            options,
            host,
            file,
            known,
            path: PathBuf::from(known),
            standard: Standard::new(&cwd, limits),
            of_calls: Assumed::default(),
            missed: None,
            cwd,
            limits,
            reads_input: loaded.facts().any(|fact| OF_THE_INPUT.contains(&fact)),
            input: InputRead::default(),
            stdin: Lines::new(limits.text, false),
            signals,
            early: Vec::new(),
            in_a_row: 0,
            jobs: Vec::new(),
            timers: Vec::new(),
            started: Vec::new(),
            programs: Vec::new(),
            asks: Vec::new(),
            answers: VecDeque::new(),
            streams: Vec::new(),
            looking_until: None,
            temps: Vec::new(),
            ending: None,
            twice: false,
            workers: None,
            apart: false,
            hosted: false,
            outside: Vec::new(),
            zone: Shows::Utc,
            dying: Vec::new(),
            kill_at: None,
            handed: Vec::new(),
            reported: Vec::new(),
            put_off: Vec::new(),
            recorder: None,
            let_go: false,
        }
    }

    /// Has the run recorded, from its beginning on.
    fn records(
        &mut self,
        files: Vec<SourceFile>,
        entry: &str,
        args: &Record,
    ) -> Result<(), String> {
        let RunMode::Record(path) = self.options.mode.clone() else {
            return Ok(());
        };
        // A replay gives the path of the tool also to a script that asks for it only now.
        TOOL.get_or_init(|| std::env::current_exe().ok());
        let mut script = Record::default();
        for name in replay::OF_THE_RUN {
            // One that the system does not give fails where the script reads it.
            if let Ok(value) = self.read_fact(name, &[]) {
                script.set((*name).into(), value);
            }
        }
        let head = Head {
            cotl: env!("CARGO_PKG_VERSION").to_owned(),
            files,
            entry: entry.to_owned(),
            arguments: args.clone(),
            script,
        };
        let began = self.read_fact("clock.now", &[]).unwrap_or(Value::None);
        let begun = Recorder::begin(&path, head.line(began));
        self.recorder = Some(begun.map_err(|why| format!("{path}: {why}"))?);
        Ok(())
    }

    /// Goes on with the run by an answer to what it asked. `waited` says that the run
    /// had nothing left to do but wait for it.
    fn answers_run(&mut self, run: &mut Run, id: u32, reply: Reply, waited: bool) -> Needs {
        if let Some(recorder) = &mut self.recorder {
            recorder.answer(id, &reply, waited, run.units());
        }
        let zone = self.zone;
        run.go(Some((id, reply)), self, &zone)
    }

    /// A signal ends the run, which has a line in the recording of the run.
    fn records_signal(&mut self, run: &Run, signal: i32) {
        if let Some(recorder) = &mut self.recorder {
            recorder.signal(&sys::name(signal), tools::stopped_at(run), run.units());
        }
    }

    /// The run is let go where it stands. Where it had found the word of the signal by
    /// which that comes, the recording says so: a replay ends the run where it was.
    fn records_the_last(&mut self, run: &Run) {
        self.let_go = true;
        let signal = self.ending.map_or(sys::TERM, |(signal, _)| signal);
        while self
            .recorder
            .as_ref()
            .is_some_and(|recorder| recorder.owes(tools::stopped_at(run)))
        {
            self.records_signal(run, signal);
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

    /// Such a host for one use of a call with `parallel` in another thread, whose run is that
    /// of a rule: does the use, and gives how it ended and what it made for a while. The loop
    /// says when it ends.
    pub(crate) fn does_a_use(
        mut self,
        loaded: &Loaded,
        of: UseApart,
    ) -> (apart::How, Vec<PathBuf>) {
        self.apart = true;
        let how = self.does_apart(loaded, of);
        (how, std::mem::take(&mut self.temps))
    }

    /// The run has what one of its uses in another thread made for a while.
    pub(crate) fn takes_temps(&mut self, temps: Vec<PathBuf>) {
        self.temps.extend(temps);
    }

    /// Under a loop that works every run out and does nothing (`cotl serve --dry-run`):
    /// each call of the run is printed and gives `none` or what is assumed for it.
    pub(crate) fn worked_out(mut self, dry: bool, assume: &[(String, Value)]) -> Self {
        self.options.mode = if dry { RunMode::DryRun } else { RunMode::Run };
        self.assumes(assume.to_vec());
        self
    }

    /// What a run that is worked out assumes.
    fn assumes(&mut self, assume: Vec<(String, Value)>) {
        // What is wrong in it was told before the host had any run.
        self.of_calls = assumed_of_calls(self.host, &assume).unwrap_or_default();
        self.options.assume = assume;
    }

    /// Whether the host holds nothing for the run that ends with the run: no program
    /// that the run started, and no file that it made for a while. Those are the
    /// host's, and nothing of the text says them.
    pub(crate) fn holds_nothing(&self) -> bool {
        self.started.is_empty() && self.temps.is_empty()
    }

    /// Under such a loop: does a use of an action, or begins it, under a number that
    /// the loop gives it.
    pub(crate) fn does_for_a_rule(
        &mut self,
        id: u32,
        action: Arc<str>,
        args: Record,
        at: Origin,
    ) -> Did {
        let wanted = Wanted {
            id,
            action,
            args,
            at,
            apart: false,
            deferred: false,
        };
        self.does(0, true, wanted)
    }

    /// Under such a loop: the run waits for the next line of a stream, under this number.
    pub(crate) fn waits_for_a_line(&mut self, id: u32, stream: u32) {
        let idle_at = self.idle(stream).map(|idle| Instant::now() + idle);
        self.asks.push(Ask {
            id,
            waits: Waits::Line { stream, idle_at },
        });
    }

    /// A stream is not gone through any further.
    pub(crate) fn close(&mut self, stream: u32) {
        let at = self.streams.iter().position(|(of, _)| *of == stream);
        if let Some((_, Source::Asked { program, of })) = at.map(|at| self.streams.remove(at)) {
            self.programs[program].close(of, self.limits);
        }
    }

    /// No stream is gone through any further.
    fn close_all(&mut self) {
        while let Some((stream, _)) = self.streams.last() {
            self.close(*stream);
        }
    }

    /// Under such a loop: the run waits no longer for what it asked under this number.
    /// The programs that did it are sent `signal`, where one is given, and have a while
    /// to end by it, after which what still runs is sent KILL. Nothing waits here: that
    /// comes to pass in the turns of the loop.
    pub(crate) fn gives_up(&mut self, id: u32, signal: Option<i32>) {
        let (given_up, jobs) = std::mem::take(&mut self.jobs)
            .into_iter()
            .partition(|job| job.id == id);
        self.jobs = jobs;
        for mut job in given_up {
            job.let_go_of_output();
            if let Some(signal) = signal {
                job.signal(signal);
            }
            self.dying.push(job);
            self.kill_at = Some(Instant::now() + GRACE);
        }
        self.asks.retain(|ask| ask.id != id);
        self.answers.retain(|(of, _)| *of != id);
    }

    /// Whether programs of steps that were given up are still on their way out: the
    /// deferred steps of the run have their turn after them.
    pub(crate) fn waits_for_the_dying(&self) -> bool {
        !self.dying.is_empty()
    }

    /// Sends those programs one more signal.
    pub(crate) fn tells_the_dying(&mut self, signal: i32) {
        for job in &mut self.dying {
            job.signal(signal);
        }
    }

    /// Looks whether they have ended, and ends those that had their time.
    pub(crate) fn looks_at_the_dying(&mut self, now: Instant) {
        self.dying.retain_mut(|job| !job.has_ended());
        if self.kill_at.is_some_and(|at| now >= at) {
            for mut job in std::mem::take(&mut self.dying) {
                job.kill();
            }
        }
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
        self.close_all();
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
                started.part_with();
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
        let did = match args.into_value() {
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
        self.close_all();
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
                Woke::Answer(id, reply) => self.answers_run(run, id, reply, true),
                Woke::Signal(signal) => {
                    self.records_signal(run, signal);
                    self.end(signal);
                    run.end(self, &zone)
                }
                // The deferred steps have had their time, or a second signal came:
                // the run is let go where it stands.
                Woke::GiveUp => {
                    self.records_the_last(run);
                    return self.ended_at_a_signal();
                }
            };
        }
    }

    /// Goes on with a run from what it needs, one thing after another, each answered
    /// at once where it can be, until the run has ended or waits for an answer that
    /// is not there yet.
    fn advance(&mut self, run: &mut Run, mut needs: Needs) -> Came {
        let zone = self.zone;
        loop {
            // Nothing is assumed for a use that came, and something for others of its name:
            // the run fails there, and what its deferred steps ask is refused.
            if let Some(missed) = &mut self.missed {
                if let Some(refusal) = tools::refusal(&needs, missed) {
                    needs = run.go(Some(refusal), self, &zone);
                    continue;
                }
                if let Needs::Failed(failure) = needs {
                    missed.at = failure.at;
                }
                return Came::Ended(Ended::Failed(missed.clone()));
            }
            // A run that asks its host for one thing after another, each answered
            // at once, never comes to a wait: a signal is looked for here as well.
            // One that came after the run had said how it ended ends nothing, unless
            // the run ended by the word of that signal. Where a loop above this
            // host has the signals, it looks for them between the turns of its runs.
            let over = matches!(needs, Needs::Done(_) | Needs::Failed(_) | Needs::Stopped);
            if !over || run.is_stopped() {
                match self.interrupted(run.is_stopped()) {
                    None => {}
                    // A run that found the word leaves its blocks already, and is
                    // not ended once more: what its other uses had asked is given
                    // up, and answered.
                    Some(Woke::Signal(signal)) if over || run.is_stopped() => {
                        self.records_signal(run, signal);
                        self.end_of_stopped(signal);
                    }
                    Some(Woke::Signal(signal)) => {
                        self.records_signal(run, signal);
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
                                ..
                            } => {
                                let wanted = Wanted {
                                    id,
                                    action,
                                    args,
                                    at,
                                    apart,
                                    deferred: true,
                                };
                                match self.does(run.units(), run.side_by_side(), wanted) {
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
                    Some(_) => {
                        self.records_the_last(run);
                        return Came::Ended(self.ended_at_a_signal());
                    }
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
                    ..
                } => {
                    let wanted = Wanted {
                        id,
                        action,
                        args,
                        at,
                        apart,
                        deferred,
                    };
                    match self.does(run.units(), run.side_by_side(), wanted) {
                        Did::Gave(reply) => self.answers_run(run, id, reply, false),
                        Did::Waits => run.go(None, self, &zone),
                        // What read the output has gone, and the run is being
                        // ended already: what a deferred step writes is let go,
                        // and the step is done, so that the rest of its `defer`
                        // is done as well.
                        Did::Broken if deferred && self.ending.is_some() => {
                            self.answers_run(run, id, let_go(), false)
                        }
                        Did::Broken => {
                            // The run ends as PIPE would end it, and the programs
                            // that its steps wait for are sent that signal: not
                            // the program that a deferred step waits for. Where a
                            // deferred step wrote, the run awaits it still, and
                            // does that `defer` to its end.
                            for job in &mut self.jobs {
                                if !self.put_off.contains(&job.id) {
                                    job.signal(sys::PIPE);
                                }
                            }
                            self.records_signal(run, sys::PIPE);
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
                Needs::Wait { again: true, .. } if self.options.is_dry() => {
                    return Came::Ended(Ended::Done(Value::None));
                }
                Needs::Wait { id, .. } if self.options.is_dry() => {
                    run.go(Some((id, Reply::Go)), self, &zone)
                }
                Needs::Until { id, .. } if self.options.is_dry() => {
                    run.go(Some((id, Reply::AtLimit)), self, &zone)
                }
                Needs::Wait { id, time, .. } => {
                    if let Some(recorder) = &mut self.recorder {
                        recorder.wait(id, time);
                    }
                    let time = Duration::from_micros(u64::try_from(time.0).unwrap_or(0));
                    self.timers.push(Timer {
                        id,
                        at: Instant::now() + time,
                        reply: Reply::Go,
                        at_limit: None,
                    });
                    run.go(None, self, &zone)
                }
                Needs::Until {
                    id, limit, again, ..
                } => {
                    if let Some(recorder) = &mut self.recorder {
                        recorder.until(id, limit, again);
                    }
                    let now = Instant::now();
                    let limit = Duration::from_micros(u64::try_from(limit.0).unwrap_or(0));
                    let running = self.looking_until.take().filter(|_| again);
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
                Needs::Next {
                    id, stream, opens, ..
                } => {
                    if let Some(recorder) = &mut self.recorder {
                        if let Some((fact, args)) = &opens {
                            recorder.opened(stream, fact, args, run.units());
                        }
                        recorder.next(id, stream, run.units());
                    }
                    let opened = match opens {
                        Some((fact, args)) => self.open(stream, &fact, &args),
                        None => Ok(()),
                    };
                    // A line that is there is given at once, and one that is still
                    // to come is waited for with everything else. So is one that is there
                    // where the host is to look at what else the run waits for.
                    let looks = self.in_a_row >= IN_A_ROW;
                    self.in_a_row += u32::from(!looks);
                    match opened.map(|()| match self.asks_for_an_element(id, stream) {
                        Some(ended) => Some(ended),
                        None if looks => None,
                        None => self.line(stream),
                    }) {
                        Err(failure) => self.answers_run(run, id, Reply::Failed(failure), false),
                        Ok(Some(reply)) => self.answers_run(run, id, reply, false),
                        Ok(None) => {
                            let idle_at = self.idle(stream).map(|idle| Instant::now() + idle);
                            self.asks.push(Ask {
                                id,
                                waits: Waits::Line { stream, idle_at },
                            });
                            run.go(None, self, &zone)
                        }
                    }
                }
                Needs::Close { id, stream, .. } => {
                    if let Some(recorder) = &mut self.recorder {
                        recorder.closed(stream);
                    }
                    self.close(stream);
                    run.go(Some((id, Reply::Go)), self, &zone)
                }
                // A thread does the use, and its answer comes with the others.
                Needs::Use { id, of, .. } => match &mut self.workers {
                    Some(workers) => {
                        workers.hand(id, Handed::Use { of, file: 0 });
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
                        self.ending.is_none() || failure.message != tools::NOT_ASKED,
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
    /// `units` is what the run has counted, for its recording, and `beside` whether the
    /// use is one of several that go on side by side.
    fn does(&mut self, units: u64, beside: bool, wanted: Wanted) -> Did {
        let Wanted {
            id,
            action,
            args,
            at,
            apart,
            deferred,
        } = wanted;
        if self.options.trace && !self.options.is_dry() {
            trace(self.host, self.told(&at.file), &at, &action, &args);
        }
        if self.recorder.is_some() {
            let told = recording::at(self.told(&at.file), &at);
            if let Some(recorder) = &mut self.recorder {
                let is_free = recording::is_free(self.host, &action);
                recorder.call((id, is_free), &action, &args, &told, units);
            }
        }
        let did = if self.options.is_dry() {
            self.would_call(&at, &action, &args)
        } else if self.apart && tools::of_run(self.host, &action) {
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
            // A use apart is one of several that go on side by side.
            self.call(id, &action, &args, beside || self.apart)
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
        self.has_time_to_tidy(signal);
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
            // The end of a program wakes the wait through the signals, and that of what it
            // started is looked for.
            let left = if self.jobs.iter().any(Job::is_looked_for) {
                left.min(programs::LOOK)
            } else {
                left
            };
            let millis = left.as_micros().div_ceil(1000) as u64;
            sys::wait(&[self.signals.fd()], Some(millis));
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
        files::let_go()
    }

    /// From the first signal on the deferred steps have a while. Under a loop that has many
    /// runs it is the loop that says when it is over.
    fn has_time_to_tidy(&mut self, signal: i32) {
        let most = if self.hosted { A_LONG_TIME } else { TIDY };
        self.ending
            .get_or_insert_with(|| (signal, Instant::now() + most));
    }

    /// A signal ends a run that found the word of the host itself. Such a run leaves
    /// its blocks, and awaits what its other uses side by side had asked: each of
    /// those things is given up here and answered at once, so that its use goes on
    /// and is ended in its turn, with its deferred steps.
    fn end_of_stopped(&mut self, signal: i32) {
        if let Some(workers) = &mut self.workers {
            workers.tell(signal);
        }
        self.has_time_to_tidy(signal);
        let given_up = || Reply::Failed(files::let_go());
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
                Waits::Line { stream, .. } => {
                    self.close(stream);
                    Reply::Ended
                }
                Waits::End { .. }
                | Waits::Stop { .. }
                | Waits::StopPid { .. }
                | Waits::EndPid { .. }
                | Waits::Write { .. }
                | Waits::Files { .. }
                | Waits::Http(_)
                | Waits::Answer(_)
                | Waits::Outside => given_up(),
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
        for job in &mut self.jobs {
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
            for job in &mut self.jobs {
                if stopped || !self.put_off.contains(&job.id) {
                    job.signal(first.signal);
                }
            }
        } else {
            for job in &mut self.jobs {
                if stopped || !self.put_off.contains(&job.id) {
                    job.signal_was_sent(first.signal);
                }
            }
        }
        self.twice = self.ending.is_some() || second;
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

    /// The value that a run that is worked out assumes for every use of an action or a fact.
    fn assumed(&self, name: &str) -> Option<&Value> {
        let mut assumed = self.options.assume.iter().rev();
        assumed.find(|(of, _)| of == name).map(|(_, value)| value)
    }

    /// The value that it assumes for a use of a fact. It is a failure where a value is assumed
    /// for other uses of the fact only: the fact is not read then, and no fact after it.
    fn assumed_of_fact(&mut self, name: &str, args: &[Value]) -> Fallible<Option<Value>> {
        // A run that is done assumes nothing.
        if self.options.assume.is_empty() {
            return Ok(None);
        }
        if let Some(missed) = &self.missed {
            return Err(missed.clone());
        }
        if let Some(given) = self.of_calls.of_fact(name, args) {
            return given.clone().map(Some);
        }
        if let Some(value) = self.assumed(name) {
            return Ok(Some(value.clone()));
        }
        match self.of_calls.missed_fact(name, args) {
            Some(missed) => Err(self.misses(missed, None)),
            None => Ok(None),
        }
    }

    /// Notes that a use came for which nothing is assumed, and gives the failure that it has.
    fn misses(&mut self, message: String, at: Option<&Origin>) -> Box<Failure> {
        let mut failure = Failure::new(FailureCode::Limit, message);
        failure.at = at.cloned();
        self.missed.get_or_insert(failure).clone()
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
        if let Some(failure) = tools::never_gives(self.host, action, args) {
            return Did::Gave(Reply::Failed(failure));
        }
        let given = self.of_calls.of_action(action, args).cloned();
        if let Some(given) = given.or_else(|| self.assumed(action).cloned().map(Ok)) {
            return Did::Gave(given.map_or_else(Reply::Failed, Reply::Gave));
        }
        Did::Gave(match self.of_calls.missed_action(action, args, self.host) {
            Some(missed) => Reply::Failed(self.misses(missed, Some(at))),
            None => Reply::Gave(Value::None),
        })
    }

    /// Whether a run that is worked out reads no standard input: at a terminal it
    /// would wait for a person who was asked for nothing.
    fn no_input(&self) -> bool {
        self.options.is_dry() && io::stdin().is_terminal()
    }

    /// Begins a stream of which a run that is worked out assumes the elements. Whether it did.
    pub(crate) fn opens_as_assumed(
        &mut self,
        stream: u32,
        fact: &str,
        args: &[Value],
    ) -> Fallible<bool> {
        let host = self.host;
        let of_program = |fact: &str| tools::from_program(host, fact).is_some();
        // In a run that is worked out, a stream that is assumed gives the elements
        // of the list that is assumed for it, and the lines of a program are none, as the
        // elements of a pack that comes from a program, since no program is started.
        let given = match self.assumed_of_fact(fact, args)? {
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
            None if self.options.is_dry() && (fact == "proc.lines" || of_program(fact)) => {
                Some(VecDeque::new())
            }
            None if fact == "script.lines" && self.no_input() => Some(VecDeque::new()),
            None => None,
        };
        let is_given = given.is_some();
        self.streams
            .extend(given.map(|given| (stream, Source::Given(given))));
        Ok(is_given)
    }

    /// Begins a stream: the fact that gives it, with its arguments.
    pub(crate) fn open(&mut self, stream: u32, fact: &str, args: &[Value]) -> Fallible<()> {
        if self.apart && tools::of_run(self.host, fact) {
            return Err(of_run(fact));
        }
        if self.opens_as_assumed(stream, fact, args)? {
            return Ok(());
        }
        let of_program = tools::from_program(self.host, fact).is_some();
        let source = match (fact, args) {
            _ if of_program => {
                let pack = tools::from_program(self.host, fact).map_or("", Pack::name);
                let Some(program) = self.programs.iter().position(|of| of.pack() == pack) else {
                    return Err(Failure::new(
                        FailureCode::Refused,
                        format!("this host has no program for {fact}"),
                    ));
                };
                // As for a use of an action: what the script has written stands first.
                let _ = io::stdout().flush();
                let of = self.programs[program].open(fact, args, self.limits, &self.cwd)?;
                Source::Asked { program, of }
            }
            ("file.lines", [Value::Text(path), more @ ..]) => Source::File {
                file: self.to_read(path)?.file,
                lines: Lines::new(self.limits.text, replaces(more.first())),
                path: path.as_str().to_owned(),
                raw: given_raw(more.get(1)),
            },
            ("script.lines", more) => Source::Input {
                idle: idles_for(more.first())?,
                raw: given_raw(more.get(1)),
            },
            ("proc.lines", [program, more @ ..]) => match self.program(program) {
                Some(program) if self.started[program].is_read() => Source::Program {
                    program,
                    idle: idles_for(more.first())?,
                    raw: given_raw(more.get(1)),
                },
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

    /// Asks the program of a pack for the next element of a stream, where the stream is one of
    /// that pack. What is given is how the stream has ended, where that is known without the
    /// program.
    fn asks_for_an_element(&mut self, id: u32, stream: u32) -> Option<Reply> {
        let at = self.streams.iter().position(|(of, _)| *of == stream)?;
        let Source::Asked { program, of } = self.streams[at].1 else {
            return None;
        };
        let ended = self.programs[program].next(id, of, self.limits)?;
        self.streams.remove(at);
        Some(ended)
    }

    /// The next line of a stream; that it has ended; a failure; or nothing, where
    /// the line is still to come.
    pub(crate) fn line(&mut self, stream: u32) -> Option<Reply> {
        let Some(at) = self
            .streams
            .iter()
            .position(|(number, _)| *number == stream)
        else {
            return Some(Reply::Ended);
        };
        let reply = match &mut self.streams[at].1 {
            Source::File {
                file,
                lines,
                path,
                raw,
            } => loop {
                if let Some(reply) = lines.next(path, *raw) {
                    break Some(reply);
                }
                // A file on a disk can always be read. One that has nothing yet, as
                // a pipe with a name, is waited for with everything else.
                if !sys::wait(&[file.as_fd()], Some(0))[0] {
                    break None;
                }
                match read_more(file, lines, path) {
                    Ok(true) => {}
                    Ok(false) => break None,
                    Err(failure) => break Some(Reply::Failed(failure)),
                }
            },
            Source::Input { raw, .. } => self.stdin.next("the standard input", *raw),
            Source::Program { program, raw, .. } => self.started[*program].line_of(*raw),
            Source::Given(given) => Some(given.pop_front().map_or(Reply::Ended, Reply::Gave)),
            // The program says it, and then it is the answer to what the run asked.
            Source::Asked { .. } => None,
        };
        // A stream whose end or whose failure was told is over.
        if matches!(reply, Some(Reply::Ended | Reply::Failed(_))) {
            self.streams.remove(at);
        }
        reply
    }

    /// Whether a `for` waits for a line of this started program.
    fn is_asked_for_a_line(&self, program: usize) -> bool {
        self.asks.iter().any(|ask| {
            let Waits::Line { stream, .. } = ask.waits else {
                return false;
            };
            self.streams.iter().any(|(number, source)| {
                *number == stream
                    && matches!(source, Source::Program { program: of, .. } if *of == program)
            })
        })
    }

    /// How long a `for` over a stream waits for a line before it is given `none`, where
    /// the stream has such a time.
    fn idle(&self, stream: u32) -> Option<Duration> {
        let source = self.streams.iter().find(|(number, _)| *number == stream);
        match source {
            Some((_, Source::Program { idle, .. } | Source::Input { idle, .. })) => *idle,
            _ => None,
        }
    }

    /// A `for` that has waited as long as its stream lets it is given `none`, unless a
    /// line has come that the host has not read yet: with much else to do it may come
    /// here late.
    fn idles(&mut self, stream: u32) -> Option<Reply> {
        let source = self.streams.iter().find(|(number, _)| *number == stream);
        match source {
            Some((_, Source::Program { program, .. })) => {
                let started = &mut self.started[*program];
                let there = started
                    .reads()
                    .is_some_and(|from| sys::wait(&[from], Some(0))[0]);
                if there {
                    started.read();
                }
            }
            Some((_, Source::Input { .. })) if !self.stdin.has_ended() => {
                let stdin = io::stdin();
                if sys::wait(&[stdin.as_fd()], Some(0))[0] {
                    self.read_input(&stdin);
                }
            }
            _ => {}
        }
        Some(self.line(stream).unwrap_or(Reply::Gave(Value::None)))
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

    /// The name of a file in what is told of it: the script as the person wrote it,
    /// and a file that it uses by its whole path.
    fn told<'f>(&self, file: &'f str) -> &'f str
    where
        'a: 'f,
    {
        if file == self.known { self.file } else { file }
    }

    /// Whether an action is of a pack that a person gave: of a program, or of the source of
    /// a host of rules.
    fn is_given(&self, action: &str) -> bool {
        tools::from_program(self.host, action).is_some()
            || self.hosted && tools::of_source(self.host, action)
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
            "out.print" | "out.error" => print(action == "out.error", args, self.zone),
            "out.write" if !self.is_given(action) => write_out(args),
            "script.fail" => Did::Gave(Reply::Failed(script_fail(args))),
            "file.write" => done(files::write(
                path("path"),
                given_bytes(args, "text").unwrap_or_default(),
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
            // A given pack may have had this name before the host had it.
            "proc.bytes" if !self.is_given(action) => {
                match self.asked(Starts::Bytes, args, beside) {
                    Ok(asked) => self.starts(id, Then::Job(asked)),
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.run" | "proc.read" => {
                let starts = if action == "proc.read" {
                    Starts::Read
                } else {
                    Starts::Run
                };
                match self.asked(starts, args, beside) {
                    Ok(asked) => self.starts(id, Then::Job(asked)),
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.start" => match self.how(Starts::Start, args, beside) {
                Ok(how) => self.starts(id, Then::Start(how, flag(args, "stay"))),
                Err(failure) => Did::Gave(Reply::Failed(failure)),
            },
            "proc.write" => match self.writes_to(args) {
                Ok(waits) => {
                    self.asks.push(Ask { id, waits });
                    Did::Waits
                }
                Err(failure) => Did::Gave(Reply::Failed(failure)),
            },
            "proc.wait" => {
                let asked = self.program_of(args).and_then(|program| {
                    let within = duration(args.get_str("within"), "within")?;
                    let rest = gives_the_rest(args, &self.started[program])?;
                    Ok((program, within.map(|within| Instant::now() + within), rest))
                });
                match asked {
                    Ok((program, late_at, rest)) => {
                        // What the program writes is read and kept for a `for`, so that
                        // the program never waits for a reader. Nor does it wait for
                        // more to read: the run writes nothing while it waits here.
                        self.started[program].is_waited_for();
                        self.started[program].close_input();
                        self.asks.push(Ask {
                            id,
                            waits: Waits::End {
                                program,
                                ok: statuses(args),
                                late_at,
                                rest,
                            },
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.stop" => {
                let asked = self.program_of(args).and_then(|program| {
                    let (signal, kill_at) = stops_by(args)?;
                    let rest = gives_the_rest(args, &self.started[program])?;
                    Ok((program, signal, kill_at, rest))
                });
                match asked {
                    Ok((program, signal, kill_at, rest)) => {
                        let started = &mut self.started[program];
                        if rest.is_some() {
                            started.is_waited_for();
                        } else {
                            started.drop_written();
                        }
                        started.close_input();
                        if let Some(refused) = started.stop(signal) {
                            return Did::Gave(refused);
                        }
                        self.asks.push(Ask {
                            id,
                            waits: Waits::Stop {
                                program,
                                kill_at,
                                killed: false,
                                rest,
                            },
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "proc.stop_pid" => self.waits_for(id, stops_pid(args)),
            "proc.wait_pid" => self.waits_for(id, waits_for_pid(args)),
            // A given pack may have had this name before the host had it.
            "ask.confirm" | "ask.text" if !self.is_given(action) => {
                match Question::new(action, args, self.limits.text) {
                    Ok(question) => {
                        self.asks.push(Ask {
                            id,
                            waits: Waits::Answer(question),
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            "http.get" | "http.bytes" | "http.send" | "http.save" if !self.is_given(action) => {
                let now = Instant::now();
                let place = self.host.place();
                match Exchange::begin(action, args, place, self.limits, &self.zone, now) {
                    Ok(exchange) => {
                        let waits = Waits::Http(Box::new(exchange));
                        self.asks.push(Ask { id, waits });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            // An action of a pack that comes from a program: the program does it.
            other if tools::from_program(self.host, other).is_some() => {
                let pack = tools::from_program(self.host, other).map_or("", Pack::name);
                let of = self.programs.iter().position(|of| of.pack() == pack);
                let Some(of) = of else {
                    return Did::Gave(Reply::Failed(Failure::new(
                        FailureCode::Refused,
                        format!("this host has no program for {other}"),
                    )));
                };
                // What the script has written so far stands before what the program
                // writes to its standard error.
                let _ = io::stdout().flush();
                match self.programs[of].ask(id, other, args, self.limits, &self.cwd) {
                    Ok(()) => {
                        self.asks.push(Ask {
                            id,
                            waits: Waits::Outside,
                        });
                        Did::Waits
                    }
                    Err(failure) => Did::Gave(Reply::Failed(failure)),
                }
            }
            // An action of the source of a host of rules: the loop above asks the
            // source for it, and the run waits for what the source says.
            other if self.hosted && tools::of_source(self.host, other) => {
                self.outside.push((id, other.to_owned(), args.clone()));
                Did::Waits
            }
            other => Did::Gave(Reply::Failed(Failure::new(
                FailureCode::Refused,
                format!("{other} is not built in this host yet"),
            ))),
        }
    }

    /// The step waits for the process that it took hold of, or is done where none ran.
    fn waits_for(&mut self, id: u32, held: Fallible<Option<Waits>>) -> Did {
        match held {
            Ok(Some(waits)) => {
                self.asks.push(Ask { id, waits });
                Did::Waits
            }
            Ok(None) => Did::Gave(Reply::Gave(Value::Record(Record::default()))),
            Err(failure) => Did::Gave(Reply::Failed(failure)),
        }
    }

    /// Opens the files that a step names and starts its programs, or waits first for a
    /// file that is a pipe with a name.
    fn starts(&mut self, id: u32, then: Then) -> Did {
        let files = &then.how().files;
        if files.may_wait() {
            let late_at = match &then {
                Then::Job(asked) => asked.late_at,
                Then::Start(..) => None,
            };
            return match Opening::begin(files.clone()) {
                Ok(opening) => {
                    let then = Box::new(then);
                    self.asks.push(Ask {
                        id,
                        waits: Waits::Files {
                            opening,
                            then,
                            late_at,
                        },
                    });
                    Did::Waits
                }
                Err(failure) => Did::Gave(Reply::Failed(failure)),
            };
        }
        match files.open() {
            Ok(opened) => self.start(id, then, opened),
            Err(failure) => Did::Gave(Reply::Failed(failure)),
        }
    }

    /// Starts the programs of a step, whose files are open.
    fn start(&mut self, id: u32, then: Then, opened: Opened) -> Did {
        // What the script has written so far stands before what the program writes.
        let _ = io::stdout().flush();
        let started = match then {
            Then::Job(asked) => match Job::start(id, asked, opened) {
                Ok(job) => {
                    self.jobs.push(job);
                    return Did::Waits;
                }
                Err(failure) => Err(failure),
            },
            Then::Start(how, stay) => Started::start(&how, opened, stay, self.limits.text),
        };
        match started {
            Ok(started) => {
                let given = started.given();
                self.started.push(started);
                Did::Gave(Reply::Gave(given))
            }
            Err(failure) => Did::Gave(Reply::Failed(failure)),
        }
    }

    /// What `proc.write` was asked for, from its arguments.
    fn writes_to(&self, args: &Record) -> Fallible<Waits> {
        let program = self.program_of(args)?;
        let within = duration(args.get_str("within"), "within")?;
        let close = flag(args, "close");
        let given = match args.get_str("text") {
            // A text that holds nothing is one: a loop may come to it.
            Some(given @ (Value::Text(_) | Value::Bytes(_))) => given.clone(),
            _ if close => Value::text(""),
            _ => {
                return Err(bad(
                    "proc.write takes a `text`, or `close=true`, or both".to_owned()
                ));
            }
        };
        if self.started[program].input().is_none() {
            return Err(bad(format!(
                "the standard input of {} is not open: proc.start opens it with \
                 `input_open=true`, and `close=true`, proc.wait and proc.stop close it",
                self.started[program].name()
            )));
        }
        Ok(Waits::Write {
            program,
            given,
            wrote: 0,
            close,
            late_at: within.map(|within| Instant::now() + within),
        })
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
        let asked =
            |ask: &Ask| ask.id == id && matches!(ask.waits, Waits::Outside | Waits::Line { .. });
        if let Some(at) = self.asks.iter().position(asked) {
            let ask = self.asks.remove(at);
            // A stream whose end or whose failure is told is over.
            if let Waits::Line { stream, .. } = ask.waits
                && !matches!(reply, Reply::Gave(_))
            {
                self.streams.retain(|(of, _)| *of != stream);
            }
            self.answers.push_back((id, reply));
        }
    }

    /// What `proc.run`, `proc.read` or `proc.bytes` was asked for, from its arguments.
    fn asked(&self, starts: Starts, args: &Record, beside: bool) -> Fallible<Asked> {
        let how = self.how(starts, args, beside)?;
        let keeps = matches!(how.output, To::Take) || how.errors == Errors::Keep;
        if !keeps && !matches!(args.get_str("raw"), None | Some(Value::None)) {
            return Err(bad(
                "`raw` is of the texts that the step gives, and this one keeps none: \
                 `output=\"keep\"` and `errors=\"keep\"` keep them"
                    .to_owned(),
            ));
        }
        let within = duration(args.get_str("within"), "within")?;
        Ok(Asked {
            how,
            ok: statuses(args),
            late_at: within.map(|within| Instant::now() + within),
            gives: match starts {
                Starts::Read => Gives::Text,
                Starts::Bytes => Gives::Bytes,
                Starts::Run | Starts::Start => Gives::Record,
            },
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
            _ if starts.gives_output() => To::Take,
            (Some(_), None) => To::File,
            (Some(_), Some(_)) => {
                return Err(bad(
                    "`to` stands in place of `output`: one of the two".to_owned()
                ));
            }
            (None, Some("drop")) => To::Drop,
            // The step gives it beside the status.
            (None, Some("keep")) if starts == Starts::Run => To::Take,
            // The run takes it, line by line, with `proc.lines`.
            (None, Some("read")) if starts == Starts::Start => To::Take,
            (None, _) => To::Show,
        };
        let given = |name: &str| !matches!(args.get_str(name), None | Some(Value::None));
        if given("invalid") && !matches!(output, To::Take) {
            let taken = if starts == Starts::Start {
                "read"
            } else {
                "keep"
            };
            return Err(bad(format!(
                "`invalid` is of the output that the run takes, and this step gives it none: \
                 `output=\"{taken}\"` does"
            )));
        }
        let errors = match (text(args, "errors_to"), text(args, "errors")) {
            (Some(_), None) => Errors::File,
            (Some(_), Some(_)) => {
                return Err(bad(
                    "`errors_to` stands in place of `errors`: one of the two".to_owned(),
                ));
            }
            (None, Some("drop")) => Errors::Drop,
            (None, Some("output")) => Errors::Output,
            (None, Some("keep")) if starts != Starts::Start => Errors::Keep,
            (None, Some("pipe")) if commands.len() > 1 => Errors::Pipe,
            (None, Some("pipe")) => {
                return Err(bad(
                    "`errors=\"pipe\"` sends what a program writes to its standard error into \
                     the program after it, and this step has no `pipe`"
                        .to_owned(),
                ));
            }
            (None, _) => Errors::Show,
        };
        let input = match (
            given_bytes(args, "input"),
            text(args, "from"),
            flag(args, "input_open"),
        ) {
            (Some(bytes), None, false) => Input::Given(bytes.to_vec()),
            (None, Some(_), false) => Input::File,
            (None, None, true) => Input::Open,
            // The script's own, for a program that is run and shown: unless the script
            // reads its input itself, and unless the program is one of several that go
            // on side by side.
            (None, None, false) if starts == Starts::Run && !self.reads_input && !beside => {
                Input::Script
            }
            (None, None, false) => Input::None,
            _ => {
                return Err(bad(
                    "`input`, `from` and `input_open` each say what the program reads: one of them"
                        .to_owned(),
                ));
            }
        };
        let mask = text(args, "mask").map(files::mask_of).transpose()?;
        let path = |name: &str| text(args, name).map(PathBuf::from);
        Ok(How {
            folder: path("folder").unwrap_or_else(|| self.cwd.clone()),
            env,
            inherit_env: match args.get_str("inherit_env") {
                None | Some(Value::None) => true,
                Some(inherit) => inherit.holds(),
            },
            input,
            output,
            replaces: replaces(args.get_str("invalid")),
            errors,
            files: StepFiles {
                from: path("from"),
                to: path("to"),
                errors_to: path("errors_to"),
                append: flag(args, "append"),
                mask,
            },
            mask,
            commands,
        })
    }

    /// Waits for the first of the things that the run waits for.
    fn wait(&mut self) -> Woke {
        if let Some(recorder) = &mut self.recorder {
            recorder.flush();
        }
        // Its handle takes room of its own once it is asked for.
        let stdin = LazyCell::new(io::stdin as fn() -> io::Stdin);
        loop {
            // What the threads tell comes before a signal is looked for: a use that
            // ended because what read the output had gone ends the run as well.
            self.take_reports();
            // A run that waits here has not found the word of a signal.
            if let Some(woke) = self.interrupted(false) {
                return woke;
            }
            let now = Instant::now();
            let looks = self.in_a_row >= IN_A_ROW;
            if looks {
                self.in_a_row = 0;
            }
            if !looks && let Some((id, reply)) = self.ready(now) {
                return Woke::Answer(id, reply);
            }
            let busy = self.workers.as_ref().is_some_and(Workers::is_busy);
            // In the turn in which it looks, an answer that is made already is passed over.
            if !looks && self.awaits_nothing() && !busy {
                // The run waits, and nothing that this host knows of can answer it.
                return Woke::GiveUp;
            }
            let due = if looks { Some(now) } else { self.due(now) };
            let millis = due.map(|due| {
                let left = due.saturating_duration_since(now);
                // A part of a millisecond is waited as a whole one, so that the time
                // has passed when the wait ends.
                (left.as_micros().div_ceil(1000)) as u64
            });
            let writes = self.writes();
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
            let ready = sys::wait_for(&waited, &writes, millis);
            let signalled = ready[0];
            let told = ready[links..waited.len()].to_vec();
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
    pub(crate) fn ready(&mut self, now: Instant) -> Option<(u32, Reply)> {
        let (id, reply) = self.next_ready(now)?;
        self.put_off.retain(|asked| *asked != id);
        Some((id, reply))
    }

    fn next_ready(&mut self, now: Instant) -> Option<(u32, Reply)> {
        self.start_what_is_open(now);
        for at in 0..self.programs.len() {
            for (id, reply) in self.programs[at].turn(now, self.limits) {
                self.answer_outside(id, reply);
            }
        }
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
        // A time that has come is before a stream, which may have always one more element.
        if let Some(at) = self.timers.iter().position(|timer| timer.at <= now) {
            let timer = self.timers.remove(at);
            if matches!(timer.reply, Reply::Go) {
                self.looking_until = timer.at_limit;
            }
            return Some((timer.id, timer.reply));
        }
        for at in 0..self.asks.len() {
            if let Some(reply) = self.answer(at, now) {
                let ask = self.asks.remove(at);
                return Some((ask.id, reply));
            }
        }
        None
    }

    /// Starts the programs of each step whose files are open by now, and gives up those
    /// whose time has passed.
    fn start_what_is_open(&mut self, now: Instant) {
        let mut at = 0;
        while let Some(ask) = self.asks.get_mut(at) {
            let Waits::Files {
                opening,
                then,
                late_at,
            } = &mut ask.waits
            else {
                at += 1;
                continue;
            };
            let opened = match opening.taken() {
                Some(opened) => opened,
                None if late_at.is_some_and(|late_at| now >= late_at) => {
                    Err(programs::late(then.how().name()))
                }
                None => {
                    at += 1;
                    continue;
                }
            };
            let Ask { id, waits } = self.asks.remove(at);
            let Waits::Files { then, .. } = waits else {
                continue;
            };
            let did = match opened {
                Ok(opened) => self.start(id, *then, opened),
                Err(failure) => Did::Gave(Reply::Failed(failure)),
            };
            if let Did::Gave(reply) = did {
                self.answers.push_back((id, reply));
            }
        }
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
                    ..
                } => Some(self.started[*program].stopping_due(now, *kill_at, *killed)),
                Waits::StopPid {
                    process,
                    kill_at,
                    killed,
                    ..
                } => {
                    let looks = process.file().is_none().then(|| now + programs::LOOK);
                    looks.into_iter().chain((!killed).then_some(*kill_at)).min()
                }
                Waits::EndPid {
                    process,
                    since,
                    late_at,
                    ..
                } => {
                    let waited = now.saturating_duration_since(*since);
                    let looks = process
                        .file()
                        .is_none()
                        .then(|| now + programs::looks_after(waited));
                    looks.into_iter().chain(*late_at).min()
                }
                Waits::Line { idle_at, .. } => *idle_at,
                Waits::Write { late_at, .. } | Waits::Files { late_at, .. } => *late_at,
                Waits::Answer(question) => question.file().is_none().then(|| now + asks::LOOK),
                Waits::Http(exchange) => Some(exchange.due(now)),
                Waits::Outside => None,
            }))
            .chain(self.programs.iter().filter_map(PackProgram::due))
            .chain(self.ending.map(|(_, until)| until))
            .chain(self.kill_at.filter(|_| !self.dying.is_empty()))
            .chain(
                self.dying
                    .iter()
                    .any(Job::is_looked_for)
                    .then(|| now + programs::LOOK),
            )
            .min()
    }

    /// What is read while the run waits: the output and the errors that a step takes,
    /// the standard input and the output of a started program where a `for` waits for a
    /// line of it, the output of a started program that is let go as it comes, and the
    /// word that the files of a step are open.
    pub(crate) fn reads(&self) -> Vec<Reads> {
        let mut reads: Vec<Reads> = Vec::new();
        for at in 0..self.jobs.len() {
            reads.push(Reads::Job(at, Which::Output));
            reads.push(Reads::Job(at, Which::Errors));
        }
        for ask in &self.asks {
            let stream = match ask.waits {
                Waits::Line { stream, .. } => stream,
                Waits::Files { .. } => {
                    reads.push(Reads::Files(ask.id));
                    continue;
                }
                Waits::StopPid { .. } | Waits::EndPid { .. } => {
                    reads.push(Reads::End(ask.id));
                    continue;
                }
                Waits::Answer(_) => {
                    reads.push(Reads::Terminal(ask.id));
                    continue;
                }
                Waits::Http(_) => {
                    reads.push(Reads::Http(ask.id));
                    continue;
                }
                _ => continue,
            };
            let source = self.streams.iter().find(|(number, _)| *number == stream);
            let from = match source {
                Some((_, Source::Input { .. })) => Reads::Input,
                Some((_, Source::Program { program, .. })) => Reads::Program(*program),
                Some((_, Source::File { .. })) => Reads::File(stream),
                // What is given is never waited for, and the program of a pack is read all
                // the while.
                Some((_, Source::Given(_) | Source::Asked { .. })) | None => continue,
            };
            if !reads.contains(&from) {
                reads.push(from);
            }
        }
        for (at, started) in self.started.iter().enumerate() {
            let is_waited_for = self.asks.iter().any(|ask| {
                let (Waits::End { program, .. } | Waits::Stop { program, .. }) = ask.waits else {
                    return false;
                };
                program == at
            });
            let is_taken = self.streams.iter().any(
                |(_, source)| matches!(source, Source::Program { program, .. } if *program == at),
            );
            if started.drains(is_taken && !is_waited_for) && !reads.contains(&Reads::Program(at)) {
                reads.push(Reads::Program(at));
            }
        }
        // The program of a pack is read all the while: it may say something that no
        // use waits for, and is not held by a pipe that nothing reads.
        reads.extend((0..self.programs.len()).map(Reads::Pack));
        reads
    }

    /// The file to wait on for one of those, where there may be more of it.
    pub(crate) fn file_of<'s>(
        &'s self,
        from: Reads,
        stdin: &'s LazyCell<io::Stdin>,
    ) -> Option<BorrowedFd<'s>> {
        match from {
            Reads::Job(at, which) => self.jobs[at].reads(which),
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
            Reads::Files(id) => self.asks.iter().find_map(|ask| match &ask.waits {
                Waits::Files { opening, .. } if ask.id == id => Some(opening.file()),
                _ => None,
            }),
            Reads::End(id) => self.asks.iter().find_map(|ask| match &ask.waits {
                Waits::StopPid { process, .. } | Waits::EndPid { process, .. } if ask.id == id => {
                    process.file()
                }
                _ => None,
            }),
            Reads::Terminal(id) => self.asks.iter().find_map(|ask| match &ask.waits {
                Waits::Answer(question) if ask.id == id => question.file(),
                _ => None,
            }),
            Reads::Http(id) => self.asks.iter().find_map(|ask| match &ask.waits {
                Waits::Http(exchange) if ask.id == id => exchange.reads(),
                _ => None,
            }),
            Reads::Pack(at) => self.programs[at].reads(),
        }
    }

    /// The files that are waited for until more can be written to them: the standard
    /// input of each started program that a step has more to write to, and that of the
    /// program of a pack that has not taken all that it was told, and the connection of a
    /// request that is not sent yet, or that is still to be there. The next turn asks
    /// the step for its answer, and the program for what it says, which writes.
    pub(crate) fn writes(&self) -> Vec<BorrowedFd<'_>> {
        let mut programs: Vec<usize> = Vec::new();
        for ask in &self.asks {
            if let Waits::Write { program, .. } = ask.waits
                && !programs.contains(&program)
            {
                programs.push(program);
            }
        }
        let input = |program: usize| self.started[program].input();
        let of_packs = self.programs.iter().filter_map(PackProgram::writes);
        let of_requests = self.asks.iter().flat_map(|ask| match &ask.waits {
            Waits::Http(exchange) => exchange.writes(),
            _ => Vec::new(),
        });
        programs
            .into_iter()
            .filter_map(input)
            .chain(of_packs)
            .chain(of_requests)
            .collect()
    }

    /// Takes what one of those gives, once its file can be read.
    pub(crate) fn take(&mut self, from: Reads, stdin: &LazyCell<io::Stdin>) {
        match from {
            Reads::Job(at, which) => self.jobs[at].read(which),
            Reads::Input => self.read_input(stdin),
            Reads::Program(at) => {
                if self.is_asked_for_a_line(at) {
                    self.started[at].read();
                } else {
                    self.started[at].read_ahead();
                }
            }
            // The next turn asks the stream for its line, which reads, the files of the
            // step, the process whether it has ended, the terminal for the answer, and the
            // connection for that of a request.
            Reads::File(_)
            | Reads::Files(_)
            | Reads::End(_)
            | Reads::Terminal(_)
            | Reads::Http(_) => {}
            Reads::Pack(at) => self.programs[at].read(),
        }
    }

    /// The answer to something that was asked, where there is one by now.
    fn answer(&mut self, at: usize, now: Instant) -> Option<Reply> {
        // Of several steps that write to one program, the first writes its text whole
        // before the next begins. Of several that ask, the first has its answer before the
        // next is shown: a line of the person is for the question that it saw.
        let turn = match self.asks[at].waits {
            Waits::Write { program, .. } => !self.asks[..at].iter().any(
                |ask| matches!(ask.waits, Waits::Write { program: other, .. } if other == program),
            ),
            Waits::Answer(_) => {
                let mut before = self.asks[..at].iter();
                !before.any(|ask| matches!(ask.waits, Waits::Answer(_)))
            }
            _ => true,
        };
        match &mut self.asks[at].waits {
            Waits::End {
                program,
                ok,
                late_at,
                rest,
            } => {
                let started = &mut self.started[*program];
                if started.has_ended() {
                    let outcome = started.outcome(ok);
                    Some(match *rest {
                        Some(raw) => started.with_the_rest(outcome, raw),
                        None => outcome,
                    })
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
                rest,
            } => {
                let started = &mut self.started[*program];
                let reply = started.stopping(now, *kill_at, killed)?;
                match (*rest, &reply) {
                    // A program that the system lets nobody stop runs on, and what it wrote
                    // is there for a `for`.
                    (Some(raw), Reply::Gave(_)) => Some(started.with_the_rest(reply, raw)),
                    _ => Some(reply),
                }
            }
            Waits::StopPid {
                process,
                pid,
                kill_at,
                killed,
            } => {
                if process.has_ended() {
                    return Some(Reply::Gave(Value::Record(Record::default())));
                }
                if now >= *kill_at && !*killed {
                    *killed = true;
                    if process.signal(sys::KILL) == sys::Sent::Refused {
                        let refused = programs::refused(&format!("process {pid}"));
                        return Some(Reply::Failed(refused));
                    }
                }
                None
            }
            Waits::EndPid {
                process,
                pid,
                late_at,
                ..
            } => {
                if process.has_ended() {
                    return Some(Reply::Gave(Value::Record(Record::default())));
                }
                let late = late_at.is_some_and(|late_at| now >= late_at);
                late.then(|| Reply::Failed(programs::late(&format!("process {pid}"))))
            }
            Waits::Line { stream, idle_at } => {
                let (stream, idle_at) = (*stream, *idle_at);
                let line = self.line(stream);
                match idle_at {
                    Some(idle_at) if line.is_none() && now >= idle_at => self.idles(stream),
                    _ => line,
                }
            }
            Waits::Write {
                program,
                given,
                wrote,
                close,
                late_at,
            } => {
                let given = match given {
                    Value::Text(text) => text.as_str().as_bytes(),
                    Value::Bytes(bytes) => bytes.as_slice(),
                    _ => &[],
                };
                let started = &mut self.started[*program];
                let gone = |started: &Started, why: &str| {
                    let name = started.name();
                    Reply::Failed(files::io_failure(format!("the input of {name}: {why}")))
                };
                if started.input().is_none() {
                    return Some(gone(started, "another step has closed it"));
                }
                if turn {
                    match started.write(&given[*wrote..]) {
                        Ok(Wrote::All) => {
                            if *close {
                                started.close_input();
                            }
                            return Some(Reply::Gave(Value::None));
                        }
                        Ok(Wrote::Some(more)) => *wrote += more,
                        Ok(Wrote::Gone) => return Some(gone(started, "the program reads no more")),
                        Err(error) => return Some(gone(started, &error.to_string())),
                    }
                }
                let late = late_at.is_some_and(|late_at| now >= late_at);
                late.then(|| Reply::Failed(programs::late(started.name())))
            }
            // The programs of the step are started once its files are open, and the
            // loop above this host answers what it was asked.
            Waits::Answer(question) => turn.then(|| question.turn()).flatten(),
            Waits::Http(exchange) => exchange.turn(self.host.place(), now),
            Waits::Files { .. } | Waits::Outside => None,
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
            // Where a read of it does not wait, another reader may have taken what was there.
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) => {}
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
                apart::How::Gave(gave) => Reply::Gave(gave.into_value()),
                apart::How::Failed(failure) => Reply::Failed(failure.into_failure()),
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
        for job in &mut self.jobs {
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
            let ready = sys::wait(&waited, Some(millis));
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
        self.close_all();
        // The programs of packs end by the end of their input, and have a while for
        // it from here on, in which the rest is ended.
        pack_programs::begin_to_end(&mut self.programs);
        // The started programs, the latest first. A signal that would end a run
        // and comes now makes the rest short: what still runs is sent KILL.
        let mut hurry = !self.early.is_empty();
        for mut started in std::mem::take(&mut self.started).into_iter().rev() {
            if !started.stay {
                hurry = started.end(self.signals, hurry);
            }
        }
        pack_programs::end_all(&mut self.programs, self.signals, hurry || self.twice);
        files::remove_temps(std::mem::take(&mut self.temps));
        let _ = io::stdout().flush();
    }

    /// The text of the standard input, to its end.
    fn input(&mut self) -> Fallible<Value> {
        if let Some(text) = &self.input.text {
            return text.clone();
        }
        let given = match self.input.bytes.clone() {
            Some(read) => read,
            None => self.whole_input(),
        };
        // Bytes that are a text are that text from here on. Of others both are asked for.
        let text = given.and_then(|bytes| match bytes {
            Value::Bytes(bytes) => match std::str::from_utf8(bytes.as_slice()) {
                Ok(text) => Ok(Value::text(text)),
                Err(_) => Err(Failure::new(
                    FailureCode::BadInput,
                    "the standard input is not UTF-8",
                )),
            },
            other => Ok(other),
        });
        self.input.text = Some(text.clone());
        text
    }

    /// The bytes of the standard input, to its end.
    fn input_bytes(&mut self) -> Fallible<Value> {
        match self.input.bytes.clone() {
            Some(read) => read,
            None => self.whole_input(),
        }
    }

    /// Reads the standard input to its end: at the first use, and what it gives is kept.
    /// The lines that a `for` took before are not in it, and after it there are none.
    fn whole_input(&mut self) -> Fallible<Value> {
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
                break Ok(Value::bytes(bytes));
            }
            // The input is waited for together with the signals, so that a person
            // can end a script that waits for what they type.
            let waited = [self.signals.fd(), stdin.as_fd()];
            let ready = sys::wait(&waited, None);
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
                    Err(error)
                        if matches!(
                            error.kind(),
                            io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                        ) => {}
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
        self.input.bytes = Some(given.clone());
        given
    }
}

/// The answer to a deferred step that wrote where what read the output of the
/// host has gone: what it wrote is let go, and the step is done. The run is being
/// ended as PIPE would end it, and does that `defer` to its end.
pub(crate) fn let_go() -> Reply {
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
        sys::wait(&[signals.fd()], None);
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
    let packs: Result<Vec<Pack>, String> = shared
        .packs
        .iter()
        .map(|text| crate::pack_of_program(text).map_err(|error| error.to_string()))
        .collect();
    let host = packs.and_then(|packs| {
        // The host that handed this over has taken the place, by who named it.
        crate::host_named(shared.place.as_deref(), &packs, NamedBy::Person)
            .map_err(|error| error.to_string())
    });
    let loaded = host.and_then(|host| {
        match load(&shared.known, &shared.text, &host, &mut Again(&shared.used)) {
            Ok(loaded) => Ok((host, loaded)),
            Err(found) => Err(found
                .iter()
                .find(|finding| finding.is_error())
                .map_or_else(String::new, |finding| finding.message.clone())),
        }
    });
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
            Handed::Use { of, .. } => (script.does_apart(&loaded, of), false),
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
    sys::is_of_a_host();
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
                        Some(ToProcess::End(signal)) => sys::tell(0, signal, true),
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
    say_what_runs_on(&shared.known, &programs::taken_run_on());
    0
}

/// What ended a wait.
enum Woke {
    Answer(u32, Reply),
    Signal(i32),
    GiveUp,
}

/// `out.print` and `out.error`: the value as a text with values writes it, and
/// then `end`.
pub(crate) fn print(to_errors: bool, args: &Record, zone: Shows) -> Did {
    let mut written = String::new();
    let value = args.get_str("text").unwrap_or(&Value::None);
    if let Value::Bytes(_) = value {
        return Did::Gave(Reply::Failed(Failure::new(
            FailureCode::WrongKind,
            if to_errors {
                "out.error writes a text, and these are bytes: `hex.encode` gives a text of them"
            } else {
                "out.print writes a text, and these are bytes: `out.write` writes them as they \
                 are, and `hex.encode` gives a text of them"
            },
        )));
    }
    if let Err(failure) = ops::show(value, &zone, &mut written) {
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

/// `out.write`: the bytes as they are, on the standard output.
pub(crate) fn write_out(args: &Record) -> Did {
    let mut out = io::stdout().lock();
    let bytes = given_bytes(args, "data").unwrap_or_default();
    match out.write_all(bytes).and_then(|()| out.flush()) {
        Ok(()) => Did::Gave(Reply::Gave(Value::None)),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Did::Broken,
        Err(error) => Did::Gave(Reply::Failed(files::io_failure(format!(
            "the standard output: {error}"
        )))),
    }
}

/// The status of a run that has ended, with the line for a failure on the
/// standard error.
pub(crate) fn status_of(ended: Ended, file: &str, known: &str) -> u8 {
    let failure = match ended {
        Ended::Done(_) => return 0,
        // 128 and the signal's number, and nothing is printed.
        Ended::Signal(signal) => return 128u8.saturating_add(signal as u8),
        Ended::Failed(failure) => failure,
    };
    if let Some(errors) = kept_errors(&failure) {
        tell_errors(errors);
    }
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
            let _ = write!(
                line,
                "{}:{}: ",
                if &*at.file == known { file } else { &at.file },
                at.line
            );
        } else {
            let _ = write!(line, "{}: ", file);
        }
        let _ = write!(line, "{}: ", failure.code.as_str());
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

/// Prints a call of an action before it is done, as a file writes it, with its file and
/// line on the standard error.
pub(crate) fn trace(host: &Host, file: &str, at: &Origin, action: &str, args: &Record) {
    let written = host.written_most(action, args, WRITTEN);
    let call = written.unwrap_or_else(|| format!("{action} …"));
    let line = Some(i64::from(at.line));
    let fields = vec![("call", Value::text(&call))];
    told::at("call", file, line, &call, fields);
}

/// `script.fail`: it always fails, with the message and the status that it is given.
pub(crate) fn script_fail(args: &Record) -> Box<Failure> {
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
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let given = self.read_fact(name, args);
        if let Some(recorder) = &mut self.recorder {
            recorder.fact(name, args, &given);
        }
        given
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        let given = self.read_of_file(file, name);
        if let Some(recorder) = &mut self.recorder {
            recorder.fact(name, &[], &given);
        }
        given
    }

    /// A line that is there. A run that is written down asks for each line, and so does one
    /// that a signal ends: the loop of the host sees to both. It has its turn after some
    /// elements in any case, to look at what else the run waits for.
    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        if self.in_a_row >= IN_A_ROW
            || self.recorder.is_some()
            || self.ending.is_some()
            || !self.early.is_empty()
            || sys::pending()
        {
            return None;
        }
        self.in_a_row += 1;
        self.line(stream)
    }
}

impl Script<'_> {
    /// The file at a path of the script, open to be read by a fact.
    fn to_read(&self, path: &Text) -> Fallible<ToRead> {
        ToRead::open(path.as_str(), &self.standard.path(path.as_str()))
    }

    /// Gives a fact that depends on the file that asks for it. In the script itself the
    /// folder is `script.dir`, also where it has no file.
    fn read_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        if let Some(assumed) = self.assumed_of_fact(name, &[])? {
            return Ok(assumed);
        }
        match name {
            "script.here" if file == self.known => self.read_fact("script.dir", &[]),
            "script.here" => Ok(Value::text(files::folder_of_file(file))),
            _ => self.read_fact(name, &[]),
        }
    }

    /// Gives a fact as it is now.
    fn read_fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if self.apart && tools::of_run(self.host, name) {
            return Err(of_run(name));
        }
        if let Some(assumed) = self.assumed_of_fact(name, args)? {
            return Ok(assumed);
        }
        if self.no_input() {
            match name {
                "script.input" => return Ok(Value::text("")),
                "script.bytes" => return Ok(Value::bytes(Vec::new())),
                _ => {}
            }
        }
        // Of the standard pack, but for the wait of a pipe.
        if let ("file.read", [Value::Text(path), invalid @ ..]) = (name, args) {
            let file = self.to_read(path)?;
            return files::read(path.as_str(), file, replaces(invalid.first()), self.limits);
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
            "file.stat" => match args {
                [Value::Text(path), follow @ ..] => {
                    files::stat(path.as_str(), follow.first().is_some_and(Value::holds))?
                }
                _ => return one().map(|_| Value::None),
            },
            "file.glob" => files::glob(one()?, self.limits)?,
            "file.sha256" => match args {
                [Value::Text(path), part @ ..] => {
                    files::sha256(path.as_str(), self.to_read(path)?, part)?
                }
                _ => return one().map(|_| Value::None),
            },
            "file.hmac_sha256" => match args {
                [Value::Text(path), Value::Bytes(key), part @ ..] => {
                    let file = self.to_read(path)?;
                    files::hmac_sha256(path.as_str(), file, key.as_slice(), part)?
                }
                _ => {
                    return Err(Failure::new(
                        FailureCode::WrongKind,
                        "file.hmac_sha256 takes a text and bytes",
                    ));
                }
            },
            "file.bytes" => match args {
                [Value::Text(path), part @ ..] => {
                    let file = self.to_read(path)?;
                    files::bytes(path.as_str(), file, part, self.limits)?
                }
                _ => return one().map(|_| Value::None),
            },
            "proc.which" => which(one()?),
            "script.path" if self.known.ends_with(NO_FILE) => return Err(no_path()),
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
            "script.tool" => match TOOL.get().and_then(Option::as_ref) {
                Some(tool) => path(tool),
                None => {
                    return Err(files::io_failure(
                        "the system does not say which program runs the script".to_owned(),
                    ));
                }
            },
            "script.terminal" => Value::bool(io::stdout().is_terminal()),
            "script.input" => self.input()?,
            "script.bytes" => self.input_bytes()?,
            other => {
                return Err(Failure::new(
                    FailureCode::NotThere,
                    format!("this host has no fact `{other}`"),
                ));
            }
        })
    }
}
