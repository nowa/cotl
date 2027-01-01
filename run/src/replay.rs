//! A run that is done again from its recording (RFC 0018, "A recording and its replay").
//!
//! Nothing is done outside: each answer that the run is given is one of the recording.
//! A script that was not changed asks what it asked then, and the replay holds it to
//! every line. One that was changed is held to the order of its calls and of their
//! answers: what it prints is its own, and a fact is given where the recording has it
//! before the next line of that order.

use std::collections::{BTreeSet, VecDeque};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::tools::{self, ops};
use cotl_core::{
    ActionHead, Facts, Failure, FailureCode, Fallible, Host, Loaded, Needs, Origin, ParamType,
    Record, Reply, Run, Value,
};

use crate::files;
use crate::recording::{
    self, Head, LINE, Row, Rows, SourceFile, Unread, What, alike, is_free, plain, written,
};
use crate::script::{self, Did, Ended, Shows, tell};
use crate::sys;
use crate::tables::HashMap;

/// The facts that a recording has in its first line: no step of a run changes them.
pub(crate) const OF_THE_RUN: &[&str] = &[
    "script.path",
    "script.dir",
    "script.cwd",
    "script.tool",
    "script.os",
    "script.arch",
    "script.terminal",
];

/// The status of a replay that came to a question which its recording does not answer,
/// and of one that did not begin.
const UNANSWERED: u8 = 2;
/// How many units a changed script counts more than the run did before the signal of the
/// recording ends it where it computes.
const MORE: u64 = 100_000;
/// The word that ends the run where a signal came while it read a fact.
static WORD: AtomicBool = AtomicBool::new(false);
/// The most bytes of a call that a message shows.
const SHOWN: usize = 300;

/// What is replayed.
pub(crate) struct Of<'a> {
    /// The recording.
    pub(crate) path: &'a str,
    /// The script as the person wrote it, and the name under which it was loaded.
    pub(crate) file: &'a str,
    pub(crate) known: &'a str,
    pub(crate) host: &'a Host,
    pub(crate) loaded: &'a Loaded,
    pub(crate) trace: bool,
}

impl Of<'_> {
    fn told<'f>(&'f self, file: &'f str) -> &'f str {
        if file == self.known { self.file } else { file }
    }

    /// A call for a message: as a file writes it, and cut where it is long.
    fn call(&self, action: &str, args: &Record) -> String {
        let whole = self.host.written_most(action, args, SHOWN);
        whole.unwrap_or_else(|| format!("{action} …"))
    }
}

/// A fact with its arguments for a message, as a file writes it.
fn fact_said(name: &str, args: &[Value]) -> String {
    let given = args.iter().rposition(|value| !matches!(value, Value::None));
    let args = &args[..given.map_or(0, |last| last + 1)];
    if args.is_empty() {
        return name.to_owned();
    }
    let mut said = format!("{name}(");
    for (at, value) in args.iter().enumerate() {
        said.push_str(if at == 0 { "" } else { ", " });
        ops::write_most(value, &mut said, SHOWN);
    }
    said.push(')');
    said
}

/// What a fact or a stream is known by: its name with its arguments. Arguments that no
/// line of a recording holds are known by what no others are. One that was left out at the
/// end counts for nothing: a fact may take an argument now that it did not take when the
/// recording was made.
fn key(name: &str, args: &[Value]) -> String {
    let mut key = format!("{name} ");
    let given = args.iter().rposition(|value| !matches!(value, Value::None));
    for value in &args[..given.map_or(0, |last| last + 1)] {
        if !recording::put(value, &mut key, LINE) {
            return format!("{name} …");
        }
        key.push(' ');
    }
    key
}

/// What the source of a stream is known by, where a `for` may go on with the lines that
/// another left: so it is for a program and for the standard input, however each `for`
/// takes the lines. For a file it is the stream itself.
fn source(name: &str, args: &[Value]) -> String {
    let of = match name {
        "script.lines" => 0,
        "proc.lines" => args.len().min(1),
        _ => args.len(),
    };
    key(name, &args[..of])
}

/// The program of which a call gives what no `for` took, where it is such a call.
fn gives_the_rest<'a>(action: &str, args: &'a Record) -> Option<&'a Value> {
    let is_one = matches!(action, "proc.wait" | "proc.stop")
        && matches!(args.get_str("output"), Some(Value::Text(_)));
    is_one.then(|| args.get_str("program")).flatten()
}

/// What a `wait until` is known by, and a `wait` of a time. No fact has such a name.
const UNTIL: &str = "wait until";

fn wait_of(time: &Value) -> String {
    format!("wait {}", written(time))
}

/// Whether a call has the arguments of one that was recorded, in any order.
fn same(recorded: &Record, args: &Record) -> bool {
    recorded.len() == args.len()
        && recorded
            .iter()
            .all(|(name, value)| args.get(name).is_some_and(|given| alike(value, given)))
}

/// The message of a replay that would give the script lines which it left, and which the
/// run had taken.
fn left_before(does: &str) -> String {
    format!("the script {does}, and it left lines of it before that the run had taken")
}

/// Why a replay goes no further.
struct Stop {
    message: String,
    /// Whether the script is the one of the recording: then this is a fault.
    differs: bool,
    /// The step that asked, where that is known: its file and its line.
    at: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Call,
    Wait,
    Until,
    Next,
}

/// Something that the run asked and was not answered yet.
struct Pending {
    /// Its number in the run, and in the recording.
    id: u32,
    of: u32,
    kind: Kind,
    deferred: bool,
    /// What it is, for a message.
    said: String,
}

/// What came of something that the run asked.
enum Took {
    /// This is its answer, which it is given at once.
    Now(Reply),
    /// It is answered later.
    Later,
    /// The signal of the recording comes first.
    Signal,
    /// What reads the output of the replay has gone.
    Broken,
}

