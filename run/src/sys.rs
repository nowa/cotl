//! What the host asks of the system and the standard library does not give: signals
//! that wake a wait, a wait for several things at once, and a signal sent to a process
//! or to its group.
//!
//! This is the one module of the crate with `unsafe`. Each block says why it is sound.
//!
//! A signal is taken by a handler that does one thing: it writes the signal's number
//! into a pipe. The loop of the host waits on the other end of that pipe together with
//! whatever else it waits for, so a signal and the end of a program wake it as a line
//! of output does, and nothing is done inside a handler.
//!
//! A host that does uses apart from the run has several loops, each in a thread of
//! its own, and each is a host for the use that it does: it waits for its own
//! programs, and ends its own run at a signal. So each such thread has a seat: a pipe,
//! a count and a word of its own, and the handler writes into the pipe of every seat.
//! The loop of the host has the first seat. A thread that ends gives its seat back,
//! with its pipe, and the next thread takes it.
//!
//! What one thread writes into a seat for another to find, it writes before it wakes
//! the other through the pipe, and in an order that the other reads it in: no thread
//! is woken and finds nothing, on a machine that lets a write be seen late as well.

#![expect(
    unsafe_code,
    reason = "the calls of the system are made in this module and in no other of the crate"
)]

#[cfg(all(target_os = "macos", feature = "tls"))]
pub(crate) mod keychain;
pub(crate) mod notices;

use std::cell::Cell;
use std::ffi::CString;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
#[cfg(any(target_os = "linux", target_os = "android"))]
use std::os::fd::OwnedFd;
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
use std::os::fd::RawFd;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;
#[cfg(target_os = "macos")]
use std::time::Instant;

/// The most threads that take signals: the loop of the host, and 64 that do uses
/// apart, which is the most uses that the place `run` lets go on at a time.
pub(crate) const SEATS: usize = 65;

/// What a thread that takes signals has of them.
struct Seat {
    /// The number of the end of the pipe that the handler writes into, or -1 before
    /// there is a pipe. The handler reads this number and nothing else of the pipe:
    /// the pipe itself is in [`PIPE_OF`].
    wake: AtomicI32,
    /// How many signals that end a run have come and were not taken by the loop of
    /// the thread yet.
    not_taken: AtomicI32,
    /// The word that a run looks at while it computes: set by a signal that ends a
    /// run, and put back by whichever takes it first, the run or the loop of its
    /// thread.
    stop: AtomicBool,
    /// The signal by which the host told the thread that the run is being ended, or
    /// 0: one that the system sent to no one, as when what read the output has gone.
    /// Below 0 it is a signal that the system sent to the programs of the thread itself.
    told: AtomicI32,
    /// Whether the host says when the thread ends what it does: no signal that ends a run
    /// comes to it then.
    led: AtomicBool,
    /// A signal that the thread is to take as one that came, or 0: the host of a
    /// process says so when it waits no longer, and so does its end.
    pressed: AtomicI32,
}

static SEAT_OF: [Seat; SEATS] = [const {
    Seat {
        wake: AtomicI32::new(-1),
        not_taken: AtomicI32::new(0),
        stop: AtomicBool::new(false),
        told: AtomicI32::new(0),
        led: AtomicBool::new(false),
        pressed: AtomicI32::new(0),
    }
}; SEATS];

/// The pipe of a seat: the end that the thread of the seat reads, and the end that
/// the handler and the other threads write into. Neither end blocks, and no program
/// that is started gets one.
#[derive(Debug)]
struct Pipe {
    read: io::PipeReader,
    wake: io::PipeWriter,
}

impl Pipe {
    fn new() -> io::Result<Self> {
        let (read, wake) = io::pipe()?;
        no_wait(read.as_fd())?;
        no_wait(wake.as_fd())?;
        Ok(Self { read, wake })
    }
}

/// The pipe of each seat that has one. A pipe is made once and is never closed, so
/// that the number which the handler writes by names that pipe for as long as the
/// process lives.
static PIPE_OF: [OnceLock<Pipe>; SEATS] = [const { OnceLock::new() }; SEATS];

/// Gives a seat its pipe, and the handler the number to write by. What is given
/// back is the pipe of the seat.
fn seated(seat: usize, pipe: Pipe) -> &'static Pipe {
    let pipe = PIPE_OF[seat].get_or_init(|| pipe);
    SEAT_OF[seat]
        .wake
        .store(pipe.wake.as_raw_fd(), Ordering::Release);
    pipe
}

/// How many seats have a pipe. They get one in their order, and keep it: the handler
/// writes into each of them, also into one that no thread sits on.
static SEATED: AtomicUsize = AtomicUsize::new(0);

/// The seats that a thread gave back when it ended, each with its pipe. One of them
/// is taken before a further seat is.
static FREE: Mutex<Vec<(usize, &'static Pipe)>> = Mutex::new(Vec::new());

/// Whether the signals of this process are with a host. One has them at a time: a
/// process has one set of handlers, and one pipe of the first seat.
static WITH_A_HOST: AtomicBool = AtomicBool::new(false);

/// The number of the process that took the signals. The handler works for that
/// process alone: one that is forked from it has the handler, and the pipes of the
/// seats, until the system starts its program there.
static HOST: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// The seat of this thread: the first, unless the thread took another.
    static SEAT: Cell<usize> = const { Cell::new(0) };
}

/// The seat of this thread.
fn seat() -> &'static Seat {
    &SEAT_OF[SEAT.with(Cell::get)]
}

/// When the signal came that set the word of the first seat, in milliseconds of a
/// clock that only goes on.
static SINCE: AtomicU64 = AtomicU64::new(0);

/// How long a signal may lie untaken before one more ends the host where it stands.
const STUCK: u64 = 2000;

/// The signals that the host takes: the end of a program that it started, and the
/// three that end a run.
pub(crate) const TAKEN: [i32; 4] = [libc::SIGCHLD, libc::SIGINT, libc::SIGTERM, libc::SIGHUP];
/// The signals that end a run.
pub(crate) const ENDS: [i32; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// A signal that was taken, with who sent it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Taken {
    pub(crate) signal: i32,
    /// Whether a process sent it to this one alone, as `kill` does. A signal of the
    /// terminal comes from the system, and goes to every process of the group at once.
    /// What the host told a thread counts as sent by a process: the system sent it to
    /// no program.
    pub(crate) by_a_process: bool,
    /// Whether it ends a run: one of [`ENDS`], or what the host told a thread.
    pub(crate) ends: bool,
    /// Whether the host told it to this thread, and no signal of the system came:
    /// it says that the run is being ended, which a thread that knows it hears
    /// nothing new in.
    pub(crate) told: bool,
}

/// The handler of every signal that the host takes: two bytes into the pipe of each
/// seat, the signal's number and whether a process sent it. A seat whose thread is led by the
/// host gets none of [`ENDS`].
///
/// A program that is started is for a moment a copy of the host, with this handler
/// and the pipes: from when the host is forked until the system starts the program
/// there. A signal of the terminal goes to the copy and to the host at once, and
/// what the copy wrote would be read by the host as a second signal, which ends the
/// deferred steps of a run as well. So the handler writes nothing in any process but
/// the one that took the signals. There it does with one of [`ENDS`] what the program
/// would do that is to start: it ends the copy. The terminal sends it once, and the
/// host sends no signal of the terminal on, so a copy that passed over it would start
/// a program that nothing has told to end.
extern "C" fn taken(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // SAFETY: `getpid` is one of the functions that a handler may call. It takes
    // nothing and touches no memory.
    let here = unsafe { libc::getpid() };
    if u32::try_from(here) != Ok(HOST.load(Ordering::Acquire)) {
        if ENDS.contains(&signal) {
            // SAFETY: `signal` and `raise` are of the functions that a handler may
            // call, and touch no memory. The signal that is raised waits until the
            // handler returns, and does then what it does without a handler.
            unsafe {
                libc::signal(signal, libc::SIG_DFL);
                libc::raise(signal);
            }
        }
        return;
    }
    let seated = SEATED.load(Ordering::Acquire).min(SEATS);
    if seated == 0 {
        return;
    }
    if ENDS.contains(&signal) {
        let now = now();
        // The word is taken within a moment: by the run where it computes, and by
        // the loop of the host wherever it waits or is asked. Where it still lies
        // after a good while, the host is inside a call of the system that does not
        // return, as the read of a file that nothing writes. One more signal then
        // ends the host here, as one that is killed ends: nothing of the run is
        // tidied. This is asked of the first seat alone: a thread that does a use
        // apart and is held so is ended with the host, whose loop ends at one more
        // signal in any case.
        if SEAT_OF[0].stop.load(Ordering::Acquire) {
            if now.saturating_sub(SINCE.load(Ordering::Acquire)) >= STUCK {
                // SAFETY: `_exit` is one of the functions that a handler may call,
                // and does not return.
                unsafe { libc::_exit(128 + signal) }
            }
        } else {
            SINCE.store(now, Ordering::Release);
        }
        for seat in SEAT_OF[..seated].iter().filter(|seat| !is_led(seat)) {
            seat.not_taken.fetch_add(1, Ordering::AcqRel);
            seat.stop.store(true, Ordering::Release);
        }
    }
    let sender = if info.is_null() {
        0
    } else {
        // SAFETY: the system hands the handler a pointer to the facts of the signal
        // that it is called for, which are there for as long as the handler runs.
        // They are read, and nothing is written.
        unsafe { sender_of(&*info) }
    };
    let bytes = [signal as u8, u8::from(sender != 0)];
    // SAFETY: `write` is one of the functions that a handler may call. No pipe of a
    // seat blocks, so a full pipe loses the bytes and the handler goes on: the loop
    // of that seat is awake then anyway. No pipe of a seat is ever closed, so the
    // number names that pipe. `errno` is put back, since the code that was
    // interrupted may be about to read it.
    unsafe {
        let errno = *errno_place();
        for seat in &SEAT_OF[..seated] {
            if ENDS.contains(&signal) && is_led(seat) {
                continue;
            }
            let fd = seat.wake.load(Ordering::Acquire);
            if fd >= 0 {
                libc::write(fd, bytes.as_ptr().cast(), bytes.len());
            }
        }
        *errno_place() = errno;
    }
}

/// The process that sent a signal, or 0 where the system did.
///
/// # Safety
///
/// The facts are those of a signal that a process or the system sent, so that the
/// field of the sender is the one that was filled.
#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn sender_of(info: &libc::siginfo_t) -> libc::pid_t {
    // A signal of the terminal has the code of the kernel, and no sender.
    if info.si_code > 0 {
        return 0;
    }
    // SAFETY: for a signal with a code of a process, the union holds the sender.
    unsafe { info.si_pid() }
}

