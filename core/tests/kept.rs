//! Kept values as a host keeps them (RFC 0017, "The language: steps" and "The
//! language: limits"): what a file reads before anything is set, what a `set` hands the
//! host, what a value counts as, and whose a kept value is.

#![expect(
    clippy::disallowed_types,
    reason = "the tables of a test's own host: the fuzzer runs none of them"
)]

use std::collections::HashMap;

use cotl_core::tools::kept_size;
use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    UseError, Used, Value, check_file, load,
};

const DESK: &str = r#"{
  "pack": "desk",
  "version": 1,
  "facts": [{"name": "branch", "type": {"type": "string"}}],
  "actions": [
    {"name": "note", "main": "text",
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [{"name": "tick"}]
}"#;

/// The files that a test hands over as used files, by their paths.
#[derive(Default)]
struct Disk(Vec<(&'static str, &'static str)>);

impl Files for Disk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let found = self.0.iter().find(|(name, _)| *name == path);
        found
            .map(|(name, text)| Used {
                name: (*name).to_owned(),
                text: (*text).to_owned(),
            })
            .ok_or_else(|| format!("no file `{path}`").into())
    }
}

/// A place of level 2 that keeps, with what else is written.
fn host(more: &str) -> Host {
    let place = format!(
        "{{\"place\": \"rules\", \"level\": 2, \"packs\": [\"desk\"], \"keeps\": true, \"units\": 100000, \"calls\": 100{more}}}"
    );
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host")
}

fn loaded_with(source: &str, more: &str, disk: &mut Disk) -> Loaded {
    load("rules.cotl", source, &host(more), disk)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

fn loaded(source: &str) -> Loaded {
    loaded_with(source, "", &mut Disk::default())
}

/// What is found in a text at the place, each as its place, its code and its message.
fn found(source: &str) -> Vec<String> {
    check_file("rules.cotl", source, &host(""), &mut Disk::default())
        .iter()
        .filter(|finding| finding.is_error())
        .map(|finding| {
            format!(
                "{}:{} {} {}",
                finding.start.line,
                finding.start.column,
                finding.code.as_str(),
                finding.message
            )
        })
        .collect()
}

/// A host that keeps: what was set, by the file and the name, within so many bytes
/// for a file.
struct Store {
    kept: HashMap<(String, String), (Value, u64)>,
    most: u64,
    /// How often the host was asked for a kept value, and how often it was set one.
    asked: u32,
    set: u32,
}

fn store() -> Store {
    Store {
        kept: HashMap::new(),
        most: 16 << 20,
        asked: 0,
        set: 0,
    }
}

impl Store {
    fn of(&self, file: &str, name: &str) -> Option<&Value> {
        let key = (file.to_owned(), name.to_owned());
        self.kept.get(&key).map(|(value, _)| value)
    }

    fn here(&self, name: &str) -> Option<&Value> {
        self.of("rules.cotl", name)
    }
}

impl Facts for Store {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "branch" => Ok(Value::text("main")),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        self.asked += 1;
        self.of(file, name).cloned()
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        let key = (file.to_owned(), name.to_owned());
        let (_, size) = self.kept.get(&key)?;
        (*size > self.most).then_some(*size)
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let key = (file.to_owned(), name.to_owned());
        let others: u64 = self
            .kept
            .iter()
            .filter(|((of, other), _)| of == file && *other != key.1)
            .map(|(_, (_, size))| size)
            .sum();
        // What is no larger than what was kept is never refused.
        let before = self.kept.get(&key).map_or(0, |(_, size)| *size);
        if size > before && others + size > self.most {
            return Err(Failure::new(
                FailureCode::Limit,
                format!("`{name}` would pass what the place keeps for a file"),
            ));
        }
        self.set += 1;
        self.kept.insert(key, (value, size));
        Ok(())
    }
}

/// Runs an action to its end, in a build that checks the engine against the reference,
/// and gives how it ended: what it gave as a file writes it, or its failure.
fn ran(loaded: &Loaded, action: &str, args: &[(&str, Value)], store: &mut Store) -> String {
    let mut record = Record::default();
    for (name, value) in args {
        record.set((*name).into(), value.clone());
    }
    let mut run = loaded.start_checked(action, record).expect("the action");
    match run.go(None, store, &Ahead(0)) {
        Needs::Done(value) => {
            let mut written = String::new();
            cotl_core::tools::ops::write(&value, &mut written);
            written
        }
        Needs::Failed(failure) => failure.to_string(),
        other => panic!("the run asked for {other:?}"),
    }
}

