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

#![allow(unsafe_code)]

use std::cell::Cell;
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// The most threads that take signals: the loop of the host, and 64 that do uses
/// apart, which is the most uses that the place `run` lets go on at a time.
pub(crate) const SEATS: usize = 65;

/// What a thread that takes signals has of them.
struct Seat {
    /// The end of the pipe that the handlers write into, or -1 before there is one.
    wake: AtomicI32,
    /// The end that the thread of the seat reads, or -1 before there is one.
    read: AtomicI32,
    /// How many signals that end a run have come and were not taken by the loop of
    /// the thread yet.
    not_taken: AtomicI32,
    /// The word that a run looks at while it computes: set by a signal that ends a
    /// run, and put back by whichever takes it first, the run or the loop of its
    /// thread.
    stop: AtomicBool,
    /// The signal by which the host told the thread that the run is being ended, or
    /// 0: one that the system sent to no one, as when what read the output has gone.
    told: AtomicI32,
    /// A signal that the thread is to take as one that came, or 0: the host of a
    /// process says so when it waits no longer, and so does its end.
    pressed: AtomicI32,
}

static SEAT_OF: [Seat; SEATS] = [const {
    Seat {
        wake: AtomicI32::new(-1),
        read: AtomicI32::new(-1),
        not_taken: AtomicI32::new(0),
        stop: AtomicBool::new(false),
        told: AtomicI32::new(0),
        pressed: AtomicI32::new(0),
    }
}; SEATS];

/// How many seats have a pipe. They get one in their order, and keep it: the handler
/// writes into each of them, also into one that no thread sits on.
static SEATED: AtomicUsize = AtomicUsize::new(0);

/// The seats that a thread gave back when it ended, each with its pipe. One of them
/// is taken before a further seat is.
static FREE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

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
/// seat, the signal's number and whether a process sent it.
extern "C" fn taken(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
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
        for seat in &SEAT_OF[..seated] {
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
    let fd = SEAT_OF[seat].wake.load(Ordering::Acquire);
    if fd < 0 {
        return;
    }
    let bytes = [0u8; 2];
    // SAFETY: `write` reads the two bytes that it is given, into a pipe that is never
    // closed and does not block. A full pipe loses them: its thread has that much to
    // read, and looks at what it was handed once it has.
    unsafe {
        libc::write(fd, bytes.as_ptr().cast(), bytes.len());
    }
}

/// Tells the thread of a seat that the run is being ended, as a signal that came to
/// it would: its word is set, and its loop takes the signal with those that came.
pub(crate) fn tell(seat: usize, signal: i32) {
    let told = &SEAT_OF[seat];
    told.told.store(signal, Ordering::Release);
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
    // SAFETY: zeroes are a time, and `clock_gettime` fills the room that it is
    // given. It is one of the functions that a handler may call.
    let time = unsafe {
        let mut time: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time);
        time
    };
    (time.tv_sec as u64)
        .saturating_mul(1000)
        .saturating_add(time.tv_nsec as u64 / 1_000_000)
}

/// The signals of a thread of the host, as something to wait on. A thread has one
/// of these, and whatever of it waits for signals shares it: the hosts of the runs
/// that a host of rules has going on.
#[derive(Debug)]
pub(crate) struct Signals {
    /// The end of the pipe of the seat that is read. The pipe is open for as long as
    /// the host lives: the handlers write into it.
    read: RawFd,
    /// The seat.
    seat: usize,
    /// A byte that came without the one after it, until that comes.
    half: Cell<Option<u8>>,
}

