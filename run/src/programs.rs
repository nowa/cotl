//! The programs that a step runs and waits for: `proc.run` and `proc.read` (RFC 0018,
//! "The pack proc"), and how programs are started, for them and for `proc.start`.
//!
//! A command is a list of texts, and each element reaches the program as one argument:
//! nothing here hands a text to a shell. The programs of a `pipe` are started one after
//! another, each reading what the one before it wrote. A step waits for all of them.

use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use cotl_core::{Failure, FailureCode, Fallible, Record, Reply, Value};

use crate::kin::Kin;
use crate::step_files::{Opened, StepFiles};
use crate::sys::{self, End, Sent};

/// How long a program has after TERM before KILL is sent to it.
pub(crate) const GRACE: Duration = Duration::from_secs(5);

/// How long the host waits before it looks again whether what a program started has ended.
pub(crate) const LOOK: Duration = Duration::from_millis(20);

/// How long the host waits before it looks again at a process that it did not start, where
/// the system does not wake it at the end: a tenth of the time that it has waited so far, from
/// [`LOOK`] up to 200 ms. Such a process may run for days.
pub(crate) fn looks_after(waited: Duration) -> Duration {
    (waited / 10).clamp(LOOK, Duration::from_millis(200))
}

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
    /// Into the file of `to`.
    File,
    /// To the step, which gives it as a text or as bytes, or to the run, which takes its
    /// lines.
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
    /// Into the file of `errors_to`.
    File,
    /// To the step, which has it as a text beside what it gives.
    Keep,
}

/// The standard input of the first program.
#[derive(Debug)]
pub(crate) enum Input {
    /// The script's own.
    Script,
    /// None: the program reads the end at once.
    None,
    /// A text, or bytes as they are.
    Given(Vec<u8>),
    /// What the host writes, a piece at a time: the end of a pipe that is read, whose
    /// other end the host holds.
    From(io::PipeReader),
    /// The file of `from`.
    File,
    /// What the run writes with `proc.write`, for as long as it leaves the input open.
    Open,
}

/// How programs are started, as the arguments of their step say it.
#[derive(Debug)]
pub(crate) struct How {
    /// The commands: the first, and those of `pipe` after it. None is empty.
    pub(crate) commands: Vec<Vec<String>>,
    pub(crate) folder: PathBuf,
    /// Variables beside those of the script: a value, or `None` to take one away.
    pub(crate) env: Vec<(String, Option<String>)>,
    /// Whether the programs get those of the script at all.
    pub(crate) inherit_env: bool,
    pub(crate) input: Input,
    pub(crate) output: To,
    /// Whether an output that the run takes has U+FFFD for what is no UTF-8 in it, and
    /// does not fail the step by that.
    pub(crate) replaces: bool,
    pub(crate) errors: Errors,
    /// The files that the step names, for the three before this.
    pub(crate) files: StepFiles,
    /// The mask of the programs for the files that they make, where the step gives one.
    pub(crate) mask: Option<u32>,
}

impl How {
    /// The name that a message gives what the step runs: that of its last program.
    pub(crate) fn name(&self) -> &str {
        let last = self.commands.last().and_then(|words| words.first());
        last.map_or("", String::as_str)
    }
}

/// What a step gives that runs programs and waits for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gives {
    /// A record of the status, and of the texts that the step takes.
    Record,
    /// The text that it takes, as `proc.read` does.
    Text,
    /// What it takes as bytes, as `proc.bytes` does.
    Bytes,
}

/// What a step that runs programs and waits for them was asked for.
#[derive(Debug)]
pub(crate) struct Asked {
    pub(crate) how: How,
    /// The statuses that are not a failure.
    pub(crate) ok: Vec<i64>,
    /// When the step has waited as long as its `within` lets it.
    pub(crate) late_at: Option<Instant>,
    pub(crate) gives: Gives,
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
    gives: Gives,
    /// What the last program writes, where the step takes it.
    taken: Option<Taken>,
    /// What the programs write to their standard error, where the step keeps it.
    errors: Option<Taken>,
    raw: bool,
    /// When the step has waited as long as its `within` lets it.
    late_at: Option<Instant>,
    /// Why the programs are being ended before their end, once they are: with TERM
    /// first, and with KILL at the time that stands here.
    ending: Option<(Box<Failure>, Instant)>,
    /// What the programs started, once they are being ended: it ends with them.
    kin: Kin,
}

