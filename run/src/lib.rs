//! `cotl run`, a host of cotl for everyday scripts (RFC 0018), and `cotl serve`, a
//! host of cotl for rules (RFC 0019), which does the steps of a run as the first does.
//!
//! The place `run` and its packs are data: [`PLACE`], and the packs [`FILES`],
//! [`PROC`], [`OUT`] and [`SCRIPT`] beside the standard ones, which [`host`] puts
//! together. [`words`] is the way from a command line to the arguments of a script,
//! with the usage, and [`run`] runs a script to its end and gives its status.
//! [`serve`] stays and sets off the rules of files, at the place [`SERVE`].

// `unsafe` is in the module `sys` alone, which says why each block is sound.
#![deny(unsafe_code)]

mod apart;
mod files;
mod lines;
mod place;
mod processes;
mod programs;
mod protocol;
mod rules;
mod script;
mod started;
mod state;
mod sys;
mod tables;
mod told;
mod wire;
pub mod words;

pub use place::{Named, OF_RUN, OF_SERVE, Told, agreed, no_such_place};
pub use rules::{Fed, SERVE, Serve, fed, host_of_rules, lines_pack, serve};
pub use script::{Disk, Options, Parallel, WRITTEN, run, serve_process, shown};

use cotl_core::{Host, Pack, Place};

/// The place `run`, as JSON.
pub const PLACE: &str = include_str!("../place.json");
/// The pack `files`, as JSON: what this host adds to the standard pack `file`.
pub const FILES: &str = include_str!("../packs/files.json");
/// The pack `proc`, as JSON.
pub const PROC: &str = include_str!("../packs/proc.json");
/// The pack `out`, as JSON.
pub const OUT: &str = include_str!("../packs/out.json");
/// The pack `script`, as JSON.
pub const SCRIPT: &str = include_str!("../packs/script.json");

/// The packs of this host: the standard ones, and its own four. No start reads the
/// JSON of the four, nor that of the place `run`: the build script of this crate did,
/// and wrote down the Rust that makes what it found (`build.rs`).
pub fn packs() -> Vec<Pack> {
    let mut packs = cotl_std::packs();
    packs.extend(packs_ready());
    packs
}

/// The place `run` with the packs of this host.
pub fn host() -> Host {
    Host::new(place_ready(), packs()).expect("the packs of this crate fit its place")
}

include!(concat!(env!("OUT_DIR"), "/ready.rs"));

/// A place that is written in a file, as JSON, with the packs of this host. It may
/// have less than the place `run` and nothing more: this host does what `run` says,
/// and a place that is written is a way to let a script do less.
pub fn host_at(place: &str) -> Result<Host, String> {
    let place = Place::from_json(place).map_err(|error| error.to_string())?;
    let host = Host::new(place, packs()).map_err(|error| error.to_string())?;
    let more = host.more_than(&crate::host());
    if more.is_empty() {
        Ok(host)
    } else {
        Err(format!(
            "the place has more than the place `run`: {}",
            more.join("; ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_held_ready_is_what_its_json_is_read_as() {
        let ready = packs_ready();
        assert_eq!(ready.len(), 4);
        for (ready, text) in ready.iter().zip([FILES, PROC, OUT, SCRIPT]) {
            let read = Pack::from_json(text).expect("a pack of this crate is read");
            assert!(
                *ready == read,
                "the pack `{}` is not what its JSON is read as",
                read.name()
            );
        }
        let read = Place::from_json(PLACE).expect("the place of this crate is read");
        assert!(
            place_ready() == read,
            "the place `run` is not what its JSON is read as"
        );
    }

    #[test]
    fn the_place_is_the_one_of_the_specification() {
        let host = host();
        let lines = host.described_json();
        assert_eq!(
            lines[0],
            r#"{"kind": "place", "place": "run", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"], "versions": {"clock": 0, "env": 0, "file": 0, "files": 0, "proc": 0, "out": 0, "script": 0}, "only": ["clock.now", "env", "file.*", "proc.*", "out.*", "script.*"], "keeps": false, "parallel": 64, "limits": {"text": 67108864, "file": 1048576, "list": 1000000, "depth": 64}}"#
        );
        let names = |kind: &str| -> Vec<String> {
            lines
                .iter()
                .filter(|line| line.starts_with(&format!("{{\"kind\": \"{kind}\"")))
                .map(|line| line.split('"').nth(11).unwrap().to_owned())
                .collect()
        };
        // The names of RFC 0018, and of RFC 0017 for the standard packs. The events of
        // the clock are not mounted: the place takes no rule.
        assert_eq!(
            names("fact"),
            [
                "clock.now",
                "env",
                "file.exists",
                "file.read",
                "file.list",
                "file.is_dir",
                "file.stat",
                "file.glob",
                "file.lines",
                "file.sha256",
                "proc.which",
                "proc.lines",
                "script.path",
                "script.dir",
                "script.cwd",
                "script.os",
                "script.arch",
                "script.terminal",
                "script.input",
                "script.lines",
            ]
        );
        assert_eq!(
            names("action"),
            [
                "file.write",
                "file.copy",
                "file.move",
                "file.remove",
                "file.mkdir",
                "file.temp",
                "proc.run",
                "proc.read",
                "proc.start",
                "proc.wait",
                "proc.stop",
                "out.print",
                "out.error",
                "script.fail",
            ]
        );
        assert!(names("event").is_empty());
    }

    #[test]
    fn every_entry_says_what_it_is_for() {
        // What `cotl describe place` prints is what a person and an agent write a
        // script from: each entry and each parameter has its description.
        for pack in packs() {
            let text = match pack.name() {
                "clock" => cotl_std::CLOCK,
                "env" => cotl_std::ENV,
                "file" => cotl_std::FILE,
                "files" => FILES,
                "proc" => PROC,
                "out" => OUT,
                "script" => SCRIPT,
                other => panic!("an unknown pack {other}"),
            };
            let entries = text.matches("\"name\": \"").count();
            let described = text.matches("\"description\": \"").count();
            assert!(described >= entries, "{}", pack.name());
        }
        let told = host().described().join("\n");
        for line in told.lines() {
            // A parameter's line: its name, what it takes, and then its description.
            if line.starts_with("    ") && line.contains(": ") && !line.starts_with("    effect: ")
            {
                let head = line.trim_start().split(": ").next().unwrap();
                let is_param = head
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c == '?');
                if is_param
                    && !matches!(
                        head,
                        "level"
                            | "packs"
                            | "only"
                            | "units"
                            | "calls"
                            | "parallel"
                            | "keeps"
                            | "limits"
                            | "gives"
                    )
                {
                    assert!(line.contains(". "), "no description: {line}");
                }
            }
        }
    }
}