struct Replay<'a> {
    of: &'a Of<'a>,
    exact: bool,
    rows: Rows,
    /// The lines that were read and not passed yet, and the number of the first.
    ahead: VecDeque<Row>,
    first: u64,
    /// Where the readings of each fact stand among them, and the steps that wait for each
    /// time or for a value, by what they are known by.
    places: HashMap<String, VecDeque<u64>>,
    /// The number of a line up to which none is of the order, but for those of `due`.
    seen: u64,
    /// The answers up to there, by what they answer. One that a step of the script comes
    /// to wait for is of the order from then on, and its line is `due`.
    passed_over: HashMap<u32, VecDeque<u64>>,
    due: BTreeSet<u64>,
    /// The facts of the first line, and those that no step can change.
    script: Record,
    constants: HashMap<String, Fallible<Value>>,
    /// The readings that the script was given since the last line of the order.
    given: HashMap<String, Fallible<Value>>,
    /// The units that the run had counted at that line.
    base: u64,
    pending: Vec<Pending>,
    /// Answers that need no line of the recording, for when the run waits.
    ready: VecDeque<(u32, Reply)>,
    /// What the run asked and has no answer to.
    open: Vec<u32>,
    /// The `wait until` that was just told to look again, and is not decided yet.
    looked: Option<u32>,
    /// The streams that are open: the number in the run, and that in the recording.
    streams: Vec<(u32, u32)>,
    /// Those of the recording that the script closed.
    closed: BTreeSet<u32>,
    /// The streams that the recording opened, by their numbers.
    opened: HashMap<u32, String>,
    /// The sources that are read once and of which elements were passed over.
    lost: BTreeSet<String>,
    /// The signal that ends the run, and how often the run found the word of one.
    ending: Option<i32>,
    stops: usize,
    /// Whether the run was let go where the replay has come to.
    let_go: bool,
    /// The calls of the recording that a changed script is not held to.
    free: BTreeSet<u32>,
    stop: Option<Stop>,
}

/// How a replay ended.
enum Over {
    /// As a run does.
    Ended(Ended),
    /// What reads its output has gone.
    Broken,
    Stopped,
}

/// Does a run again from its recording, and gives the status of the tool.
pub(crate) fn run(of: &Of<'_>, head: Head, rows: Rows, sources: &[SourceFile]) -> u8 {
    let known_by = |files: &[SourceFile]| {
        let mut known: Vec<_> = files.iter().map(SourceFile::known_by).collect();
        known.sort_unstable();
        known
            .into_iter()
            .map(|(role, path, hash)| format!("{role} {path} {hash}"))
            .collect::<Vec<_>>()
    };
    let exact =
        head.cotl == env!("CARGO_PKG_VERSION") && known_by(&head.files) == known_by(sources);
    let refused = |why: String| {
        tell(&format!("cotl run: {}: {}", of.path, plain(&why)));
        UNANSWERED
    };
    let Some(entry) = of.loaded.heads().find(|found| found.name == head.entry) else {
        return refused(format!(
            "the run began with the action `{}`, which the script does not have",
            head.entry
        ));
    };
    if let Some(why) = does_not_take(entry, &head.arguments) {
        return refused(why);
    }
    let Some(mut run) = of.loaded.start(&head.entry, head.arguments.clone()) else {
        return refused(format!("the script has no action `{}`", head.entry));
    };
    // Of a replay in the same process before this one there is nothing left.
    WORD.store(false, Ordering::Relaxed);
    run.stop_at(&WORD);
    let mut replay = Replay {
        of,
        exact,
        rows,
        ahead: VecDeque::new(),
        first: 0,
        places: HashMap::default(),
        seen: 0,
        passed_over: HashMap::default(),
        due: BTreeSet::new(),
        script: head.script,
        constants: HashMap::default(),
        given: HashMap::default(),
        base: 0,
        pending: Vec::new(),
        ready: VecDeque::new(),
        open: Vec::new(),
        looked: None,
        streams: Vec::new(),
        closed: BTreeSet::new(),
        opened: HashMap::default(),
        lost: BTreeSet::new(),
        ending: None,
        stops: 0,
        let_go: false,
        free: BTreeSet::new(),
        stop: None,
    };
    if !exact {
        replay.finds_constants();
    }
    let over = if exact {
        replay.goes_as_it_went(&mut run)
    } else {
        replay.goes_along(&mut run)
    };
    match over {
        Over::Broken => 128 + sys::PIPE as u8,
        Over::Stopped => replay.says_why(),
        Over::Ended(ended) => replay.ends(ended),
    }
}

/// Whether a value is of a type. What is in a declared record its run looks at.
fn is_of(kind: &ParamType, value: &Value) -> bool {
    match (kind, value) {
        (ParamType::Text, Value::Text(_))
        | (ParamType::Int, Value::Int(_))
        | (ParamType::Num, Value::Num(_) | Value::Int(_))
        | (ParamType::Duration, Value::Duration(_))
        | (ParamType::Time, Value::Time(_))
        | (ParamType::Bytes, Value::Bytes(_))
        | (ParamType::Bool, Value::Bool(_))
        | (ParamType::List, Value::List(_))
        | (ParamType::Record | ParamType::Named(_), Value::Record(_))
        | (ParamType::Any, _) => true,
        (ParamType::Words, Value::List(words)) => {
            words.iter().all(|word| matches!(word, Value::Text(_)))
        }
        (ParamType::ListOf(of), Value::List(elements)) => {
            elements.iter().all(|element| is_of(of, element))
        }
        (ParamType::NamedList(_, of), Value::List(elements)) => {
            elements.iter().all(|element| is_of(of, element))
        }
        (ParamType::OneOf(texts), Value::Text(text)) => {
            texts.iter().any(|one| one == text.as_str())
        }
        _ => false,
    }
}

/// Why the entry of a script does not take the arguments of a recording, where it does
/// not.
fn does_not_take(entry: &ActionHead, arguments: &Record) -> Option<String> {
    for (name, value) in arguments.iter() {
        let name = name.as_str();
        match entry.params.iter().find(|param| param.name == name) {
            None => {
                return Some(format!(
                    "the run was given `{name}`, and `{}` has no such parameter",
                    entry.name
                ));
            }
            Some(param) if !is_of(&param.kind, value) => {
                return Some(format!(
                    "the run was given `{name}` as {}, and `{}` takes {} there",
                    value.kind().with_article(),
                    entry.name,
                    param.kind.written()
                ));
            }
            Some(_) => {}
        }
    }
    let lacks = |param: &&cotl_core::HeadParam| {
        param.default.is_none() && arguments.get_str(&param.name).is_none()
    };
    let param = entry.params.iter().find(lacks)?;
    Some(format!(
        "`{}` takes `{}`, which the run was not given",
        entry.name, param.name
    ))
}

