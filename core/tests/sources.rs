//! What `cotl effects` says of where a use comes from (RFC 0017, "Sources of a use").

#[path = "sources/asked.rs"]
mod asked;
#[path = "sources/slow.rs"]
mod slow;
#[path = "sources/worlds.rs"]
mod worlds;

use std::collections::BTreeMap;

use cotl_core::tools::{Way, leave_out};
use cotl_made::{Bytes, Numbers, flows};
use worlds::{Counted, Held, Miss};

/// What was found in many programs: the misses of each, by its number.
#[derive(Default)]
struct Found {
    count: Counted,
    refused: usize,
    /// How many have a use with more sources than are named.
    any: usize,
    misses: BTreeMap<u64, Miss>,
}

/// Holds the programs of these numbers against runs, without one of the ways.
fn held(numbers: std::ops::Range<u64>, left_out: Option<Way>) -> Found {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|worker| {
                let numbers = numbers.clone().skip(worker).step_by(threads);
                scope.spawn(move || {
                    leave_out(left_out);
                    let host = worlds::host();
                    let mut found = Found::default();
                    for number in numbers {
                        let program = flows::program(Numbers(number));
                        let Some(held) = Held::new(&program, &host) else {
                            found.refused += 1;
                            continue;
                        };
                        found.any += usize::from(held.has_any());
                        let misses = held.hold(number, &mut found.count);
                        found
                            .misses
                            .extend(misses.into_iter().next().map(|miss| (number, miss)));
                    }
                    found
                })
            })
            .collect();
        let mut all = Found::default();
        for worker in workers {
            let found = worker.join().expect("a worker");
            all.refused += found.refused;
            all.any += found.any;
            all.count.runs += found.count.runs;
            all.count.marks += found.count.marks;
            all.count.changes += found.count.changes;
            all.count.failures += found.count.failures;
            all.misses.extend(found.misses);
        }
        all
    })
}

/// The program of a number that has a miss, without the lines that it needs not for one.
fn shortest(number: u64) -> (flows::Program, Miss) {
    let host = worlds::host();
    let missed = |program: &flows::Program| -> Option<Miss> {
        let held = Held::new(program, &host)?;
        let misses = held.hold(number, &mut Counted::default());
        misses.into_iter().next()
    };
    let mut program = flows::program(Numbers(number));
    let mut miss = missed(&program).expect("a miss");
    let mut length = 32;
    while length > 0 {
        let before = (program.source.len(), program.lib.len());
        for of_lib in [true, false] {
            let mut at = 0;
            loop {
                let text = if of_lib {
                    &program.lib
                } else {
                    &program.source
                };
                let lines: Vec<&str> = text.lines().collect();
                if at >= lines.len() {
                    break;
                }
                // Some lines that follow one another, or a block without its braces.
                let without = |gone: &dyn Fn(usize) -> bool| {
                    let kept = lines.iter().enumerate().filter(|(at, _)| !gone(*at));
                    let kept: String = kept.map(|(_, line)| format!("{line}\n")).collect();
                    let mut other = program.clone();
                    *(if of_lib {
                        &mut other.lib
                    } else {
                        &mut other.source
                    }) = kept;
                    missed(&other).map(|miss| (other, miss))
                };
                let mut less = without(&|line| (at..at + length).contains(&line));
                if less.is_none() && length == 1 {
                    let ends = at + 1..lines.len();
                    less = ends
                        .into_iter()
                        .find_map(|end| without(&|line| line == at || line == end));
                }
                match less {
                    Some(less) => (program, miss) = less,
                    None => at += 1,
                }
            }
        }
        if before == (program.source.len(), program.lib.len()) {
            length /= 2;
        }
    }
    (program, miss)
}

/// The programs that a test holds: more where `COTL_STORM` says how many.
fn programs(of_its_own: std::ops::Range<u64>) -> std::ops::Range<u64> {
    let word = |name| {
        std::env::var(name)
            .ok()
            .and_then(|count| count.parse().ok())
    };
    let from = word("COTL_STORM_FROM").unwrap_or(0);
    word("COTL_STORM").map_or(of_its_own, |count: u64| from..from + count)
}

