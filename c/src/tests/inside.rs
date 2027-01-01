//! What a function of the host may do in the middle of what called it, and what it finds there.

use std::cell::{Cell, RefCell};

use super::*;
use crate::file::cotl_file_compute;
use crate::host::{cotl_host_keeps, cotl_host_zone};
use crate::json::cotl_to_json;
use crate::run::{cotl_run_end, cotl_run_stop_at};
use crate::stop::{cotl_stop, cotl_stop_free, cotl_stop_new, cotl_stop_set};
use crate::value::{cotl_drop, lend};

thread_local! {
    static FILE: Cell<*mut cotl_file> = const { Cell::new(null_mut()) };
    static HOST: Cell<*mut cotl_host> = const { Cell::new(null_mut()) };
    static GAVE: RefCell<Vec<c_int>> = const { RefCell::new(Vec::new()) };
}

/// What the functions below got from the library.
fn gave() -> Vec<c_int> {
    GAVE.take()
}

/// The functions with one of them in place of its own.
fn with(name: &str, function: cotl_fn) -> Vec<(&'static str, cotl_fn)> {
    let mut functions = FUNCTIONS.to_vec();
    let of = functions.iter_mut().find(|(known, _)| *known == name);
    of.expect("a function of the tests").1 = function;
    functions
}

fn compute(file: *const cotl_file, name: &str) -> (c_int, Value) {
    let (mut game, (name, len)) = (Game::default(), c(name));
    let user = std::ptr::from_mut(&mut game).cast();
    // SAFETY: what is given stands for as long as the call goes on.
    of(|out| unsafe { cotl_file_compute(file, name, len, user, null(), out) })
}

#[test]
fn a_file_is_not_freed_while_it_computes() {
    unsafe extern "C" fn frees(
        _: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: the file is there, as the library says.
        unsafe {
            GAVE.with_borrow_mut(|all| all.push(cotl_file_free(FILE.get())));
            crate::value::write(out, Value::Int(3));
        }
        is::DONE
    }
    let host = host_at(PLACE, &[PACK], &with("hp", frees));
    let (loads, file) = load(host, "let x = hp + 1\n", None);
    done(loads);
    let of = Loaded { host, file };
    FILE.set(file);
    for _ in 0..2 {
        assert_eq!(shown(&done(compute(of.file, "x"))), "4");
        assert_eq!(gave(), [is::MISUSE]);
    }
}

#[test]
fn an_action_is_not_done_by_the_function_of_a_family() {
    let pack = r#"{"pack": "vars", "version": 1, "facts": [{"name": "var.*"}],
      "actions": [{"name": "var.set", "main": "n", "params": {"type": "object",
        "properties": {"n": {"type": "integer"}}}}]}"#;
    let place = r#"{"place": "run", "level": 3, "packs": ["vars"]}"#;
    let host = host_at(place, &[pack], &[("var.*", told)]);
    let source = "action main() {\n  let was = var.set\n  var.set 1\n  return was\n}\n";
    let (loads, file) = load(host, source, None);
    done(loads);
    let of = Loaded { host, file };
    let (run, mut game) = (start(&of, "main"), Game::default());
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    let was = done(run.answer(&mut game, 0, is::GAVE, None));
    assert_eq!(shown(&was), r#""var.set [] ""#);
}

#[test]
fn a_fact_and_an_action_may_have_one_name() {
    unsafe extern "C" fn both(
        call: *const cotl_call,
        args: *const cotl_value,
        count: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as in the other tests.
        unsafe {
            let is_action = crate::host::cotl_call_line(call) > 0;
            let said = format!("{is_action} {}", shown(&Value::list(given(args, count))));
            crate::value::write(out, Value::text(said));
        }
        is::DONE
    }
    let pack = r#"{"pack": "both", "version": 1,
      "facts": [{"name": "x", "params": {"type": "object", "properties": {"of": {"type": "string"}}}}],
      "actions": [{"name": "x", "main": "n", "params": {"type": "object",
        "properties": {"n": {"type": "integer"}, "m": {"type": "integer"}}}}],
      "events": [{"name": "came"}]}"#;
    let place = r#"{"place": "run", "level": 3, "packs": ["both"]}"#;
    let host = host_at(place, &[pack], &[("x", both)]);
    let source = "action main() {\n  x 1 as did\n  return [x(\"a\"), did]\n}\n";
    let (loads, file) = load(host, source, None);
    done(loads);
    let of = Loaded { host, file };
    let both = done(start(&of, "main").go(&mut Game::default()));
    assert_eq!(shown(&both), r#"["false [\"a\"]", "true [1, none]"]"#);
}

