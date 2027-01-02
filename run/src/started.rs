//! Started programs: what `proc.start` begins, which runs beside the run until
//! `proc.stop` or the end of the run ends it (RFC 0018, "The pack proc" and "The run
//! and its end").
//!
//! A started program has a group of processes of its own, which its first program
//! leads, and whatever it starts stays in that group unless it leaves. A signal that
//! ends the program is sent to the group.
//!
//! A group is named by the number of the process that leads it, and the system gives
//! a number again once nothing has it. So a program that has ended is looked at and
//! not awaited: while the host has not awaited it, its number is its own, and a
//! signal to the group reaches that group or nothing. It is awaited when the host
//! is done with the group, at a `proc.stop` or at the end of the run. A script that
//! starts very many programs would hold as many entries of the system's table, so
//! past [`HELD`] of them the oldest that has ended is awaited, and its group is
//! looked at then: one with no member is never sent a signal again.

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::process::Child;
use std::time::{Duration, Instant};

use cotl_core::{Failure, FailureCode, Fallible, Limits, Record, Reply, Value};

use crate::lines::Lines;
use crate::messages::{Messages, Next};
use crate::programs::{self, GRACE, How, LOOK};
use crate::step_files::Opened;
use crate::sys::{self, End, PassedOver, Sent, Signals};

/// How many started programs that have ended are held without being awaited.
pub(crate) const HELD: usize = 64;

/// One program of a started `pipe`.
#[derive(Debug)]
struct Part {
    name: String,
    /// The process, until it is awaited.
    child: Option<Child>,
    pid: u32,
    end: Option<End>,
}

/// What the host knows of the group of a started program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    /// Its first program is not awaited: the number is the group's own.
    Held,
    /// Its programs were awaited, and something else was in the group then.
    Left,
    /// It had no member when it was last looked at, or was sent KILL: the host is
    /// done with it.
    Gone,
    /// The system refused a signal to it, so nothing that the host sends ends it. The
    /// host sends it no more, and awaits its programs when they end by themselves.
    Refused,
}

/// What a started program writes, where the run takes it with `proc.lines`.
#[derive(Debug)]
struct Written {
    /// The end of the pipe that the programs write into, until they have closed it.
    from: Option<io::PipeReader>,
    /// The room that the pipe is read into. It is asked of the system once and
    /// stays: a room that is made for each read is filled with zeroes for each
    /// read, all of it, to take a line.
    room: Vec<u8>,
    lines: Lines,
    /// Whether what is written is let go and not kept: after a `proc.stop`, and once more
    /// came than is kept, so that the program never waits for a reader.
    dropped: bool,
    /// Whether a `proc.wait` has waited for the program. From then on what it writes is
    /// read while no `for` takes it, so that the program never waits for a reader, and
    /// kept for the next one that does.
    waited: bool,
}

/// As many bytes as one read takes of what a started program wrote: as many as a pipe
/// holds, so one read takes what lies in it.
const ROOM: usize = 65536;

/// How far a text of `proc.write` came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wrote {
    /// The system has taken all of it.
    All,
    /// It has taken so many bytes of it, and holds no more for now.
    Some(usize),
    /// The program reads no more: it has ended, or has closed its input.
    Gone,
}

/// A started program.
#[derive(Debug)]
pub(crate) struct Started {
    /// The number of its first program, which is the number of its group.
    pub(crate) pid: u32,
    parts: Vec<Part>,
    /// Whether it is not ended with the run.
    pub(crate) stay: bool,
    written: Option<Written>,
    /// The end of its standard input that the run writes into, for as long as that is
    /// open.
    input: Option<io::PipeWriter>,
    group: Group,
    /// What the last signal to the group has passed over.
    passed_over: PassedOver,
}

impl Started {
    /// Starts the programs, with the files that their step names, in a group of their own.
    pub(crate) fn start(how: &How, opened: Opened, stay: bool, limit: u64) -> Fallible<Self> {
        let spawned = programs::spawn(how, opened, true)?;
        let parts: Vec<Part> = spawned
            .programs
            .into_iter()
            .map(|program| Part {
                name: program.name,
                pid: program.child.id(),
                child: Some(program.child),
                end: None,
            })
            .collect();
        Ok(Self {
            pid: parts[0].pid,
            parts,
            stay,
            written: spawned.output.map(|from| Written {
                from: Some(from),
                room: vec![0; ROOM],
                lines: Lines::new(limit, how.replaces),
                dropped: false,
                waited: false,
            }),
            input: spawned.input,
            group: Group::Held,
            passed_over: PassedOver::default(),
        })
    }

