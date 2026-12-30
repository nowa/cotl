//! What the tests of the tool share: a command that starts with its signals as the
//! system has them, and a program that a test started, which the test waits for no
//! longer than a while, for its end as for a line that it prints, and which ends
//! with the test.

#![allow(
    dead_code,
    reason = "each file of tests is a crate of its own and uses its part of this"
)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, PipeReader, PipeWriter, Read, Write};
use std::ops::{Deref, DerefMut};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::panic::Location;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, ExitStatus, Output, Stdio};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a test waits for a program that it started, where it says nothing else.
/// It is far more than any of them takes, also on a machine that does much beside
/// the tests: a program that has not ended by then does not end.
pub(crate) const WITHIN: Duration = Duration::from_secs(120);

/// How long a wait for a program sleeps between two looks at it.
const LOOK: Duration = Duration::from_millis(2);

/// The name in the environment that asks for every test. `make code` sets it: a
/// commit is verified by all of its tests, on a machine that can run them all.
const EVERY_TEST: &str = "COTL_EVERY_TEST";

/// A test that this machine cannot run says so through this, with what it lacks,
/// and returns after it. Where every test is asked for, the test fails here: one
/// that gave up is not counted as one that passed.
pub(crate) fn not_run(lacks: &str) {
    assert!(
        std::env::var_os(EVERY_TEST).is_none(),
        "{EVERY_TEST} asks for every test, and this one is not run: {lacks}"
    );
    eprintln!("not run: {lacks}");
}

