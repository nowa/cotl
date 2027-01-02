//! Where a request goes: the addresses of a name, and the first of them that answers.
//!
//! The system looks a name up in a call that waits, and has no other one. So a thread does
//! it, and the loop of the host goes on meanwhile. Everything behind it is done by the loop.

use std::collections::VecDeque;
use std::io::{self, PipeReader, PipeWriter};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::fd::{AsFd, BorrowedFd};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use crate::sys;

/// How long an address may take before the next one is tried beside it, as RFC 8305 has it.
const NEXT: Duration = Duration::from_millis(250);

/// The addresses of a name, which a thread asks the system for.
#[derive(Debug)]
pub(super) struct Lookup {
    said: Receiver<io::Result<Vec<SocketAddr>>>,
    /// It has ended once the thread has said them.
    ended: PipeReader,
}

impl Lookup {
    pub(super) fn begin(host: &str, port: u16) -> io::Result<Self> {
        let (ended, ends): (PipeReader, PipeWriter) = io::pipe()?;
        let (says, said) = channel();
        let host = host.to_owned();
        std::thread::Builder::new()
            .name("the address of a host".to_owned())
            .spawn(move || {
                let found = (host.as_str(), port).to_socket_addrs();
                // A step that was late does not take them any more.
                let _ = says.send(found.map(Iterator::collect));
                drop(ends);
            })?;
        Ok(Self { said, ended })
    }

    /// What the thread said, once it has.
    pub(super) fn taken(&mut self) -> Option<io::Result<Vec<SocketAddr>>> {
        match self.said.try_recv() {
            Ok(said) => Some(said),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(io::Error::other("nothing was said"))),
        }
    }

    /// The file to wait on until then.
    pub(super) fn file(&self) -> BorrowedFd<'_> {
        self.ended.as_fd()
    }
}

/// The address that a host is itself, where it is one.
pub(super) fn itself(host: &str) -> Option<IpAddr> {
    let inside = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'));
    inside.unwrap_or(host).parse().ok()
}

/// The addresses of one host, of which the first that takes a connection is kept.
#[derive(Debug)]
pub(super) struct Connecting {
    left: VecDeque<SocketAddr>,
    trying: Vec<TcpStream>,
    /// When the next is tried beside those.
    next_at: Instant,
    why: Option<io::Error>,
}

impl Connecting {
    pub(super) fn begin(addresses: Vec<SocketAddr>, now: Instant) -> Self {
        Self {
            left: in_turns(addresses),
            trying: Vec::new(),
            next_at: now,
            why: None,
        }
    }

    /// The connection, once one is there, or why there is none.
    pub(super) fn turn(&mut self, now: Instant) -> Option<io::Result<TcpStream>> {
        let mut at = 0;
        while let Some(socket) = self.trying.get(at) {
            let error = match socket.take_error() {
                Ok(None) if socket.peer_addr().is_ok() => return Some(Ok(self.trying.remove(at))),
                Ok(None) => {
                    at += 1;
                    continue;
                }
                Ok(Some(error)) | Err(error) => error,
            };
            self.trying.remove(at);
            self.failed(error);
        }
        while self.trying.is_empty() || now >= self.next_at {
            let Some(address) = self.left.pop_front() else {
                break;
            };
            match sys::connects(&address) {
                Ok(socket) => {
                    self.trying.push(socket);
                    self.next_at = now + NEXT;
                }
                Err(error) => self.failed(error),
            }
        }
        if !self.trying.is_empty() {
            return None;
        }
        let none = || io::Error::new(io::ErrorKind::NotFound, "no address");
        Some(Err(self.why.take().unwrap_or_else(none)))
    }

    /// The first failure is that of the address which the system puts first.
    fn failed(&mut self, error: io::Error) {
        self.why.get_or_insert(error);
    }

    /// Those that say by being ready to be written that they are there, or are not.
    pub(super) fn files(&self) -> impl Iterator<Item = BorrowedFd<'_>> {
        self.trying.iter().map(AsFd::as_fd)
    }

    pub(super) fn due(&self) -> Option<Instant> {
        (!self.left.is_empty()).then_some(self.next_at)
    }
}