/// The output or the errors of a step, taken as a text.
#[derive(Debug)]
struct Taken {
    /// The end of the pipe that the programs write into, until they have closed it.
    from: Option<io::PipeReader>,
    bytes: Vec<u8>,
    limit: u64,
    /// Of the errors, which are for a person, and of an output that is asked for so:
    /// `bytes` holds U+FFFD for what is no UTF-8, and this holds the beginning of a
    /// character of which the rest is still to come. So the limit is one of the text, also
    /// while the programs run, and no more is held than it.
    began: Option<Vec<u8>>,
}

/// Which of the two texts of a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Which {
    Output,
    Errors,
}

impl Taken {
    fn new(from: io::PipeReader, replaces: bool, limit: u64) -> Self {
        Self {
            from: Some(from),
            bytes: Vec::new(),
            limit,
            began: replaces.then(Vec::new),
        }
    }

    /// Takes what has been written, once the pipe can be read. Whether it is by now more
    /// than a text may hold: the rest is taken no longer then.
    fn read(&mut self) -> bool {
        let Some(from) = &mut self.from else {
            return false;
        };
        let mut room = [0u8; 65536];
        match from.read(&mut room) {
            // The last program that wrote has ended, or has closed what it wrote to.
            Ok(0) => self.is_at_its_end(),
            Ok(read) => match &mut self.began {
                Some(began) => {
                    began.extend_from_slice(&room[..read]);
                    *began = told(&mut self.bytes, began).to_vec();
                }
                None => self.bytes.extend_from_slice(&room[..read]),
            },
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => self.is_at_its_end(),
        }
        let over = self.bytes.len() as u64 > self.limit;
        if over {
            self.bytes.truncate(self.limit as usize);
            self.from = None;
            self.began = None;
        }
        over
    }

    /// Nothing more comes: a character that only began is none.
    fn is_at_its_end(&mut self) {
        self.from = None;
        if self.began.take().is_some_and(|began| !began.is_empty()) {
            self.bytes.extend_from_slice(REPLACED);
        }
    }

    /// The text that was taken, where it is one. Of one that ends inside a character, as
    /// that of a program that was ended may, the character is left out.
    fn text(mut self, raw: bool) -> Option<String> {
        self.is_at_its_end();
        self.bytes.truncate(self.limit as usize);
        if let Err(error) = std::str::from_utf8(&self.bytes)
            && error.error_len().is_none()
        {
            self.bytes.truncate(error.valid_up_to());
        }
        Some(cut(String::from_utf8(self.bytes).ok()?, raw))
    }

    /// Takes what lies in the pipe, and waits for nothing more.
    fn read_what_is_there(&mut self) {
        while let Some(from) = &self.from {
            if !sys::wait(&[from.as_fd()], Some(0))[0] || self.read() {
                break;
            }
        }
    }
}

/// A text without the line ends at its end, unless it is taken raw.
pub(crate) fn cut(mut text: String, raw: bool) -> String {
    if !raw {
        let kept = text.trim_end_matches(['\n', '\r']).len();
        text.truncate(kept);
    }
    text
}

/// U+FFFD, which stands for what is no UTF-8.
const REPLACED: &[u8] = "\u{fffd}".as_bytes();

/// Adds bytes to a text with U+FFFD for what is no UTF-8: one for a character that was
/// begun and not completed, and one for each other byte. The beginning of a character at
/// the end of the bytes is given back, since its rest may come with the next.
fn told<'b>(text: &mut Vec<u8>, bytes: &'b [u8]) -> &'b [u8] {
    let mut rest = bytes;
    for chunk in bytes.utf8_chunks() {
        text.extend_from_slice(chunk.valid().as_bytes());
        let wrong = chunk.invalid();
        rest = &rest[chunk.valid().len() + wrong.len()..];
        let only_began = || std::str::from_utf8(wrong).is_err_and(|of| of.error_len().is_none());
        if rest.is_empty() && only_began() {
            return wrong;
        }
        if !wrong.is_empty() {
            text.extend_from_slice(REPLACED);
        }
    }
    rest
}

