//! What the standard library has no safe call for: a socket that shares its port, the signals
//! that end the program, and the wait for many files at once.

#![allow(unsafe_code)]

use std::io;
use std::net::{SocketAddr, TcpListener};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Duration;

/// The option by which several programs share a port, so that each has its part of the
/// connections. macOS has one by that name that gives them all to one of the programs.
#[cfg(target_os = "linux")]
const SHARES: Option<i32> = Some(libc::SO_REUSEPORT);
#[cfg(target_os = "freebsd")]
const SHARES: Option<i32> = Some(libc::SO_REUSEPORT_LB);
#[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
const SHARES: Option<i32> = None;

/// Whether several programs can share a port here.
pub(crate) const MAY_SHARE: bool = SHARES.is_some();

/// How many connections the system holds until they are taken. It may hold fewer.
const WAITING: i32 = 1024;

fn done(result: i32) -> io::Result<i32> {
    match result {
        -1 => Err(io::Error::last_os_error()),
        result => Ok(result),
    }
}

/// A listener at an address, whose calls do not wait.
pub(crate) fn listen(address: SocketAddr, shares: bool) -> io::Result<TcpListener> {
    let family = match address {
        SocketAddr::V4(_) => libc::AF_INET,
        SocketAddr::V6(_) => libc::AF_INET6,
    };
    // SAFETY: the call takes three numbers.
    let socket = done(unsafe { libc::socket(family, libc::SOCK_STREAM, 0) })?;
    // SAFETY: the call gave the socket just now, and nobody else has it.
    let socket = unsafe { OwnedFd::from_raw_fd(socket) };
    let raw = socket.as_raw_fd();
    // No program that is started has it. This one starts none, and has one thread.
    // SAFETY: the calls take the socket, which is open, and numbers.
    done(unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) })?;
    // A program that has just ended may have left connections, which would keep the port.
    let options = [Some(libc::SO_REUSEADDR), SHARES.filter(|_| shares)];
    for option in options.into_iter().flatten() {
        let on: i32 = 1;
        // SAFETY: the option is a number of this size, which the call reads.
        done(unsafe {
            libc::setsockopt(
                raw,
                libc::SOL_SOCKET,
                option,
                (&raw const on).cast(),
                size_of::<i32>() as libc::socklen_t,
            )
        })?;
    }
    match address {
        SocketAddr::V4(address) => {
            // SAFETY: zeroes are an address of this family.
            let mut given: libc::sockaddr_in = unsafe { std::mem::zeroed() };
            given.sin_family = libc::AF_INET as libc::sa_family_t;
            given.sin_port = address.port().to_be();
            given.sin_addr.s_addr = u32::from_ne_bytes(address.ip().octets());
            // SAFETY: the address is of the size that is said, and the call reads it.
            done(unsafe { libc::bind(raw, (&raw const given).cast(), size_of_val(&given) as _) })?;
        }
        SocketAddr::V6(address) => {
            // SAFETY: as above.
            let mut given: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
            given.sin6_family = libc::AF_INET6 as libc::sa_family_t;
            given.sin6_port = address.port().to_be();
            given.sin6_addr.s6_addr = address.ip().octets();
            given.sin6_scope_id = address.scope_id();
            // SAFETY: as above.
            done(unsafe { libc::bind(raw, (&raw const given).cast(), size_of_val(&given) as _) })?;
        }
    }
    // SAFETY: the call takes the socket, which is open, and a number.
    done(unsafe { libc::listen(raw, WAITING) })?;
    let listener = TcpListener::from(socket);
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// From here on a read or a write of this file gives an error where it would wait.
pub(crate) fn no_wait(file: BorrowedFd<'_>) -> io::Result<()> {
    // SAFETY: the calls take a file that is open for as long as its borrow lives, and numbers.
    let flags = done(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETFL) })?;
    // SAFETY: as above.
    done(unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETFL, flags | libc::O_NONBLOCK) })?;
    Ok(())
}

/// Where the handler writes.
static TOLD: AtomicI32 = AtomicI32::new(-1);