/// The process that sent a signal, or 0 where the system did.
///
/// # Safety
///
/// The facts are those of a signal, as the system handed them to a handler.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
unsafe fn sender_of(info: &libc::siginfo_t) -> libc::pid_t {
    // The system tells of the end of a program, and the facts name that program.
    if info.si_signo == libc::SIGCHLD {
        return 0;
    }
    info.si_pid
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn errno_place() -> *mut libc::c_int {
    // SAFETY: the function gives the place of `errno` of this thread, which is there
    // for as long as the thread is.
    unsafe { libc::__errno_location() }
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn errno_place() -> *mut libc::c_int {
    // SAFETY: the function gives the place of `errno` of this thread, which is there
    // for as long as the thread is.
    unsafe { libc::__error() }
}

/// Whether a signal that ends a run has come and was not taken by this thread yet.
/// It costs the read of one number, so the host asks before each thing that it does
/// without a wait.
pub(crate) fn pending() -> bool {
    seat().not_taken.load(Ordering::Acquire) > 0
}

/// The word that a signal which ends a run sets, for a run of this thread to look at
/// while it computes.
pub(crate) fn stop_word() -> &'static AtomicBool {
    &seat().stop
}

/// Sets the word again: the host took a signal where it cannot end the run itself,
/// and the run is to find the word.
pub(crate) fn stop_again() {
    seat().stop.store(true, Ordering::Release);
}

/// Wakes the thread of a seat, which finds no signal: it looks at what it was handed.
pub(crate) fn nudge(seat: usize) {
    if let Some(pipe) = PIPE_OF[seat].get() {
        // The pipe does not block. A full pipe loses the two bytes: its thread has
        // that much to read, and looks at what it was handed once it has.
        let _ = (&pipe.wake).write(&[0u8; 2]);
    }
}

/// Whether the host says when the thread of a seat ends what it does.
fn is_led(seat: &Seat) -> bool {
    seat.led.load(Ordering::Acquire)
}

/// Tells the thread of a seat that the run is being ended, as a signal that came to
/// it would: its word is set, and its loop takes the signal with those that came.
/// `goes_on` says that the programs of the thread are to be sent the signal: not where the
/// system sent it to them already.
pub(crate) fn tell(seat: usize, signal: i32, goes_on: bool) {
    let told = &SEAT_OF[seat];
    let said = if goes_on { signal } else { -signal };
    told.told.store(said, Ordering::Release);
    told.not_taken.fetch_add(1, Ordering::AcqRel);
    told.stop.store(true, Ordering::Release);
    nudge(seat);
}

/// Makes the thread of a seat take a signal as one that came to it: where it ends
/// its run already, this is one more, which ends the deferred steps as well.
pub(crate) fn press(seat: usize, signal: i32) {
    let pressed = &SEAT_OF[seat];
    pressed.pressed.store(signal, Ordering::Release);
    pressed.not_taken.fetch_add(1, Ordering::AcqRel);
    pressed.stop.store(true, Ordering::Release);
    nudge(seat);
}

/// Whether the word is set: a signal that ends a run has come, and neither the run
/// nor the loop of the host has taken it. A run that found the word while it computed
/// has put it back, so the word is not set while that run does its deferred steps,
/// though the loop has not taken the signal yet: only one more signal sets it again.
pub(crate) fn stop_is_set() -> bool {
    seat().stop.load(Ordering::Acquire)
}

/// Milliseconds of a clock that only goes on.
fn now() -> u64 {
    let time = read_clock(libc::CLOCK_MONOTONIC);
    (time.tv_sec as u64)
        .saturating_mul(1000)
        .saturating_add(time.tv_nsec as u64 / 1_000_000)
}

/// The clock of the system that only goes on, and that counts the time which the machine
/// slept as well.
#[cfg(target_os = "linux")]
const PASSED: libc::clockid_t = libc::CLOCK_BOOTTIME;
#[cfg(not(target_os = "linux"))]
const PASSED: libc::clockid_t = libc::CLOCK_MONOTONIC;

/// The microseconds that have passed since some moment, with those that the machine
/// slept.
// What the two parts are is another number on a system of 32 bits.
#[allow(clippy::unnecessary_cast)]
pub(crate) fn passed() -> i64 {
    let time = read_clock(PASSED);
    (time.tv_sec as i64)
        .saturating_mul(1_000_000)
        .saturating_add(time.tv_nsec as i64 / 1000)
}

fn read_clock(clock: libc::clockid_t) -> libc::timespec {
    // SAFETY: zeroes are a time, and `clock_gettime` fills the room that it is
    // given. It is one of the functions that a handler may call.
    unsafe {
        let mut time: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(clock, &mut time);
        time
    }
}

/// The signals of a thread of the host, as something to wait on. A thread has one
/// of these, and whatever of it waits for signals shares it: the hosts of the runs
/// that a host of rules has going on.
#[derive(Debug)]
pub(crate) struct Signals {
    /// The pipe of the seat, of which these signals read their end. It is open for
    /// as long as the process lives: the handler writes into it.
    pipe: &'static Pipe,
    /// The seat.
    seat: usize,
    /// A byte that came without the one after it, until that comes.
    half: Cell<Option<u8>>,
    /// The signals of the process, where these are those of the host that took
    /// them: they are given back when these are let go. None for the signals of a
    /// thread, and for those of a host that takes no signal. Nothing reads it: it
    /// is kept for what its end does.
    _held: Option<Held>,
}

/// What a signal did before a host took it.
struct Before {
    signal: i32,
    action: libc::sigaction,
}

impl fmt::Debug for Before {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The action is the system's, and says nothing of itself.
        f.debug_struct("Before")
            .field("signal", &self.signal)
            .finish_non_exhaustive()
    }
}

/// The signals of the process, for as long as a host has them: from when it took
/// them until this is let go. Then each signal does again what it did before, and
/// another host may take them.
#[derive(Debug)]
struct Held(Vec<Before>);

impl Held {
    /// Takes the signals of [`TAKEN`], unless a host of the process has them.
    fn take() -> io::Result<Self> {
        if WITH_A_HOST.swap(true, Ordering::AcqRel) {
            return Err(io::Error::new(
                io::ErrorKind::ResourceBusy,
                "another host of this process has them",
            ));
        }
        // The handler asks which process it is in, so the number is there before
        // a handler is.
        HOST.store(std::process::id(), Ordering::Release);
        let mut held = Self(Vec::with_capacity(TAKEN.len()));
        for signal in TAKEN {
            // Where one cannot be taken, those that were are given back as what
            // holds them goes.
            held.0.extend(handled(signal)?);
        }
        Ok(held)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        for before in &self.0 {
            // SAFETY: the action is the one that the system gave for this signal
            // when it was taken, and is read. The call fails for no signal that
            // was set a while ago, and nothing could be done where it did.
            unsafe {
                libc::sigaction(before.signal, &before.action, std::ptr::null_mut());
            }
        }
        WITH_A_HOST.store(false, Ordering::Release);
    }
}

/// Sets the handler of the host for a signal, and gives what the signal did before.
/// None for a signal that ends a run and is ignored: it is left as it is.
fn handled(signal: i32) -> io::Result<Option<Before>> {
    // SAFETY: an action of zeroes is one that `sigaction` may fill.
    let mut before: libc::sigaction = unsafe { std::mem::zeroed() };
    // SAFETY: with no new action the call fills the old one, and sets nothing.
    if unsafe { libc::sigaction(signal, std::ptr::null(), &mut before) } != 0 {
        return Err(io::Error::last_os_error());
    }
    if ENDS.contains(&signal) && before.sa_sigaction == libc::SIG_IGN {
        return Ok(None);
    }
    // SAFETY: the action is zeroed and then filled as `sigaction` reads it: a
    // handler that takes the facts of the signal, an empty mask, and calls of the
    // system that go on after the handler where they can. The handler calls
    // nothing but `write`.
    let set = unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = taken as *const () as usize;
        action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(signal, &action, std::ptr::null_mut())
    };
    if set != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Some(Before {
        signal,
        action: before,
    }))
}

/// The pipe of the first seat, which the first host of the process makes. Of two
/// threads that each make one, the seat takes one pipe and both threads are given
/// it: neither waits at a pipe that no handler writes into.
fn first_seat() -> io::Result<&'static Pipe> {
    let pipe = match PIPE_OF[0].get() {
        Some(pipe) => pipe,
        None => seated(0, Pipe::new()?),
    };
    SEATED.fetch_max(1, Ordering::AcqRel);
    Ok(pipe)
}

impl Signals {
    /// The signals for a thread that does uses apart from the run: a seat of its
    /// own, which is given back when these signals are let go. The signals were
    /// taken by the loop of the host before. The loop takes the seat, and the thread
    /// sits down on it with [`Signals::sit`]. With `led` no signal that ends a run comes to
    /// it, and the loop says when the thread ends what it does ([`tell`]).
    pub(crate) fn seat_for_a_thread(led: bool) -> io::Result<Self> {
        let free = FREE.lock().unwrap_or_else(PoisonError::into_inner).pop();
        if let Some((seat, pipe)) = free {
            let signals = Self {
                pipe,
                seat,
                half: Cell::new(None),
                _held: None,
            };
            SEAT_OF[seat].led.store(led, Ordering::Release);
            // What came for the thread that sat here before is not for the next.
            let _ = signals.came();
            return Ok(signals);
        }
        let pipe = Pipe::new()?;
        let seat = SEATED.fetch_add(1, Ordering::AcqRel);
        if seat == 0 || seat >= SEATS {
            SEATED.fetch_sub(1, Ordering::AcqRel);
            // The pipe was given to no one, and is closed as it goes.
            return Err(io::Error::other("no seat is free for a thread"));
        }
        SEAT_OF[seat].led.store(led, Ordering::Release);
        Ok(Self {
            pipe: seated(seat, pipe),
            seat,
            half: Cell::new(None),
            _held: None,
        })
    }

    /// Makes the seat of these signals that of the thread which calls: the word that
    /// its runs look at, and what it asks of the signals, are those of the seat.
    pub(crate) fn sit(&self) {
        SEAT.with(|mine| mine.set(self.seat));
    }

    /// The seat of these signals, by which the host wakes their thread.
    pub(crate) fn seat(&self) -> usize {
        self.seat
    }

    /// The seat of a host that takes no signal: one that is driven inside a process
    /// whose signals are another's, as a test and the fuzzer are. Nothing comes for
    /// it but what another host of the process takes.
    pub(crate) fn quiet() -> io::Result<Self> {
        Ok(Self {
            pipe: first_seat()?,
            seat: 0,
            half: Cell::new(None),
            _held: None,
        })
    }

    /// Takes the signals of [`TAKEN`] from now on, before the host starts anything,
    /// and gives them back when what is given here is let go: each signal does again
    /// what it did before. A process has one set of handlers, so one host has the
    /// signals at a time, and one that asks while another has them is refused.
    ///
    /// A signal that ends a run and is ignored at that moment stays ignored.
    /// Whoever started the host said so, as `nohup` does, and a shell for what it
    /// starts behind `&`: the host does not end at the signal, and the programs that
    /// it starts have it ignored as well, which a signal with a handler would not
    /// give them.
    pub(crate) fn take() -> io::Result<Self> {
        // The pipe is there before a handler is, which writes into it. A host that
        // runs a second script in one process has the pipe of the first.
        let pipe = first_seat()?;
        let signals = Self {
            pipe,
            seat: 0,
            half: Cell::new(None),
            _held: Some(Held::take()?),
        };
        // What came for a run before this one is not for this one.
        let _ = signals.came();
        Ok(signals)
    }

    /// The file to wait on: it can be read once a signal has come.
    pub(crate) fn fd(&self) -> BorrowedFd<'_> {
        self.pipe.read.as_fd()
    }

    /// The signals that have come since they were last asked for. With them the
    /// word and the count are put back.
    pub(crate) fn came(&self) -> Vec<Taken> {
        self.came_with_word().0
    }

    /// The signals that have come, and whether the word was set when they were
    /// taken. Where it was not, a run had found the word and put it back: what ends
    /// a run among these signals has ended that run already.
    pub(crate) fn came_with_word(&self) -> (Vec<Taken>, bool) {
        let seat = &SEAT_OF[self.seat];
        let mut came = Vec::new();
        let mut word = false;
        let mut bytes = [0u8; 64];
        loop {
            // The word and the count are put back before the pipe is read, and the
            // pipe is read until nothing came after they were: so they stand for
            // the signals that are still in the pipe, and for no other.
            seat.not_taken.store(0, Ordering::Release);
            word |= seat.stop.swap(false, Ordering::AcqRel);
            // What the host told the thread is taken with what came.
            let told = seat.told.swap(0, Ordering::AcqRel);
            if told != 0 {
                came.push(Taken {
                    signal: told.abs(),
                    by_a_process: told > 0,
                    ends: true,
                    told: true,
                });
            }
            let pressed = seat.pressed.swap(0, Ordering::AcqRel);
            if pressed != 0 {
                came.push(Taken {
                    signal: pressed,
                    by_a_process: true,
                    ends: true,
                    told: false,
                });
            }
            // The pipe does not block: with nothing in it, the read fails at once.
            let mut pipe = &self.pipe.read;
            let read = match pipe.read(&mut bytes) {
                Ok(read) if read > 0 => read,
                Ok(_) | Err(_) => return (came, word),
            };
            for &byte in &bytes[..read] {
                match self.half.take() {
                    None => self.half.set(Some(byte)),
                    Some(signal) => {
                        let signal = i32::from(signal);
                        came.push(Taken {
                            signal,
                            by_a_process: byte != 0,
                            ends: ENDS.contains(&signal),
                            told: false,
                        });
                    }
                }
            }
        }
    }
}

impl Drop for Signals {
    /// The seat of a thread is given back, with its pipe, for the next thread. The
    /// first seat is that of the loop of a host for as long as the process lives,
    /// and the signals that a host took are given back as what holds them goes.
    fn drop(&mut self) {
        if self.seat != 0 {
            FREE.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((self.seat, self.pipe));
        }
    }
}

/// The seconds that the clocks of the system's zone are ahead of UTC at a moment,
/// which is given in seconds from the start of 1970 in UTC. Nothing where the system
/// cannot say.
#[cfg_attr(
    target_env = "musl",
    expect(deprecated, reason = "the crate `libc` is to have another width of it")
)]
pub(crate) fn ahead_at(moment: i64) -> i32 {
    // What the system counts a time in is narrower on some systems.
    let Some(moment) = libc::time_t::try_from(moment).ok() else {
        return 0;
    };
    // SAFETY: a `tm` of zeroes is one that the call fills: it holds numbers and a
    // pointer that the call sets.
    let mut shown: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `localtime_r` reads the one number and fills the `tm` that it is given.
    if unsafe { libc::localtime_r(&moment, &mut shown) }.is_null() {
        return 0;
    }
    i32::try_from(shown.tm_gmtoff).unwrap_or(0)
}