impl Replay<'_> {
    // The lines of the recording.

    /// The line that stands so many behind the first that is left.
    fn row(&mut self, at: usize) -> &Row {
        while self.ahead.len() <= at {
            let row = self.rows.next();
            let known_by = match &row {
                _ if self.exact => None,
                Row::Fact { name, args, .. } => Some(key(name, args)),
                Row::Wait { time, .. } => Some(wait_of(time)),
                Row::Until { .. } => Some(UNTIL.to_owned()),
                _ => None,
            };
            if let Some(known_by) = known_by {
                let number = self.first + self.ahead.len() as u64;
                self.places.entry(known_by).or_default().push_back(number);
            }
            self.ahead.push_back(row);
        }
        &self.ahead[at]
    }

    fn take(&mut self) -> Row {
        self.row(0);
        self.first += 1;
        self.ahead.pop_front().unwrap_or(Row::Cut)
    }

    /// What the recording has at a line, for a message.
    fn has(&self, row: &Row) -> String {
        let pending = |id: u32| self.pending.iter().find(|asked| asked.of == id);
        match row {
            Row::Fact { name, args, .. } => {
                format!("the recording has {} here", fact_said(name, args))
            }
            Row::Call {
                action, args, at, ..
            } => format!(
                "the recording has {} here ({at})",
                self.of.call(action, args)
            ),
            Row::Stream { fact, args, .. } => {
                format!(
                    "the recording has a `for` over {} here",
                    fact_said(fact, args)
                )
            }
            Row::Next { .. } => "the recording has the next element of a `for` here".to_owned(),
            Row::Closed(_) => "the recording has the end of a `for` here".to_owned(),
            Row::Wait { .. } => "the recording has a `wait` here".to_owned(),
            Row::Until { .. } => "the recording has a `wait until` here".to_owned(),
            Row::Answer {
                id,
                what: What::Look | What::AtLimit,
                ..
            } => match pending(*id) {
                Some(_) => "the recording has one more look of a `wait until` here".to_owned(),
                None => "the recording has a look of a `wait until` here".to_owned(),
            },
            Row::Answer { id, .. } => match pending(*id) {
                Some(asked) => format!("the recording has the answer of {} here", asked.said),
                None => "the recording has an answer here".to_owned(),
            },
            Row::Signal { name, .. } => {
                format!("the recording has the signal {} here", name)
            }
            Row::End { .. } => "the recording ends here".to_owned(),
            Row::Cut => "the recording was cut here".to_owned(),
            Row::Bad(line, Unread::None) => format!("line {line} of the recording is none"),
            Row::Bad(line, Unread::Long) => {
                format!("line {line} of the recording takes more than 256 MiB")
            }
            Row::Bad(line, Unread::Failed(number)) => {
                let why = Unread::error(*number);
                format!("line {line} of the recording cannot be read: {why}")
            }
            Row::Taken => "the recording has nothing here".to_owned(),
        }
    }

    /// The replay goes no further: the script does this, and the recording has another
    /// line there.
    fn stops_at(&mut self, does: &str, row: &Row, at: Option<String>) {
        let has = self.has(row);
        self.stops(format!("the script {does}, and {has}"), row, at);
    }

    fn stops(&mut self, message: String, row: &Row, at: Option<String>) {
        if self.stop.is_none() {
            self.stop = Some(Stop {
                message,
                differs: self.exact && !matches!(row, Row::Cut | Row::Bad(..)),
                at,
            });
        }
    }

    // The run.

    /// Goes on with the run. Where the recording has the word of a signal before the run
    /// asks anything more, the run ends where it did then.
    fn goes(&mut self, run: &mut Run, answer: Option<(u32, Reply)>) -> Needs {
        self.aims(run);
        if let Some((id, _)) = &answer {
            self.open.retain(|open| open != id);
        }
        run.go(answer, self, &Shows::Utc)
    }

    fn aims(&mut self, run: &mut Run) {
        let mut ends = Vec::new();
        let mut base = self.base;
        if self.exact {
            let mut at = 0;
            let mut inside = false;
            loop {
                match self.row(at) {
                    Row::Fact { gave, .. } => inside = files::was_let_go(gave),
                    Row::Signal {
                        units,
                        computing: true,
                        ..
                    } => {
                        base = base.saturating_add(*units);
                        // One that came while a fact was read ends the run behind that
                        // fact, which has this number too, and not before it.
                        ends.push(base.saturating_add(u64::from(inside)));
                        inside = false;
                    }
                    _ => break,
                }
                at += 1;
            }
        } else {
            let next = self.next_of_the_order();
            let mut at = (next - self.first) as usize;
            // A second signal ends the deferred steps, wherever they are.
            while let Row::Signal { units, .. } = self.row(at) {
                base = base.saturating_add(*units).saturating_add(MORE);
                ends.push(base);
                at += 1;
                while matches!(self.row(at), Row::Fact { .. } | Row::Taken) {
                    at += 1;
                }
            }
            if matches!(self.row(at), Row::End { let_go: true, .. }) {
                ends.push(base.saturating_add(MORE));
            }
        }
        tools::end_at_units(run, ends);
    }

    /// What the run found of the word of a signal while it computed.
    fn finds_signals(&mut self, run: &Run) {
        while let Some(at) = tools::stopped_at(run).get(self.stops).copied() {
            self.stops += 1;
            let number = if self.exact {
                self.first
            } else {
                self.next_of_the_order()
            };
            let row = self.row((number - self.first) as usize).clone();
            // Its deferred steps compute where the run was let go.
            if let Row::End {
                let_go: true,
                status,
                ..
            } = row
            {
                self.is_let_go(status);
                return;
            }
            let Row::Signal { name, .. } = &row else {
                self.stops_at("was ended by a signal", &row, None);
                return;
            };
            self.is_signalled(name);
            self.passes(number);
            self.base = at;
            // What the run had asked is given up, and each of it is answered.
            if !self.exact {
                for asked in std::mem::take(&mut self.pending) {
                    let reply = match asked.kind {
                        Kind::Call => Reply::Failed(files::let_go()),
                        Kind::Wait | Kind::Until => Reply::Go,
                        Kind::Next => Reply::Ended,
                    };
                    self.ready.push_back((asked.id, reply));
                }
            }
        }
    }

    fn is_signalled(&mut self, name: &str) {
        let signal = sys::number(name).unwrap_or(sys::TERM);
        self.ending.get_or_insert(signal);
    }

    /// The signal that stands at a line ends the run, where the run is.
    fn is_ended(&mut self, run: &mut Run, number: u64) -> Needs {
        if let Row::Signal { name, .. } = self.row((number - self.first) as usize).clone() {
            self.is_signalled(&name);
        }
        self.passes(number);
        self.base = run.units();
        // The run awaits nothing more but what its deferred steps asked.
        self.pending.retain(|asked| asked.deferred);
        let kept: Vec<u32> = self.pending.iter().map(|asked| asked.id).collect();
        self.ready.retain(|(id, _)| kept.contains(id));
        self.aims(run);
        run.end(self, &Shows::Utc)
    }

    /// The run has ended: by the signal, where there was one.
    fn over(&self, ended: Ended) -> Over {
        Over::Ended(match self.ending {
            Some(signal) => Ended::Signal(signal),
            None => ended,
        })
    }

    /// Prints what a call prints, and gives what came of it.
    fn prints(&self, action: &str, args: &Record) -> Took {
        let did = match action {
            "script.fail" => return Took::Now(Reply::Failed(script::script_fail(args))),
            "out.write" => script::write_out(args),
            _ => script::print(action == "out.error", args, Shows::Utc),
        };
        match did {
            Did::Gave(reply) => Took::Now(reply),
            Did::Broken => Took::Broken,
            Did::Waits => Took::Later,
        }
    }

    /// The run is not gone on with: it is ended by a failure that nothing takes, and what
    /// that failure says is the step that asked last.
    fn unwinds(&mut self, run: &mut Run, mut needs: Needs) -> Option<String> {
        tools::end_at_units(run, Vec::new());
        let limit = || Reply::Failed(no_further());
        // A step that is put off may ask for more: it is not done for long.
        for _ in 0..10_000 {
            let answer = match needs {
                Needs::Failed(failure) => {
                    let at = failure.at?;
                    return Some(recording::at(self.of.told(&at.file), &at));
                }
                Needs::Done(_) | Needs::Stopped => return None,
                Needs::Call { id, .. }
                | Needs::Wait { id, .. }
                | Needs::Until { id, .. }
                | Needs::Next { id, .. }
                | Needs::Use { id, .. } => (id, limit()),
                Needs::Close { id, .. } => (id, Reply::Go),
                Needs::Answers => (self.open.pop()?, limit()),
            };
            self.open.retain(|open| *open != answer.0);
            needs = run.go(Some(answer), self, &Shows::Utc);
        }
        None
    }

    /// Finds the step that asked what the replay stopped at, where that is not known.
    fn finds_the_step(&mut self, run: &mut Run, needs: Needs) {
        if self.stop.as_ref().is_some_and(|stop| stop.at.is_none()) {
            let at = self.unwinds(run, needs);
            if let Some(stop) = &mut self.stop {
                stop.at = at;
            }
        }
    }

    /// Prints a call before it is answered, with `--trace`.
    fn is_told(&self, at: &Origin, action: &str, args: &Record) {
        if self.of.trace {
            script::trace(self.of.host, self.of.told(&at.file), at, action, args);
        }
    }

    /// Notes what the run asks, which it is answered later or at once.
    fn is_asked(&mut self, needs: &Needs) {
        if let Needs::Call { id, .. }
        | Needs::Wait { id, .. }
        | Needs::Until { id, .. }
        | Needs::Next { id, .. } = needs
        {
            self.open.push(*id);
        }
    }

    /// The line of a replay that stopped, and its status.
    fn says_why(&mut self) -> u8 {
        if let Some(stop) = self.stop.take() {
            let at = stop.at.unwrap_or_else(|| self.of.file.to_owned());
            let code = if stop.differs {
                "replay_differs"
            } else {
                "not_recorded"
            };
            tell(&format!("{at}: {code}: {}", plain(&stop.message)));
        }
        UNANSWERED
    }

    // The unchanged script.

    fn goes_as_it_went(&mut self, run: &mut Run) -> Over {
        let mut needs = self.goes(run, None);
        // The `wait until`s that wait: the number of what was asked last, and the first.
        let mut untils: Vec<(u32, u32)> = Vec::new();
        loop {
            self.finds_signals(run);
            if self.stop.is_some() {
                self.finds_the_step(run, needs);
                return Over::Stopped;
            }
            let over = matches!(needs, Needs::Done(_) | Needs::Failed(_) | Needs::Stopped);
            if !over {
                match self.row(0) {
                    // The run was let go where it stood.
                    Row::End {
                        let_go: true,
                        status,
                        ..
                    } => {
                        let status = *status;
                        self.is_let_go(status);
                        return self.over(Ended::Signal(sys::TERM));
                    }
                    Row::Signal {
                        computing: false, ..
                    } => {
                        let ended = self.is_ended(run, self.first);
                        // What a deferred step asked is done still, and answered when
                        // its turn comes.
                        if let Needs::Call {
                            id,
                            action,
                            args,
                            at,
                            deferred: true,
                            ..
                        } = needs
                        {
                            let at = recording::at(self.of.told(&at.file), &at);
                            if let Some(over) = self.calls_as_then(run, id, &action, &args, at) {
                                return over;
                            }
                            if self.stop.is_some() {
                                return Over::Stopped;
                            }
                        }
                        needs = ended;
                        continue;
                    }
                    _ => {}
                }
            }
            self.is_asked(&needs);
            needs = match needs {
                Needs::Call {
                    id,
                    action,
                    args,
                    at,
                    ..
                } => {
                    self.is_told(&at, &action, &args);
                    let at = recording::at(self.of.told(&at.file), &at);
                    if let Some(over) = self.calls_as_then(run, id, &action, &args, at) {
                        return over;
                    }
                    self.goes_on(run, id)
                }
                Needs::Wait { id, time, .. } => {
                    let time = written(&Value::Duration(time));
                    let holds = |row: &Row| matches!(row, Row::Wait { id: of, time: then } if *of == id && written(then) == time);
                    self.expects("waits", holds, None);
                    self.goes(run, None)
                }
                Needs::Until {
                    id, again: true, ..
                } => {
                    untils.push((id, self.looked.unwrap_or(id)));
                    self.goes(run, None)
                }
                Needs::Until { id, limit, .. } => {
                    let limit = written(&Value::Duration(limit));
                    let holds = |row: &Row| matches!(row, Row::Until { id: of, limit: then } if *of == id && written(then) == limit);
                    self.expects("waits until a value holds", holds, None);
                    untils.push((id, id));
                    self.goes(run, None)
                }
                Needs::Next {
                    id, stream, opens, ..
                } => {
                    if let Some((fact, args)) = opens {
                        let wanted = key(&fact, &args);
                        let holds = |row: &Row| matches!(row, Row::Stream { id, fact, args } if *id == stream && key(fact, args) == wanted);
                        let does = format!("goes through {}", fact_said(&fact, &args));
                        self.expects(&does, holds, None);
                        self.base = run.units();
                    }
                    let holds = |row: &Row| matches!(row, Row::Next { id: next, of } if *next == id && *of == stream);
                    self.expects("takes the next element of a `for`", holds, None);
                    self.base = run.units();
                    self.goes_on(run, id)
                }
                Needs::Close { id, stream, .. } => {
                    let holds = |row: &Row| matches!(row, Row::Closed(of) if *of == stream);
                    self.expects("ends a `for`", holds, None);
                    self.goes(run, Some((id, Reply::Go)))
                }
                Needs::Use { id, .. } => self.goes(run, Some((id, Reply::Ended))),
                Needs::Answers => {
                    let row = self.row(0).clone();
                    let Row::Answer {
                        id: of,
                        waited: true,
                        what,
                    } = row
                    else {
                        self.stops_at("waits", &row, None);
                        continue;
                    };
                    self.passes(self.first);
                    let id = match what {
                        What::Look | What::AtLimit => {
                            self.looked = Some(of);
                            let at = untils.iter().position(|(_, first)| *first == of);
                            at.map_or(of, |at| untils.swap_remove(at).0)
                        }
                        _ => of,
                    };
                    self.is_answered(run, id, what)
                }
                Needs::Done(gave) => return self.over(Ended::Done(gave)),
                Needs::Failed(failure) => return self.over(Ended::Failed(failure)),
                Needs::Stopped => return self.over(Ended::Signal(sys::TERM)),
            };
        }
    }
}

