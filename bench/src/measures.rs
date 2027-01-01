//! The measures, and the hosts that they run in.

use std::hint::black_box;
use std::path::Path;
use std::rc::Rc;

use cotl_core::{
    Act, Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Loaded,
    Needs, Pack, Place, Record, Reply, Time, UseError, Used, Value, laid_out, load,
};
use cotl_lsp::{Server, Tool};
use cotl_rules::{Now, Occurrence, Output, Rules, Setup, Source};

use crate::data::{self, COMMANDS, FILES, FRAMES, ITEMS, LINES, PAGE, STREAM};
use crate::in_c;

/// One round of a measure, made ready.
pub(crate) type Round = Box<dyn FnMut()>;

/// Something that is measured.
pub(crate) struct Measure {
    pub(crate) name: &'static str,
    /// The rounds of one count: enough that the count is mostly theirs.
    pub(crate) rounds: u32,
    /// What one round does so many of: turns, elements, lines, events or edits.
    pub(crate) things: u32,
    pub(crate) ready: Box<dyn Fn() -> Round>,
}

/// The blocks of the file that is read, and the lines of one.
const BLOCKS: u32 = 100;
const LINES_OF_A_BLOCK: u32 = 18;
const READ: u32 = BLOCKS * LINES_OF_A_BLOCK;

/// The measures, or the one of a name. What is not asked for is not held, so that a measure
/// more adds nothing to the heap of the others.
pub(crate) fn measures(only: Option<&str>) -> Vec<Measure> {
    let mut all = Vec::new();
    let mut add = |name, rounds, things, ready: Box<dyn Fn() -> Round>| {
        if only.is_none_or(|only| only == name) {
            all.push(Measure {
                name,
                rounds,
                things,
                ready,
            });
        }
    };
    // The `let`s of programs.cotl.
    for (name, rounds, things) in [
        ("cond", 10_000, 1),
        ("sum_of", 4, 100_000),
        ("fib", 10, 21_891),
        ("words", 10, ITEMS),
        ("append", 10, ITEMS),
        ("join_of", 10, ITEMS),
        ("fields", 10, LINES),
        ("records", 10, FILES),
        ("order", 10, FILES),
        ("pattern", 10, LINES),
        ("texts", 10, FILES),
        ("json_read", 10, FILES),
        ("json_write", 10, FILES),
        ("shell_seen", 4, COMMANDS),
        ("times", 10, FILES),
    ] {
        add(name, rounds, things, Box::new(move || a_program(name)));
    }
    // The `let`s of numbers.cotl.
    for name in ["axis", "halved", "circle"] {
        add(name, 10, FILES, Box::new(move || of_numbers(name)));
    }
    // The `let` of loops.cotl.
    add("ranged", 4, 100_000, Box::new(|| of_loops("ranged")));
    // The `let` of functions.cotl.
    add("untyped", 4, 100_000, Box::new(|| of_functions("untyped")));
    // The `let` of kinds.cotl.
    add("kinds", 10, FILES, Box::new(|| of_kinds("kinds")));
    // The `let`s of bytes.cotl.
    for (name, rounds, things) in [
        ("frames", 10, FRAMES),
        ("digest", 4, STREAM),
        ("base64_both", 4, STREAM),
        ("gzip_decode", 20, PAGE),
        ("zstd_decode", 20, PAGE),
    ] {
        add(name, rounds, things, Box::new(move || of_bytes(name)));
    }
    add("action", 20, 1_000, Box::new(|| an_action(1_000)));
    add("action_at_once", 20, 1_000, Box::new(|| at_once(1_000)));
    add("action_in_c", 20, 1_000, Box::new(|| in_c::at_once(1_000)));
    // An action of actions.cotl.
    add("own_action", 20, 1_000, Box::new(|| own_actions(1_000)));
    add(
        "host",
        1_000,
        1,
        Box::new(|| Box::new(|| drop(black_box(cotl_run::host())))),
    );
    add(
        "load",
        4,
        READ,
        Box::new(|| of_a_file(|text, host, _| drop(black_box(loaded(text, host))))),
    );
    add(
        "format",
        4,
        READ,
        Box::new(|| of_a_file(|text, _, _| drop(black_box(laid_out(text))))),
    );
    add(
        "effects",
        4,
        READ,
        Box::new(|| {
            of_a_file(|_, host, file| {
                black_box(file.listed(host, "grown.cotl").expect("a list"));
            })
        }),
    );
    add(
        "examples",
        100,
        BLOCKS,
        Box::new(|| {
            of_a_file(|text, host, file| {
                assert!(
                    file.examples(text, host, &Ahead(0)).is_empty(),
                    "each holds"
                );
            })
        }),
    );
    for (name, rounds, rules) in [
        ("rules_1", 1_000, 1),
        ("rules_100", 200, 100),
        ("rules_1000", 20, 1_000),
    ] {
        add(name, rounds, 1, Box::new(move || an_event(rules)));
    }
    add(
        "rules_load",
        4,
        1_000,
        Box::new(|| {
            let text = data::rules(1_000);
            Box::new(move || drop(black_box(rules_of(&text, RULES))))
        }),
    );
    add("kept", 10, 1, Box::new(|| a_change_of_a_table(1_000)));
    add("edit", 4, 1, Box::new(|| an_edit(false)));
    add("complete", 4, 1, Box::new(|| an_edit(true)));
    all
}