#[test]
fn a_call_that_is_another_names_what_made_it_so() {
    let numbers = programs(0..100);
    let all = numbers.end - numbers.start;
    let found = held(numbers, None);
    let count = found.count;
    println!(
        "{all} programs, {} refused, {} with anything, {count:?}",
        found.refused, found.any
    );
    let shown = found.misses.keys().take(5).map(|number| {
        let (flows::Program { lib, source, .. }, miss) = shortest(*number);
        format!("{number}: {miss:?}\n--- lib.cotl\n{lib}--- a.cotl\n{source}")
    });
    let shown: Vec<String> = shown.collect();
    let misses = found.misses.len();
    assert!(misses == 0, "{misses} programs\n{}", shown.join("\n"));
}

/// For each way a program that has a miss without it.
const WITHOUT: [(Way, &str); 12] = [
    (
        Way::After,
        "if look(1) == \"stop\" { stop }\nact \"a\" id=2",
    ),
    (
        Way::Inside,
        "for e in many(1) {\nif look(2) == \"stop\" { break }\nact \"a\" id=3\n}",
    ),
    (
        Way::Met,
        "let n = \"\"\nif look(1) == \"a\" { set n = \"b\" }\nact n id=2",
    ),
    (
        Way::Left,
        "let n = \"\"\nfor e in many(1) {\nif look(2) == \"a\" {\nset n = look(3)\nbreak\n}\n\
         set n = \"b\"\n}\nact n id=4",
    ),
    (
        Way::Wrote,
        "let l = [look(1), look(2)]\nlet n = l[0]\nif look(3) == \"a\" { set n = l[1] }\nact n id=4",
    ),
    (
        Way::Raised,
        "_held else pass\n}\nfn held(t) {\nif t == \"stop\" { fail \"no\" }\nreturn t\n}\n\
         action _held() {\nlet n = held(kt)\nact \"a\" id=1",
    ),
    (Way::Behind, "act \"a\" id=1 else { act \"b\" id=2 }"),
    (
        Way::Taken,
        "_both else pass\n}\naction _both() {\nact \"a\" id=1\nact \"b\" id=2",
    ),
    (Way::Again, "act \"a\" id=1 each e in [1, 2] else pass"),
    (Way::Kept, "act kt id=1\nset kt = look(2)"),
    (
        Way::Default,
        "_said\n}\naction _said(t = look(1)) {\nact t id=2",
    ),
    (Way::Asked, "act near(1, look(2)) id=3"),
];

#[test]
#[cfg_attr(not(debug_assertions), ignore = "a build for people has all ways")]
fn a_way_that_is_left_out_is_found() {
    let host = worlds::host();
    for (way, steps) in WITHOUT {
        let program = flows::Program {
            source: format!(
                "keep kt = \"\"\naction main(p: text, q: int, r: list, s: record) {{\n{steps}\n}}\n"
            ),
            lib: String::new(),
            is_rule: false,
            uses: 4,
        };
        let misses = |way: Option<Way>| {
            leave_out(way);
            let held = Held::new(&program, &host).expect("a program without an error");
            let mut count = Counted::default();
            let mut all = std::collections::BTreeSet::new();
            for seed in 0..8 {
                all.extend(held.hold(seed, &mut count));
            }
            leave_out(None);
            all
        };
        let found = misses(None);
        assert!(found.is_empty(), "{way:?}: {found:?}");
        assert!(
            !misses(Some(way)).is_empty(),
            "without {way:?} nothing is found"
        );
    }
    assert!(
        Way::ALL
            .iter()
            .zip(WITHOUT)
            .all(|(way, (of, _))| *way == of)
    );
}