/// An event is set off by the host: there is no function for it.
#[test]
fn an_event_has_no_function() {
    let pack = r#"{"pack": "both", "version": 1, "events": [{"name": "came"}]}"#;
    let place = r#"{"place": "run", "level": 2, "units": 1000, "calls": 10, "packs": ["both"]}"#;
    let mut host = null_mut();
    // SAFETY: as in the other tests.
    unsafe {
        let ((place, place_len), (pack, pack_len), (name, len)) = (c(place), c(pack), c("came"));
        done(of(|out| {
            crate::host::cotl_host_new(place, place_len, &raw mut host, out)
        }));
        done(of(|out| cotl_host_pack(host, pack, pack_len, out)));
        done(of(|out| {
            cotl_host_fn(host, name, len, Some(told), null_mut(), out)
        }));
        assert_eq!(
            misuse(of(|out| cotl_host_ready(host, out))),
            "no pack has a fact or an action `came`"
        );
        assert_eq!(cotl_host_free(host), is::DONE);
    }
}

/// What a run gives up when it is ended is not answered any more: its deferred steps would take
/// the answer for one to what they asked.
#[test]
fn an_answer_behind_the_end_of_a_run_is_a_misuse() {
    let file = loaded("action main() {\n  defer { slow 9 as gave; show gave }\n  slow 1\n}\n");
    let (run, mut game) = (start(&file, "main"), Game::default());
    let user: *mut c_void = std::ptr::from_mut(&mut game).cast();
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    // SAFETY: as in the other tests.
    let end = || of(|out| unsafe { cotl_run_end(run.0, user, out) });
    assert_eq!(end().0, is::NEEDS_CALL);
    assert_eq!(
        misuse(run.answer(&mut game, 0, is::GAVE, Some(Value::Int(1)))),
        "the run did not ask 0, or has its answer"
    );
    // The call of the deferred step is awaited still, also where the run is ended once more.
    assert_eq!(end().0, is::NEEDS_ANSWERS);
    assert_eq!(
        run.answer(&mut game, 1, is::GAVE, Some(Value::Int(2))).0,
        is::STOPPED
    );
    assert_eq!(game.said, ["show 2"]);
}

/// A function is told of a call in a `defer`, which the run does while it ends.
#[test]
fn a_function_knows_a_call_of_a_deferred_step() {
    unsafe extern "C" fn tells(
        call: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as in the other tests.
        let deferred = unsafe { crate::host::cotl_call_deferred(call) };
        GAVE.with_borrow_mut(|all| all.push(deferred));
        is::DONE
    }
    let host = host_at(PLACE, &[PACK], &with("show", tells));
    let source = "action main() {\n  defer { show 1 }\n  show 2\n  for n in [3, 4] { show n }\n}\n";
    let (loads, file) = load(host, source, None);
    done(loads);
    let of = Loaded { host, file };
    done(start(&of, "main").go(&mut Game::default()));
    assert_eq!(gave(), [0, 0, 0, 1]);
}

/// The steps of a file are looked for by where they lie, in fewer places than there are steps
/// here. Each has its own function and its own arguments.
#[test]
fn many_steps_are_told_apart() {
    use std::fmt::Write as _;
    let mut source = "action main() {\n".to_owned();
    let mut wanted = Vec::new();
    for n in 0..120 {
        let _ = match n % 3 {
            0 => writeln!(source, "  hp.add {n} why=\"w\""),
            1 => writeln!(source, "  show {n}"),
            _ => writeln!(source, "  hp.add why=\"w\" n={n}"),
        };
        wanted.push(match n % 3 {
            1 => format!("show {n}"),
            _ => format!("hp.add {n}, why \"w\" 1"),
        });
    }
    source.push_str("}\n");
    // More than 100 is refused by the function.
    let source = source
        .replace("  hp.add 1", "  hp.add 0 + 1")
        .replace("n=1", "n=0 + 1");
    let (of, mut game) = (loaded(&source), Game::default());
    let gave = start(&of, "main").go(&mut game);
    assert_eq!(gave.0, is::FAILED, "{}", shown(&gave.1));
    assert_eq!(game.said, wanted[..game.said.len()]);
    assert!(game.said.len() > 100);
}

