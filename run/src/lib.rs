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
#![warn(missing_docs)]

mod apart;
mod asked_streams;
mod asks;
mod changes;
mod files;
mod http;
mod kin;
mod lines;
mod messages;
mod pack_programs;
mod place;
mod processes;
mod programs;
mod protocol;
mod read;
mod recording;
mod replay;
mod rules;
mod rules_apart;
mod rules_recording;
mod script;
mod started;
mod state;
mod step_files;
mod sys;
mod tables;
mod told;
mod wire;
pub mod words;

pub use files::{folder_of_file, path_from};
pub use place::{
    BROUGHT, Named, NamedBy, OF_RUN, OF_SERVE, PlaceError, Told, agreed, brings_packs,
    no_such_place, part_of_pack,
};
pub use read::{NotRead, READ, text_of, text_within};
pub use recording::{alike, failure_of as recorded_failure, is_free, recorded};
pub use rules::{
    Fed, FedError, SERVE, Serve, fed, host_of_rules, host_of_rules_named, lines_pack, serve,
};
pub use rules_recording::{RECORDING, Zones, use_of};
pub use script::{
    Disk, GivenText, Options, Parallel, RunMode, WRITTEN, run, run_and_exit, serve_process, shown,
    shown_fixed,
};

use cotl_core::{DataError, Host, Pack, Place};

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
/// The pack `ask`, as JSON: questions to the person at the terminal.
pub const ASK: &str = include_str!("../packs/ask.json");

/// The pack `http`, as JSON: requests to other machines.
pub const HTTP: &str = include_str!("../packs/http.json");

/// The packs of this host: the standard ones, and its own six. No start reads their JSON:
/// the build script of this crate did, and wrote down the Rust that makes what it found
/// (`build.rs`).
pub fn packs() -> Vec<Pack> {
    packs_ready()
}

/// The packs of this host that came after 0.1.0.
const LATER: [&str; 2] = ["ask", "http"];
/// The names that packs of 0.1.0 gained after it.
const LATER_NAMES: [&str; 9] = [
    "env.names",
    changes::CHANGED,
    "file.bytes",
    "file.hmac_sha256",
    "proc.bytes",
    "proc.wait_pid",
    "out.write",
    "script.bytes",
    "script.here",
];

/// The packs of this host for a place that has given ones beside them, and the place.
///
/// A name that this host gained after 0.1.0 was anybody's before, and what was read then is
/// read still: a later pack is left out where a given one has its name or one of its names.
/// In a place that a person wrote, `is_ours` is false, and the name of the pack alone counts:
/// the place lists the packs that the person means.
/// A name that an earlier pack gained is taken out of it at any place, since a place that lists
/// that pack may be as old as the pack.
pub(crate) fn packs_beside(place: Place, given: &[Pack], is_ours: bool) -> (Place, Vec<Pack>) {
    let (mut place, mut packs) = (place, packs());
    if given.is_empty() {
        return (place, packs);
    }
    for later in LATER {
        let Some(at) = packs.iter().position(|pack| pack.name() == later) else {
            continue;
        };
        let why = given.iter().find_map(|given| {
            let name = given.name();
            if name == later {
                return Some(format!("the pack `{later}` here is the one that was given"));
            }
            let shared = is_ours.then(|| cotl_core::tools::shared_name(&packs[at], given));
            let shared = shared.flatten()?;
            Some(format!(
                "the pack `{later}` of this host is left out: the pack `{name}`, which was given, has `{shared}` as well"
            ))
        });
        if let Some(why) = why {
            let ours = packs.remove(at);
            if is_ours {
                place = cotl_core::tools::without_pack(place, &ours, &why);
            }
        }
    }
    for name in LATER_NAMES {
        if given
            .iter()
            .any(|given| cotl_core::tools::has_name(given, name))
        {
            for pack in &mut packs {
                cotl_core::tools::without_name(pack, name);
            }
        }
    }
    (place, packs)
}