impl Replay<'_> {
    /// The next line has to be what the script does.
    fn expects(&mut self, does: &str, holds: impl Fn(&Row) -> bool, at: Option<String>) {
        if self.stop.is_some() {
            return;
        }
        let row = self.row(0).clone();
        if holds(&row) {
            self.passes(self.first);
        } else {
            self.stops_at(does, &row, at);
        }
    }

    /// A call of the unchanged script. What it prints is printed again.
    fn calls_as_then(
        &mut self,
        run: &Run,
        id: u32,
        action: &str,
        args: &Record,
        at: String,
    ) -> Option<Over> {
        let holds = |row: &Row| {
            matches!(row, Row::Call { id: of, action: then, args: given, .. }
                if *of == id && then == action && same(given, args))
        };
        let does = format!("calls {}", self.of.call(action, args));
        self.expects(&does, holds, Some(at));
        if self.stop.is_some() {
            return None;
        }
        if !is_free(self.of.host, action) {
            self.base = run.units();
            return None;
        }
        self.free.insert(id);
        matches!(self.prints(action, args), Took::Broken).then_some(Over::Broken)
    }

    /// Goes on with the unchanged script behind something that it asked: by its answer,
    /// where that was there at once.
    fn goes_on(&mut self, run: &mut Run, id: u32) -> Needs {
        if self.stop.is_none() {
            match self.row(0).clone() {
                Row::Answer {
                    id: of,
                    waited: false,
                    what,
                } if of == id => {
                    self.passes(self.first);
                    return self.is_answered(run, id, what);
                }
                // What read the output had gone: that call ended the run.
                Row::Signal {
                    name,
                    computing: false,
                    ..
                } if name == "PIPE" => return self.is_ended(run, self.first),
                _ => {}
            }
        }
        self.goes(run, None)
    }

    fn is_answered(&mut self, run: &mut Run, id: u32, what: What) -> Needs {
        if !self.free.remove(&id) && !matches!(what, What::Passed) {
            self.base = run.units();
        }
        self.goes(run, Some((id, what.reply())))
    }

    // The changed script.

    /// Reads the whole recording for the facts that no step can change.
    fn finds_constants(&mut self) {
        let reads =
            |fact: &str| matches!(fact, "env" | "env.names" | "script.input" | "script.bytes");
        if !self.of.loaded.facts().any(reads) {
            return;
        }
        let Ok((_, mut rows)) = Rows::open(self.of.path) else {
            return;
        };
        loop {
            match rows.next() {
                // One that a signal let go of was given nowhere: it ends the run there.
                Row::Fact { name, args, gave } if reads(&name) && !files::was_let_go(&gave) => {
                    self.constants.entry(key(&name, &args)).or_insert(gave);
                }
                Row::End { .. } | Row::Cut | Row::Bad(..) => return,
                _ => {}
            }
        }
    }

    /// Whether a line of the recording is one of the order that the script is held to. Of a
    /// line that is none it notes what is needed later: the number of a call that stands in
    /// no order, and an answer that is passed over. Such a line is not looked at again.
    fn sorts(&mut self, at: usize) -> bool {
        self.row(at);
        match &self.ahead[at] {
            Row::Call { id, action, .. } => {
                let free = is_free(self.of.host, action);
                if free {
                    self.free.insert(*id);
                }
                !free
            }
            // One that nothing waits for is of a free call, of a `wait` or a `wait until`
            // that the script does not have, of a `for` that it ended, or of what the
            // signal ended.
            Row::Answer { id, .. } => {
                let waits = self.pending.iter().any(|asked| asked.of == *id);
                if !waits && !self.free.remove(id) {
                    let number = self.first + at as u64;
                    self.passed_over.entry(*id).or_default().push_back(number);
                }
                waits
            }
            Row::Next { of, .. } => !self.closed.contains(of),
            Row::Stream { .. } | Row::Signal { .. } | Row::End { .. } | Row::Cut | Row::Bad(..) => {
                true
            }
            Row::Fact { .. }
            | Row::Closed(_)
            | Row::Wait { .. }
            | Row::Until { .. }
            | Row::Taken => false,
        }
    }

    /// The number of the next line of the order. The answer of a `wait` that the script
    /// has as well ends the look for it: that `wait` passes there.
    fn next_of_the_order(&mut self) -> u64 {
        while let Some(due) = self.due.first().copied() {
            let waited_for = due >= self.first
                && matches!(&self.ahead[(due - self.first) as usize],
                    Row::Answer { id, .. } if self.pending.iter().any(|asked| asked.of == *id));
            if waited_for {
                return due;
            }
            self.due.pop_first();
        }
        self.seen = self.seen.max(self.first);
        while !self.sorts((self.seen - self.first) as usize) {
            self.seen += 1;
        }
        self.seen
    }

    /// Takes the next line that is known by this, where there is one before the next of
    /// the order: its number.
    fn place_before_the_next(&mut self, known_by: &str) -> Option<u64> {
        let next = self.next_of_the_order();
        let places = self.places.get_mut(known_by)?;
        while places.front().is_some_and(|number| *number < self.first) {
            places.pop_front();
        }
        let number = places.front().copied().filter(|number| *number < next)?;
        places.pop_front();
        Some(number)
    }

    /// The line of a number, which has had its turn with this.
    fn taken(&mut self, number: u64) -> Row {
        std::mem::replace(&mut self.ahead[(number - self.first) as usize], Row::Taken)
    }

    /// Passes the lines up to one of them, and that one.
    fn passes(&mut self, number: u64) {
        while self.first <= number {
            let row = self.take();
            if self.exact {
                continue;
            }
            match row {
                // An element of a `for` that the script ended sooner: whoever asks its
                // source for more would be given this one.
                Row::Next { of, .. } if self.closed.contains(&of) => {
                    if let Some(source) = self.opened.get(&of) {
                        self.lost.insert(source.clone());
                    }
                }
                Row::Stream { id, fact, args } => {
                    self.opened.insert(id, source(&fact, &args));
                }
                _ => {}
            }
        }
        self.given.clear();
    }

    /// The next line of the order for something that the script asks. Each `wait` that
    /// passed before it has passed.
    fn comes_to(&mut self) -> (u64, Row) {
        loop {
            let number = self.next_of_the_order();
            let row = self.row((number - self.first) as usize).clone();
            let Row::Answer {
                id,
                what: What::Passed,
                ..
            } = row
            else {
                return (number, row);
            };
            self.passes(number);
            if let Some(asked) = self.answers(id) {
                self.ready.push_back((asked.id, Reply::Go));
            }
        }
    }

    /// Takes what waits for the answer of a number of the recording.
    fn answers(&mut self, of: u32) -> Option<Pending> {
        let at = self.pending.iter().position(|asked| asked.of == of)?;
        Some(self.pending.remove(at))
    }

    fn waits_for(&mut self, id: u32, of: u32, kind: Kind, deferred: bool, said: String) {
        self.pending.push(Pending {
            id,
            of,
            kind,
            deferred,
            said,
        });
        if let Some(answers) = self.passed_over.get_mut(&of) {
            while answers.front().is_some_and(|number| *number < self.first) {
                answers.pop_front();
            }
            self.due.extend(answers.front());
        }
    }

    /// What the script asked under a number has a line of the order, which is passed: its
    /// answer, where that was there at once.
    fn at_once(&mut self, run: &Run, of: u32) -> Option<Reply> {
        self.base = run.units();
        let number = self.next_of_the_order();
        let row = self.row((number - self.first) as usize).clone();
        let Row::Answer {
            id,
            waited: false,
            what,
        } = row
        else {
            return None;
        };
        if id != of {
            return None;
        }
        self.passes(number);
        self.answers(of);
        Some(what.reply())
    }

    fn goes_along(&mut self, run: &mut Run) -> Over {
        let mut needs = self.goes(run, None);
        loop {
            self.finds_signals(run);
            if self.stop.is_some() {
                self.finds_the_step(run, needs);
                return Over::Stopped;
            }
            if self.let_go {
                return self.over(Ended::Signal(sys::TERM));
            }
            self.is_asked(&needs);
            // A `wait until` that does not ask again was decided.
            if !matches!(needs, Needs::Until { again: true, .. }) {
                self.looked = None;
            }
            let (id, took) = match &needs {
                Needs::Call {
                    id,
                    action,
                    args,
                    at,
                    deferred,
                    ..
                } => {
                    self.is_told(at, action, args);
                    let at = recording::at(self.of.told(&at.file), at);
                    let took = self.calls(run, *id, action, args, at, *deferred);
                    if matches!(took, Took::Signal) {
                        let (number, _) = self.comes_to();
                        let ended = self.is_ended(run, number);
                        // What a deferred step asked is done still, and answered when its
                        // turn comes.
                        if *deferred {
                            let at = at_of(self.of, &needs);
                            match self.calls(run, *id, action, args, at, true) {
                                Took::Now(reply) => self.ready.push_back((*id, reply)),
                                Took::Broken => return Over::Broken,
                                Took::Later | Took::Signal => {}
                            }
                        }
                        needs = ended;
                        continue;
                    }
                    (*id, took)
                }
                Needs::Wait { id, time, .. } => {
                    self.waits(*id, &Value::Duration(*time));
                    (*id, Took::Later)
                }
                Needs::Until { id, again, .. } => (*id, self.waits_until(*id, *again)),
                Needs::Next {
                    id, stream, opens, ..
                } => (*id, self.takes_the_next(run, *id, *stream, opens.as_ref())),
                Needs::Close { id, stream, .. } => {
                    if let Some(at) = self.streams.iter().position(|(of, _)| of == stream) {
                        let (_, of) = self.streams.swap_remove(at);
                        self.closed.insert(of);
                    }
                    (*id, Took::Now(Reply::Go))
                }
                Needs::Use { id, .. } => (*id, Took::Now(Reply::Ended)),
                Needs::Answers => {
                    match self.comes(run) {
                        Some((id, reply)) => (id, Took::Now(reply)),
                        None if self.stop.is_some() => (0, Took::Later),
                        None => match self.row_of_the_order() {
                            Row::Signal { .. } => (0, Took::Signal),
                            // The run was let go where it stood.
                            Row::End { status, .. } => (0, self.is_let_go(status)),
                            _ => return self.over(Ended::Signal(sys::TERM)),
                        },
                    }
                }
                Needs::Done(gave) => return self.over(Ended::Done(gave.clone())),
                Needs::Failed(failure) => return self.over(Ended::Failed(failure.clone())),
                Needs::Stopped => return self.over(Ended::Signal(sys::TERM)),
            };
            if self.stop.is_some() {
                continue;
            }
            if self.let_go {
                return self.over(Ended::Signal(sys::TERM));
            }
            needs = match took {
                Took::Now(reply) => self.goes(run, Some((id, reply))),
                Took::Later => self.goes(run, None),
                Took::Broken => return Over::Broken,
                Took::Signal => {
                    let number = self.next_of_the_order();
                    self.is_ended(run, number)
                }
            };
        }
    }

    /// The recording has nothing more, since the host let the run go there. The status of
    /// that says the signal: where a second one came before the host was at the first, no
    /// line has it.
    fn is_let_go(&mut self, status: u8) -> Took {
        self.let_go = true;
        let signal = i32::from(status.saturating_sub(128));
        self.ending.get_or_insert(signal);
        Took::Later
    }

    fn row_of_the_order(&mut self) -> Row {
        let number = self.next_of_the_order();
        self.row((number - self.first) as usize).clone()
    }

    fn calls(
        &mut self,
        run: &Run,
        id: u32,
        action: &str,
        args: &Record,
        at: String,
        deferred: bool,
    ) -> Took {
        if is_free(self.of.host, action) {
            return self.prints(action, args);
        }
        let (number, row) = self.comes_to();
        match &row {
            Row::Signal { .. } => Took::Signal,
            Row::End {
                let_go: true,
                status,
                ..
            } => self.is_let_go(*status),
            Row::Call {
                id: of,
                action: then,
                args: given,
                ..
            } if then == action && same(given, args) => {
                self.passes(number);
                let said = self.of.call(action, args);
                let program = gives_the_rest(action, args).cloned();
                if program.is_some_and(|of| self.lost.contains(&source("proc.lines", &[of]))) {
                    self.stops(left_before(&format!("calls {said}")), &row, Some(at));
                    return Took::Later;
                }
                self.waits_for(id, *of, Kind::Call, deferred, said);
                self.at_once(run, *of).map_or(Took::Later, Took::Now)
            }
            _ => {
                let does = format!("calls {}", self.of.call(action, args));
                self.stops_at(&does, &row, Some(at));
                Took::Later
            }
        }
    }

    /// A `wait` passes where one of the same time passed that the recording has before
    /// its next line of the order, and at once where it has none.
    fn waits(&mut self, id: u32, time: &Value) {
        match self.place_before_the_next(&wait_of(time)) {
            Some(number) => {
                if let Row::Wait { id: of, .. } = self.taken(number) {
                    self.waits_for(id, of, Kind::Wait, false, "a `wait`".to_owned());
                }
            }
            None => self.ready.push_back((id, Reply::Go)),
        }
    }

    fn waits_until(&mut self, id: u32, again: bool) -> Took {
        let said = "a `wait until`".to_owned();
        if again && let Some(of) = self.looked.take() {
            self.waits_for(id, of, Kind::Until, false, said);
            return Took::Later;
        }
        if let Some(number) = self.place_before_the_next(UNTIL)
            && let Row::Until { id: of, .. } = self.taken(number)
        {
            self.waits_for(id, of, Kind::Until, false, said);
            return Took::Later;
        }
        let row = self.row_of_the_order();
        if matches!(row, Row::Signal { .. }) {
            return Took::Signal;
        }
        if let Row::End {
            let_go: true,
            status,
            ..
        } = row
        {
            return self.is_let_go(status);
        }
        self.stops_at("waits until a value holds", &row, None);
        Took::Later
    }

    fn takes_the_next(
        &mut self,
        run: &Run,
        id: u32,
        stream: u32,
        opens: Option<&(String, Vec<Value>)>,
    ) -> Took {
        if let Some((fact, args)) = opens {
            let wanted = key(fact, args);
            let does = format!("goes through {}", fact_said(fact, args));
            let (number, row) = self.comes_to();
            match &row {
                Row::Signal { .. } => return Took::Signal,
                Row::End {
                    let_go: true,
                    status,
                    ..
                } => return self.is_let_go(*status),
                Row::Stream { id: of, fact, args } if key(fact, args) == wanted => {
                    self.passes(number);
                    // Of a file each `for` has every line. The lines of a program and of
                    // the standard input are given once.
                    let once = matches!(fact.as_str(), "proc.lines" | "script.lines");
                    if once && self.lost.contains(&source(fact, args)) {
                        self.stops(left_before(&does), &row, None);
                        return Took::Later;
                    }
                    self.streams.push((stream, *of));
                    self.base = run.units();
                }
                _ => {
                    self.stops_at(&does, &row, None);
                    return Took::Later;
                }
            }
        }
        let of = self.streams.iter().find(|(open, _)| *open == stream);
        let of = of.map(|(_, of)| *of);
        let (number, row) = self.comes_to();
        match &row {
            Row::Signal { .. } => Took::Signal,
            Row::End {
                let_go: true,
                status,
                ..
            } => self.is_let_go(*status),
            Row::Next { id: next, of: from } if Some(*from) == of => {
                self.passes(number);
                let said = "the next element of a `for`".to_owned();
                self.waits_for(id, *next, Kind::Next, false, said);
                self.at_once(run, *next).map_or(Took::Later, Took::Now)
            }
            _ => {
                self.stops_at("takes the next element of a `for`", &row, None);
                Took::Later
            }
        }
    }

    /// The answer that comes while the run waits. Nothing where the recording has a signal
    /// there, or lets the run go; and nothing where it has another line, at which the
    /// replay stops.
    fn comes(&mut self, run: &Run) -> Option<(u32, Reply)> {
        if let Some(ready) = self.ready.pop_front() {
            return Some(ready);
        }
        let number = self.next_of_the_order();
        let row = self.row((number - self.first) as usize).clone();
        match row {
            Row::Answer { id: of, what, .. } => {
                self.passes(number);
                let asked = self.answers(of)?;
                if !matches!(what, What::Passed) {
                    self.base = run.units();
                }
                if matches!(what, What::Look | What::AtLimit) {
                    self.looked = Some(of);
                }
                Some((asked.id, what.reply()))
            }
            Row::Signal { .. } => None,
            Row::End { let_go: true, .. } => None,
            _ => {
                let waits = match self.pending.first() {
                    Some(asked) => format!("waits for the answer of {}", asked.said),
                    None => "waits".to_owned(),
                };
                self.stops_at(&waits, &row, None);
                None
            }
        }
    }

    /// A fact that a changed script reads.
    fn reads(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if args.is_empty()
            && let Some(value) = self.script.get_str(name)
        {
            return Ok(value.clone());
        }
        // The recorded script had no file. The recording has its folder in each case.
        if name == "script.path" && self.script.get_str("script.dir").is_some() {
            return Err(script::no_path());
        }
        let wanted = key(name, args);
        if let Some(gave) = self.constants.get(&wanted) {
            return gave.clone();
        }
        if let Some(number) = self.place_before_the_next(&wanted)
            && let Row::Fact { gave, .. } = self.taken(number)
        {
            self.given.insert(wanted, gave.clone());
            return gave;
        }
        if name != "clock.now"
            && let Some(gave) = self.given.get(&wanted)
        {
            return gave.clone();
        }
        let has = self.has_elsewhere(&wanted);
        let row = self.row_of_the_order();
        self.stops(
            format!("the script reads {}, and {has}", fact_said(name, args)),
            &row,
            None,
        );
        Err(no_further())
    }

    /// Where the recording has a fact that it does not have here.
    fn has_elsewhere(&self, wanted: &str) -> String {
        let none = || "the recording does not have it".to_owned();
        let Ok((_, mut rows)) = Rows::open(self.of.path) else {
            return none();
        };
        let mut before: Option<String> = None;
        let mut found = false;
        loop {
            match rows.next() {
                Row::Fact { name, args, .. } => found |= key(&name, &args) == wanted,
                Row::Call {
                    action, args, at, ..
                } if !is_free(self.of.host, &action) => {
                    let call = format!("{} ({at})", self.of.call(&action, &args));
                    if found {
                        return format!("the recording has it before {call}");
                    }
                    before = Some(call);
                }
                Row::End { .. } | Row::Cut | Row::Bad(..) => {
                    return match before {
                        _ if !found => none(),
                        Some(call) => format!("the recording has it after {call}"),
                        None => "the recording has it elsewhere".to_owned(),
                    };
                }
                _ => {}
            }
        }
    }

    /// The status of a replay that came to the end of the run, with the lines of it on
    /// the standard error.
    fn ends(&mut self, ended: Ended) -> u8 {
        let (of, how) = (self.of, ended.how());
        if !self.exact {
            let status = script::status_of(ended, of.file, of.known);
            self.says_what_is_left();
            return status;
        }
        let row = self.row(0).clone();
        let Row::End {
            how: then,
            status,
            runs_on,
            ..
        } = &row
        else {
            self.stops_at("has ended", &row, None);
            return self.says_why();
        };
        if then != how {
            self.stops(
                format!("the script ended as {how}, and the run ended as {then}"),
                &row,
                None,
            );
            return self.says_why();
        }
        let now = script::status_of(ended, of.file, of.known);
        let now = script::with_what_runs_on(of.file, runs_on, now);
        if now != *status {
            self.stops(
                format!("the script ended with the status {now}, and the run with {status}"),
                &row,
                None,
            );
            return self.says_why();
        }
        now
    }

    /// Says which calls of the recording a changed script did not make.
    fn says_what_is_left(&mut self) {
        let (mut count, mut first) = (0_u64, None);
        loop {
            match self.take() {
                Row::Call {
                    action, args, at, ..
                } if !is_free(self.of.host, &action) => {
                    count += 1;
                    if first.is_none() {
                        let call = self.of.call(&action, &args);
                        first = Some(format!("{call} ({at})"));
                    }
                }
                Row::End { .. } | Row::Cut | Row::Bad(..) => break,
                _ => {}
            }
        }
        if let Some(first) = first {
            let calls = if count == 1 {
                "a call that the script did not make".to_owned()
            } else {
                format!("{count} calls that the script did not make, the first of them")
            };
            tell(&format!(
                "{}: the recording has {calls}: {}",
                self.of.file,
                plain(&first)
            ));
        }
    }
}