/// Waits until one of the files can be read or has been closed at its other end, or
/// until the time has passed, and says for each file whether it is so. Without a time
/// it waits for as long as it takes. A signal that the host takes ends the wait through
/// its pipe, which is one of the files.
pub(crate) fn wait(files: &[BorrowedFd<'_>], millis: Option<u64>) -> Vec<bool> {
    wait_for(files, &[], millis)
}

/// How long the wait of a fact goes on before it looks at the word again, once something lies in
/// the pipe of its seat that is not for it.
const LOOKS_AGAIN: u64 = 50;

/// Waits in the midst of a fact, which has no turn of the loop to wait in, until a file can be
/// read or has been closed at its other end. Gives whether it can: a signal that ends the run
/// ends the wait, by the word of this thread, as it ends a run that computes.
///
/// What comes meanwhile is the loop's to take, and stays in the pipe. That may be the end of a
/// program, or the signal by which a run ended whose deferred steps read this. The pipe can be
/// read from then on, and wakes nothing: the word is looked at every [`LOOKS_AGAIN`]
/// milliseconds.
pub(crate) fn readable(file: BorrowedFd<'_>) -> bool {
    let mut pipe = PIPE_OF[SEAT.with(Cell::get)].get();
    loop {
        if stop_is_set() {
            return false;
        }
        let ready = match pipe {
            Some(pipe) => wait(&[file, pipe.read.as_fd()], None),
            None => wait(&[file], Some(LOOKS_AGAIN)),
        };
        if ready[0] {
            return true;
        }
        pipe = None;
    }
}

/// Makes a file one whose reads and writes do not wait: a write gives what could be
/// written at once, and an error where nothing could.
pub(crate) fn no_wait(file: BorrowedFd<'_>) -> io::Result<()> {
    // SAFETY: `fcntl` on a file that is open for as long as its borrow lives, which
    // asks for the flags and takes no pointer.
    let flags = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
    if flags == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: as above, with the flags that the file has and one more.
    let set = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) };
    match set {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// A socket that begins to connect to an address, and whose reads and writes do not wait. It
/// can be written once it is connected, or is not to be: [`TcpStream::take_error`] says which.
///
/// The standard library connects only in a call that waits.
pub(crate) fn connects(to: &SocketAddr) -> io::Result<TcpStream> {
    let family = match to {
        SocketAddr::V4(_) => libc::AF_INET,
        SocketAddr::V6(_) => libc::AF_INET6,
    };
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "freebsd"))]
    let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
    #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "freebsd")))]
    let kind = libc::SOCK_STREAM;
    // SAFETY: `socket` takes no pointer.
    let file = unsafe { libc::socket(family, kind, 0) };
    if file == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the system has just opened this file, and nothing else has it.
    let socket = unsafe { TcpStream::from_raw_fd(file) };
    #[cfg(not(any(target_os = "linux", target_os = "android", target_os = "freebsd")))]
    // SAFETY: `fcntl` on a file that is open, which takes no pointer with this command.
    if unsafe { libc::fcntl(file, libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // The standard library asks for the same of a socket that it makes: a write to one that
    // the other side has closed fails, and sends no signal. Linux is told so at each write.
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    {
        let on: libc::c_int = 1;
        // SAFETY: the pointer is to an `int` that outlives the call, and its size is given.
        let set = unsafe {
            libc::setsockopt(
                file,
                libc::SOL_SOCKET,
                libc::SO_NOSIGPIPE,
                (&raw const on).cast(),
                size_of_val(&on) as libc::socklen_t,
            )
        };
        if set == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    socket.set_nonblocking(true)?;
    // SAFETY: zeroes are an address of no family.
    let mut room: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
    let length = match to {
        SocketAddr::V4(to) => {
            // SAFETY: the room is large enough for an address of each family, and lies as
            // each of them has to.
            let four = unsafe { &mut *(&raw mut room).cast::<libc::sockaddr_in>() };
            four.sin_family = libc::AF_INET as libc::sa_family_t;
            four.sin_port = to.port().to_be();
            four.sin_addr.s_addr = u32::from_ne_bytes(to.ip().octets());
            size_of::<libc::sockaddr_in>()
        }
        SocketAddr::V6(to) => {
            // SAFETY: as above.
            let six = unsafe { &mut *(&raw mut room).cast::<libc::sockaddr_in6>() };
            six.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            six.sin6_port = to.port().to_be();
            six.sin6_flowinfo = to.flowinfo();
            six.sin6_addr.s6_addr = to.ip().octets();
            six.sin6_scope_id = to.scope_id();
            size_of::<libc::sockaddr_in6>()
        }
    };
    // SAFETY: the pointer is to an address of this length, which outlives the call.
    let begun = unsafe { libc::connect(file, (&raw const room).cast(), length as libc::socklen_t) };
    if begun == 0 {
        return Ok(socket);
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        // It goes on, also where a signal came in between.
        Some(libc::EINPROGRESS | libc::EINTR) => Ok(socket),
        _ => Err(error),
    }
}

/// The longest that a wait which the system refused sleeps before it looks again.
const REFUSED: Duration = Duration::from_millis(10);

/// Asks the system once which of the files are ready, for so long at most: no
/// time for a time of nothing, and as long as it takes for one below nothing.
fn polled(asked: &mut [libc::pollfd], timeout: i32) -> io::Result<()> {
    #[cfg(test)]
    if asked.len() > 1 && REFUSES.get() {
        return Err(io::Error::from_raw_os_error(libc::EINVAL));
    }
    #[cfg(target_os = "macos")]
    if asked.iter().any(is_named_pipe) {
        return polled_to_the_end(asked, timeout);
    }
    poll(asked, timeout)
}

/// How often a wait on macOS looks whether a pipe with a name was closed.
#[cfg(target_os = "macos")]
const LOOKS_FOR_THE_END: Duration = Duration::from_millis(50);

/// As [`polled`], where one of the files is a pipe with a name. `poll` of macOS, and `kqueue` as
/// well, say that something lies in such a pipe and never that the last who wrote into it has
/// closed it, so a reader of it would wait for its end without one. `select` says it, but once
/// only, and so to one of those that read the pipe. A read that does not wait is given the end as
/// often as it asks: a pipe that is read so counts as ready after each piece of the wait, and its
/// reader finds the end there, or nothing and waits on.
#[cfg(target_os = "macos")]
fn polled_to_the_end(asked: &mut [libc::pollfd], timeout: i32) -> io::Result<()> {
    let until = u64::try_from(timeout)
        .ok()
        .map(|millis| Instant::now() + Duration::from_millis(millis));
    let ends = |asked: &[libc::pollfd]| -> Vec<usize> {
        let of = asked.iter().enumerate();
        of.filter(|(_, file)| is_named_pipe(file) && can_be_read(file.fd))
            .map(|(at, _)| at)
            .collect()
    };
    loop {
        let ended = ends(asked);
        if !ended.is_empty() {
            poll(asked, 0)?;
            for at in ended {
                asked[at].revents |= libc::POLLIN;
            }
            return Ok(());
        }
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        let piece = left.map_or(LOOKS_FOR_THE_END, |left| left.min(LOOKS_FOR_THE_END));
        // A part of a millisecond is waited for as a whole one, and no time is none.
        poll(asked, piece.as_micros().div_ceil(1000) as i32)?;
        if asked.iter().any(|file| file.revents != 0) {
            return Ok(());
        }
        let mut is_over = left.is_some_and(|left| left <= piece);
        for file in asked.iter_mut() {
            if is_named_pipe(file) && !reads_wait(file.fd) {
                file.revents |= libc::POLLIN;
                is_over = true;
            }
        }
        if is_over {
            return Ok(());
        }
    }
}

/// Whether a file that is waited for until it can be read is a pipe with a name. One without a
/// name lies on no device.
#[cfg(target_os = "macos")]
fn is_named_pipe(asked: &libc::pollfd) -> bool {
    if asked.events & libc::POLLIN == 0 {
        return false;
    }
    // SAFETY: zero is a value of each field, and `fstat` writes into the one that it is given.
    let mut about: libc::stat = unsafe { std::mem::zeroed() };
    // SAFETY: as above, for a file that is open for as long as its borrow lives.
    let is_known = unsafe { libc::fstat(asked.fd, &raw mut about) } == 0;
    is_known && about.st_mode & libc::S_IFMT == libc::S_IFIFO && about.st_dev != 0
}

/// Whether a read of a file waits where nothing lies there.
#[cfg(target_os = "macos")]
fn reads_wait(file: RawFd) -> bool {
    // SAFETY: `fcntl` is asked for the flags of a file, and takes no pointer.
    unsafe { libc::fcntl(file, libc::F_GETFL) & libc::O_NONBLOCK == 0 }
}

/// Whether a read of a file would not wait, as `select` has it.
#[cfg(target_os = "macos")]
fn can_be_read(file: RawFd) -> bool {
    unsafe extern "C" {
        /// The `select` that takes files of any number. The other one refuses those from 1,024 on,
        /// and a host that watches many files has more.
        #[link_name = "select$DARWIN_EXTSN"]
        fn select(
            count: libc::c_int,
            reads: *mut u32,
            writes: *mut u32,
            errors: *mut u32,
            timeout: *mut libc::timeval,
        ) -> libc::c_int;
    }
    // One bit for each file, 32 in a word.
    let (word, bit) = (file as usize / 32, file as u32 % 32);
    let mut reads = vec![0u32; word + 1];
    reads[word] = 1 << bit;
    let mut at_once = libc::timeval {
        tv_sec: 0,
        tv_usec: 0,
    };
    let none = std::ptr::null_mut();
    // SAFETY: `select` reads and writes the words that hold a bit for each file below the count,
    // which are all there, and the time. The two sets that are not given are not asked for.
    unsafe { select(file + 1, reads.as_mut_ptr(), none, none, &raw mut at_once) == 1 }
}

/// Asks the system itself, as [`polled`] says.
fn poll(asked: &mut [libc::pollfd], timeout: i32) -> io::Result<()> {
    // SAFETY: `poll` reads and writes the entries that it is given the count of,
    // and each names a file that is open for as long as its borrow lives.
    let ready = unsafe { libc::poll(asked.as_mut_ptr(), asked.len() as libc::nfds_t, timeout) };
    match ready {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(test)]
thread_local! {
    /// Whether the system refuses a test of this thread every wait for more
    /// than one file, as it does where the files are more than the process
    /// may have open.
    static REFUSES: Cell<bool> = const { Cell::new(false) };
}

/// As [`wait`], with files that are waited for until they can be written, or until
/// what reads them has gone. What is given says it of the files that are read, and
/// then of those that are written.
///
/// A wait does not fail. The system refuses one for want of memory, or where the
/// files are more than the process may have open by a limit that was lowered
/// since they were opened. Then each file is looked at alone and without a wait,
/// and where none is ready the wait sleeps for [`REFUSED`] at most before it looks
/// again, or gives the caller its turn where the wait has a time. So a host whose
/// wait is refused goes on, more slowly, and hears its signals still.
pub(crate) fn wait_for(
    reads: &[BorrowedFd<'_>],
    writes: &[BorrowedFd<'_>],
    millis: Option<u64>,
) -> Vec<bool> {
    let asked = |events: libc::c_short| {
        move |file: &BorrowedFd<'_>| libc::pollfd {
            fd: file.as_raw_fd(),
            events,
            revents: 0,
        }
    };
    let mut asked: Vec<libc::pollfd> = reads
        .iter()
        .map(asked(libc::POLLIN))
        .chain(writes.iter().map(asked(libc::POLLOUT)))
        .collect();
    let timeout = millis.map_or(-1, |millis| i32::try_from(millis).unwrap_or(i32::MAX));
    loop {
        match polled(&mut asked, timeout) {
            Ok(()) => break,
            // A signal ended the call: its handler has written into the pipe, so the
            // next call returns at once, and with a time the caller looks at its clock.
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => {
                let mut ready = false;
                for file in &mut asked {
                    // One that is refused alone too is not ready: nothing was written
                    // into its entry.
                    let _ = polled(std::slice::from_mut(file), 0);
                    ready |= file.revents != 0;
                }
                if ready {
                    break;
                }
                let most = millis.map_or(REFUSED, Duration::from_millis);
                std::thread::sleep(most.min(REFUSED));
            }
        }
        if millis.is_some() {
            break;
        }
    }
    asked.iter().map(|file| file.revents != 0).collect()
}

/// What became of a signal that the host sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    /// The system took it for the process, or for one process of the group at least.
    Taken,
    /// Nothing has the number: what had it has ended, which is what was wanted.
    Gone,
    /// The system does not let this host signal the process, or any process of the
    /// group: as one that runs as another user by now. Nothing that the host sends
    /// ends it.
    Refused,
}

#[cfg(test)]
thread_local! {
    /// The processes to which a test has the system refuse every signal of its
    /// thread: a user of the machine cannot start a program that is out of its reach.
    static OUT_OF_REACH: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// For the tests of this crate: a terminal with nobody at it. It is the side of the person,
/// where what they type is written and what they see is read, and the path of the terminal.
#[cfg(test)]
pub(crate) fn terminal() -> (std::fs::File, String) {
    use std::os::fd::FromRawFd;
    let (mut person, mut program) = (-1, -1);
    let mut name = [0; 128];
    // SAFETY: `openpty` writes two numbers and a name, which is far shorter than its room,
    // and takes neither a form nor a size where it is given none.
    let made = unsafe {
        libc::openpty(
            &raw mut person,
            &raw mut program,
            name.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(made, 0, "{}", io::Error::last_os_error());
    // The side of the program is left open, so that the terminal is there while none has it.
    // SAFETY: the system has just opened the file, and nothing else has its number.
    let person = unsafe { std::fs::File::from_raw_fd(person) };
    // SAFETY: the system ended the name with a zero.
    let name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) };
    (person, name.to_string_lossy().into_owned())
}

/// For the tests of this crate, which run side by side in one process: held by a
/// test while it starts a program, and by a test for which a thing that it lets go
/// must be gone at once, as the lock of a folder or an end of a pipe. A process that
/// is being started holds what its parent held until the program takes it over, so
/// beside a start such a thing is there a moment longer.
#[cfg(test)]
pub(crate) fn alone() -> Alone {
    static ALONE: Mutex<()> = Mutex::new(());
    HELD.with(|held| {
        let mut held = held.borrow_mut();
        // A test that holds it and asks again, as for a second folder, has it.
        if held.0 == 0 {
            held.1 = Some(ALONE.lock().unwrap_or_else(PoisonError::into_inner));
        }
        held.0 += 1;
    });
    Alone(())
}

/// What `alone` gives: it is held until the last of a thread's is let go.
#[cfg(test)]
pub(crate) struct Alone(());

#[cfg(test)]
impl Drop for Alone {
    fn drop(&mut self) {
        HELD.with(|held| {
            let mut held = held.borrow_mut();
            held.0 -= 1;
            if held.0 == 0 {
                held.1 = None;
            }
        });
    }
}

#[cfg(test)]
thread_local! {
    /// How often this thread holds `alone`, and what holds it for the thread.
    static HELD: std::cell::RefCell<(usize, Option<std::sync::MutexGuard<'static, ()>>)> =
        const { std::cell::RefCell::new((0, None)) };
}

/// For a test: from here on a signal of this thread to the process, or to its group,
/// is refused and not sent; with `is` false, it is sent again.
#[cfg(test)]
pub(crate) fn out_of_reach(pid: u32, is: bool) {
    OUT_OF_REACH.with(|pids| {
        pids.borrow_mut().retain(|held| *held != pid);
        if is {
            pids.borrow_mut().push(pid);
        }
    });
}

/// Sends a signal to a process, or with `group` to every process of its group.
pub(crate) fn signal(pid: u32, signal: i32, group: bool) -> Sent {
    #[cfg(test)]
    if OUT_OF_REACH.with(|pids| pids.borrow().contains(&pid)) {
        return Sent::Refused;
    }
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return Sent::Gone;
    };
    // A group is named by the negative of its number. 0 and 1 name other things, and
    // are never a program that the host started.
    if pid <= 1 {
        return Sent::Gone;
    }
    // SAFETY: `kill` takes two numbers and touches no memory of this process.
    let sent = unsafe { libc::kill(if group { -pid } else { pid }, signal) };
    if sent == 0 {
        #[cfg(target_vendor = "apple")]
        if group && signal == KILL {
            kill_what_was_passed_over(pid);
        }
        Sent::Taken
    } else if io::Error::last_os_error().raw_os_error() != Some(libc::EPERM) {
        Sent::Gone
    } else if group && !a_member_runs(pid) {
        Sent::Taken
    } else {
        Sent::Refused
    }
}

/// How often, and with which rest between, a group is looked at before it is taken for one of
/// which nothing runs. A process that is being started on macOS may be told of only when
/// nothing else of its group is left.
#[cfg(target_vendor = "apple")]
const LOOKS: (u32, Duration) = (4, Duration::from_micros(500));

/// Sends KILL to a group again until none of its processes runs: macOS passes over one that
/// is being started. A process that the system keeps from ending is waited for a tenth of a
/// second at most. Linux begins a start anew into which a KILL comes.
#[cfg(target_vendor = "apple")]
fn kill_what_was_passed_over(group: libc::pid_t) {
    let (looks, rest) = LOOKS;
    let mut without = 0;
    for _ in 0..200 {
        let known = members(group.unsigned_abs());
        // Where the system tells of no processes, it is sent as often as it is looked for else.
        let is_known = known.is_some();
        let runs = known.is_none_or(|members| members.into_iter().any(has_not_ended));
        if runs {
            // SAFETY: `kill` takes two numbers and touches no memory of this process.
            unsafe { libc::kill(-group, KILL) };
        }
        if runs && is_known {
            without = 0;
        } else {
            without += 1;
            if without == looks {
                return;
            }
        }
        std::thread::sleep(rest);
    }
}

/// What a signal to a group has passed over, and is sent by itself.
///
/// A process that is being started as the signal is sent may not take it. The one that starts
/// it ends at the signal, and the new one runs on. macOS passes over each such process. Linux
/// hands the signal on to a process whose start it has begun. It passes over one that is
/// started a moment later by a program that takes no signal just then, as the C library has it
/// around each start: the signal lies with that one until the new one is there.
#[derive(Debug, Default)]
pub(crate) struct PassedOver {
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    after: Option<SentTo>,
}

/// A signal that a group was sent.
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
#[derive(Debug)]
struct SentTo {
    group: u32,
    signal: i32,
    /// When it was sent, and the same in the measure of [`Process::began`].
    at: std::time::Instant,
    moment: u64,
    /// The last number that a process had been given before it was sent.
    #[cfg(not(target_vendor = "apple"))]
    last: u32,
    /// The processes that are sent it no more: those that were sent it by themselves, and on
    /// macOS those that the system told of before.
    told: Vec<u32>,
}

#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
impl PassedOver {
    /// How long after the signal such a process is looked for. One that comes later ends with
    /// KILL.
    const SOUGHT: Duration = Duration::from_secs(1);

    /// How long after the signal the first is looked for on Linux. The system tells of no
    /// signal that a process took. So one that was being started and has the signal looks like
    /// one that was passed over, which is far less common, until it has ended: it has this time
    /// for it, and else may take the signal twice.
    #[cfg(not(target_vendor = "apple"))]
    const FIRST: Duration = Duration::from_millis(100);

    /// Sends a signal to a group.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn signal(&mut self, group: u32, signal: i32) -> Sent {
        let told = members(group).unwrap_or_default();
        let sent = self::signal(group, signal, true);
        self.after = (sent == Sent::Taken).then(|| SentTo {
            group,
            signal,
            at: std::time::Instant::now(),
            moment: moment(),
            told,
        });
        sent
    }

    /// Sends a signal to a group.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn signal(&mut self, group: u32, signal: i32) -> Sent {
        // It is read before and not after the signal: about half of those that a signal passes
        // over have their number by the time that it could be read again.
        let last = last_number();
        let sent = self::signal(group, signal, true);
        // KILL passes over nothing here: a start into which it comes is begun anew.
        self.after = (sent == Sent::Taken && signal != KILL).then(|| SentTo {
            group,
            signal,
            at: std::time::Instant::now(),
            moment: moment(),
            last,
            told: Vec::new(),
        });
        sent
    }

    /// Sends the signal to each process of the group that was passed over and is there by now.
    /// One is known by when it began, and by its parent, which has ended. What a program that
    /// goes on starts afterwards, as to tidy up, is sent nothing. After KILL nothing goes on,
    /// so whatever is there is sent it.
    #[cfg(target_vendor = "apple")]
    pub(crate) fn tell(&mut self) {
        let Some(after) = &mut self.after else {
            return;
        };
        if after.at.elapsed() > Self::SOUGHT {
            return;
        }
        let members: Vec<Process> = members(after.group)
            .unwrap_or_default()
            .into_iter()
            .filter_map(runs)
            .collect();
        for process in &members {
            let has_parent = members.iter().any(|member| member.pid == process.parent);
            if after.signal == KILL {
                let _ = signal(process.pid, KILL, false);
            } else if !after.told.contains(&process.pid)
                && was_starting(process, after.moment, has_parent)
            {
                let _ = signal(process.pid, after.signal, false);
                after.told.push(process.pid);
            }
        }
    }

    /// Sends the signal to each process of the group that was passed over and is there by now.
    /// One is known by its number, which was given out after the signal was sent, by when it
    /// began, and by its parent, which has ended. What a program that goes on starts
    /// afterwards, as to tidy up, is sent nothing.
    #[cfg(not(target_vendor = "apple"))]
    pub(crate) fn tell(&mut self) {
        let Some(after) = &mut self.after else {
            return;
        };
        let since = after.at.elapsed();
        if since < Self::FIRST || since > Self::SOUGHT || !names_by_own_numbers() {
            return;
        }
        let last = last_number();
        for pid in numbers() {
            if !came_after(pid, after.last, last) || after.told.contains(&pid) {
                continue;
            }
            let Some(process) = runs(pid).filter(|process| process.group == after.group) else {
                continue;
            };
            let began_then = began_as_it_came(process.began, after);
            let has_parent = runs(process.parent).is_some_and(|of| of.group == after.group);
            if began_then && !has_parent {
                let _ = signal(pid, after.signal, false);
                after.told.push(pid);
            }
        }
    }

    /// Whether one is to be looked for while the programs of the group still run: one of them
    /// may be waiting for it. On Linux, where it is rare, that is left until they have ended.
    pub(crate) fn is_sought(&self) -> bool {
        cfg!(target_vendor = "apple")
            && self
                .after
                .as_ref()
                .is_some_and(|after| after.at.elapsed() <= Self::SOUGHT)
    }
}

/// The process of a number, where it runs.
fn runs(pid: u32) -> Option<Process> {
    match asked_for(pid) {
        Said::Runs(process) => Some(process),
        Said::Gone | Said::Nothing => None,
    }
}

/// The number that the system gave out last to a process, as it is in the space of numbers of
/// this host. 0 where it does not say: a process is known by its time alone then.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn last_number() -> u32 {
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let last = load.split_ascii_whitespace().next_back();
    last.and_then(|last| last.parse().ok()).unwrap_or(0)
}

/// Whether a process began as a signal came: when it did is told in hundredths of a second.
/// Its number says that it came after the signal. Where the system tells no last number, it
/// began no earlier either: what ran for a while has the signal, and tidies up by it.
#[cfg(any(target_os = "linux", target_os = "android"))]
const fn began_as_it_came(began: u64, after: &SentTo) -> bool {
    let earliest = if after.last == 0 {
        after.moment.saturating_sub(1)
    } else {
        0
    };
    earliest <= began && began <= after.moment + 5
}

/// Whether a number was given out after one, up to another, which is the last. They are given
/// out in their order, and after the highest that the system has it begins with the lowest
/// that are free.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn came_after(pid: u32, before: u32, last: u32) -> bool {
    if before == 0 {
        true
    } else if before <= last {
        before < pid && pid <= last
    } else {
        before < pid || pid <= last
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
impl PassedOver {
    /// Sends a signal to a group.
    pub(crate) fn signal(&mut self, group: u32, signal: i32) -> Sent {
        self::signal(group, signal, true)
    }

    /// Nothing is known here of what a signal has passed over.
    pub(crate) fn tell(&mut self) {}

    /// Whether one is to be looked for while the programs of the group still run.
    pub(crate) fn is_sought(&self) -> bool {
        false
    }
}

impl PassedOver {
    /// Whether the group has a member, or gets one that the last signal passed over.
    pub(crate) fn group_lives(&self, group: u32) -> bool {
        group_lives(group) || self.brings_one(group)
    }

    /// Whether a group that is empty gets a member within a moment after a signal.
    #[cfg(target_vendor = "apple")]
    fn brings_one(&self, group: u32) -> bool {
        let (looks, rest) = LOOKS;
        let just_sent = |after: &SentTo| after.at.elapsed() < Duration::from_millis(50);
        self.after.as_ref().is_some_and(just_sent)
            && (1..looks).any(|_| {
                std::thread::sleep(rest);
                group_lives(group)
            })
    }

    /// Whether a group that is empty gets a member within a moment after a signal: here the
    /// one that starts another is there until the other is.
    #[cfg(not(target_vendor = "apple"))]
    fn brings_one(&self, _: u32) -> bool {
        false
    }
}

/// Whether a process of a group was being started as the group was sent a signal, at this
/// moment in the measure of [`Process::began`]: the system notes the time in the middle of a
/// start, which may take a while where there is much to do.
#[cfg(target_vendor = "apple")]
fn was_starting(process: &Process, moment: u64, has_parent: bool) -> bool {
    // One that began before and was not told of then was passed over, whatever became of the
    // one that started it.
    process.began <= moment || !has_parent && process.began - moment < 50_000
}

/// The time in the measure of [`Process::began`]: microseconds since 1970.
#[cfg(target_vendor = "apple")]
fn moment() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_micros() as u64)
}