/// The place of the rules that keep nothing.
const RULES: &str = include_str!("rules.place.json");

/// The host of a place, with the pack of what the programs and the rules read and do.
fn desk(place: &str) -> Host {
    host_of(place, include_str!("desk.json"))
}

fn host_of(place: &str, pack: &str) -> Host {
    let pack = Pack::from_json(pack).expect("the pack");
    let place = Place::from_json(place).expect("the place");
    Host::new(place, vec![pack]).expect("the host")
}

fn loaded(text: &str, host: &Host) -> Loaded {
    load("bench.cotl", text, host, &mut NoFiles).unwrap_or_else(|found| panic!("{found:?}"))
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(UseError::new(format!("no file `{path}`")))
    }
}

/// The facts of the pack.
struct Desk(Vec<(&'static str, Value)>);

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let found = self.0.iter().find(|(of, _)| *of == name);
        let none = || Failure::new(FailureCode::NotThere, format!("no fact `{name}`"));
        found.map(|(_, value)| value.clone()).ok_or_else(none)
    }
}

fn programs() -> Loaded {
    loaded(
        include_str!("programs.cotl"),
        &desk(include_str!("programs.place.json")),
    )
}

/// A `let` of programs.cotl, computed as a host computes it.
fn a_program(name: &'static str) -> Round {
    a_let(name, programs(), data::facts())
}

/// A `let` of numbers.cotl.
fn of_numbers(name: &'static str) -> Round {
    let host = desk(include_str!("programs.place.json"));
    a_let(
        name,
        loaded(include_str!("numbers.cotl"), &host),
        data::facts(),
    )
}

/// A `let` of loops.cotl.
fn of_loops(name: &'static str) -> Round {
    let host = desk(include_str!("programs.place.json"));
    a_let(
        name,
        loaded(include_str!("loops.cotl"), &host),
        data::facts(),
    )
}

/// A `let` of functions.cotl.
fn of_functions(name: &'static str) -> Round {
    let host = desk(include_str!("programs.place.json"));
    a_let(
        name,
        loaded(include_str!("functions.cotl"), &host),
        data::facts(),
    )
}

/// A `let` of kinds.cotl.
fn of_kinds(name: &'static str) -> Round {
    let host = desk(include_str!("programs.place.json"));
    a_let(
        name,
        loaded(include_str!("kinds.cotl"), &host),
        data::facts(),
    )
}

/// A `let` of bytes.cotl. Its facts are apart, so that no other measure holds a stream, and
/// each has those alone that it reads.
fn of_bytes(name: &'static str) -> Round {
    let place = include_str!("programs.place.json");
    let host = host_of(place, include_str!("bytes.json"));
    let programs = loaded(include_str!("bytes.cotl"), &host);
    let given = match name {
        "gzip_decode" => ("page_gzip", Value::bytes(data::PAGE_GZIP.to_vec())),
        "zstd_decode" => ("page_zstd", Value::bytes(data::PAGE_ZSTD.to_vec())),
        _ => ("stream", Value::bytes(data::stream())),
    };
    a_let(name, programs, vec![given])
}

