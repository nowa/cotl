//! The uses of a call with `parallel`, done by processes of the tool itself (RFC 0018,
//! "The run and its end").
//!
//! A process does what a thread of [`crate::apart`] does, with the same loop: it is a
//! host of its own for the use that it does. What differs is what stands between the
//! run and the use. A process has memory of its own, which the system takes back when
//! it ends, and one that ends by a fault ends itself and not the run: the use that it
//! did has failed, with `lost`, and the next use has another process.
//!
//! The host and a process write to one another through a socket, which is the
//! standard input of the process: frames of [`crate::wire`]. A process that finds the
//! socket closed knows that the host is gone, and ends what it does.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};

use cotl_core::{Failure, FailureCode, SentFailure};

use crate::apart::{Handed, How, Report, Shared};
use crate::sys;
use crate::wire::{self, Frames, ToProcess};

/// The words after the name of the tool that start a process which does uses.
pub(crate) const SERVE: [&str; 2] = ["run", "--serve"];

/// A process, as the loop of the host knows it.
#[derive(Debug)]
struct Process {
    child: Child,
    link: UnixStream,
    frames: Frames,
    /// What it does now: the number of what the run asked, and whether that is a use
    /// of an action of a pack.
    busy: Option<(u32, bool)>,
    /// Whether it has ended, or wrote what is no frame: nothing more is handed to it.
    gone: bool,
}

impl Process {
    /// Starts a process of a program, with the socket as its standard input. The
    /// command goes with the start, and with it the host's own hold of the other end
    /// of the socket: a process that has ended is one that cannot be written to, and
    /// no write waits for a reader that is not there.
    fn start(mut tool: Command) -> io::Result<Self> {
        let (ours, theirs) = UnixStream::pair()?;
        let child = tool.stdin(Stdio::from(OwnedFd::from(theirs))).spawn()?;
        Ok(Self {
            child,
            link: ours,
            frames: Frames::default(),
            busy: None,
            gone: false,
        })
    }
}

/// The processes that do uses apart from the run.
#[derive(Debug)]
pub(crate) struct Processes {
    /// The frame that every process is written first: what it has of the run.
    shared: Vec<u8>,
    processes: Vec<Process>,
    /// The most processes at a time, which is the most uses that the host does.
    most: usize,
    /// The uses that wait for a process.
    waiting: VecDeque<(u32, Handed)>,
    /// What the processes have told, until the loop takes it.
    reports: Vec<Report>,
    /// The signal with which the processes were told that the run is being ended.
    told: Option<i32>,
}

/// What a use is answered whose process is no more.
fn lost(why: &str) -> How {
    let mut failure = Failure::new(
        FailureCode::Other("lost".into()),
        format!("the process that did a use of a call with `parallel` {why}"),
    );
    failure.is_final = true;
    How::Failed(SentFailure::of(&failure))
}

impl Processes {
    /// The processes of a host: as many as uses go on apart at a time, which the
    /// calls of the run and its place say, and no more than the threads would be.
    /// None is started before a use comes.
    pub(crate) fn new(shared: Shared) -> Self {
        Self {
            shared: ToProcess::Shared(shared).written(),
            processes: Vec::new(),
            most: sys::SEATS - 1,
            waiting: VecDeque::new(),
            reports: Vec::new(),
            told: None,
        }
    }

    pub(crate) fn most(&self) -> u32 {
        self.most as u32
    }

    /// Whether a use that was handed over is not answered yet.
    pub(crate) fn is_busy(&self) -> bool {
        !self.waiting.is_empty() || self.processes.iter().any(|process| process.busy.is_some())
    }

    /// Hands a use over: to a process that does nothing, to a new one, or to the
    /// next that is free.
    pub(crate) fn hand(&mut self, id: u32, of: Handed) {
        let free = |process: &Process| !process.gone && process.busy.is_none();
        if let Some(at) = self.processes.iter().position(free) {
            return self.give(at, id, of);
        }
        let live = self
            .processes
            .iter()
            .filter(|process| !process.gone)
            .count();
        if live < self.most {
            match self.start() {
                Ok(at) => return self.give(at, id, of),
                // With no process at all the use fails, and with some it waits.
                Err(why) if live == 0 => {
                    self.reports.push(Report {
                        thread: usize::MAX,
                        id,
                        how: lost(&format!("could not be started: {why}")),
                        temps: Vec::new(),
                        call: matches!(of, Handed::Call { .. }),
                    });
                    return;
                }
                Err(_) => self.most = live,
            }
        }
        self.waiting.push_back((id, of));
    }

