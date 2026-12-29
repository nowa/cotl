//! What the programs of a step started, and what those started: a step that is ended ends
//! all of it (RFC 0018, "The run and its end").
//!
//! The host knows the programs that it started itself, and learns of the others from the
//! system, which tells of each process its parent. A process whose parent ended is given
//! another one, so what is under a program is looked for before the program is sent a
//! signal, and what was found once is remembered. A program may start others all the
//! while, as `make` does: it is stopped before it is looked under, and goes on with the
//! signal that ends it. What it starts after that and before it ends has no parent by
//! which it could be found: the C library puts every signal off while it starts a
//! process, so a program that is stopped there does start that one still.

use std::time::{Duration, Instant};

use crate::sys::{self, Process, Said, Sent};

/// How many times the host looks for more processes under those of a step.
const MOST_LOOKS: usize = 64;
/// How long it waits in all for them to stop. On a machine with much to do one that was
/// sent a signal has its turn only after a while.
const MOST_TIME: Duration = Duration::from_secs(1);
/// How long it waits for one of them to stop before it sends the signal once more. macOS
/// loses a signal that comes while a process becomes another program.
const AGAIN: Duration = Duration::from_millis(20);

/// The processes under the programs of a step, as far as they were found.
#[derive(Debug, Default)]
pub(crate) struct Kin(Vec<Under>);

/// One of them.
#[derive(Debug)]
struct Under {
    process: Process,
    /// Whether the host stopped it and has not let it go on yet.
    held: bool,
    /// Whether the system refused the signal that was to end it.
    refused: bool,
}

impl Under {
    /// Whether it has ended. Where the system does not say, it is taken to run: what was
    /// stopped must go on.
    fn has_ended(&self) -> bool {
        match sys::process(self.process.pid) {
            Said::Runs(process) => process != self.process,
            Said::Gone => true,
            Said::Nothing => false,
        }
    }

    /// Sends it a signal, where its number is still its own. Where the system does not say,
    /// it is that of one which the host stopped: that one does not end by itself.
    fn send(&self, signal: i32) -> Sent {
        let is_there = match sys::process(self.process.pid) {
            Said::Runs(process) => process == self.process,
            Said::Gone => false,
            Said::Nothing => self.held,
        };
        if is_there {
            sys::signal(self.process.pid, signal, false)
        } else {
            Sent::Gone
        }
    }
}

impl Kin {
    /// Looks for what is under these programs, which run or were not awaited yet, and
    /// under what was found before, and forgets what has ended. It tells whether there was
    /// one more than before.
    ///
    /// Where the system names processes by other numbers than this host has for them,
    /// nothing is found: what is under a number there is no matter of the step.
    pub(crate) fn find(&mut self, programs: &[u32]) -> bool {
        if !sys::names_by_own_numbers() {
            return false;
        }
        let all = sys::processes();
        // One that is not among them is asked for by itself: the system may have told of
        // some only, or of none.
        self.0
            .retain(|kin| all.contains(&kin.process) || !kin.has_ended());
        let before = self.0.len();
        // One is added at a time and then looked under in its turn.
        let mut at = 0;
        let mut under: Vec<u32> = programs.to_vec();
        under.extend(self.0.iter().map(|kin| kin.process.pid));
        while let Some(parent) = under.get(at).copied() {
            at += 1;
            for process in all.iter().filter(|process| process.parent == parent) {
                if !under.contains(&process.pid) {
                    under.push(process.pid);
                    self.0.push(Under {
                        process: *process,
                        held: false,
                        refused: false,
                    });
                }
            }
        }
        self.0.len() > before
    }

    /// Sends a signal that ends a program to these programs and to all that is under them.
    /// Each is stopped first, from the top down, until nothing more is found: a process
    /// that is stopped starts no other one. One that the host may not signal is not
    /// stopped and may start others for ever, so the host looks so many times at most.
    ///
    /// One that the system keeps from KILL is forgotten: nothing that the host sends ends
    /// it, so nobody is to wait for it.
    pub(crate) fn end(&mut self, programs: &[u32], signal: i32) {
        // Else the system tells of other processes than these.
        if sys::names_by_own_numbers() {
            let until = Instant::now() + MOST_TIME;
            for _ in 0..MOST_LOOKS {
                self.stop(programs, until);
                if !self.find(programs) {
                    break;
                }
            }
        }
        for pid in programs {
            let _ = sys::signal(*pid, signal, false);
        }
        for kin in &mut self.0 {
            kin.refused = kin.send(signal) == Sent::Refused;
        }
        for pid in programs {
            let _ = sys::signal(*pid, sys::CONT, false);
        }
        for kin in &mut self.0 {
            let _ = kin.send(sys::CONT);
            kin.held = false;
        }
        if signal == sys::KILL {
            self.0.retain(|kin| !kin.refused);
        }
    }