fn io_failure(what: &str, error: &io::Error) -> Box<Failure> {
    Failure::new(FailureCode::Other("io".into()), format!("{what}: {error}"))
}

/// A file that holds these bytes and has no name: the standard input of a program. A pipe
/// would have to be written while the program runs; a file is read at the program's
/// own pace, and is gone with the last that holds it.
fn as_file(bytes: &[u8]) -> io::Result<File> {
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
                file.write_all(bytes)?;
                file.rewind()?;
                return Ok(file);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("no name is free for a file of input"))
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

/// The programs of a step while they are started, one after another. A step that
/// fails before the last of them is started lets this go, and the programs that were
/// started with it: they have nothing to write to, so each is ended, and awaited so
/// that nothing of it is left. In a group of their own, whatever they have started
/// by then is ended with them: the group's number is its own until its first is
/// awaited.
struct Starting {
    programs: Vec<Program>,
    own_group: bool,
}

impl Starting {
    /// The last one is started: the programs are the step's from here on.
    fn all(mut self) -> Vec<Program> {
        std::mem::take(&mut self.programs)
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        if let (true, Some(first)) = (self.own_group, self.programs.first()) {
            let _ = sys::signal(first.child.id(), sys::KILL, true);
        }
        for program in &mut self.programs {
            program.kill();
            if !program.left {
                let _ = program.child.wait();
            }
        }
    }
}

/// The programs of a step once all of them are started, with the host's ends of what they
/// read and write.
pub(crate) struct Spawned {
    pub(crate) programs: Vec<Program>,
    /// The end of the pipe that the last one writes into, where the step takes the output.
    pub(crate) output: Option<io::PipeReader>,
    /// The end of the pipe that each of them writes its errors into, where the step keeps
    /// those.
    pub(crate) errors: Option<io::PipeReader>,
    /// The end of the pipe that the first one reads, where the run writes to it.
    pub(crate) input: Option<io::PipeWriter>,
}

