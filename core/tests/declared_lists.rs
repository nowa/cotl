//! A list that is read as a whole, `record NAME = [TYPE]` (RFC 0017, "The language: a list that
//! is read as a whole"): what it gives and how it fails, what is counted, what is told of a
//! declaration and of the elements before a run, and what a host is told of the type.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use cotl_core::tools::{load_of_any_kinds, same};
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Host, Level, ParamType, Place,
    UseError, Used, Value, action_heads, check_file, load,
};

struct NoFacts;

impl Facts for NoFacts {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let message = format!("no fact `{name}`");
        Err(Failure::new(FailureCode::NotThere, message))
    }
}

/// The files that others use, by their paths.
#[derive(Default)]
struct Disk(BTreeMap<&'static str, &'static str>);

impl Files for Disk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path).ok_or("there is none")?;
        Ok(Used {
            name: format!("/lib/{path}"),
            text: (*text).to_owned(),
        })
    }
}

fn disk() -> Disk {
    let lib = "record row = [int]\n\
               record table = [row]\n\
               record _own = [int]\n\
               fn sums(t: table) = [sum(r) for r in t]\n\
               action take(t: table) { return len(t) }\n";
    Disk([("lib.cotl", lib)].into_iter().collect())
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": [], "calls": 100, "units": 100000}"#;
    Host::new(Place::from_json(place).expect("the place"), Vec::new()).expect("the host")
}

/// What every case declares, on lines of their own before it.
const HEAD: &str = r#"use "lib.cotl" as lib
record review { user: text, state: text = "open" }
record reviews = [review]
record states = ["open" | "closed"]
record added { kind: "added", path: text }
record removed { kind: "removed" }
record change = added | removed
record changes = [change]
record day { all: reviews, rows: lib.table = [], took: waits = [] }
record waits = [duration]
fn same(x) = x
fn of(t) = reviews(json.parse(t))
"#;

fn each_of(source: &str) -> Vec<Computed> {
    let loaded = load_of_any_kinds("lists.cotl", source, &host(), &mut disk());
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    let compute = |name: &String| loaded.compute_checked(name, &mut NoFacts, &Ahead(0));
    let all = names.iter().map(compute);
    all.map(|computed| computed.expect("a `let` of the file"))
        .collect()
}

const TYPES: &str = "the types are text, int, num, duration, time, bytes, bool, list, words, record and any, a list of a type as `[text]`, texts with `|` between them as \"a\" | \"b\", and the records that a file declares";

/// The findings of a file, each on a line: where, the code, the message, and what helps.
fn told(source: &str) -> Vec<String> {
    let found = check_file("lists.cotl", source, &host(), &mut disk());
    let shown = found.iter().map(|finding| {
        let mut shown = format!(
            "{}:{} {} {}",
            finding.start.line,
            finding.start.column,
            finding.code.as_str(),
            finding.message
        );
        for (name, text) in [("fix", &finding.fix), ("hint", &finding.hint)] {
            if let Some(text) = text {
                shown += &format!(" | {name}: {text}");
            }
        }
        for near in &finding.nearest {
            shown += &format!(" | nearest: {near}");
        }
        shown
    });
    shown.collect()
}

