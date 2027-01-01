use super::*;
use crate::run::{
    cotl_need_args, cotl_need_id, cotl_need_name, cotl_need_named, cotl_need_stream,
    cotl_need_time, cotl_run_calls, cotl_run_end, cotl_run_resume, cotl_run_save, cotl_run_stop_at,
    cotl_run_units,
};
use crate::stop::{cotl_stop_free, cotl_stop_new, cotl_stop_set};
use crate::value::read;

/// What a run needs, as the host reads it.
fn need(run: &Going) -> (u32, String, String) {
    // SAFETY: as in the other tests.
    unsafe {
        let (mut len, mut count) = (0, 0);
        let name = cotl_need_name(run.0, &raw mut len);
        let name = crate::entry::text(name, len, "the name")
            .unwrap()
            .to_owned();
        let args = cotl_need_args(run.0, &raw mut count);
        let args = shown(&Value::list(given(args, count)));
        (cotl_need_id(run.0), name, args)
    }
}

fn saved(run: &Going) -> (c_int, Value) {
    // SAFETY: as above.
    of(|out| unsafe { cotl_run_save(run.0, out) })
}

fn end(run: &Going, game: &mut Game) -> (c_int, Value) {
    let user = std::ptr::from_mut(game).cast();
    // SAFETY: as above.
    of(|out| unsafe { cotl_run_end(run.0, user, out) })
}

#[test]
fn a_run_goes_on_past_what_is_done_at_once() {
    let file = loaded(
        "action main() {\n  hp.add 3 as now\n  hp.add 4 why=none\n  hp.add why=\"x\" n=5\n  show f\"{now} {hp}\"\n  return hp\n}\n",
    );
    let (run, mut game) = (start(&file, "main"), Game::default());
    assert_eq!(shown(&done(run.go(&mut game))), "12");
    assert_eq!(
        game.said,
        [
            "hp.add 3, why none 0",
            "hp.add 4, why none 1",
            "hp.add 5, why \"x\" 1",
            "show \"3 12\"",
        ]
    );
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_run_calls(run.0) }, 4);
    // SAFETY: as above.
    assert!(unsafe { cotl_run_units(run.0) } > 4);
    assert_eq!(misuse(run.go(&mut game)), "the run has ended");
    assert_eq!(misuse(end(&run, &mut game)), "the run has ended");
}

#[test]
fn a_failure_of_the_host_is_taken_by_the_file() {
    let file = loaded(
        "action main() {\n  hp.add 101 else { return [failed.code, failed.message, failed.final] }\n}\naction fails() { hp.add 101 }\n",
    );
    let mut game = Game::default();
    assert_eq!(
        shown(&done(start(&file, "main").go(&mut game))),
        r#"["too_much", "at most 100 at a time", true]"#
    );
    let (number, failure) = start(&file, "fails").go(&mut game);
    assert_eq!(number, is::FAILED);
    let said = shown(&failure);
    assert_eq!(
        said,
        r#"{code: "too_much", message: "at most 100 at a time", by: "host", file: "main.cotl", line: 4, final: true}"#
    );
}