/// The time in the measure of [`Process::began`]: hundredths of a second since the start of
/// the system.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn moment() -> u64 {
    let time = read_clock(libc::CLOCK_BOOTTIME);
    time.tv_sec as u64 * 100 + time.tv_nsec as u64 / 10_000_000
}

/// The processes of a group that the system tells of, which are not those that are being
/// started. `None` where it does not say.
#[cfg(target_vendor = "apple")]
fn members(group: u32) -> Option<Vec<u32>> {
    let group = libc::pid_t::try_from(group).ok()?;
    // SAFETY: the call writes numbers into the room that it is told of, and no more. With
    // no room it writes nothing.
    pids(|room, size| unsafe { libc::proc_listpgrppids(group, room, size) })
}

/// Whether a process of a group runs to which the system lets this host send no signal.
///
/// macOS says so too of a group whose processes have all ended, as long as one of them is
/// still to be awaited. Linux takes the signal then, which does nothing. What the system
/// does not tell of is taken to run.
#[cfg(target_vendor = "apple")]
fn a_member_runs(group: libc::pid_t) -> bool {
    members(group.unsigned_abs()).is_none_or(|members| members.into_iter().any(has_not_ended))
}

/// Whether a process runs, or the system does not say what it does.
#[cfg(target_vendor = "apple")]
fn has_not_ended(pid: u32) -> bool {
    !matches!(asked_for(pid), Said::Gone)
}