fn a_let(name: &'static str, programs: Loaded, facts: Vec<(&'static str, Value)>) -> Round {
    let mut desk = Desk(facts);
    Box::new(move || {
        let computed = programs.compute(black_box(name), &mut desk, &Ahead(0));
        black_box(computed.expect("the `let`").value.expect("a value"));
    })
}

/// A run of an action that uses an action of the host in each of so many turns.
fn an_action(turns: i64) -> Round {
    let programs = programs();
    Box::new(move || {
        let mut args = Record::default();
        args.set("n".into(), Value::Int(turns));
        let mut run = programs.start("each", args).expect("the action");
        let mut answer = None;
        while let Needs::Call { id, .. } = run.go(answer.take(), &mut Desk(Vec::new()), &Ahead(0)) {
            answer = Some((id, Reply::Gave(Value::None)));
        }
        assert_eq!(run.calls(), turns as u64, "each turn has a call");
    })
}

/// A host that does each action at once.
struct AtOnce(i64);

impl Facts for AtOnce {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        if act.action() == "tick"
            && let Some(Value::Int(n)) = act.get("n")
        {
            self.0 += n;
        }
        Some(Ok(Value::None))
    }
}

/// The same run with a host that does the action at once: the run never stops for it.
fn at_once(turns: i64) -> Round {
    let programs = programs();
    Box::new(move || {
        let mut args = Record::default();
        args.set("n".into(), Value::Int(turns));
        let mut run = programs.start("each", args).expect("the action");
        let mut host = AtOnce(0);
        let needs = run.go(None, &mut host, &Ahead(0));
        assert!(matches!(needs, Needs::Done(_)), "the run needs {needs:?}");
        assert_eq!(host.0, turns * (turns - 1) / 2, "the sum");
    })
}

/// A run of an action that uses another action of its file in each of so many turns. It asks
/// nothing of the host.
fn own_actions(turns: i64) -> Round {
    let place = desk(include_str!("programs.place.json"));
    let programs = loaded(include_str!("actions.cotl"), &place);
    Box::new(move || {
        let mut args = Record::default();
        args.set("n".into(), Value::Int(turns));
        let mut run = programs.start("areas", args).expect("the action");
        match run.go(None, &mut Desk(Vec::new()), &Ahead(0)) {
            Needs::Done(Value::Int(sum)) => assert_eq!(sum, turns * (turns - 1), "the sum"),
            other => panic!("the run needs {other:?}"),
        }
    })
}

/// Something that is done with a file of [`BLOCKS`] blocks at the place of `cotl run`.
fn of_a_file(mut each: impl FnMut(&str, &Host, &Loaded) + 'static) -> Round {
    let (text, host) = (data::grown(BLOCKS), cotl_run::host());
    let file = loaded(&text, &host);
    Box::new(move || each(&text, &host, &file))
}

/// The moment at which everything happens.
fn now() -> Now {
    Now {
        passed: Duration(0),
        wall: Time::at(0).expect("a moment"),
    }
}

fn rules_of(text: &str, place: &str) -> Rules {
    let host = desk(place);
    let (files, states) = (&mut NoFiles, &mut |_: &str| Ok(None));
    let setup = Setup::new(host, Ahead(0), files, states);
    let source = Source {
        name: "rules.cotl",
        text,
    };
    Rules::new(&[source], setup, now()).unwrap_or_else(|why| panic!("{why:?}"))
}

/// Gives an event to the rules, as a host does: its name is no constant here, as it would be
/// where the compiler put this into the one measure that calls it.
#[inline(never)]
fn comes(rules: &mut Rules, came: Occurrence) {
    rules.event(came, now()).expect("an event of the place");
}

/// An event that sets one of so many rules off, up to the end of its run.
fn an_event(rules: u32) -> Round {
    let mut of = rules_of(&data::rules(rules), RULES);
    let mut fields = Record::default();
    fields.set("kind".into(), Value::text(format!("k{}", rules / 2)));
    fields.set("name".into(), Value::text("someone"));
    let mut desk = Desk(Vec::new());
    Box::new(move || {
        let came = Occurrence::new("came", fields.clone());
        comes(&mut of, came);
        let mut calls = 0;
        while let Some(output) = of.next_output(&mut desk) {
            if let Output::Call { number, .. } = output {
                calls += 1;
                of.call_ended(number, Ok(Value::None), now());
            }
        }
        assert_eq!(calls, 1, "one rule is set off");
    })
}

