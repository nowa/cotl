//! The word by which a host ends a run that computes ([`Run::stop_at`]): a run looks
//! at it every so many units, and a word that is set is a limit that the run has
//! reached.

use std::sync::atomic::{AtomicBool, Ordering};

use cotl_core::tools::{end_at_units, stopped_at};
use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    Reply, Run, UseError, Used, Value, load,
};

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn loaded(source: &str) -> Loaded {
    let place = r#"{"place": "run", "level": 3, "packs": ["desk"], "parallel": 8}"#;
    let packs = vec![Pack::from_json(cotl_made::DESK).expect("the pack")];
    let host = Host::new(Place::from_json(place).expect("the place"), packs).expect("the host");
    load("stop.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// A host that writes down what it is asked. It answers `say` at once, and an `echo`
/// when the run waits for its answers, the oldest first. Its fact `ticks` sets the
/// word, and with `refuses` fails with `limit` as well, as a fact of a host does that
/// was ended while it waited.
struct Desk {
    word: &'static AtomicBool,
    refuses: bool,
    asked: Vec<String>,
    open: Vec<(u32, Value)>,
    /// What an `echo` does when it is asked.
    at_echo: fn(&Desk),
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        assert_eq!(name, "ticks");
        self.word.store(true, Ordering::Relaxed);
        if self.refuses {
            return Err(Failure::new(FailureCode::Limit, "the host ends the run"));
        }
        Ok(Value::Int(1))
    }
}

impl Desk {
    fn new(word: &'static AtomicBool) -> Self {
        Self {
            word,
            refuses: false,
            asked: Vec::new(),
            open: Vec::new(),
            at_echo: |_| {},
        }
    }

    /// Goes on with a run to its end, and gives how it ended.
    fn goes_on(&mut self, run: &mut Run) -> String {
        let mut needs = run.go(None, self, &Ahead(0));
        loop {
            needs = match needs {
                Needs::Call {
                    id, action, args, ..
                } => {
                    let given = args
                        .get_str("text")
                        .or_else(|| args.get_str("value"))
                        .cloned()
                        .unwrap_or(Value::None);
                    let shown = match &given {
                        Value::Text(text) => text.as_str().to_owned(),
                        Value::Int(int) => int.to_string(),
                        other => format!("{other:?}"),
                    };
                    self.asked.push(format!("{action} {shown}"));
                    if &*action == "echo" {
                        (self.at_echo)(self);
                        self.open.push((id, given));
                        run.go(None, self, &Ahead(0))
                    } else {
                        run.go(Some((id, Reply::Gave(Value::None))), self, &Ahead(0))
                    }
                }
                Needs::Answers => {
                    let (id, given) = self.open.remove(0);
                    run.go(Some((id, Reply::Gave(given))), self, &Ahead(0))
                }
                Needs::Done(_) => return "done".to_owned(),
                Needs::Failed(failure) => {
                    return format!("failed {}: {}", failure.code.as_str(), failure.message);
                }
                other => panic!("{other:?}"),
            };
        }
    }
}

/// Runs `main` with a word, and gives what was asked and how the run ended.
fn ran(
    source: &str,
    word: &'static AtomicBool,
    set: bool,
    host: impl FnOnce(&mut Desk),
) -> (Vec<String>, String, bool) {
    let loaded = loaded(source);
    let mut run = loaded.start("main", Record::default()).expect("main");
    run.stop_at(word);
    word.store(set, Ordering::Relaxed);
    let mut desk = Desk::new(word);
    host(&mut desk);
    let how = desk.goes_on(&mut run);
    (desk.asked, how, run.is_stopped())
}

const ENDED: &str = "failed limit: the host ended the run";

#[test]
fn a_word_that_is_set_ends_a_run_that_computes() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  defer { say "left" }
  let n = 0
  while true { set n += 1 }
  say "never"
}
"#;
    let (asked, how, stopped) = ran(source, &WORD, true, |_| {});
    assert_eq!(asked, ["say left"]);
    assert_eq!(how, ENDED);
    assert!(stopped);
    // The run put the word back when it found it.
    assert!(!WORD.load(Ordering::Relaxed));

    // No `else` and no `??` takes that failure.
    let source = r#"
