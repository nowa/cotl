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

use crate::sys::{self, Process, Sent};

/// How many times the host looks for more processes under those of a step.
const MOST_LOOKS: usize = 64;
/// How long it waits in all for them to stop. On a machine with much to do one that was
/// sent a signal has its turn only after a while.
const MOST_TIME: Duration = Duration::from_secs(1);

/// The processes under the programs of a step, as far as they were found.
#[derive(Debug, Default)]
pub(crate) struct Kin(Vec<Process>);

impl Kin {
    /// Looks for what is under these programs, which run or were not awaited yet, and
    /// under what was found before, and forgets what has ended. It tells whether there was
    /// one more than before.
    pub(crate) fn find(&mut self, programs: &[u32]) -> bool {
        let all = sys::processes();
        self.0.retain(|kin| all.contains(kin));
        let before = self.0.len();
        // One is added at a time and then looked under in its turn.
        let mut at = 0;
        let mut under: Vec<u32> = programs.to_vec();
        under.extend(self.0.iter().map(|kin| kin.pid));
        while let Some(parent) = under.get(at).copied() {
            at += 1;
            for process in all.iter().filter(|process| process.parent == parent) {
                if !under.contains(&process.pid) {
                    under.push(process.pid);
                    self.0.push(*process);
                }
            }
        }
        self.0.len() > before
    }

    /// Sends a signal that ends a program to these programs and to all that is under them.
    /// Each is stopped first, from the top down, until nothing more is found: a process
    /// that is stopped starts no other one. One that the host may not signal is not
    /// stopped and may start others for ever, so the host looks so many times at most.
    pub(crate) fn end(&mut self, programs: &[u32], signal: i32) {
        let until = Instant::now() + MOST_TIME;
        for _ in 0..MOST_LOOKS {
            self.stop(programs, until);
            if !self.find(programs) {
                break;
            }
        }
        for signal in [signal, sys::CONT] {
            for pid in programs {
                let _ = sys::signal(*pid, signal, false);
            }
            self.signal(signal, None);
        }
    }

    /// Stops these programs and what was found under them. A signal is sent before it
    /// arrives, and a process may be in the middle of starting another one, so the host
    /// looks until each has stopped.
    fn stop(&self, programs: &[u32], until: Instant) {
        let kin = self.0.iter().filter(|kin| kin.runs()).map(|kin| kin.pid);
        let sent: Vec<u32> = programs
            .iter()
            .copied()
            .chain(kin)
            .filter(|pid| matches!(sys::signal(*pid, sys::STOP, false), Sent::Taken))
            .collect();
        for pid in sent {
            while sys::process(pid).is_some_and(|process| !process.stopped)
                && Instant::now() < until
            {
                std::thread::sleep(Duration::from_micros(100));
            }
        }
    }

    /// Sends each of them a signal, or only those that are not in this group.
    pub(crate) fn signal(&self, signal: i32, but: Option<u32>) {
        for kin in &self.0 {
            if Some(kin.group) != but && kin.runs() {
                let _ = sys::signal(kin.pid, signal, false);
            }
        }
    }

    /// Whether one of them still runs. Those that ended are forgotten.
    pub(crate) fn lives(&mut self) -> bool {
        self.0.retain(Process::runs);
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

    use super::*;

    /// A shell that starts another one, which starts a program, says so and waits. The
    /// second shell and the program are under the first.
    #[test]
    fn all_that_runs_under_a_program_is_stopped_and_ended_with_it() {
        let mut program = Command::new("sh")
            .args(["-c", "sh -c 'sleep 60 & echo; wait' & wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        let mut out = BufReader::new(program.stdout.take().unwrap());
        out.read_line(&mut said).unwrap();

        let programs = [program.id()];
        let mut kin = Kin::default();
        assert!(kin.find(&programs));
        assert_eq!(kin.0.len(), 2, "{kin:?}");
        assert!(!kin.find(&programs), "nothing more is found");
        let until = Instant::now() + Duration::from_secs(20);
        kin.stop(&programs, until);
        for pid in kin.0.iter().map(|kin| kin.pid).chain(programs) {
            assert!(sys::process(pid).unwrap().stopped, "{pid} of {kin:?}");
        }

        kin.end(&programs, sys::TERM);
        program.wait().unwrap();
        while kin.lives() {
            assert!(Instant::now() < until, "{kin:?}");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}