/// Whether a process of a group runs to which the system lets this host send no signal.
#[cfg(not(target_vendor = "apple"))]
fn a_member_runs(_: libc::pid_t) -> bool {
    true
}

/// Whether the system lets this host signal the process. One that has ended and is
/// not awaited may be signalled, which does nothing to it.
pub(crate) fn may_signal(pid: u32) -> bool {
    // The signal 0 sends nothing: the call says whether something could be sent.
    signal(pid, 0, false) != Sent::Refused
}

/// Whether the system lets this host make something in a folder.
pub(crate) fn may_make_in(folder: &Path) -> io::Result<()> {
    let folder = CString::new(folder.as_os_str().as_bytes())?;
    // SAFETY: the path ends with its zero, and the call only reads it.
    match unsafe { libc::access(folder.as_ptr(), libc::W_OK | libc::X_OK) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Where the first line feed is.
pub(crate) fn line_feed(bytes: &[u8]) -> Option<usize> {
    let start = bytes.as_ptr();
    // SAFETY: the call reads as many bytes as there are at most, and gives a place among
    // them or none.
    let found = unsafe { libc::memchr(start.cast(), b'\n'.into(), bytes.len()) };
    (!found.is_null()).then(|| found.addr() - start.addr())
}

/// How many files the process could have open before this host asked for more, where it did:
/// the programs that it starts have as many. No limit is nothing.
static FILES: AtomicU64 = AtomicU64::new(0);

/// Asks the system that this process may have so many files open at a time, where that is
/// more than it may now, or for as many as the system gives. Gives how many it may then. On
/// macOS each file that is watched is one that is open.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn may_open(files: u64) -> u64 {
    /// What macOS gives where it refuses more.
    const LESS: u64 = 10_240;
    // SAFETY: zeroes are a limit, and the call fills the room that it is given.
    let mut limit = unsafe {
        let mut limit: libc::rlimit = std::mem::zeroed();
        if libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) == -1 {
            return files;
        }
        limit
    };
    let had = limit.rlim_cur;
    for most in [files, LESS] {
        limit.rlim_cur = most.min(limit.rlim_max);
        if limit.rlim_cur <= had {
            break;
        }
        // SAFETY: the call reads the limit, which lives through it.
        if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) } == 0 {
            // The first that it had is what its programs are given.
            let _ = FILES.compare_exchange(0, had, Ordering::SeqCst, Ordering::SeqCst);
            return limit.rlim_cur;
        }
    }
    had
}

/// Gives a program that is about to be started the limit of open files that this process
/// had before the host asked for more.
pub(crate) fn with_files_as_before(command: &mut std::process::Command) {
    use std::os::unix::process::CommandExt;
    let had = FILES.load(Ordering::SeqCst);
    if had == 0 {
        return;
    }
    // SAFETY: the closure runs in the new process before the program takes it over, where
    // only what a handler of a signal may call is allowed. The two calls take a number and
    // a room on the stack of the closure, and touch no other memory.
    unsafe {
        command.pre_exec(move || {
            let mut limit: libc::rlimit = std::mem::zeroed();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) == 0 {
                limit.rlim_cur = had as libc::rlim_t;
                libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit);
            }
            Ok(())
        });
    }
}

/// Gives a program that is about to be started a mask for the files that it makes:
/// the bits of a mode that a new file of it, and of what it starts, does not get.
pub(crate) fn with_mask(command: &mut std::process::Command, mask: u32) {
    use std::os::unix::process::CommandExt;
    let mask = mask as libc::mode_t;
    // SAFETY: the closure runs in the new process before the program takes it over,
    // where only what a handler of a signal may call is allowed. `umask` is of
    // those: it takes a number, sets it for the process, and touches no memory. The
    // closure holds a number and nothing of this process.
    unsafe {
        command.pre_exec(move || {
            libc::umask(mask);
            Ok(())
        });
    }
}

/// How a program ended: with a status, or by a signal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Status(i32),
    Signal(i32),
}

/// How a process that this one started has ended, where it has. It is looked at and
/// not awaited: until it is awaited, the system keeps its number for it, so that the
/// number names this process and its group and nothing that came later.
pub(crate) fn ended(pid: u32) -> Option<End> {
    // SAFETY: the facts of a signal are plain numbers, for which zeroes are a value.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let options = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
    // SAFETY: `waitid` fills the facts that it is given room for, and with these
    // options neither waits nor takes the process out of the system's table.
    let looked = unsafe { libc::waitid(libc::P_PID, pid as libc::id_t, &mut info, options) };
    if looked != 0 {
        return None;
    }
    // SAFETY: the facts are those that `waitid` wrote for a process that ended, or
    // the zeroes from above where none has.
    let (child, status) = unsafe { child_of(&info) };
    if child == 0 {
        return None;
    }
    Some(if info.si_code == libc::CLD_EXITED {
        End::Status(status)
    } else {
        End::Signal(status)
    })
}

/// The process that the facts of `waitid` tell of, and its status or its signal.
///
/// # Safety
///
/// The facts are zeroes, or those that `waitid` wrote.
#[cfg(any(target_os = "linux", target_os = "android"))]
unsafe fn child_of(info: &libc::siginfo_t) -> (libc::pid_t, libc::c_int) {
    // SAFETY: zeroes and the facts of a child both hold these two fields.
    unsafe { (info.si_pid(), info.si_status()) }
}

/// The process that the facts of `waitid` tell of, and its status or its signal.
///
/// # Safety
///
/// The facts are zeroes, or those that `waitid` wrote.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
unsafe fn child_of(info: &libc::siginfo_t) -> (libc::pid_t, libc::c_int) {
    (info.si_pid, info.si_status)
}

/// Whether the group of processes with this number has a member.
pub(crate) fn group_lives(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 1 {
        return false;
    }
    // SAFETY: `kill` takes two numbers and touches no memory of this process. The
    // signal 0 sends nothing: the call says whether there is something to send to.
    let reached = unsafe { libc::kill(-pid, 0) };
    if reached == 0 {
        return true;
    }
    // A group that is refused has a member, which this host may not signal. Unless
    // the host may signal nothing at all, as under a filter of the system that
    // refuses the call: a process may always signal itself, so a refusal of that
    // says so, and then nothing is known of the group. It is taken for empty: the
    // programs of it that the host started are looked at one by one, and these are
    // none of them.
    io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
        && a_member_runs(pid)
        && signal(std::process::id(), 0, false) == Sent::Taken
}

/// A process that runs, as the system tells of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Process {
    pub(crate) pid: u32,
    pub(crate) parent: u32,
    pub(crate) group: u32,
    /// Whether a signal has stopped it, so that it does nothing until it goes on. One
    /// that waits where no signal reaches it is not: it may be starting another one.
    pub(crate) stopped: bool,
    /// When it began, in a measure of the system's own: the system gives a number again,
    /// and with this the number names one process.
    began: u64,
}

/// All but these may change, and it is the same process still.
impl PartialEq for Process {
    fn eq(&self, other: &Self) -> bool {
        (self.pid, self.began) == (other.pid, other.began)
    }
}

/// What the system says when it is asked for the process with a number.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "android", target_vendor = "apple")),
    expect(
        dead_code,
        reason = "any other system is not asked for its processes, and so says nothing"
    )
)]
pub(crate) enum Said {
    /// One has the number and runs.
    Runs(Process),
    /// None has it, or one that has ended and is still to be awaited.
    Gone,
    /// The system does not say, as where this host has as many files open as it may. The
    /// process may run or not.
    Nothing,
}

#[cfg(test)]
thread_local! {
    /// Whether a test has the system say nothing of any process to its thread.
    static SAYS_NOTHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For a test: from here on the system says nothing of any process to this thread; with
/// `is` false, it does again.
#[cfg(test)]
pub(crate) fn says_nothing(is: bool) {
    SAYS_NOTHING.set(is);
}

/// What the system says of the process with this number.
pub(crate) fn process(pid: u32) -> Said {
    #[cfg(test)]
    if SAYS_NOTHING.get() {
        return Said::Nothing;
    }
    asked_for(pid)
}

/// A process that this host did not start and that it holds to. Its number may be that of
/// another one once it has ended and its parent has awaited it, so a signal goes to it by
/// more than the number.
#[derive(Debug)]
pub(crate) enum Hold {
    /// By a file that stands for this process and for no other one. It can be read when
    /// the process has ended.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    File(OwnedFd),
    /// By its number and its beginning, where the system has no such file. It is looked
    /// at before each signal.
    Known(Process),
}

impl Hold {
    /// The process with this number, or nothing where none runs that has it.
    pub(crate) fn of(pid: u32) -> io::Result<Option<Self>> {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        match file_of(pid) {
            Ok(file) => return Ok(file.map(Self::File)),
            // A system before Linux 5.3, or a filter that does not know the call.
            Err(error) if matches!(error.raw_os_error(), Some(libc::ENOSYS | libc::EPERM)) => {}
            Err(error) => return Err(error),
        }
        Self::known(pid)
    }

    fn known(pid: u32) -> io::Result<Option<Self>> {
        let said = if names_by_own_numbers() {
            process(pid)
        } else {
            Said::Nothing
        };
        match said {
            Said::Runs(process) => Ok(Some(Self::Known(process))),
            Said::Gone => Ok(None),
            Said::Nothing => Err(io::Error::other(
                "the system does not say which process has the number",
            )),
        }
    }

    /// Whether it has ended. Where the system does not say, it is taken to run.
    pub(crate) fn has_ended(&self) -> bool {
        match self {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Self::File(file) => wait(&[file.as_fd()], Some(0)) == [true],
            Self::Known(known) => match process(known.pid) {
                Said::Runs(process) => process != *known,
                Said::Gone => true,
                Said::Nothing => false,
            },
        }
    }

    /// Sends it a signal, and to no other process.
    pub(crate) fn signal(&self, number: i32) -> Sent {
        match self {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Self::File(file) => signal_by(file, number),
            Self::Known(_) if self.has_ended() => Sent::Gone,
            Self::Known(known) => signal(known.pid, number, false),
        }
    }

    /// The file to wait on for its end, where there is one. Else it is looked at.
    pub(crate) fn file(&self) -> Option<BorrowedFd<'_>> {
        match self {
            #[cfg(any(target_os = "linux", target_os = "android"))]
            Self::File(file) => Some(file.as_fd()),
            Self::Known(_) => None,
        }
    }
}

/// The file that stands for the process with this number, or nothing where no process has
/// it: also where it is the number of a thread, which `kill` would take for its process.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn file_of(pid: u32) -> io::Result<Option<OwnedFd>> {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return Ok(None);
    };
    // SAFETY: the call takes two numbers and gives a new file or -1. The system closes the
    // file for what this process starts.
    let file = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if let Ok(file) = RawFd::try_from(file)
        && file >= 0
    {
        // SAFETY: the file is open, and nothing else has it.
        return Ok(Some(unsafe { OwnedFd::from_raw_fd(file) }));
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ESRCH | libc::ENOENT | libc::EINVAL) => Ok(None),
        _ => Err(error),
    }
}

/// Sends a signal to the process that a file stands for.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn signal_by(file: &OwnedFd, signal: i32) -> Sent {
    let nothing: *const libc::siginfo_t = std::ptr::null();
    // SAFETY: the file is open. With no facts of the signal the system writes those that
    // `kill` gives, and the call touches no memory of this process.
    let sent = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            file.as_raw_fd(),
            signal,
            nothing,
            0,
        )
    };
    if sent == 0 {
        Sent::Taken
    } else if io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
        Sent::Refused
    } else {
        Sent::Gone
    }
}

/// The number of the host that this process does uses for, or 0 where it is a host itself.
static USES_FOR: AtomicU32 = AtomicU32::new(0);

/// Says that this process does uses for the one that started it.
pub(crate) fn is_of_a_host() {
    USES_FOR.store(std::os::unix::process::parent_id(), Ordering::Relaxed);
}

/// Whether a number is that of this process, or of the host that it does uses for.
pub(crate) fn is_the_host(pid: u32) -> bool {
    pid == std::process::id() || (pid != 0 && pid == USES_FOR.load(Ordering::Relaxed))
}

/// The processes that run, as far as the system tells this one of them: none where it
/// does not say.
pub(crate) fn processes() -> Vec<Process> {
    #[cfg(test)]
    if SAYS_NOTHING.get() {
        return Vec::new();
    }
    numbers().into_iter().filter_map(runs).collect()
}

/// Whether the system names processes by the numbers that this host sends signals by. It
/// does not in a space of numbers of the host's own beside the `/proc` of the space around
/// it: there a number of one is that of another process in the other.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn names_by_own_numbers() -> bool {
    let own = std::process::id().to_string();
    std::fs::read_link("/proc/self").is_ok_and(|named| named == Path::new(&own))
}

/// Whether the system names processes by the numbers that this host sends signals by.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn names_by_own_numbers() -> bool {
    true
}

/// The numbers of the processes that the system tells this one of.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn numbers() -> Vec<u32> {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    all.filter_map(|entry| entry.ok()?.file_name().to_str()?.parse().ok())
        .collect()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn asked_for(pid: u32) -> Said {
    match std::fs::read(format!("/proc/{pid}/stat")) {
        Ok(told) => told_of(pid, &told),
        Err(error) => said_with(&error),
    }
}

