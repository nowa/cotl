//! A connection of a client, and how far its request is.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::time::{Duration, Instant};

use cotl_http::server::{Head, Part, Reader, Reply, Wrong};

use crate::reply::Answer;
use crate::serving::from_now;
use crate::sys::Waits;
use crate::target::Target;

/// How much is read at once.
const PIECE: usize = 16 << 10;
/// How much may come of the next requests while one is answered. What is more waits in the
/// system, and where it is more than the system holds, in that of the client, which then
/// cannot say that it has gone.
const AHEAD: usize = 64 << 10;
/// What is read, and thrown away, of a request that was answered before its end: so much, for
/// so long.
const DRAINED: usize = 64 << 20;
const DRAINS: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub(crate) struct Connection {
    socket: TcpStream,
    /// The address of the client, without its port.
    pub(crate) from: String,
    reader: Reader,
    /// What came, of which the first `taken` are read.
    came: Vec<u8>,
    taken: usize,
    /// What is to be sent, of which the first `sent` are.
    says: Vec<u8>,
    sent: usize,
    pub(crate) state: State,
    /// When the state ends by itself.
    pub(crate) late_at: Instant,
}

#[derive(Debug)]
pub(crate) enum State {
    /// Between two requests, or within the head of one.
    Heads,
    /// The body of a request comes.
    Body(Box<Request>),
    /// The host has the request, as the event with this number.
    Asks(u64, Asked),
    /// The answer is sent.
    Answers { closes: bool },
    /// Nothing more is sent, and what the client still sends is for nobody. If the connection
    /// were closed while something of it is unread, the system would break it, and the client
    /// could lose the answer.
    Drains { left: usize },
}

/// A request whose head is read.
#[derive(Debug)]
pub(crate) struct Request {
    pub(crate) head: Head,
    pub(crate) target: Target,
    /// Whether its body is bytes for the rules.
    pub(crate) is_bytes: bool,
    /// The watches that have it.
    pub(crate) watches: Vec<i64>,
    pub(crate) params: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

/// What is kept of a request until its answer is there.
#[derive(Clone, Debug)]
pub(crate) struct Asked {
    pub(crate) is_head: bool,
    pub(crate) closes: bool,
    /// The request in short, for a message about its answer.
    pub(crate) said: String,
}

/// What a look at the connection gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    Some,
    /// Nothing is there now.
    Nothing,
    /// The client sends no more.
    End,
    /// The connection is broken.
    Broke,
}

impl Connection {
    pub(crate) fn new(
        socket: TcpStream,
        from: SocketAddr,
        max_head: usize,
        late_at: Instant,
    ) -> io::Result<Self> {
        socket.set_nonblocking(true)?;
        // An answer goes out at once. Where the system does not know it, it is only later.
        let _ = socket.set_nodelay(true);
        Ok(Self {
            socket,
            from: from.ip().to_canonical().to_string(),
            reader: Reader::new(max_head),
            came: Vec::new(),
            taken: 0,
            says: Vec::new(),
            sent: 0,
            state: State::Heads,
            late_at,
        })
    }

    pub(crate) fn file(&self) -> RawFd {
        self.socket.as_raw_fd()
    }

    pub(crate) fn waits(&self) -> Waits {
        let reads = match self.state {
            State::Heads | State::Body(_) | State::Drains { .. } => true,
            State::Asks(..) => self.ahead().len() < AHEAD,
            State::Answers { .. } => false,
        };
        Waits {
            reads,
            writes: self.has_to_send(),
            end: !reads && matches!(self.state, State::Asks(..)),
        }
    }

    /// What is held of the body and of the answer.
    pub(crate) fn holds(&self) -> usize {
        let body = match &self.state {
            State::Body(request) => request.body.len(),
            _ => 0,
        };
        body + self.says.len() - self.sent
    }

    /// What came and is not read.
    pub(crate) fn ahead(&self) -> &[u8] {
        &self.came[self.taken..]
    }

    /// Whether a part of a request is read, and not its end.
    pub(crate) fn is_within(&self) -> bool {
        self.reader.is_within()
    }

    /// Reads on in what came, and hands what is found there on, with the state.
    pub(crate) fn read<T>(
        &mut self,
        with: impl FnOnce(Result<Part<'_>, Wrong>, &mut State) -> T,
    ) -> T {
        let (count, found) = match self.reader.read(&self.came[self.taken..]) {
            Ok((count, part)) => (count, Ok(part)),
            Err(wrong) => (0, Err(wrong)),
        };
        let given = with(found, &mut self.state);
        self.takes(count);
        given
    }

    /// Takes note that so much of it is read.
    pub(crate) fn takes(&mut self, count: usize) {
        self.taken += count;
        if self.taken == self.came.len() {
            self.came.clear();
            self.taken = 0;
        }
    }

    /// Reads what the client has sent, once.
    pub(crate) fn receive(&mut self) -> Came {
        self.came.drain(..self.taken);
        self.taken = 0;
        let before = self.came.len();
        self.came.resize(before + PIECE, 0);
        loop {
            let read = self.socket.read(&mut self.came[before..]);
            let count = match &read {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Ok(count) => *count,
                Err(_) => 0,
            };
            self.came.truncate(before + count);
            return match read {
                Ok(0) => Came::End,
                Ok(_) => Came::Some,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => Came::Nothing,
                Err(_) => Came::Broke,
            };
        }
    }

    pub(crate) fn has_to_send(&self) -> bool {
        self.sent < self.says.len()
    }

    /// Puts bytes behind what is to be sent.
    pub(crate) fn say(&mut self, bytes: &[u8]) {
        self.says.extend_from_slice(bytes);
    }

    /// Sends what the client takes now. It gives how many bytes those were.
    pub(crate) fn send(&mut self) -> io::Result<usize> {
        let before = self.sent;
        while self.has_to_send() {
            match self.socket.write(&self.says[self.sent..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        let count = self.sent - before;
        if !self.has_to_send() {
            // The memory of a long answer is not kept for the next.
            (self.says, self.sent) = (Vec::new(), 0);
        }
        Ok(count)
    }

    /// Answers the request. An answer to `HEAD` has the head of the one to `GET` alone.
    pub(crate) fn answer(&mut self, answer: &Answer, is_head: bool, closes: bool, now: u64) {
        let headers = answer.headers.iter();
        let headers: Vec<(&str, &str)> = headers
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let reply = Reply {
            status: answer.status,
            headers: &headers,
            length: answer.body.len() as u64,
            now,
            closes,
        };
        // Every header was looked at before.
        let Ok(head) = reply.head() else {
            self.state = State::Drains { left: 0 };
            return;
        };
        self.say(&head);
        if !is_head {
            self.say(&answer.body);
        }
        self.state = State::Answers { closes };
    }

    /// Says that nothing more comes, and reads on for a time.
    pub(crate) fn drains(&mut self) -> io::Result<()> {
        self.socket.shutdown(Shutdown::Write)?;
        self.takes(self.ahead().len());
        self.state = State::Drains { left: DRAINED };
        self.late_at = from_now(DRAINS);
        Ok(())
    }
}