    /// Writes a use to a process. One that cannot be written to is gone, and the
    /// use has failed.
    fn give(&mut self, at: usize, id: u32, of: Handed) {
        let call = matches!(of, Handed::Call { .. });
        let frame = ToProcess::Handed(id, of).written();
        let process = &mut self.processes[at];
        match wire::send(&mut process.link, &frame) {
            Ok(()) => process.busy = Some((id, call)),
            Err(_) => {
                process.gone = true;
                self.reports.push(Report {
                    thread: at,
                    id,
                    how: lost("has ended"),
                    temps: Vec::new(),
                    call,
                });
            }
        }
    }

    /// Starts one more process: the tool itself, with the socket as its standard
    /// input. What it writes and what it tells of failures goes where the script's
    /// own does. It is in the group of the host, so a signal of the terminal comes
    /// to it as to the host.
    fn start(&mut self) -> io::Result<usize> {
        let mut tool = Command::new(std::env::current_exe()?);
        tool.args(SERVE);
        let process = Process::start(tool)?;
        self.take_in(process)
    }

    /// Takes a process that has begun among those of the run, once it is written
    /// what every process is written first. One that cannot be written to is of no
    /// use to the run: it is ended, and awaited so that nothing of it is left in the
    /// system's table.
    fn take_in(&mut self, mut process: Process) -> io::Result<usize> {
        if let Err(error) = self.greet(&mut process.link) {
            let _ = process.child.kill();
            let _ = process.child.wait();
            return Err(error);
        }
        self.processes.push(process);
        Ok(self.processes.len() - 1)
    }

    /// Writes a process what every process of the run is written first.
    fn greet(&self, link: &mut UnixStream) -> io::Result<()> {
        wire::send(link, &self.shared)?;
        // A process that begins after the others were told is told as well.
        if let Some(signal) = self.told {
            wire::send(link, &ToProcess::End(signal).written())?;
        }
        Ok(())
    }

    /// The sockets of the processes that live, to wait on: each can be read once its
    /// process has told something, or has ended.
    pub(crate) fn links(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        let live = self.processes.iter().filter(|process| !process.gone);
        live.map(|process| process.link.as_fd())
    }

    /// Reads from the processes whose sockets can be read: `ready` says so for each
    /// that [`Processes::links`] gave, in that order.
    pub(crate) fn read(&mut self, ready: &[bool]) {
        let live: Vec<usize> = (0..self.processes.len())
            .filter(|at| !self.processes[*at].gone)
            .collect();
        for (at, _) in live.into_iter().zip(ready).filter(|(_, ready)| **ready) {
            self.read_one(at);
        }
    }