#[test]
fn a_call_that_is_done_later_is_answered() {
    let file = loaded(
        "action main() {\n  slow 7 as a\n  show \"between\"\n  slow as b\n  return [a, b]\n}\n",
    );
    let (run, mut game) = (start(&file, "main"), Game::default());
    assert_eq!(need(&run), (0, String::new(), "[]".to_owned()));
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    let (first, name, args) = need(&run);
    assert_eq!((&*name, &*args), ("slow", "[7]"));
    // SAFETY: as above.
    let named = done(of(|out| unsafe { cotl_need_named(run.0, out) }));
    assert_eq!(shown(&named), "{n: 7}");

    // What is no answer to it changes nothing.
    assert_eq!(
        misuse(run.go(&mut game)),
        format!("the run waits for an answer to {first}")
    );
    misuse(run.answer(&mut game, first + 1, is::GAVE, None));
    misuse(run.answer(&mut game, first, is::GO, None));
    misuse(run.answer(&mut game, first, is::DONE, None));
    misuse(run.answer(&mut game, first, is::FAILED, Some(Value::Int(1))));
    assert_eq!(need(&run).0, first);
    assert_eq!(game.said, [""; 0]);

    assert_eq!(
        run.answer(&mut game, first, is::GAVE, Some(Value::text("one")))
            .0,
        is::NEEDS_CALL
    );
    assert_eq!(game.said, ["show \"between\""]);
    let (second, _, args) = need(&run);
    assert_eq!(args, "[none]");
    misuse(run.answer(&mut game, first, is::GAVE, None));
    let gave = done(run.answer(&mut game, second, is::GAVE, None));
    assert_eq!(shown(&gave), r#"["one", none]"#);
    assert_eq!(need(&run), (0, String::new(), "[]".to_owned()));
}

#[test]
fn waits_and_streams_are_asked_for() {
    let file = loaded(
        "action main() {\n  wait 2s\n  wait until hp > 3 up to 5s else { show \"late\" }\n  let all = []\n  for d in draws { set all += [d]; if len(all) == 2 { break } }\n  return all\n}\n",
    );
    let (run, mut game) = (start(&file, "main"), Game::default());
    // SAFETY: as above.
    let time = || unsafe { cotl_need_time(run.0) };
    // SAFETY: as above.
    let stream = || unsafe { cotl_need_stream(run.0) };
    assert_eq!(run.go(&mut game).0, is::NEEDS_WAIT);
    assert_eq!(time(), 2_000_000);
    misuse(run.answer(&mut game, need(&run).0, is::AT_LIMIT, None));
    assert_eq!(
        run.answer(&mut game, need(&run).0, is::GO, None).0,
        is::NEEDS_UNTIL
    );
    assert_eq!(time(), 5_000_000);
    // A fact has changed, and not enough.
    assert_eq!(
        run.answer(&mut game, need(&run).0, is::GO, None).0,
        is::NEEDS_UNTIL
    );
    assert_eq!(
        run.answer(&mut game, need(&run).0, is::AT_LIMIT, None).0,
        is::NEEDS_NEXT
    );
    assert_eq!(game.said, ["show \"late\""]);
    let (id, name, _) = need(&run);
    assert_eq!(name, "draws");
    let first = stream();
    assert_eq!(
        run.answer(&mut game, id, is::GAVE, Some(Value::Int(1))).0,
        is::NEEDS_NEXT
    );
    let (id, name, _) = need(&run);
    assert_eq!((&*name, stream()), ("", first));
    assert!(saved(&run).0 == is::FAILED);
    assert_eq!(
        run.answer(&mut game, id, is::GAVE, Some(Value::Int(2))).0,
        is::NEEDS_CLOSE
    );
    assert_eq!(stream(), first);
    misuse(run.answer(&mut game, need(&run).0, is::FAILED, None));
    assert_eq!(
        shown(&done(run.answer(&mut game, need(&run).0, is::GO, None))),
        "[1, 2]"
    );
}

/// The uses of a call that go on side by side ask one after another, and are answered in any
/// order.
#[test]
fn calls_side_by_side_are_answered_in_any_order() {
    let file = loaded(
        "action main() {\n  slow n each n in [1, 2, 3] concurrent 2 as all\n  return all\n}\n",
    );
    let (run, mut game) = (start(&file, "main"), Game::default());
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    let (one, _, _) = need(&run);
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    let (two, _, args) = need(&run);
    assert_eq!(args, "[2]");
    assert_eq!(run.go(&mut game).0, is::NEEDS_ANSWERS);
    assert_eq!(saved(&run).0, is::FAILED);
    assert_eq!(
        run.answer(&mut game, two, is::GAVE, Some(Value::text("b")))
            .0,
        is::NEEDS_CALL
    );
    let (three, _, args) = need(&run);
    assert_eq!(args, "[3]");
    misuse(run.answer(&mut game, two, is::GAVE, None));
    assert_eq!(
        run.answer(&mut game, three, is::GAVE, Some(Value::text("c")))
            .0,
        is::NEEDS_ANSWERS
    );
    let all = done(run.answer(&mut game, one, is::GAVE, Some(Value::text("a"))));
    assert_eq!(shown(&all), r#"["a", "b", "c"]"#);
}

#[test]
fn a_run_that_is_ended_does_its_deferred_steps() {
    let file = loaded(
        "action main() {\n  defer { slow 9; show \"tidy\" }\n  slow 1\n  show \"never\"\n}\n",
    );
    let (run, mut game) = (start(&file, "main"), Game::default());
    assert_eq!(run.go(&mut game).0, is::NEEDS_CALL);
    assert_eq!(end(&run, &mut game).0, is::NEEDS_CALL);
    assert_eq!(need(&run).2, "[9]");
    let (number, said) = saved(&run);
    assert_eq!(number, is::FAILED);
    assert!(shown(&said).contains("refused"), "{}", shown(&said));
    assert_eq!(
        run.answer(&mut game, need(&run).0, is::GAVE, None).0,
        is::STOPPED
    );
    assert_eq!(game.said, ["show \"tidy\""]);
}

#[test]
fn a_run_is_put_away_and_goes_on() {
    let source = "action main() {\n  let pause = 90s\n  hp.add 2\n  wait 5s\n  slow 3 as a\n  show pause\n  return [a, hp]\n}\n";
    let file = loaded(source);
    let (run, mut game) = (start(&file, "main"), Game::default());
    assert_eq!(saved(&run).0, is::FAILED);
    assert_eq!(run.go(&mut game).0, is::NEEDS_WAIT);
    let away = done(saved(&run));
    let Value::Text(away) = away else {
        panic!("no text")
    };
    drop(run);

    let resume = |file: &Loaded, text: &str| {
        let (mut run, (text, len)) = (null_mut(), c(text));
        // SAFETY: as above.
        let gave = of(|out| unsafe { cotl_run_resume(file.file, text, len, &raw mut run, out) });
        (gave, Going(run))
    };
    // Another host has the same file.
    let again = loaded(source);
    let (gave, run) = resume(&again, away.as_str());
    assert_eq!(gave.0, is::NEEDS_WAIT);
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_need_time(run.0) }, 5_000_000);
    assert_eq!(
        run.answer(&mut game, need(&run).0, is::GO, None).0,
        is::NEEDS_CALL
    );
    let Value::Text(away) = done(saved(&run)) else {
        panic!("no text")
    };
    let (gave, run) = resume(&again, away.as_str());
    assert_eq!(gave.0, is::NEEDS_CALL);
    assert_eq!((&*need(&run).1, &*need(&run).2), ("slow", "[3]"));
    let ended = done(run.answer(&mut game, need(&run).0, is::GAVE, Some(Value::Int(8))));
    assert_eq!(shown(&ended), "[8, 2]");
    // What was a duration is one still.
    assert_eq!(game.said, ["hp.add 2, why none 0", "show 90s"]);

    let other = loaded(&source.replace("90s", "91s"));
    let (gave, run) = resume(&other, away.as_str());
    assert_eq!(gave.0, is::FAILED);
    assert!(run.0.is_null());
    assert!(
        shown(&gave.1).contains("is another one than when"),
        "{}",
        shown(&gave.1)
    );
    // The same bytes with one behind them.
    let (head, bytes) = away.as_str().rsplit_once(' ').expect("a mark before it");
    let mut bytes = cotl_core::tools::read_base64(bytes).expect("base64");
    bytes.push(0);
    let mut longer = format!("{head} ");
    cotl_core::tools::write_base64(&bytes, &mut longer);
    for text in [
        "",
        "cotl run 2 x y",
        "cotl run 1 x",
        "cotl run 2 x",
        &away.as_str()[..away.len() - 8],
        &longer,
    ] {
        let ((number, said), _) = resume(&again, text);
        assert_eq!(number, is::FAILED, "{text}");
        assert!(shown(&said).contains("no run that was put away"), "{text}");
    }
}