/// The place `run` with the packs of this host. It makes of a pack only what is asked for, so
/// what a pack holds and a script does not use is no work at a start.
pub fn host() -> Host {
    cotl_core::ready::host(&BUILT).with_head_rule(words::unfit_heads)
}

include!(concat!(env!("OUT_DIR"), "/ready.rs"));

/// Reads the pack of a program with which the host speaks in JSON, as that of a source of
/// events, from its JSON.
///
/// # Errors
///
/// The text is no pack, or a place in it takes both a text and bytes, which the program
/// could not tell apart.
pub fn pack_of_source(text: &str) -> Result<Pack, DataError> {
    let pack = Pack::from_json(text)?;
    pack.for_wire()?;
    Ok(pack)
}

/// Reads the pack of a program that does its actions for a script, from its JSON.
///
/// # Errors
///
/// Those of [`pack_of_source`], the pack names no program, or its program is a path from a
/// folder that nothing says.
pub fn pack_of_program(text: &str) -> Result<Pack, DataError> {
    let pack = pack_of_source(text)?;
    let wrong = |at: &str, message: String| Err(DataError::new(at, message));
    let Some(program) = pack.program() else {
        let message = format!(
            "the pack `{}` names no `program`, and nothing here would do its actions",
            pack.name()
        );
        return wrong("", message);
    };
    let first = &program[0];
    if first.contains('/') && !["/", "./", "../"].iter().any(|of| first.starts_with(of)) {
        let message = format!(
            "`{first}` is a path from no folder: `./{first}` is one from the folder of this file, and a name without `/` is looked for in `PATH`"
        );
        return wrong("program[0]", message);
    }
    Ok(pack)
}

/// A place that is written in a file, as JSON, with the packs of this host. It may
/// have less than the place `run` and nothing more: this host does what `run` says,
/// and a place that is written is a way to let a script do less.
///
/// # Errors
///
/// The text is no place, the place does not go with the packs of this host, or it
/// has more than the place `run`.
pub fn host_at(place: &str) -> Result<Host, PlaceError> {
    host_with(Some(place), &[])
}

/// The place `run`, or one that is written and has less, with the packs of this host
/// and beside them packs whose actions a program does, as [`pack_of_program`] reads
/// one (RFC 0018, "Packs from a program"). Of these only the actions are mounted, and
/// the place may have less than `run` with the same packs.
///
/// # Errors
///
/// As [`host_at`] has them. Two packs that have one name, or that have a name in
/// common, are an error of the data as well, but that a pack which this host gained after
/// 0.1.0 gives way to a given one.
pub fn host_with(place: Option<&str>, beside: &[Pack]) -> Result<Host, PlaceError> {
    host_named(place, beside, NamedBy::File)
}