/// A program that is generated and has a miss without the way. `COTL_STORM` looks for
/// others, where the generator is another than it was. What a `fail` of a function is
/// decided by is mostly named for another reason too, so `Way::Raised` has a program by
/// hand alone.
const FOUND_BY: [(Way, u64); 11] = [
    (Way::After, 4),
    (Way::Inside, 523),
    (Way::Met, 120),
    (Way::Left, 1392),
    (Way::Wrote, 283),
    (Way::Behind, 12),
    (Way::Taken, 43),
    (Way::Again, 24),
    (Way::Kept, 50),
    (Way::Default, 3),
    (Way::Asked, 101),
];

#[test]
#[cfg_attr(not(debug_assertions), ignore = "a build for people has all ways")]
fn a_way_that_is_left_out_is_found_by_a_generated_program() {
    for (way, number) in FOUND_BY {
        let found = held(programs(number..number + 1), Some(way));
        let all: Vec<&u64> = found.misses.keys().take(12).collect();
        println!(
            "without {way:?} a miss in {} programs: {all:?}",
            found.misses.len()
        );
        assert!(
            !all.is_empty() || std::env::var_os("COTL_STORM").is_some(),
            "nothing is found without {way:?}"
        );
    }
}

/// What a list says of the uses of a file, each on a line with its sources behind it.
fn said(source: &str, lib: &str) -> Vec<String> {
    let program = flows::Program {
        source: source.to_owned(),
        lib: lib.to_owned(),
        ..flows::Program::default()
    };
    let host = worlds::host();
    let loaded = worlds::loaded(&program, &host).expect(source);
    let listed = loaded.listed(&host, "a.cotl").expect("a list");
    let uses = listed.iter().flat_map(|action| &action.uses);
    let uses = uses.map(|listed| {
        let lines: Vec<String> = listed.lines().collect();
        format!("{}: {}", listed.effect.name, lines.join("; "))
    });
    uses.collect()
}

/// The last use of an action with these steps, and what it comes from.
fn said_last(steps: &str) -> String {
    let source = format!("action main(p: text, q: int) {{\n{steps}\n}}\n");
    said(&source, "").pop().expect("a use")
}

#[test]
fn a_use_names_what_it_is_computed_from_and_what_decides() {
    for (steps, expected) in [
        ("act \"a\" id=1", "act: "),
        ("act p id=1", "act: value from the argument p"),
        ("act \"a\" id=q", "act: id from the argument q"),
        ("act look(1) id=2", "act: value from look(1)"),
        // What decides which value it is, and what decides whether it is made.
        (
            "act (if q > 1 then look(1) else \"b\") id=2",
            "act: value from look(1); value by the argument q",
        ),
        (
            "if look(1) == p { act \"a\" id=2 }",
            "act: by look(1), the argument p",
        ),
        // A source of the value is not named once more as what decides about it.
        (
            "act (if p == \"a\" then p else \"b\") id=2",
            "act: value from the argument p",
        ),
        // What the left side of a `??` failed on, where it is no part of the value.
        (
            "act ({a: look(1), b: \"c\"}.b ?? look(2)) id=3",
            "act: value from look(2); value by look(1)",
        ),
        // Steps that end the run, and those that end a loop.
        (
            "if p == \"a\" { stop }\nact \"a\" id=2",
            "act: by the argument p",
        ),
        (
            "for e in many(1) {\nif e == p { break }\nact \"a\" id=2\n}",
            "act: by many(1), the argument p",
        ),
        // What a name held where the steps were left it holds behind the loop.
        (
            "let n = \"\"\nfor e in many(1) {\nif e == p {\nset n = look(2)\ncontinue\n}\nset n = \"b\"\n}\n\
             act n id=3",
            "act: value from look(2); value by many(1), the argument p",
        ),
        (
            "let n = \"\"\nfor e in many(1) {\nif e == p {\ndefer { set n = look(2) }\nset n = \"a\"\n\
             break\n}\nset n = \"b\"\n}\nact n id=3",
            "act: value from look(2); value by many(1), the argument p",
        ),
        // Of values one behind another, each that fails decides whether the last is come to.
        (
            "act (many(1)[1] ?? (many(2)[1] ?? look(3))) id=4 else { act \"a\" id=5 }",
            "act: by the answer of act (line 2), many(1), many(2), look(3)",
        ),
        // A failure of a step before it is no part of the lines, and one that is taken is.
        ("act \"a\" id=1\nact \"b\" id=2", "act: "),
        (
            "act \"a\" id=1 else { act \"b\" id=2 }",
            "act: by the answer of act (line 2)",
        ),
        (
            "act \"a\" id=1 as r\nact r.a id=2",
            "act: value from the answer of act (line 2).a",
        ),
        // A test that is read again and again says itself whether it is read once more.
        (
            "while look(1) == p { wait 1s }",
            "look: by look(1), the argument p",
        ),
        (
            "wait until look(1) == \"a\" up to (q * 1s)",
            "look: by look(1), the argument q",
        ),
        // An `else` takes the end of a wait, and no failure of its limit.
        (
            "wait until look(1) == \"a\" up to (q * 1s) else pass\nact \"a\" id=2",
            "act: ",
        ),
        // How often a use is made is as many times as the list has elements.
        ("act \"a\" id=1 each e in many(2)", "act: by many(2)"),
        ("act len(many(1)) id=2", "act: value from many(1)"),
        // The answer of what has no line of its own comes from what it was asked with.
        (
            "calm p id=1 as r\nact r.b id=2",
            "act: value from the answer of calm (line 2).b, the argument p",
        ),
        (
            "act near(1, look(2)) id=3",
            "act: value from near(1, …), look(2)",
        ),
    ] {
        assert_eq!(said_last(steps), expected, "{steps}");
    }
}