fn spin() { while true { } }
action main() {
  defer { say "left" }
  say text(spin() ?? "caught")
  _spins else { say "taken" }
  say "never"
}
action _spins() { while true { } }
"#;
    let (asked, how, stopped) = ran(source, &WORD, true, |_| {});
    assert_eq!(
        (asked, how.as_str(), stopped),
        (vec!["say left".to_owned()], ENDED, true)
    );
}

#[test]
fn a_word_that_is_not_set_changes_nothing() {
    static WORD: AtomicBool = AtomicBool::new(false);
    // More turns than a look is apart from the next, several times over.
    let source = r#"
action main() {
  let n = 0
  while n < 3000000 { set n += 1 }
  say text(n)
  set n = 0
  for a in range(20) {
    for b in range(100000) { set n += 1 }
  }
  say text(n)
}
"#;
    let loaded = loaded(source);
    let mut plain = loaded.start("main", Record::default()).expect("main");
    let how = Desk::new(&WORD).goes_on(&mut plain);
    let mut watched = loaded.start("main", Record::default()).expect("main");
    watched.stop_at(&WORD);
    let mut desk = Desk::new(&WORD);
    assert_eq!(
        (desk.goes_on(&mut watched), how.as_str()),
        ("done".to_owned(), "done")
    );
    assert_eq!(desk.asked, ["say 3000000", "say 2000000"]);
    assert_eq!(watched.units(), plain.units());
    assert!(watched.units() > 12_000_000, "{}", watched.units());
    assert!(!watched.is_stopped());
}

#[test]
fn a_word_that_is_set_once_more_ends_the_deferred_steps() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  defer { say "outer" }
  defer { _tidies }
  defer { say "inner" }
  while true { }
}
action _tidies() {
  say "tidies"
  let t = ticks
  while true { }
  say "never"
}
"#;
    // The deferred steps are done, the latest first. One of them reads the fact by
    // which this host sets its word again, and computes: it is ended, and those that
    // are left are not done.
    let (asked, how, stopped) = ran(source, &WORD, true, |_| {});
    assert_eq!(asked, ["say inner", "say tidies"]);
    assert_eq!((how.as_str(), stopped), (ENDED, true));
}

#[test]
fn a_word_ends_every_use_that_goes_on_beside() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  defer { say "left main" }
  _work n each n in [1, 2, 3, 4] concurrent 3
  say "never"
}
action _work(n: int) {
  defer { say f"left {n}" }
  if n == 2 { while true { } }
  echo n
  say f"done {n}"
}
"#;
    // The first use asks its host and waits. The host sets its word then, and the
    // second use computes: it is ended. The first is awaited, and fails where it next
    // goes on. The third had asked before the second came to its turn, and is ended
    // in the same way. The fourth never begins.
    let (asked, how, stopped) = ran(source, &WORD, false, |desk| {
        desk.at_echo = |desk| desk.word.store(true, Ordering::Relaxed);
    });
    assert_eq!((how.as_str(), stopped), (ENDED, true), "{asked:?}");
    assert!(asked.contains(&"say left 2".to_owned()), "{asked:?}");
    assert!(asked.contains(&"say left 1".to_owned()), "{asked:?}");
    assert!(asked.contains(&"say left main".to_owned()), "{asked:?}");
    assert!(
        !asked.iter().any(|line| line.starts_with("say done")),
        "{asked:?}"
    );
    assert!(!asked.iter().any(|line| line.ends_with(" 4")), "{asked:?}");
}