fn written(value: Option<&Value>) -> String {
    let mut out = String::new();
    match value {
        Some(value) => cotl_core::tools::ops::write(value, &mut out),
        None => out.push_str("nothing"),
    }
    out
}

const COUNTS: &str = r#"keep count = 0
keep seen = []
keep last = none
let twice = count * 2
fn shown() = f"{count} of {len(seen)}"

action add(name) {
  set count += 1
  set seen += [name]
  set last = {name: name, at: count}
  return shown()
}

action rename(to) {
  set last.name = to
  return last
}

action forget() {
  set last = none
  set count = none
  return [last, count]
}

action read() {
  return [count, seen, last, twice]
}
"#;

#[test]
fn a_kept_value_is_what_its_keep_says_until_it_is_set() {
    let loaded = loaded(COUNTS);
    let mut store = store();
    assert_eq!(ran(&loaded, "read", &[], &mut store), "[0, [], none, 0]");
    // Nothing was set, so the host keeps nothing.
    assert!(store.kept.is_empty());
    assert_eq!(
        ran(&loaded, "add", &[("name", Value::text("a"))], &mut store),
        "\"1 of 1\""
    );
    assert_eq!(
        ran(&loaded, "add", &[("name", Value::text("b"))], &mut store),
        "\"2 of 2\""
    );
    assert_eq!(written(store.here("count")), "2");
    assert_eq!(written(store.here("seen")), "[\"a\", \"b\"]");
    assert_eq!(written(store.here("last")), "{name: \"b\", at: 2}");
    // A run after it reads what was set, and a `let` and a function of the file too.
    assert_eq!(
        ran(&loaded, "read", &[], &mut store),
        "[2, [\"a\", \"b\"], {name: \"b\", at: 2}, 4]"
    );
    let twice = loaded.compute_checked("twice", &mut store, &Ahead(0));
    assert_eq!(written(twice.expect("the let").value.ok().as_ref()), "4");
}

#[test]
fn a_set_of_a_place_changes_what_is_kept() {
    let loaded = loaded(COUNTS);
    let mut store = store();
    ran(&loaded, "add", &[("name", Value::text("a"))], &mut store);
    assert_eq!(
        ran(&loaded, "rename", &[("to", Value::text("z"))], &mut store),
        "{name: \"z\", at: 1}"
    );
    assert_eq!(written(store.here("last")), "{name: \"z\", at: 1}");
    // A place of a value that has none fails as it does for a name of the steps, and
    // nothing is kept.
    let mut empty = self::store();
    assert_eq!(
        ran(&loaded, "rename", &[("to", Value::text("z"))], &mut empty),
        "not_there: `none` has no place that `set` could change"
    );
    assert!(empty.kept.is_empty());
}

#[test]
fn a_kept_value_that_is_set_to_none_is_none() {
    let loaded = loaded(COUNTS);
    let mut store = store();
    ran(&loaded, "add", &[("name", Value::text("a"))], &mut store);
    // `none` is a value that was set, and not the value of the `keep` again.
    assert_eq!(ran(&loaded, "forget", &[], &mut store), "[none, none]");
    assert_eq!(written(store.here("count")), "none");
    assert_eq!(
        ran(&loaded, "read", &[], &mut store),
        "not_there: `*` takes two numbers, or a duration and a number: these are `none` and an int"
    );
}