/// A command of a program, which starts with the signals INT, TERM and HUP as the
/// system has them, whatever they are where the tests run. The tool leaves a signal
/// ignored that it was started with so, and these tests send it signals, or say
/// themselves which signal it starts with as ignored. A shell without job control
/// starts what stands behind `&` with INT ignored, and `nohup` starts a program with
/// HUP ignored.
pub(crate) fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    // SAFETY: what runs between the fork and the start of the program calls
    // `signal` alone, which a program may call there, and touches no memory of the
    // test.
    unsafe {
        command.pre_exec(|| {
            for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
                if libc::signal(signal, libc::SIG_DFL) == libc::SIG_ERR {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    command
}

/// A program that a test started. It is a [`Child`] of the standard library for all
/// that a test does with one. The test waits for its end no longer than a while,
/// and where the test lets go of it before it has ended, as a test that fails does,
/// it is ended and awaited: nothing of it is left behind a test.
#[derive(Debug)]
pub(crate) struct Running(Child);

impl Running {
    /// How it ended and what it wrote into the pipes that the test gave it, once it
    /// has ended and nothing writes into those pipes any more. What it reads is
    /// closed first. The test fails where that takes longer than `within`: with a
    /// program that still runs, or with one that has ended while something that it
    /// started holds a pipe.
    pub(crate) fn ended_within(self, within: Duration) -> Output {
        self.ended_within_or(within, String::new)
    }

    /// As [`Running::ended_within`]. Where the test fails for a program that still
    /// runs, it says what `more` gives behind what the program wrote: what the
    /// test alone knows of the run.
    pub(crate) fn ended_within_or(
        mut self,
        within: Duration,
        more: impl FnOnce() -> String,
    ) -> Output {
        let until = Instant::now() + within;
        drop(self.0.stdin.take());
        let stdout = Written::of(self.0.stdout.take());
        let stderr = Written::of(self.0.stderr.take());
        let Some(status) = self.status_by(until) else {
            panic!(
                "the program has not ended within {within:?}; it wrote {:?} and {:?}{}",
                stdout.so_far(),
                stderr.so_far(),
                more()
            );
        };
        Output {
            status,
            stdout: stdout.whole(until),
            stderr: stderr.whole(until),
        }
    }

    /// As [`Running::ended_within`], within [`WITHIN`].
    pub(crate) fn ended(self) -> Output {
        self.ended_within(WITHIN)
    }

    /// How it ended, once it has. What it wrote is left in its pipes, so this is
    /// for a program that writes less than a pipe holds, or that was ended. The
    /// test fails where the program has not ended within [`WITHIN`].
    pub(crate) fn status(&mut self) -> ExitStatus {
        let until = Instant::now() + WITHIN;
        self.status_by(until)
            .unwrap_or_else(|| panic!("the program has not ended within {WITHIN:?}"))
    }

    /// What it prints from here on, for a test that reads it line by line. The
    /// test started it with a pipe for that.
    pub(crate) fn printed(&mut self) -> Printed {
        let pipe = self.0.stdout.take().expect("a pipe for what it prints");
        Printed(Some(BufReader::new(pipe)))
    }

    /// Its status once it has ended, and nothing where it has not by then.
    fn status_by(&mut self, until: Instant) -> Option<ExitStatus> {
        loop {
            match self.0.try_wait().expect("the program is waited for") {
                Some(status) => return Some(status),
                None if Instant::now() < until => std::thread::sleep(LOOK),
                None => return None,
            }
        }
    }
}

impl Deref for Running {
    type Target = Child;

    fn deref(&self) -> &Child {
        &self.0
    }
}

impl DerefMut for Running {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.0
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // One that was awaited is sent nothing: the standard library knows its end.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// What a program prints, read line by line. A test waits for no line longer than
/// a while, and once the test lets go of this, the test reads what the program
/// prints no more. Something else may for a moment: see [`nothing_reads`].
#[derive(Debug)]
pub(crate) struct Printed<R = ChildStdout>(Option<BufReader<R>>);

impl<R: Read + Send + 'static> Printed<R> {
    /// What comes out of a pipe that the test made itself, of which it keeps the
    /// end that is written into as well.
    pub(crate) fn of(pipe: R) -> Self {
        Self(Some(BufReader::new(pipe)))
    }

    /// The next line with its end, and the empty text once the program prints
    /// nothing more. The test fails where neither comes within `within`.
    pub(crate) fn line_within(&mut self, within: Duration) -> String {
        let mut reader = self
            .0
            .take()
            .expect("the reader, which the line before gave back");
        let (sender, receiver) = mpsc::channel();
        // The read is on a thread of its own, which gives the reader back with the
        // line. Where the test waits no longer, the thread keeps the reader until
        // the program has ended, which it does with the test.
        std::thread::spawn(move || {
            let mut line = String::new();
            let read = reader.read_line(&mut line);
            let _ = sender.send((read.map(|_| line), reader));
        });
        let Ok((line, reader)) = receiver.recv_timeout(within) else {
            panic!("the program has printed no line within {within:?}");
        };
        self.0 = Some(reader);
        line.expect("a line of text")
    }

    /// As [`Printed::line_within`], within [`WITHIN`].
    pub(crate) fn line(&mut self) -> String {
        self.line_within(WITHIN)
    }

    /// What it prints from here to its end.
    pub(crate) fn rest(&mut self) -> String {
        let mut rest = String::new();
        loop {
            let line = self.line();
            if line.is_empty() {
                return rest;
            }
            rest.push_str(&line);
        }
    }
}

/// Whether nothing reads from a pipe any more, which a test asks with the end that
/// is written into. It is looked at for a while: a program that a test starts
/// beside this one has every end of the tests for a moment, until it begins, so
/// something may read still from a pipe that a test has let go of. What a program
/// writes into the pipe in that moment fails at nothing and goes nowhere. So a
/// test whose program is to find that nobody reads makes the pipe itself, and asks
/// this before the program writes.
pub(crate) fn nothing_reads(mut pipe: &PipeWriter) -> bool {
    let began = Instant::now();
    loop {
        match pipe.write(&[0]) {
            Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => return true,
            _ if began.elapsed() > Duration::from_secs(5) => return false,
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// The end of a pipe that is written into and that nothing reads from: what a
/// program writes to, in a test of a reader that has gone.
pub(crate) fn unread() -> PipeWriter {
    let (reads, writes) = std::io::pipe().expect("a pipe");
    drop(reads);
    assert!(
        nothing_reads(&writes),
        "something reads from a pipe that was let go of"
    );
    writes
}

/// What a program writes into a pipe, read beside the test as it comes.
struct Written {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: Option<JoinHandle<()>>,
}

impl Written {
    /// Reads the pipe to its end on a thread of its own. Without a pipe, nothing
    /// was written for the test.
    fn of(pipe: Option<impl Read + Send + 'static>) -> Self {
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let reader = pipe.map(|mut pipe| {
            let bytes = Arc::clone(&bytes);
            std::thread::spawn(move || {
                let mut room = [0u8; 4096];
                loop {
                    match pipe.read(&mut room) {
                        Ok(0) => break,
                        Ok(read) => bytes
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .extend_from_slice(&room[..read]),
                        Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(_) => break,
                    }
                }
            })
        });
        Self { bytes, reader }
    }

    /// What was read until now, as text.
    fn so_far(&self) -> String {
        let bytes = self.bytes.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// All of it, once nothing writes into the pipe any more.
    fn whole(self, until: Instant) -> Vec<u8> {
        if let Some(reader) = self.reader {
            while !reader.is_finished() {
                assert!(
                    Instant::now() < until,
                    "the program has ended, and something still holds a pipe that it \
                     wrote into; what was written: {:?}",
                    String::from_utf8_lossy(
                        &self.bytes.lock().unwrap_or_else(PoisonError::into_inner)
                    )
                );
                std::thread::sleep(LOOK);
            }
            reader.join().expect("the reading ends");
        }
        std::mem::take(&mut *self.bytes.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// What the tests ask of a command, beside what the standard library gives.
pub(crate) trait Starts {
    /// Starts the program, as `spawn` does, as one that ends with the test.
    fn started(&mut self) -> Running;

    /// Starts the program with nothing to read and with pipes for what it writes,
    /// and gives how it ended and what it wrote, as `output` does, within
    /// [`WITHIN`]. Whatever the command was given to read before is put aside:
    /// see [`Starts::ended_reading`].
    fn ended(&mut self) -> Output {
        self.ended_reading(Stdio::null())
    }

    /// As [`Starts::ended`], with something for the program to read.
    fn ended_reading(&mut self, input: impl Into<Stdio>) -> Output;
}

impl Starts for Command {
    fn started(&mut self) -> Running {
        Running(self.spawn().expect("the program starts"))
    }

    fn ended_reading(&mut self, input: impl Into<Stdio>) -> Output {
        self.stdin(input)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .started()
            .ended()
    }
}

/// The seconds that a test gives a `sleep` which something is to end, as the text
/// of the argument. It is far more than a test takes, so the program is there until
/// it is ended, and nothing else on the machine sleeps for it, so the test finds
/// its own programs by their words. `nth`, the last three digits, tells the programs
/// of one file of tests apart. The digits before them tell those from the programs of
/// the same tests where they run a second time beside these, as in another checkout,
/// where a time that the file wrote would be the same in both: they are the number of
/// this process, and behind the dot the nanoseconds of the clock at the first call.
/// The number alone is the same in two runs that each count their processes from one,
/// and a run that counts so is seen by one that does not. The whole stays under
/// 2,147,483,647, the most that the `sleep` of macOS takes.
#[track_caller]
pub(crate) fn own_time(nth: u32) -> String {
    static TAKEN: Mutex<BTreeMap<u32, &Location<'_>>> = Mutex::new(BTreeMap::new());
    let here = Location::caller();
    let mut taken = TAKEN.lock().unwrap_or_else(PoisonError::into_inner);
    let first = *taken.entry(nth).or_insert(here);
    drop(taken);
    assert_eq!(
        here, first,
        "two places take the time {nth}, and one would find the program of the other"
    );
    static OWN: OnceLock<String> = OnceLock::new();
    let own = OWN.get_or_init(|| {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.subsec_nanos());
        format!(
            "{}.{nanos:09}",
            1_000_000_000 + u64::from(std::process::id())
        )
    });
    format!("{own}{nth:03}")
}

/// Waits until the tool does itself what a signal asks for. A signal that comes before that
/// ends it as any program, and on a busy machine that may be a while after its start.
#[cfg(target_os = "linux")]
pub(crate) fn takes_signals(tool: u32) {
    let began = Instant::now();
    loop {
        // One that has ended has nothing to wait for.
        let Ok(told) = std::fs::read_to_string(format!("/proc/{tool}/status")) else {
            return;
        };
        let caught = told
            .lines()
            .find_map(|line| line.strip_prefix("SigCgt:"))
            .and_then(|bits| u64::from_str_radix(bits.trim(), 16).ok())
            .expect("the system tells of the signals that a process takes");
        if caught & 1 << (libc::SIGTERM - 1) != 0 {
            return;
        }
        assert!(began.elapsed() < WITHIN, "the tool takes no signal");
        std::thread::sleep(LOOK);
    }
}

/// Waits a second, in which the tool has come to do itself what a signal asks for: this
/// system tells no other process of it.
#[cfg(not(target_os = "linux"))]
pub(crate) fn takes_signals(_: u32) {
    std::thread::sleep(Duration::from_secs(1));
}

/// Does something while a program that this test started stands still. All of it has happened
/// when the program looks again, however long the machine took for it.
pub(crate) fn while_it_stands(program: u32, does: impl FnOnce()) {
    let program = libc::pid_t::try_from(program).expect("the number of a process");
    let mut status = 0;
    // SAFETY: nobody has waited for the end of the program, so the number is its own.
    unsafe { libc::kill(program, libc::SIGSTOP) };
    loop {
        // SAFETY: the number is the program's own, as above, and `status` is there for the call.
        let told = unsafe { libc::waitpid(program, &raw mut status, libc::WUNTRACED) };
        if told == program {
            break;
        }
        let error = std::io::Error::last_os_error();
        assert_eq!(error.kind(), std::io::ErrorKind::Interrupted, "{error}");
    }
    assert!(libc::WIFSTOPPED(status), "it has ended: {status}");
    does();
    // SAFETY: the program stands still, so its number is its own.
    unsafe { libc::kill(program, libc::SIGCONT) };
}

/// The folder for temporary files, by the name that the system gives it once every link
/// is followed, as the tool names what it was given: on macOS it lies behind a link.
pub(crate) fn temp_dir() -> PathBuf {
    let folder = std::env::temp_dir();
    folder.canonicalize().unwrap_or(folder)
}

/// An output that takes nothing: the end of a pipe that is written into, which is full
/// and does not wait. The other end is held by what is given back beside it.
pub(crate) fn takes_nothing() -> (PipeReader, PipeWriter) {
    let (reads, mut writes) = std::io::pipe().expect("a pipe");
    let file = writes.as_raw_fd();
    // SAFETY: the file is open for as long as `writes` is there, and `fcntl` takes and
    // gives numbers here.
    let set = unsafe {
        let flags = libc::fcntl(file, libc::F_GETFL);
        libc::fcntl(file, libc::F_SETFL, flags | libc::O_NONBLOCK)
    };
    assert_ne!(set, -1, "{}", std::io::Error::last_os_error());
    // A pipe that has no room for many bytes may have some for one.
    for bytes in [&[b'x'; 4096][..], b"x"] {
        while writes.write(bytes).is_ok() {}
    }
    (reads, writes)
}

/// The programs that run with these words in their command line, each with its
/// number, a line each: the empty text where none does. The words are a pattern of
/// `pgrep`, which looks at every program of the machine, so a test looks for words
/// that its own programs alone have, as a time of [`own_time`].
pub(crate) fn running(words: &str) -> String {
    found(&["-af", words])
}

/// As [`running`], for the programs whose whole command line the words are.
pub(crate) fn running_as(words: &str) -> String {
    found(&["-axf", words])
}

/// What `pgrep` prints where it is asked so.
fn found(asked: &[&str]) -> String {
    let found = Command::new("pgrep").args(asked).ended();
    // 0 says that a program was found and 1 that none was. Any other status is of
    // a search that did not look, which is no answer to the test.
    assert!(
        matches!(found.status.code(), Some(0 | 1)),
        "pgrep {asked:?}: {}",
        String::from_utf8_lossy(&found.stderr)
    );
    String::from_utf8_lossy(&found.stdout).into_owned()
}