    fn read_one(&mut self, at: usize) {
        let process = &mut self.processes[at];
        let mut room = [0u8; 65536];
        let ended = match process.link.read(&mut room) {
            Ok(0) => true,
            Ok(read) => {
                process.frames.feed(&room[..read]);
                false
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => false,
            Err(_) => true,
        };
        while let Some(frame) = process.frames.next() {
            match Report::read(&frame, at) {
                Some(report) => {
                    process.busy = None;
                    self.reports.push(report);
                }
                // What is no report: the process is not one of this tool, or is
                // out of its mind. Nothing more is read from it.
                None => {
                    process.gone = true;
                    let _ = process.child.kill();
                }
            }
        }
        if ended || process.gone {
            process.gone = true;
            // It is awaited, so that nothing of it is left in the system's table.
            let _ = process.child.try_wait();
            if let Some((id, call)) = process.busy.take() {
                self.reports.push(Report {
                    thread: at,
                    id,
                    how: lost("ended before it told how the use ended"),
                    temps: Vec::new(),
                    call,
                });
            }
        }
        // A process that is free has the next use that waits, and where the process
        // is gone, another has it.
        if self.processes[at].busy.is_none()
            && let Some((id, of)) = self.waiting.pop_front()
        {
            self.hand(id, of);
        }
    }

    /// What the processes have told since this was last asked.
    pub(crate) fn reports(&mut self) -> Vec<Report> {
        std::mem::take(&mut self.reports)
    }

    /// Tells every process that the run is being ended: each ends the use that it
    /// does as at a signal, with its deferred steps. They are told once.
    pub(crate) fn tell(&mut self, signal: i32) {
        if self.told.replace(signal).is_some() {
            return;
        }
        self.write_all(&ToProcess::End(signal).written());
    }

    /// Tells every process that the host waits for the deferred steps no longer.
    pub(crate) fn give_up(&mut self) {
        self.write_all(&ToProcess::GiveUp.written());
    }

    fn write_all(&mut self, frame: &[u8]) {
        for process in self.processes.iter_mut().filter(|process| !process.gone) {
            // One that cannot be written to has ended, which the loop reads next.
            let _ = wire::send(&mut process.link, frame);
        }
    }
}

impl Drop for Processes {
    /// The host is done with the run: the socket of each process is closed, by
    /// which the process knows that nothing more comes, and ends. One that still
    /// does a use, after the host has waited for it, is ended as nothing can make
    /// it tidy. Each is awaited, so that nothing of it is left in the system's
    /// table for a host that goes on.
    fn drop(&mut self) {
        let mut ended = Vec::new();
        for process in self.processes.drain(..) {
            let Process {
                mut child,
                link,
                busy,
                ..
            } = process;
            drop(link);
            if busy.is_some() {
                let _ = child.kill();
            }
            ended.push(child);
        }
        for mut child in ended {
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::Sent;
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::Duration;

    /// What a run has, with a text of the script.
    fn shared(text: String) -> Shared {
        Shared {
            trace: false,
            file: "script.cotl".into(),
            known: "/x/script.cotl".into(),
            text,
            used: Vec::new(),
            place: None,
            packs: Vec::new(),
        }
    }

    /// A process of a shell with these steps, in the place of the tool, and the
    /// path of a file of the test, which the steps have as `$0`.
    fn process_of(name: &str, steps: &str) -> (Process, PathBuf) {
        let note = std::env::temp_dir().join(format!("cotl-run-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&note);
        let mut tool = Command::new("sh");
        tool.args(["-c", steps]).arg(&note);
        let _alone = sys::alone();
        (Process::start(tool).expect("it starts"), note)
    }

    #[test]
    fn a_process_that_begins_once_the_others_were_told_is_told_as_well() {
        // A program that keeps what it is written.
        let (process, note) = process_of("told", "exec cat > \"$0\"");
        let mut processes = Processes::new(shared("action main() {\n}\n".into()));
        processes.tell(sys::TERM);
        assert_eq!(processes.take_in(process).ok(), Some(0));
        let mut written = processes.shared.clone();
        written.extend_from_slice(&ToProcess::End(sys::TERM).written());
        // The host is done with the run: the socket is closed, by which the
        // program ends, and it is awaited.
        drop(processes);
        let kept = std::fs::read(&note).expect("the program kept what it read");
        let _ = std::fs::remove_file(&note);
        assert_eq!(kept, written);
    }

    #[test]
    fn a_process_that_cannot_be_written_to_is_none_of_the_run_and_is_awaited() {
        // A shell that writes down its number, lets go of what it reads, and stays.
        let (process, note) = process_of("gone", "echo $$ > \"$0\"; exec sleep 30 <&-");
        // More than a socket holds of what nothing reads, so the write waits for
        // the process: for its reading, or for its end of the socket to be closed.
        let shared = shared(" ".repeat(8 << 20));
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || {
            let mut processes = Processes::new(shared);
            let taken = processes.take_in(process);
            let _ = tell.send((taken.is_err(), processes.processes.len()));
        });
        let (failed, kept) = told
            .recv_timeout(Duration::from_secs(20))
            .expect("the write comes back, and the process is awaited");
        assert!(failed);
        assert_eq!(kept, 0);
        let pid = std::fs::read_to_string(&note).expect("the shell wrote its number");
        let _ = std::fs::remove_file(&note);
        let pid: u32 = pid.trim().parse().expect("a number");
        // Awaited: the number is that of no process, not of one that has ended.
        assert_eq!(sys::signal(pid, 0, false), Sent::Gone);
    }
}
