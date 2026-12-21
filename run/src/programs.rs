//! The programs that a step runs and waits for: `proc.run` and `proc.read` (RFC 0018,
//! "The pack proc"), and how programs are started, for them and for `proc.start`.
//!
//! A command is a list of texts, and each element reaches the program as one argument:
//! nothing here hands a text to a shell. The programs of a `pipe` are started one after
//! another, each reading what the one before it wrote. A step waits for all of them.

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use cotl_core::{Failure, FailureCode, Fallible, Record, Reply, Value};

use crate::sys::{self, End, Sent};

/// How long a program has after TERM before KILL is sent to it.
pub(crate) const GRACE: Duration = Duration::from_secs(5);

/// The `exit_status` of the failure for a program that is not there, which a script
/// that does not handle the failure ends with: what a shell ends with there.
pub(crate) const NOT_THERE: i64 = 127;

/// Where what a program writes goes.
#[derive(Debug)]
pub(crate) enum To {
    /// To the script's own output.
    Show,
    /// Nowhere.
    Drop,
    /// To a file, which is made anew or added to.
    File { path: PathBuf, append: bool },
    /// To the step, which gives it as a text.
    Take,
}

/// Where the standard error of a program goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Errors {
    Show,
    Drop,
    /// With the standard output of the step, in the order of writing.
    Output,
    /// Of each program before the last of a `pipe`, with its own output: into the
    /// program after it. The last one's is shown.
    Pipe,
}

/// The standard input of the first program.
#[derive(Debug)]
pub(crate) enum Input {
    /// The script's own.
    Script,
    /// None: the program reads the end at once.
    None,
    /// A text.
    Text(String),
    /// What the host writes, a piece at a time: the end of a pipe that is read, whose
    /// other end the host holds.
    From(io::PipeReader),
}

/// How programs are started, as the arguments of their step say it.
#[derive(Debug)]
pub(crate) struct How {
    /// The commands: the first, and those of `pipe` after it. None is empty.
    pub(crate) commands: Vec<Vec<String>>,
    pub(crate) folder: PathBuf,
    /// Variables beside those of the script: a value, or `None` to take one away.
    pub(crate) env: Vec<(String, Option<String>)>,
    pub(crate) input: Input,
    pub(crate) output: To,
    pub(crate) errors: Errors,
    /// The mask of the programs for the files that they make, where the step gives one.
    pub(crate) mask: Option<u32>,
}

/// What a step that runs programs and waits for them was asked for.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) how: How,
    /// The statuses that are not a failure.
    pub(crate) ok: Vec<i64>,
    pub(crate) within: Option<Duration>,
    /// Whether a text that is taken keeps the line ends at its end.
    pub(crate) raw: bool,
    /// The most bytes of a text that is taken.
    pub(crate) limit: u64,
}

/// A program that was started: its name for a message, and how it ended once that
/// is known.
#[derive(Debug)]
pub(crate) struct Program {
    pub(crate) name: String,
    pub(crate) child: Child,
    pub(crate) ended: Option<End>,
    /// The system refused the signal that would have ended it: the host waits for it
    /// no longer, and it runs on.
    pub(crate) left: bool,
}

/// The programs that this process was to end and could not, since the system refused
/// the signal: each as a host says it. They are of the process and of no one run, for
/// a use of a call with `parallel` may have met one on a thread of its own.
static RUN_ON: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Notes a program that the host could not end. `what` names it, as `sudo, process 812`.
pub(crate) fn runs_on(what: String) {
    RUN_ON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(what);
}

/// The programs that were noted since this was last asked.
pub(crate) fn taken_run_on() -> Vec<String> {
    std::mem::take(&mut *RUN_ON.lock().unwrap_or_else(PoisonError::into_inner))
}

/// For a test: whether a program with this number is noted, with nothing taken.
#[cfg(test)]
fn is_noted(pid: u32) -> bool {
    let ends = format!(" {pid}");
    RUN_ON
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .any(|what| what.ends_with(&ends))
}

/// The failure of a step that was to end a program which the system does not let
/// this host signal.
pub(crate) fn refused(name: &str) -> Box<Failure> {
    let mut failure = Failure::new(
        FailureCode::Refused,
        format!("the system does not let this host send {name} a signal, and it runs on"),
    );
    failure.is_final = true;
    failure
}