    /// What `proc.start` gives: a record with the number of the process.
    pub(crate) fn given(&self) -> Value {
        let mut given = Record::default();
        given.set("pid".into(), Value::Int(i64::from(self.pid)));
        Value::Record(given)
    }

    /// Looks at the programs that have not ended, without awaiting any.
    pub(crate) fn look(&mut self) {
        for part in &mut self.parts {
            if part.end.is_none() {
                part.end = sys::ended(part.pid);
            }
        }
    }

    /// Whether every program has ended, as far as [`Started::look`] has seen.
    pub(crate) fn has_ended(&self) -> bool {
        self.parts.iter().all(|part| part.end.is_some())
    }

    /// Whether its programs have ended and are held, not awaited.
    pub(crate) fn is_held(&self) -> bool {
        self.group == Group::Held && self.has_ended()
    }

    /// Awaits the programs, which have ended, and looks at the group once: from here
    /// on its number is no longer kept for it.
    pub(crate) fn let_go(&mut self) {
        if !matches!(self.group, Group::Held | Group::Refused) {
            return;
        }
        for part in &mut self.parts {
            if let Some(mut child) = part.child.take() {
                let _ = child.wait();
            }
        }
        self.group = match self.group {
            Group::Held if self.passed_over.group_lives(self.pid) => Group::Left,
            _ => Group::Gone,
        };
    }

    /// Sends a signal to the group, unless the host is done with it, and says what
    /// became of the signal.
    pub(crate) fn signal(&mut self, signal: i32) -> Sent {
        match self.group {
            Group::Gone => Sent::Gone,
            Group::Refused => Sent::Refused,
            Group::Held | Group::Left => self.passed_over.signal(self.pid, signal),
        }
    }

    /// Sends KILL to the group, and to each of its own programs that has not ended
    /// by the number of that program: one that left the group, as `setsid` makes a
    /// program do, is not reached through the group, and nothing else would end
    /// the wait for it. The host holds the number of a program until it has awaited
    /// it, so the number names no other process. What is said is what became of the
    /// signal to the group; where the system refused that, no program is sent one.
    fn kill(&mut self) -> Sent {
        let sent = self.signal(sys::KILL);
        if sent != Sent::Refused {
            for part in &self.parts {
                if part.end.is_none() && part.child.is_some() {
                    let _ = sys::signal(part.pid, sys::KILL, false);
                }
            }
        }
        sent
    }

    /// The system refused a signal to the group: the host is done with it, and what
    /// runs on is noted. Its programs are not awaited here, since nothing ends them:
    /// [`Started::let_go`] awaits them when they have ended.
    fn give_up(&mut self) {
        if self.group == Group::Refused {
            return;
        }
        let name = self.name().to_owned();
        let what = if self.has_ended() {
            // Its own programs have ended, and something that they started has not.
            format!("what {name} started, group {}", self.pid)
        } else {
            format!("{name}, process {}", self.pid)
        };
        programs::runs_on(what);
        self.group = Group::Refused;
    }

    /// Whether the system refused a signal to it and something of it runs on.
    pub(crate) fn runs_on(&self) -> bool {
        self.group == Group::Refused
    }

    /// The failure of a `proc.stop` whose signal the system refused.
    fn refused(&mut self) -> Reply {
        self.give_up();
        Reply::Failed(programs::refused(self.name()))
    }

    /// The first signal of a `proc.stop`. Where the system refuses it, the step fails
    /// with this, at once: no later signal would be taken either.
    pub(crate) fn stop(&mut self, signal: i32) -> Option<Reply> {
        // macOS refuses a signal to a group whose processes have all ended and are not awaited
        // yet, and may not tell whether they have: one that has ended is awaited before.
        self.look();
        if self.has_ended() {
            self.let_go();
        }
        (self.signal(signal) == Sent::Refused).then(|| self.refused())
    }

    /// What `proc.wait` gives once the programs have ended: the status of the last,
    /// or the failure of the step.
    pub(crate) fn outcome(&self, ok: &[i64]) -> Reply {
        let ends = self.parts.iter().map(|part| {
            let end = part.end.expect("a program that has ended");
            (part.name.as_str(), end)
        });
        match programs::outcome(ends, ok) {
            Ok(status) => Reply::Gave(ended_with(End::Status(status as i32))),
            Err(failure) => Reply::Failed(failure),
        }
    }