#[test]
fn a_part_of_a_source_is_named_by_its_field() {
    for (value, expected) in [
        ("rec(1).a", "rec(1).a"),
        ("rec(1).a.b.c", "rec(1).a.b.c"),
        // What lies deeper is named by the third field.
        ("rec(1).a.b.c.d", "rec(1).a.b.c"),
        ("rec(1)[\"a b\"]", "rec(1)[\"a b\"]"),
        ("rec(1).c[0]", "rec(1).c"),
        // It is any of them.
        ("rec(1)[p]", "rec(1), the argument p"),
        // Of a record that the file makes, only the field that is read.
        ("{a: rec(1).b, b: look(2)}.a", "rec(1).b"),
        ("[look(1), rec(2).a]", "look(1), rec(2).a"),
        // The name of one use begins that of another.
        ("rec.a(1) + rec(2).a", "rec.a(1), rec(2).a"),
    ] {
        let steps = format!("act {value} id=9");
        assert_eq!(
            said_last(&steps),
            format!("act: value from {expected}"),
            "{value}"
        );
    }
    // An element is named as its list is, and how many there are is what the list decides.
    let element = "act [e.a for e in rec(1).c] id=2";
    assert_eq!(
        said_last(element),
        "act: value from rec(1).c.a; value by rec(1).c"
    );
    let whole = "let r = rec(1)\nact {a: r.a, b: r} id=2";
    assert_eq!(said_last(whole), "act: value from rec(1)");
}