#[test]
fn what_a_value_counts_as_is_its_json_on_one_line() {
    let source = "fn size(x) = len(json.text(x))\nlet sizes = [size(none), size(true), size(-12), size(1.5), size(90s), size(1500ms), size(\"a\\\"b\\n\"), size([]), size({}), size([1, [2, 3], {a: none, b: \"é\"}]), size(time.parse(\"2026-12-02T10:00:00Z\"))]\n";
    let loaded = loaded(source);
    let sizes = loaded.compute_checked("sizes", &mut store(), &Ahead(0));
    let sizes = written(sizes.expect("the let").value.ok().as_ref());
    // `len` counts characters, and `é` is two bytes.
    assert_eq!(sizes, "[4, 4, 3, 3, 2, 3, 8, 2, 2, 34, 22]");
    let values = "let values = [none, true, -12, 1.5, 90s, 1500ms, \"a\\\"b\\n\", [], {}, [1, [2, 3], {a: none, b: \"é\"}], time.parse(\"2026-12-02T10:00:00Z\")]\n";
    let loaded = self::loaded(values);
    let values = loaded.compute_checked("values", &mut store(), &Ahead(0));
    let Ok(Value::List(values)) = values.expect("the let").value else {
        panic!("a list");
    };
    let counted: Vec<u64> = values
        .iter()
        .map(|value| kept_size(value, u64::MAX).expect("within the most"))
        .collect();
    assert_eq!(counted, [4, 4, 3, 3, 2, 3, 8, 2, 2, 35, 22]);
    // Past the most the count ends, also for a value that holds one list many times.
    let mut value = Value::list(vec![Value::Int(1)]);
    for _ in 0..40 {
        value = Value::list(vec![value.clone(), value]);
    }
    assert_eq!(kept_size(&value, 1 << 20), None);
    // Such a value is counted by going through each of its lists once: `[1]` is 3
    // bytes, and a list of two of the one before is twice that and 4.
    assert_eq!(kept_size(&value, u64::MAX), Some(7 * (1 << 40) - 4));
    // One that is more than a number says counts as the largest number.
    for _ in 0..40 {
        value = Value::list(vec![value.clone(), value]);
    }
    assert_eq!(kept_size(&value, u64::MAX), Some(u64::MAX));
    // A long text that is held many times is gone through once.
    let long = Value::text("é".repeat(1 << 20));
    let held = Value::list(vec![long; 1 << 12]);
    assert_eq!(
        kept_size(&held, u64::MAX),
        Some((1 << 12) * ((2 << 20) + 4))
    );
    assert_eq!(kept_size(&Value::text("abc"), 5), Some(5));
    assert_eq!(kept_size(&Value::text("abc"), 4), None);
}

#[test]
fn a_value_that_holds_one_list_many_times_is_counted_within_the_units() {
    // Forty steps make a list that would be written as 8 TB, and a `set` keeps it.
    // The count goes through each of its forty lists once, so the `set` is over as
    // soon as it is counted: here by what the place keeps.
    let source = "keep big = 0\naction grow() {\n  let v = [1]\n  for n in range(40) {\n    set v = [v, v]\n  }\n  set big = v\n}\n";
    let mut kept = store();
    assert_eq!(
        ran(&loaded(source), "grow", &[], &mut kept),
        "limit: the kept value `big` would be more than the 16777216 bytes that the place keeps for a file"
    );
    // Twenty-one steps make one of 14 MB, which the place would keep, and which
    // counts as more units than the 100,000 of the run.
    let fewer = loaded(&source.replace("range(40)", "range(21)"));
    assert_eq!(
        ran(&fewer, "grow", &[], &mut kept),
        "limit: the work passed the limit of 100000 units"
    );
    assert_eq!(kept.set, 0);
    // Nineteen make one of 3.7 MB, which is kept.
    let fewer = loaded(&source.replace("range(40)", "range(19)"));
    assert_eq!(ran(&fewer, "grow", &[], &mut kept), "none");
    assert_eq!(kept.set, 1);
}

/// Every action of a file has the value of a `keep` as it was written, whatever names the
/// action has itself and of whatever kinds they are, and a `set` computes its keys and
/// its value among those names.
#[test]
fn a_set_computes_among_the_names_of_its_action() {
    let loaded = loaded(
        r#"keep board = {rows: [n * n for n in [1, 2, 3]], marks: {}}

action short(at: int) {
  set board.rows[at] += at * 10
  return [board.rows, at]
}

action long(who: text, at: int, more: list) {
  let next = at + 1
  set board.marks[f"{who}-{next}"] = more + [next]
  return [who, at, more, next, board]
}
"#,
    );
    let short = [("at", Value::Int(2))];
    let long = [
        ("who", Value::text("ann")),
        ("at", Value::Int(6)),
        ("more", Value::list(vec![Value::Int(5)])),
    ];
    let gives = r#"["ann", 6, [5], 7, {rows: [1, 4, 9], marks: {"ann-7": [5, 7]}}]"#;
    assert_eq!(
        ran(&loaded, "short", &short, &mut store()),
        "[[1, 4, 29], 2]"
    );
    assert_eq!(ran(&loaded, "long", &long, &mut store()), gives);
    // Both on what one host keeps.
    let mut store = store();
    assert_eq!(ran(&loaded, "long", &long, &mut store), gives);
    assert_eq!(ran(&loaded, "short", &short, &mut store), "[[1, 4, 29], 2]");
    assert_eq!(
        written(store.here("board")),
        r#"{rows: [1, 4, 29], marks: {"ann-7": [5, 7]}}"#
    );
}