impl Program {
    /// Whether the host still waits for it.
    fn runs(&self) -> bool {
        self.ended.is_none() && !self.left
    }

    /// Sends it KILL: it has not been awaited, so its number is its own. Where the
    /// system refuses that, the program is waited for no longer, and is noted as one
    /// that runs on.
    fn kill(&mut self) {
        if sys::signal(self.child.id(), sys::KILL, false) == Sent::Refused {
            self.left = true;
            runs_on(format!("{}, process {}", self.name, self.child.id()));
        }
    }
}

/// How a program ended, from what the standard library tells of it.
fn end_of(ended: ExitStatus) -> End {
    match (ended.code(), ended.signal()) {
        (Some(code), _) => End::Status(code),
        (None, signal) => End::Signal(signal.unwrap_or(0)),
    }
}

/// What a step gives for programs that have ended, each with its name and in the
/// order of the `pipe`: the status of the last one, or the failure of the step. A
/// status that is not in `ok` fails it with `exit`, and of several the last one's is
/// told. A signal that ended a program fails it with `signal`, but for PIPE at a
/// program before the last: the one after it had read enough.
pub(crate) fn outcome<'p>(
    ends: impl ExactSizeIterator<Item = (&'p str, End)>,
    ok: &[i64],
) -> Result<i64, Box<Failure>> {
    let last = ends.len().saturating_sub(1);
    let mut failed: Option<Box<Failure>> = None;
    let mut status = 0;
    for (at, (name, end)) in ends.enumerate() {
        match end {
            End::Status(code) => {
                if at == last {
                    status = i64::from(code);
                }
                if !ok.contains(&i64::from(code)) {
                    let mut failure = Failure::new(
                        FailureCode::Other("exit".into()),
                        format!("{name} ended with status {code}"),
                    );
                    let mut result = Record::default();
                    result.set("exit_status".into(), Value::Int(i64::from(code)));
                    failure.result = Value::Record(result);
                    failed = Some(failure);
                }
            }
            End::Signal(signal) if signal == sys::PIPE && at < last => {}
            End::Signal(signal) => {
                let signal = sys::name(signal);
                let mut failure = Failure::new(
                    FailureCode::Other("signal".into()),
                    format!("{name} was ended by the signal {signal}"),
                );
                let mut result = Record::default();
                result.set("signal".into(), Value::text(signal));
                failure.result = Value::Record(result);
                failed = Some(failure);
            }
        }
    }
    match failed {
        Some(failure) => Err(failure),
        None => Ok(status),
    }
}

/// The failure of a step that waited longer than its `within`.
pub(crate) fn late(name: &str) -> Box<Failure> {
    Failure::new(
        FailureCode::Other("late".into()),
        format!("{name} took longer than the step waits"),
    )
}

/// The programs of one step, while the step waits for them.
#[derive(Debug)]
pub(crate) struct Job {
    /// The number of what the run asked.
    pub(crate) id: u32,
    programs: Vec<Program>,
    ok: Vec<i64>,
    /// What the last program writes, where the step takes it.
    taken: Option<Taken>,
    raw: bool,
    /// When the step has waited as long as its `within` lets it.
    late_at: Option<Instant>,
    /// Why the programs are being ended before their end, once they are: with TERM
    /// first, and with KILL at the time that stands here.
    ending: Option<(Box<Failure>, Instant)>,
}

/// The output of a step that is taken as a text.
#[derive(Debug)]
struct Taken {
    /// The end of the pipe that the programs write into, until they have closed it.
    from: Option<io::PipeReader>,
    bytes: Vec<u8>,
    limit: u64,
}

fn io_failure(what: &str, error: &io::Error) -> Box<Failure> {
    Failure::new(FailureCode::Other("io".into()), format!("{what}: {error}"))
}

