//! The uses of a call with `parallel` that a host of rules does apart from their runs
//! (RFC 0019, "The run of a rule").
//!
//! The threads are those of `cotl run` ([`Threads`]), and live as long as the host: each has
//! the files of the rules loaded for itself once it does a use of them, and keeps them for the
//! uses of every run that comes later. What a use counts is drawn from what the place gives
//! its run ([`cotl_core::Run::apart_within_limits`]), so the host holds a run with its uses to
//! the same limits whichever thread does them.
//!
//! The loop of the host alone takes the signals of the system and knows which runs are
//! being ended. It says to a thread when the use that it does is to end.

use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

use cotl_core::{Failure, FailureCode, Host, Loaded, Reply, SentFailure, UseApart, Used, load};

use crate::apart::{Again, Handed, How, Inbox, Report, Threads};
use crate::script::Script;
use crate::sys::{self, Signals};

/// The most uses that the host does apart from its runs at a time.
pub(crate) const MOST: u32 = sys::SEATS as u32 - 1;

/// A file of the rules, as the host read it.
pub(crate) struct File {
    pub(crate) written: String,
    pub(crate) known: String,
    pub(crate) text: String,
}

/// What each thread has of the host: the texts that it was made from.
pub(crate) struct OfRules {
    pub(crate) trace: bool,
    pub(crate) files: Vec<File>,
    /// The files that those use, each by the file that names it and the path that it is
    /// named by.
    pub(crate) used: Vec<((String, String), Used)>,
    /// The folder that the host works in.
    pub(crate) folder: PathBuf,
    /// Makes the host of the rules once more, at the same place.
    pub(crate) host: Box<dyn Fn() -> Result<Host, String> + Send + Sync>,
}

impl OfRules {
    /// What a thread does for as long as it lives.
    fn does_uses(&self, signals: &Signals, inbox: &Inbox, tell: &mut dyn FnMut(Report)) {
        signals.sit();
        let host = (self.host)();
        let mut loaded: Vec<Option<Result<Loaded, String>>> = Vec::new();
        loaded.resize_with(self.files.len(), || None);
        while let (id, Handed::Use { of, file }) = next_use(inbox, signals) {
            let (how, temps) = match &host {
                Ok(host) => {
                    let of_file = loaded[file].get_or_insert_with(|| self.load(file, host));
                    match of_file {
                        Ok(loaded) => self.does(of, file, loaded, host, signals),
                        Err(why) => (not_loaded(why), Vec::new()),
                    }
                }
                Err(why) => (not_loaded(why), Vec::new()),
            };
            tell(Report {
                thread: 0,
                id,
                how,
                temps,
                call: false,
            });
        }
    }

    fn load(&self, file: usize, host: &Host) -> Result<Loaded, String> {
        let File { known, text, .. } = &self.files[file];
        load(known, text, host, &mut Again(&self.used)).map_err(|found| {
            let error = found.into_iter().find(|finding| finding.is_error());
            error.map_or_else(String::new, |finding| finding.message)
        })
    }

    /// Does a use in a run of its own, as the run of a rule is done. Gives how it ended, and
    /// what it made for a while, which is of the run that asked for it.
    fn does(
        &self,
        of: UseApart,
        file: usize,
        loaded: &Loaded,
        host: &Host,
        signals: &Signals,
    ) -> (How, Vec<PathBuf>) {
        let File { written, known, .. } = &self.files[file];
        let script = Script::hosted(
            self.trace,
            written,
            known,
            loaded,
            host,
            signals,
            &self.folder,
        );
        script.does_a_use(loaded, of)
    }
}

/// What a use ends with whose files the thread could not load. They were loaded once, so this
/// does not come to pass.
fn not_loaded(why: &str) -> How {
    let message = format!("the files could not be loaded for a use apart: {why}");
    How::Failed(SentFailure::of(&Failure::new(
        FailureCode::Refused,
        message,
    )))
}

/// The next use that a thread is handed. What the loop of the host told it before is of a use
/// that is over, and is forgotten in the moment in which this one is taken: see
/// [`Threads::end`].
fn next_use(inbox: &Inbox, signals: &Signals) -> (u32, Handed) {
    loop {
        let mut handed = inbox.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(next) = handed.pop_front() {
            let _ = signals.came();
            return next;
        }
        drop(handed);
        sys::wait(&[signals.fd()], None);
        let _ = signals.came();
    }
}

/// A use that was handed to the threads, until they have told of it.
#[derive(Debug)]
struct Open {
    /// Its number among the threads.
    id: u32,
    /// The run that asked for it, and the number under which the rules are told of it.
    run: u64,
    number: u64,
    is: Is,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    /// It goes on, and its run waits for it.
    Open,
    /// The threads were told to end it, and its run waits for that.
    Ending,
    /// It is over, since what read the output of the host has gone. Its run is told once the
    /// host ends that run.
    Broken,
    /// Its run waits for it no longer.
    GivenUp,
}