/// What it says of a process that the system does not tell more of than an error.
#[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
fn said_with(error: &io::Error) -> Said {
    match error.raw_os_error() {
        // There is none, or it ended while it was asked for.
        Some(libc::ENOENT | libc::ESRCH) => Said::Gone,
        _ => Said::Nothing,
    }
}

/// What the file `stat` of a process says.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn told_of(pid: u32, told: &[u8]) -> Said {
    match fields_of(pid, told) {
        Some((_, "Z" | "X")) => Said::Gone,
        Some((process, _)) => Said::Runs(process),
        None => Said::Nothing,
    }
}

/// The process of a file `stat`, and the letter of its state.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn fields_of(pid: u32, told: &[u8]) -> Option<(Process, &str)> {
    // The name of the program stands in parentheses and may hold any byte. What comes
    // after the last one are a letter and numbers.
    let after = told.iter().rposition(|byte| *byte == b')')? + 1;
    let mut fields = std::str::from_utf8(&told[after..])
        .ok()?
        .split_ascii_whitespace();
    let state = fields.next()?;
    let parent = fields.next()?.parse().ok()?;
    let group = fields.next()?.parse().ok()?;
    // The 22nd field of all, of which the 6th is the next here.
    let began = fields.nth(16)?.parse().ok()?;
    let process = Process {
        pid,
        parent,
        group,
        stopped: matches!(state, "T" | "t"),
        began,
    };
    Some((process, state))
}

/// The numbers of the processes that the system tells this one of.
#[cfg(target_vendor = "apple")]
fn numbers() -> Vec<u32> {
    // SAFETY: the call writes numbers into the room that it is told of, and no more. With
    // no room it writes nothing.
    pids(|room, size| unsafe { libc::proc_listallpids(room, size) }).unwrap_or_default()
}

/// The numbers that a call of the system writes into the room that it is given, of so many
/// bytes. It says how many numbers it wrote, and without room how many there may be. `None`
/// where it fails, as in a sandbox that lets a program list none. Such a call gives 0 for that,
/// and never less.
#[cfg(target_vendor = "apple")]
fn pids(call: impl Fn(*mut libc::c_void, libc::c_int) -> libc::c_int) -> Option<Vec<u32>> {
    // Without room it says how many processes the system has, and some more, whichever were
    // asked for.
    let there = usize::try_from(call(std::ptr::null_mut(), 0)).ok()?;
    if there == 0 {
        return None;
    }
    // Some may begin meanwhile.
    let mut pids: Vec<libc::pid_t> = vec![0; there + 64];
    let room = libc::c_int::try_from(std::mem::size_of_val(&pids[..])).ok()?;
    // SAFETY: the system has a number of the last error for each thread, and gives its place.
    unsafe { *libc::__error() = 0 };
    let written = usize::try_from(call(pids.as_mut_ptr().cast(), room)).ok()?;
    if written == 0 && io::Error::last_os_error().raw_os_error() != Some(0) {
        return None;
    }
    pids.truncate(written);
    Some(
        pids.iter()
            .filter_map(|pid| u32::try_from(*pid).ok())
            .collect(),
    )
}

#[cfg(target_vendor = "apple")]
fn asked_for(pid: u32) -> Said {
    let Ok(number) = libc::pid_t::try_from(pid) else {
        return Said::Gone;
    };
    // SAFETY: the facts of a process are plain numbers and bytes, for which zeroes are a
    // value.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of_val(&info)).unwrap_or(0);
    // SAFETY: the call writes the facts into the room that it is given, of the size that
    // it is told.
    let written = unsafe {
        libc::proc_pidinfo(
            number,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        )
    };
    if written != size {
        return said_with(&io::Error::last_os_error());
    }
    if info.pbi_status == libc::SZOMB {
        return Said::Gone;
    }
    Said::Runs(Process {
        pid,
        parent: info.pbi_ppid,
        group: info.pbi_pgid,
        stopped: info.pbi_status == libc::SSTOP,
        began: info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec,
    })
}

/// The numbers of the processes: a system that this host does not know how to ask tells of
/// none.
#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
fn numbers() -> Vec<u32> {
    Vec::new()
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_vendor = "apple")))]
fn asked_for(_: u32) -> Said {
    Said::Nothing
}

/// The group of this process.
pub(crate) fn own_group() -> u32 {
    // SAFETY: the call takes nothing and gives a number.
    let group = unsafe { libc::getpgrp() };
    u32::try_from(group).unwrap_or(0)
}

/// The signals that have a name here, each with its number.
const NAMES: [(&str, i32); 16] = [
    ("HUP", libc::SIGHUP),
    ("INT", libc::SIGINT),
    ("QUIT", libc::SIGQUIT),
    ("ILL", libc::SIGILL),
    ("ABRT", libc::SIGABRT),
    ("FPE", libc::SIGFPE),
    ("KILL", libc::SIGKILL),
    ("SEGV", libc::SIGSEGV),
    ("PIPE", libc::SIGPIPE),
    ("ALRM", libc::SIGALRM),
    ("TERM", libc::SIGTERM),
    ("USR1", libc::SIGUSR1),
    ("USR2", libc::SIGUSR2),
    ("BUS", libc::SIGBUS),
    ("CONT", libc::SIGCONT),
    ("STOP", libc::SIGSTOP),
];

/// The number of a signal by its name, as `"TERM"` or `"SIGTERM"`, or by its number
/// written as a text.
pub(crate) fn number(name: &str) -> Option<i32> {
    let bare = name.strip_prefix("SIG").unwrap_or(name);
    let named = NAMES.iter().find(|(known, _)| *known == bare);
    named
        .map(|(_, number)| *number)
        .or_else(|| name.parse().ok().filter(|number| (1..=64).contains(number)))
}

/// The name of a signal by its number, without `SIG`, or its number where it has no
/// name here.
pub(crate) fn name(signal: i32) -> String {
    let named = NAMES.iter().find(|(_, number)| *number == signal);
    named.map_or_else(|| signal.to_string(), |(name, _)| (*name).to_owned())
}

/// The number of the signal PIPE.
pub(crate) const PIPE: i32 = libc::SIGPIPE;
/// The number of the signal TERM.
pub(crate) const TERM: i32 = libc::SIGTERM;
/// The number of the signal KILL.
pub(crate) const KILL: i32 = libc::SIGKILL;
/// What stops a process where it is, whatever it does about signals.
pub(crate) const STOP: i32 = libc::SIGSTOP;
/// What lets it go on.
pub(crate) const CONT: i32 = libc::SIGCONT;

#[cfg(test)]
mod tests {
    use super::*;

    /// One test at a time looks at what the pipes of the seats hold, or sets what a
    /// signal does: a handler of the host writes into the pipe of every seat.
    static ONE: Mutex<()> = Mutex::new(());