mod kept {
    use super::*;

    thread_local! {
        static KEPT: RefCell<Vec<(String, Value)>> = const { RefCell::new(Vec::new()) };
        static READS: Cell<u32> = const { Cell::new(0) };
    }

    unsafe extern "C" fn kept(
        _: *mut c_void,
        _: *mut c_void,
        _: *const c_char,
        _: usize,
        name: *const c_char,
        len: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: the library gives a text and a place.
        unsafe {
            let name = crate::entry::text(name, len, "the name").unwrap();
            READS.set(READS.get() + u32::from(name == "b"));
            let found = KEPT.with_borrow(|all| {
                let found = all.iter().find(|(known, _)| known == name);
                found.map(|(_, value)| value.clone())
            });
            found.map_or(is::NOTHING, |value| {
                crate::value::write(out, value);
                is::DONE
            })
        }
    }

    unsafe extern "C" fn keep(
        _: *mut c_void,
        _: *mut c_void,
        _: *const c_char,
        _: usize,
        name: *const c_char,
        len: usize,
        value: *const cotl_value,
        _: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as above.
        unsafe {
            let name = crate::entry::text(name, len, "the name")
                .unwrap()
                .to_owned();
            let value = crate::value::read(value).unwrap();
            KEPT.with_borrow_mut(|all| {
                all.retain(|(known, _)| *known != name);
                all.push((name, value));
            });
        }
        is::DONE
    }

    /// The same file goes on with another of its actions.
    unsafe extern "C" fn fills(
        _: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        let (mut run, (name, len)) = (null_mut(), c("fill"));
        // SAFETY: as above.
        let filled = unsafe {
            done(of(|out| {
                cotl_run_start(FILE.get(), name, len, null(), &raw mut run, out)
            }));
            Going(run).go(&mut Game::default())
        };
        done(filled);
        is::DONE
    }

    fn keeping(source: &str) -> Loaded {
        let place = r#"{"place": "run", "level": 3, "packs": ["game"], "keeps": true, "limits": {"kept": 60}}"#;
        let mut host = null_mut();
        // SAFETY: as above.
        unsafe {
            let ((place, place_len), (pack, pack_len)) = (c(place), c(PACK));
            done(of(|out| {
                crate::host::cotl_host_new(place, place_len, &raw mut host, out)
            }));
            done(of(|out| cotl_host_pack(host, pack, pack_len, out)));
            for (name, function) in with("show", fills) {
                let (name, len) = c(name);
                done(of(|out| {
                    cotl_host_fn(host, name, len, Some(function), null_mut(), out)
                }));
            }
            let keeps = cotl_host_keeps(host, Some(kept), Some(keep), null_mut());
            assert_eq!(keeps, is::DONE);
            done(of(|out| cotl_host_ready(host, out)));
        }
        let (loads, file) = load(host, source, None);
        done(loads);
        FILE.set(file);
        Loaded { host, file }
    }