/// An event that changes one of so many records that are kept, up to the bytes that a host
/// writes for it.
fn a_change_of_a_table(records: u32) -> Round {
    let mut of = rules_of(&data::table(records), include_str!("kept.place.json"));
    let mut event = move |kind: &str, name: String| {
        let mut fields = Record::default();
        fields.set("kind".into(), Value::text(kind));
        fields.set("name".into(), Value::text(name));
        let came = Occurrence::new("came", fields);
        comes(&mut of, came);
        let mut written = 0;
        while let Some(output) = of.next_output(&mut Desk(Vec::new())) {
            if let Output::Keep { state, .. } = output {
                written += black_box(state.bytes()).len();
            }
        }
        written
    };
    let filled = event("fill", String::new());
    Box::new(move || {
        let written = event("turn", format!("session-{}", records / 2));
        assert_eq!(
            written, filled,
            "the table is written, with a number of one size"
        );
    })
}

/// The tool of an editor that holds one document.
struct Editor(Rc<Host>);

impl Files for Editor {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        NoFiles.used(from, path)
    }
}

impl Tool for Editor {
    fn host(&mut self, _: Option<&Path>, _: &str) -> (Rc<Host>, Option<Box<Finding>>) {
        (Rc::clone(&self.0), None)
    }

    fn known_as(&self, path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn entries(&mut self, _: &Path, _: usize) -> Vec<(String, bool)> {
        Vec::new()
    }

    fn text(&mut self, _: &Path, _: u64) -> Option<String> {
        None
    }
}

/// A key pressed in the middle of a file of [`BLOCKS`] blocks, up to the diagnostics, and
/// with `complete` the names that are offered there after it.
fn an_edit(complete: bool) -> Round {
    const URI: &str = "file:///w/grown.cotl";
    // The `let` of the block in the middle, and the end of its line.
    const LINE: u32 = BLOCKS / 2 * LINES_OF_A_BLOCK + 7;
    let mut server = Server::new(Editor(Rc::new(cotl_run::host())));
    let mut say = move |body: &str| {
        let mut said = server.take(body.as_bytes());
        said.extend(server.settle());
        said
    };
    say(r#"{"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}"#);
    say(r#"{"jsonrpc": "2.0", "method": "initialized", "params": {}}"#);
    // The document is sent whole with each change of it, as the server asks an editor to.
    let text = data::grown(BLOCKS);
    let written = |text: &str| data::json(&Value::text(text));
    let opened = say(&format!(
        r#"{{"jsonrpc": "2.0", "method": "textDocument/didOpen", "params": {{"textDocument": {{"uri": "{URI}", "languageId": "cotl", "version": 0, "text": {}}}}}}}"#,
        written(&text)
    ));
    assert_eq!(opened.len(), 1, "the diagnostics of the document");
    let line = text
        .lines()
        .nth(LINE as usize)
        .expect("the line")
        .to_owned();
    assert!(line.starts_with("  let kind = "), "{line}");
    let typed = [format!("{line}\n  p"), line.clone()].map(|typed| {
        // The key is pressed, and taken back in the next round.
        written(&text.replacen(&line, &typed, 1))
    });
    let mut version = 0;
    Box::new(move || {
        let text = &typed[version % 2];
        version += 1;
        let said = say(&format!(
            r#"{{"jsonrpc": "2.0", "method": "textDocument/didChange", "params": {{"textDocument": {{"uri": "{URI}", "version": {version}}}, "contentChanges": [{{"text": {text}}}]}}}}"#
        ));
        assert_eq!(said.len(), 1, "the diagnostics of the change");
        if complete {
            let said = say(&format!(
                r#"{{"jsonrpc": "2.0", "id": 1, "method": "textDocument/completion", "params": {{"textDocument": {{"uri": "{URI}"}}, "position": {{"line": {}, "character": 3}}}}}}"#,
                LINE + 1
            ));
            assert!(
                said[0].contains(r#""label": "proc""#),
                "the names that are offered"
            );
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn each_measure_does_two_rounds() {
        // The check of the baseline does those in C, where the library is built.
        let in_c = crate::in_c::is_built();
        for of in (super::measures(None).into_iter()).filter(|of| in_c || of.name != "action_in_c")
        {
            let mut round = (of.ready)();
            round();
            round();
        }
    }
}
