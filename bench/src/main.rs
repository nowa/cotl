//! The things whose cost is held against `baseline.json`: programs, the reading of a file,
//! an event among rules, and an edit in an editor. Each makes what it needs first and then
//! does one round as often as it is asked, so what a round takes is told by two counts:
//! one with rounds and one with none. `bench.cotl` counts, times and compares.
//!
//!   cotl-bench                       the names, each with its rounds and the things of one
//!   cotl-bench NAME ROUNDS           does so many rounds
//!   cotl-bench NAME ROUNDS TIMINGS   the least of so many timings, in nanoseconds a thing
//!   cotl-bench data                  what the programs work on, as JSON
//!   cotl-bench rustc                 the compiler that built it
//!   cotl-bench start TIMINGS PROGRAM [WORD ...]
//!                                    the least of so many timings of a whole process

#![forbid(unsafe_code)]

mod data;
mod measures;

use std::process::{Command, ExitCode, Stdio};
use std::time::Instant;

use measures::measures;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let number = |word: &str| word.parse::<u32>().ok();
    match words[..] {
        [] => {
            for of in measures() {
                println!("{} {} {}", of.name, of.rounds, of.things);
            }
        }
        ["data"] => println!("{}", data::as_json()),
        ["rustc"] => println!("{}", env!("RUSTC_VERSION")),
        ["start", timings, program, ref words @ ..] => {
            let Some(timings) = number(timings) else {
                return wrong();
            };
            let mut started = Command::new(program);
            started
                .args(words)
                .stdin(Stdio::null())
                .stdout(Stdio::null());
            let once = || {
                let ended = started.status().expect("the program starts");
                assert!(ended.success(), "{program}: {ended}");
            };
            println!("{:.0}", least(once, timings.max(1)));
        }
        [name, rounds, ref rest @ ..] if rest.len() < 2 => {
            let of = measures().into_iter().find(|of| of.name == name);
            let timings = rest.first().map(|word| number(word));
            let (Some(of), Some(rounds), None | Some(Some(_))) = (of, number(rounds), timings)
            else {
                return wrong();
            };
            if let Some(timings) = timings.flatten() {
                let (rounds, mut round) = (rounds.max(1), (of.ready)());
                let took = least(|| (0..rounds).for_each(|_| round()), timings.max(1));
                println!("{:.3}", took / (f64::from(rounds) * f64::from(of.things)));
            } else {
                let mut round = (of.ready)();
                (0..rounds).for_each(|_| round());
            }
        }
        _ => return wrong(),
    }
    ExitCode::SUCCESS
}

fn wrong() -> ExitCode {
    eprintln!(
        "cotl-bench [data | rustc | start TIMINGS PROGRAM [WORD ...] | NAME ROUNDS [TIMINGS]]: a name is one that `cotl-bench` lists"
    );
    ExitCode::from(2)
}

/// The least of so many timings, in nanoseconds: what else the machine does only makes a
/// timing longer.
fn least(mut timed: impl FnMut(), timings: u32) -> f64 {
    let timing = |_| {
        let clock = Instant::now();
        timed();
        clock.elapsed().as_nanos() as f64
    };
    (0..timings).map(timing).fold(f64::MAX, f64::min)
}
