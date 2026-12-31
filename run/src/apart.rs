//! The uses of a call with `parallel`, done apart from the run (RFC 0018, "The run and
//! its end").
//!
//! A use that the run hands over is done by a thread, which is a host of its own for
//! it: it has the files loaded for itself, does the steps of the use in a run of its
//! own, waits for the programs of that run, and ends it at a signal with its
//! deferred steps, all as the loop of the host does for the run of the script.
//! Nothing that a run holds goes from one thread to another: what goes over is the
//! use and what it gave, written out.
//!
//! A thread is started when a use comes and none is free, up to the most that the
//! host does at a time, and then lives as long as the run of the script: the next use
//! finds it with the files loaded. When the host is done with the run, each thread is
//! told that nothing more comes, and ends, and its seat is the next thread's.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use std::os::fd::BorrowedFd;

use cotl_core::{Failure, FailureCode, Files, Sent, SentFailure, UseApart, UseError, Used};

use crate::processes::Processes;
use crate::sys::{self, Signals};

/// The stack of a thread that does uses: that of the first thread of a program, as
/// the system gives it where nothing sets another, since the steps of a use are done
/// as those of the script are.
const STACK: usize = 8 << 20;

/// How a use that a thread did ended.
#[derive(Debug)]
pub(crate) enum How {
    Gave(Sent),
    Failed(SentFailure),
    /// With `stop`, which ends the run.
    Stopped,
    /// It was ended with the run, at a signal with this number.
    Signal(i32),
}

/// What a thread tells of a use that it has done.
#[derive(Debug)]
pub(crate) struct Report {
    /// The thread, by its place among those of the host.
    pub(crate) thread: usize,
    /// The number of what the run asked.
    pub(crate) id: u32,
    pub(crate) how: How,
    /// What `file.temp` made in the use without `keep`: it is the run's from here,
    /// and is removed when the run ends.
    pub(crate) temps: Vec<PathBuf>,
    /// Whether it was a use of an action of a pack.
    pub(crate) call: bool,
}

/// What every thread has of the run: how it was begun, and the texts of its files
/// as they were read when the script was loaded.
#[derive(Debug)]
pub(crate) struct Shared {
    /// Whether each call is printed before it is done.
    pub(crate) trace: bool,
    /// The file as the person wrote it, and the name under which it was loaded.
    pub(crate) file: String,
    pub(crate) known: String,
    pub(crate) text: String,
    /// The files that the script uses, each by the file that names it and the path
    /// that it is named by.
    pub(crate) used: Vec<((String, String), Used)>,
    /// The text of the place, where the run has one of a file.
    pub(crate) place: Option<String>,
    /// The packs that come from programs, as JSON. A use apart uses no action of one,
    /// and the files that it loads may name them.
    pub(crate) packs: Vec<String>,
}

/// The files that were read when the script was loaded, given again as they were.
pub(crate) struct Again<'a>(pub(crate) &'a Shared);

impl Files for Again<'_> {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let kept = self.0.used.iter();
        kept.into_iter()
            .find(|((by, named), _)| by == from && named == path)
            .map(|(_, used)| used.clone())
            .ok_or_else(|| "the file was not read when the script was loaded".into())
    }
}

/// What a thread is handed, of a call with `parallel`.
#[derive(Debug)]
pub(crate) enum Handed {
    /// A use of an action of the file, which the thread does in a run of its own.
    Use(UseApart),
    /// A use of an action of a pack that is done at once and may take a while, with
    /// its arguments written out.
    Call { action: Arc<str>, args: Sent },
    /// Nothing more comes: the one that does uses ends. A thread is told so when the
    /// host is done with the run, and a process when its host is gone.
    Quit,
}

/// What a thread was handed and has not begun, each with the number of what the
/// run asked.
pub(crate) type Inbox = Mutex<VecDeque<(u32, Handed)>>;
/// What the threads tell the loop of the host.
pub(crate) type Reports = Mutex<VecDeque<Report>>;