    /// The name of the program, for a message: that of the last of a `pipe`.
    pub(crate) fn name(&self) -> &str {
        &self.parts[self.parts.len() - 1].name
    }

    /// Goes on with a `proc.stop`, whose first signal was sent: it gives what the
    /// program ended with once the programs have ended and the group is empty. At
    /// `kill_at` what still runs is sent KILL, and `killed` says that this was done.
    /// Where the system refuses that signal, the step fails, and the program runs on.
    pub(crate) fn stopping(
        &mut self,
        now: Instant,
        kill_at: Instant,
        killed: &mut bool,
    ) -> Option<Reply> {
        self.look();
        if self.passed_over.is_sought() {
            self.passed_over.tell();
        }
        if !self.has_ended() {
            if now >= kill_at && !*killed {
                // A group of which one program took the signal has taken it. One of
                // its own programs that did not is waited for no longer.
                let sent = self.kill();
                *killed = true;
                if sent == Sent::Refused || self.some_part_is_out_of_reach() {
                    return Some(self.refused());
                }
            }
            return None;
        }
        self.let_go();
        if self.group == Group::Left {
            if self.passed_over.group_lives(self.pid) && now < kill_at {
                self.passed_over.tell();
                return None;
            }
            // Either nothing is left of it, or what is left has had its time.
            if self.signal(sys::KILL) == Sent::Refused {
                return Some(self.refused());
            }
            self.group = Group::Gone;
        }
        let last = self.parts[self.parts.len() - 1].end;
        Some(Reply::Gave(ended_with(
            last.expect("a program that has ended"),
        )))
    }

    /// When a `proc.stop` must be looked at again.
    pub(crate) fn stopping_due(&self, now: Instant, kill_at: Instant, killed: bool) -> Instant {
        if self.has_ended() || !killed && self.passed_over.is_sought() {
            // Nothing tells when the group is empty, nor when the system tells of a process
            // that was being started.
            kill_at.min(now + LOOK)
        } else if killed {
            // The end of the programs wakes the host by itself.
            now + GRACE
        } else {
            kill_at
        }
    }