/// A pipe for a seat: no program that is started gets it, and neither end blocks.
/// What is given is the end that is read, and the end that is written.
fn pipe() -> io::Result<(RawFd, RawFd)> {
    let mut ends = [0 as RawFd; 2];
    // Where the system makes a pipe with its flags at once, no program that another
    // thread starts meanwhile gets an end of it.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    // SAFETY: `pipe2` fills the two numbers that it is given room for.
    let made = unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) };
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    // SAFETY: `pipe` fills the two numbers that it is given room for.
    let made = unsafe { libc::pipe(ends.as_mut_ptr()) };
    if made != 0 {
        return Err(io::Error::last_os_error());
    }
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    for end in ends {
        // SAFETY: `fcntl` on a file that is open, with flags and no pointer.
        unsafe {
            libc::fcntl(end, libc::F_SETFD, libc::FD_CLOEXEC);
            let flags = libc::fcntl(end, libc::F_GETFL);
            libc::fcntl(end, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    Ok((ends[0], ends[1]))
}

impl Signals {
    /// The signals for a thread that does uses apart from the run: a seat of its
    /// own, which is given back when these signals are let go. The signals were
    /// taken by the loop of the host before. The loop takes the seat, and the thread
    /// sits down on it with [`Signals::sit`].
    pub(crate) fn seat_for_a_thread() -> io::Result<Self> {
        let free = FREE.lock().unwrap_or_else(PoisonError::into_inner).pop();
        if let Some(seat) = free {
            let signals = Self {
                read: SEAT_OF[seat].read.load(Ordering::Acquire),
                seat,
                half: Cell::new(None),
            };
            // What came for the thread that sat here before is not for the next.
            let _ = signals.came();
            return Ok(signals);
        }
        let (read, write) = pipe()?;
        let seat = SEATED.fetch_add(1, Ordering::AcqRel);
        if seat == 0 || seat >= SEATS {
            SEATED.fetch_sub(1, Ordering::AcqRel);
            // SAFETY: the two ends were made here and given to no one.
            unsafe {
                libc::close(read);
                libc::close(write);
            }
            return Err(io::Error::other("no seat is free for a thread"));
        }
        SEAT_OF[seat].read.store(read, Ordering::Release);
        SEAT_OF[seat].wake.store(write, Ordering::Release);
        Ok(Self {
            read,
            seat,
            half: Cell::new(None),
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
        // One thread at a time makes the pipe of the first seat.
        let making = FREE.lock().unwrap_or_else(PoisonError::into_inner);
        let mut read = SEAT_OF[0].read.load(Ordering::Acquire);
        if read < 0 {
            let (made, write) = pipe()?;
            read = made;
            SEAT_OF[0].read.store(read, Ordering::Release);
            SEAT_OF[0].wake.store(write, Ordering::Release);
        }
        SEATED.fetch_max(1, Ordering::AcqRel);
        drop(making);
        Ok(Self {
            read,
            seat: 0,
            half: Cell::new(None),
        })
    }

    /// Takes the signals of [`TAKEN`] from now on. A process has one set of handlers:
    /// the host takes them once, before it starts anything.
    pub(crate) fn take() -> io::Result<Self> {
        // A host that runs a second script in one process has the pipe of the first.
        let mut read = SEAT_OF[0].read.load(Ordering::Acquire);
        if read < 0 {
            let (made, write) = pipe()?;
            read = made;
            SEAT_OF[0].read.store(read, Ordering::Release);
            SEAT_OF[0].wake.store(write, Ordering::Release);
        }
        SEATED.fetch_max(1, Ordering::AcqRel);
        for signal in TAKEN {
            // SAFETY: the action is zeroed and then filled as `sigaction` reads it: a
            // handler that takes the facts of the signal, an empty mask, and calls of
            // the system that go on after the handler where they can. The handler
            // calls nothing but `write`.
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
        }
        let signals = Self {
            read,
            seat: 0,
            half: Cell::new(None),
        };
        // What came for a run before this one is not for this one.
        let _ = signals.came();
        Ok(signals)
    }

    /// The file to wait on: it can be read once a signal has come.
    pub(crate) fn fd(&self) -> BorrowedFd<'_> {
        // SAFETY: the pipe of a seat is never closed, so the number names an open
        // file for as long as anything lives.
        unsafe { BorrowedFd::borrow_raw(self.read) }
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
                    signal: told,
                    by_a_process: true,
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
            // SAFETY: `read` fills at most the room that it is given, of a file that
            // is open and does not block.
            let read = unsafe {
                libc::read(
                    self.read.as_raw_fd(),
                    bytes.as_mut_ptr().cast(),
                    bytes.len(),
                )
            };
            if read <= 0 {
                return (came, word);
            }
            for &byte in &bytes[..read as usize] {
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
    /// first seat is that of the loop of the host for as long as the process lives.
    fn drop(&mut self) {
        if self.seat != 0 {
            FREE.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(self.seat);
        }
    }
}

/// The next moment after `after` at which the clock of the wall shows an hour and a
/// minute, in the zone of the system: both moments in seconds from the start of 1970
/// in UTC. On a day whose clock passes over that time, it is the moment that the
/// system puts in its place.
pub(crate) fn next_at(hour: u32, minute: u32, after: i64) -> Option<i64> {
    let moment = libc::time_t::try_from(after).ok()?;
    // SAFETY: a `tm` of zeroes is one that the two calls may write: it holds numbers
    // and a pointer that neither reads.
    let mut now: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `localtime_r` reads the one number and fills the `tm` that it is given.
    if unsafe { libc::localtime_r(&moment, &mut now) }.is_null() {
        return None;
    }
    // Today, tomorrow, and the day after where tomorrow has no such time.
    for day in 0..3 {
        let mut at = now;
        at.tm_mday += day;
        at.tm_hour = hour as libc::c_int;
        at.tm_min = minute as libc::c_int;
        at.tm_sec = 0;
        // The system says whether the time of summer holds then.
        at.tm_isdst = -1;
        // SAFETY: `mktime` reads the `tm` and puts its numbers in their ranges.
        let made = unsafe { libc::mktime(&mut at) };
        // What the system counts a time in is narrower on some systems.
        #[allow(clippy::useless_conversion)]
        let made = i64::from(made);
        if made != -1 && made > after {
            return Some(made);
        }
    }
    None
}

/// The seconds that the clocks of the system's zone are ahead of UTC at a moment,
/// which is given in seconds from the start of 1970 in UTC. Nothing where the system
/// cannot say.
pub(crate) fn ahead_at(moment: i64) -> i32 {
    // What the system counts a time in is narrower on some systems.
    let Some(moment) = libc::time_t::try_from(moment).ok() else {
        return 0;
    };
    // SAFETY: as in `next_at`: a `tm` of zeroes, which the call fills.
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
pub(crate) fn wait(files: &[BorrowedFd<'_>], millis: Option<u64>) -> io::Result<Vec<bool>> {
    wait_for(files, &[], millis)
}

/// Makes a file one whose reads and writes do not wait: a write gives what could be
/// written at once, and an error where nothing could.
pub(crate) fn no_wait(file: BorrowedFd<'_>) -> io::Result<()> {
    // SAFETY: `fcntl` on a file that is open for as long as its borrow lives, with
    // flags and no pointer.
    let set = unsafe {
        let flags = libc::fcntl(file.as_raw_fd(), libc::F_GETFL);
        libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK)
    };
    match set {
        -1 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// As [`wait`], with files that are waited for until they can be written, or until
/// what reads them has gone. What is given says it of the files that are read, and
/// then of those that are written.
pub(crate) fn wait_for(
    reads: &[BorrowedFd<'_>],
    writes: &[BorrowedFd<'_>],
    millis: Option<u64>,
) -> io::Result<Vec<bool>> {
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
        // SAFETY: `poll` reads and writes the entries that it is given the count of,
        // and each names a file that is open for as long as its borrow lives.
        let ready = unsafe { libc::poll(asked.as_mut_ptr(), asked.len() as libc::nfds_t, timeout) };
        if ready >= 0 {
            return Ok(asked.iter().map(|file| file.revents != 0).collect());
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
        // A signal ended the call: its handler has written into the pipe, so the
        // next call returns at once, and with a time the caller looks at its clock.
        if millis.is_some() {
            return Ok(vec![false; asked.len()]);
        }
    }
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
        Sent::Taken
    } else if io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
        Sent::Refused
    } else {
        Sent::Gone
    }
}

/// Whether the system lets this host signal the process. One that has ended and is
/// not awaited may be signalled, which does nothing to it.
pub(crate) fn may_signal(pid: u32) -> bool {
    // The signal 0 sends nothing: the call says whether something could be sent.
    signal(pid, 0, false) != Sent::Refused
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
        && signal(std::process::id(), 0, false) == Sent::Taken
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_time_of_day_is_after_the_moment_and_shows_that_time() {
        // Moments of several years, at several times of the day. Half past eight is
        // passed over by no clock: the times of summer begin in the night.
        for day in [0i64, 12_345, 19_000, 20_300, 20_500] {
            for second in [0i64, 30_599, 30_600, 30_601, 86_399] {
                let after = day * 86_400 + second;
                let next = next_at(8, 30, after).expect("a next time");
                assert!(next > after, "{after}");
                // A day, and what a zone may move its clock by.
                assert!(next - after <= 86_400 + 7_200, "{after}: {next}");
                let moment = libc::time_t::try_from(next).expect("a moment of the system");
                // SAFETY: as in `next_at`: a `tm` of zeroes, which the call fills.
                let mut shown: libc::tm = unsafe { std::mem::zeroed() };
                // SAFETY: `localtime_r` reads the one number and fills the `tm`.
                assert!(!unsafe { libc::localtime_r(&moment, &mut shown) }.is_null());
                assert_eq!(
                    (shown.tm_hour, shown.tm_min, shown.tm_sec),
                    (8, 30, 0),
                    "{after}"
                );
                // And the one after it is the same time of the next day.
                let again = next_at(8, 30, next).expect("a next time");
                assert!((again - next - 86_400).abs() <= 7_200, "{after}");
            }
        }
    }

    #[test]
    fn a_seat_that_a_thread_gave_back_is_taken_again() {
        // More seats than there are, a few at a time: each that is let go is the
        // next one's, with its pipe, and with nothing of the one before in it.
        let mut numbers = std::collections::BTreeSet::new();
        // The first seat is that of the loop of a host, which this test has none of.
        SEATED.fetch_max(1, Ordering::AcqRel);
        for _ in 0..30 {
            let seats: Vec<Signals> = (0..4)
                .map(|_| Signals::seat_for_a_thread().expect("a seat"))
                .collect();
            for signals in &seats {
                assert!(signals.seat() >= 1 && signals.seat() < SEATS);
                numbers.insert(signals.seat());
                tell(signals.seat(), TERM);
            }
            // A seat that was told and is taken again has nothing to take.
            drop(seats);
            let again = Signals::seat_for_a_thread().expect("a seat");
            assert_eq!(again.came(), Vec::new());
        }
        assert!(numbers.len() <= 8, "{numbers:?}");
    }
}