/// Two uses that are written the same are told apart by their lines, and one that stands
/// in another file has the name of that.
#[test]
fn a_source_has_its_place_where_it_needs_one() {
    let steps = "let a = look(1)\nact a + look(1) id=2";
    assert_eq!(
        said_last(steps),
        "act: value from look(1) (line 2), look(1) (line 3)"
    );
    // Two on one line have the same words, which stand once, also with another between.
    let steps = "act look(1) + look(2) + look(1) id=3";
    assert_eq!(
        said_last(steps),
        "act: value from look(1) (line 2), look(2)"
    );
    let lib = "keep kt = \"\"\nfn seen(x) = look(1, x)\nfn held() = kt\n\
               action hold(x) { set kt = x }\naction tell(x) { act x + seen(\"a\") id=3 }\n";
    let source = "use \"lib.cotl\" as lib\nkeep kt = \"\"\naction main(p: text) {\n\
                  act lib.seen(p) + look(1, p) id=2\nact kt + lib.held() id=4\n\
                  lib.hold p\nset kt = look(5)\nlib.tell p\n}\n";
    let said = said(source, lib);
    let of_act: Vec<&str> = said
        .iter()
        .filter_map(|said| said.strip_prefix("act: "))
        .collect();
    assert_eq!(
        of_act,
        [
            "value from look(1, …) (line 4), look(1, …) (lib.cotl:2)",
            "value from look(5), the argument p, the kept value kt (line 2), \
             the kept value kt (lib.cotl:1); value by the answer of act (line 4), \
             look(1, …) (line 4), the answer of act (line 5), look(1, …) (lib.cotl:2)",
            // The line of the use names the other file, so its own lines are those there.
            "value from look(1, …) (line 2), the argument p",
        ]
    );
}

/// Whoever begins an action may leave an argument out, and then it is the value after
/// the `=`.
#[test]
fn an_argument_with_a_default_comes_from_that_as_well() {
    let source = "action main(p: text = look(1)) { act p id=2 }\n";
    assert_eq!(
        said(source, ""),
        [
            "look: by the argument p",
            "act: value from look(1), the argument p"
        ]
    );
}

/// The value after the `=` of a parameter is listed also where every use gives an
/// argument. No run computes it then, and it has no source.
#[test]
fn a_default_that_no_use_leaves_out_comes_from_nothing() {
    let of = |used: &str| {
        let steps = "action _one(x: text = look(1, p())) { act x id=2 }\nfn p() = look(3)";
        said(&format!("action main() {{ {used} }}\n{steps}\n"), "")
    };
    assert_eq!(of("_one \"a\""), ["look: ", "look: ", "act: "]);
    assert_eq!(
        of("_one"),
        [
            "look: ",
            "look: x from look(3)",
            "act: value from look(1, …)"
        ]
    );
}

/// `??` takes a failure that says that something is not there. Which failure a value ends
/// with, a list does not know: so what the left side may fail on is what all may fail on.
#[test]
fn a_failure_that_a_default_does_not_take_goes_on() {
    for (value, by) in [
        ("(1 / q) ?? 0", "the argument q"),
        ("look(2) ?? (1 / q)", "look(2), the argument q"),
        ("look(2)[0] ?? (1 / q) ?? 0", "look(2), the argument q"),
        (
            "(if q > 1 then look(2) else 0) ?? 0",
            "look(2), the argument q",
        ),
        (
            "(1 / len(look(2))) ?? (1 % q) ?? 0",
            "look(2), the argument q",
        ),
    ] {
        let source = format!(
            "action main(q: int) {{\n_one q=q else {{ act \"a\" id=1 }}\n}}\n\
             action _one(q: int) {{\nlet x = {value}\n}}\n"
        );
        let act = said(&source, "").pop();
        assert_eq!(act, Some(format!("act: by {by}")), "{value}");
        assert_eq!(fails(&source), by, "{value}");
    }
    // A `fail` before it is in the way of a use behind it, where an `else` takes that.
    let source = "action main(p: text) {\nact _of(p) + (look(1) ?? \"b\") id=2 else pass\n}\n\
                  fn _of(x) {\nif x == \"a\" { fail \"no\" }\nreturn \"b\"\n}\n";
    assert_eq!(said(source, "")[0], "look: by the argument p");
}

/// What may end the first action of a file with a failure, beside the uses that it makes.
fn fails(source: &str) -> String {
    let program = flows::Program {
        source: source.to_owned(),
        ..flows::Program::default()
    };
    let host = worlds::host();
    let loaded = worlds::loaded(&program, &host).expect(source);
    let listed = loaded.listed(&host, "a.cotl").expect("a list");
    let fails = listed[0].fails.iter().map(|of| &*of.said);
    let fails: Vec<&str> = fails.filter(|of| !of.starts_with("the answer")).collect();
    fails.join(", ")
}