#[test]
fn a_set_past_what_the_place_keeps_fails_and_the_value_stays() {
    let source = "keep log = []\nkeep other = \"\"\naction add(text) {\n  set log += [text]\n}\naction fill(text) {\n  set other = text\n}\naction both(text) {\n  set log += [text]\n  set other = text\n}\n";
    // One value that is more than the place keeps is refused before the host is asked.
    let small = loaded_with(source, ", \"limits\": {\"kept\": 40}", &mut Disk::default());
    let mut store = store();
    store.most = 40;
    let long = Value::text("x".repeat(30));
    assert_eq!(
        ran(&small, "add", &[("text", long.clone())], &mut store),
        "none"
    );
    assert_eq!(
        ran(&small, "add", &[("text", long.clone())], &mut store),
        "limit: the kept value `log` would be more than the 40 bytes that the place keeps for a file"
    );
    assert_eq!(
        written(store.here("log")),
        format!("[\"{}\"]", "x".repeat(30))
    );
    assert_eq!(store.set, 1);
    // The values of a file together are the host's to hold to it.
    assert_eq!(
        ran(
            &small,
            "fill",
            &[("text", Value::text("yyyyyy"))],
            &mut store
        ),
        "limit: `other` would pass what the place keeps for a file"
    );
    assert!(store.here("other").is_none());
    // A run that fails so has set what it set before.
    let mut store = self::store();
    store.most = 40;
    assert_eq!(
        ran(
            &small,
            "both",
            &[("text", Value::text("x".repeat(30)))],
            &mut store
        ),
        "limit: `other` would pass what the place keeps for a file"
    );
    assert_eq!(store.set, 1);
    // A `set` that makes what is kept smaller is never refused.
    assert_eq!(
        ran(&small, "fill", &[("text", Value::text(""))], &mut store),
        "none"
    );
}

#[test]
fn a_set_of_a_kept_value_counts_units_by_what_is_kept() {
    let source = "keep text = \"\"\naction small(given) {\n  set text = \"a\"\n}\naction large(given) {\n  set text = given\n}\n";
    let loaded = loaded(source);
    let units = |action: &str, args: &[(&str, Value)]| {
        let mut record = Record::default();
        for (name, value) in args {
            record.set((*name).into(), value.clone());
        }
        let mut run = loaded.start_checked(action, record).expect("the action");
        let mut store = store();
        assert!(matches!(
            run.go(None, &mut store, &Ahead(0)),
            Needs::Done(_)
        ));
        run.units()
    };
    let long = Value::text("x".repeat(6400));
    let small = units("small", &[("given", long.clone())]);
    // 6,400 characters and two quotes are 101 parts of 64 bytes, where one was counted.
    let large = units("large", &[("given", long)]);
    assert_eq!(large - small, 100);
}

#[test]
fn a_value_that_is_more_than_the_place_keeps_is_made_smaller() {
    let source = "keep log = []\naction trim() {\n  set log = [log[0], log[1]]\n}\naction add(text) {\n  set log += [text]\n}\n";
    let small = loaded_with(source, ", \"limits\": {\"kept\": 20}", &mut Disk::default());
    // What a host at a place that keeps more wrote: three texts, 40 bytes.
    let mut store = store();
    store.most = 20;
    let texts = ["aaaaaaaaaa", "bbbbbbbbbb", "cccccccccc"].map(Value::text);
    let key = ("rules.cotl".to_owned(), "log".to_owned());
    store.kept.insert(key, (Value::list(texts.to_vec()), 40));
    // Two of them are 27 bytes: more than the place keeps and less than was kept.
    assert_eq!(ran(&small, "trim", &[], &mut store), "none");
    assert_eq!(
        written(store.here("log")),
        "[\"aaaaaaaaaa\", \"bbbbbbbbbb\"]"
    );
    // One more would make it larger than it is, and is refused where it is counted.
    assert_eq!(
        ran(&small, "add", &[("text", Value::text("d"))], &mut store),
        "limit: the kept value `log` would be more than the 20 bytes that the place keeps for a file"
    );
    // The same two once more are no larger.
    assert_eq!(ran(&small, "trim", &[], &mut store), "none");
    assert_eq!(store.set, 2);
}