    /// With the word set a run goes on for a little. What is kept is there for it all the same.
    #[test]
    fn a_kept_value_is_read_behind_the_word_that_stops() {
        let file = keeping("keep wins = 0\naction main() { return wins }\n");
        KEPT.with_borrow_mut(|all| all.push(("wins".to_owned(), Value::Int(7))));
        let (run, mut stop) = (start(&file, "main"), null_mut());
        // SAFETY: as above.
        unsafe {
            cotl_stop_new(&raw mut stop);
            assert_eq!(cotl_run_stop_at(run.0, stop), is::DONE);
            cotl_stop_set(stop);
        }
        let (number, value) = run.go(&mut Game::default());
        match number {
            is::DONE => assert_eq!(shown(&value), "7"),
            _ => assert!(
                shown(&value).contains(r#"code: "limit""#),
                "{}",
                shown(&value)
            ),
        }
        // SAFETY: as above.
        unsafe { cotl_stop_free(stop) };
    }

    /// What a run of the same file keeps in the middle counts toward the bytes of the file.
    #[test]
    fn what_another_run_keeps_is_counted() {
        let (y, x) = ("y".repeat(30), "x".repeat(30));
        let file = keeping(&format!(
            "keep a = \"\"\nkeep b = \"\"\naction fill() {{ set b = \"{y}\" }}\naction main() {{\n  set a = \"x\"\n  show 1\n  set a = \"{x}\"\n}}\n"
        ));
        // `b` is 32 bytes with its marks and 33 with its name, and `a` would be as much.
        let (number, failure) = start(&file, "main").go(&mut Game::default());
        assert_eq!(number, is::FAILED, "{}", shown(&failure));
        assert!(
            shown(&failure).contains("more than the 60 bytes"),
            "{}",
            shown(&failure)
        );
    }

    /// Without that, the host reads a value once for its size, however often another is set.
    #[test]
    fn what_is_kept_is_read_once_for_its_size() {
        let file = keeping(
            "keep a = 0\nkeep b = 0\naction main() {\n  for n in range(20) { set a = n * 100 }\n}\n",
        );
        READS.set(0);
        done(start(&file, "main").go(&mut Game::default()));
        assert_eq!(READS.get(), 1);
    }
}

/// The function of the zone is called while a value is written, and may free nothing of it.
#[test]
fn what_is_written_stays_while_it_is_written() {
    thread_local! {
        static VALUE: Cell<*mut cotl_value> = const { Cell::new(null_mut()) };
    }
    unsafe extern "C" fn zone(_: *mut c_void, _: i64) -> i32 {
        // SAFETY: both are there, as the library says.
        unsafe {
            GAVE.with_borrow_mut(|all| {
                all.push(cotl_drop(VALUE.get()));
                all.push(cotl_host_free(HOST.get()));
            });
        }
        3600
    }
    let mut host = null_mut();
    // SAFETY: as in the other tests.
    unsafe {
        let (place, len) = c(r#"{"place": "run", "level": 1, "units": 1000, "packs": []}"#);
        done(of(|out| {
            crate::host::cotl_host_new(place, len, &raw mut host, out)
        }));
        assert_eq!(cotl_host_zone(host, Some(zone), null_mut()), is::DONE);
        done(of(|out| cotl_host_ready(host, out)));
        HOST.set(host);
        let times = vec![Value::Time(cotl_core::Time::at(0).expect("a moment")); 2];
        let mut value = crate::value::owned(Value::list(times));
        VALUE.set(&raw mut value);
        let json = done(of(|out| cotl_to_json(host, &raw const value, out)));
        assert_eq!(
            shown(&json),
            r#""[\"1970-01-01T01:00:00+01:00\", \"1970-01-01T01:00:00+01:00\"]""#
        );
        let all = gave();
        assert!(
            all.len() >= 2 && all.chunks(2).all(|two| two == [is::DONE, is::MISUSE]),
            "{all:?}"
        );
        assert_eq!(cotl_host_free(host), is::DONE);
    }
}

/// A value may be added to itself, and what is no value in the structure itself is emptied.
#[test]
fn a_value_is_added_to_itself() {
    let mut list = crate::value::owned(Value::list(vec![Value::Int(1)]));
    let mut record = crate::value::owned(Value::Record(Record::default()));
    // SAFETY: both are values of the test.
    unsafe {
        let (name, len) = c("of");
        let at = &raw mut list;
        assert_eq!(crate::value::cotl_list_add(at, at), is::DONE);
        let at = &raw mut record;
        assert_eq!(crate::value::cotl_record_set(at, name, len, at), is::DONE);
        assert_eq!(
            shown(&crate::value::read(&raw const list).unwrap()),
            "[1, [1]]"
        );
        assert_eq!(
            shown(&crate::value::read(&raw const record).unwrap()),
            "{of: {}}"
        );
        cotl_drop(&raw mut list);
        cotl_drop(&raw mut record);
        let mut wrong = lend(&Value::Int(0));
        // The number of a `bool` that is neither 0 nor 1.
        (&raw mut wrong).cast::<u32>().write(1);
        (&raw mut wrong).cast::<i64>().add(1).write(7);
        assert_eq!(cotl_drop(&raw mut wrong), is::MISUSE);
        assert_eq!(cotl_drop(&raw mut wrong), is::DONE);
    }
}

/// The word that was set while nothing went on ends the next run, which takes it back.
pub(super) fn word() -> *mut cotl_stop {
    let mut stop = null_mut();
    // SAFETY: it is a place.
    unsafe { cotl_stop_new(&raw mut stop) };
    stop
}