/// A key goes along the fields that it names, as `user.id` does.
#[test]
fn elements_are_compared_by_the_field_of_a_field() {
    for way in ["sort", "unique"] {
        let steps = format!(
            "let all = [{{of: {{id: p}}, n: \"x\"}}, {{of: {{id: q}}, n: \"y\"}}]\n\
             act {way}(all, by=\"of.id\")[0].n id=1"
        );
        assert_eq!(
            said_last(&steps),
            "act: value by the argument p, the argument q",
            "{way}"
        );
    }
}

/// How many places there must be is asked of `replace` and of `re.replace` in the same way.
#[test]
fn a_changed_text_comes_from_how_many_places_there_must_be_as_well() {
    for value in [
        r#"replace("a", "a", "b", exactly=len(p))"#,
        r#"re.replace("a", re"a", "b", exactly=len(p))"#,
        r#"re.replace("a", re"a", m => "b", exactly=len(p))"#,
    ] {
        let said = said_last(&format!("act {value} id=1"));
        assert_eq!(said, "act: value from the argument p", "{value}");
    }
}

/// A seed decides which element stands where, and is no part of any of them.
#[test]
fn a_seed_decides_about_the_order() {
    let steps = "let all = [{of: p, n: \"x\"}, {of: \"b\", n: \"y\"}]\n\
                 let mixed = random.order(all, q)\n\
                 act mixed[0].n id=1";
    assert_eq!(said_last(steps), "act: value by the argument q");
    let steps = "act random.numbers(2, len(p), q) id=1";
    assert_eq!(
        said_last(steps),
        "act: value from the argument p, the argument q"
    );
}

/// A maker whose choices are all made comes to its end.
#[test]
fn a_program_is_made_of_few_bytes() {
    for length in 0..64 {
        for byte in [0, 1, 7, 99, 255] {
            let bytes = vec![byte; length];
            assert!(!flows::program(Bytes(&bytes)).source.is_empty());
        }
    }
}

/// A run that fails before it keeps a value leaves the one that was, so what may fail
/// decides about the kept value.
#[test]
fn a_rule_names_its_event_and_what_it_keeps() {
    let source = "keep kt = \"\"\non tick, tock when event.b > 1 and event.a != kt {\n\
                  act {n: event_name, a: event.c} id=1\nset kt = event.a\n}\n";
    assert_eq!(
        said(source, ""),
        [
            "act: value from event.c, event_name; by the answer of act (line 3), event.a, event.b, event.c, the kept value kt"
        ]
    );
    // How often the action sets it is decided by how often it fails.
    for tail in ["retry 1", "each e in [1, 2] else pass"] {
        let source = format!(
            "keep kt = \"\"\naction main() {{\n_more {tail}\nact kt id=2\n}}\n\
             action _more() {{\nset kt += \"x\"\nact \"a\" id=1\n}}\n"
        );
        let all = said(&source, "");
        assert_eq!(
            all[1], "act: value from the kept value kt; value by the answer of act (line 8)",
            "{tail}"
        );
    }
}

/// A failure that is taken keeps an action from a `stop` behind it, at every call that
/// reaches this one.
#[test]
fn a_stop_that_is_not_come_to_is_named_by_what_failed() {
    let source = "action main() {\n_outer\nact \"a\" id=2\n}\n\
                  action _outer() {\n_ends look(1) else pass\n}\n\
                  action _ends(t) {\nstop\n}\n";
    assert_eq!(said(source, "")[1], "act: by look(1)");
}