    /// The file to wait on until more can be written to the standard input of the
    /// program, where that is open.
    pub(crate) fn input(&self) -> Option<BorrowedFd<'_>> {
        self.input.as_ref().map(AsFd::as_fd)
    }

    /// Writes as much of a text to the standard input as the system takes now, and says
    /// how much of it that is.
    pub(crate) fn write(&mut self, bytes: &[u8]) -> io::Result<Wrote> {
        let Some(input) = &mut self.input else {
            return Ok(Wrote::Gone);
        };
        let mut wrote = 0;
        while wrote < bytes.len() {
            match input.write(&bytes[wrote..]) {
                Ok(0) => return Ok(Wrote::Some(wrote)),
                Ok(more) => wrote += more,
                Err(error) => match error.kind() {
                    io::ErrorKind::Interrupted => {}
                    io::ErrorKind::WouldBlock => return Ok(Wrote::Some(wrote)),
                    io::ErrorKind::BrokenPipe => return Ok(Wrote::Gone),
                    _ => return Err(error),
                },
            }
        }
        Ok(Wrote::All)
    }

    /// Closes the standard input, where the run holds it open: the program reads its end
    /// there.
    pub(crate) fn close_input(&mut self) {
        self.input = None;
    }

    /// A step waits for the program. What it wrote and no `for` took is kept, and so is
    /// what it writes from here on, as far as [`Lines::keep`] keeps it.
    pub(crate) fn is_waited_for(&mut self) {
        if let Some(written) = &mut self.written {
            written.waited = true;
        }
    }

    /// What a `proc.wait` or a `proc.stop` with `output="keep"` gives: what it gives
    /// without that, and as `output` what the program wrote and no `for` took. Where that
    /// cannot be given whole, the step fails, and the failure's `result` says how the
    /// program ended. A step that failed already has the text in its `result` too, where
    /// there is one.
    pub(crate) fn with_the_rest(&mut self, reply: Reply, raw: bool) -> Reply {
        // What the program wrote lies in the pipe now. Something that it started may hold
        // that open for long, so what is not there yet is not waited for.
        while self.has_more_to_keep() {
            self.read_ahead();
        }
        let what = format!("what {} wrote", self.name());
        let Some(written) = &mut self.written else {
            return reply;
        };
        let rest = written
            .lines
            .whole(&what)
            .map(|text| programs::cut(text, raw));
        written.dropped = true;
        let with = |ended: Value, text: String| {
            let mut result = match ended {
                Value::Record(ended) => ended,
                _ => Record::default(),
            };
            result.set("output".into(), Value::text(text));
            Value::Record(result)
        };
        match (reply, rest) {
            (Reply::Gave(ended), Ok(text)) => Reply::Gave(with(ended, text)),
            (Reply::Gave(ended), Err(mut failure)) => {
                failure.result = ended;
                Reply::Failed(failure)
            }
            (Reply::Failed(mut failure), Ok(text)) => {
                failure.result = with(std::mem::replace(&mut failure.result, Value::None), text);
                Reply::Failed(failure)
            }
            (reply, _) => reply,
        }
    }

    /// Whether there is something in the pipe that would be kept.
    fn has_more_to_keep(&self) -> bool {
        let is_kept = self
            .written
            .as_ref()
            .is_some_and(|written| !written.dropped);
        let there = |from| sys::wait(&[from], Some(0))[0];
        is_kept && self.reads().is_some_and(there)
    }

    /// Lets go of what the program wrote and was not taken, and of whatever it
    /// writes from here on.
    pub(crate) fn drop_written(&mut self) {
        if let Some(written) = &mut self.written {
            written.lines.drop_all();
            written.dropped = true;
        }
    }

    /// Whether the run takes what the program writes: it was started with
    /// `output="read"`.
    pub(crate) fn is_read(&self) -> bool {
        self.written.is_some()
    }

    /// The file to wait on for more of what the program writes, where there may be
    /// more.
    pub(crate) fn reads(&self) -> Option<BorrowedFd<'_>> {
        let from = self.written.as_ref()?.from.as_ref()?;
        Some(from.as_fd())
    }

    /// Whether what the program writes is read whenever there is some, and not only when a
    /// `for` asks for a line. Between the lines of a `for` that is in the middle of them
    /// (`is_taken`) it is not: that one reads as fast as it goes on, and the program
    /// waits for it.
    pub(crate) fn drains(&self, is_taken: bool) -> bool {
        self.written.as_ref().is_some_and(|written| {
            written.from.is_some() && (written.dropped || written.waited && !is_taken)
        })
    }

    /// Takes what has been written, as [`Started::read`] does, while no `for` waits for it:
    /// no more is kept than [`Lines::keep`] keeps.
    pub(crate) fn read_ahead(&mut self) {
        self.read();
        if let Some(written) = &mut self.written
            && !written.dropped
            && !written.lines.keep()
        {
            written.dropped = true;
        }
    }

    /// Takes what has been written, once the file of [`Started::reads`] can be read.
    pub(crate) fn read(&mut self) {
        let Some(written) = &mut self.written else {
            return;
        };
        let Some(from) = &mut written.from else {
            return;
        };
        match from.read(&mut written.room) {
            // The last program that wrote has ended, or has closed its output.
            Ok(0) => {
                written.from = None;
                written.lines.end();
            }
            Ok(_) if written.dropped => {}
            Ok(read) => written.lines.feed(&written.room[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                written.from = None;
                written.lines.end();
            }
        }
    }

    /// The next line of what the program wrote; that there is none any more; or
    /// nothing, where more must be read first.
    pub(crate) fn line(&mut self) -> Option<Reply> {
        self.line_of(false)
    }

    /// The same, and with `ends` the line has its line end.
    pub(crate) fn line_of(&mut self, ends: bool) -> Option<Reply> {
        match &mut self.written {
            Some(written) => written.lines.next("what the program wrote", ends),
            None => Some(Reply::Ended),
        }
    }

    /// The next message of a program that speaks the protocol, or nothing where more must be
    /// read first.
    pub(crate) fn message(&mut self, messages: &mut Messages, limits: Limits) -> Option<Next> {
        match &mut self.written {
            Some(written) => messages.next(&mut written.lines, limits),
            None => Some(Next::Ended { short: false }),
        }
    }

    /// The program said that it can write bytes behind a line, and so can the host.
    pub(crate) fn agree(&mut self, messages: &mut Messages) {
        if let Some(written) = &mut self.written {
            messages.agree(&mut written.lines);
        }
    }

    /// Takes the output of a program that has ended as ended, once all that it wrote
    /// is read: something that it started may hold the pipe open for long after. What
    /// is ended is looked at before the pipe is, so that nothing which the program
    /// wrote before its end is lost.
    pub(crate) fn ends_with_its_program(&mut self) {
        if self.reads().is_none() {
            return;
        }
        self.look();
        let has_more = |from| sys::wait(&[from], Some(0))[0];
        if !self.has_ended() || self.reads().is_some_and(has_more) {
            return;
        }
        if let Some(written) = &mut self.written {
            written.from = None;
            written.lines.end();
        }
    }

    /// Ends the program with the run: TERM to its group, and KILL after a while to
    /// what still runs, or at once with `hurry`. It returns once nothing of the group
    /// is left, or KILL was sent. A signal that ends a run and comes meanwhile is
    /// what `hurry` says from then on, and is given back.
    pub(crate) fn end(&mut self, signals: &Signals, mut hurry: bool) -> bool {
        if self.leave() {
            return hurry;
        }
        let kill_at = Instant::now() + GRACE;
        loop {
            let now = Instant::now();
            if self.has_left(hurry || now >= kill_at) {
                return hurry;
            }
            // The end of a program wakes the wait through the signals. The end of
            // something else in the group does not, so the group is looked at again
            // after a short while.
            let left = kill_at.saturating_duration_since(now).min(LOOK);
            let millis = left.as_micros().div_ceil(1000) as u64;
            sys::wait(&[signals.fd()], Some(millis));
            hurry |= signals.came().iter().any(|taken| taken.ends);
        }
    }
}

