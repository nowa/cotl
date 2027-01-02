//! In place of TLS where the crate is built without its feature `tls`.

use std::io;
use std::net::TcpStream;

/// There is none.
#[derive(Debug)]
pub(super) enum Session {}

impl Session {
    pub(super) fn begin(host: &str) -> Result<Self, String> {
        Err(format!("{host}: this host is built without TLS"))
    }

    pub(super) fn write(&mut self, _: &TcpStream, _: &[u8]) -> io::Result<usize> {
        match *self {}
    }

    pub(super) fn flush(&mut self, _: &TcpStream) -> io::Result<()> {
        match *self {}
    }

    pub(super) fn holds_back(&self) -> bool {
        match *self {}
    }

    pub(super) fn read(&mut self, _: &TcpStream, _: &mut [u8]) -> io::Result<usize> {
        match *self {}
    }
}

pub(super) fn why(_: &io::Error) -> Option<String> {
    None
}