    /// In a process of its own: the limit is one of the whole process, and on macOS each test
    /// that watches files asks for more.
    #[test]
    fn a_program_has_as_many_files_as_the_host_had_before_it_asked_for_more() {
        const APART: &str = "COTL_TEST_APART";
        if std::env::var_os(APART).is_none() {
            let _alone = alone();
            let mut apart = std::process::Command::new(std::env::current_exe().expect("a path"));
            let name =
                "sys::tests::a_program_has_as_many_files_as_the_host_had_before_it_asked_for_more";
            let ran = apart.args([name, "--exact"]).env(APART, "1").output();
            let ran = ran.expect("this program starts");
            let said = String::from_utf8_lossy(&ran.stdout).into_owned();
            assert!(ran.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let of = |command: &mut std::process::Command| {
            let said = command
                .args(["-c", "ulimit -Sn"])
                .output()
                .expect("a shell");
            let said = String::from_utf8(said.stdout).expect("UTF-8");
            said.trim().parse::<u64>().unwrap_or(u64::MAX)
        };
        let shell = || std::process::Command::new("sh");
        // As many as it may have at all is the most that a process may ask for.
        let less = of(&mut shell()).saturating_sub(1).min(100_000);
        // SAFETY: zeroes are a limit, and the calls fill it and read it.
        unsafe {
            let mut limit: libc::rlimit = std::mem::zeroed();
            assert_eq!(libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit), 0);
            limit.rlim_cur = less as libc::rlim_t;
            assert_eq!(libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit), 0);
        }
        let had = of(&mut shell());
        assert_eq!(had, less);
        assert_eq!(may_open(had + 1), had + 1);
        // It has them already, and keeps them.
        assert_eq!(may_open(had), had + 1);
        let more = of(&mut shell());
        let mut as_before = shell();
        with_files_as_before(&mut as_before);
        assert_eq!((of(&mut as_before), more), (had, had + 1));
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn what_the_system_says_of_a_process() {
        // The name of a program may hold what ends it, and spaces and numbers.
        let stat = |state: &str| {
            format!("71 (a) R 1 (b) {state} 5 6 7 0 -1 4 0 0 0 0 0 0 0 0 20 0 1 0 8899 1 2\n")
        };
        for (state, stopped) in [("R", false), ("S", false), ("D", false), ("T", true)] {
            let Said::Runs(process) = told_of(71, stat(state).as_bytes()) else {
                panic!("{state} runs");
            };
            let Process {
                pid,
                parent,
                group,
                began,
                ..
            } = process;
            assert_eq!((pid, parent, group, began), (71, 5, 6, 8899));
            assert_eq!(process.stopped, stopped, "{state}");
        }
        for state in ["Z", "X"] {
            assert!(matches!(told_of(71, stat(state).as_bytes()), Said::Gone));
        }
        assert!(matches!(told_of(71, b"71 (a"), Said::Nothing));
        for (error, is_gone) in [
            (libc::ENOENT, true),
            (libc::ESRCH, true),
            (libc::EMFILE, false),
            (libc::ENFILE, false),
            (libc::ENOMEM, false),
            (libc::EACCES, false),
        ] {
            let said = said_with(&io::Error::from_raw_os_error(error));
            assert_eq!(matches!(said, Said::Gone), is_gone, "{error}");
        }

        assert!(names_by_own_numbers());
        let own = std::process::id();
        assert!(matches!(process(own), Said::Runs(process) if process.pid == own));
        assert!(processes().iter().any(|process| process.pid == own));
        // No process has the number 0.
        assert!(matches!(process(0), Said::Gone));
        says_nothing(true);
        assert!(matches!(process(own), Said::Nothing) && processes().is_empty());
        says_nothing(false);
    }

    /// A number may be given anew: one that is known by its beginning as well is not taken
    /// for the process that has the number later.
    #[test]
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    fn a_process_that_is_held_is_no_other_with_its_number() {
        let sleeper = || {
            let _alone = alone();
            let mut sleep = std::process::Command::new("sleep");
            sleep.arg("60").spawn().expect("sleep starts")
        };
        for by_number in [true, false] {
            let mut child = sleeper();
            let pid = child.id();
            let held = if by_number {
                Hold::known(pid)
            } else {
                Hold::of(pid)
            };
            let held = held.expect("the system says").expect("it runs");
            let known = match &held {
                #[cfg(any(target_os = "linux", target_os = "android"))]
                Hold::File(_) => None,
                Hold::Known(process) => Some(*process),
            };
            if let Some(process) = known {
                // The process that had the number before this one.
                let other = Hold::Known(Process {
                    began: process.began - 1,
                    ..process
                });
                assert!(other.has_ended());
                assert_eq!(other.signal(KILL), Sent::Gone);
            }
            assert!(!held.has_ended());
            assert_eq!(child.try_wait().expect("it is a child"), None);
            assert_eq!(held.signal(KILL), Sent::Taken);
            let until = std::time::Instant::now() + Duration::from_secs(20);
            // It has ended also before its parent has awaited it.
            while !held.has_ended() {
                assert!(std::time::Instant::now() < until);
                std::thread::sleep(Duration::from_millis(1));
            }
            child.wait().expect("it is a child");
            assert!(held.has_ended());
            assert_eq!(held.signal(KILL), Sent::Gone);
            assert!(Hold::of(pid).expect("the system says").is_none());
        }
        // Where the system does not say, nothing is sent a signal.
        says_nothing(true);
        assert!(Hold::known(std::process::id()).is_err());
        says_nothing(false);
    }

    /// The seconds until a rule that names half past eight is set off, where the clock
    /// of the wall shows a moment.
    fn half_past_eight(after: i64) -> i64 {
        use crate::rules::NoFiles;
        use cotl_core::{Duration, Time};
        let host = crate::host_of_rules(None, None, false).expect("the host");
        let zone = crate::script::Shows::System;
        let (files, states) = (&mut NoFiles, &mut |_: &str| Ok(None));
        let setup = cotl_rules::Setup::new(host, zone, files, states);
        let file = cotl_rules::Source {
            name: "/a.cotl",
            text: "on clock.at \"08:30\" {\n  stop\n}\n",
        };
        let now = cotl_rules::Now {
            passed: Duration(0),
            wall: Time::at(after * 1_000_000).expect("a time"),
        };
        let rules = cotl_rules::Rules::new(&[file], setup, now).expect("the rules");
        rules.wake_at().expect("a time of day").0 / 1_000_000
    }

    #[test]
    #[cfg_attr(
        target_env = "musl",
        expect(deprecated, reason = "the crate `libc` is to have another width of it")
    )]
    fn the_next_time_of_day_is_after_the_moment_and_shows_that_time() {
        // Moments of several years, at several times of the day. Half past eight is
        // passed over by no clock: the times of summer begin in the night.
        for day in [0i64, 12_345, 19_000, 20_300, 20_500] {
            for second in [0i64, 30_599, 30_600, 30_601, 86_399] {
                let after = day * 86_400 + second;
                let next = after + half_past_eight(after);
                assert!(next > after, "{after}");
                // A day, and what a zone may move its clock by.
                assert!(next - after <= 86_400 + 7_200, "{after}: {next}");
                let moment = libc::time_t::try_from(next).expect("a moment of the system");
                // SAFETY: a `tm` of zeroes is one that the call fills: it holds numbers and a
                // pointer that the call sets.
                let mut shown: libc::tm = unsafe { std::mem::zeroed() };
                // SAFETY: `localtime_r` reads the one number and fills the `tm`.
                assert!(!unsafe { libc::localtime_r(&moment, &mut shown) }.is_null());
                assert_eq!(
                    (shown.tm_hour, shown.tm_min, shown.tm_sec),
                    (8, 30, 0),
                    "{after}"
                );
                // And the one after it is the same time of the next day.
                let again = next + half_past_eight(next);
                assert!((again - next - 86_400).abs() <= 7_200, "{after}");
            }
        }
    }

    /// What a signal does now, as the system says it.
    fn does(signal: i32) -> libc::sighandler_t {
        // SAFETY: an action of zeroes is one that `sigaction` may fill.
        let mut now: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: with no new action the call fills the old one, and sets nothing.
        let read = unsafe { libc::sigaction(signal, std::ptr::null(), &mut now) };
        assert_eq!(read, 0);
        now.sa_sigaction
    }

    /// A handler of a program that a host is a part of. It does nothing.
    extern "C" fn theirs(_: libc::c_int) {}

    /// What a signal did before a test set it, which is put back when this goes.
    struct Was(i32, libc::sighandler_t);

    impl Was {
        /// Sets what a signal does, until what is given goes.
        fn set(signal: i32, to: libc::sighandler_t) -> Self {
            // SAFETY: `signal` with the number of a signal, and with the word of
            // the system for one that is ignored or a handler that does nothing.
            Self(signal, unsafe { libc::signal(signal, to) })
        }
    }

    impl Drop for Was {
        fn drop(&mut self) {
            // SAFETY: as in `set`, with what the system gave for the signal there.
            unsafe { libc::signal(self.0, self.1) };
        }
    }

    #[test]
    fn the_signals_are_one_hosts_at_a_time_and_are_given_back() {
        // HUP is ignored, as whoever starts a host with `nohup` has it, and TERM has
        // a handler, as in a program that takes TERM itself and runs scripts. This
        // is the one test of the process that sets what a signal does.
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let handler = theirs as *const () as libc::sighandler_t;
        let _hup = Was::set(libc::SIGHUP, libc::SIG_IGN);
        let _term = Was::set(libc::SIGTERM, handler);
        let before = TAKEN.map(does);
        let ours = taken as *const () as libc::sighandler_t;
        let signals = Signals::take().expect("the signals are taken");
        // A signal that ends a run stays ignored where it was. Any other is the
        // host's, and CHLD in any case: the host waits for its programs by it.
        assert_eq!(does(libc::SIGHUP), libc::SIG_IGN);
        assert_eq!(does(libc::SIGTERM), ours);
        assert_eq!(does(libc::SIGCHLD), ours);
        // A second host of the process is refused while the first has them, and
        // what the first took stays its own.
        let refused = Signals::take().expect_err("another host has them");
        assert_eq!(refused.kind(), io::ErrorKind::ResourceBusy);
        assert_eq!(does(libc::SIGTERM), ours);
        // Let go, each signal does what it did, which for TERM is no default of
        // the system, and the next host takes them.
        drop(signals);
        assert_eq!(TAKEN.map(does), before);
        assert_eq!(does(libc::SIGTERM), handler);
        drop(Signals::take().expect("the signals are taken again"));
        assert_eq!(TAKEN.map(does), before);
    }

    #[test]
    fn a_process_that_is_forked_from_the_host_tells_the_host_no_signal() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        // The copy holds what this process holds, until it ends.
        let _alone = alone();
        let ignored = does(libc::SIGTERM) == libc::SIG_IGN;
        let signals = Signals::take().expect("the signals are taken");
        // SAFETY: the process that is made is a copy of this thread alone. It calls
        // `getpid`, `kill` and `_exit`, which a handler of a signal may call, and
        // nothing else: it takes no lock and no memory.
        let copy = unsafe { libc::fork() };
        assert!(copy >= 0, "{}", io::Error::last_os_error());
        if copy == 0 {
            // SAFETY: as above. Each signal goes to the copy alone, which has one
            // thread, so its handler has run when `kill` returns. CHLD has the
            // handler of the host in any case, and TERM unless it is ignored.
            unsafe {
                let own = libc::getpid();
                libc::kill(own, libc::SIGCHLD);
                libc::kill(own, libc::SIGTERM);
                libc::_exit(7);
            }
        }
        let mut status = 0;
        // SAFETY: `waitpid` waits for the process that was made above, which no one
        // else awaits, and fills the number that it is given.
        let awaited = unsafe { libc::waitpid(copy, &raw mut status, 0) };
        assert_eq!(awaited, copy, "{}", io::Error::last_os_error());
        // One of the signals that end a run ends the copy, as it would end the program
        // that was to start there. CHLD does not.
        if ignored {
            assert!(libc::WIFEXITED(status), "{status}");
            assert_eq!(libc::WEXITSTATUS(status), 7);
        } else {
            assert!(libc::WIFSIGNALED(status), "{status}");
            assert_eq!(libc::WTERMSIG(status), libc::SIGTERM);
        }
        // What the copy sent itself came to its own handler, which wrote nothing
        // into the pipe that the host reads: a handler that writes there has
        // written before the copy ends. What the host may have by now is the end
        // of the copy, which the system told it, and no signal that a process sent.
        for taken in signals.came() {
            assert_eq!((taken.signal, taken.by_a_process), (libc::SIGCHLD, false));
        }
    }

    /// A list of processes that the system does not give is none, and not an empty one.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_list_that_the_system_refuses_is_no_empty_list() {
        // SAFETY: the system has a number of the last error for each thread.
        let fails_with = |error| unsafe { *libc::__error() = error };
        let refused = |_: *mut libc::c_void, _: libc::c_int| {
            fails_with(libc::EPERM);
            0
        };
        assert_eq!(pids(refused), None);
        let refused_with_room = |room: *mut libc::c_void, _: libc::c_int| {
            if room.is_null() {
                return 20;
            }
            fails_with(libc::EPERM);
            0
        };
        assert_eq!(pids(refused_with_room), None);
        fails_with(libc::ENOENT);
        let empty = |room: *mut libc::c_void, _: libc::c_int| if room.is_null() { 20 } else { 0 };
        assert_eq!(pids(empty), Some(Vec::new()));
        assert!(!numbers().is_empty());
    }

    /// A group whose one process has ended, and is still to be awaited, takes a signal on
    /// every system: macOS answers the call as it does for a process of another user.
    #[test]
    fn a_group_that_has_ended_refuses_no_signal() {
        use std::os::unix::process::CommandExt;

        let _alone = alone();
        let mut child = std::process::Command::new("true")
            .process_group(0)
            .spawn()
            .expect("true starts");
        let pid = child.id();
        while ended(pid).is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(super::signal(pid, libc::SIGTERM, true), Sent::Taken);
        child.wait().expect("it has ended");
        assert_eq!(super::signal(pid, libc::SIGTERM, true), Sent::Gone);
        assert!(!group_lives(pid));
    }

    /// A shell that is a group of its own and has started a program, and that program.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    fn with_a_child() -> (std::process::Child, Process) {
        use std::io::BufRead;
        use std::os::unix::process::CommandExt;

        // The program takes no TERM once it says that it is there, and the shell ends at one.
        let steps = "(trap '' TERM; echo; exec sleep 60) & wait";
        let mut parent = std::process::Command::new("sh")
            .args(["-c", steps])
            .process_group(0)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .expect("sh starts");
        let mut line = String::new();
        let mut out = io::BufReader::new(parent.stdout.take().expect("its output"));
        out.read_line(&mut line).expect("it says that it is there");
        let group = parent.id();
        let is_it = |process: &Process| process.group == group && process.pid != group;
        let child = processes().into_iter().find(is_it);
        (parent, child.expect("the system tells of it"))
    }

    /// How many processes are sent the last signal no more.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    fn told(passed_over: &PassedOver) -> usize {
        let after = passed_over.after.as_ref();
        after.expect("a signal was sent").told.len()
    }

    /// Looks for what the last signal passed over as it is done a tenth of a second after the
    /// signal, however long this test has taken by now.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    fn tell_a_while_later(passed_over: &mut PassedOver) {
        let after = passed_over.after.as_mut().expect("a signal was sent");
        after.at = std::time::Instant::now() - Duration::from_millis(100);
        passed_over.tell();
    }

    /// A process that began as its group was sent a signal is sent it by itself once its
    /// parent has ended, and not while that goes on: then it is there to tidy up.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    #[test]
    fn what_a_signal_passed_over_is_sent_it_once_its_parent_has_ended() {
        let _alone = alone();
        let (mut parent, child) = with_a_child();
        let group = parent.id();
        let mut passed_over = PassedOver {
            after: Some(SentTo {
                group,
                signal: libc::SIGTERM,
                at: std::time::Instant::now(),
                moment: child.began - 1,
                #[cfg(not(target_vendor = "apple"))]
                last: child.pid - 1,
                told: vec![group],
            }),
        };
        tell_a_while_later(&mut passed_over);
        assert_eq!(told(&passed_over), 1);

        assert_eq!(super::signal(group, KILL, false), Sent::Taken);
        parent.wait().expect("it has ended");
        #[cfg(not(target_vendor = "apple"))]
        {
            // One that has the signal has a while to end by it.
            let after = passed_over.after.as_mut().expect("a signal was sent");
            after.at = std::time::Instant::now();
            passed_over.tell();
            assert_eq!(told(&passed_over), 1);
        }
        // One that began a while after the signal was started by a program that took it.
        let far = if cfg!(target_vendor = "apple") {
            60_000
        } else {
            6
        };
        let moment = |passed_over: &mut PassedOver, moment| {
            passed_over
                .after
                .as_mut()
                .expect("a signal was sent")
                .moment = moment;
        };
        moment(&mut passed_over, child.began - far);
        tell_a_while_later(&mut passed_over);
        assert_eq!(told(&passed_over), 1);

        moment(&mut passed_over, child.began - 1);
        tell_a_while_later(&mut passed_over);
        assert_eq!(told(&passed_over), 2);
        assert_eq!(super::signal(group, KILL, true), Sent::Taken);
        while group_lives(group) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// A process that is there as its group is sent a signal takes it with the group, and is
    /// sent it no second time, however short it has been there.
    #[cfg(any(target_os = "linux", target_os = "android", target_vendor = "apple"))]
    #[test]
    fn what_took_a_signal_with_its_group_is_not_sent_it_again() {
        let _alone = alone();
        let (mut parent, _) = with_a_child();
        let group = parent.id();
        let mut passed_over = PassedOver::default();
        assert_eq!(passed_over.signal(group, libc::SIGTERM), Sent::Taken);
        let before = told(&passed_over);
        parent.wait().expect("it has ended");
        tell_a_while_later(&mut passed_over);
        assert!(group_lives(group));
        assert_eq!(told(&passed_over), before);
        assert_eq!(super::signal(group, KILL, true), Sent::Taken);
        while group_lives(group) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The same, where its time and its parent say nothing against a second one: it began in the
    /// hundredth of a second in which the signal came, and its parent has ended. Its number was
    /// given out before. Where the system tells no last number, its time alone is looked at:
    /// what ran before the signal has it.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_process_is_known_by_its_number_and_else_by_its_time() {
        let _alone = alone();
        let (mut parent, child) = with_a_child();
        let group = parent.id();
        assert_eq!(super::signal(parent.id(), KILL, false), Sent::Taken);
        parent.wait().expect("it has ended");
        let sent = |last, moment| {
            let mut passed_over = PassedOver {
                after: Some(SentTo {
                    group,
                    signal: libc::SIGTERM,
                    at: std::time::Instant::now(),
                    moment,
                    last,
                    told: Vec::new(),
                }),
            };
            tell_a_while_later(&mut passed_over);
            told(&passed_over)
        };
        let (pid, began) = (child.pid, child.began);
        for (last, moment, is_sent) in [
            (pid, began, 0),
            (pid - 1, began, 1),
            (0, began, 1),
            (0, began + 1, 1),
            // It ran for 20 milliseconds and more.
            (0, began + 2, 0),
            (0, began + 1000, 0),
            // It was started a while after the signal.
            (pid - 1, began - 6, 0),
            (0, began - 6, 0),
        ] {
            assert_eq!(sent(last, moment), is_sent, "{last} {moment}, {child:?}");
        }
        assert_eq!(super::signal(group, KILL, true), Sent::Taken);
        while group_lives(group) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The numbers of processes begin again with the lowest after the highest.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_number_was_given_out_after_another_also_where_they_began_again() {
        for (pid, before, last, is) in [
            (11, 10, 12, true),
            (12, 10, 12, true),
            (10, 10, 12, false),
            (9, 10, 12, false),
            // One that has ended had its number, and it was given out anew.
            (13, 10, 12, false),
            (4000, 3999, 310, true),
            (300, 3999, 310, true),
            (311, 3999, 310, false),
            (3999, 3999, 310, false),
            // None was given out since.
            (10, 10, 10, false),
            // The system does not say.
            (9, 0, 0, true),
        ] {
            assert_eq!(came_after(pid, before, last), is, "{pid} {before} {last}");
        }
        // The last number is that of a process that has just begun, or a later one.
        let _alone = alone();
        let before = last_number();
        let mut child = std::process::Command::new("true")
            .spawn()
            .expect("it starts");
        assert!(came_after(child.id(), before, last_number()));
        child.wait().expect("it has ended");
    }

    /// The flags of a file as the system has them: those of what is open, and those
    /// of the descriptor.
    fn flags(file: BorrowedFd<'_>) -> (libc::c_int, libc::c_int) {
        // SAFETY: `fcntl` on a file that is open for as long as its borrow lives,
        // which asks for flags and takes no pointer.
        let open = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) };
        // SAFETY: as above.
        let descriptor = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFD) };
        (open, descriptor)
    }

    #[test]
    fn the_pipe_of_a_seat_waits_for_nothing_and_goes_to_no_program() {
        let pipe = Pipe::new().expect("a pipe");
        // The flags are looked at before anything is read: an end that waited would
        // hold this test for good.
        for end in [pipe.read.as_fd(), pipe.wake.as_fd()] {
            let (open, descriptor) = flags(end);
            assert_ne!(open & libc::O_NONBLOCK, 0);
            assert_ne!(descriptor & libc::FD_CLOEXEC, 0);
        }
        // With nothing in it a read fails at once, and what is written is read.
        let mut bytes = [0u8; 4];
        let empty = (&pipe.read).read(&mut bytes).expect_err("nothing is there");
        assert_eq!(empty.kind(), io::ErrorKind::WouldBlock);
        (&pipe.wake).write_all(&[7, 1]).expect("two bytes");
        assert_eq!((&pipe.read).read(&mut bytes).expect("two bytes"), 2);
        assert_eq!(bytes[..2], [7, 1]);
    }

    /// The end of a program, as the handler writes it. A program of a test beside may
    /// end while one of the tests above has the signals. The handler then runs in
    /// some thread, and where that thread is put aside it writes a while later, when
    /// the signals were given back: into each seat that there is by then. So a test
    /// of a seat may find this there, and passes over it.
    const AN_END: [u8; 2] = [libc::SIGCHLD as u8, 0];

    /// The signals that have come to a seat, but for the end of a program.
    fn came_to(signals: &Signals) -> Vec<Taken> {
        let mut came = signals.came();
        came.retain(|taken| [taken.signal as u8, u8::from(taken.by_a_process)] != AN_END);
        came
    }

    /// What waits in the pipe of a seat, but for the end of a program. Each that
    /// writes there writes two bytes at once.
    fn waits_in(mut pipe: &io::PipeReader) -> Vec<[u8; 2]> {
        let mut waits = Vec::new();
        let mut two = [0u8; 2];
        loop {
            match pipe.read(&mut two) {
                Ok(read) => assert_eq!(read, 2),
                Err(error) => {
                    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
                    return waits;
                }
            }
            if two != AN_END {
                waits.push(two);
            }
        }
    }

    #[test]
    fn a_seat_has_a_pipe_of_its_own_and_the_handler_its_number() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        // The first seat is that of the loop of a host, with its pipe.
        let first = first_seat().expect("the pipe of the first seat");
        let signals = Signals::seat_for_a_thread(false).expect("a seat");
        let seat = signals.seat();
        let pipe = PIPE_OF[seat].get().expect("the seat has a pipe");
        // The signals read one end of that pipe, which is not the pipe of the first
        // seat, and the handler writes by the number of the other end.
        assert_ne!(pipe.read.as_raw_fd(), first.read.as_raw_fd());
        assert_eq!(signals.fd().as_raw_fd(), pipe.read.as_raw_fd());
        assert_eq!(
            SEAT_OF[seat].wake.load(Ordering::Acquire),
            pipe.wake.as_raw_fd()
        );
        // A thread that is woken has two bytes to read, and none once it has asked
        // what came.
        nudge(seat);
        assert_eq!(waits_in(&pipe.read), [[0, 0]]);
        nudge(seat);
        let _ = signals.came();
        assert_eq!(waits_in(&pipe.read), [[0u8; 2]; 0]);
        // What the handler writes is taken as a signal: its number, and whether a
        // process sent it.
        let number = u8::try_from(TERM).expect("the number of a signal is small");
        (&pipe.wake).write_all(&[number, 1]).expect("two bytes");
        assert_eq!(
            came_to(&signals),
            vec![Taken {
                signal: TERM,
                by_a_process: true,
                ends: true,
                told: false,
            }]
        );
        // Whichever seat the next thread is given, it reads the pipe of that seat.
        drop(signals);
        let next = Signals::seat_for_a_thread(false).expect("a seat");
        let pipe = PIPE_OF[next.seat()].get().expect("the seat has a pipe");
        assert_eq!(next.fd().as_raw_fd(), pipe.read.as_raw_fd());
    }

    #[test]
    fn a_seat_that_a_thread_gave_back_is_taken_again() {
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        // More seats than there are, a few at a time: each that is let go is the
        // next one's, with its pipe, and with nothing of the one before in it.
        let mut numbers = std::collections::BTreeSet::new();
        // The first seat is that of the loop of a host, which this test has none of.
        SEATED.fetch_max(1, Ordering::AcqRel);
        for _ in 0..30 {
            let seats: Vec<Signals> = (0..4)
                .map(|_| Signals::seat_for_a_thread(false).expect("a seat"))
                .collect();
            for signals in &seats {
                assert!(signals.seat() >= 1 && signals.seat() < SEATS);
                numbers.insert(signals.seat());
                tell(signals.seat(), TERM, true);
            }
            // A seat that was told and is taken again has nothing to take.
            drop(seats);
            let again = Signals::seat_for_a_thread(false).expect("a seat");
            assert_eq!(came_to(&again), Vec::new());
        }
        assert!(numbers.len() <= 8, "{numbers:?}");
    }

    /// A wait says which of its files are ready, those that are read and then those
    /// that are written, and one whose other end was closed is ready. With a time
    /// it ends where none is.
    #[test]
    fn a_wait_says_which_of_its_files_are_ready() {
        let (quiet, held) = io::pipe().expect("a pipe");
        let (ready, mut wrote) = io::pipe().expect("a pipe");
        wrote.write_all(b"x").expect("written");
        let reads = [quiet.as_fd(), ready.as_fd()];
        assert_eq!(wait(&reads, None), [false, true]);
        assert_eq!(
            wait_for(&reads, &[wrote.as_fd()], Some(0)),
            [false, true, true]
        );
        assert_eq!(wait(&[quiet.as_fd()], Some(1)), [false]);
        drop(held);
        assert_eq!(wait(&[quiet.as_fd()], None), [true]);
    }

    /// A wait ends where the last who wrote into a pipe has closed it, whether the pipe has a
    /// name or none, and not before. `poll` of macOS alone does not say so of one with a name.
    #[test]
    fn the_end_of_a_pipe_ends_a_wait() {
        use std::time::Instant;
        let folder = std::env::temp_dir().join(format!("cotl-ends-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("the folder is made");
        let name = folder.join("pipe");
        let made = std::process::Command::new("mkfifo").arg(&name).status();
        assert!(made.expect("mkfifo starts").success());
        let with_name = || {
            // Opened for both it waits for no other, and holds the pipe for the next one.
            let both = std::fs::File::options().read(true).write(true).open(&name);
            let both = both.expect("the pipe opens");
            let reads = std::fs::File::open(&name).expect("to read");
            let writes = std::fs::File::options().write(true).open(&name);
            drop(both);
            (reads, writes.expect("to write"))
        };
        let without = || {
            let (reads, writes) = io::pipe().expect("a pipe");
            let of = |file: std::os::fd::OwnedFd| std::fs::File::from(file);
            (of(reads.into()), of(writes.into()))
        };
        // The system of a Mac tells the end of a pipe with a name once.
        let is_told_once = cfg!(target_os = "macos");
        for ((mut reads, mut writes), again) in [(with_name(), !is_told_once), (without(), true)] {
            let (_held, _quiet) = io::pipe().expect("a pipe");
            let ready = |file: &std::fs::File, millis| wait(&[_held.as_fd(), file.as_fd()], millis);
            assert_eq!(ready(&reads, Some(0)), [false, false]);
            let before = Instant::now();
            assert_eq!(ready(&reads, Some(130)), [false, false]);
            assert!(before.elapsed() >= Duration::from_millis(130));
            writes.write_all(b"x").expect("written");
            assert_eq!(ready(&reads, None), [false, true]);
            let mut room = [0; 4];
            assert_eq!(reads.read(&mut room).expect("read"), 1);
            assert_eq!(ready(&reads, Some(0)), [false, false]);
            let closes = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                drop(writes);
            });
            assert_eq!(ready(&reads, Some(60_000)), [false, true]);
            closes.join().expect("the thread ends");
            #[cfg(target_os = "macos")]
            {
                // The host has files of such numbers where it watches many.
                may_open(4_096);
                // SAFETY: the call makes one more file of one that is open.
                let high = unsafe { libc::fcntl(reads.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 1_100) };
                assert!(high >= 1_100, "{:?}", io::Error::last_os_error());
                // SAFETY: the file was made by the call above, and nothing else has it.
                let high = unsafe { <std::fs::File as std::os::fd::FromRawFd>::from_raw_fd(high) };
                assert_eq!(ready(&high, Some(0)), [false, true]);
            }
            assert_eq!(reads.read(&mut room).expect("read"), 0);
            assert_eq!(ready(&reads, Some(0)), [false, again]);
        }
        // Each that reads a pipe without a wait comes to its end.
        let (one, writes) = with_name();
        let other = std::fs::File::open(&name).expect("to read");
        drop(writes);
        for mut file in [one, other] {
            no_wait(file.as_fd()).expect("the flag is set");
            let before = Instant::now();
            loop {
                assert!(before.elapsed() < Duration::from_secs(60), "no end");
                wait(&[file.as_fd()], Some(1_000));
                match file.read(&mut [0; 4]) {
                    Ok(0) => break,
                    Err(error) => assert_eq!(error.kind(), io::ErrorKind::WouldBlock),
                    Ok(_) => panic!("nothing was written"),
                }
            }
        }
        // A wait for what has no name is not cut into pieces.
        #[cfg(target_os = "macos")]
        for (pair, named) in [(with_name(), true), (without(), false)] {
            let asked = |events| libc::pollfd {
                fd: pair.0.as_raw_fd(),
                events,
                revents: 0,
            };
            assert_eq!(is_named_pipe(&asked(libc::POLLIN)), named);
            assert!(!is_named_pipe(&asked(libc::POLLOUT)));
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The system refuses the waits of this thread for more than one file until
    /// this goes.
    struct Refused;

    impl Refused {
        fn new() -> Self {
            REFUSES.set(true);
            Self
        }
    }

    impl Drop for Refused {
        fn drop(&mut self) {
            REFUSES.set(false);
        }
    }

    /// A wait that the system refuses goes on by itself. It looks at each file
    /// alone, and says which are ready. Where none is, it sleeps a short while and
    /// no longer than its time, and gives the caller its turn; without a time it
    /// looks again until a file is ready.
    #[test]
    fn a_wait_that_the_system_refuses_looks_at_each_file_alone() {
        use std::time::Instant;
        let (quiet, held) = io::pipe().expect("a pipe");
        let (ready, mut wrote) = io::pipe().expect("a pipe");
        let reads = [quiet.as_fd(), ready.as_fd()];
        let _refused = Refused::new();
        // Nothing is ready: a wait of a minute has slept the short while, and no
        // longer than that by much.
        let before = Instant::now();
        assert_eq!(wait(&reads, Some(60_000)), [false, false]);
        let slept = before.elapsed();
        assert!(slept >= REFUSED, "{slept:?}");
        assert!(slept < Duration::from_secs(20), "{slept:?}");
        assert_eq!(wait(&reads, Some(0)), [false, false]);
        // A file is ready: the wait says so at once, of what is written too.
        wrote.write_all(b"x").expect("written");
        assert_eq!(wait(&reads, Some(60_000)), [false, true]);
        assert_eq!(
            wait_for(&reads, &[wrote.as_fd()], None),
            [false, true, true]
        );
        // Without a time, a file that is ready later is waited for.
        let (later, other) = io::pipe().expect("a pipe");
        let closes = std::thread::spawn(move || {
            std::thread::sleep(3 * REFUSED);
            drop(held);
            other
        });
        assert_eq!(wait(&[quiet.as_fd(), later.as_fd()], None), [true, false]);
        drop(closes.join().expect("the thread ends"));
    }
}