/// Where the step stands that makes a call.
fn at_of(of: &Of<'_>, needs: &Needs) -> String {
    match needs {
        Needs::Call { at, .. } => recording::at(of.told(&at.file), at),
        _ => of.file.to_owned(),
    }
}

fn no_further() -> Box<Failure> {
    Failure::new(FailureCode::Limit, "the replay goes no further")
}

impl Facts for Replay<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        let gave = self.gives(name, args);
        // A signal came while the run read the fact, and ended it.
        if files::was_let_go(&gave) {
            WORD.store(true, Ordering::Relaxed);
        }
        gave
    }

    /// A changed script may ask for a folder that the recorded run did not ask for.
    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        if name == "script.here"
            && !self.exact
            && self.stop.is_none()
            && let Some(Value::Text(folder)) = self.script.get_str("script.dir")
        {
            let then = folder_then(folder.as_str(), self.of.known, file);
            return Ok(Value::text(then));
        }
        self.fact(name, &[])
    }
}

/// The folder of a file when the run was recorded, where the script lay in `folder`: as far
/// from there as it is now from the script.
fn folder_then(folder: &str, script: &str, file: &str) -> String {
    let mut path = PathBuf::from(folder);
    for part in Path::new(&files::path_from(script, file)).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            part => path.push(part),
        }
    }
    files::folder_of_file(&path.to_string_lossy())
}

impl Replay<'_> {
    fn gives(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if self.stop.is_some() {
            return Err(no_further());
        }
        if !self.exact {
            return self.reads(name, args);
        }
        let row = self.row(0).clone();
        if let Row::Fact {
            name: then,
            args: given,
            gave,
        } = &row
            && then == name
            && key(then, given) == key(name, args)
        {
            self.passes(self.first);
            return gave.clone();
        }
        self.stops_at(&format!("reads {}", fact_said(name, args)), &row, None);
        Err(no_further())
    }
}