/// What became of a use.
#[derive(Debug)]
pub(crate) struct Told {
    pub(crate) run: u64,
    /// The number for the rules, and how the use ended. `None` where they wait for no answer.
    pub(crate) reply: Option<(u64, Reply)>,
    /// What it made for a while.
    pub(crate) temps: Vec<PathBuf>,
}

/// The threads of a host of rules, and the uses that they were handed.
#[derive(Debug)]
pub(crate) struct Crew {
    threads: Threads,
    open: Vec<Open>,
    handed: u32,
}

impl Crew {
    /// The threads for these files. None is started before a use comes.
    pub(crate) fn new(of: OfRules) -> Self {
        let what = move |signals: Signals, inbox: &Inbox, tell: &mut dyn FnMut(Report)| {
            of.does_uses(&signals, inbox, tell);
        };
        Self {
            threads: Threads::that_do(Arc::new(what), true),
            open: Vec::new(),
            handed: 0,
        }
    }

    /// Hands a use over, of the file with this place among those of the host.
    pub(crate) fn hand(&mut self, run: u64, number: u64, file: usize, of: UseApart) {
        self.handed = self.handed.wrapping_add(1);
        self.open.push(Open {
            id: self.handed,
            run,
            number,
            is: Is::Open,
        });
        self.threads.hand(self.handed, Handed::Use { of, file });
    }

    /// Ends a use, with its deferred steps. `goes_on` says that the host sends the signal to
    /// the programs of the use. The answer is given where the use is over by now.
    pub(crate) fn end(&mut self, number: u64, signal: i32, goes_on: bool) -> Option<Reply> {
        let at = self.open.iter().position(|open| open.number == number)?;
        let open = &mut self.open[at];
        if open.is == Is::Broken {
            self.open.remove(at);
            return Some(Reply::Ended);
        }
        open.is = Is::Ending;
        self.threads.end(open.id, signal, goes_on);
        None
    }

    /// The run waits for this use no longer: it is ended at once. Whether it was one of a
    /// thread's.
    pub(crate) fn give_up(&mut self, number: u64) -> bool {
        let Some(at) = self.open.iter().position(|open| open.number == number) else {
            return false;
        };
        let open = &mut self.open[at];
        if open.is == Is::Broken {
            self.open.remove(at);
            return true;
        }
        open.is = Is::GivenUp;
        self.threads.give_up(open.id);
        true
    }

    /// Ends at once whatever goes on.
    pub(crate) fn give_up_all(&mut self) {
        let numbers: Vec<u64> = self.open.iter().map(|open| open.number).collect();
        for number in numbers {
            self.give_up(number);
        }
    }

    /// Whether the threads do a use still.
    pub(crate) fn is_busy(&self) -> bool {
        self.open.iter().any(|open| open.is != Is::Broken)
    }

    /// What the threads have told since this was last asked, and whether one of them found
    /// that what read the output of the host has gone.
    pub(crate) fn told(&mut self) -> (Vec<Told>, bool) {
        let mut told = Vec::new();
        let mut broken = false;
        for Report { id, how, temps, .. } in self.threads.reports() {
            let Some(at) = self.open.iter().position(|open| open.id == id) else {
                continue;
            };
            let Open {
                run, number, is, ..
            } = self.open[at];
            let reply = match how {
                How::Gave(gave) => Reply::Gave(gave.into_value()),
                How::Failed(failure) => Reply::Failed(failure.into_failure()),
                How::Stopped => Reply::Stopped,
                // Nothing but that ends a use which the host did not end.
                How::Signal(_) if is == Is::Open => {
                    self.open[at].is = Is::Broken;
                    broken = true;
                    told.push(Told {
                        run,
                        reply: None,
                        temps,
                    });
                    continue;
                }
                How::Signal(_) => Reply::Ended,
            };
            self.open.remove(at);
            told.push(Told {
                run,
                reply: (is != Is::GivenUp).then_some((number, reply)),
                temps,
            });
        }
        (told, broken)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The loop of the host may end a use in the moment in which it is over. What the thread
    /// was told then does not end its next one.
    #[test]
    fn a_thread_forgets_what_it_was_told_of_the_use_before() {
        // The first seat is that of the loop.
        let _loop = Signals::quiet().expect("the first seat");
        let signals = Signals::seat_for_a_thread(true).expect("a seat");
        let inbox = Inbox::default();
        let next = (7, Handed::Quit);
        inbox.lock().expect("the inbox").push_back(next);
        sys::tell(signals.seat(), sys::TERM, true);
        assert!(matches!(next_use(&inbox, &signals), (7, Handed::Quit)));
        assert!(signals.came().is_empty());
    }
}