/// The library of 0.2.4 wrote its texts with another hash. Each line is one of its texts, at
/// the `wait 5s` of this file and at its `slow 3`.
#[test]
fn a_run_that_an_earlier_library_put_away_goes_on() {
    let source = "action main() {\n  let pause = 90s\n  hp.add 2\n  wait 5s\n  slow 3 as a\n  show pause\n  return [a, hp]\n}\n";
    let resume = |source: &str, text: &str| {
        let file = loaded(source);
        let (mut run, (text, len)) = (null_mut(), c(text));
        // SAFETY: as above.
        let gave = of(|out| unsafe { cotl_run_resume(file.file, text, len, &raw mut run, out) });
        (gave, file, Going(run))
    };
    let away: Vec<&str> = include_str!("put-away-0.2.4.txt").lines().collect();
    let ((number, said), _file, run) = resume(source, away[0]);
    assert_eq!(number, is::NEEDS_WAIT, "{}", shown(&said));
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_need_time(run.0) }, 5_000_000);
    // What is put away of it now is in the form of this version.
    let Value::Text(now) = done(saved(&run)) else {
        panic!("no text")
    };
    assert!(now.as_str().starts_with("cotl run 2 "));
    let ((number, _), _file, run) = resume(source, now.as_str());
    assert_eq!(number, is::NEEDS_WAIT);
    // SAFETY: as above.
    assert_eq!(unsafe { cotl_need_time(run.0) }, 5_000_000);

    let ((number, _), _file, run) = resume(source, away[1]);
    assert_eq!(number, is::NEEDS_CALL);
    assert_eq!((&*need(&run).1, &*need(&run).2), ("slow", "[3]"));
    let other = source.replace("90s", "91s");
    for text in &away {
        let ((number, said), ..) = resume(&other, text);
        assert_eq!(number, is::FAILED);
        assert!(shown(&said).contains("is another one than when"));
    }
    let ((number, said), ..) = resume(source, &away[0][..away[0].len() - 8]);
    assert_eq!(number, is::FAILED);
    assert!(shown(&said).contains("no run that was put away"));
}

