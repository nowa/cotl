//! A connection to a host, and those that are kept for the next request.

use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::fd::{AsFd, BorrowedFd};

use super::Session;
use super::proxy::Proxy;
use crate::sys;

/// Where a connection leads. It is used again for the same alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Way {
    pub(super) is_secure: bool,
    /// In small letters.
    pub(super) host: String,
    pub(super) port: u16,
    pub(super) proxy: Option<Proxy>,
}

/// A connection, whose reads and writes do not wait.
#[derive(Debug)]
pub(super) struct Connection {
    socket: TcpStream,
    session: Option<Session>,
}

impl Connection {
    pub(super) fn of(socket: TcpStream) -> Self {
        // A head and a small body go out at once. Where the system does not know it, they
        // are only later.
        let _ = socket.set_nodelay(true);
        Self {
            socket,
            session: None,
        }
    }

    /// From here on TLS is spoken with this host.
    pub(super) fn secure(&mut self, host: &str) -> Result<(), String> {
        self.session = Some(Session::begin(host)?);
        Ok(())
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match &mut self.session {
            Some(session) => session.write(&self.socket, bytes),
            None => (&self.socket).write(bytes),
        }
    }

    /// Sends what TLS holds back.
    pub(super) fn flush(&mut self) -> io::Result<()> {
        match &mut self.session {
            Some(session) => session.flush(&self.socket),
            None => Ok(()),
        }
    }

    pub(super) fn holds_back(&self) -> bool {
        self.session.as_ref().is_some_and(Session::holds_back)
    }

    pub(super) fn read(&mut self, room: &mut [u8]) -> io::Result<usize> {
        match &mut self.session {
            Some(session) => session.read(&self.socket, room),
            None => (&self.socket).read(room),
        }
    }

    pub(super) fn file(&self) -> BorrowedFd<'_> {
        self.socket.as_fd()
    }

    /// Whether it may still be used: the other side has not closed it, and has said nothing
    /// that nobody asked for. In TLS the host may have sent what a later handshake needs.
    fn is_at_rest(&mut self) -> bool {
        if !sys::wait(&[self.socket.as_fd()], Some(0))[0] {
            return true;
        }
        let waits = |error: &io::Error| error.kind() == io::ErrorKind::WouldBlock;
        self.session.is_some() && self.read(&mut [0]).is_err_and(|error| waits(&error))
    }
}

/// The most connections that a thread keeps.
const KEPT: usize = 16;

thread_local! {
    /// Those that are kept, the one that was used last at the end.
    static KEEPS: RefCell<Vec<(Way, Connection)>> = const { RefCell::new(Vec::new()) };
}

/// A connection of this way that is at rest, where one is kept.
pub(super) fn kept(way: &Way) -> Option<Connection> {
    KEEPS.with_borrow_mut(|keeps| {
        while let Some(at) = keeps.iter().rposition(|(kept, _)| kept == way) {
            let (_, mut connection) = keeps.remove(at);
            if connection.is_at_rest() {
                return Some(connection);
            }
        }
        None
    })
}

/// Keeps a connection for the next request.
pub(super) fn keep(way: Way, connection: Connection) {
    KEEPS.with_borrow_mut(|keeps| {
        // One that the other side has closed is not kept in the place of another.
        keeps.retain_mut(|(_, kept)| kept.is_at_rest());
        if keeps.len() >= KEPT {
            keeps.remove(0);
        }
        keeps.push((way, connection));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn way(port: u16) -> Way {
        Way {
            is_secure: false,
            host: "host".to_owned(),
            port,
            proxy: None,
        }
    }

    #[test]
    fn the_connections_that_were_used_last_are_kept() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("its address");
        let mut others = Vec::new();
        for port in 0..=KEPT as u16 {
            let socket = TcpStream::connect(address).expect("a connection");
            others.push(listener.accept().expect("its other end").0);
            keep(way(port), Connection::of(socket));
        }
        assert!(kept(&way(0)).is_none());
        assert!((1..=KEPT as u16).all(|port| kept(&way(port)).is_some()));
        // Each was given away.
        assert!(kept(&way(1)).is_none());
    }
}