#[test]
fn a_kept_value_is_its_file_s_own() {
    let counter: &str = "keep count = 100\naction bump() {\n  set count += 1\n  return count\n}\nfn seen() = count\n";
    let mut disk = Disk(vec![("counter.cotl", counter)]);
    let source = "use \"counter.cotl\" as other\nkeep count = 0\naction bump() {\n  set count += 1\n  other.bump as theirs\n  return [count, theirs, other.seen()]\n}\n";
    let loaded = loaded_with(source, "", &mut disk);
    let mut store = store();
    assert_eq!(ran(&loaded, "bump", &[], &mut store), "[1, 101, 101]");
    assert_eq!(ran(&loaded, "bump", &[], &mut store), "[2, 102, 102]");
    assert_eq!(written(store.of("rules.cotl", "count")), "2");
    assert_eq!(written(store.of("counter.cotl", "count")), "102");
    // The host is told of each, with the name of its file.
    let keeps: Vec<(&str, &str)> = loaded.keeps().collect();
    assert_eq!(keeps, [("counter.cotl", "count"), ("rules.cotl", "count")]);
}

#[test]
fn a_rule_reads_and_sets_kept_values() {
    let source = "keep quiet = false\nkeep ticks = 0\non tick when not quiet {\n  set ticks += 1\n  if ticks >= 2 { set quiet = true }\n}\n";
    let loaded = loaded(source);
    let mut store = store();
    let set_off = |store: &mut Store| -> bool {
        let event = Record::default();
        let holds = loaded
            .holds(0, None, &event, store, &Ahead(0))
            .expect("the rule");
        if !holds.expect("the condition") {
            return false;
        }
        let mut run = loaded.set_off(0, None, event).expect("the rule");
        assert!(matches!(run.go(None, store, &Ahead(0)), Needs::Done(_)));
        true
    };
    assert!(set_off(&mut store));
    assert!(set_off(&mut store));
    assert!(!set_off(&mut store));
    assert_eq!(written(store.here("ticks")), "2");
    assert_eq!(written(store.here("quiet")), "true");
}

/// A function of steps has places of its own, and one that is a value has none.
#[test]
fn a_condition_that_fails_inside_a_function_says_which_step_it_was() {
    let lib = "fn is_new(r) {\n  let n = r.n\n\n  return n > 0\n}\n";
    let rows = [
        // The argument, which stands in the condition.
        (
            "fn is_new(n) {\n  return n > 0\n}\n\non tick when is_new(event.n) {\n  note \"a\"\n}\n",
            ("rules.cotl", 5),
        ),
        // A function that is one value.
        (
            "fn is_new(r) = r.n > 0\n\non tick when is_new(event) {\n  note \"a\"\n}\n",
            ("rules.cotl", 3),
        ),
        // A step of a function, of one that another function uses, and of one of another file.
        (
            "fn is_new(r) {\n  let n = r.n\n  return n > 0\n}\n\non tick when is_new(event) {\n  note \"a\"\n}\n",
            ("rules.cotl", 2),
        ),
        (
            "fn is_new(r) {\n  let n = r.n\n  return n > 0\n}\nfn both(r) = is_new(r) and r.n < 9\n\non tick when both(event) {\n  note \"a\"\n}\n",
            ("rules.cotl", 2),
        ),
        (
            "use \"lib.cotl\" as lib\n\non tick when lib.is_new(event) {\n  note \"a\"\n}\n",
            ("lib.cotl", 2),
        ),
    ];
    for (source, place) in rows {
        let loaded = loaded_with(source, "", &mut Disk(vec![("lib.cotl", lib)]));
        for by in [None, Some("tick")] {
            let holds = loaded.holds(0, by, &Record::default(), &mut store(), &Ahead(0));
            let failure = holds.expect("the rule").expect_err("the event has no `n`");
            assert_eq!(failure.code, FailureCode::NotThere, "{source}");
            let at = failure.at.expect("a place");
            assert_eq!((&*at.file, at.line), place, "{source} {by:?}");
        }
    }
}