    /// Stops these programs and what was found under them. A signal is sent before it
    /// arrives, and a process may be in the middle of starting another one, so the host
    /// looks until each has stopped.
    fn stop(&mut self, programs: &[u32], until: Instant) {
        // A program was not awaited yet, so its number is its own still.
        let mut sent: Vec<(u32, Option<usize>)> = programs
            .iter()
            .filter(|pid| sys::signal(**pid, sys::STOP, false) == Sent::Taken)
            .map(|pid| (*pid, None))
            .collect();
        for (at, kin) in self.0.iter_mut().enumerate() {
            if kin.send(sys::STOP) == Sent::Taken {
                kin.held = true;
                sent.push((kin.process.pid, Some(at)));
            }
        }
        for (pid, at) in sent {
            let mut again = Instant::now() + AGAIN;
            while matches!(sys::process(pid), Said::Runs(process) if !process.stopped) {
                let now = Instant::now();
                if now >= until {
                    break;
                }
                if now >= again {
                    let _ = match at {
                        Some(at) => self.0[at].send(sys::STOP),
                        None => sys::signal(pid, sys::STOP, false),
                    };
                    again = now + AGAIN;
                }
                std::thread::sleep(Duration::from_micros(100));
            }
        }
    }

    /// Sends each of them a signal, or only those that are not in this group.
    pub(crate) fn signal(&self, signal: i32, but: Option<u32>) {
        for kin in &self.0 {
            if Some(kin.process.group) != but {
                let _ = kin.send(signal);
            }
        }
    }

    /// Whether one of them still runs. Those that ended are forgotten.
    pub(crate) fn lives(&mut self) -> bool {
        self.0.retain(|kin| !kin.has_ended());
        !self.0.is_empty()
    }
}

#[cfg(all(
    test,
    any(target_os = "linux", target_os = "android", target_vendor = "apple")
))]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    use std::process::Child;

    use super::*;

    /// A shell that starts another one, which starts a program, says so and waits. The
    /// second shell and the program are under the first.
    fn started() -> Child {
        let _alone = sys::alone();
        let mut program = Command::new("sh")
            .args(["-c", "sh -c 'sleep 60 & echo; wait' & wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        let mut out = BufReader::new(program.stdout.take().unwrap());
        out.read_line(&mut said).unwrap();
        program
    }

    fn is_stopped(pid: u32) -> bool {
        matches!(sys::process(pid), Said::Runs(process) if process.stopped)
    }

    /// Waits until none of them runs.
    fn all_have_ended(kin: &mut Kin) {
        let until = Instant::now() + Duration::from_secs(20);
        while kin.lives() {
            assert!(Instant::now() < until, "{kin:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn all_that_runs_under_a_program_is_stopped_and_ended_with_it() {
        let mut program = started();
        let programs = [program.id()];
        let mut kin = Kin::default();
        assert!(kin.find(&programs));
        assert_eq!(kin.0.len(), 2, "{kin:?}");
        assert!(!kin.find(&programs), "nothing more is found");
        let until = Instant::now() + Duration::from_secs(20);
        kin.stop(&programs, until);
        for pid in kin.0.iter().map(|kin| kin.process.pid).chain(programs) {
            assert!(is_stopped(pid), "{pid} of {kin:?}");
        }

        kin.end(&programs, sys::TERM);
        program.wait().unwrap();
        all_have_ended(&mut kin);
    }

    /// As where the host has as many files open as it may, just then.
    #[test]
    fn what_was_stopped_goes_on_where_the_system_says_nothing_more() {
        let mut program = started();
        let programs = [program.id()];
        let mut kin = Kin::default();
        assert!(kin.find(&programs));
        kin.stop(&programs, Instant::now() + Duration::from_secs(20));

        sys::says_nothing(true);
        assert!(!kin.find(&programs));
        assert!(kin.lives());
        assert_eq!(kin.0.len(), 2, "{kin:?}");
        kin.end(&programs, sys::TERM);
        // None is held any more, and one of which nothing is known is sent nothing: its
        // number may be that of another by now.
        for kin in &kin.0 {
            assert_eq!((kin.held, kin.send(sys::KILL)), (false, Sent::Gone));
        }
        sys::says_nothing(false);

        program.wait().unwrap();
        all_have_ended(&mut kin);
    }

    #[test]
    fn one_that_the_system_keeps_from_kill_is_waited_for_no_longer() {
        let mut program = started();
        let programs = [program.id()];
        let mut kin = Kin::default();
        assert!(kin.find(&programs));
        let sleeps = kin.0[1].process.pid;
        sys::out_of_reach(sleeps, true);
        // It has its time after TERM like every other, and may end by itself.
        kin.end(&programs, sys::TERM);
        assert!(kin.lives());
        kin.end(&programs, sys::KILL);
        program.wait().unwrap();
        all_have_ended(&mut kin);
        assert!(matches!(sys::process(sleeps), Said::Runs(process) if !process.stopped));
        sys::out_of_reach(sleeps, false);
        assert_eq!(sys::signal(sleeps, sys::KILL, false), Sent::Taken);
    }
}