/// No `??` takes the `fail` of a function. A failure of what the function is given it does
/// take, and then the `fail` is not come to.
#[test]
fn a_fail_that_is_not_come_to_is_named_by_what_failed() {
    let source = "action main() {\nact held(look(1)) ?? \"b\" id=2 else { act \"a\" id=3 }\n}\n\
                  fn held(t) { fail \"no\" }\n";
    let last = said(source, "").pop().expect("a use");
    assert_eq!(last, "act: by the answer of act (line 2), look(1)");
    // A use of which an argument ends in one is not made.
    let source = "action main() {\nact len(held(look(1)) ?? \"b\") id=2 else pass\n}\n\
                  fn held(t) {\nif t == \"stop\" { fail \"no\" }\nreturn {}\n}\n";
    let last = said(source, "").pop().expect("a use");
    assert_eq!(last, "act: value from look(1); by look(1)");
}

/// What may make a run fail is said once for the action, and not at each use.
#[test]
fn what_may_make_a_run_fail_is_said_of_the_action() {
    let source = "action main(p: text, q: int) {\nact p id=1\n\
                  if q > 2 { fail f\"no {look(2)}\" }\nact \"a\" id=3 else pass\n}\n";
    let program = flows::Program {
        source: source.to_owned(),
        ..flows::Program::default()
    };
    let host = worlds::host();
    let loaded = worlds::loaded(&program, &host).expect("a file");
    let listed = loaded.listed(&host, "a.cotl").expect("a list");
    let fails: Vec<&str> = listed[0].fails.iter().map(|of| &*of.said).collect();
    assert_eq!(
        fails,
        ["the answer of act (line 2)", "look(2)", "the argument q"]
    );
    assert_eq!((&*listed[0].within, listed[0].line), ("main", 1));
}

/// Of more sources than a person reads none is named, and that is said.
#[test]
fn more_sources_than_sixty_four_are_anything() {
    let of = |count: usize| {
        let all: Vec<String> = (0..count).map(|at| format!("look({at})")).collect();
        said_last(&format!("act {} id=1", all.join(" + ")))
    };
    assert!(of(64).ends_with("look(63)"), "{}", of(64));
    assert_eq!(of(65), "act: value from anything");
    assert_eq!(of(3_000), "act: value from anything");
}

/// A chain goes on for as long as a file is: a list of it is made without a call inside a
/// call for each link.
#[test]
fn a_long_chain_is_gone_along() {
    let host = worlds::host();
    let of = |value: String| flows::Program {
        source: format!("action main(p: text, q: int) {{\nact {value} id=1\n}}\n"),
        ..flows::Program::default()
    };
    let long = |link: &dyn Fn(usize) -> String, end: &str| {
        let links: String = (0..20_000).map(link).collect();
        links + end
    };
    for (value, expected) in [
        (long(&|_| "p + ".to_owned(), "p"), "the argument p"),
        (long(&|_| "p ?? ".to_owned(), "p"), "the argument p"),
        (
            long(&|_| "p == \"a\" or ".to_owned(), "p == \"b\""),
            "the argument p",
        ),
        (
            long(&|_| "if p == \"a\" then p else ".to_owned(), "p"),
            "the argument p",
        ),
        (
            long(&|at| format!("let n{at} = p; "), "n19999"),
            "the argument p",
        ),
        (
            "rec(2)".to_owned() + &long(&|_| ".a".to_owned(), ""),
            "rec(2).a.a.a",
        ),
        // Brackets have an end, and between two of them stand operators of every kind.
        (
            (0..15).fold("p".to_owned(), |inside, _| {
                format!("(if q > 1 or q < 9 and q == q + q * -q % 3 then {inside} else p ?? p)")
            }),
            "the argument p",
        ),
    ] {
        let start: String = value.chars().take(40).collect();
        let program = of(format!("({value})"));
        let loaded = worlds::loaded(&program, &host).expect(&start);
        let listed = loaded.listed(&host, "a.cotl").expect("a list");
        let last = listed[0].uses.last().expect("the use");
        let from: Vec<&str> = last.args[0].from.iter().map(|of| &*of.said).collect();
        assert_eq!(from[0], expected, "{start}");
    }
}