/// A file that holds a text and has no name: the standard input of a program. A pipe
/// would have to be written while the program runs; a file is read at the program's
/// own pace, and is gone with the last that holds it.
fn text_as_file(text: &str) -> io::Result<File> {
    let folder = std::env::temp_dir();
    for attempt in 0..64u32 {
        let name = format!("cotl-input-{}-{attempt}-{}", std::process::id(), nonce());
        let path = folder.join(name);
        // Only the person may open it, for the moment in which it has a name.
        let made = File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path);
        match made {
            Ok(mut file) => {
                // The name is taken away at once: only this file's holders reach it.
                std::fs::remove_file(&path)?;
                file.write_all(text.as_bytes())?;
                file.rewind()?;
                return Ok(file);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("no name is free for a file of input"))
}

/// The file of a step's `to`. Under a mask of the step, a file that is made here has
/// the mode that a program with that mask would give it: it is made with no more,
/// and then given it whole, since the mask of the host takes bits away. A file that
/// was there keeps its mode.
fn file_for_output(path: &Path, append: bool, mask: Option<u32>) -> io::Result<File> {
    let mode = 0o666 & !mask.unwrap_or(0);
    if mask.is_some() {
        let made = File::options()
            .write(true)
            .append(append)
            .create_new(true)
            .mode(mode)
            .open(path);
        match made {
            Ok(file) => {
                file.set_permissions(std::fs::Permissions::from_mode(mode))?;
                return Ok(file);
            }
            // It is there, or a link stands at the path: opened as without a mask,
            // and what a link leads to is made with no more than the mode.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    File::options()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append)
        .mode(mode)
        .open(path)
}

/// A number that differs from one use to the next, for a name that nothing else has.
pub(crate) fn nonce() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // The keys of a new hasher are drawn anew each time.
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// The path that the system is given for a program whose name is a path that is not
/// whole, as `./build.sh`: such a path is taken from the folder that the program starts
/// in, and is made whole here, so that no system takes it from anywhere else. A whole
/// path, and a name that is looked for in `PATH`, are given as they are.
fn from_folder(name: &str, folder: &Path) -> Option<PathBuf> {
    if name.starts_with('/') || !name.contains('/') {
        return None;
    }
    std::path::absolute(folder.join(name)).ok()
}

/// Starts the programs of a step, one after another. With `own_group` they are in a
/// group of processes of their own, which the first of them leads and which has its
/// number. What comes back with them is the end of the pipe that the last one writes
/// into, where the step takes the output.
///
/// One that cannot be started fails the step with `no_program`, and those before it
/// are ended.
pub(crate) fn spawn(
    how: &How,
    own_group: bool,
) -> Fallible<(Vec<Program>, Option<io::PipeReader>)> {
    let last = how.commands.len() - 1;
    // Where the output of the step goes, held once and handed to each program
    // that writes there.
    let (reader, sink): (Option<io::PipeReader>, Option<Sink>) = match &how.output {
        To::Show => (None, None),
        To::Drop => (None, Some(Sink::Null)),
        To::File { path, append } => {
            let file = file_for_output(path, *append, how.mask)
                .map_err(|error| io_failure(&path.display().to_string(), &error))?;
            (None, Some(Sink::File(file)))
        }
        To::Take => {
            let (reader, writer) =
                io::pipe().map_err(|error| io_failure("a pipe for the output", &error))?;
            (Some(reader), Some(Sink::Pipe(writer)))
        }
    };
    let mut programs: Vec<Program> = Vec::with_capacity(how.commands.len());
    // What the program before wrote, for the next one to read.
    let mut previous: Option<Stdio> = None;
    for (at, words) in how.commands.iter().enumerate() {
        let name = words[0].clone();
        let mut command = match from_folder(&name, &how.folder) {
            Some(path) => {
                let mut command = Command::new(path);
                // The first word that the program is handed stays the one that was written.
                command.arg0(&name);
                command
            }
            None => Command::new(&name),
        };
        command.args(&words[1..]).current_dir(&how.folder);
        for (variable, value) in &how.env {
            match value {
                Some(value) => command.env(variable, value),
                None => command.env_remove(variable),
            };
        }
        if own_group {
            // The first leads a new group, and each one after it joins that group.
            let group = programs.first().map_or(0, |first| first.child.id());
            command.process_group(i32::try_from(group).unwrap_or(0));
        }
        let failed = |what: &str, error: &io::Error| io_failure(what, error);
        if let Some(mask) = how.mask {
            sys::with_mask(&mut command, mask);
        }
        let stdin = match (previous.take(), &how.input) {
            (Some(before), _) => before,
            (None, Input::Script) => Stdio::inherit(),
            (None, Input::None) => Stdio::null(),
            (None, Input::Text(text)) => Stdio::from(
                text_as_file(text).map_err(|error| failed("the input of the program", &error))?,
            ),
            (None, Input::From(pipe)) => Stdio::from(
                pipe.try_clone()
                    .map_err(|error| failed("the input of the program", &error))?,
            ),
        };
        command.stdin(stdin);
        let out = |sink: &Option<Sink>| -> io::Result<Stdio> {
            Ok(match sink {
                None => Stdio::inherit(),
                Some(Sink::Null) => Stdio::null(),
                Some(Sink::File(file)) => Stdio::from(file.try_clone()?),
                Some(Sink::Pipe(writer)) => Stdio::from(writer.try_clone()?),
            })
        };
        // With the errors of a program in its pipe, the pipe is made here, so that
        // both of its outputs are the one end; otherwise the system makes it.
        let mut joined = None;
        command.stdout(if at == last {
            out(&sink).map_err(|error| failed("the output of the program", &error))?
        } else if how.errors == Errors::Pipe {
            let (reader, writer) =
                io::pipe().map_err(|error| failed("a pipe between two programs", &error))?;
            let errors = writer
                .try_clone()
                .map_err(|error| failed("a pipe between two programs", &error))?;
            joined = Some((reader, errors));
            Stdio::from(writer)
        } else {
            Stdio::piped()
        });
        let mut after = None;
        command.stderr(match how.errors {
            Errors::Pipe => match joined {
                Some((reader, errors)) => {
                    after = Some(reader);
                    Stdio::from(errors)
                }
                // The last program has no pipe after it.
                None => Stdio::inherit(),
            },
            Errors::Show => Stdio::inherit(),
            Errors::Drop => Stdio::null(),
            // With the output of the step, also for a program before the last:
            // its own output goes to the program after it.
            Errors::Output if sink.is_none() => Stdio::from(
                io::stdout()
                    .as_fd()
                    .try_clone_to_owned()
                    .map_err(|error| failed("the output of the script", &error))?,
            ),
            Errors::Output => {
                out(&sink).map_err(|error| failed("the output of the program", &error))?
            }
        });
        match command.spawn() {
            Ok(mut child) => {
                previous = match after {
                    Some(reader) => Some(Stdio::from(reader)),
                    None => child.stdout.take().map(Stdio::from),
                };
                programs.push(Program {
                    name,
                    child,
                    ended: None,
                    left: false,
                });
            }
            Err(error) => {
                // What was started before it has nothing to write to: it is
                // ended, and awaited so that nothing of it is left. In a group
                // of its own, whatever it has started by now is ended with it:
                // the group's number is its own until its first is awaited.
                if let (true, Some(first)) = (own_group, programs.first()) {
                    let _ = sys::signal(first.child.id(), sys::KILL, true);
                }
                for mut program in programs {
                    program.kill();
                    if !program.left {
                        let _ = program.child.wait();
                    }
                }
                // The system says of a folder that is not there what it says of a
                // program that is not: the message names the one that it was.
                let message = if how.folder.is_dir() {
                    format!("{name} cannot be started: {error}")
                } else {
                    let folder = how.folder.display();
                    format!("{name} cannot be started in {folder}: {error}")
                };
                let mut failure = Failure::new(FailureCode::Other("no_program".into()), message);
                failure.is_final = true;
                // A program that is not there gives the status that a shell gives
                // for one. A folder that is not there is something else.
                if error.kind() == io::ErrorKind::NotFound && how.folder.is_dir() {
                    let mut result = Record::default();
                    result.set("exit_status".into(), Value::Int(NOT_THERE));
                    failure.result = Value::Record(result);
                }
                return Err(failure);
            }
        }
    }
    // The host's own hold on the output is let go with `sink`: the pipe ends when
    // the last program that writes into it has ended.
    Ok((programs, reader))
}

impl Job {
    /// Starts the programs of a step.
    pub(crate) fn start(id: u32, asked: Asked) -> Fallible<Self> {
        let (programs, reader) = spawn(&asked.how, false)?;
        Ok(Self {
            id,
            programs,
            ok: asked.ok,
            taken: reader.map(|from| Taken {
                from: Some(from),
                bytes: Vec::new(),
                limit: asked.limit,
            }),
            raw: asked.raw,
            late_at: asked.within.map(|within| Instant::now() + within),
            ending: None,
        })
    }

    /// The file to wait on, where the step takes output that has not ended.
    pub(crate) fn reads(&self) -> Option<BorrowedFd<'_>> {
        let from = self.taken.as_ref()?.from.as_ref()?;
        Some(from.as_fd())
    }

    /// Takes what has been written, once the file of [`Job::reads`] can be read.
    pub(crate) fn read(&mut self) {
        let Some(taken) = &mut self.taken else { return };
        let Some(from) = &mut taken.from else { return };
        let mut room = [0u8; 65536];
        match from.read(&mut room) {
            // The last program that wrote has ended, or has closed its output.
            Ok(0) => taken.from = None,
            Ok(read) => taken.bytes.extend_from_slice(&room[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => taken.from = None,
        }
        // A text over the limit of a text ends the programs.
        let limit = taken.limit;
        if taken.bytes.len() as u64 > limit {
            taken.bytes.truncate(limit as usize);
            taken.from = None;
            let name = &self.programs[self.programs.len() - 1].name;
            let failure = Failure::new(
                FailureCode::Limit,
                format!("{name} wrote more than a text may hold here, {limit} bytes"),
            );
            self.end(failure);
        }
    }

    /// Ends the programs before their end, and makes the step fail with this failure
    /// once they have ended: TERM now, and KILL to what still runs after a while.
    fn end(&mut self, failure: Box<Failure>) {
        if self.ending.is_some() {
            return;
        }
        for program in &self.programs {
            if program.runs() {
                let _ = sys::signal(program.child.id(), sys::TERM, false);
            }
        }
        self.ending = Some((failure, Instant::now() + GRACE));
    }

    /// Sends a signal to each program that still runs: the one that the host itself
    /// was sent, where the system has not sent it to them already.
    pub(crate) fn signal(&self, signal: i32) {
        for program in &self.programs {
            if program.runs() {
                let _ = sys::signal(program.child.id(), signal, false);
            }
        }
    }

    /// The next time at which the step must be looked at, where there is one.
    pub(crate) fn due(&self) -> Option<Instant> {
        match (&self.ending, self.late_at) {
            (Some((_, kill_at)), _) => Some(*kill_at),
            (None, late_at) => late_at,
        }
    }

    /// Looks at the step: which of its programs have ended, and whether its time has
    /// passed. Where the step is over, this gives the answer to what the run asked.
    pub(crate) fn turn(&mut self, now: Instant) -> Option<Reply> {
        for program in &mut self.programs {
            if program.ended.is_none() {
                program.ended = program.child.try_wait().ok().flatten().map(end_of);
            }
        }
        match &self.ending {
            // The programs had their time after TERM. One that the system does
            // not let the host signal is waited for no longer.
            Some((_, kill_at)) if now >= *kill_at => {
                for program in &mut self.programs {
                    if program.runs() {
                        program.kill();
                    }
                }
            }
            Some(_) => {}
            None if self.late_at.is_some_and(|late_at| now >= late_at) => {
                let failure = late(&self.programs[self.programs.len() - 1].name);
                self.end(failure);
            }
            None => {}
        }
        let running = self.programs.iter().any(Program::runs);
        // Output that is taken is taken to its end, unless the programs were ended:
        // something that they started may hold the pipe open for as long as it likes.
        let reading = self.ending.is_none() && self.reads().is_some();
        if running || reading {
            return None;
        }
        Some(self.ended())
    }

    /// What the step gives, now that its programs have ended.
    fn ended(&mut self) -> Reply {
        if let Some((failure, _)) = self.ending.take() {
            return Reply::Failed(self.with_output(failure));
        }
        let ends = self.programs.iter().map(|program| {
            let ended = program.ended.expect("a program that has ended");
            (program.name.as_str(), ended)
        });
        let status = match outcome(ends, &self.ok) {
            Ok(status) => status,
            Err(failure) => return Reply::Failed(self.with_output(failure)),
        };
        match self.text() {
            Some(Ok(text)) => Reply::Gave(Value::text(text)),
            Some(Err(failure)) => Reply::Failed(failure),
            None => {
                let mut gave = Record::default();
                gave.set("exit_status".into(), Value::Int(status));
                Reply::Gave(Value::Record(gave))
            }
        }
    }

    /// The text that the step took, where it takes one: without the line ends at its
    /// end, unless it is taken raw.
    fn text(&mut self) -> Option<Fallible<String>> {
        let taken = self.taken.as_mut()?;
        let bytes = std::mem::take(&mut taken.bytes);
        Some(match String::from_utf8(bytes) {
            Ok(mut text) => {
                if !self.raw {
                    let kept = text.trim_end_matches(['\n', '\r']).len();
                    text.truncate(kept);
                }
                Ok(text)
            }
            Err(_) => {
                let name = &self.programs[self.programs.len() - 1].name;
                let mut failure = Failure::new(
                    FailureCode::Other("not_text".into()),
                    format!("what {name} wrote is not UTF-8"),
                );
                failure.is_final = true;
                Err(failure)
            }
        })
    }

    /// A failure of a step that takes output has the text up to there as `output` in
    /// its `result`, where that text is one.
    fn with_output(&mut self, mut failure: Box<Failure>) -> Box<Failure> {
        if let Some(Ok(text)) = self.text() {
            let mut result = match std::mem::replace(&mut failure.result, Value::None) {
                Value::Record(result) => result,
                _ => Record::default(),
            };
            result.set("output".into(), Value::text(text));
            failure.result = Value::Record(result);
        }
        failure
    }

    /// The step is given up: what its programs write is taken no longer, so that
    /// none of them waits for a reader on its way out.
    pub(crate) fn let_go_of_output(&mut self) {
        if let Some(taken) = &mut self.taken {
            taken.from = None;
        }
    }

    /// Whether every program of the step has ended.
    pub(crate) fn has_ended(&mut self) -> bool {
        for program in &mut self.programs {
            if program.ended.is_none() {
                program.ended = program.child.try_wait().ok().flatten().map(end_of);
            }
        }
        !self.programs.iter().any(Program::runs)
    }

    /// Ends the programs at once and waits for them: the run is over, and nothing of
    /// the step may be left. One that the system does not let the host signal is
    /// left, and noted.
    pub(crate) fn kill(&mut self) {
        for program in &mut self.programs {
            if program.runs() {
                program.kill();
                if !program.left {
                    program.ended = program.child.wait().ok().map(end_of);
                }
            }
        }
    }
}

/// Where the output of a step goes, as something that each of its programs is handed.
enum Sink {
    Null,
    File(File),
    Pipe(io::PipeWriter),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::started::Started;
    use std::path::{Path, PathBuf};

    fn how(command: &[&str]) -> How {
        How {
            commands: vec![command.iter().map(|word| (*word).to_owned()).collect()],
            folder: std::env::current_dir().expect("the folder of the tests"),
            env: Vec::new(),
            input: Input::None,
            output: To::Drop,
            errors: Errors::Drop,
            mask: None,
        }
    }

    /// A started program that sleeps, and to which the system refuses every signal
    /// of this thread from here on.
    fn out_of_reach(command: &[&str]) -> Started {
        let started = started(command);
        sys::out_of_reach(started.pid, true);
        started
    }

    /// A started program. No test that needs a thing gone at once goes on beside the
    /// start: see `sys::alone`.
    fn started(command: &[&str]) -> Started {
        let _alone = sys::alone();
        Started::start(&how(command), false, 1 << 20).expect("it starts")
    }

    /// Ends a program of a test for good: the signals reach it again.
    fn ended_for_good(pid: u32) {
        sys::out_of_reach(pid, false);
        assert_eq!(sys::signal(pid, sys::KILL, false), Sent::Taken);
        while sys::ended(pid).is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_stop_whose_signal_the_system_refuses_fails_at_once_and_the_program_runs_on() {
        let mut started = out_of_reach(&["sleep", "30"]);
        let Some(Reply::Failed(failure)) = started.stop(sys::TERM) else {
            panic!("the step fails at once");
        };
        assert_eq!(failure.code, FailureCode::Refused);
        assert_eq!(
            failure.message,
            "the system does not let this host send sleep a signal, and it runs on"
        );
        assert!(started.runs_on());
        assert!(is_noted(started.pid));
        assert_eq!(sys::ended(started.pid), None);
        // The end of the run has nothing to wait for, and sends it nothing more.
        assert!(started.leave());
        assert!(started.has_left(true));
        ended_for_good(started.pid);
        // Once it has ended by itself it is awaited, as one that stays is.
        started.look();
        assert!(started.has_ended());
        started.let_go();
        assert!(!started.runs_on());
    }

    #[test]
    fn the_end_of_a_run_does_not_wait_for_a_program_that_the_system_keeps_from_it() {
        let mut started = out_of_reach(&["sleep", "30"]);
        let before = Instant::now();
        assert!(started.leave());
        assert!(started.runs_on());
        assert!(is_noted(started.pid));
        assert!(before.elapsed() < Duration::from_secs(1));
        ended_for_good(started.pid);
    }

    #[test]
    fn a_stop_whose_kill_the_system_refuses_fails_then() {
        // Neither the shell nor what it starts ends at TERM.
        let script = "trap '' TERM; sleep 30";
        let mut started = started(&["sh", "-c", script]);
        std::thread::sleep(Duration::from_millis(100));
        assert!(started.stop(sys::TERM).is_none());
        let now = Instant::now();
        let mut killed = false;
        assert!(started.stopping(now, now + GRACE, &mut killed).is_none());
        assert!(!killed);
        sys::out_of_reach(started.pid, true);
        let Some(Reply::Failed(failure)) = started.stopping(now + GRACE, now + GRACE, &mut killed)
        else {
            panic!("the step fails when its KILL is refused");
        };
        assert!(killed);
        assert_eq!(failure.code, FailureCode::Refused);
        assert!(is_noted(started.pid));
        sys::out_of_reach(started.pid, false);
        assert_eq!(sys::signal(started.pid, sys::KILL, true), Sent::Taken);
        while sys::ended(started.pid).is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_step_whose_program_the_system_keeps_from_the_host_ends_and_the_program_is_left() {
        let asked = |within| Asked {
            how: how(&["sleep", "30"]),
            ok: vec![0],
            within,
            raw: false,
            limit: 1 << 20,
        };
        let job = |call, within| {
            let _alone = sys::alone();
            Job::start(call, asked(within)).expect("it starts")
        };
        let mut job_1 = job(1, Some(Duration::ZERO));
        let pid = job_1.programs[0].child.id();
        sys::out_of_reach(pid, true);
        let now = Instant::now();
        // Past its `within` it is sent TERM, and has its while.
        assert!(job_1.turn(now).is_none());
        assert!(job_1.turn(now + GRACE / 2).is_none());
        // Then KILL, which is refused: the step fails as late, and waits no longer.
        let Some(Reply::Failed(failure)) = job_1.turn(now + GRACE + Duration::from_secs(1)) else {
            panic!("the step ends once its KILL was refused");
        };
        assert_eq!(failure.code.as_str(), "late");
        assert!(job_1.programs[0].left);
        assert!(is_noted(pid));
        ended_for_good(pid);
        let _ = job_1.programs[0].child.wait();

        // A step that the end of a run kills does not wait for such a program either.
        let mut job = job(2, None);
        let pid = job.programs[0].child.id();
        sys::out_of_reach(pid, true);
        job.kill();
        assert!(job.has_ended());
        assert!(is_noted(pid));
        ended_for_good(pid);
        let _ = job.programs[0].child.wait();
    }

    #[test]
    fn a_path_that_is_not_whole_is_made_whole_from_the_folder_of_the_program() {
        let folder = Path::new("/srv/app");
        let whole = |name: &str| from_folder(name, folder);
        assert_eq!(
            whole("./build.sh"),
            Some(PathBuf::from("/srv/app/build.sh"))
        );
        assert_eq!(
            whole("tools/gen"),
            Some(PathBuf::from("/srv/app/tools/gen"))
        );
        // A step up is left to the system, which follows a link before it.
        assert_eq!(whole("../gen"), Some(PathBuf::from("/srv/app/../gen")));
        // A name is looked for in `PATH`, and a whole path is the file that it names.
        assert_eq!(whole("make"), None);
        assert_eq!(whole("/usr/bin/make"), None);
        // A folder that is not whole is taken from where the host works, as the system
        // takes it when the program starts there.
        let here = std::env::current_dir().expect("the folder of the tests");
        assert_eq!(
            from_folder("./build.sh", Path::new("sub")),
            Some(here.join("sub/build.sh"))
        );
    }
}