impl Started {
    /// Whether one of its own programs still runs and the system does not let the
    /// host signal it.
    fn some_part_is_out_of_reach(&self) -> bool {
        self.parts
            .iter()
            .any(|part| part.end.is_none() && !sys::may_signal(part.pid))
    }

    /// Begins the end of the program with its run: nothing reads what it writes any
    /// more or writes to it, and its group is sent TERM. Whether there is nothing to wait for:
    /// nothing of the group is left already, or the system refused the signal, so
    /// that the host cannot end it and waits for it no longer.
    pub(crate) fn leave(&mut self) -> bool {
        self.part_with();
        self.look();
        if self.has_ended() {
            self.let_go();
        }
        match self.signal(sys::TERM) {
            Sent::Taken => false,
            Sent::Gone => {
                self.group = Group::Gone;
                true
            }
            Sent::Refused => {
                self.give_up();
                true
            }
        }
    }

    /// Whether there is nothing more to wait for, after [`Started::leave`]: nothing
    /// of the group is left by now. With `kill`, what still runs is sent KILL, and
    /// nothing is left but what the system does not let the host signal, which is
    /// noted and runs on.
    pub(crate) fn has_left(&mut self, kill: bool) -> bool {
        if matches!(self.group, Group::Gone | Group::Refused) {
            return true;
        }
        self.look();
        if self.has_ended() {
            self.let_go();
            if !self.passed_over.group_lives(self.pid) {
                self.group = Group::Gone;
                return true;
            }
            self.passed_over.tell();
        } else if self.passed_over.is_sought() {
            self.passed_over.tell();
        }
        if kill {
            if self.kill() == Sent::Refused || self.some_part_is_out_of_reach() {
                self.give_up();
                return true;
            }
            for part in &mut self.parts {
                if let Some(mut child) = part.child.take() {
                    let _ = child.wait();
                }
            }
            self.group = Group::Gone;
            return true;
        }
        false
    }

    /// The run has nothing more to do with the program: nothing reads what it writes any
    /// more, and nothing is written to its input, so the host's end of each is closed.
    pub(crate) fn part_with(&mut self) {
        self.written = None;
        self.input = None;
    }

    /// How often the group of a program that is on its way out is looked at: the end
    /// of something in the group that the host did not start wakes no wait.
    pub(crate) const LOOK: Duration = LOOK;
}

/// What a program ended with, as `proc.wait` and `proc.stop` give it: `{exit_status}`,
/// or `{signal}` with the signal's name.
fn ended_with(end: End) -> Value {
    let mut given = Record::default();
    match end {
        End::Status(status) => given.set("exit_status".into(), Value::Int(i64::from(status))),
        End::Signal(signal) => given.set("signal".into(), Value::text(sys::name(signal))),
    }
    Value::Record(given)
}

/// The failure of a `program` that `proc.start` did not give in this run.
pub(crate) fn not_started() -> Box<Failure> {
    Failure::new(
        FailureCode::BadArguments,
        "`program` is what proc.start gave in this run, and this is not",
    )
}