/// A fact that is written with a long argument has its words at each use that it reaches.
/// A host has the list in its own memory, so what is longer than a list may be is found
/// while the sources are named, and not when they are written.
#[test]
fn long_words_at_many_uses_are_no_list() {
    let long = "x".repeat(400_000);
    let of = |uses: usize| {
        let act = "act a id=1\n".repeat(uses);
        let source = format!("action main() {{\nlet a = look(1, \"{long}\")\n{act}}}\n");
        let program = flows::Program {
            source,
            ..flows::Program::default()
        };
        let host = worlds::host();
        let loaded = worlds::loaded(&program, &host).expect("a file");
        loaded.listed(&host, "a.cotl").map(|all| all[0].uses.len())
    };
    assert_eq!(of(100), Ok(101));
    let found = of(200).expect_err("no list");
    assert_eq!((found.code.as_str(), found.start.line), ("limit", 1));
}

/// To go through the parts of a value is work, at a use of it and in what it is given
/// to. A file that asks for more than there is has uses that come from anything.
#[test]
fn the_parts_of_a_value_are_work() {
    let first = "action first() { act look(300) id=1 }\n";
    let given = format!(
        "{first}action _of(x: record) {{\n{}}}\n",
        "act x id=1 more=x\n".repeat(200)
    );
    for (head, step, few) in [(first, "act r id=1 more=r\n", 20), (&*given, "_of r\n", 1)] {
        let of = |steps: usize| {
            let length = slow::parts(0, head, step).len() + steps * step.len();
            let said = said(&slow::parts(length, head, step), "");
            said.into_iter()
                .find(|said| said.starts_with("act"))
                .expect("a use")
        };
        assert_eq!(of(few), "act: value from look(300)", "{step}");
        assert_eq!(
            of(100 * few),
            "act: value from anything; by anything",
            "{step}"
        );
    }
}

/// The most memory, in thousands of bytes, that the list of each slow file asks for in all,
/// most of which it gives back at once: what it was seen to ask for, and a tenth more. Where
/// one needs more, the list has a way of working that no bound counts, or its work was
/// changed on purpose, and then the number here is another.
const MOST_ASKED: [(&str, u64); 17] = [
    ("names that two ways leave", 106000),
    ("a value of all before it", 34900),
    ("actions that use one another", 101700),
    ("loops in loops", 421300),
    ("functions that use two before them", 2800),
    ("uses that come from two hundred", 119600),
    ("many uses that many actions reach", 229300),
    ("steps that are put off", 7100),
    ("kept values that come from one another", 11400),
    ("a long chain of defaults that are listed", 12900),
    ("values of many parts that are used often", 78200),
    ("values of many parts that two ways leave", 34700),
    ("values of many parts that a loop sets", 59800),
    ("values of many parts that a function is given", 116500),
    ("values of many parts that an action is given", 17900),
    ("records of many fields", 17400),
    ("a list for each element of a list", 59000),
];

/// A bound on the work that a file may ask for: past it every use is of anything.
///
/// What is worked out is held in sets, records and lists that are made anew at each step, so
/// the memory that is asked for grows with the work. It is the same in each run, and on a
/// machine that does other work beside this one, where a clock is not.
#[test]
fn a_file_that_is_written_to_be_slow_is_not() {
    let host = worlds::host();
    for (name, source) in slow::files(1 << 16) {
        let program = flows::Program {
            source,
            ..flows::Program::default()
        };
        let loaded = worlds::loaded(&program, &host).expect(name);
        let before = asked::of_this_thread();
        let listed = loaded.listed(&host, "a.cotl").expect("a list");
        let asked = asked::of_this_thread() - before;
        let uses: usize = listed.iter().map(|action| action.uses.len()).sum();
        println!("{name}: {uses} uses, {asked} bytes asked for");
        let most = MOST_ASKED.iter().find(|(of, _)| *of == name);
        let (_, most) = most.expect("each slow file has its number");
        assert!(
            asked <= most * 1000,
            "{name}: {asked}, more than {most} thousand"
        );
    }
}