/// A function may use anything else, and not the run that called it.
#[test]
fn a_function_does_not_use_its_own_run() {
    unsafe extern "C" fn meddles(
        call: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as in the other tests.
        unsafe {
            let game = game(call);
            let run = game.run.expect("the run");
            let user = std::ptr::from_mut(game).cast();
            let go = misuse(of(|out| {
                cotl_run_go(run, user, 0, is::NOTHING, null(), out)
            }));
            assert_eq!(go, "the run is used by a function that it has called");
            misuse(of(|out| cotl_run_end(run, user, out)));
            misuse(of(|out| cotl_run_save(run, out)));
            assert_eq!(cotl_run_free(run), is::MISUSE);
            assert_eq!(cotl_run_units(run), 0);
            game.said.push("meddled".to_owned());
        }
        is::DONE
    }
    let mut functions = FUNCTIONS.to_vec();
    functions[5].1 = meddles;
    let host = host_at(PLACE, &[PACK], &functions);
    let (gave, file) = load(host, "action main() { show 1; return 5 }", None);
    done(gave);
    let file = Loaded { host, file };
    let run = start(&file, "main");
    let mut game = Game {
        run: Some(run.0),
        ..Game::default()
    };
    assert_eq!(shown(&done(run.go(&mut game))), "5");
    assert_eq!(game.said, ["meddled"]);
}