/// A thread, as the loop of the host knows it.
#[derive(Debug)]
struct Thread {
    inbox: Arc<Inbox>,
    /// The seat of its signals, by which it is woken.
    seat: usize,
    busy: bool,
    /// The thread itself, to await its end.
    handle: Option<std::thread::JoinHandle<()>>,
}

/// The threads that do uses apart from the run.
#[derive(Debug)]
pub(crate) struct Threads {
    shared: Arc<Shared>,
    reports: Arc<Reports>,
    threads: Vec<Thread>,
    /// The most threads, which is the most uses that the host does at a time.
    most: usize,
    /// The uses that wait for a thread.
    waiting: VecDeque<(u32, Handed)>,
    /// How many uses the threads do now.
    going: usize,
    /// The signal with which the threads were told that the run is being ended,
    /// once they were.
    told: Option<i32>,
}

/// What a use is answered where no thread can do it.
fn no_thread(why: &dyn std::fmt::Display) -> How {
    let failure = Failure::new(
        FailureCode::Refused,
        format!("no thread could be started for a use of a call with `parallel`: {why}"),
    );
    How::Failed(SentFailure::of(&failure))
}

impl Threads {
    /// The threads of a host: as many as uses go on apart at a time, which the calls
    /// of the run and its place say, and no more than have a seat. None is started
    /// before a use comes.
    pub(crate) fn new(shared: Shared) -> Self {
        Self {
            shared: Arc::new(shared),
            reports: Arc::default(),
            threads: Vec::new(),
            most: sys::SEATS - 1,
            waiting: VecDeque::new(),
            going: 0,
            told: None,
        }
    }

    /// The most uses that the host does apart at a time.
    pub(crate) fn most(&self) -> u32 {
        self.most as u32
    }

    /// Whether a use that was handed over is not answered yet.
    pub(crate) fn is_busy(&self) -> bool {
        self.going > 0 || !self.waiting.is_empty()
    }

    /// Hands a use over: to a thread that does nothing, to a new one, or to the next
    /// that is free.
    pub(crate) fn hand(&mut self, id: u32, of: Handed) {
        if let Some(at) = self.threads.iter().position(|thread| !thread.busy) {
            return self.give(at, id, of);
        }
        if self.threads.len() < self.most {
            match self.start() {
                Ok(()) => return self.give(self.threads.len() - 1, id, of),
                // With no thread at all the use fails, and with some it waits for one.
                Err(why) if self.threads.is_empty() => {
                    let how = no_thread(&why);
                    let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
                    reports.push_back(Report {
                        thread: usize::MAX,
                        id,
                        how,
                        temps: Vec::new(),
                        call: matches!(of, Handed::Call { .. }),
                    });
                    return;
                }
                Err(_) => self.most = self.threads.len(),
            }
        }
        self.waiting.push_back((id, of));
    }

    fn give(&mut self, at: usize, id: u32, of: Handed) {
        let thread = &mut self.threads[at];
        thread.busy = true;
        self.going += 1;
        let mut inbox = thread.inbox.lock().unwrap_or_else(PoisonError::into_inner);
        inbox.push_back((id, of));
        drop(inbox);
        sys::nudge(thread.seat);
    }

    /// Starts one more thread. Its seat is taken here, so that the loop of the host
    /// can wake it and tell it of the end of the run from its first moment.
    fn start(&mut self) -> std::io::Result<()> {
        let signals = Signals::seat_for_a_thread()?;
        let seat = signals.seat();
        let inbox: Arc<Inbox> = Arc::default();
        let at = self.threads.len();
        let (shared, mine, reports) = (self.shared.clone(), inbox.clone(), self.reports.clone());
        let handle = std::thread::Builder::new()
            .name(format!("uses apart {}", at + 1))
            .stack_size(STACK)
            .spawn(move || {
                let mut tell = |mut report: Report| {
                    report.thread = at;
                    reports
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push_back(report);
                    // The loop of the host waits on the first seat.
                    sys::nudge(0);
                };
                crate::script::serve(&shared, signals, &mine, &mut tell);
            })?;
        self.threads.push(Thread {
            inbox,
            seat,
            busy: false,
            handle: Some(handle),
        });
        // A thread that begins after the threads were told is told as well.
        if let Some(signal) = self.told {
            sys::tell(seat, signal);
        }
        Ok(())
    }