/// A use finds the word in what it computes before it asks anything, and the run awaits the one
/// beside it. It has the word by then: a host that puts it back, and ends the run in another
/// way, has ended the run all the same.
#[test]
fn a_word_that_is_put_back_while_a_use_is_awaited_has_ended_the_run() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  defer { say "left main" }
  echo spins(n) each n in [1, 2] concurrent 2
  say "never"
}
fn spins(n) {
  if n == 2 { while true { } }
  return n
}
"#;
    for ends in [false, true] {
        let loaded = loaded(source);
        let mut run = loaded.start("main", Record::default()).expect("main");
        run.stop_at(&WORD);
        let mut desk = Desk::new(&WORD);
        let Needs::Call { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
            panic!("the first use asks");
        };
        WORD.store(true, Ordering::Relaxed);
        assert!(matches!(run.go(None, &mut desk, &Ahead(0)), Needs::Answers));
        assert!(!WORD.load(Ordering::Relaxed), "the run has the word");
        if ends {
            let needs = run.end(&mut desk, &Ahead(0));
            assert!(
                matches!(needs, Needs::Call { deferred: true, .. }),
                "{needs:?}"
            );
            continue;
        }
        let gave = Some((id, Reply::Gave(Value::None)));
        let Needs::Call { id, deferred, .. } = run.go(gave, &mut desk, &Ahead(0)) else {
            panic!("the deferred step of the run is done");
        };
        assert!(deferred);
        let over = run.go(Some((id, Reply::Gave(Value::None))), &mut desk, &Ahead(0));
        assert!(matches!(over, Needs::Failed(_)), "{over:?}");
        assert!(run.is_stopped());
    }
}

#[test]
fn a_fact_that_fails_with_a_limit_while_the_word_is_set_ends_the_run() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = r#"
action main() {
  defer { say "left" }
  say text(ticks ?? 0)
  say "never"
}
"#;
    let (asked, how, stopped) = ran(source, &WORD, false, |desk| desk.refuses = true);
    assert_eq!(asked, ["say left"]);
    assert_eq!(how, "failed limit: the host ends the run");
    assert!(stopped);
    assert!(!WORD.load(Ordering::Relaxed));
}

#[test]
fn a_run_ends_by_its_units_where_a_word_ended_it() {
    static WORD: AtomicBool = AtomicBool::new(false);
    static NONE: AtomicBool = AtomicBool::new(false);
    static IDLE: AtomicBool = AtomicBool::new(false);
    // One that computes in its steps, one within a function that computes much between
    // two looks, and one whose deferred step is ended as well: `ticks` sets the word.
    for source in [
        r#"
action main() {
  let n = ticks
  defer { say "left" }
  while true {
    set n += 1
    if n % 100000 == 0 { say text(n) }
  }
}
"#,
        r#"
fn spin(n) {
  let all = range(5000)
  while true { let a = sum([x + n for x in all]) }
}
action main() { say text(spin(ticks)) }
"#,
        r#"
action main() {
  defer { say "outer" }
  defer { _tidies }
  let n = ticks
  while true { }
}
action _tidies() {
  let n = ticks
  while true { set n += 1 }
}
"#,
    ] {
        let loaded = loaded(source);
        let mut then = loaded.start("main", Record::default()).expect("main");
        then.stop_at(&WORD);
        WORD.store(false, Ordering::Relaxed);
        let mut desk = Desk::new(&WORD);
        let how = desk.goes_on(&mut then);
        assert_eq!(how, ENDED, "{source}");
        let stopped = stopped_at(&then).to_vec();
        assert_eq!(stopped.len(), source.matches("ticks").count(), "{source}");

        // No word is set for the second run, which is told the units alone, or with a word
        // that stays unset before them or behind them.
        let turned: Vec<u64> = stopped.iter().rev().copied().collect();
        for (units, before, behind) in [
            (&stopped, false, false),
            (&turned, false, false),
            (&stopped, true, false),
            (&stopped, false, true),
        ] {
            let mut again = loaded.start("main", Record::default()).expect("main");
            if before {
                again.stop_at(&IDLE);
            }
            end_at_units(&mut again, units.clone());
            if behind {
                again.stop_at(&IDLE);
            }
            let mut other = Desk::new(&NONE);
            assert_eq!(other.goes_on(&mut again), how, "{source}");
            assert_eq!(other.asked, desk.asked, "{source}");
            assert_eq!(stopped_at(&again), stopped, "{source}");
            assert_eq!(again.units(), then.units(), "{source}");
            assert!(again.is_stopped());
        }
    }
    // Units that are taken back, and those that a run does not come to, end nothing.
    let loaded = loaded("action main() {\n  let n = 0\n  while n < 100000 { set n += 1 }\n}\n");
    for (first, second) in [(vec![5000], vec![]), (vec![u64::MAX], vec![9_000_000])] {
        let mut run = loaded.start("main", Record::default()).expect("main");
        end_at_units(&mut run, first);
        end_at_units(&mut run, second);
        assert_eq!(Desk::new(&NONE).goes_on(&mut run), "done");
        assert!(stopped_at(&run).is_empty());
    }
}