/// Each use of `show` makes a run of the same file and goes on with it.
#[test]
fn runs_stand_so_deep_in_one_another() {
    use std::cell::Cell;
    thread_local! {
        static FILE: Cell<*mut cotl_file> = const { Cell::new(null_mut()) };
    }
    unsafe extern "C" fn again(
        call: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as in the other tests.
        unsafe {
            let game = game(call);
            game.hp += 1;
            let (mut run, (main, len)) = (null_mut(), c("main"));
            done(of(|out| {
                cotl_run_start(FILE.get(), main, len, null(), &raw mut run, out)
            }));
            let (number, gave) = Going(run).go(game);
            crate::value::write(out, gave);
            number
        }
    }
    let mut functions = FUNCTIONS.to_vec();
    functions[5].1 = again;
    let host = host_at(PLACE, &[PACK], &functions);
    let (gave, file) = load(host, "action main() { show 1 }", None);
    done(gave);
    FILE.set(file);
    let file = Loaded { host, file };
    let mut game = Game::default();
    let (number, failure) = start(&file, "main").go(&mut game);
    assert_eq!((number, game.hp), (is::FAILED, 16));
    let said = shown(&failure);
    assert!(
        said.contains(r#"code: "limit""#) && said.contains("16 deep"),
        "{said}"
    );
    // The thread is back at the beginning.
    game.hp = 0;
    assert_eq!(start(&file, "main").go(&mut game).0, is::FAILED);
    assert_eq!(game.hp, 16);
}

/// A wrong function voids the run: an `else` of the file would hide it.
#[test]
fn a_wrong_function_voids_the_run() {
    unsafe extern "C" fn gives_its_argument(
        _: *const cotl_call,
        args: *const cotl_value,
        _: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: there is one argument and a place.
        unsafe { out.write(*args) };
        is::DONE
    }
    let mut functions = FUNCTIONS.to_vec();
    functions[5].1 = gives_its_argument;
    let host = host_at(PLACE, &[PACK], &functions);
    let source = "action main() {\n  defer { hp.add 1 }\n  show 4 as n\n  hp.add n\n  show \"a\" else { return 1 }\n  hp.add 50\n}\n";
    let (gave, file) = load(host, source, None);
    done(gave);
    let file = Loaded { host, file };
    let (run, mut game) = (start(&file, "main"), Game::default());
    let what = misuse(run.go(&mut game));
    assert!(
        what.starts_with("the function of `show` gave: a value that is lent"),
        "{what}"
    );
    // A number may be given on, and nothing was called after the text.
    assert_eq!(game.hp, 4);
    assert!(misuse(run.go(&mut game)).starts_with("the run can only be freed"));
    assert!(misuse(end(&run, &mut game)).starts_with("the run can only be freed"));
}

#[test]
fn a_word_ends_a_run_between_two_calls() {
    use std::cell::Cell;
    thread_local! {
        static STOP: Cell<*mut crate::stop::cotl_stop> = const { Cell::new(null_mut()) };
    }
    unsafe extern "C" fn sets(
        call: *const cotl_call,
        _: *const cotl_value,
        _: usize,
        _: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as in the other tests.
        unsafe {
            game(call).said.push("show".to_owned());
            cotl_stop_set(STOP.get());
        }
        is::DONE
    }
    let mut functions = FUNCTIONS.to_vec();
    functions[5].1 = sets;
    let host = host_at(PLACE, &[PACK], &functions);
    let source = "action main() {\n  defer { hp.add 1 }\n  show \"a\"\n  hp.add 2 else { hp.add 3 }\n  hp.add 4\n}\n";
    let (gave, file) = load(host, source, None);
    done(gave);
    let file = Loaded { host, file };
    let (run, mut game, mut stop) = (start(&file, "main"), Game::default(), null_mut());
    // SAFETY: as above.
    unsafe {
        cotl_stop_new(&raw mut stop);
        STOP.set(stop);
        assert_eq!(cotl_run_stop_at(run.0, stop), is::DONE);
        assert_eq!(cotl_run_stop_at(run.0, null()), is::MISUSE);
        // The run has its own hold.
        let (number, failure) = run.go(&mut game);
        cotl_stop_free(stop);
        assert_eq!(number, is::FAILED);
        assert!(
            shown(&failure).contains(r#"code: "limit""#),
            "{}",
            shown(&failure)
        );
    }
    // Only the deferred step was done after it.
    assert_eq!(game.said, ["show", "hp.add 1, why none 0"]);
}

#[test]
fn a_run_stays_on_its_thread() {
    let file = loaded("action main() { show 1 }");
    let run = start(&file, "main");
    let (run_at, file_at) = (run.0.addr(), file.file.addr());
    let thread = std::thread::spawn(move || {
        let (run, file) = (run_at as *mut cotl_run, file_at as *mut cotl_file);
        let mut game = Game::default();
        let run = std::mem::ManuallyDrop::new(Going(run));
        // SAFETY: both stand, and the other thread waits.
        unsafe {
            assert_eq!(
                misuse(run.go(&mut game)),
                "the run is used on another thread than its own"
            );
            assert_eq!(cotl_run_free(run.0), is::MISUSE);
            assert_eq!(cotl_file_free(file), is::MISUSE);
            let (mut other, (main, len)) = (null_mut(), c("main"));
            misuse(of(|out| {
                cotl_run_start(file, main, len, null(), &raw mut other, out)
            }));
        }
    });
    thread.join().expect("the thread");
    assert_eq!(run.go(&mut Game::default()).0, is::DONE);
}

/// What the two functions of a host keep.
mod keeping {
    use super::*;
    use crate::host::cotl_host_keeps;
    use std::cell::RefCell;

    thread_local! {
        static KEPT: RefCell<Vec<(String, Value)>> = const { RefCell::new(Vec::new()) };
    }

    unsafe extern "C" fn kept(
        _: *mut c_void,
        _: *mut c_void,
        file: *const c_char,
        file_len: usize,
        name: *const c_char,
        name_len: usize,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: the library gives two texts and a place.
        unsafe {
            let file = crate::entry::text(file, file_len, "the file").unwrap();
            let name = crate::entry::text(name, name_len, "the name").unwrap();
            let sought = format!("{file} {name}");
            let found = KEPT.with_borrow(|all| {
                let found = all.iter().find(|(name, _)| *name == sought);
                found.map(|(_, value)| value.clone())
            });
            match found {
                Some(value) => {
                    crate::value::write(out, value);
                    is::DONE
                }
                None => is::NOTHING,
            }
        }
    }

    unsafe extern "C" fn keep(
        _: *mut c_void,
        _: *mut c_void,
        file: *const c_char,
        file_len: usize,
        name: *const c_char,
        name_len: usize,
        value: *const cotl_value,
        out: *mut cotl_value,
    ) -> c_int {
        // SAFETY: as above.
        unsafe {
            let file = crate::entry::text(file, file_len, "the file").unwrap();
            let name = crate::entry::text(name, name_len, "the name").unwrap();
            let value = read(value).unwrap();
            if shown(&value) == "\"no\"" {
                let ((code, code_len), (message, len)) = (c("refused"), c("the disk is full"));
                return crate::value::cotl_failure(code, code_len, message, len, 0, out);
            }
            let name = format!("{file} {name}");
            KEPT.with_borrow_mut(|all| {
                all.retain(|(of, _)| *of != name);
                all.push((name, value));
            });
        }
        is::DONE
    }

    const PLACE: &str =
        r#"{"place": "run", "level": 3, "packs": ["game"], "keeps": true, "limits": {"kept": 60}}"#;

    fn keeps(source: &str, with_functions: bool) -> Loaded {
        let mut host = null_mut();
        // SAFETY: as above.
        unsafe {
            let ((place, place_len), (pack, pack_len)) = (c(PLACE), c(PACK));
            done(of(|out| {
                cotl_host_new(place, place_len, &raw mut host, out)
            }));
            done(of(|out| cotl_host_pack(host, pack, pack_len, out)));
            for (name, function) in FUNCTIONS {
                let (name, len) = c(name);
                done(of(|out| {
                    cotl_host_fn(host, name, len, Some(function), null_mut(), out)
                }));
            }
            if with_functions {
                assert_eq!(
                    cotl_host_keeps(host, Some(kept), Some(keep), null_mut()),
                    is::DONE
                );
            }
            done(of(|out| cotl_host_ready(host, out)));
        }
        let (gave, file) = load(host, source, None);
        done(gave);
        Loaded { host, file }
    }

    #[test]
    fn a_kept_value_is_read_and_kept_by_the_host() {
        let file = keeps(
            "keep wins = 0\nkeep name = \"\"\naction main(t) {\n  set wins += 1\n  set name = t\n  return [wins, name]\n}\n",
            true,
        );
        let mut game = Game::default();
        let run = |text: &str, game: &mut Game| {
            let mut args = Record::default();
            args.set("t".into(), Value::text(text));
            let args = crate::value::lend(&Value::Record(args.clone()));
            let (mut run, (main, len)) = (null_mut(), c("main"));
            // SAFETY: as above, and the record stands until the run has started.
            done(of(|out| unsafe {
                cotl_run_start(file.file, main, len, &raw const args, &raw mut run, out)
            }));
            Going(run).go(game)
        };
        assert_eq!(shown(&done(run("a", &mut game))), "[1, \"a\"]");
        assert_eq!(shown(&done(run("b", &mut game))), "[2, \"b\"]");
        let kept = || KEPT.with_borrow(|all| all.iter().map(|(_, v)| shown(v)).collect::<Vec<_>>());
        assert_eq!(kept(), ["2", "\"b\""]);
        // The host could not keep it.
        let (number, failure) = run("no", &mut game);
        assert_eq!(number, is::FAILED);
        assert!(
            shown(&failure).contains("the disk is full"),
            "{}",
            shown(&failure)
        );
        // What is more than the place keeps never comes to the host: `name`, 51 bytes with its
        // marks, and `wins` with one digit are 60 with their names, and one more is 61.
        assert_eq!(run(&"x".repeat(50), &mut game).0, is::FAILED);
        // `wins` was kept last, and `name` stands before it as it was.
        assert_eq!(kept(), ["\"b\"", "4"]);
        assert_eq!(run(&"x".repeat(49), &mut game).0, is::DONE);
    }

    #[test]
    fn a_file_that_keeps_needs_the_functions() {
        let file = keeps("keep wins = 0\naction main() { set wins += 1 }\n", false);
        let gave = start(&file, "main").go(&mut Game::default());
        assert_eq!(
            misuse(gave),
            "the file has kept values, and `cotl_host_keeps` was not called"
        );
    }
}