/// Starts the programs of a step, one after another, with the files that it names. With
/// `own_group` they are in a group of processes of their own, which the first of them
/// leads and which has its number.
///
/// One that cannot be started fails the step with `no_program`. Whatever fails the
/// step before its last program is started, those before it are ended: see
/// [`Starting`].
pub(crate) fn spawn(how: &How, opened: Opened, own_group: bool) -> Fallible<Spawned> {
    let last = how.commands.len() - 1;
    let pipe = |what: &str| io::pipe().map_err(|error| io_failure(what, &error));
    let Opened {
        from,
        to,
        errors_to,
    } = opened;
    // Where the output of the step goes, held once and handed to each program
    // that writes there.
    let (output, sink): (Option<io::PipeReader>, Option<Sink>) = match (&how.output, to) {
        (To::File, Some(file)) => (None, Some(Sink::File(file))),
        (To::Show | To::File, _) => (None, None),
        (To::Drop, _) => (None, Some(Sink::Null)),
        (To::Take, _) => {
            let (reader, writer) = pipe("a pipe for the output")?;
            (Some(reader), Some(Sink::Pipe(writer)))
        }
    };
    // And where the errors of each go, where that is a place of their own.
    let (errors, errors_sink) = match (how.errors, errors_to) {
        (Errors::File, Some(file)) => (None, Some(Sink::File(file))),
        (Errors::Keep, _) => {
            let (reader, writer) = pipe("a pipe for the errors")?;
            (Some(reader), Some(Sink::Pipe(writer)))
        }
        _ => (None, None),
    };
    // What the first program reads, and the end of it that the run writes into.
    let (mut first, input): (Option<Stdio>, Option<io::PipeWriter>) = match (&how.input, from) {
        (Input::File, Some(file)) => (Some(Stdio::from(file)), None),
        (Input::Open, _) => {
            let (reader, writer) = pipe("a pipe for the input")?;
            // The run writes as much as the system takes, and does not wait in a write.
            sys::no_wait(writer.as_fd())
                .map_err(|error| io_failure("a pipe for the input", &error))?;
            (Some(Stdio::from(reader)), Some(writer))
        }
        _ => (None, None),
    };
    let mut starting = Starting {
        programs: Vec::with_capacity(how.commands.len()),
        own_group,
    };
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
        if !how.inherit_env {
            command.env_clear();
        }
        for (variable, value) in &how.env {
            match value {
                Some(value) => command.env(variable, value),
                None => command.env_remove(variable),
            };
        }
        if own_group {
            // The first leads a new group, and each one after it joins that group.
            let group = starting
                .programs
                .first()
                .map_or(0, |first| first.child.id());
            command.process_group(i32::try_from(group).unwrap_or(0));
        }
        let failed = |what: &str, error: &io::Error| io_failure(what, error);
        if let Some(mask) = how.mask {
            sys::with_mask(&mut command, mask);
        }
        sys::with_files_as_before(&mut command);
        let stdin = match (previous.take().or_else(|| first.take()), &how.input) {
            (Some(before), _) => before,
            (None, Input::Script) => Stdio::inherit(),
            (None, Input::None | Input::File | Input::Open) => Stdio::null(),
            (None, Input::Given(bytes)) => Stdio::from(
                as_file(bytes).map_err(|error| failed("the input of the program", &error))?,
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
            Errors::File | Errors::Keep => {
                out(&errors_sink).map_err(|error| failed("the errors of the program", &error))?
            }
        });
        match command.spawn() {
            Ok(mut child) => {
                previous = match after {
                    Some(reader) => Some(Stdio::from(reader)),
                    None => child.stdout.take().map(Stdio::from),
                };
                starting.programs.push(Program {
                    name,
                    child,
                    ended: None,
                    left: false,
                });
            }
            Err(error) => {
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
    // The host's own hold on what the programs write into is let go with `sink` and
    // `errors_sink`: a pipe ends when the last program that writes into it has ended.
    Ok(Spawned {
        programs: starting.all(),
        output,
        errors,
        input,
    })
}

impl Job {
    /// Starts the programs of a step, with the files that it names.
    pub(crate) fn start(id: u32, asked: Asked, opened: Opened) -> Fallible<Self> {
        let spawned = spawn(&asked.how, opened, false)?;
        let (replaces, limit) = (asked.how.replaces, asked.limit);
        Ok(Self {
            id,
            programs: spawned.programs,
            ok: asked.ok,
            gives: asked.gives,
            taken: (spawned.output).map(|from| Taken::new(from, replaces, limit)),
            errors: (spawned.errors).map(|from| Taken::new(from, true, limit)),
            raw: asked.raw,
            late_at: asked.late_at,
            ending: None,
            kin: Kin::default(),
        })
    }

    /// The file to wait on, where the step takes this of its programs and it has not
    /// ended.
    pub(crate) fn reads(&self, which: Which) -> Option<BorrowedFd<'_>> {
        let taken = match which {
            Which::Output => &self.taken,
            Which::Errors => &self.errors,
        };
        let from = taken.as_ref()?.from.as_ref()?;
        Some(from.as_fd())
    }

    /// Takes what has been written, once the file of [`Job::reads`] can be read. A text
    /// over the limit of a text ends the programs.
    pub(crate) fn read(&mut self, which: Which) {
        let taken = match which {
            Which::Output => &mut self.taken,
            Which::Errors => &mut self.errors,
        };
        if taken.as_mut().is_some_and(Taken::read) {
            let failure = self.over_the_limit(which);
            self.end(failure);
        }
    }

    /// The name that a message gives what the step runs: that of its last program.
    fn name(&self) -> &str {
        &self.programs[self.programs.len() - 1].name
    }

    /// The failure of a step of which a text would be longer than one may be.
    fn over_the_limit(&self, which: Which) -> Box<Failure> {
        let taken = match which {
            Which::Output => &self.taken,
            Which::Errors => &self.errors,
        };
        let limit = taken.as_ref().map_or(0, |taken| taken.limit);
        let what = match which {
            Which::Output => format!("{} wrote more", self.name()),
            // Each program of a `pipe` writes there.
            Which::Errors if self.programs.len() > 1 => {
                "the programs of the step wrote more to the standard error".to_owned()
            }
            Which::Errors => format!("{} wrote more to its standard error", self.name()),
        };
        Failure::new(
            FailureCode::Limit,
            format!("{what} than a text may hold here, {limit} bytes"),
        )
    }

    /// Ends the programs before their end, and makes the step fail with this failure
    /// once they have ended: TERM now, and KILL to what still runs after a while.
    fn end(&mut self, failure: Box<Failure>) {
        if self.ending.is_some() {
            return;
        }
        self.signal(sys::TERM);
        self.ending = Some((failure, Instant::now() + GRACE));
    }

    /// The programs that still run, by their numbers.
    fn running(&self) -> Vec<u32> {
        let running = self.programs.iter().filter(|program| program.runs());
        running.map(|program| program.child.id()).collect()
    }

    /// Sends a signal to each program that still runs, and to all that they started: the
    /// one that ends them, or the one that the host itself was sent, where the system has
    /// not sent it to them already.
    pub(crate) fn signal(&mut self, signal: i32) {
        self.kin.end(&self.running(), signal);
    }

    /// The system has sent a signal to the group of this host, as at a ctrl+c, which the
    /// programs of a step are in. What they started and has left that group is sent it
    /// here, and all that they started is remembered.
    pub(crate) fn signal_was_sent(&mut self, signal: i32) {
        self.kin.find(&self.running());
        self.kin.signal(signal, Some(sys::own_group()));
    }

    /// The next time at which the step must be looked at, where there is one.
    pub(crate) fn due(&self) -> Option<Instant> {
        match (&self.ending, self.late_at) {
            // The end of a program wakes the host by itself, and that of what it started
            // does not.
            (Some((_, kill_at)), _) if self.programs.iter().any(Program::runs) => Some(*kill_at),
            (Some(_), _) => Some(Instant::now() + LOOK),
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
                self.kin.end(&self.running(), sys::KILL);
                for program in &mut self.programs {
                    if program.runs() {
                        program.kill();
                    }
                }
                if now >= *kill_at + GRACE {
                    // The system does not end what it was told to.
                    self.kin = Kin::default();
                }
            }
            Some(_) => {}
            None if self.late_at.is_some_and(|late_at| now >= late_at) => {
                let failure = late(self.name());
                self.end(failure);
            }
            None => {}
        }
        let running =
            self.programs.iter().any(Program::runs) || self.ending.is_some() && self.kin.lives();
        // What is taken is taken to its end, unless the programs were ended: something
        // that they started may hold the pipe open for as long as it likes.
        let open = |which| self.reads(which).is_some();
        let reading = self.ending.is_none() && (open(Which::Output) || open(Which::Errors));
        if running || reading {
            return None;
        }
        Some(self.ended())
    }

    /// What the step gives, now that its programs have ended.
    fn ended(&mut self) -> Reply {
        if let Some((failure, _)) = self.ending.take() {
            // What the programs wrote on their way out may lie in the pipes still.
            for taken in [&mut self.taken, &mut self.errors].into_iter().flatten() {
                taken.read_what_is_there();
            }
            return Reply::Failed(self.with_what_was_kept(failure));
        }
        let ends = self.programs.iter().map(|program| {
            let ended = program.ended.expect("a program that has ended");
            (program.name.as_str(), ended)
        });
        let status = match outcome(ends, &self.ok) {
            Ok(status) => status,
            Err(failure) => return Reply::Failed(self.with_what_was_kept(failure)),
        };
        if self.gives == Gives::Bytes {
            let taken = self.taken.take().map(|taken| taken.bytes);
            return Reply::Gave(Value::bytes(taken.unwrap_or_default()));
        }
        let output = match self
            .taken
            .take()
            .map(|taken| String::from_utf8(taken.bytes))
        {
            None => None,
            Some(Ok(text)) => Some(cut(text, self.raw)),
            Some(Err(_)) => {
                let mut failure = Failure::new(
                    FailureCode::Other("not_text".into()),
                    format!("what {} wrote is not UTF-8", self.name()),
                );
                failure.is_final = true;
                return Reply::Failed(self.with_what_was_kept(failure));
            }
        };
        if let (Gives::Text, Some(output)) = (self.gives, &output) {
            return Reply::Gave(Value::text(output));
        }
        let errors = self.errors.take().and_then(|taken| taken.text(self.raw));
        let mut gave = Record::default();
        gave.set("exit_status".into(), Value::Int(status));
        for (field, text) in [("output", output), ("errors", errors)] {
            if let Some(text) = text {
                gave.set(field.into(), Value::text(text));
            }
        }
        Reply::Gave(Value::Record(gave))
    }

    /// A failure of a step that takes what its programs write has in its `result` what was
    /// taken up to there: as `output`, where that is a text or the step gives bytes, and as
    /// `errors`.
    fn with_what_was_kept(&mut self, mut failure: Box<Failure>) -> Box<Failure> {
        let as_bytes = self.gives == Gives::Bytes;
        let output = self.taken.take().and_then(|taken| match as_bytes {
            true => Some(Value::bytes(taken.bytes)),
            false => taken.text(self.raw).map(Value::text),
        });
        let errors = self.errors.take().and_then(|taken| taken.text(self.raw));
        let errors = errors.map(Value::text);
        if output.is_none() && errors.is_none() {
            return failure;
        }
        let mut result = match std::mem::replace(&mut failure.result, Value::None) {
            Value::Record(result) => result,
            _ => Record::default(),
        };
        for (field, kept) in [("output", output), ("errors", errors)] {
            if let Some(kept) = kept {
                result.set(field.into(), kept);
            }
        }
        failure.result = Value::Record(result);
        failure
    }

    /// The step is given up: what its programs write is taken no longer, so that
    /// none of them waits for a reader on its way out.
    pub(crate) fn let_go_of_output(&mut self) {
        for taken in [&mut self.taken, &mut self.errors].into_iter().flatten() {
            taken.from = None;
        }
    }

    /// Whether every program of the step has ended, and all that was found under them.
    pub(crate) fn has_ended(&mut self) -> bool {
        for program in &mut self.programs {
            if program.ended.is_none() {
                program.ended = program.child.try_wait().ok().flatten().map(end_of);
            }
        }
        !self.programs.iter().any(Program::runs) && !self.kin.lives()
    }

    /// Whether only what its programs started is still waited for: nothing tells the host
    /// of its end, so it is looked for.
    pub(crate) fn is_looked_for(&self) -> bool {
        !self.programs.iter().any(Program::runs)
    }

    /// Ends the programs at once and waits for them: the run is over, and nothing of
    /// the step may be left. One that the system does not let the host signal is
    /// left, and noted.
    pub(crate) fn kill(&mut self) {
        self.kin.end(&self.running(), sys::KILL);
        for program in &mut self.programs {
            if program.runs() {
                program.kill();
                if !program.left {
                    program.ended = program.child.wait().ok().map(end_of);
                }
            }
        }
        // The system ends them at once, but for one that is in the middle of a call which
        // it cannot leave.
        let until = Instant::now() + LOOK * 10;
        while self.kin.lives() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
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
            inherit_env: true,
            input: Input::None,
            output: To::Drop,
            errors: Errors::Drop,
            replaces: false,
            files: StepFiles::default(),
            mask: None,
        }
    }

    /// The errors, and an output with `invalid="replace"`, are the same text however the
    /// pipe hands them over, and the same as another reader gives: one U+FFFD for each
    /// character that is not completed and for each other byte that is no UTF-8, and a
    /// character that comes in pieces is that character.
    #[test]
    fn a_process_that_runs_for_long_is_looked_at_less_often() {
        let after = |waited| looks_after(Duration::from_millis(waited)).as_millis();
        let all = [0, 100, 200, 500, 2000, 3_600_000].map(after);
        assert_eq!(all, [20, 20, 20, 50, 200, 200]);
    }

    #[test]
    fn a_text_with_what_is_replaced_is_the_same_in_any_pieces() {
        let bytes: &[u8] =
            b"a\xc3\xa9\xe2\x82\xac\xf0\x9f\x92\xa1\xe2\x82a\xf0\x9f\xff\xc3\xc3\xa9\xed\xa0\x80\xf0\x9f\x92";
        let wanted = String::from_utf8_lossy(bytes);
        assert_eq!(wanted.matches('\u{fffd}').count(), 8);
        assert_eq!(
            cotl_std::replaced(bytes, 1 << 20).as_deref(),
            Some(&*wanted)
        );
        for size in 1..=bytes.len() {
            let mut taken = Taken::new(io::pipe().unwrap().0, true, 1 << 20);
            for piece in bytes.chunks(size) {
                let (reader, mut writer) = io::pipe().unwrap();
                writer.write_all(piece).unwrap();
                taken.from = Some(reader);
                assert!(!taken.read());
                let began = taken.began.as_ref().expect("more may come");
                assert!(std::str::from_utf8(&taken.bytes).is_ok() && began.len() < 4);
            }
            assert_eq!(taken.text(true).as_deref(), Some(&*wanted), "{size}");
        }
    }

    /// What takes the place of a byte is longer than it. So a text that is within its limit
    /// as it was written may be past it, and no more is held than one read makes of it.
    #[test]
    fn what_is_replaced_counts_towards_the_limit_of_a_text() {
        let taken_of = |limit: u64| {
            let (reader, mut writer) = io::pipe().unwrap();
            writer.write_all(&[0xff; 4000]).unwrap();
            drop(writer);
            let mut taken = Taken::new(reader, true, limit);
            (taken.read(), taken.read(), taken)
        };
        let (over, _, taken) = taken_of(12_000);
        assert!(
            !over
                && taken
                    .text(true)
                    .expect("a text")
                    .chars()
                    .all(|of| of == '\u{fffd}')
        );
        // The text up to there ends with a whole character.
        let (over, _, taken) = taken_of(11_999);
        assert!(over && taken.from.is_none());
        assert_eq!(taken.text(true).expect("a text").len(), 11_997);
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
        Started::start(&how(command), Opened::default(), false, 1 << 20).expect("it starts")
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
        let asked = |within: Option<Duration>| Asked {
            how: how(&["sleep", "30"]),
            ok: vec![0],
            late_at: within.map(|within| Instant::now() + within),
            gives: Gives::Record,
            raw: false,
            limit: 1 << 20,
        };
        let job = |call, within| {
            let _alone = sys::alone();
            Job::start(call, asked(within), Opened::default()).expect("it starts")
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

    /// Whether a number is that of a process, be it one that has ended and that
    /// nothing has awaited.
    fn is_a_process(pid: u32) -> bool {
        sys::signal(pid, 0, false) != Sent::Gone
    }

    #[test]
    fn programs_of_a_step_that_fails_while_they_are_started_are_ended_and_awaited() {
        let mut how = how(&["sleep", "30"]);
        how.commands.push(how.commands[0].clone());
        let programs = {
            let _alone = sys::alone();
            spawn(&how, Opened::default(), false)
                .expect("they start")
                .programs
        };
        let pids: Vec<u32> = programs.iter().map(|program| program.child.id()).collect();
        assert_eq!(pids.len(), 2);
        let before = Instant::now();
        drop(Starting {
            programs,
            own_group: false,
        });
        assert!(!pids.iter().any(|pid| is_a_process(*pid)));
        assert!(before.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn what_such_programs_started_in_a_group_of_their_own_is_ended_with_them() {
        // A shell that starts a program beside itself, says so, and waits for it.
        // Both write into the pipe of the step.
        let mut how = how(&["sh", "-c", "sleep 30 & echo started; wait"]);
        how.output = To::Take;
        let spawned = {
            let _alone = sys::alone();
            spawn(&how, Opened::default(), true).expect("it starts")
        };
        let programs = spawned.programs;
        let mut reader = spawned.output.expect("the output of the step is taken");
        let mut said = [0u8; 8];
        reader.read_exact(&mut said).expect("the shell says it");
        assert_eq!(&said, b"started\n");
        let before = Instant::now();
        drop(Starting {
            programs,
            own_group: true,
        });
        // The pipe ends once nothing holds its other end: neither the shell nor
        // what the shell started.
        let mut rest = Vec::new();
        reader.read_to_end(&mut rest).expect("the pipe ends");
        assert!(rest.is_empty());
        assert!(before.elapsed() < Duration::from_secs(10));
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
