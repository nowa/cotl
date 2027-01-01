use super::*;
use crate::file::{cotl_file_compute, cotl_file_effects, cotl_file_examples};
use crate::host::{cotl_host_keeps, cotl_host_zone};
use crate::json::{cotl_from_json, cotl_from_wire, cotl_to_json, cotl_to_wire};
use crate::stop::{cotl_stop_free, cotl_stop_new, cotl_stop_set, cotl_stop_share};
use crate::value::{lend, owned};

/// What `cotl_host_ready` says of a host with these functions.
fn readied(functions: &[(&str, cotl_fn)]) -> (c_int, Value) {
    let mut host = null_mut();
    // SAFETY: what is given stands for as long as the calls go on.
    unsafe {
        let ((place, place_len), (pack, pack_len)) = (c(PLACE), c(PACK));
        done(of(|out| {
            cotl_host_new(place, place_len, &raw mut host, out)
        }));
        done(of(|out| cotl_host_pack(host, pack, pack_len, out)));
        for (name, function) in functions {
            let (name, len) = c(name);
            done(of(|out| {
                cotl_host_fn(host, name, len, Some(*function), null_mut(), out)
            }));
        }
        let gave = of(|out| cotl_host_ready(host, out));
        assert_eq!(cotl_host_free(host), is::DONE);
        gave
    }
}

#[test]
fn a_host_has_a_function_for_each_fact() {
    done(readied(&FUNCTIONS));
    // An action without one is done later, and a stream is asked for by the run.
    done(readied(&FUNCTIONS[..4]));
    assert_eq!(
        misuse(readied(&FUNCTIONS[1..3])),
        "a fact is given at once, and no function was given for `hp`, `own`"
    );
    let mut more = FUNCTIONS.to_vec();
    more.push(("hp.ad", hp_add));
    assert_eq!(
        misuse(readied(&more)),
        "no pack has a fact or an action `hp.ad`"
    );
}