/// A host may say both in the middle of a run, where the run counts already: whichever it
/// says last leaves the other as it was.
#[test]
fn what_a_host_says_of_the_end_in_the_middle_of_a_run_holds_together() {
    static WORD: AtomicBool = AtomicBool::new(false);
    const MOST: u64 = 50_000;
    let loaded = loaded(
        "action main() {\n  say \"here\"\n  let n = 0\n  while n < 600000 { set n += 1 }\n}\n",
    );
    for by_word in [false, true] {
        let mut ended = Vec::new();
        for word_last in [false, true] {
            WORD.store(false, Ordering::Relaxed);
            let mut run = loaded.start("main", Record::default()).expect("main");
            let mut desk = Desk::new(&WORD);
            let Needs::Call { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
                panic!("the run asks for `say` first");
            };
            // Where the word is what ends the run, the units are far off.
            let units = vec![if by_word { u64::MAX } else { MOST }];
            if word_last {
                end_at_units(&mut run, units);
                run.stop_at(&WORD);
            } else {
                run.stop_at(&WORD);
                end_at_units(&mut run, units);
            }
            WORD.store(by_word, Ordering::Relaxed);
            let answer = Reply::Gave(Value::None);
            let Needs::Failed(failure) = run.go(Some((id, answer)), &mut desk, &Ahead(0)) else {
                panic!("the run ends by itself");
            };
            assert_eq!(failure.code, FailureCode::Limit);
            ended.push(stopped_at(&run).to_vec());
        }
        assert_eq!(ended[0].len(), 1);
        assert_eq!(ended[0], ended[1], "{by_word}");
        assert!(
            by_word || (MOST..MOST + 100).contains(&ended[0][0]),
            "{ended:?}"
        );
    }
}

/// A `let` that is computed looks at a word of the host as well ([`Loaded::compute_until`]), and
/// puts it back.
#[test]
fn the_word_ends_a_value_that_is_computed() {
    static WORD: AtomicBool = AtomicBool::new(false);
    let source = "fn same(a) = len([b for b in range(1_000) where a == b])\n\
        let long = len([same(a) for a in range(3_000)])\n\
        let short = 1 + 1\n\
        let wrong = 1 / 0\n";
    let loaded = loaded(source);
    let mut desk = Desk::new(&WORD);
    let mut until = |name: &str| loaded.compute_until(name, &WORD, &mut desk, &Ahead(0));
    assert!(until("nothing").is_none());
    let whole = until("long").expect("a `let`");
    assert!(matches!(whole.value, Ok(Value::Int(3_000))));
    WORD.store(true, Ordering::Relaxed);
    let ended = until("long").expect("a `let`");
    let failure = ended.value.expect_err("it was ended");
    assert_eq!(failure.code, FailureCode::Limit);
    assert!(
        ended.units < whole.units,
        "{} of {}",
        ended.units,
        whole.units
    );
    assert!(!WORD.load(Ordering::Relaxed), "the word is put back");
    // A value that ends before it looks leaves the word as it is, and so does one that fails.
    WORD.store(true, Ordering::Relaxed);
    assert!(matches!(
        until("short").map(|short| short.value),
        Some(Ok(Value::Int(2)))
    ));
    assert!(until("wrong").is_some_and(|wrong| wrong.value.is_err()));
    assert!(WORD.load(Ordering::Relaxed), "nothing was ended by it");
}