extern "C" fn told(_: libc::c_int) {
    let kept = io::Error::last_os_error().raw_os_error().unwrap_or(0);
    let byte = 0_u8;
    // SAFETY: `write` is one of the calls that a handler may make, and reads one byte that is
    // there. Where the pipe is full, a byte waits in it already.
    unsafe { libc::write(TOLD.load(Ordering::Relaxed), (&raw const byte).cast(), 1) };
    set_error(kept);
}

/// The handler may come between a call that failed and the look at its error, which is then
/// still the one of that call.
fn set_error(error: i32) {
    // SAFETY: each system gives a pointer to the number of this thread, which is always there.
    unsafe {
        #[cfg(target_os = "linux")]
        let at = libc::__errno_location();
        #[cfg(any(target_os = "macos", target_os = "freebsd"))]
        let at = libc::__error();
        *at = error;
    }
}

/// A file that can be read once `TERM` or `INT` has come. A signal that the program was
/// started with as ignored stays ignored.
pub(crate) fn signals() -> io::Result<UnixStream> {
    let (reads, writes) = UnixStream::pair()?;
    writes.set_nonblocking(true)?;
    // It is open until the program ends, as the handler is there.
    TOLD.store(
        std::os::fd::IntoRawFd::into_raw_fd(writes),
        Ordering::Relaxed,
    );
    for signal in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: an action of zeroes is one that the call may fill.
        let mut before: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: with no new action the call fills the old one, and sets nothing.
        done(unsafe { libc::sigaction(signal, std::ptr::null(), &raw mut before) })?;
        if before.sa_sigaction == libc::SIG_IGN {
            continue;
        }
        // SAFETY: the action is zeroed and then filled as the call reads it: a handler that
        // takes the number of the signal, and an empty mask.
        done(unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = told as extern "C" fn(libc::c_int) as usize;
            action.sa_flags = libc::SA_RESTART;
            libc::sigemptyset(&raw mut action.sa_mask);
            libc::sigaction(signal, &raw const action, std::ptr::null_mut())
        })?;
    }
    Ok(reads)
}

/// What is waited for of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waits {
    pub(crate) reads: bool,
    pub(crate) writes: bool,
    /// That the other side says nothing more, for a file that is not read.
    pub(crate) end: bool,
}

/// What [`wait`] says of a file whose other side says nothing more. macOS has no word for it.
pub(crate) const END: libc::c_short = {
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        libc::POLLRDHUP
    }
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    {
        0
    }
};

/// An entry of [`wait`]: a file, and what is waited for. That it is closed at its other end is
/// told without being asked for.
pub(crate) fn entry(file: RawFd, waits: Waits) -> libc::pollfd {
    let mut events = 0;
    for (is_asked, event) in [
        (waits.reads, libc::POLLIN),
        (waits.writes, libc::POLLOUT),
        (waits.end, END),
    ] {
        events |= if is_asked { event } else { 0 };
    }
    libc::pollfd {
        fd: file,
        events,
        revents: 0,
    }
}

/// Waits until something is there of one of the files, or the time has passed. Afterwards
/// `revents` says of each what there is.
pub(crate) fn wait(files: &mut [libc::pollfd], time: Option<Duration>) -> io::Result<()> {
    let time = match time {
        // A part of a millisecond is waited out, and not asked for again and again.
        Some(time) => i32::try_from(time.as_micros().div_ceil(1000)).unwrap_or(i32::MAX),
        None => -1,
    };
    // SAFETY: the call reads and writes as many entries as it is told.
    match done(unsafe { libc::poll(files.as_mut_ptr(), files.len() as libc::nfds_t, time) }) {
        Ok(_) => Ok(()),
        // Nothing is there then. A signal has written into its file.
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
            files.iter_mut().for_each(|file| file.revents = 0);
            Ok(())
        }
        Err(error) => Err(error),
    }
}

/// Lets the program have as many files open, where the system lets it.
pub(crate) fn may_open(files: u64) {
    // SAFETY: zeroes are a limit, and the call fills it.
    let mut limit: libc::rlimit = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) } != 0 {
        return;
    }
    let wanted = libc::rlim_t::try_from(files).unwrap_or(limit.rlim_max);
    if limit.rlim_cur >= wanted {
        return;
    }
    limit.rlim_cur = wanted.min(limit.rlim_max);
    // Where it is refused, connections wait until others have ended.
    // SAFETY: the call reads the limit.
    unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) };
}
