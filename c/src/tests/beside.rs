//! The same files at the two interfaces: a host in Rust, and the same host through the functions
//! of C. What each run asks, gives and counts is the same, whether an action is done at once or
//! later.

use std::collections::HashMap;

use cotl_core::{
    Act, Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Needs, Pack, Place, Reply, Run,
    UseError, Used,
};
use cotl_made::DESK;
use cotl_made::steps::{Holds, file_of};

use super::*;
use crate::entry::value_of_failure;
use crate::run::{
    cotl_need_args, cotl_need_id, cotl_need_name, cotl_need_named, cotl_need_stream,
    cotl_run_calls, cotl_run_units,
};
use crate::value::owned;

const PLACE: &str = r#"{"place": "run", "level": 3, "packs": ["desk"], "parallel": 4, "units": 2000000, "calls": 400}"#;

/// A desk: it does what the pack of the made files says.
#[derive(Debug, Default)]
struct Desk {
    /// One action in so many is done later: each where it is 1, and none where it is 0.
    later: usize,
    turn: usize,
    asked: Vec<String>,
    tries: HashMap<String, i64>,
    streams: HashMap<u32, (String, i64, i64)>,
}

fn int(args: &Record, name: &str) -> i64 {
    match args.get_str(name) {
        Some(Value::Int(int)) => *int,
        _ => 0,
    }
}

impl Desk {
    fn is_later(&mut self) -> bool {
        self.turn += 1;
        self.later > 0 && self.turn.is_multiple_of(self.later)
    }

    fn fact(&mut self, name: &str) -> Value {
        self.asked.push(format!("? {name}"));
        match name {
            "ticks" => Value::Int(self.asked.len() as i64),
            "folder" => Value::text("/home/ada"),
            _ => Value::text(format!("the {name}")),
        }
    }

    fn act(&mut self, name: &str, args: &Record) -> Fallible<Value> {
        self.asked
            .push(format!("{name} {}", shown(&Value::Record(args.clone()))));
        let fails = |code: &str, message: &str| Failure::new(FailureCode::named(code), message);
        match name {
            "echo" => Ok(args.get_str("value").cloned().unwrap_or_default()),
            "flaky" => {
                let key = args.get_str("key").map(shown).unwrap_or_default();
                let tried = self.tries.entry(key).or_default();
                *tried += 1;
                match *tried > int(args, "times") {
                    true => Ok(Value::text("at last")),
                    false => Err(fails("busy", "not yet")),
                }
            }
            "boom" => {
                let code = match args.get_str("code") {
                    Some(Value::Text(code)) => code.as_str().to_owned(),
                    _ => "failed".to_owned(),
                };
                let mut failure = fails(&code, "boom");
                failure.result = Value::list(vec![Value::Int(1), Value::text("left")]);
                Err(failure)
            }
            "big" => {
                let lists = int(args, "lists").clamp(0, 2000) as usize;
                let big = match lists {
                    0 => Value::text("x".repeat(int(args, "bytes").clamp(0, 5000) as usize)),
                    _ => Value::list(vec![Value::list(Vec::new()); lists]),
                };
                match args.get_str("fails").is_some_and(Value::holds) {
                    true => {
                        let mut failure = fails("big", "too big");
                        failure.result = big;
                        Err(failure)
                    }
                    false => Ok(big),
                }
            }
            _ => Ok(Value::None),
        }
    }

    fn next(
        &mut self,
        stream: u32,
        opens: Option<(String, i64)>,
    ) -> Result<Option<Value>, Box<Failure>> {
        if let Some((name, n)) = opens {
            self.asked.push(format!("{name}({n}) opens"));
            self.streams.insert(stream, (name, n, 0));
        }
        let (name, n, at) = self.streams.get_mut(&stream).expect("a stream");
        *at += 1;
        match (&**name, *at) {
            ("lines", 1..=3) => Ok(Some(Value::text(format!("line {at}")))),
            ("numbers", at) if at <= *n => Ok(Some(Value::Int(at))),
            ("broken", 1) => Ok(Some(Value::Int(1))),
            ("broken", _) => Err(Failure::new(FailureCode::named("broken"), "it broke")),
            _ => Ok(None),
        }
    }
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Ok(Desk::fact(self, name))
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        match self.is_later() {
            true => None,
            false => Some(Desk::act(self, act.action(), &act.args())),
        }
    }
}

/// What a run came to.
#[derive(Debug, PartialEq)]
struct Came {
    asked: Vec<String>,
    ended: String,
    units: u64,
    calls: u64,
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err("no file".into())
    }
}

fn by_rust(source: &str, later: usize) -> Came {
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(PLACE).expect("the place"), packs).expect("the host");
    let loaded = cotl_core::load("main.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|all| panic!("{source}\n{all:?}"));
    let mut run: Run = loaded.start("main", Record::default()).expect("`main`");
    let mut desk = Desk {
        later,
        ..Desk::default()
    };
    let mut answer = None;
    let ended = loop {
        let needs = run.go(answer.take(), &mut desk, &Ahead(0));
        answer = Some(match needs {
            Needs::Done(value) => break format!("done {}", shown(&value)),
            Needs::Failed(failure) => {
                break format!("failed {}", shown(&value_of_failure(&failure)));
            }
            Needs::Call {
                id, action, args, ..
            } => {
                let gave = Desk::act(&mut desk, &action, &args);
                (id, gave.map_or_else(Reply::Failed, Reply::Gave))
            }
            Needs::Wait { id, .. } => (id, Reply::Go),
            Needs::Until { id, .. } => (id, Reply::AtLimit),
            Needs::Next {
                id, stream, opens, ..
            } => {
                let opens = opens.map(|(name, args)| {
                    let n = match args.first() {
                        Some(Value::Int(n)) => *n,
                        _ => 0,
                    };
                    (name, n)
                });
                let reply = match desk.next(stream, opens) {
                    Ok(Some(element)) => Reply::Gave(element),
                    Ok(None) => Reply::Ended,
                    Err(failure) => Reply::Failed(failure),
                };
                (id, reply)
            }
            Needs::Close { id, .. } => (id, Reply::Go),
            other => panic!("{other:?}"),
        });
    };
    Came {
        asked: desk.asked,
        ended,
        units: run.units(),
        calls: run.calls(),
    }
}