#[test]
fn a_list_is_read_element_by_element() {
    let rows = [
        ("reviews([])", "[]"),
        // Each as the record alone reads it: what was left out is filled in, and what is not
        // declared is dropped.
        (
            r#"reviews([{user: "a", id: 1}, {state: "done", user: "b"}])"#,
            r#"[{user: "a", state: "open"}, {user: "b", state: "done"}]"#,
        ),
        (
            r#"of("[{\"user\": \"a\"}]")"#,
            r#"[{user: "a", state: "open"}]"#,
        ),
        (r#"states(["closed", "open"])"#, r#"["closed", "open"]"#),
        (
            r#"changes([{kind: "removed", path: "a"}, {kind: "added", path: "b"}])"#,
            r#"[{kind: "removed"}, {kind: "added", path: "b"}]"#,
        ),
        // A list of lists, and one of another file.
        ("lib.table([[1, 2], []])", "[[1, 2], []]"),
        ("lib.sums([[1, 2], []])", "[3, 0]"),
        // As the type of a field it reads the same.
        (
            r#"day({all: [{user: "a"}], rows: [[1]], took: [1.5s]})"#,
            r#"{all: [{user: "a", state: "open"}], rows: [[1]], took: [1.5s]}"#,
        ),
        (r#"day({all: []})"#, "{all: [], rows: [], took: []}"),
        // What is no list is taken by `??`, and so is one that does not fit.
        (
            r#"[reviews(same({message: "no"})) ?? [], of("[{\"user\": 3}]") ?? [], reviews(none) ?? []]"#,
            "[[], [], []]",
        ),
    ];
    let mut source = HEAD.to_owned();
    for (at, (value, gives)) in rows.iter().enumerate() {
        source += &format!("let value{at} = {value}\nlet gives{at} = {gives}\n");
    }
    let all = each_of(&source);
    assert_eq!(all.len(), 2 * rows.len());
    for ((value, gives), got) in rows.iter().zip(all.chunks(2)) {
        let of = |computed: &Computed| computed.value.clone().expect(value);
        let (got, wanted) = (of(&got[0]), of(&got[1]));
        assert!(same(&got, &wanted), "{value}\n{got:?}\nand not {gives}");
    }
}

#[test]
fn what_does_not_fit_is_told_with_its_place() {
    let rows = [
        (
            "reviews(none)",
            "not_there",
            "`reviews` takes a list, and this is `none`",
        ),
        (
            r#"reviews({message: "Not Found"})"#,
            "bad_input",
            "`reviews` takes a list, and this is a record",
        ),
        (
            r#"reviews([{user: "a"}, {user: 3}])"#,
            "bad_input",
            "`reviews`: `[1].user` is an int, and takes a text",
        ),
        (
            r#"reviews([{user: "a"}, none])"#,
            "bad_input",
            "`reviews`: `[1]` is `none`, and takes a record",
        ),
        (
            "reviews([{}])",
            "bad_input",
            "`reviews`: `[0]` needs the field `user`",
        ),
        (
            r#"states(["open", "gone"])"#,
            "bad_input",
            "`states`: `[1]` is another text than \"open\" or \"closed\"",
        ),
        (
            r#"changes([{kind: "moved"}])"#,
            "bad_input",
            "`changes`: `[0].kind` is \"moved\", and takes \"added\" or \"removed\"",
        ),
        (
            r#"lib.table([[1], [2, "x"]])"#,
            "bad_input",
            "`table`: `[1][1]` is a text, and takes an int",
        ),
        (
            r#"day({all: [{user: "a"}], rows: [3]})"#,
            "bad_input",
            "`day`: `rows[0]` is an int, and takes a list",
        ),
    ];
    for (value, code, message) in rows {
        // What is written wrongly is told before a run, and here it comes from a function.
        let (of, given) = value.split_once('(').expect("a call");
        let source = format!("{HEAD}let value0 = {of}(same({given})\n");
        let all = each_of(&source);
        let failure = all[0].value.as_ref().expect_err(value);
        assert_eq!(
            (failure.code.as_str(), &*failure.message),
            (code, message),
            "{value}"
        );
    }
}

/// A list counts what one of the same type counts that stands in a field: one unit for each
/// element beside what each of them counts.
#[test]
fn the_units_of_a_reading() {
    let used = |value: &str| {
        let all = each_of(&format!(
            "{HEAD}record one {{ all: [review] }}\nrecord two {{ all: reviews }}\nlet value0 = {value}\n"
        ));
        all[0].units
    };
    let of = |count: usize| vec![r#"{user: "a", state: "b"}"#; count].join(", ");
    for count in [0, 1, 7] {
        let all = of(count);
        let alone = used(&format!("reviews([{all}])")) - used(&format!("same([{all}])"));
        let more =
            used(&format!("one({{all: [{all}]}})")) - used(&format!("same({{all: [{all}]}})"));
        // The record around it has one field.
        assert_eq!(alone + 1, more, "{count}");
        // And by its name it is the same type.
        assert_eq!(
            used(&format!("one({{all: [{all}]}})")),
            used(&format!("two({{all: [{all}]}})"))
        );
    }
}

#[test]
fn a_declaration_that_is_written_wrongly_is_told() {
    let list = "a list of a type is written `[int]` | fix: [int]";
    let none = "`record NAME = A | B`, where `A` and `B` are declared with their fields, or `record NAME = [TYPE]` for a list";
    let any = "a declared list says what its elements are, and `any` says nothing of them | hint: the type `list` takes a list of any elements, and needs no declaration";
    let rows = [
        ("record a = int[]", vec![format!("1:12 syntax {list}")]),
        ("record a = list[int]", vec![format!("1:12 syntax {list}")]),
        ("record a = [any]", vec![format!("1:12 syntax {any}")]),
        (
            "record a = [[any]]",
            vec!["1:13 syntax `[any]` is a list of any elements, which is `list` | fix: list".to_owned()],
        ),
        (
            "record a = int",
            vec![format!(
                "1:12 syntax `a` is one of several declared records, and `int` is none | hint: {none}"
            )],
        ),
        (
            "record a = list",
            vec![format!(
                "1:12 syntax `a` is one of several declared records, and `list` is none | hint: {none}"
            )],
        ),
        (
            "record b { x: int }\nrecord a = b",
            vec!["2:8 syntax `a` is one of two records or more, and this names one | hint: `record NAME = A | B`, or `record NAME = [TYPE]` for a list; one record is named by its own name".to_owned()],
        ),
        (
            "record b { x: int }\nrecord a = [b] | b",
            vec![format!(
                "2:12 syntax `a` is one of several declared records, and `[b]` is none | hint: {none}"
            )],
        ),
        // A list is none of several records.
        (
            "record b { kind: \"b\" }\nrecord c = [b]\nrecord a = b | c",
            vec!["3:16 syntax `c` is a list, and `a` names records that are declared with fields".to_owned()],
        ),
        (
            "record b { kind: \"b\" }\nrecord c = [b]\nfn f(x) = match x { b => 1; c => 2; else => 3 }",
            vec!["3:29 syntax `c` is a list, and a part names a record that is declared with fields | hint: `if kind(VALUE) == \"list\"` asks whether a value is one".to_owned()],
        ),
        // It holds itself by no chain.
        (
            "record a = [a]",
            vec!["1:8 cycle the record `a` holds itself: a → a | hint: a tree goes on in a field of the type `record` or `list`".to_owned()],
        ),
        (
            "record a = [[b]]\nrecord b { all: a = [] }",
            vec!["1:8 cycle the record `a` holds itself: a → b → a | hint: a tree goes on in a field of the type `record` or `list`".to_owned()],
        ),
        (
            "use \"lib.cotl\" as lib\nrecord a = [lib._own]",
            vec!["2:13 syntax `_own` is the own record of the file that `lib` names, and is not taken from it | nearest: lib.row".to_owned()],
        ),
        (
            "record a =",
            vec![format!("2:1 syntax the end of the file is no type | hint: {TYPES}")],
        ),
        (
            "record a = [int",
            vec!["2:1 syntax the end of the file where `]` after the type was expected".to_owned()],
        ),
    ];
    for (source, wanted) in rows {
        assert_eq!(told(&format!("{source}\n")), wanted, "{source}");
    }
}

#[test]
fn what_is_known_of_a_list_before_a_run() {
    let lines = HEAD.lines().count();
    let rows = [
        (r#"fn f(x) = reviews(x)[0].user"#, ""),
        (
            r#"fn f(x) = reviews(x)[0].usr"#,
            "no_field `review` declares no field `usr` | fix: user | nearest: user",
        ),
        (
            r#"fn f(x: reviews) = x[0].state + 1"#,
            "bad_kind `+` takes two numbers, two texts, two lists or bytes on both sides, or a time or a duration and a duration: these are a text and an int | hint: `f\"…{VALUE}…\"` writes a value into a text, and `int(t)` reads a number from one",
        ),
        (
            r#"fn f(x: day) = x.all[0].usr"#,
            "no_field `review` declares no field `usr` | fix: user | nearest: user",
        ),
        (r#"fn f(x: day) = [r.user for r in x.all]"#, ""),
        (
            r#"fn f() = reviews("[]")"#,
            "bad_arguments `reviews` takes a list, and this is a text | hint: `reviews(json.parse(\"[]\"))` reads it from JSON",
        ),
        (
            r#"fn f() = reviews([{user: 3}])"#,
            "bad_arguments `reviews`: `[0].user` is an int, and takes a text",
        ),
        (
            r#"fn f() = reviews([{user: "a", usr: 1}])"#,
            "no_field `review` declares no field `usr`, and drops it | nearest: user",
        ),
        (
            r#"fn f(x: states = ["gone"]) = x"#,
            "bad_arguments `x` of `f`: `[0]` is another text than \"open\" or \"closed\"",
        ),
        (
            r#"fn f(x: reviews = 3) = x"#,
            "bad_arguments `x` of `f` takes a list, and this is an int",
        ),
        (
            r#"record b { all: states = ["gone"] }"#,
            "bad_arguments `all` of `b`: `[0]` is another text than \"open\" or \"closed\"",
        ),
        (
            r#"fn f() = lib.table([[1], ["x"]])"#,
            "bad_arguments `table`: `[1][0]` is a text, and takes an int",
        ),
        (
            r#"fn f() = lib.sums(3)"#,
            "bad_arguments `t` of `lib.sums` takes a list, and this is an int",
        ),
        (
            r#"fn f() = reviews()"#,
            "bad_arguments `reviews` needs the value that it reads",
        ),
    ];
    let mut wrong = Vec::new();
    for (line, wanted) in rows {
        let got: Vec<String> = told(&format!("{HEAD}{line}\n"))
            .iter()
            .map(|found| {
                let (at, rest) = found.split_once(' ').expect("a place");
                assert!(at.starts_with(&format!("{}:", lines + 1)), "{found}");
                rest.to_owned()
            })
            .collect();
        if got.join(" ; ") != wanted {
            wrong.push(format!(
                "{line}\n  {}\nand not\n  {wanted}",
                got.join(" ; ")
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// How deep types stand inside one another counts through the names, and a list has as many
/// fields as its elements.
#[test]
fn a_declaration_has_a_bound() {
    let chain = |of: usize| {
        let lines = (1..of).map(|at| format!("record a{at} = [a{}]\n", at - 1));
        format!("record a0 = [int]\n{}", lines.collect::<String>())
    };
    assert_eq!(told(&chain(64)), [""; 0]);
    let too_deep =
        "65:8 syntax the types of `a64` stand 65 deep inside one another, and the most is 64";
    let hint = "a field of the type `record` or `list` takes what a declaration would go on with";
    assert_eq!(told(&chain(65)), [format!("{too_deep} | hint: {hint}")]);
    // The text may have as many as it likes: none of them is gone into.
    let began = Instant::now();
    let found = told(&chain(20_000));
    assert_eq!(found.first(), Some(&format!("{too_deep} | hint: {hint}")));
    let source = chain(20_000) + "action go(x: a19999) { stop }\n";
    action_heads(&source, &host()).expect("the heads");
    // Of a thousand fields one more is too many, as where a field has the type `[a]`.
    let fields: Vec<String> = (0..1_000).map(|at| format!("f{at}: int")).collect();
    let fields = format!("record a {{ {} }}\nrecord b = [a]\n", fields.join(", "));
    assert_eq!(told(&fields), [""; 0]);
    let more = told(&format!("{fields}record c {{ all: b }}\n"));
    assert_eq!(more.len(), 1, "{more:?}");
    assert!(more[0].contains("`c` has 1001 fields"), "{more:?}");
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// A line of a few bytes may name a list with very many texts: they are held once.
#[test]
fn many_uses_of_a_long_list_are_read_soon() {
    let texts: Vec<String> = (0..40_000).map(|at| format!("\"{at}\"")).collect();
    let params: Vec<String> = (0..25_000).map(|at| format!("p{at}: a = []")).collect();
    let source = format!(
        "record a = [{}]\naction go({}) {{ stop }}\nfn f({}) = 1\n",
        texts.join(" | "),
        params.join(", "),
        params[..5_000].join(", ")
    );
    assert!(source.len() < 1_000_000, "{}", source.len());
    let began = Instant::now();
    assert_eq!(told(&source), [""; 0]);
    assert_eq!(action_heads(&source, &host()).map(|all| all.len()), Ok(1));
    let took = began.elapsed();
    assert!(took < Duration::from_secs(20), "{took:?}");
}

/// A host is told the name that the head has, with the type of the elements, whether it read
/// the text at its place or its grammar alone. Of another file it needs that file.
#[test]
fn a_host_is_told_what_the_elements_are() {
    let source =
        format!("{HEAD}action go(a: reviews, b: [states], c: lib.table, d: day) {{ stop }}\n");
    let loaded = load("lists.cotl", &source, &host(), &mut disk()).expect("the file");
    let head = loaded.heads().next().expect("the action");
    let kinds: Vec<&ParamType> = head.params.iter().map(|param| &param.kind).collect();
    let elements = |kind: &ParamType| match kind {
        ParamType::NamedList(_, of) => (**of).clone(),
        other => panic!("{other:?}"),
    };
    let named = |name: &str| ParamType::Named(name.into());
    assert_eq!(elements(kinds[0]), named("review"));
    let ParamType::ListOf(states) = kinds[1] else {
        panic!("{kinds:?}");
    };
    let texts = vec!["open".to_owned(), "closed".to_owned()];
    assert_eq!(elements(states), ParamType::OneOf(texts));
    assert_eq!(elements(&elements(kinds[2])), ParamType::Int);
    assert_eq!(*kinds[3], named("day"));
    let written: Vec<String> = kinds.iter().map(|kind| kind.written()).collect();
    assert_eq!(written, ["reviews", "[states]", "lib.table", "day"]);

    let by_grammar = action_heads(&source, &host()).expect("the heads");
    let of_grammar = &by_grammar[0].0.params;
    for at in [0, 1, 3] {
        assert_eq!(of_grammar[at], head.params[at]);
    }
    assert_eq!(of_grammar[2].kind, named("lib.table"));
    // One that holds itself is an error of the file, which the grammar alone does not tell.
    let circle = "record a = [b]\nrecord b = [a]\naction go(x: a) { stop }\n";
    let heads = action_heads(circle, &host()).expect("the heads");
    assert_eq!(heads[0].0.params[0].kind, named("a"));
    let errors = check_file("a.cotl", circle, &host(), &mut disk());
    assert!(errors.iter().any(|found| found.level == Level::Error));
}