/// [`host_with`], with the limits that the place may have by who names its file (RFC 0018,
/// "The place").
///
/// # Errors
///
/// As [`host_with`] has them.
pub fn host_named(place: Option<&str>, beside: &[Pack], by: NamedBy) -> Result<Host, PlaceError> {
    let with = |place: Place, is_ours: bool| {
        let (place, mut packs) = packs_beside(place, beside, is_ours);
        // A script sets nothing off. A place that lists the pack `files` may have been written
        // before the pack had this event, and has with it what a script has.
        for pack in &mut packs {
            cotl_core::tools::without_name(pack, changes::CHANGED);
        }
        let place = beside.iter().fold(place, cotl_core::tools::with_program);
        packs.extend(beside.iter().cloned());
        let host = Host::new(place, packs)?;
        Ok::<_, PlaceError>(host.with_head_rule(words::unfit_heads))
    };
    let Some(place) = place else {
        // The usual script: nothing is made that it does not name.
        if beside.is_empty() {
            return Ok(host());
        }
        return with(place_ready(), true);
    };
    let place = Place::from_json(place)?;
    let widest = by.widest(place_ready(), &place);
    let host = with(place, false)?;
    let more = cotl_core::tools::more_than(&host, &with(widest, true)?);
    if more.is_empty() {
        Ok(host)
    } else {
        Err(PlaceError::MoreThanRun(more))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_that_is_written_is_told_why_it_is_none_of_this_host() {
        // A place with less than `run` is taken.
        assert!(host_at(r#"{"place": "quiet", "level": 3, "packs": ["out", "file"]}"#).is_ok());
        // So is one with each pack that has no event of 0.1.0, as it was then.
        for only in ["", r#", "only": ["file.*"]"#] {
            let whole = format!(
                r#"{{"place": "whole", "level": 3, "packs": ["env", "file", "files", "proc", "out", "script"]{only}}}"#
            );
            let host = host_at(&whole).expect("a place with less than `run`");
            assert!(host.event_named(changes::CHANGED).is_none());
        }
        // What is no place, and a place of a pack that this host has not: an error
        // of the data, which this error says as it stands and has nothing under.
        for text in ["{", r#"{"place": "odd", "level": 1, "packs": ["nothing"]}"#] {
            let why = host_at(text).expect_err("no place of this host");
            let PlaceError::Data(data) = &why else {
                panic!("{why:?}");
            };
            assert_eq!(why.to_string(), data.to_string());
            assert!(std::error::Error::source(&why).is_none());
        }
        // A place with more than `run` is told each thing that it has more.
        let more = r#"{"place": "more", "level": 3, "packs": ["out", "file"], "keeps": true}"#;
        let why = host_at(more).expect_err("a place that keeps");
        assert_eq!(why, PlaceError::MoreThanRun(vec!["it keeps".to_owned()]));
        assert_eq!(
            why.to_string(),
            "the place has more than the place `run`: it keeps"
        );
    }

    #[test]
    fn what_is_held_ready_is_what_its_json_is_read_as() {
        let read = |text| Pack::from_json(text).expect("a pack of this host is read");
        let packs = [cotl_std::CLOCK, cotl_std::ENV, cotl_std::FILE];
        let packs = packs
            .into_iter()
            .chain([FILES, PROC, OUT, SCRIPT, ASK, HTTP]);
        let packs: Vec<Pack> = packs.map(read).collect();
        assert!(packs_ready() == packs);
        let place = Place::from_json(PLACE).expect("the place of this crate is read");
        let given = Host::new(place, packs).expect("they go with the place");
        assert_eq!(cotl_core::ready::differs(&host(), &given), None);
    }

    /// No use of a script is listed as one of which it is not known what it does.
    #[test]
    fn each_action_says_what_it_does() {
        for pack in packs() {
            assert_eq!(pack.without_effect(), [""; 0], "{}", pack.name());
        }
    }

    #[test]
    fn the_place_is_the_one_of_the_specification() {
        let host = host();
        let lines = host.described_json();
        assert_eq!(
            lines[0],
            r#"{"kind": "place", "place": "run", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script", "ask", "http"], "versions": {"clock": 0, "env": 0, "file": 0, "files": 0, "proc": 0, "out": 0, "script": 0, "ask": 0, "http": 0}, "only": ["clock.now", "env", "env.names", "file.exists", "file.read", "file.list", "file.is_dir", "file.stat", "file.glob", "file.lines", "file.bytes", "file.sha256", "file.hmac_sha256", "file.write", "file.copy", "file.move", "file.remove", "file.mkdir", "file.temp", "proc.*", "out.*", "script.*", "ask.*", "http.*"], "keeps": false, "parallel": 64, "limits": {"text": 67108864, "file": 1048576, "list": 1000000, "depth": 64}}"#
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
                "env.names",
                "file.exists",
                "file.read",
                "file.list",
                "file.is_dir",
                "file.stat",
                "file.glob",
                "file.lines",
                "file.bytes",
                "file.sha256",
                "file.hmac_sha256",
                "proc.which",
                "proc.lines",
                "script.path",
                "script.dir",
                "script.here",
                "script.cwd",
                "script.tool",
                "script.os",
                "script.arch",
                "script.terminal",
                "script.input",
                "script.bytes",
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
                "proc.bytes",
                "proc.start",
                "proc.write",
                "proc.wait",
                "proc.stop",
                "proc.stop_pid",
                "proc.wait_pid",
                "out.print",
                "out.error",
                "out.write",
                "script.fail",
                "ask.confirm",
                "ask.text",
                "http.get",
                "http.bytes",
                "http.send",
                "http.save",
            ]
        );
        assert!(names("event").is_empty());
    }

    /// What this host gained after 0.1.0 is in the way of no pack that a person has: whatever
    /// it is there, the pack is taken and keeps it.
    #[test]
    fn a_name_that_came_later_is_in_the_way_of_no_given_pack() {
        let later =
            LATER_NAMES
                .into_iter()
                .chain(["ask.confirm", "ask.text", "http.get", "mine.do"]);
        // A place that was written for 0.1.0 lists packs that gained a name since.
        let written = r#"{"place": "mine", "level": 2, "packs": ["env", "file", "files", "out"], "units": 1000, "calls": 10}"#;
        for name in later {
            for (of, what, more) in [
                ("mine", "actions", ""),
                ("ask", "actions", ""),
                ("mine", "events", ""),
                ("mine", "facts", r#", "type": {}, "stream": true"#),
            ] {
                let text = format!(
                    r#"{{"pack": "{of}", "version": 1, "program": ["x"], "{what}": [{{"name": "{name}"{more}}}]}}"#
                );
                let given = Pack::from_json(&text).expect("a pack");
                let told = format!("{of}, {what}: {name}");
                for place in [None, Some(written)] {
                    let host = host_of_rules(place, Some(&given), false).expect(&told);
                    let theirs = match what {
                        "events" => host.event_named(name).is_some(),
                        _ => cotl_core::tools::of_source(&host, name),
                    };
                    assert!(theirs, "{told}");
                }
                let host = host_with(None, std::slice::from_ref(&given)).expect(&told);
                // A script takes the actions and the streams of such a pack alone.
                let theirs = cotl_core::tools::from_program(&host, name).is_some();
                assert_eq!(theirs, what != "events", "{told}");
            }
        }
    }

    /// Whoever adds a name says that it came later, or it would be in the way of a pack that
    /// a person has.
    #[test]
    fn each_name_that_0_1_0_had_not_is_said_to_have_come_later() {
        // What 0.1.0 has, which no later version changes.
        let first = "clock.now env file.exists file.read file.list file.is_dir file.stat file.glob \
                     file.lines file.sha256 file.write file.copy file.move file.remove file.mkdir \
                     file.temp proc.which proc.lines proc.run proc.read proc.start proc.write \
                     proc.wait proc.stop proc.stop_pid out.print out.error script.path script.dir \
                     script.cwd script.tool script.os script.arch script.terminal script.input \
                     script.lines script.fail";
        let first: Vec<&str> = first.split(' ').collect();
        let lines = host().described_json();
        let names = lines.iter().filter_map(|line| {
            let of = |kind: &str| line.starts_with(&format!("{{\"kind\": \"{kind}\""));
            (of("fact") || of("action")).then(|| line.split('"').nth(11).expect("a name"))
        });
        let later: Vec<&str> = names.filter(|name| !first.contains(name)).collect();
        assert!(!later.is_empty());
        for name in later {
            let of_later = LATER
                .iter()
                .any(|pack| name.starts_with(&format!("{pack}.")));
            assert!(of_later || LATER_NAMES.contains(&name), "{name}");
        }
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
                "ask" => ASK,
                "http" => HTTP,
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
                            | "waits"
                    )
                {
                    assert!(line.contains(". "), "no description: {line}");
                }
            }
        }
    }
}