/// The desk that a function works on.
unsafe fn desk<'a>(call: *const cotl_call) -> &'a mut Desk {
    // SAFETY: the desk is given as `user`, which is the first field.
    unsafe { &mut *(*call.cast::<*mut Desk>()) }
}

unsafe fn name_of<'a>(call: *const cotl_call) -> &'a str {
    let mut len = 0;
    // SAFETY: the library lends the name.
    unsafe {
        let name = crate::host::cotl_call_name(call, &raw mut len);
        crate::entry::text(name, len, "the name").expect("a name")
    }
}

unsafe extern "C" fn fact(
    call: *const cotl_call,
    _: *const cotl_value,
    _: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: as above.
    unsafe {
        let value = Desk::fact(desk(call), name_of(call));
        crate::value::write(out, value);
    }
    is::DONE
}

unsafe extern "C" fn act(
    call: *const cotl_call,
    _: *const cotl_value,
    _: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: as above.
    unsafe {
        let desk = desk(call);
        if desk.is_later() {
            return is::LATER;
        }
        let Value::Record(args) = done(of(|out| crate::host::cotl_call_named(call, out))) else {
            panic!("no record")
        };
        gives(Desk::act(desk, name_of(call), &args), out)
    }
}

/// What a desk gave, as a function of C gives it.
unsafe fn gives(gave: Fallible<Value>, out: *mut cotl_value) -> c_int {
    let (number, value) = match gave {
        Ok(value) => (is::DONE, value),
        Err(failure) => (is::FAILED, failure.to_value()),
    };
    // SAFETY: the library gives a place.
    unsafe { crate::value::write(out, value) };
    number
}

fn by_c(source: &str, later: usize) -> Came {
    let mut functions: Vec<(&str, cotl_fn)> =
        vec![("ticks", fact), ("folder", fact), ("mark.*", fact)];
    functions.extend(["say", "echo", "flaky", "boom", "big"].map(|name| (name, act as cotl_fn)));
    let host = host_at(PLACE, &[DESK], &functions);
    let (gave, file) = load(host, source, None);
    done(gave);
    let file = Loaded { host, file };
    let run = start(&file, "main");
    let mut desk = Desk {
        later,
        ..Desk::default()
    };
    let (mut id, mut reply, mut value) = (0, is::NOTHING, cotl_value::NONE);
    // SAFETY: as above.
    let ended = unsafe {
        loop {
            let user = (&raw mut desk).cast();
            let (number, gave) =
                of(|out| cotl_run_go(run.0, user, id, reply, &raw const value, out));
            crate::value::cotl_drop(&raw mut value);
            id = cotl_need_id(run.0);
            let mut len = 0;
            let name = cotl_need_name(run.0, &raw mut len);
            let name = crate::entry::text(name, len, "the name").expect("a name");
            let (now, with) = match number {
                is::DONE => break format!("done {}", shown(&gave)),
                is::FAILED => break format!("failed {}", shown(&gave)),
                is::NEEDS_CALL => {
                    let Value::Record(args) = done(of(|out| cotl_need_named(run.0, out))) else {
                        panic!("no record")
                    };
                    match Desk::act(&mut desk, name, &args) {
                        Ok(value) => (is::GAVE, value),
                        Err(failure) => (is::FAILED, failure.to_value()),
                    }
                }
                is::NEEDS_WAIT | is::NEEDS_CLOSE => (is::GO, Value::None),
                is::NEEDS_UNTIL => (is::AT_LIMIT, Value::None),
                is::NEEDS_NEXT => {
                    let mut count = 0;
                    let args = given(cotl_need_args(run.0, &raw mut count), count);
                    let n = match args.first() {
                        Some(Value::Int(n)) => *n,
                        _ => 0,
                    };
                    let opens = (!name.is_empty()).then(|| (name.to_owned(), n));
                    match desk.next(cotl_need_stream(run.0), opens) {
                        Ok(Some(element)) => (is::GAVE, element),
                        Ok(None) => (is::ENDED, Value::None),
                        Err(failure) => (is::FAILED, failure.to_value()),
                    }
                }
                other => panic!("{other}: {}", shown(&gave)),
            };
            (reply, value) = (now, owned(with));
        }
    };
    Came {
        asked: desk.asked,
        ended,
        // SAFETY: as above.
        units: unsafe { cotl_run_units(run.0) },
        // SAFETY: as above.
        calls: unsafe { cotl_run_calls(run.0) },
    }
}

#[test]
fn made_files_come_to_the_same_at_both() {
    let asked = std::env::var("COTL_STORM").ok();
    let files = asked.and_then(|count| count.parse().ok()).unwrap_or(150);
    let mut at_once = 0;
    for number in 0..files {
        for holds in [Holds::Sure, Holds::Failing, Holds::Any] {
            let source = file_of(number, holds);
            for later in [0, 1, 2, 3] {
                let rust = by_rust(&source, later);
                let c = by_c(&source, later);
                assert_eq!(rust, c, "{holds:?} {number}, later {later}\n{source}");
                at_once += usize::from(later != 1 && c.calls > 0);
            }
        }
    }
    assert!(at_once > files as usize, "{at_once}");
}