    /// What the threads have told since this was last asked. A thread that told of
    /// its use is free, and has the next use that waits.
    pub(crate) fn reports(&mut self) -> Vec<Report> {
        let came: Vec<Report> = {
            let mut reports = self.reports.lock().unwrap_or_else(PoisonError::into_inner);
            reports.drain(..).collect()
        };
        for report in &came {
            let Some(thread) = self.threads.get_mut(report.thread) else {
                continue;
            };
            thread.busy = false;
            self.going -= 1;
            if let Some((id, of)) = self.waiting.pop_front() {
                self.give(report.thread, id, of);
            }
        }
        came
    }

    /// Tells every thread that the run is being ended: each ends the use that it
    /// does as at a signal, with its deferred steps. A thread that a signal of the
    /// system has told already does nothing more for it. They are told once.
    pub(crate) fn tell(&mut self, signal: i32) {
        if self.told.replace(signal).is_some() {
            return;
        }
        for thread in &self.threads {
            sys::tell(thread.seat, signal);
        }
    }
}

impl Drop for Threads {
    /// The host is done with the run: each thread is told that nothing more comes.
    /// One that does nothing ends at once, and is awaited, so that its seat is free
    /// for a run that the same process begins next. One that still does a use,
    /// after the host has waited for it, is left: it ends when the use does.
    fn drop(&mut self) {
        // What the threads have told last says which of them are free.
        let _ = self.reports();
        for thread in &mut self.threads {
            let mut inbox = thread.inbox.lock().unwrap_or_else(PoisonError::into_inner);
            inbox.push_back((0, Handed::Quit));
            drop(inbox);
            sys::nudge(thread.seat);
        }
        for thread in &mut self.threads {
            if !thread.busy
                && let Some(handle) = thread.handle.take()
            {
                let _ = handle.join();
            }
        }
    }
}

/// What does the uses that a run hands over: threads of the host, or processes of
/// the tool.
#[derive(Debug)]
pub(crate) enum Workers {
    Threads(Threads),
    Processes(Processes),
}

impl Workers {
    /// The most uses that the host does apart at a time.
    pub(crate) fn most(&self) -> u32 {
        match self {
            Self::Threads(threads) => threads.most(),
            Self::Processes(processes) => processes.most(),
        }
    }

    /// Whether a use that was handed over is not answered yet.
    pub(crate) fn is_busy(&self) -> bool {
        match self {
            Self::Threads(threads) => threads.is_busy(),
            Self::Processes(processes) => processes.is_busy(),
        }
    }

    /// Hands a use over.
    pub(crate) fn hand(&mut self, id: u32, of: Handed) {
        match self {
            Self::Threads(threads) => threads.hand(id, of),
            Self::Processes(processes) => processes.hand(id, of),
        }
    }

    /// What was told of the uses since this was last asked.
    pub(crate) fn reports(&mut self) -> Vec<Report> {
        match self {
            Self::Threads(threads) => threads.reports(),
            Self::Processes(processes) => processes.reports(),
        }
    }

    /// Tells each that the run is being ended, once.
    pub(crate) fn tell(&mut self, signal: i32) {
        match self {
            Self::Threads(threads) => threads.tell(signal),
            Self::Processes(processes) => processes.tell(signal),
        }
    }

    /// The host waits for the deferred steps of the uses no longer. A thread knows
    /// it by the signal or the time that told the loop, and a process is told.
    pub(crate) fn give_up(&mut self) {
        if let Self::Processes(processes) = self {
            processes.give_up();
        }
    }

    /// What the loop waits on beside its signals: the sockets of the processes. A
    /// thread wakes the loop through its signals.
    pub(crate) fn links(&self) -> Vec<BorrowedFd<'_>> {
        match self {
            Self::Threads(_) => Vec::new(),
            Self::Processes(processes) => processes.links().collect(),
        }
    }

    /// Reads from those of [`Workers::links`] that can be read.
    pub(crate) fn read(&mut self, ready: &[bool]) {
        if let Self::Processes(processes) = self {
            processes.read(ready);
        }
    }
}
