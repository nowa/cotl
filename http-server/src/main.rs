//! `cotl-http-server`, which takes requests of HTTP for `cotl serve` (RFC 0019): each request
//! is an event, and a rule of a file of cotl answers it.
//!
//! It runs on one thread, as the rules do. A connection has a bound for everything that it may
//! send and for every time that it may take.

// `unsafe` is in the module `sys` alone, which says why each block is sound.
#![deny(unsafe_code)]

mod connection;
mod host;
mod options;
mod reply;
mod routes;
mod serving;
mod sys;
mod target;

use std::io::Write;
use std::process::ExitCode;

use options::Asked;

/// The pack, which `--pack` prints.
const PACK: &str = include_str!("../pack.json");

fn main() -> ExitCode {
    let print = |text: &str| {
        // Where nobody reads on, as behind `head -1`, nothing is lost.
        let _ = std::io::stdout().write_all(text.as_bytes());
        ExitCode::SUCCESS
    };
    let why = match options::read(std::env::args_os().skip(1)) {
        Ok(Asked::Help) => return print(options::HELP),
        Ok(Asked::Version) => {
            return print(&format!("cotl-http-server {}\n", env!("CARGO_PKG_VERSION")));
        }
        Ok(Asked::Pack) => return print(PACK),
        Ok(Asked::Serve(options)) => match serving::serve(options) {
            Ok(status) => return status,
            Err(why) => why,
        },
        Err(why) => why,
    };
    serving::tell(&why);
    ExitCode::from(2)
}
