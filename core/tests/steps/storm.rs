//! Files of steps that are made from the grammar by a number, and what must hold of
//! every run of them: it ends, with everything that it asked answered; each block does
//! what it put off once; and what the run gives does not turn on the order in which a
//! host answers.

use super::*;

use cotl_made::steps::{Holds, file_of, files_of};

/// How many files a test makes: so many, or as many as `COTL_STORM` says, for a
/// longer run than that of every day.
fn files(every_day: u64) -> u64 {
    let asked = std::env::var("COTL_STORM").ok();
    asked
        .and_then(|count| count.parse().ok())
        .unwrap_or(every_day)
}

/// How often each block that began was tidied: the lines of `begin N` and of `tidy N`,
/// each sorted.
fn begun_and_tidied(asked: &[String]) -> (Vec<&str>, Vec<&str>) {
    let named = |before: &str| {
        let mut names: Vec<&str> = asked
            .iter()
            .filter_map(|line| line.strip_prefix(before))
            // Its number, and not what a deferred step says beside it.
            .map(|line| line.trim_end_matches('"').split(' ').next().unwrap_or(""))
            .collect();
        names.sort_unstable();
        names
    };
    (named(r#"say text="begin "#), named(r#"say text="tidy "#))
}

/// What a run of `main` asked of a host that answers in an order which a number
/// fixes, and that ends the run after so many answers where it is told to.
fn stormed(source: &str, limits: &str, order: u64, ends_after: Option<usize>) -> (Ran, usize) {
    stormed_of(&loaded(source, limits), order, ends_after)
}

/// The same of a file that is loaded, which may use others.
fn stormed_of(loaded: &Loaded, order: u64, ends_after: Option<usize>) -> (Ran, usize) {
    // The run is done by the engine and by the reference beside it, and the two are
    // held against each other, in a build with optimizations as in one without.
    let mut run = (loaded.start_checked("main", Record::default())).expect("`main`");
    // The last of the orders is that of a host that does every second action at once.
    let mut desk = Desk {
        at_hand: if order == 3 { 2 } else { 0 },
        ..Desk::default()
    };
    let begun = run.go(None, &mut desk, &Ahead(0));
    let first = First::Mixed(order);
    let (how, most) = overlaps_until(&mut desk, &mut run, begun, first, ends_after);
    let ran = Ran {
        asked: desk.asked,
        from: desk.from,
        how,
        units: run.units(),
        calls: run.calls(),
        spent: run.spent(),
    };
    (ran, most)
}

#[test]
fn files_made_from_the_grammar_end_and_tidy() {
    let wide = ", \"parallel\": 4";
    for seed in 0..files(400) {
        for holds in [Holds::Sure, Holds::Failing, Holds::Any] {
            let source = file_of(seed, holds);
            let what = |more: &str| format!("{holds:?} {seed} {more}\n{source}");
            // With a host that answers each thing before it goes on.
            let after = ran_at(&source, wide, "main", &[]);
            let (begun, tidied) = begun_and_tidied(&after.asked);
            assert_eq!(begun, tidied, "{}", what("one after another"));
            for order in 0..4 {
                // With answers in any order.
                let (ran, most) = stormed(&source, wide, order, None);
                let (begun, tidied) = begun_and_tidied(&ran.asked);
                assert_eq!(begun, tidied, "{}", what("in any order"));
                assert!(most <= 4, "{}", what("in any order"));
                if holds != Holds::Any {
                    assert_eq!(ran.how, after.how, "{}", what("in any order"));
                }
                if holds == Holds::Sure {
                    let counts = (ran.units, ran.calls);
                    assert_eq!(counts, (after.units, after.calls), "{}", what("counts"));
                }
                // With a host that ends the run after some answers: from then on
                // nothing is asked but deferred steps, and that streams be let go.
                let after_some = Some((seed as usize + order as usize * 7) % 12);
                let (ran, _) = stormed(&source, wide, order, after_some);
                let (begun, tidied) = begun_and_tidied(&ran.asked);
                assert_eq!(begun, tidied, "{}", what("ended"));
                let end = ran.asked.iter().position(|line| line == "end");
                for line in &ran.asked[end.map_or(ran.asked.len(), |end| end + 1)..] {
                    let line = line.strip_prefix("-> ").unwrap_or(line);
                    assert!(
                        line.starts_with(r#"say text="tidy "#) || line.starts_with("close s"),
                        "{}",
                        what(&format!("ended, and then asked `{line}`"))
                    );
                }
            }
        }
    }
}

#[test]
fn files_made_from_the_grammar_that_use_another() {
    let host = place(", \"parallel\": 4");
    for seed in 0..files(600) {
        for holds in [Holds::Sure, Holds::Any] {
            let [lib, source] = files_of(seed, holds);
            let what = || format!("{holds:?} {seed}\n{lib}\n{source}");
            let folder = [("lib.cotl", lib.as_str())];
            let loaded = load("steps.cotl", &source, &host, &mut Folder(&folder))
                .unwrap_or_else(|findings| panic!("{}\n{findings:#?}", what()));
            let (first, _) = stormed_of(&loaded, 0, None);
            let (begun, tidied) = begun_and_tidied(&first.asked);
            assert_eq!(begun, tidied, "{}", what());
            let (other, _) = stormed_of(&loaded, 1, None);
            if holds == Holds::Sure {
                assert_eq!(other.how, first.how, "{}", what());
            }
        }
    }
}

#[test]
fn files_made_from_the_grammar_at_their_limits() {
    for seed in 0..files(600) {
        let source = file_of(seed, Holds::Any);
        // Few calls and few units, so that a run reaches them at any of its steps.
        let (calls, units) = (2 + seed % 37, 10 + seed * 7 % 400);
        for (limits, calls) in [
            (
                format!(", \"parallel\": 8, \"calls\": {calls}"),
                Some(calls),
            ),
            (format!(", \"parallel\": 8, \"units\": {units}"), None),
            (
                format!(", \"parallel\": 2, \"units\": {units}, \"calls\": {calls}"),
                Some(calls),
            ),
        ] {
            for order in 0..6 {
                let what = format!("{seed} {order} {limits}\n{source}");
                let (ran, _) = stormed(&source, &limits, order, None);
                // A run makes no more calls than its place lets, and a tenth beside
                // them for what it put off.
                if let Some(calls) = calls {
                    assert!(ran.calls <= calls + calls.div_ceil(10), "{what}");
                }
                // A block that began is tidied, once, unless the run reached a limit.
                let (begun, tidied) = begun_and_tidied(&ran.asked);
                if !ran.how.starts_with("failed limit: ") {
                    assert_eq!(begun, tidied, "{what}");
                }
            }
        }
    }
}

/// What a run says that it spent is what a limit is held against: a place that lets a run
/// have just so much changes nothing of it, and at one that lets it have one less the run
/// reaches the limit.
#[test]
fn what_a_run_spent_is_the_least_limit_that_it_does_not_reach() {
    let mut reached = [0; 2];
    for seed in 0..files(400) {
        let source = file_of(seed, Holds::Any);
        for order in 0..2 {
            let whole = stormed(&source, ", \"parallel\": 8", order, None).0;
            let limits = [("units", whole.spent.units), ("calls", whole.spent.calls)];
            for (at, (name, most)) in limits.into_iter().enumerate() {
                let what = |most: u64| format!("{seed} {order} {name} {most}\n{source}");
                let held = |most: u64| {
                    let limits = format!(", \"parallel\": 8, \"{name}\": {most}");
                    stormed(&source, &limits, order, None).0
                };
                if most > 0 {
                    let just = held(most);
                    assert_eq!(just.asked, whole.asked, "{}", what(most));
                    assert_eq!(just.how, whole.how, "{}", what(most));
                    assert_eq!(just.spent, whole.spent, "{}", what(most));
                }
                // A place lets a run have one at least.
                if most > 1 {
                    let less = held(most - 1);
                    let spent = [less.spent.units, less.spent.calls][at];
                    assert_eq!(spent, most - 1, "{}", what(most - 1));
                    reached[at] += usize::from(less.how.starts_with("failed limit: "));
                }
            }
        }
    }
    assert!(reached.iter().all(|runs| *runs > 100), "{reached:?}");
}

/// What a run of `main` asked, with a host that answers each thing before it goes on. Where
/// `made_again` says so by a number, the run is written down before its answer comes, let go
/// and made again: how often is given back too.
fn written_down(loaded: &Loaded, made_again: Option<u64>) -> (Ran, usize) {
    let text = |record: &Record| written(&Value::Record(record.clone()));
    let mut run = (loaded.start_checked("main", Record::default())).expect("`main`");
    let mut desk = Desk::default();
    let mut needs = run.go(None, &mut desk, &Ahead(0));
    let (mut mixed, mut times) = (made_again.unwrap_or(0), 0);
    let how = loop {
        // What is written of a run is held to what is written of the same run by the
        // reference, wherever it waits.
        let record = run.written();
        let (mut id, reply) = match desk.answer(needs) {
            Ok(answer) => answer,
            Err(ended) => break how(&ended),
        };
        mixed = mixed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        if let Some(record) = record.filter(|_| made_again.is_some() && (mixed >> 33) % 3 == 0) {
            run = (loaded.resume(&record)).unwrap_or_else(|why| panic!("{why}\n{}", text(&record)));
            let anew = run.written().expect("the run that was made again waits");
            assert_eq!(text(&anew), text(&record));
            id = match run.waits().expect("it waits") {
                Waiting::Time { id, .. } | Waiting::Until { id, .. } | Waiting::Call { id, .. } => {
                    id
                }
            };
            times += 1;
        }
        needs = run.go(Some((id, reply)), &mut desk, &Ahead(0));
    };
    let ran = Ran {
        asked: desk.asked,
        from: desk.from,
        how,
        units: run.units(),
        calls: run.calls(),
        spent: run.spent(),
    };
    (ran, times)
}

#[test]
fn files_made_from_the_grammar_are_written_down_wherever_they_wait() {
    let mut times = 0;
    for seed in 0..files(400) {
        for holds in [Holds::Sure, Holds::Failing, Holds::Any] {
            let source = file_of(seed, holds);
            let loaded = loaded(&source, "");
            let (plain, _) = written_down(&loaded, None);
            let (again, made) = written_down(&loaded, Some(seed));
            let what = || format!("{holds:?} {seed}\n{source}");
            assert_eq!(plain.asked, again.asked, "{}", what());
            assert_eq!(plain.how, again.how, "{}", what());
            // The host may keep what it gave a run to be made again of, so the first change of
            // each list copies it, and counts that: the units are held to the reference alone,
            // which was made again of the same.
            assert_eq!(plain.calls, again.calls, "{}", what());
            times += made;
        }
    }
    // As many as this at the least, or the files wait where nothing can be written.
    assert!(times > 1_000, "{times}");
}