/// A condition is computed at once, and says what a run of it would: a build that checks
/// itself compares the two, with the units of each.
#[test]
fn a_condition_that_fails_says_where_it_stands() {
    let holds = |source: &str, more: &str, by: Option<&str>, event: &[(&str, Value)]| {
        let loaded = loaded_with(source, more, &mut Disk::default());
        let mut given = Record::default();
        for (name, value) in event {
            given.set((*name).into(), value.clone());
        }
        loaded
            .holds(0, by, &given, &mut store(), &Ahead(0))
            .expect("the rule")
    };
    let n = |n: i64| [("n", Value::Int(n))];
    let small = "keep most = 3\nfn within(n) = n <= most\n\non tick when within(event.n) and event_name == \"tick\" {\n  note \"a\"\n}\n";
    for by in [None, Some("tick")] {
        assert_eq!(holds(small, "", by, &n(3)).ok(), Some(true));
        assert_eq!(holds(small, "", by, &n(4)).ok(), Some(false));
        // The line is that of the condition, and not of the function that it uses.
        let failure = holds(small, "", by, &[]).expect_err("the event has no `n`");
        assert_eq!(failure.code, FailureCode::NotThere);
        let at = failure.at.expect("a place");
        assert_eq!((&*at.file, at.line), ("rules.cotl", 4));
    }
    assert_eq!(holds(small, "", Some("tock"), &n(3)).ok(), Some(false));
    // The units of the place hold for a condition as for a run.
    let long = "on tick when (count x in range(0, event.n) where x > 1) > 1 {\n  note \"a\"\n}\n";
    assert_eq!(holds(long, "", Some("tick"), &n(20)).ok(), Some(true));
    let failure = holds(long, "", Some("tick"), &n(60_000)).expect_err("past the units");
    assert_eq!(failure.code, FailureCode::Limit);
    // What the host gives counts too, before anything is computed: no line has it.
    let half = Value::list(vec![Value::Int(1); 60_000]);
    let many = [("n", half.clone()), ("more", half)];
    let failure = holds(small, "", Some("tick"), &many).expect_err("past the units");
    assert_eq!(failure.code, FailureCode::Limit);
    assert!(failure.at.is_none(), "{failure:?}");
}

#[test]
fn the_value_of_a_keep_names_no_fact_and_nothing_of_the_file() {
    let rule = "the value of a `keep` names no fact and nothing of the file: it is what the kept value is before anything is set";
    assert_eq!(
        found("keep a = branch\n"),
        [format!("1:10 not_here `branch` is a fact, and {rule}")]
    );
    assert_eq!(
        found("let limit = 3\nkeep a = limit + 1\n"),
        [format!(
            "2:10 not_here `limit` is a `let` of the file, and {rule}"
        )]
    );
    assert_eq!(
        found("keep a = 1\nkeep b = a\n"),
        [format!("2:10 not_here `a` is a kept value, and {rule}")]
    );
    assert_eq!(
        found("fn two() = 2\nkeep a = two()\n"),
        [format!(
            "2:10 not_here `two` is a function of the file, and {rule}"
        )]
    );
    // The functions of the language, and the names that a value gives itself, stand.
    assert_eq!(
        found(
            "keep a = sort([1, 2], by=x => -x) + [len(\"abc\")]\nkeep until = time.parse(\"2026-12-02T10:00:00Z\")\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_host_that_keeps_nothing_refuses_a_set() {
    struct Nothing;
    impl Facts for Nothing {
        fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
            Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            ))
        }
    }
    let loaded = loaded(
        "keep count = 5\naction bump() {\n  set count += 1\n}\naction read() {\n  return count\n}\n",
    );
    let mut run = loaded
        .start_checked("read", Record::default())
        .expect("the action");
    assert!(matches!(
        run.go(None, &mut Nothing, &Ahead(0)),
        Needs::Done(Value::Int(5))
    ));
    let mut run = loaded
        .start_checked("bump", Record::default())
        .expect("the action");
    let Needs::Failed(failure) = run.go(None, &mut Nothing, &Ahead(0)) else {
        panic!("a failure");
    };
    assert_eq!(
        failure.to_string(),
        "refused: this host keeps nothing, and `count` is a kept value"
    );
}

#[test]
fn an_example_is_given_kept_values_under_their_names() {
    let source = "keep quiet = false\nkeep count = 0\n\nfn loud() = not quiet\nexample loud() gives true\nexample loud() given {quiet: true} gives false\n\naction bump() {\n  set count += 1\n  return count\n}\nexample {} gives 1\nexample {count: 41} gives 42\n";
    let loaded = loaded(source);
    let findings = loaded.examples(source, &host(""), &Ahead(0));
    assert!(findings.is_empty(), "{findings:#?}");
    // One that does not hold is told of, with the value that the kept value gave.
    let wrong = source.replace("gives 42", "gives 43");
    let loaded = self::loaded(&wrong);
    let findings = loaded.examples(&wrong, &host(""), &Ahead(0));
    assert_eq!(findings.len(), 1, "{findings:#?}");
    assert!(
        findings[0].message.contains("42"),
        "{}",
        findings[0].message
    );
}