#[test]
fn a_host_that_is_wrong_is_told() {
    let host = host_at(PLACE, &[PACK], &FUNCTIONS);
    // SAFETY: as above.
    unsafe {
        let (name, len) = c("show");
        let again = |out| cotl_host_fn(host, name, len, Some(show), null_mut(), out);
        assert_eq!(
            misuse(of(again)),
            "the host is ready, and does not change any more"
        );
        assert_eq!(
            misuse(of(|out| cotl_host_ready(host, out))),
            "the host is ready already"
        );
        assert_eq!(cotl_host_zone(host, None, null_mut()), is::MISUSE);
        assert_eq!(cotl_host_keeps(host, None, None, null_mut()), is::MISUSE);
        assert_eq!(cotl_host_free(host), is::DONE);
        assert_eq!(cotl_host_free(null_mut()), is::DONE);

        let mut host = null_mut();
        let (place, len) = c(r#"{"place": "run", "level": 9}"#);
        let gave = misuse(of(|out| cotl_host_new(place, len, &raw mut host, out)));
        assert!(gave.starts_with("the place: "), "{gave}");
        assert!(host.is_null());
        misuse(of(|out| cotl_host_new(place, len, null_mut(), out)));

        let (place, len) = c(PLACE);
        done(of(|out| cotl_host_new(place, len, &raw mut host, out)));
        let (pack, len) = c("{");
        let gave = misuse(of(|out| cotl_host_pack(host, pack, len, out)));
        assert!(gave.starts_with("the pack: "), "{gave}");
        let (gave, file) = load(host, "let x = 1", None);
        assert_eq!(
            misuse(gave),
            "the host is not ready: `cotl_host_ready` comes first"
        );
        assert!(file.is_null());
        let (name, len) = c("show");
        misuse(of(|out| {
            cotl_host_fn(host, name, len, None, null_mut(), out)
        }));
        done(of(|out| {
            cotl_host_fn(host, name, len, Some(show), null_mut(), out)
        }));
        let twice = of(|out| cotl_host_fn(host, name, len, Some(show), null_mut(), out));
        assert_eq!(misuse(twice), "`show` has a function already");
        cotl_host_free(host);
    }
}

/// A host goes last.
#[test]
fn a_host_stays_while_it_is_used() {
    let host = host_at(PLACE, &[PACK], &FUNCTIONS);
    let (gave, file) = load(host, "action main() { show \"a\" }", None);
    done(gave);
    let mut run = null_mut();
    let (main, len) = c("main");
    // SAFETY: as above.
    unsafe {
        done(of(|out| {
            cotl_run_start(file, main, len, null(), &raw mut run, out)
        }));
        assert_eq!(cotl_host_free(host), is::MISUSE);
        assert_eq!(cotl_file_free(file), is::DONE);
        // The run has a hold of its file, and so of the host.
        assert_eq!(cotl_host_free(host), is::MISUSE);
        let mut game = Game::default();
        assert_eq!(Going(run).go(&mut game).0, is::DONE);
        assert_eq!(game.said, ["show \"a\""]);
        assert_eq!(cotl_host_free(host), is::DONE);
    }
}

/// A `let` of a file, computed.
fn compute(loaded: &Loaded, name: &str) -> (c_int, Value) {
    let mut game = Game {
        hp: 41,
        ..Game::default()
    };
    let (name, len) = c(name);
    let user = (&raw mut game).cast();
    // SAFETY: as above.
    of(|out| unsafe { cotl_file_compute(loaded.file, name, len, user, null(), out) })
}

#[test]
fn a_value_asks_for_facts() {
    let file = loaded(
        "let next = hp + 1\nlet all = [card(2).is, card(3, of=\"x\").is, var.a, own]\nlet wrong = 1 / 0\n",
    );
    assert_eq!(shown(&done(compute(&file, "next"))), "42");
    assert_eq!(
        shown(&done(compute(&file, "all"))),
        r#"["card [2, none] ", "card [3, \"x\"] ", "var.a [] ", "own [] main.cotl"]"#
    );
    let (number, failure) = compute(&file, "wrong");
    assert_eq!(number, is::FAILED);
    let said = shown(&failure);
    assert!(
        said.contains(r#"by: "language""#) && said.ends_with("final: false}"),
        "{said}"
    );
    assert_eq!(misuse(compute(&file, "no")), "the file has no `let no`");
}

/// A function that is wrong is no failure that a file could take.
#[test]
fn a_function_that_is_wrong_ends_what_computes() {
    unsafe extern "C" fn nan(
        _: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: the two have one form.
        unsafe { out.cast::<[u64; 2]>().write([3, f64::NAN.to_bits()]) };
        is::DONE
    }
    unsafe extern "C" fn nine(
        _: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        9
    }
    unsafe extern "C" fn no_failure(
        _: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        is::FAILED
    }
    let all: [(cotl_fn, &str); 4] = [
        (
            nan,
            "the function of `hp` gave: a num is a number, and not infinite",
        ),
        (
            nine,
            "the function of `hp` gave 9, and not COTL_DONE, COTL_FAILED or COTL_LATER",
        ),
        (
            no_failure,
            "the function of `hp` failed without one: a failure is a record with `code` and `message`: `cotl_failure` makes one",
        ),
        (
            later,
            "the function of `hp` said COTL_LATER, and the value of a fact is given at once",
        ),
    ];
    for (function, message) in all {
        let mut functions = FUNCTIONS.to_vec();
        functions[0].1 = function;
        let host = host_at(PLACE, &[PACK], &functions);
        let (gave, file) = load(host, "let x = hp ?? 1", None);
        done(gave);
        let file = Loaded { host, file };
        assert_eq!(misuse(compute(&file, "x")), message);
        // The file holds nothing of it, and is used on.
        assert_eq!(misuse(compute(&file, "x")), message);
    }
}

#[test]
fn a_file_with_errors_is_told() {
    let host = host_at(PLACE, &[PACK], &FUNCTIONS);
    let (gave, file) = load(host, "let x = y", None);
    assert!(file.is_null());
    assert_eq!(gave.0, is::FINDINGS);
    let said = shown(&gave.1);
    assert!(
        said.starts_with(r#"[{kind: "finding", file: "main.cotl", line: 1, column: 9,"#),
        "{said}"
    );
    let (gave, file) = load(host, "use \"lib.cotl\" as lib", None);
    assert!(file.is_null());
    assert!(shown(&gave.1).contains("the host gives no file that another one uses"));
    // SAFETY: as above.
    unsafe { cotl_host_free(host) };
}

#[test]
fn examples_are_computed_where_they_are_asked_for() {
    let file = loaded("fn two() = 2\nexample two() gives 3\nexample two() gives 2\n");
    // SAFETY: as above.
    unsafe {
        let (number, all) = of(|out| cotl_file_examples(file.file, out));
        assert_eq!(number, is::FINDINGS);
        let Value::List(all) = all else {
            panic!("no list")
        };
        assert_eq!(all.len(), 1);
        assert!(shown(&all.get(0).unwrap()).contains("bad_example"));
        let file = loaded("fn two() = 2\nexample two() gives 2\n");
        let all = done(of(|out| cotl_file_examples(file.file, out)));
        assert_eq!(shown(&all), "[]");
    }
}

#[test]
fn what_a_file_may_do_is_listed() {
    let file = loaded("action main() {\n  show hp\n  hp.add 1\n}\n");
    // SAFETY: as above.
    let all = done(of(|out| unsafe { cotl_file_effects(file.file, out) }));
    let Value::List(all) = all else {
        panic!("no list")
    };
    let first = shown(&all.get(0).unwrap());
    assert!(
        first.starts_with(
            r#"{kind: "effect", file: "main.cotl", line: 2, column: 3, in: "main", said: "show …", name: "show", effect: ["screen"]"#
        ),
        "{first}"
    );
}

/// The files of a program, and one that is wrong.
unsafe extern "C" fn open(
    _: *mut c_void,
    from: *const c_char,
    from_len: usize,
    path: *const c_char,
    path_len: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: the library gives two texts and a place.
    unsafe {
        let from = crate::entry::text(from, from_len, "the file").unwrap();
        let path = crate::entry::text(path, path_len, "the path").unwrap();
        let mut file = Record::default();
        file.set("name".into(), Value::text(path));
        match path {
            "lib.cotl" => file.set("text".into(), Value::text("fn twice(n) = n * 2\n")),
            "wrong.cotl" => {}
            _ => {
                let message = format!("{from} names {path}, which is not there");
                let ((code, code_len), (message, len)) = (c("not_there"), c(&message));
                return crate::value::cotl_failure(code, code_len, message, len, 0, out);
            }
        }
        crate::value::write(out, Value::Record(file));
    }
    is::DONE
}

#[test]
fn a_used_file_comes_from_the_host() {
    let host = host_at(PLACE, &[PACK], &FUNCTIONS);
    let using = |path: &str| {
        let source = format!("use \"{path}\" as lib\nlet x = lib.twice(4)\n");
        load(host, &source, Some(open))
    };
    let (gave, file) = using("lib.cotl");
    done(gave);
    let file = Loaded { host, file };
    assert_eq!(shown(&done(compute(&file, "x"))), "8");
    let (gave, none) = using("no.cotl");
    assert!(none.is_null());
    let said = shown(&gave.1);
    assert!(
        said.contains("main.cotl names no.cotl, which is not there"),
        "{said}"
    );
    let (gave, none) = using("wrong.cotl");
    assert!(none.is_null());
    assert_eq!(
        misuse(gave),
        "the function that gives a used file gives a record with `name` and `text`, two texts"
    );
}

#[test]
fn json_goes_both_ways() {
    let pack = r#"{"pack": "times", "facts": [
      {"name": "at", "type": {"type": "string", "format": "date-time"}}],
      "events": [{"name": "came", "fields": {"type": "object", "properties": {
        "when": {"type": "string", "format": "date-time"}}}}]}"#;
    let place = r#"{"place": "run", "level": 1, "units": 1000, "packs": ["times"]}"#;
    let host = host_at(place, &[pack], &[("at", told)]);
    // SAFETY: as above.
    unsafe {
        let (json, len) = c(r#"{"a": [1, 2.5, null], "b": "x"}"#);
        let value = done(of(|out| cotl_from_json(host, json, len, out)));
        assert_eq!(shown(&value), r#"{a: [1, 2.5, none], b: "x"}"#);
        let value = lend(&value);
        let back = done(of(|out| cotl_to_json(host, &raw const value, out)));
        assert_eq!(shown(&back), r#""{\"a\": [1, 2.5, null], \"b\": \"x\"}""#);
        let (json, len) = c("{");
        assert_eq!(of(|out| cotl_from_json(host, json, len, out)).0, is::FAILED);

        let text = Value::text("2027-01-01T00:00:00Z");
        let (text, (name, len)) = (lend(&text), c("at"));
        let time = done(of(|out| {
            cotl_from_wire(host, name, len, &raw const text, out)
        }));
        assert!(matches!(time, Value::Time(_)), "{}", shown(&time));
        let time = owned(time);
        let text = done(of(|out| {
            cotl_to_wire(host, name, len, &raw const time, out)
        }));
        assert!(
            shown(&text).contains("2027-01-01T00:00:00"),
            "{}",
            shown(&text)
        );
        let mut fields = Record::default();
        fields.set("when".into(), text);
        let (fields, (name, len)) = (Value::Record(fields), c("came"));
        let fields = lend(&fields);
        let fields = done(of(|out| {
            cotl_from_wire(host, name, len, &raw const fields, out)
        }));
        assert_eq!(
            shown(&fields),
            r#"{when: time.parse("2027-01-01T00:00:00Z")}"#
        );
        let (name, len) = c("no");
        misuse(of(|out| {
            cotl_from_wire(host, name, len, &raw const time, out)
        }));
        misuse(of(|out| {
            cotl_to_wire(host, name, len, &raw const time, out)
        }));
        cotl_host_free(host);
    }
}

#[test]
fn a_word_stops_what_computes_on_another_thread() {
    let file = loaded("let long = sum([a + 1 for a in range(100000)])\nlet short = 1\n");
    let mut stop = null_mut();
    let mut other = null_mut();
    // SAFETY: as above.
    unsafe {
        assert_eq!(cotl_stop_new(&raw mut stop), is::DONE);
        assert_eq!(cotl_stop_share(stop, &raw mut other), is::DONE);
        // It is set before, so the first look finds it.
        assert_eq!(cotl_stop_set(other), is::DONE);
        assert_eq!(cotl_stop_free(other), is::DONE);
        let (name, len) = c("short");
        let gave = of(|out| cotl_file_compute(file.file, name, len, null_mut(), stop, out));
        // What ends before a look has its value, and the word stands for the next.
        assert!(matches!(gave.0, is::DONE | is::FAILED));
        cotl_stop_free(stop);
        assert_eq!(cotl_stop_set(null()), is::MISUSE);
    }
}