/// The addresses in the order of the system, but those of the two kinds by turns: where one
/// of the two leads nowhere, the other is tried at once behind it.
fn in_turns(addresses: Vec<SocketAddr>) -> VecDeque<SocketAddr> {
    let first_is_six = addresses.first().is_some_and(SocketAddr::is_ipv6);
    let (first, second): (Vec<_>, Vec<_>) = addresses
        .into_iter()
        .partition(|address| address.is_ipv6() == first_is_six);
    let mut all = VecDeque::new();
    let (mut first, mut second) = (first.into_iter(), second.into_iter());
    loop {
        let (one, other) = (first.next(), second.next());
        if one.is_none() && other.is_none() {
            return all;
        }
        all.extend(one);
        all.extend(other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::fd::OwnedFd;

    fn waited(connecting: &mut Connecting) -> io::Result<TcpStream> {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            let now = Instant::now();
            assert!(now < until, "no address took a connection, and none failed");
            if let Some(ended) = connecting.turn(now) {
                return ended;
            }
            let files: Vec<BorrowedFd<'_>> = connecting.files().collect();
            sys::wait_for(&[], &files, Some(50));
        }
    }

    #[test]
    fn the_two_kinds_of_addresses_take_turns() {
        let of = |text: &str| text.parse::<SocketAddr>().expect("an address");
        let (a, b, c) = (of("[::1]:1"), of("[::2]:1"), of("[::3]:1"));
        let (d, e) = (of("127.0.0.1:1"), of("127.0.0.2:1"));
        assert_eq!(in_turns(vec![a, b, c, d, e]), [a, d, b, e, c]);
        assert_eq!(in_turns(vec![d, a]), [d, a]);
        assert!(in_turns(Vec::new()).is_empty());
    }

    #[test]
    fn the_first_address_that_takes_a_connection_is_kept() {
        let there = TcpListener::bind("127.0.0.1:0").expect("a port");
        let there = (there.local_addr().expect("its address"), there);
        let gone = TcpListener::bind("127.0.0.1:0").and_then(|gone| gone.local_addr());
        let gone = gone.expect("a port that nobody has any more");
        let mut both = Connecting::begin(vec![gone, there.0], Instant::now());
        let socket = waited(&mut both).expect("a connection");
        assert_eq!(socket.peer_addr().expect("its other end"), there.0);
        let mut none = Connecting::begin(vec![gone], Instant::now());
        let refused = waited(&mut none).expect_err("nobody listens");
        assert_eq!(refused.kind(), io::ErrorKind::ConnectionRefused);
        let mut nothing = Connecting::begin(Vec::new(), Instant::now());
        assert_eq!(
            waited(&mut nothing).expect_err("no address").kind(),
            io::ErrorKind::NotFound
        );
    }

    /// A socket that waits for others is not connected, and never will be.
    #[test]
    fn an_address_that_does_not_answer_has_the_next_one_beside_it() {
        let there = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = there.local_addr().expect("its address");
        let silent = TcpListener::bind("127.0.0.1:0").expect("a port");
        let now = Instant::now();
        let mut three = Connecting::begin(vec![address; 2], now);
        three.trying.push(TcpStream::from(OwnedFd::from(silent)));
        three.next_at = now + NEXT;
        assert!(three.turn(now).is_none());
        assert_eq!((three.trying.len(), three.due()), (1, Some(now + NEXT)));
        let later = now + NEXT;
        assert!(three.turn(later).is_none());
        assert_eq!((three.trying.len(), three.due()), (2, Some(later + NEXT)));
        let socket = waited(&mut three).expect("a connection");
        assert_eq!(socket.peer_addr().expect("its other end"), address);
    }

    #[test]
    fn the_failure_of_the_first_address_is_told() {
        let mut two = Connecting::begin(Vec::new(), Instant::now());
        two.failed(io::ErrorKind::ConnectionRefused.into());
        two.failed(io::ErrorKind::TimedOut.into());
        let told = waited(&mut two).expect_err("no address is left");
        assert_eq!(told.kind(), io::ErrorKind::ConnectionRefused);
    }

    #[test]
    fn a_host_that_is_an_address_is_not_looked_up() {
        assert_eq!(itself("127.0.0.1"), "127.0.0.1".parse().ok());
        assert_eq!(itself("[::1]"), "::1".parse().ok());
        for name in ["localhost", "127.1", "[localhost]", "1.2.3.4.example"] {
            assert_eq!(itself(name), None, "{name}");
        }
    }
}
