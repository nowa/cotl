use crate::finding::Code;
use crate::{Finding, Host, Pack, Place, check};

/// A pack as a host of a desk would have it, for these tests.
const DESK: &str = r#"{
  "pack": "desk",
  "facts": [
    {"name": "folder", "type": {"type": "string"}},
    {"name": "program", "type": {"type": ["string", "null"]}},
    {"name": "agent.state", "type": {"type": "string"}},
    {"name": "agent", "type": {"type": "object"}},
    {"name": "panes", "type": {"type": "array"}},
    {"name": "env", "type": {"type": ["string", "null"]},
     "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}},
    {"name": "file.read", "type": {"type": "string"},
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
    {"name": "file.lines", "stream": true,
     "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
    {"name": "input.lines", "stream": true},
    {"name": "branch", "type": {"type": "string"}, "of_run": true,
     "params": {"type": "object", "properties": {"folder": {"type": "string"}, "short": {"type": "boolean"}}}},
    {"name": "typed.lines", "stream": true, "of_run": true, "type": {"type": ["string", "null"]},
     "params": {"type": "object", "properties": {"idle": {"type": "number"}, "raw": {"type": "boolean"}}}}
  ],
  "actions": [
    {"name": "notify", "main": "text",
     "params": {"type": "object", "properties": {
       "text": {"type": "string"}, "title": {"type": "string"}, "level": {"enum": ["info", "warn"]}},
       "required": ["text"]}},
    {"name": "pane.zoom"},
    {"name": "command.run", "main": "command",
     "params": {"type": "object", "properties": {
       "command": {"type": "array", "items": {"type": "string"}}, "folder": {"type": "string"}},
       "required": ["command"]}},
    {"name": "file.write", "main": "path",
     "params": {"type": "object", "properties": {"path": {"type": "string"}, "text": {"type": "string"}},
       "required": ["path", "text"]}},
    {"name": "file.temp",
     "params": {"type": "object", "properties": {"dir": {"type": "boolean"}, "prefix": {"type": "string"}}}},
    {"name": "tab.rename",
     "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}}
  ],
  "events": [
    {"name": "tool.use",
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}],
     "combine": ["deny", "allow"]},
    {"name": "clock.at", "asked_for": {"type": "string"}},
    {"name": "state"}
  ]
}"#;

/// A pack that the host has and that the places below do not mount.
const NET: &str = r#"{
  "pack": "net",
  "facts": [{"name": "net.up"}],
  "actions": [{"name": "net.get"}],
  "events": [{"name": "net.down", "answers": [{"name": "again"}]}]
}"#;

fn host(place: &str) -> Host {
    let place = match place {
        "guard" => r#"{"place": "guard", "level": 1, "packs": ["desk"], "units": 10000}"#,
        "actions" => {
            r#"{"place": "actions", "level": 2, "packs": ["desk"], "only": ["folder", "program", "agent*", "notify", "pane.*", "tab.*"], "units": 100000, "calls": 500}"#
        }
        "rules" => {
            r#"{"place": "rules", "level": 2, "packs": ["desk"], "keeps": true, "units": 100000, "calls": 500}"#
        }
        "run" => r#"{"place": "run", "level": 3, "packs": ["desk"]}"#,
        other => panic!("no place {other}"),
    };
    let packs = vec![
        Pack::from_json(DESK).unwrap(),
        Pack::from_json(NET).unwrap(),
    ];
    Host::new(Place::from_json(place).unwrap(), packs).unwrap()
}

fn findings(place: &str, source: &str) -> Vec<Finding> {
    check(source, &host(place))
}

/// What is found, each as its place, its code and its message.
fn found(place: &str, source: &str) -> Vec<String> {
    findings(place, source)
        .iter()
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

/// The one finding of a text.
fn one(place: &str, source: &str) -> Finding {
    let mut all = findings(place, source);
    assert_eq!(all.len(), 1, "{source}\n{:#?}", found(place, source));
    all.remove(0)
}

fn fine(place: &str, source: &str) {
    assert_eq!(found(place, source), Vec::<String>::new(), "{source}");
}

#[test]
fn a_name_is_looked_for_in_its_order() {
    fine(
        "rules",
        r#"
let limit = 3
keep seen = []
fn short(t, n: int = 10) = (let cut = slice(t, 0, n); if len(t) > n then f"{cut}…" else t)

action greet(name, title = "hello") {
  let line = f"{title}, {name}: {short(folder)}"
  notify line title=agent.state
  for pane in panes where pane.program != program take limit {
    pane.zoom
  }
  command.run ["git", "status"] folder=folder as status else {
    notify failed.message level="warn"
  }
  set seen += [status.exit_status ?? 0]
  set line = any p in panes where p.zoomed
}

on state when event.state == "waiting" and env("HOME") != none {
  greet event.session title=agent.kind.name
  return none
}
"#,
    );
    // A name of the steps comes before one of the file, and that before a fact.
    fine(
        "rules",
        "let folder = 1\naction a() {\n  let folder = [1]\n  notify text(folder[0] + limit)\n}\nlet limit = folder + 1\n",
    );
}

/// The codes of what is found, each with its line and column.
fn codes(place: &str, source: &str) -> Vec<String> {
    findings(place, source)
        .iter()
        .map(|finding| {
            format!(
                "{}:{} {}",
                finding.start.line,
                finding.start.column,
                finding.code.as_str()
            )
        })
        .collect()
}

#[test]
fn a_name_that_nothing_has_is_told_with_the_nearest() {
    let finding = one("rules", "let a = foldr + \"/x\"\n");
    assert_eq!(
        (
            finding.code.as_str(),
            finding.start.column,
            finding.end.column
        ),
        ("no_fact", 9, 14)
    );
    assert_eq!(finding.nearest, ["folder"]);
    let finding = one(
        "rules",
        "action a() {\n  let count = 1\n  notify text(cont)\n}\n",
    );
    assert_eq!(finding.nearest, ["count"]);
    // A name with dots is read from its left: the longest beginning that is a name.
    fine(
        "rules",
        "let a = agent.state\nlet b = agent.kind.name\nlet c = folder.anything\n",
    );
    assert_eq!(
        one("rules", "let a = agnt.state\n").nearest,
        ["agent.state"]
    );
    // What a pack of the host has and the place does not mount.
    assert_eq!(
        found("rules", "let a = net.up\n"),
        ["1:9 not_here the place `rules` does not mount `net.up`"]
    );
    assert_eq!(
        found("actions", "let a = panes\n"),
        ["1:9 not_here the place `actions` does not mount `panes`"]
    );
    // The hint names the pack, which the name need not begin with.
    let hint = |place, source| one(place, source).hint.unwrap_or_default();
    assert_eq!(
        hint("actions", "let a = panes\n"),
        "it is of the pack `desk`, of which the place has only some names"
    );
    assert_eq!(
        hint("rules", "let a = net.up\n"),
        "it is of the pack `net`, which the place does not have"
    );
}

/// `??` after what always has a value, with the hint and the fix of each.
#[test]
fn a_default_that_is_never_taken_is_a_warning() {
    let of = |value: &str| {
        let source =
            format!("action a(n: int, m: int = none, xs: list = []) {{\n  return {value}\n}}\n");
        let found = check(&source, &host("actions"));
        let fixed = |one: &Finding| {
            one.fixed(&source).map(|text| {
                let line = text.lines().nth(1).unwrap_or_default();
                line.trim_start_matches("  return ").to_owned()
            })
        };
        found
            .iter()
            .map(|one| (one.code.as_str(), one.message.clone(), fixed(one)))
            .collect::<Vec<_>>()
    };
    let never = |shown: &str, fixed: Option<&str>| {
        let message =
            format!("`{shown}` always has a value, so what stands after `??` is never taken");
        vec![("never_none", message, fixed.map(str::to_owned))]
    };
    // In the `where` of a `first`, the brackets belong round the `first`.
    for (value, shown, fixed) in [
        (
            "first x in xs where x > 0 ?? 0",
            "0",
            "(first x in xs where x > 0) ?? 0",
        ),
        (
            "first x in xs where x.on and x.id == n ?? {}",
            "n",
            "(first x in xs where x.on and x.id == n) ?? {}",
        ),
        (
            "[first x in xs where x == \"a\" ?? \"b\", 1]",
            "\"a\"",
            "[(first x in xs where x == \"a\") ?? \"b\", 1]",
        ),
        (
            "first x in xs where any y in x where y == -1 ?? 0",
            "-1",
            "(first x in xs where any y in x where y == -1) ?? 0",
        ),
        (
            "first x in xs where (first y in x where y == 1) == n ?? 2",
            "n",
            "(first x in xs where (first y in x where y == 1) == n) ?? 2",
        ),
    ] {
        assert_eq!(of(value), never(shown, Some(fixed)), "{value}");
        // What the fix gives has nothing more to tell.
        assert_eq!(of(fixed), [], "{fixed}");
    }
    // Elsewhere what is meant is not known, and there is a hint alone.
    for (value, shown) in [
        ("(m ?? 1) > 0 ?? 1", "0"),
        ("n ?? 1", "n"),
        ("5s ?? 1s", "5s"),
        ("[x for x in xs where x == n ?? 1]", "n"),
        ("first x in xs where (x > 0 ?? 1)", "0"),
        ("any x in xs where x > true ?? 1", "true"),
    ] {
        assert_eq!(of(value), never(shown, None), "{value}");
    }
    // Brackets that are written already are not what is missing.
    let hint = |value: &str| {
        let source =
            format!("action a(n: int, on: bool = true, xs: list = []) {{\n  return {value}\n}}\n");
        let found = check(&source, &host("actions"));
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        assert_eq!(found[0].fix, None, "{value}");
        found[0].hint.clone().unwrap_or_default()
    };
    let compared = "`??` is read before a comparison";
    for value in [
        "1 > n ?? 1",
        "n ?? 1 > 1",
        "(1 > n ?? 1)",
        "(1) > (n) ?? (1)",
        "1 > (n) ?? 1",
    ] {
        assert!(hint(value).starts_with(compared), "{value}");
    }
    for value in [
        "1 > (n ?? 1)",
        "(n ?? 1) > 1",
        "1 > ((n) ?? 1)",
        "((n ?? 1)) > (1)",
        "first x in xs where (n ?? 1)",
        "first x in xs where x == (n ?? 1)",
    ] {
        assert!(
            hint(value).starts_with("a parameter that may be"),
            "{value}"
        );
    }
    // What may be `none`, or fails where the data has not got it.
    for value in [
        "m ?? 1",
        "(first x in xs where x > 0) ?? 0",
        "first x in xs where x.a == (x.b ?? 0)",
        "first x in xs where x.a == x.b ?? 0",
        "int(\"5\") ?? 0",
        "[1, 2][5] ?? 0",
    ] {
        assert_eq!(of(value), [], "{value}");
    }
    // A parameter of a function takes any value where it names no type.
    fine("rules", "fn f(x) = x ?? 1\n");
    assert_eq!(
        codes("rules", "fn f(x: int) = x ?? 1\n"),
        ["1:18 never_none"]
    );
}

#[test]
fn a_word_of_another_language_carries_its_fix() {
    for (wrong, right) in [
        ("null", "none"),
        ("nil", "none"),
        ("None", "none"),
        ("True", "true"),
        ("False", "false"),
    ] {
        let source = format!("let a = folder == {wrong}\n");
        let finding = one("rules", &source);
        assert_eq!(finding.fix.as_deref(), Some(right), "{wrong}");
        assert_eq!(
            finding.fixed(&source).unwrap(),
            format!("let a = folder == {right}\n")
        );
    }
}

#[test]
fn what_is_no_value_says_what_it_is() {
    let message = |source: &str| one("rules", source).message;
    assert_eq!(
        message("let a = notify\n"),
        "`notify` is an action: it is a step of its own, and stands in no value"
    );
    assert_eq!(
        message("let a = notify(\"x\")\n"),
        "`notify` is an action: it is a step of its own, and stands in no value"
    );
    assert_eq!(
        message("let a = sort(panes, by=len)\n"),
        "`len` is a function, and stands with its arguments: `len(…)`"
    );
    assert_eq!(
        message("let a = event.state\n"),
        "`event` is there in a rule, and this is none"
    );
    assert_eq!(
        message("let a = event_name\n"),
        "`event_name` is there in a rule, and this is none"
    );
    // A name of the file comes before it, as before `event`.
    fine("rules", "let event_name = \"a\"\nlet b = event_name\n");
    assert_eq!(
        message("action a() {\n  notify failed.message\n}\n"),
        "`failed` is there in the block after `else`, and this is none"
    );
    assert_eq!(
        message("let a = env\n"),
        "the fact `env` is asked with its arguments: `env(name)`"
    );
    let finding = one("rules", "let a = folder()\n");
    assert_eq!(
        (finding.code.as_str(), finding.fix.as_deref()),
        ("bad_arguments", Some(""))
    );
    assert_eq!(
        finding.fixed("let a = folder()\n").unwrap(),
        "let a = folder\n"
    );
    assert_eq!(
        message("action a() {\n  len panes\n}\n"),
        "`len` is a function: it gives a value, and a step uses an action"
    );
    assert_eq!(
        message("action a() {\n  folder\n}\n"),
        "`folder` is a fact: it gives a value, and a step uses an action"
    );
}

#[test]
fn a_function_that_is_not_there() {
    let finding = one("rules", "let a = splt(folder)\n");
    assert_eq!(
        (finding.code.as_str(), finding.message.as_str()),
        ("no_function", "no function is named `splt`")
    );
    assert_eq!(finding.nearest, ["split"]);
    assert_eq!(
        one("rules", "let a = name(folder)\n").nearest,
        ["path.name"]
    );
    // A function after a value and a dot.
    let finding = one("rules", "let a = folder.split(\"/\")\n");
    assert_eq!(
        (finding.code.as_str(), finding.hint.as_deref()),
        ("no_function", Some("`split(folder, \"/\")`"))
    );
    assert_eq!(
        one("rules", "let a = agent.state.trim()\n").hint.as_deref(),
        Some("`trim(agent.state)`")
    );
    assert_eq!(
        one("rules", "let p = folder\nlet a = p.path.name()\n")
            .hint
            .as_deref(),
        Some("`path.name(p)`")
    );
    // Where what stands before the dot is nothing, the name as a whole is looked for.
    assert_eq!(
        one("rules", "let a = os.path.name(folder)\n").nearest,
        ["path.name"]
    );
    // After a value that is no name, the grammar has it.
    let finding = one("rules", "let a = trim(folder).upper()\n");
    assert_eq!(
        (finding.code.as_str(), finding.hint.as_deref()),
        ("no_function", Some("`upper(trim(folder))`"))
    );
    assert_eq!(
        one("rules", "let a = panes[0].split(\"/\")\n")
            .hint
            .as_deref(),
        Some("`split(panes[0], …)`")
    );
    // The words that search a list are written without brackets.
    let finding = one("rules", "let a = count(panes)\n");
    assert_eq!(
        finding.message,
        "`count` begins a search of a list, and is no function"
    );
    // `continue` is a step of a loop, and of nothing else.
    assert!(found("rules", "action a() {\n  for p in panes { continue }\n}\n").is_empty());
    assert_eq!(
        found("rules", "action a() {\n  continue\n}\n"),
        [
            "2:3 syntax `continue` outside a loop: it ends the turn of the `for` or the `while` that it stands in"
        ]
    );
}

#[test]
fn the_arguments_of_a_function_are_counted_and_named() {
    let message = |source: &str| one("rules", source).message;
    fine(
        "rules",
        "let a = split(folder)\nlet b = split(folder, \"/\")\nlet c = split(folder, sep=\"/\")\n",
    );
    fine(
        "rules",
        "let a = range(3)\nlet b = range(1, 3)\nlet c = range(1, 9, step=2)\nlet d = sort(panes, down=true)\n",
    );
    assert_eq!(message("let a = len()\n"), "`len` needs `x`");
    assert_eq!(
        message("let a = len(folder, 2)\n"),
        "`len` takes 1 argument, and 2 are written"
    );
    assert_eq!(
        message("let a = replace(folder, \"a\")\n"),
        "`replace` needs `new`"
    );
    let finding = one("rules", "let a = split(folder, by=\"/\")\n");
    assert_eq!(finding.message, "`split` has no parameter `by`");
    assert_eq!(finding.hint.as_deref(), Some("`split(t, sep?, max?)`"));
    assert_eq!(
        message("let a = split(folder, \"/\", sep=\"/\")\n"),
        "`sep` of `split` is given twice"
    );
    assert_eq!(
        message("let a = sort(by=\"size\", panes)\n"),
        "an argument without its name after `by=`: those that are taken in order stand first"
    );
    // Every one may be given by its name, in any order, but a first one that must be
    // given. At its very place its name is taken away.
    for given in [
        "replace(folder, old=\"a\", new=\"b\")",
        "replace(folder, new=\"b\", old=\"a\")",
        "group(panes, by=\"size\")",
        "re.all(folder, pattern=re\"a\")",
    ] {
        let found = codes("rules", &format!("let a = {given}\n"));
        assert_eq!(found, [""; 0], "{given}");
    }
    let source = "let a = replace(t=folder, old=\"a\", new=\"b\")\n";
    let finding = one("rules", source);
    assert_eq!(
        finding.message,
        "`t` of `replace` stands first, without its name"
    );
    assert_eq!(
        finding.fixed(source).unwrap(),
        "let a = replace(folder, old=\"a\", new=\"b\")\n"
    );
    let source = "let a = range(from=5)\n";
    let fixed = one("rules", source).fixed(source);
    assert_eq!(fixed.unwrap(), "let a = range(5)\n");
    // Behind another name, the place is not there to be given: no fix says where.
    let finding = one("rules", "let a = replace(old=\"a\", t=folder, new=\"b\")\n");
    assert_eq!((finding.start.column, finding.fix), (26, None));
    assert_eq!(
        message("let a = replace(folder, new=\"b\")\n"),
        "`replace` needs `old`"
    );
    assert_eq!(
        message("let a = replace(folder, \"a\", \"b\", old=\"c\")\n"),
        "`old` of `replace` is given twice"
    );
    let twice = one("rules", "let a = replace(folder, \"a\", \"b\", t=folder)\n");
    assert_eq!(twice.message, "`t` of `replace` is given twice");
    // The same for a function of the file, where a first one that may be left out has
    // its name as any other.
    let own = "fn cut(t, most: int, tail = \"\") = slice(t, 0, most) + tail\nfn tag(prefix = \"v\") = prefix\n";
    for given in [
        "cut(folder, tail=\"…\", most=3)",
        "tag(prefix=\"r\")",
        "tag()",
    ] {
        let found = codes("rules", &format!("{own}let a = {given}\n"));
        assert_eq!(found, [""; 0], "{given}");
    }
    let source = format!("{own}let a = cut(t=folder, most=3)\n");
    assert_eq!(
        one("rules", &source).message,
        "`t` of `cut` stands first, without its name"
    );
    assert_eq!(
        codes("rules", "let a = replace(\"a\", folder, x=1, new=\"b\")\n"),
        ["1:30 bad_arguments"]
    );
}

#[test]
fn a_function_is_given_only_where_one_is_taken() {
    fine(
        "rules",
        "let a = sort(panes, by=p => len(p.title))\nlet b = group(panes, x => x.tab)\n",
    );
    fine(
        "rules",
        "let n = 2\nlet a = max(panes, by=p => p.size * n)\nlet b = re.replace(folder, re\"a+\", m => upper(m.text))\n",
    );
    let finding = one("rules", "let a = join(panes, p => p.title)\n");
    assert_eq!(finding.code.as_str(), "syntax");
    assert_eq!(
        finding.message,
        "`sep` of `join` takes a value, and this is a function that is written where it is given"
    );
    // The name that it gives is there in its value, and nowhere after.
    assert_eq!(
        codes("rules", "let a = sort(panes, by=p => p.size) + [p]\n"),
        ["1:40 no_fact"]
    );
    // A function of the file takes none.
    assert_eq!(
        codes("rules", "fn twice(f) = f\nlet a = twice(x => x + 1)\n"),
        ["2:15 syntax"]
    );
}

#[test]
fn a_pattern_is_written_where_it_is_used() {
    fine(
        "rules",
        "let a = folder matches re\"^/home\"\nlet b = re.all(folder, re'\\d+')\nlet c = folder matches \"*.rs\"\n",
    );
    // Under a name it is a pattern still, and no value.
    fine("rules", "let p = re\"a\"\nlet a = folder matches p\n");
    assert_eq!(codes("rules", "let p = [re\"a\"]\n"), ["1:10 syntax"]);
    assert_eq!(codes("rules", "let a = len(re\"a\")\n"), ["1:13 syntax"]);
    let source = "let a = re.find(folder, \"[0-9]+\")\n";
    let finding = one("rules", source);
    assert_eq!(
        finding.message,
        "`pattern` of `re.find` is a pattern, which is written with `re` before its quotes"
    );
    assert_eq!(
        finding.fixed(source).unwrap(),
        "let a = re.find(folder, re\"[0-9]+\")\n"
    );
    // A text in double quotes reads its backslashes, and a pattern keeps them: no fix.
    assert_eq!(
        one("rules", "let a = re.find(folder, \"\\\\d\")\n").fix,
        None
    );
    let finding = one("rules", "let p = \"a\"\nlet a = re.find(folder, p)\n");
    assert!(
        finding
            .message
            .ends_with("is none: `re\"…\"`, or the name that a `let` of the file gives one"),
        "{}",
        finding.message
    );
}

#[test]
fn a_pattern_is_read_when_the_file_is() {
    // What is no pattern is told at the place in it where it stops being one.
    assert_eq!(
        found("rules", "let a = folder matches re\"^/srv/(\\w+\"\n"),
        ["1:33 syntax this is no pattern: this `(` is not closed"]
    );
    assert_eq!(
        found("rules", "let a = re.all(folder, re'a**')\n"),
        [
            "1:29 syntax this is no pattern: a repetition stands directly after another: put the first in brackets"
        ]
    );
    let finding = one("rules", "let a = re.find(folder, re\"\\C\")\n");
    assert_eq!((finding.start.column, finding.end.column), (28, 30));
    assert_eq!(finding.hint, None);
    // What a pattern that is matched in one pass has not is told with the way to
    // write it, at the group.
    let finding = one("rules", "let a = re.all(folder, re\"a(?!b)c\")\n");
    assert_eq!(
        finding.message,
        "this is no pattern: a group that looks ahead is not of this syntax"
    );
    assert_eq!(finding.start.column, 28);
    assert!(
        finding.hint.as_deref().is_some_and(
            |hint| hint.starts_with("match without it and leave matches out with `where`, or ")
        ),
        "{:?}",
        finding.hint
    );
    // A backslash at the end of a pattern is told at the quote that closes it.
    let finding = one("rules", "let a = folder matches re'a\\\\\\'\n");
    assert_eq!(finding.code.as_str(), "syntax");
    // A pattern that is too large: a repetition with a count is so many copies.
    let finding = one("rules", "let a = folder matches re\"(\\w{100}){101}\"\n");
    assert!(
        finding.message.starts_with(
            "this is no pattern: the size of the pattern is 10302, and the most is 10000"
        ),
        "{}",
        finding.message
    );
    fine("rules", "let a = folder matches re\"(\\w{100}){98}\"\n");
    fine(
        "rules",
        "let a = re.replace(folder, re\"(?i)[a-z]+\\d{2,3}\", m => upper(m.text))\n",
    );
}

#[test]
fn the_kind_of_an_argument_that_shows_in_the_text() {
    let message = |source: &str| one("rules", source).message;
    assert_eq!(
        message("let a = len(12)\n"),
        "`x` of `len` takes a text, bytes, a list or a record, and this is an int"
    );
    assert_eq!(
        message("let a = split(folder, 1)\n"),
        "`sep` of `split` takes a text or bytes, and this is an int"
    );
    assert_eq!(
        message("let a = upper([folder])\n"),
        "`t` of `upper` takes a text, and this is a list"
    );
    assert_eq!(
        message("let a = range(\"3\")\n"),
        "`from` of `range` takes an int, and this is a text"
    );
    assert_eq!(
        message("let a = round(folder == \"x\")\n"),
        "`x` of `round` takes a number, and this is a bool"
    );
    assert_eq!(
        message("let a = text(none)\n"),
        "`x` of `text` takes a bool, a number, a duration, a time or a text, and this is `none`"
    );
    assert_eq!(
        message("let a = join([folder], sep=-1)\n"),
        "`sep` of `join` takes a text or bytes, and this is an int"
    );
    assert_eq!(
        message("let a = sort([folder], by=2)\n"),
        "`by` of `sort` takes the name of a field, as a text, or a function, and this is an int"
    );
    assert_eq!(
        message("let a = re.replace(folder, re\"a\", 1)\n"),
        "`new` of `re.replace` takes a text or a function, and this is an int"
    );
    assert_eq!(
        message("let a = abs({})\n"),
        "`x` of `abs` takes a number or a duration, and this is a record"
    );
    assert_eq!(
        message("let a = pow(2, \"3\")\n"),
        "`power` of `pow` takes a number, and this is a text"
    );
    assert_eq!(
        message("let a = floor(\"2.5\")\n"),
        "`x` of `floor` takes a number, and this is a text"
    );
    assert_eq!(
        message("let a = ceil(2.5, 1)\n"),
        "`ceil` takes 1 argument, and 2 are written"
    );
    assert_eq!(
        message("let a = int(\"ff\", \"16\")\n"),
        "`base` of `int` takes an int, and this is a text"
    );
    assert_eq!(
        message("let a = text(255, base=16.0)\n"),
        "`base` of `text` takes an int, and this is a num"
    );
    let finding = one("rules", "let a = len(12)\n");
    assert_eq!(
        (finding.code.as_str(), finding.start.column),
        ("bad_arguments", 13)
    );
    // What may be left out takes `none`, a value that is computed is checked at use,
    // and some functions take any value.
    fine(
        "rules",
        "let a = split(folder, none)\nlet b = len(split(folder)[0])\nlet c = abs(-30s)\nlet d = kind(none)\nlet e = sort([folder], by=\"size\", down=1)\nlet f = text(2 * 30m)\nlet g = json.text({a: 1}, indent=2)\n",
    );
}

#[test]
fn a_fact_with_arguments_is_written_as_a_function_is() {
    fine(
        "rules",
        "let home = env(\"HOME\") ?? \"/\"\nlet text = file.read(path.join(home, \"a\"))\n",
    );
    assert_eq!(
        found("rules", "let a = env()\n"),
        ["1:9 bad_arguments `env` needs `name`"]
    );
    assert_eq!(
        found("rules", "let a = env(1)\n"),
        ["1:13 bad_arguments `name` of `env` takes a text, and this is an int"]
    );
    assert_eq!(
        found("rules", "let a = env(\"A\", \"B\")\n"),
        ["1:18 bad_arguments `env` takes 1 argument, and 2 are written"]
    );
    assert_eq!(
        found("actions", "let a = env(\"A\")\n"),
        ["1:9 not_here the place `actions` does not mount `env`"]
    );
}

#[test]
fn a_longer_name_that_is_not_mounted_is_told_before_a_fact_that_takes_arguments() {
    let pack = crate::Pack::from_json(
        r#"{"pack": "env", "facts": [
             {"name": "env", "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}},
             {"name": "env.names", "type": {"type": "array"}},
             {"name": "row", "type": {"type": "object"}},
             {"name": "row.size"},
             {"name": "rows", "type": {"type": "object"}, "params": {"type": "object", "properties": {"of": {"type": "string"}}}},
             {"name": "rows.size"}]}"#,
    )
    .unwrap();
    let place = crate::Place::from_json(
        r#"{"place": "p", "level": 3, "packs": ["env"], "only": ["env", "row", "rows"]}"#,
    )
    .unwrap();
    let host = Host::new(place, vec![pack]).unwrap();
    let found = |text: &str| -> Vec<String> {
        let found = crate::check(text, &host);
        found.iter().map(|one| one.message.to_string()).collect()
    };
    assert_eq!(
        found("let a = env.names\n"),
        ["the place `p` does not mount `env.names`"]
    );
    // A fact without arguments has fields, of which this is one, and so has a fact that is
    // read without those that it takes.
    assert!(found("let a = row.size\n").is_empty());
    assert_eq!(found("let a = rows.size\n"), [""; 0]);
    assert_eq!(found("let a = rows().size\n"), [""; 0]);
    assert_eq!(found("let a = env.other\n").len(), 1);
}

#[test]
fn an_action_that_is_not_there() {
    let finding = one("rules", "action a() {\n  notfy \"x\"\n}\n");
    assert_eq!(
        (finding.code.as_str(), finding.message.as_str()),
        ("no_action", "no action is named `notfy`")
    );
    assert_eq!(finding.nearest, ["notify"]);
    assert_eq!(
        one("rules", "action a() {\n  zoom\n}\n").nearest,
        ["pane.zoom"]
    );
    // An action of the file is near as well.
    assert_eq!(
        one("rules", "action greet() {\n  gret\n}\n").nearest,
        ["greet"]
    );
    assert_eq!(
        found("rules", "action a() {\n  net.get\n}\n"),
        ["2:3 not_here the place `rules` does not mount the action `net.get`"]
    );
    assert_eq!(
        found("actions", "action a() {\n  command.run [\"ls\"]\n}\n"),
        ["2:3 not_here the place `actions` does not mount the action `command.run`"]
    );
}

#[test]
fn the_arguments_of_an_action_are_checked_where_they_are_written() {
    let step = |step: &str| found("rules", &format!("action a(given) {{\n  {step}\n}}\n"));
    assert_eq!(
        step("notify \"x\" title=\"t\" level=\"warn\""),
        Vec::<String>::new()
    );
    assert_eq!(
        step("notify given title=given level=given"),
        Vec::<String>::new()
    );
    assert_eq!(step("notify"), ["2:3 bad_arguments `notify` needs `text`"]);
    assert_eq!(
        step("notify title=\"t\""),
        ["2:3 bad_arguments `notify` needs `text`"]
    );
    assert_eq!(
        step("notify 5"),
        ["2:10 bad_arguments `text` of `notify` takes a text, and this is an int"]
    );
    assert_eq!(
        step("notify \"x\" titel=\"t\""),
        ["2:14 bad_arguments `notify` has no parameter `titel`"]
    );
    assert_eq!(
        step("notify \"x\" text=\"y\""),
        [
            "2:10 bad_arguments `text` of `notify` is given twice: first without its name, and by its name"
        ]
    );
    assert_eq!(
        step("notify \"x\" title=\"a\" title=\"b\""),
        ["2:24 bad_arguments `title` of `notify` is given twice"]
    );
    assert_eq!(
        step("notify \"x\" level=\"loud\""),
        ["2:20 bad_arguments `level` of `notify` is \"info\" or \"warn\", and this is \"loud\""]
    );
    assert_eq!(
        step("command.run \"ls\""),
        ["2:15 bad_arguments `command` of `command.run` takes a list, and this is a text"]
    );
    assert_eq!(
        step("command.run [\"ls\", 1]"),
        [
            "2:22 bad_arguments an element of `command` of `command.run` takes a text, and this is an int"
        ]
    );
    assert_eq!(
        step("pane.zoom true"),
        ["2:13 bad_arguments `pane.zoom` takes no argument"]
    );
    let finding = one("rules", "action a() {\n  notify \"x\" titel=\"t\"\n}\n");
    assert_eq!(finding.nearest, ["title"]);
    assert_eq!(
        finding.hint.as_deref(),
        Some("`notify TEXT title?=… level?=…`")
    );
    assert_eq!(
        one("rules", "action a() {\n  notify \"x\" level=\"warm\"\n}\n").nearest,
        ["warn"]
    );
}

#[test]
fn a_value_without_its_name_gets_the_name_where_the_action_tells_it() {
    // An action that takes none without a name, and still needs one parameter.
    let source = "action a() {\n  tab.rename \"logs\"\n}\n";
    let finding = one("rules", source);
    assert_eq!(
        finding.message,
        "`tab.rename` takes its arguments by their names, and none without one"
    );
    assert_eq!(
        finding.fixed(source).unwrap(),
        "action a() {\n  tab.rename name=\"logs\"\n}\n"
    );
    // The one that a pack's action still needs.
    let source = "action a() {\n  file.write \"a.txt\" \"hello\"\n}\n";
    let finding = one("rules", source);
    assert_eq!(
        (finding.code.as_str(), finding.message.as_str()),
        ("syntax", "a second argument without its name")
    );
    assert_eq!(
        finding.fixed(source).unwrap(),
        "action a() {\n  file.write \"a.txt\" text=\"hello\"\n}\n"
    );
    // The next ones of an action of the file.
    let source = "action greet(name, title, n: int = 1) {\n  notify name title=title\n}\naction a() {\n  greet \"x\" \"hello\" 2\n}\n";
    let finding = one("rules", source);
    assert!(
        finding
            .fixed(source)
            .unwrap()
            .contains("greet \"x\" title=\"hello\" n=2\n")
    );
    // Where the action does not tell, the finding stays as the grammar has it.
    let finding = one("rules", "action a() {\n  notify \"x\" \"y\"\n}\n");
    assert_eq!((finding.code.as_str(), finding.fix), ("syntax", None));
}

#[test]
fn an_action_of_the_file_takes_what_its_head_says() {
    let source = |step: &str| {
        format!(
            "action greet(name, n: int = 1, how: \"loud\" | \"soft\" = \"soft\") {{\n  notify name\n}}\naction a() {{\n  {step}\n}}\n"
        )
    };
    let step = |step: &str| found("rules", &source(step));
    assert_eq!(step("greet \"x\" n=2 how=\"loud\""), Vec::<String>::new());
    assert_eq!(step("greet name=\"x\""), Vec::<String>::new());
    assert_eq!(step("greet"), ["5:3 bad_arguments `greet` needs `name`"]);
    // A parameter without a type is a text.
    assert_eq!(
        step("greet 5"),
        [
            "1:14 bad_arguments `name` is a text, since the head names no type for it, and is given an int on line 5"
        ]
    );
    assert_eq!(
        step("greet \"x\" n=\"two\""),
        ["5:15 bad_arguments `n` of `greet` takes an int, and this is a text"]
    );
    assert_eq!(
        step("greet \"x\" how=\"hard\""),
        ["5:17 bad_arguments `how` of `greet` is \"loud\" or \"soft\", and this is \"hard\""]
    );
    assert_eq!(
        step("greet \"x\" times=2"),
        ["5:13 bad_arguments `greet` has no parameter `times`"]
    );
    // The value after `=` in a head is of the parameter's type as well.
    assert_eq!(
        found("rules", "action a(n: int = \"one\") {\n  stop\n}\n"),
        ["1:19 bad_arguments `n` of `a` takes an int, and this is a text"]
    );
    // `none` after `=` says "not given", whatever the type, and may be given as well.
    fine(
        "rules",
        "action a(root = none, jobs: int = none, how: \"x\" | \"y\" = none) {\n  stop\n}\naction b() {\n  a root=none jobs=none how=none\n  a \"/\" jobs=2 how=\"x\"\n}\n",
    );
    assert_eq!(
        codes(
            "rules",
            "action a(jobs: int = 1) {\n  stop\n}\naction b() {\n  a jobs=none\n}\n"
        ),
        ["5:10 bad_arguments"]
    );
    // A function of the file takes any value where it names no type.
    fine(
        "rules",
        "fn double(x, by: num = 2) = x * by\nlet a = double(2)\nlet b = double(\"a\", by=3)\n",
    );
    assert_eq!(
        found(
            "rules",
            "fn double(x, by: num = 2) = x * by\nlet a = double(1, \"2\")\n"
        ),
        ["2:19 bad_arguments `by` of `double` takes a number, and this is a text"]
    );
}

#[test]
fn set_changes_a_name_of_the_steps_or_a_kept_value() {
    fine(
        "rules",
        "keep total = 0\naction a() {\n  let n = 1\n  notify \"x\" as said\n  set n += 1\n  set said = none\n  set total += n\n  if n > 1 { set n = 0 }\n}\n",
    );
    let step = |step: &str| {
        found(
            "rules",
            &format!(
                "let limit = 2\nkeep total = 0\naction a(given) {{\n  let n = 1\n  {step}\n}}\n"
            ),
        )
    };
    assert_eq!(
        step("set m = 1"),
        ["5:7 no_fact `set` changes a name that `let`, `as` or `keep` gave, and none gave `m`"]
    );
    assert_eq!(
        step("set given = 1"),
        [
            "5:7 syntax `given` is a parameter, and `set` changes a name that a `let` or an `as` of these steps gave, or a kept value"
        ]
    );
    assert_eq!(
        step("for x in [1] { set x = 2 }"),
        [
            "5:22 syntax `x` is the element of a `for`, and `set` changes a name that a `let` or an `as` of these steps gave, or a kept value"
        ]
    );
    assert_eq!(
        step("set limit = 3"),
        [
            "5:7 syntax `limit` is a `let` of the file, which is computed where it is read, and `set` does not change it"
        ]
    );
    assert_eq!(
        one(
            "rules",
            "action a() {\n  let count = 1\n  set cuont = 2\n}\n"
        )
        .nearest,
        ["count"]
    );
    // A function sets a name of its block, and no kept value.
    fine(
        "rules",
        "fn sum_of(xs) {\n  let t = 0\n  for x in xs { set t += x }\n  return t\n}\n",
    );
    assert_eq!(
        found("rules", "keep total = 0\nfn f() {\n  set total = 1\n}\n"),
        ["3:7 not_here `total` is a kept value, and a function sets none: it only computes"]
    );
}

#[test]
fn a_name_of_the_steps_ends_with_its_block() {
    assert_eq!(
        codes(
            "rules",
            "action a() {\n  if true { let n = 1 }\n  notify text(n)\n}\n"
        ),
        ["3:15 no_fact"]
    );
    assert_eq!(
        codes(
            "rules",
            "action a() {\n  for p in panes { pane.zoom }\n  notify text(p)\n}\n"
        ),
        ["3:15 no_fact"]
    );
    // `as` names what the action gave after its step, and `failed` is there in the `else`.
    assert_eq!(
        codes(
            "rules",
            "action a() {\n  notify \"x\" as said else { notify text(said) }\n  notify text(said) + failed.code\n}\n"
        ),
        ["2:41 no_fact", "3:23 no_fact"]
    );
    // The element of a call for each element is there in its arguments, and its list is not.
    fine(
        "rules",
        "action a() {\n  notify p.title each p in panes where p.zoomed take 2 as all\n  notify text(len(all))\n}\n",
    );
    assert_eq!(
        codes(
            "rules",
            "action a() {\n  notify \"x\" each p in p.inside\n}\n"
        ),
        ["2:24 no_fact"]
    );
    // A `let` at the head of a value, and the names of a search and of a list that is built.
    fine(
        "rules",
        "let a = (let n = len(panes); n * n)\nlet b = [p.title for p in panes where p.zoomed take 3]\nlet c = count p in panes where p.zoomed\n",
    );
    assert_eq!(
        codes("rules", "let a = (let n = 1; n) + n\n"),
        ["1:26 no_fact"]
    );
    // The key of a record that is built reads the element as its value does.
    fine("rules", "let b = {(p.title): p.title for p in panes}\n");
    assert_eq!(
        codes("rules", "let b = {(q.title): p.title for p in panes}\n"),
        ["1:11 no_fact"]
    );
    // A name that is the same for each element is told of once: nothing is looked for by
    // it, since the text may not mean that.
    assert_eq!(
        codes("rules", "let b = {id: p.title for p in panes}\n"),
        ["1:10 syntax"]
    );
    assert_eq!(
        codes("rules", "let b = [p for p in panes take p]\n"),
        ["1:32 no_fact"]
    );
}

#[test]
fn the_values_of_a_retry_are_looked_at() {
    // How often and how long are values of the call as its arguments are: a name that
    // nothing has is told in both, and the element of an `each` is there in both.
    assert_eq!(
        codes("rules", "action a() {\n  notify \"x\" retry n wait d\n}\n"),
        ["2:20 no_fact", "2:27 no_fact"]
    );
    fine(
        "rules",
        "action a() {\n  let n = 2\n  notify p.title retry n + len(p.title) wait 1s * len(p.title) each p in panes\n}\n",
    );
    assert_eq!(
        codes(
            "rules",
            "action a() {\n  notify \"x\" retry splt(\"a\") each p in panes\n  notify \"y\" retry len(p.title)\n}\n"
        ),
        ["2:20 no_function", "3:24 no_fact"]
    );
}

#[test]
fn what_a_place_does_not_take() {
    // Level 1 takes `let`, `fn`, `example`, and the rules that give a value with no modifier.
    fine(
        "guard",
        "let main = \"main\"\nfn on_main(b) = b == main\non tool.use when on_main(folder) => deny(\"not on main\")\nexample on_main(\"main\") gives true\n",
    );
    assert_eq!(
        codes("guard", "action a() {\n  stop\n}\n"),
        ["1:1 not_here"]
    );
    assert_eq!(codes("guard", "keep n = 0\n"), ["1:1 not_here"]);
    assert_eq!(codes("guard", "on state {\n  stop\n}\n"), ["1:1 not_here"]);
    assert_eq!(
        codes("guard", "on state held 2s when true => 1\n"),
        ["1:1 not_here"]
    );
    assert_eq!(
        codes("guard", "use \"a.cotl\" as other\n"),
        ["1:1 not_here"]
    );
    // A place that does not keep takes no `keep`, and one without events no rule.
    assert_eq!(
        found("actions", "keep n = 0\n"),
        ["1:1 not_here the place `actions` does not keep, and takes no `keep`"]
    );
    assert_eq!(
        found("actions", "on state => 1\n"),
        ["1:1 not_here the place `actions` mounts no event, and takes no rule"]
    );
    // Level 2 has no `while`.
    let finding = one("rules", "action a() {\n  while true { stop }\n}\n");
    assert_eq!(
        (
            finding.code.as_str(),
            finding.start.column,
            finding.end.column
        ),
        ("not_here", 3, 8)
    );
    assert!(finding.hint.unwrap().contains("wait until"));
    fine("run", "action a() {\n  while true { notify \"x\" }\n}\n");
}

#[test]
fn a_chain_of_calls_that_closes() {
    let source = "fn a(n) = b(n)\nfn b(n) = if n > 0 then a(n - 1) else 0\nfn c(n) = a(n)\n";
    assert_eq!(
        found("rules", source),
        [
            "1:4 cycle the function `a` reaches itself: a → b → a",
            "2:4 cycle the function `b` reaches itself: a → b → a",
        ]
    );
    fine("run", source);
    assert_eq!(codes("rules", "fn f(n) = f(n)\n"), ["1:4 cycle"]);
    let source =
        "action walk(folder) {\n  each folder\n}\naction each(folder) {\n  walk folder\n}\n";
    assert_eq!(codes("rules", source), ["1:8 cycle", "4:8 cycle"]);
    fine("run", source);
    // A function that an action uses, and that does not reach back, is no chain.
    fine(
        "rules",
        "fn f(n) = n + 1\naction a() {\n  notify text(f(1))\n}\naction b() {\n  a\n  a\n}\n",
    );
    // No `let` of a file is computed from itself, at any level.
    assert_eq!(
        found("run", "let a = b + 1\nlet b = a + 1\n"),
        [
            "1:5 cycle the `let` `a` is computed from itself: a → b → a",
            "2:5 cycle the `let` `b` is computed from itself: a → b → a",
        ]
    );
    assert_eq!(codes("run", "let a = a\n"), ["1:5 cycle"]);
    // A chain through a `let` and a function: at level 3 the function may reach itself,
    // and the hint that says so stands at the function alone.
    let source = "let a = f(1)\nfn f(n) = if n == 0 then 1 else a\n";
    let both = findings("rules", source);
    assert_eq!(
        found("rules", source),
        [
            "1:5 cycle the `let` `a` is computed from itself: a → f → a",
            "2:4 cycle the function `f` reaches itself: a → f → a",
        ]
    );
    assert_eq!(both[0].hint, None);
    assert!(both[1].hint.as_deref().unwrap().contains("is of level 3"));
    fine("run", source);
    // A chain of many functions is followed without a stack of its own length.
    let mut long = String::new();
    for at in 0..5000 {
        long.push_str(&format!("fn f{at}(n) = f{}(n)\n", (at + 1) % 5000));
    }
    assert_eq!(findings("rules", &long).len(), 100);
    fine("run", &long);
}

#[test]
fn a_stream_stands_after_the_in_of_a_for() {
    fine(
        "run",
        "action a(path) {\n  for line in file.lines(path) where line != \"\" take 3 {\n    notify line\n  }\n  for line in input.lines { notify line }\n}\n",
    );
    let message = |source: &str| one("run", source).message;
    let only_there =
        "stands only after the `in` of a `for` among the steps of an action or of a rule";
    assert!(message("let all = input.lines\n").ends_with(only_there));
    assert!(
        message("action a() {\n  notify line each line in input.lines\n}\n").ends_with(only_there)
    );
    assert!(
        message("action a() {\n  for line in input.lines + [] { stop }\n}\n").ends_with(only_there)
    );
    assert!(
        message("fn f() {\n  for line in input.lines { return line }\n}\n")
            .ends_with("a function waits for nothing")
    );
    assert!(
        message("action a() {\n  defer { for line in input.lines { notify line } }\n  stop\n}\n")
            .ends_with("what is put off waits for nothing but its calls")
    );
    let finding = one(
        "rules",
        "action a() {\n  for line in file.lines(\"a\") { notify line }\n}\n",
    );
    assert_eq!(finding.code.as_str(), "not_here");
    assert!(
        finding
            .message
            .ends_with("to a `for` at level 3, and the place `rules` is of level 2")
    );
}

#[test]
fn a_rule_hears_an_event_of_its_place() {
    fine(
        "rules",
        "on state, clock.at \"08:30\" mode restart when event.state == \"idle\" {\n  notify event.session\n}\n",
    );
    let finding = one("rules", "on stat => 1\n");
    assert_eq!(
        (finding.code.as_str(), finding.message.as_str()),
        ("no_event", "no event is named `stat`")
    );
    assert_eq!(finding.nearest, ["state"]);
    assert_eq!(
        found("rules", "on net.down => 1\n"),
        ["1:4 not_here the place `rules` does not mount the event `net.down`"]
    );
    assert_eq!(
        found("rules", "on state \"idle\" => 1\n"),
        ["1:10 bad_arguments the event `state` is asked for nothing"]
    );
    assert_eq!(
        found("rules", "on clock.at 8 => 1\n"),
        [
            "1:13 bad_arguments what the event `clock.at` is asked for takes a text, and this is an int"
        ]
    );
}

#[test]
fn an_answer_is_one_that_the_event_takes() {
    fine(
        "rules",
        "on tool.use when folder == \"/\" => deny(\"not here\")\non tool.use => allow()\non tool.use {\n  return deny(text=\"no\")\n}\non tool.use => {answer: \"allow\"}\n",
    );
    assert_eq!(
        found("rules", "on tool.use => deny()\n"),
        ["1:16 bad_arguments the answer `deny` needs `text`"]
    );
    assert_eq!(
        found("rules", "on tool.use => deny(5)\n"),
        ["1:21 bad_arguments `text` of the answer `deny` takes a text, and this is an int"]
    );
    assert_eq!(
        found("rules", "on tool.use => allow(\"x\")\n"),
        ["1:22 bad_arguments the answer `allow` takes no argument"]
    );
    let finding = one("rules", "on tool.use => {answer: \"ask\"}\n");
    assert_eq!(finding.code.as_str(), "bad_answer");
    assert_eq!(
        finding.message,
        "the event `tool.use` does not take the answer `ask`"
    );
    assert_eq!(finding.hint.as_deref(), Some("it takes `deny` and `allow`"));
    // An answer of another event, and an answer where no rule is.
    assert_eq!(
        found("rules", "on state => deny(\"x\")\n"),
        ["1:13 bad_answer the event `state` does not take the answer `deny`"]
    );
    assert_eq!(
        found("rules", "on state, tool.use => allow()\n"),
        ["1:23 bad_answer the events `state` and `tool.use` do not take the answer `allow`"]
    );
    assert_eq!(
        found("rules", "fn no() = deny(\"x\")\n"),
        ["1:11 no_function `deny` is an answer, and stands in a rule on the event `tool.use`"]
    );
    let source = "on tool.use => allow\n";
    assert_eq!(
        one("rules", source).fixed(source).unwrap(),
        "on tool.use => allow()\n"
    );
    // An answer takes one argument without its name, as an action does.
    let finding = one("rules", "on tool.use => deny(\"a b\", \"c d\")\n");
    assert_eq!(
        finding.message,
        "the answer `deny` takes one argument without its name, first, and the others as NAME=VALUE"
    );
}

#[test]
fn the_warnings() {
    // A text in double quotes that holds the name of something in braces.
    let source = "action a(name) {\n  notify \"{name} in {folder}\"\n}\n";
    let finding = one("rules", source);
    assert_eq!(
        (finding.code.as_str(), finding.is_error()),
        ("plain_braces", false)
    );
    assert_eq!(
        finding.fixed(source).unwrap(),
        "action a(name) {\n  notify f\"{name} in {folder}\"\n}\n"
    );
    fine(
        "rules",
        "let a = \"{nothing} {}\"\nlet b = '{folder}'\nlet c = f\"{folder}\"\n",
    );
    let finding = one("rules", "let a = \"{folder} {\"\n");
    assert_eq!(
        (
            finding.code.as_str(),
            finding.fix.is_none(),
            finding.hint.is_some()
        ),
        ("plain_braces", true, true)
    );
    // Beside a comparison `or` is what is meant only where brackets hold the `??` alone.
    for (value, fixed) in [
        (
            "folder == (folder ?? \"/\")",
            Some("folder == (folder or \"/\")"),
        ),
        ("folder == folder ?? \"/\"", None),
    ] {
        let finding = one("rules", &format!("let a = {value}\n"));
        let fixed = fixed.map(|fixed| format!("let a = {fixed}\n"));
        assert_eq!(
            finding.fixed(&format!("let a = {value}\n")),
            fixed,
            "{value}"
        );
    }
    // `??` after a fact that always has a value.
    let source = "let a = folder ?? \"/\"\nlet b = program ?? \"sh\"\nlet c = agent.kind ?? 1\n";
    let finding = one("rules", source);
    assert_eq!(
        (
            finding.code.as_str(),
            finding.start.column,
            finding.end.column
        ),
        ("never_none", 16, 18)
    );
    assert!(
        finding
            .fixed(source)
            .unwrap()
            .starts_with("let a = folder or \"/\"\n")
    );
    // Beside a comparison `or` would take the comparison before it: there is no fix.
    for value in [
        "program == folder ?? \"/\"",
        "first x in panes where x.folder == folder ?? \"/\"",
    ] {
        let finding = one("rules", &format!("let a = {value}\n"));
        assert_eq!(finding.code.as_str(), "never_none", "{value}");
        let fixed = finding.fix.is_some();
        assert_eq!(fixed, value.starts_with("first"), "{value}");
        assert!(finding.hint.unwrap().contains(" read before a comparison") != fixed);
    }
    // A step that begins with a word of the language which is also an action of the file.
    assert_eq!(
        codes(
            "rules",
            "action stop() {\n  notify \"x\"\n}\naction a() {\n  stop\n}\n"
        ),
        ["5:3 step_word"]
    );
    // A `while` whose steps wait and use no action.
    assert_eq!(
        codes(
            "run",
            "action a(p) {\n  while not file.read(p) { wait 1s }\n}\n"
        ),
        ["2:3 polling"]
    );
    fine(
        "run",
        "action a(p) {\n  while true { wait 1s; notify \"x\" }\n}\n",
    );
}

/// What the warning `shadowed` says of steps of level 3, and what `--fix` makes of it.
fn shadowed(steps: &str) -> Vec<(String, String, bool)> {
    let source = format!("keep kept = 0\naction a(p, given: int) {{\n{steps}\n}}\n");
    let place = r#"{"place": "p", "level": 3, "packs": ["desk"], "keeps": true, "units": 1000, "calls": 9}"#;
    let packs = vec![Pack::from_json(DESK).unwrap()];
    let host = Host::new(Place::from_json(place).unwrap(), packs).unwrap();
    let all = check(&source, &host);
    let told = |finding: &Finding| {
        assert_eq!(finding.code.as_str(), "shadowed", "{steps}\n{all:#?}");
        assert!(!finding.is_error());
        let (from, to) = finding.bytes;
        assert_eq!(
            finding.fix.as_deref(),
            (&source[from as usize..to as usize] == "let").then_some("set"),
            "{steps}"
        );
        (
            format!("{}:{}", finding.start.line, finding.start.column),
            finding.message.clone(),
            finding.fix.is_some(),
        )
    };
    all.iter().map(told).collect()
}

/// Where the warning stands, whether it has a fix, and whether it is the one of a `while`.
fn shadowed_at(steps: &str) -> Vec<(String, bool, bool)> {
    let all = shadowed(steps).into_iter();
    all.map(|(at, message, fix)| (at, fix, message.contains("`while`")))
        .collect()
}

#[test]
fn a_new_name_that_nothing_reads_and_that_stands_before_one_outside() {
    let told = shadowed("let n = 0\nfor x in panes {\n  let n = n + 1\n}\nnotify text(n)");
    assert_eq!(
        told,
        [(
            "5:3".to_owned(),
            "`let n` gives a new name that ends with its block, and nothing reads it: the `n` outside stays as it was".to_owned(),
            true
        )]
    );
    let at = |place: &str, fix| vec![(place.to_owned(), fix, false)];
    // The name outside is of an `as` or a kept value, and the new one of an `as`.
    let temp = "file.temp as n\nif given > 1 {\n  let n = \"x\"\n}\nnotify n.path";
    assert_eq!(shadowed_at(temp), at("5:3", true));
    assert_eq!(
        shadowed_at("if given > 1 {\n  let kept = kept + 1\n}"),
        at("4:3", true)
    );
    // The steps of the action are a block of their own.
    assert_eq!(shadowed_at("let kept = 1"), at("3:1", true));
    assert_eq!(
        shadowed_at("let n = 0\nif given > 1 {\n  file.temp as n\n}\nnotify text(n)"),
        at("5:16", false)
    );
    // A block that gives the name twice is told of the last one.
    assert_eq!(
        shadowed_at("let n = 0\nif given > 1 {\n  let n = 1\n  let n = 2\n}\nnotify text(n)"),
        at("6:3", true)
    );
    // Something reads it, in its block or in one inside, or changes it.
    for steps in [
        "let n = 0\nif given > 1 {\n  let n = n + 1\n  notify text(n)\n}\nnotify text(n)",
        "let n = 0\nif given > 1 {\n  let n = 1\n  for x in panes { notify text(n) }\n}\nnotify text(n)",
        "let n = {a: 0}\nif given > 1 {\n  let n = {a: 1}\n  notify text(n.a)\n}\nnotify text(n.a)",
        "let n = 0\nif given > 1 {\n  let n = 1\n  set n = 2\n}\nnotify text(n)",
        // Two blocks side by side, and the same block twice: neither is inside the other.
        "if given > 1 {\n  let n = 1\n} else {\n  let n = 2\n}",
        "let n = 0\nlet n = 1",
        // A name that is not to be read.
        "let _ = 0\nlet _n = 0\nif given > 1 {\n  let _n = 1\n  file.temp as _\n}",
        // `set` changes none of these names.
        "if given > 1 {\n  let given = 1\n}",
        "for n in panes {\n  if given > 1 {\n    let n = 1\n  }\n}",
        "let n = 0\nlet all = [n + 1 for n in [1, 2]]\nnotify text(all[0] + n)",
    ] {
        assert_eq!(shadowed(steps), [], "{steps}");
    }
    // A `let` of the file, which `set` does not change, and a kept value in a function.
    fine(
        "rules",
        "let n = 0\nkeep k = 0\naction a() {\n  let n = 1\n}\nfn f(x) {\n  if x { let k = 1 }\n  return n\n}\n",
    );
    assert_eq!(
        codes(
            "rules",
            "fn sum(all: [int]) {\n  let sum = 0\n  for x in all { let sum = sum + x }\n  return sum\n}\n"
        ),
        ["3:18 shadowed"]
    );
}

#[test]
fn a_new_name_that_the_condition_of_a_while_never_sees() {
    let told =
        shadowed("file.temp as got\nwhile got.path {\n  file.temp as got\n  notify got.path\n}");
    assert_eq!(
        told,
        [(
            "5:16".to_owned(),
            "the condition of this `while` reads the `got` outside, and `as got` gives a new name that ends with its block: the condition never sees it".to_owned(),
            false
        )]
    );
    let at = |place: &str, fix| vec![(place.to_owned(), fix, true)];
    // Nothing reads it: it is told once, as that of the `while`.
    assert_eq!(
        shadowed_at("let n = 0\nwhile n < 3 {\n  notify \"x\"\n  let n = n + 1\n}"),
        at("6:3", true)
    );
    // In a block of the loop, and the first of two.
    assert_eq!(
        shadowed_at(
            "let n = 0\nwhile n < 3 {\n  if given > 1 {\n    let n = n + 1\n    notify text(n)\n  }\n  let n = 1\n  notify text(n)\n}"
        ),
        at("6:5", true)
    );
    // `set` changes no parameter: there is no fix.
    assert_eq!(
        shadowed_at("while given > 1 {\n  let given = 1\n  notify text(given)\n}"),
        at("4:7", false)
    );
    // Two loops that read it are told of once, and so is the one inside alone.
    for around in ["n < 9", "given > 1"] {
        assert_eq!(
            shadowed_at(&format!(
                "let n = 0\nwhile {around} {{\n  while n < 5 {{\n    let n = n + 1\n    notify text(n)\n  }}\n}}"
            )),
            at("6:5", true),
            "{around}"
        );
    }
    // The condition reads a name of its own before the one outside.
    assert_eq!(
        shadowed_at(
            "let n = 0\nwhile (any n in [1, 2] where n > given) and n < 3 {\n  let n = 1\n  notify text(n)\n}"
        ),
        at("5:3", true)
    );
    for steps in [
        // The loop changes the name outside, before the new name or behind its block.
        "let n = 0\nwhile n < 3 {\n  if given > 1 {\n    let n = text(n)\n    notify n\n  }\n  set n += 1\n}",
        "let n = 0\nwhile n < 3 {\n  set n += 1\n  let n = text(n)\n  notify n\n}",
        "let n = [0]\nwhile n[0] < 3 {\n  set n[0] += 1\n  let n = text(n[0])\n  notify n\n}",
        // The condition reads a name of its own, and the loop another.
        "let n = 0\nwhile any n in [1, 2] where n > given {\n  let n = 1\n  notify text(n)\n}",
        // The new name stands before one that the loop gives, which the condition does not read.
        "let n = 0\nwhile n < 3 {\n  for n in panes {\n    if given > 1 {\n      let n = 1\n      notify text(n)\n    }\n  }\n}",
        // The steps read the name, and the condition does not.
        "let n = 0\nlet m = 0\nwhile m < 3 {\n  notify text(n)\n  let n = 1\n  notify text(n)\n  set m += 1\n}",
        // The new name is behind the loop.
        "let n = 0\nwhile n < 3 {\n  set n += 1\n}\nif given > 1 {\n  let n = 1\n  notify text(n)\n}",
    ] {
        assert_eq!(shadowed(steps), [], "{steps}");
    }
    // The loop changes it, and a new name inside is read by nothing: that is the other warning.
    assert_eq!(
        shadowed_at(
            "let n = 0\nwhile n < 3 {\n  if given > 1 {\n    let n = 1\n  }\n  set n += 1\n}"
        ),
        [("6:5".to_owned(), true, false)]
    );
    // A `set` of the new name is none of the one outside.
    assert_eq!(
        shadowed_at("let n = 0\nwhile n < 3 {\n  let n = 1\n  set n += 1\n  notify text(n)\n}"),
        at("5:3", true)
    );
}

#[test]
fn a_place_whose_runs_do_not_wait_takes_nothing_that_waits() {
    let host = |level: u8, waits: bool| {
        let place = format!(
            r#"{{"place": "game", "level": {level}, "packs": ["desk"], "waits": {waits}, "keeps": true, "units": 1000, "calls": 9}}"#
        );
        let packs = vec![Pack::from_json(DESK).unwrap()];
        Host::new(Place::from_json(&place).unwrap(), packs).unwrap()
    };
    let waits = [
        ("action a() {\n  wait 1s\n}\n", "2:3", "2:10", "`wait`"),
        (
            "action a() {\n  wait until program != none up to 5s else {\n    pane.zoom\n  }\n}\n",
            "2:3",
            "2:38",
            "`wait until`",
        ),
        (
            "action a() {\n  pane.zoom retry 2 wait 1s\n}\n",
            "2:13",
            "2:28",
            "`wait` of a `retry`",
        ),
        (
            "on state held 5m when program != none {\n  pane.zoom\n}\n",
            "1:10",
            "1:17",
            "`held`",
        ),
        (
            "on state every 5s when program != none {\n  pane.zoom\n}\n",
            "1:10",
            "1:18",
            "`every`",
        ),
    ];
    for (source, start, end, what) in waits {
        for level in [2, 3] {
            assert_eq!(check(source, &host(level, true)), [], "{source}");
            let all = check(source, &host(level, false));
            let [finding] = &all[..] else {
                panic!("{source}\n{all:#?}");
            };
            let at = |at: crate::Position| format!("{}:{}", at.line, at.column);
            assert!(finding.is_error() && finding.code == Code::NotHere);
            assert_eq!((&*at(finding.start), &*at(finding.end)), (start, end));
            assert_eq!(
                finding.message,
                format!("the runs of the place `game` do not wait: no {what}")
            );
            assert!(finding.hint.is_some());
        }
    }
    // Each step that waits is told, and nothing else.
    let all = "keep n = 0\naction a() {\n  pane.zoom retry 2\n  set n += 1\n  defer { pane.zoom }\n  pane.zoom each p in panes concurrent 2\n  stop\n}\non clock.at \"08:00\" mode queue 2 {\n  a\n}\n";
    assert_eq!(check(all, &host(2, false)), []);
    // The hint of a `while` names nothing that the place does not take.
    let turns = "action a() {\n  while program != none { pane.zoom }\n}\n";
    for waits in [true, false] {
        let all = check(turns, &host(2, waits));
        let hint = all[0].hint.as_deref().unwrap();
        assert_eq!(hint.contains("wait until"), waits);
    }
}

#[test]
fn an_example_is_read_for_its_names() {
    fine(
        "rules",
        "fn f(n) = n + 1\nexample f(1) gives 2\nexample f(len(folder)) given {folder: \"/a\"} gives 3\non state when event.state == \"idle\" {\n  notify \"idle\"\n}\nexample {event: {state: \"idle\"}} gives [\"notify\"]\nexample {event: {state: \"busy\"}, \"agent.state\": none} gives []\nexample f(1) gives 2\n",
    );
    assert_eq!(
        codes("rules", "example g(1) gives 2\n"),
        ["1:9 no_function"]
    );
    assert_eq!(
        found("rules", "fn f(n) = n\nexample f(1) given folder gives 1\n"),
        ["2:20 syntax what an example is given is a written record: `given {NAME: VALUE}`"]
    );
    // A record at that place after anything but a rule or an action is a value as any other.
    assert_eq!(
        codes("rules", "let a = 1\nexample {a: nothing} gives {a: 1}\n"),
        ["2:13 no_fact"]
    );
}

#[test]
fn names_are_looked_for_once_the_text_is_of_the_grammar() {
    // The `let` could not be read: its name is no finding of each line that uses it.
    let all = codes(
        "rules",
        "action a() {\n  let n = (1 +\n  notify text(n)\n  notify text(m)\n}\n",
    );
    assert!(
        !all.is_empty() && all.iter().all(|code| code.ends_with("syntax")),
        "{all:?}"
    );
    // What is wrong and has its fix is read as fixed, and the names are looked for.
    assert_eq!(
        codes("rules", "let a = folder == \"/\" && nothing\n"),
        ["1:23 syntax", "1:26 no_fact"]
    );
}

/// Files that took time by the square of their length while a name was looked for by
/// going through what is open, or a head through its parameters: read so, each of them
/// would take minutes here.
#[test]
fn a_file_is_read_in_time_in_proportion_to_its_text() {
    let numbered =
        |count: usize, line: &dyn Fn(usize) -> String| -> String { (0..count).map(line).collect() };
    // A name with a hundred thousand dots, as a value, as a function and as an action.
    let dots = ".b".repeat(100_000);
    assert_eq!(
        codes("run", &format!("let a = zz{dots}\n")),
        ["1:9 no_fact"]
    );
    assert_eq!(
        codes("run", &format!("let a = zz{dots}(1)\n")),
        ["1:9 no_function"]
    );
    assert_eq!(
        codes("run", &format!("action a() {{\n  zz{dots} 1\n}}\n")),
        ["2:3 no_action"]
    );
    // Names of a block and of the file, each used once.
    let lets = numbered(20_000, &|at| format!("  let a{at} = {at}\n"));
    let uses = numbered(20_000, &|at| format!("  notify text(a{at})\n"));
    fine("run", &format!("action a() {{\n{lets}{uses}}}\n"));
    let lets = numbered(20_000, &|at| format!("let a{at} = {at}\n"));
    let uses = numbered(20_000, &|at| format!("let b{at} = a{at} + 1\n"));
    fine("run", &format!("{lets}{uses}"));
    // A head of many parameters, used many times.
    let params = numbered(20_000, &|at| format!("p{at} = 0, "));
    let calls = numbered(20_000, &|at| format!("let c{at} = f()\n"));
    fine("run", &format!("fn f({params}last = 0) = 1\n{calls}"));
    let params = numbered(20_000, &|at| format!("p{at} = \"\", "));
    let calls = "  act\n".repeat(20_000);
    fine(
        "run",
        &format!("action act({params}last = \"\") {{\n  stop\n}}\naction a() {{\n{calls}}}\n"),
    );
}

#[test]
fn a_fix_that_is_put_in_takes_its_finding_away() {
    let sources = [
        ("rules", "let a = program == null\n"),
        ("rules", "let a = folder()\n"),
        ("rules", "let a = replace(t=folder, \"a\", \"b\")\n"),
        ("rules", "let a = re.find(folder, \"x+\")\n"),
        ("rules", "action a() {\n  tab.rename \"logs\"\n}\n"),
        ("rules", "action a() {\n  file.write \"a\" \"b\"\n}\n"),
        ("rules", "on tool.use => allow\n"),
        ("rules", "action a(name) {\n  notify \"{name}\"\n}\n"),
        ("rules", "let a = folder ?? \"/\"\n"),
    ];
    for (place, source) in sources {
        let all = findings(place, source);
        let with_fix: Vec<&Finding> = all.iter().filter(|finding| finding.fix.is_some()).collect();
        assert_eq!(with_fix.len(), 1, "{source}\n{:#?}", found(place, source));
        let fixed = with_fix[0].fixed(source).unwrap();
        assert_eq!(
            found(place, &fixed),
            Vec::<String>::new(),
            "{source} → {fixed}"
        );
    }
}

#[test]
fn a_text_with_values_for_a_shell_is_refused() {
    // The program by its name, with `-c` alone or among the letters of an option, and
    // the first element after it that is no option.
    for command in [
        r#"["sh", "-c", f"grep {word} notes"]"#,
        r#"["/bin/bash", "-euc", f"grep {word} notes"]"#,
        r#"["zsh", "-c", "-e", f"grep {word} notes"]"#,
        r#"["fish", "-c", f"grep {lower(word)} notes"]"#,
        r#"["dash", "-c", f"a {word} b {word}", "dash", word]"#,
        r#"command=["sh", "-c", f"{word}"]"#,
    ] {
        let source = format!("action a(word) {{\n  command.run {command}\n}}\n");
        let finding = one("rules", &source);
        assert_eq!(
            (
                finding.code.as_str(),
                finding.is_error(),
                finding.fix.is_none()
            ),
            ("shell_placeholder", true, true),
            "{command}"
        );
    }
    // The finding stands at the text, names its first value, and its hint hands each
    // value over as an argument of its own, with the program and its option as written.
    let source = "action a(word, other) {\n  command.run [\"/bin/sh\", \"-ec\", f\"grep {word} {other}\"]\n}\n";
    let finding = one("rules", source);
    assert_eq!((finding.start.line, finding.start.column), (2, 34));
    assert_eq!(
        finding.message,
        "this text is code for `sh`, and `{word}` in it is read as code too: a space, a quote or a `;` in the value changes what is run"
    );
    assert_eq!(
        finding.hint.as_deref(),
        Some(
            "hand the value over as an argument of its own: [\"/bin/sh\", \"-ec\", \"… \\\"$1\\\" … \\\"$2\\\" …\", \"sh\", word, other]"
        )
    );
    // What is no such text: the value as an argument of its own, a text without
    // values, a text that is joined, another program, a shell without `-c`, and a
    // shell that another program starts.
    for command in [
        r#"["sh", "-c", "grep \"$1\" notes", "sh", word]"#,
        r#"["sh", "-c", f"echo plain"]"#,
        r#"["sh", "-c", "echo " + word]"#,
        r#"["echo", "-c", f"{word}"]"#,
        r#"["sh", "--color", f"{word}"]"#,
        r#"["sh", f"{word}.sh"]"#,
        r#"["env", "sh", "-c", f"{word}"]"#,
        r#"[word, "-c", f"{word}"]"#,
    ] {
        fine(
            "rules",
            &format!("action a(word) {{\n  command.run {command}\n}}\n"),
        );
    }
}

#[test]
fn a_name_that_nothing_has_is_found_behind_the_warnings_of_a_file() {
    let warned = format!("let w = [{}]\n", vec![r"'\n'"; 150].join(", "));
    let source = format!("{warned}action a() {{\n  notify nothing_has_this\n  pane.nope\n}}\n");
    let all = findings("rules", &source);
    let errors: Vec<_> = all
        .iter()
        .filter(|finding| finding.level == crate::Level::Error)
        .map(|finding| (finding.start.line, finding.code.as_str()))
        .collect();
    assert_eq!(errors, [(3, "no_fact"), (4, "no_action")], "{all:#?}");
    assert_eq!(all.len(), 102);
}

/// A host with families of facts: the variables of a session and of the one in front,
/// a family with arguments, one that gives a stream, and one of a pack that the place
/// does not mount.
fn with_families(level: u8, only: &str) -> Host {
    let term = r#"{"pack": "term", "facts": [
        {"name": "folder", "type": {"type": "string"}},
        {"name": "var.*", "type": {"type": "string"}},
        {"name": "front.var.*", "type": {"type": "string"}},
        {"name": "front.folder", "type": {"type": "string"}},
        {"name": "secret.*", "type": {"type": ["string", "null"]}, "of_run": true,
         "params": {"type": "object", "properties": {"scope": {"type": "string"}}, "required": ["scope"]}},
        {"name": "feed.*", "stream": true}
      ],
      "actions": [{"name": "say", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}]}"#;
    let net = r#"{"pack": "net", "facts": [{"name": "net.var.*"}]}"#;
    let place = format!(
        r#"{{"place": "p", "level": {level}, "packs": ["term"]{only}, "units": 10000, "calls": 10}}"#
    );
    let packs = [term, net].map(|pack| Pack::from_json(pack).unwrap());
    Host::new(Place::from_json(&place).unwrap(), packs.into()).unwrap()
}

#[test]
fn a_family_of_facts_has_every_name_with_one_word_for_its_star() {
    let told = |host: &Host, source: &str| -> Vec<String> {
        let found = check(source, host);
        let each = found.iter().map(|finding| {
            format!(
                "{}:{} {} {}",
                finding.start.line,
                finding.start.column,
                finding.code.as_str(),
                finding.message
            )
        });
        each.collect()
    };
    let host = with_families(1, "");
    // A name of a family is a fact, with fields after it as after any other, and in a
    // text with values.
    let source = "let a = var.file ends \".rs\" and front.var.in_editor == \"1\"\n\
                  let b = var.file.anything\n\
                  let c = f\"{var.file}:{front.folder}\"\n";
    assert_eq!(told(&host, source), Vec::<String>::new());
    // The family is no name by itself, and no word alone is near it.
    let found = check("let a = var\n", &host);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].code.as_str(), "no_fact");
    assert!(found[0].nearest.is_empty(), "{:?}", found[0].nearest);
    // A name that is near one of a family is told with the word that was written.
    let nearest = |source: &str| check(source, &host).remove(0).nearest;
    assert_eq!(nearest("let a = vars.file\n"), ["var.file"]);
    assert_eq!(nearest("let a = front.vr.file\n"), ["front.var.file"]);
    assert_eq!(nearest("let a = front.foldr\n"), ["front.folder"]);
    // And never with the family as its pack writes it, which no file can write.
    assert_eq!(nearest("let a = vara.x\n"), ["var.x"]);
    assert_eq!(nearest("let a = secre.a(\"user\")\n"), ["secret.a"]);
    assert!(nearest("let a = file(\"user\")\n").is_empty());
    // A call is near the families that take arguments, and near no other.
    assert!(nearest("let a = vars.file(\"user\")\n").is_empty());
    // The last word is not weighed: a long one brings no family nearer.
    for far in [
        "let a = tab.title_of_window\n",
        "let a = env.HOME_FOLDER\n",
        "let a = fold.a_long_name\n",
        "let a = agent.status_line(\"user\")\n",
    ] {
        assert!(nearest(far).is_empty(), "{far}");
    }
    // What is told of a fact names it as it was written.
    assert_eq!(
        told(&host, "let a = var.file ?? \"x\"\n"),
        [
            "1:18 never_none the fact `var.file` always has a value, so what stands after `??` is never taken"
        ]
    );
    assert_eq!(
        told(&host, "let a = \"{var.file}\"\n"),
        [
            "1:9 plain_braces this text holds `{var.file}` as it is written: only a text with `f` before it reads a value in braces"
        ]
    );
    assert_eq!(
        told(&host, "let a = net.var.up\n"),
        ["1:9 not_here the place `p` does not mount `net.var.up`"]
    );
    // A family is a fact in all else: it may take arguments, and be of the run.
    assert_eq!(
        told(&host, "let a = secret.api(\"user\") ?? \"\"\n"),
        Vec::<String>::new()
    );
    assert_eq!(
        told(&host, "let a = secret.api\n"),
        [
            "1:9 bad_arguments the fact `secret.api` is asked with its arguments: `secret.api(scope)`"
        ]
    );
    assert_eq!(
        told(&host, "let a = var.file(1)\n"),
        [
            "1:17 bad_arguments the fact `var.file` takes no arguments, and is read by its name alone"
        ]
    );
    // And give a stream, to a `for` at level 3.
    let streams = with_families(3, "");
    let source = "action a() {\n  for line in feed.news {\n    say line\n  }\n}\n";
    assert_eq!(told(&streams, source), Vec::<String>::new());
    let found = told(&with_families(2, ""), source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].starts_with("2:15 not_here `feed.news` gives its elements one at a time"),
        "{found:?}"
    );
    // A place mounts a family whole, or none of it.
    let narrow = with_families(1, r#", "only": ["folder", "var.*"]"#);
    assert_eq!(
        told(&narrow, "let a = var.file\nlet b = front.var.file\n"),
        ["2:9 not_here the place `p` does not mount `front.var.file`"]
    );
}

#[test]
fn the_nearest_names_of_one_reading_have_their_work_together() {
    // 270 `let`s with names of 60 characters, and 60 more that each name nothing,
    // under a name that is near every one of the 270. A finding holds its name
    // against each: 121 steps to look at a name and 3,600 for the pairs of their
    // characters, a little over a million for a finding with the other names of
    // the file. The work of one reading, 16,777,216 steps, reaches sixteen of them.
    let name = |at: usize| format!("{}{at:05}", "n".repeat(55));
    let mut source = String::new();
    for at in 0..270 {
        source.push_str(&format!("let {} = 1\n", name(at)));
    }
    for at in 0..60 {
        source.push_str(&format!("let w{at} = {}\n", name(270 + at)));
    }
    let found = check(&source, &host("guard"));
    assert_eq!(found.len(), 60, "{:?}", found.first());
    assert!(found.iter().all(|one| one.code.as_str() == "no_fact"));
    let near: Vec<usize> = found.iter().map(|one| one.nearest.len()).collect();
    assert_eq!(near[..16], [3; 16]);
    assert_eq!(near[16..], [0; 44]);
}

/// Packs whose names are names of functions of the language: `lines` and `keys` are
/// facts that take no arguments, `len` is a fact that takes one, and `sort` is an
/// answer of two events of two packs.
const SAME: [&str; 3] = [
    r#"{"pack": "one",
        "facts": [
          {"name": "lines", "type": {"type": "integer"}},
          {"name": "keys", "type": {"type": "array"}},
          {"name": "len", "type": {"type": "integer"},
           "params": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
          {"name": "ver.now", "type": {"type": "integer"}}],
        "events": [{"name": "came", "answers": [{"name": "sort", "main": "by",
          "params": {"type": "object", "properties": {"by": {"type": "string"}}}}]}]}"#,
    r#"{"pack": "two", "events": [{"name": "went", "answers": [{"name": "sort"}, {"name": "drop"}]}]}"#,
    r#"{"pack": "elsewhere", "facts": [{"name": "upper", "type": {"type": "string"},
        "params": {"type": "object", "properties": {"t": {"type": "string"}}}}]}"#,
];

fn same() -> Host {
    let place = r#"{"place": "same", "level": 2, "packs": ["one", "two"], "keeps": true, "units": 1000, "calls": 10}"#;
    let packs = SAME.map(|pack| Pack::from_json(pack).unwrap()).into();
    Host::new(Place::from_json(place).unwrap(), packs).unwrap()
}

/// What is found at the place whose names are names of the language, each as its line,
/// its level, its code and its hint.
fn found_same(source: &str) -> Vec<String> {
    let found = check(source, &same());
    let shown = found.iter().map(|finding| {
        format!(
            "{} {} {} {}",
            finding.start.line,
            finding.level.as_str(),
            finding.code,
            finding.hint.as_deref().unwrap_or_default()
        )
    });
    shown.collect()
}

#[test]
fn what_the_place_gives_for_brackets_comes_before_the_language() {
    let hint = |by: &str, name: &str| {
        format!(
            "{by} the name `{name}`, and what a place gives comes before the language: at this place no file reaches the function"
        )
    };
    assert_eq!(
        found_same("let a = len(\"x\")\nlet b = len(\"y\") + 1\n"),
        [
            format!(
                "1 warning hides_function {}",
                hint("the pack `one` gives", "len")
            ),
            format!(
                "2 warning hides_function {}",
                hint("the pack `one` gives", "len")
            ),
        ]
    );
    assert_eq!(
        found_same("on came => sort(\"size\")\non came, went => sort()\n"),
        [
            format!(
                "1 warning hides_function {}",
                hint("the pack `one` gives", "sort")
            ),
            format!(
                "2 warning hides_function {}",
                hint("the packs `one` and `two` give", "sort")
            ),
        ]
    );
    // Outside a rule there is no answer, and the function is there.
    assert_eq!(found_same("let a = sort([2, 1])\n"), Vec::<String>::new());
    // What the file writes comes first, and the file shows it.
    let own = "fn len(x) = 1\nfn sort(x) = x\nlet a = len(\"x\")\non came => sort(none)\n";
    assert_eq!(found_same(own), Vec::<String>::new());
    // The value of a `keep` names no fact, whatever the fact is called.
    assert_eq!(found_same("keep a = len(\"x\")\n").len(), 1);
}

#[test]
fn a_step_that_names_a_value_is_told_what_the_name_is() {
    let told = |source: &str| {
        let found = check(source, &same());
        let shown = found.into_iter().map(|finding| {
            let hint = finding.hint.unwrap_or_default();
            format!("{} | {hint}", finding.message)
        });
        shown.collect::<Vec<String>>()
    };
    let a = |name: &str, kind: &str, hint: &str| {
        vec![format!(
            "`{name}` is {kind}: it gives a value, and a step uses an action | {hint}"
        )]
    };
    let named =
        |form: &str| format!("`let NAME = {form}` names its value, and an argument may hold it");
    // An answer of the event, a function of the language elsewhere.
    assert_eq!(
        told("on came {\n  sort \"size\"\n}\n"),
        a(
            "sort",
            "an answer",
            "a rule gives its answer with `return sort(…)`"
        )
    );
    assert_eq!(
        told("action a() {\n  sort \"size\"\n}\n"),
        a("sort", "a function", &named("sort(…)"))
    );
    // A fact with arguments comes before the function, and one without after it: the
    // form of the hint is one that is read.
    assert_eq!(
        told("action a() {\n  len \"x\"\n}\n"),
        a("len", "a fact", &named("len(…)"))
    );
    assert_eq!(
        told("action a() {\n  lines \"x\"\n}\n"),
        a("lines", "a function", &named("lines(…)"))
    );
    assert_eq!(
        told("action a() {\n  ver.now\n}\n"),
        a("ver.now", "a fact", &named("ver.now"))
    );
    // What the file writes comes first.
    assert_eq!(
        told("fn sort(x) = x\non came {\n  sort \"size\"\n}\n"),
        a("sort", "a function", &named("sort(…)"))
    );
}

#[test]
fn a_fact_that_brackets_cannot_mean_hides_no_function() {
    // Two facts without arguments, and one that the place does not mount.
    let source = "let a = lines(\"x\\ny\")\nlet b = keys({a: lines})\nlet c = upper(\"x\")\nlet d = keys\nkeep e = lines(\"x\")\n";
    assert_eq!(found_same(source), Vec::<String>::new());
    // Where no function has the name, the brackets are still told.
    assert_eq!(
        found_same("let a = ver.now()\n"),
        ["1 error bad_arguments "]
    );
}

#[test]
fn a_file_that_runs_has_the_names_that_the_check_said() {
    struct Facts;
    impl crate::Facts for Facts {
        fn fact(&mut self, name: &str, args: &[crate::Value]) -> crate::Fallible<crate::Value> {
            assert_eq!((name, args.len()), ("len", 1));
            Ok(crate::Value::Int(700))
        }
    }
    struct None;
    impl crate::Files for None {
        fn used(&mut self, _: &str, _: &str) -> Result<crate::Used, crate::UseError> {
            Err("no file is there".into())
        }
    }
    let source = "let a = len(\"x\")\nlet b = lines(\"x\\ny\")[1] + upper(\"z\")\n";
    let host = same();
    let loaded = crate::load("same.cotl", source, &host, &mut None).expect("the file");
    let mut shown = Vec::new();
    for name in ["a", "b"] {
        let computed = loaded.compute(name, &mut Facts, &crate::Ahead(0));
        let mut out = String::new();
        crate::ops::write(&computed.unwrap().value.unwrap(), &mut out);
        shown.push(out);
    }
    assert_eq!(shown, ["700", "\"yZ\""]);
}

#[test]
fn an_answer_and_a_fact_with_arguments_do_not_have_one_name() {
    let answers = r#"{"pack": "a", "events": [{"name": "e", "answers": [{"name": "size"}]}]}"#;
    let asked = r#"{"pack": "b", "facts": [{"name": "size", "params": {"type": "object"}}]}"#;
    let plain = r#"{"pack": "b", "facts": [{"name": "size"}]}"#;
    let at = |place: &str, other: &str| {
        let packs = [answers, other].map(|pack| Pack::from_json(pack).unwrap());
        Host::new(Place::from_json(place).unwrap(), packs.into())
    };
    let both = r#"{"place": "p", "level": 1, "packs": ["a", "b"], "units": 100}"#;
    assert_eq!(
        at(both, asked).map(|_| ()).unwrap_err().to_string(),
        "the pack `a` has the answer `size` and the pack `b` a fact with arguments of that name, and the place `p` mounts both"
    );
    // A fact without arguments is not written with brackets, and one place may mount
    // the two apart.
    assert!(at(both, plain).is_ok());
    let one = r#"{"place": "p", "level": 1, "packs": ["a", "b"], "only": ["e"], "units": 100}"#;
    assert!(at(one, asked).is_ok());
}

/// What is found at a place with two events that say their fields, one that takes any,
/// and an action `machine.ask`: each as its line, its code and its message.
fn found_of_events(source: &str) -> Vec<String> {
    let pack = r#"{"pack": "p", "version": 1,
      "facts": [{"name": "machine.name", "type": {"type": "string"}}],
      "actions": [
        {"name": "machine.ask", "gives": {"type": "object"}},
        {"name": "note", "main": "text", "params": {"type": "object",
          "properties": {"text": {"type": "string"}}, "required": ["text"]}}
      ],
      "events": [
        {"name": "opened", "fields": {"type": "object",
          "properties": {"path": {"type": "string"}, "size": {"type": "integer"}}}},
        {"name": "closed", "fields": {"type": "object",
          "properties": {"path": {"type": "string"}, "why": {"type": "string"}}}},
        {"name": "other", "fields": {"type": "object"}}
      ]}"#;
    let place = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true}"#;
    let host = Host::new(
        Place::from_json(place).unwrap(),
        vec![Pack::from_json(pack).unwrap()],
    )
    .unwrap();
    let found = check(source, &host);
    let shown = found.iter().map(|finding| {
        format!(
            "{} {} {} | {}",
            finding.start.line,
            finding.code,
            finding.message,
            finding.nearest.join(", ")
        )
    });
    shown.collect()
}

#[test]
fn a_field_that_no_event_of_the_rule_has_is_warned_of() {
    assert_eq!(
        found_of_events("on opened when event.pth == \"a\" { note event.path }\n"),
        ["1 event_field the event `opened` does not have the field `pth` | path"]
    );
    // A field of one of the events is enough, and an event that says no fields may
    // have any.
    assert_eq!(
        found_of_events(
            "on opened, closed {\n  note event.why\n  note event.size.more\n  note event.who\n}\n"
        ),
        ["4 event_field the events `opened` and `closed` do not have the field `who` | why"]
    );
    for silent in [
        "on opened, other { note event.who }\n",
        "on opened { note event[\"who\"] }\n",
        "on opened { note event.who ?? \"\" }\n",
        "on opened {\n  let event = {who: \"a\"}\n  note event.who\n}\n",
    ] {
        let found = found_of_events(silent);
        // `??` does not take a failure, so the third is warned of like the first.
        let wanted = usize::from(silent.contains("??"));
        assert_eq!(found.len(), wanted, "{silent}{found:?}");
    }
}

#[test]
fn a_name_that_hides_an_action_in_an_example_is_warned_of() {
    let of = |given: &str| {
        found_of_events(&format!(
            "keep machine = \"m\"\naction ask() {{\n  machine.ask as said\n  return said\n}}\nexample {given} gives none\n"
        ))
    };
    assert_eq!(
        of("{machine: {ask: none}}"),
        [
            "6 hides_action `machine` is a kept value of the file here, and takes what is meant for `machine.ask` | "
        ]
    );
    for right in [
        "{\"machine.ask\": none}",
        "{machine: \"n\", \"machine.ask\": none}",
        "{machine: {asked: 1}}",
        "{other: {ask: 1}}",
    ] {
        assert_eq!(of(right), Vec::<String>::new(), "{right}");
    }
    let of_parameter = found_of_events(
        "action tell(machine) { note \"a\" }\nexample {machine: {name: \"n\"}} gives [\"note\"]\n",
    );
    assert_eq!(
        of_parameter,
        [
            "2 hides_action `machine` is a parameter of the action here, and takes what is meant for `machine.name` | "
        ]
    );
}

/// A function where `x => VALUE` stands is told with the text that takes its place, for
/// a function of the language, of the file and of a used file alike.
#[test]
fn the_name_of_a_function_that_is_given_is_mended() {
    let fixed = |source: &str| one("rules", source).fix;
    assert_eq!(
        fixed("let a = sort([\"b\"], by=len)\n").as_deref(),
        Some("x => len(x)")
    );
    assert_eq!(
        fixed("let a = sort([\"b\"], by=path.ext)\n").as_deref(),
        Some("x => path.ext(x)")
    );
    assert_eq!(
        fixed("fn rank(x) = 1\nlet a = sort([\"b\"], by=rank)\n").as_deref(),
        Some("x => rank(x)")
    );
    // One of a used file has the same `fix`, and its own function has none: it is not
    // to be had from here.
    struct Lib;
    impl crate::Files for Lib {
        fn used(&mut self, _: &str, path: &str) -> Result<crate::Used, crate::UseError> {
            Ok(crate::Used {
                name: path.to_owned(),
                text: "fn rank(x) = 1\nfn _own(x) = 1\n".to_owned(),
            })
        }
    }
    let used = |by: &str| {
        let source = format!("use \"lib.cotl\" as lib\nlet a = sort([\"b\"], by={by})\n");
        let found = crate::load("rules.cotl", &source, &host("rules"), &mut Lib)
            .map(|_| ())
            .unwrap_err();
        assert_eq!(found.len(), 1, "{found:#?}");
        (found[0].fix.clone(), found[0].hint.is_some())
    };
    assert_eq!(
        used("lib.rank"),
        (Some("x => lib.rank(x)".to_owned()), true)
    );
    assert_eq!(used("lib._own"), (None, false));
    // A `split` takes a text there, and no function.
    assert_eq!(fixed("let a = split(\"a\", sep=len)\n"), None);
}

/// A parameter of an action with a duration or a time behind its `=` and no type: the
/// finding says how the head names it.
#[test]
fn a_parameter_that_names_no_type_is_told_of_its_value() {
    let source = "action a(limit = 5m) {\n  stop\n}\n";
    let finding = one("rules", source);
    assert_eq!(
        finding.message,
        "`limit` is a text, since the head names no type for it, and is given a duration on line 1"
    );
    assert_eq!(
        finding.fixed(source).as_deref(),
        Some("action a(limit: duration = 5m) {\n  stop\n}\n")
    );
}

/// One word is missing in the head, and each use of the action is wrong for it: that is
/// told once, there, and its fix writes the word.
#[test]
fn what_an_action_without_a_type_is_given_everywhere_is_its_type() {
    let head = "action git(args) {\n  command.run [\"git\"]\n}\n";
    let uses = |values: &[&str]| {
        let uses: String = values
            .iter()
            .map(|value| format!("  git {value}\n"))
            .collect();
        format!("{head}action a(x = \"y\") {{\n  let made = [x]\n{uses}}}\n")
    };
    let source = uses(&["[\"status\"]"]);
    let finding = one("rules", &source);
    assert_eq!((finding.start.line, finding.start.column), (1, 12));
    assert_eq!(
        finding.message,
        "`args` is a text, since the head names no type for it, and is given a list on line 6"
    );
    let typed = finding.fixed(&source).expect("a fix");
    assert_eq!(typed, source.replace("git(args)", "git(args: list)"));
    fine("rules", &typed);
    // What no reader of the text knows the kind of says nothing, here.
    let source = uses(&["[1]", "made", "[]"]);
    assert_eq!(
        one("rules", &source).message,
        "`args` is a text, since the head names no type for it, and is given a list 2 times, first on line 6"
    );
    // Where they differ, or one is a text, each is told by itself.
    let own = |line: u32, takes: &str, kind: &str| {
        format!(
            "{line}:7 bad_arguments `args` of `git` takes a text, and this is {takes} | a parameter of an action that names no type is a text: `args: {kind}` in the head of `git` takes {takes}"
        )
    };
    let hinted = |source: &str| -> Vec<String> {
        let told = |found: &Finding| {
            format!(
                "{} {} {} | {}",
                found.start,
                found.code.as_str(),
                found.message,
                found.hint.as_deref().unwrap_or_default()
            )
        };
        findings("rules", source).iter().map(told).collect()
    };
    assert_eq!(
        hinted(&uses(&["[1]", "{b: 1}"])),
        [own(6, "a list", "list"), own(7, "a record", "record")]
    );
    assert_eq!(hinted(&uses(&["\"b\"", "[1]"])), [own(7, "a list", "list")]);
    // The value after `=` is one of them.
    let source = uses(&["[1]"]).replace("args)", "args = \"b\")");
    assert_eq!(hinted(&source), [own(6, "a list", "list")]);
    let source = uses(&["[1]"]).replace("args)", "args = none)");
    let finding = one("rules", &source);
    fine("rules", &finding.fixed(&source).expect("a fix"));
}

/// An object that names no fields is any record where it is the type of a value, and
/// takes no argument where it is the parameters of an action.
#[test]
fn an_object_without_fields_is_any_record_and_no_arguments() {
    let pack = r#"{"pack": "p", "version": 1, "actions": [
        {"name": "put", "main": "what", "params": {"type": "object",
          "properties": {"what": {"type": "object"}, "all": {"type": "array", "items": {"type": "object"}}},
          "required": ["what"]}},
        {"name": "shut", "params": {"type": "object"}},
        {"name": "bare", "main": "what", "params": {"type": "object",
          "properties": {"what": {"type": "object", "additionalProperties": false}}}}
      ]}"#;
    let host = Host::new(
        Place::from_json(r#"{"place": "p", "level": 3, "packs": ["p"]}"#).unwrap(),
        vec![Pack::from_json(pack).unwrap()],
    )
    .unwrap();
    let codes = |steps: &str| {
        let found = check(&format!("action a() {{ {steps} }}\n"), &host);
        let codes: Vec<&str> = found.iter().map(|finding| finding.code.as_str()).collect();
        codes.join(" ")
    };
    assert_eq!(codes("put {any: 1, of: {them: 2}}"), "");
    assert_eq!(codes("put {} all=[{a: 1}, {b: 2}]"), "");
    assert_eq!(codes("shut"), "");
    assert_eq!(codes("shut any=1"), "bad_arguments");
    assert_eq!(codes("bare {}"), "");
    assert_eq!(codes("bare {any: 1}"), "bad_arguments");
}

/// The names that the form gives to what has none in the text are those of no list.
#[test]
fn what_the_text_gives_no_name_has_none() {
    let source = "keep k = 1\nlet a = 2\naction go() { notify \"x\" }\n\
                  on tool.use { notify \"y\" }\nexample a gives 2\n";
    let host = host("rules");
    let loaded = crate::load("a.cotl", source, &host, &mut crate::Nothing)
        .unwrap_or_else(|findings| panic!("{findings:#?}"));
    assert_eq!(loaded.lets().collect::<Vec<_>>(), ["a"]);
    assert_eq!(loaded.own_actions().collect::<Vec<_>>(), ["go"]);
    let made: Vec<&str> = loaded.main().actions.iter().map(|of| &*of.name).collect();
    assert!(made.len() > 1 && made[0] == "go", "{made:?}");
    let given = crate::Record::default();
    for name in made {
        let tried = loaded.try_named(name, &given, &host, &crate::Ahead(0));
        assert_eq!(tried.is_some(), name == "go", "{name}");
    }
}

/// The error of a block, by the names that other languages give it.
#[test]
fn an_error_that_is_called_otherwise_is_failed() {
    let steps = |value: &str| {
        "action a() {\n  notify \"x\" else {\n    notify text(IT)\n  }\n}\n".replace("IT", value)
    };
    for name in ["error", "err", "e", "ex", "exception"] {
        for field in ["code", "message", "result", "final"] {
            let source = steps(&format!("{name}.{field}"));
            let all = findings("rules", &source);
            assert_eq!(all.len(), 1, "{source}\n{all:?}");
            assert_eq!(all[0].code, crate::Code::NoFact);
            let fixed = all[0].fixed(&source).expect("a fix");
            assert_eq!(fixed, steps(&format!("failed.{field}")));
            fine("rules", &fixed);
        }
        // What the name alone is to be, or another field of it, is not known.
        for more in ["", ".kind", ".message_of"] {
            let all = findings("rules", &steps(&format!("{name}{more}")));
            assert_eq!(all.len(), 1, "{name}{more}: {all:?}");
            assert!(all[0].fix.is_none(), "{all:?}");
            let hint = all[0].hint.as_deref().unwrap_or_default();
            assert!(hint.starts_with("`failed.message` "), "{hint}");
        }
    }
    // Outside of such a block, and where the name is there, it is a name as any other.
    let outside = findings("rules", "let a = error.message\n");
    let outside = &outside[0].message;
    assert!(
        outside.starts_with("nothing is named `error.message`: no name"),
        "{outside}"
    );
    fine(
        "rules",
        "action a(e: record) {\n  notify \"x\" else {\n    notify text(e.message)\n  }\n}\n",
    );
}

/// What stands in the first code ticks of a hint.
fn first_written(hint: &str) -> &str {
    hint.split('`').nth(1).unwrap_or_default()
}

#[test]
fn a_function_of_another_language_that_is_one_here_is_renamed() {
    let source = |value: &str| format!("fn f(t, x, xs) = {value}\n");
    for (theirs, ours) in [
        ("length(xs)", "len(xs)"),
        ("size(xs)", "len(xs)"),
        ("strip(t)", "trim(t)"),
        ("str(x)", "text(x)"),
        ("string(x)", "text(x)"),
        ("String(x)", "text(x)"),
        ("to_string(x)", "text(x)"),
        ("toString(x, 16)", "text(x, 16)"),
        ("parseInt(t)", "int(t)"),
        ("parse_int(t, 16)", "int(t, 16)"),
        ("float(t)", "num(t)"),
        ("parseFloat(t)", "num(t)"),
        ("parse_float(t)", "num(t)"),
        ("toLowerCase(t)", "lower(t)"),
        ("to_lower(t)", "lower(t)"),
        ("toUpperCase(t)", "upper(t)"),
        ("to_upper(t)", "upper(t)"),
        ("json.stringify(x)", "json.text(x)"),
        ("JSON.stringify(x, indent=2)", "json.text(x, indent=2)"),
        ("json.dumps(x, indent=2)", "json.text(x, indent=2)"),
        ("json.loads(t)", "json.parse(t)"),
        ("JSON.parse(t)", "json.parse(t)"),
    ] {
        let theirs = source(theirs);
        let finding = one("rules", &theirs);
        assert_eq!(finding.code, crate::Code::NoFunction);
        assert!(finding.message.contains("` is written `"), "{finding:?}");
        assert_eq!(finding.fixed(&theirs).as_deref(), Some(&*source(ours)));
        fine("rules", &source(ours));
    }
    // More, less or another than the function takes: its parameters are said, and the
    // change is no mechanical one.
    for (theirs, hint) in [
        (
            "strip(t, \"/\")",
            "`trim(t)` takes away the space at both ends, and `strip_prefix(t, prefix)` and `strip_suffix(t, suffix)` a text there",
        ),
        (
            "JSON.stringify(x, none, 2)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        // The second is no `indent` there: with the name alone the text would be another.
        (
            "JSON.stringify(x, 2)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        (
            "JSON.stringify(x, none)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        (
            "json.dumps(x, 2)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        (
            "json.dumps(x, sort_keys=true)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        (
            "json.dumps(x, 2, indent=2)",
            "`json.text(x, indent?)`, with `indent=2` for one that a person reads",
        ),
        ("length()", "`len(x)`"),
        ("t.length(1)", "`len(x)`"),
    ] {
        let finding = one("rules", &source(theirs));
        assert!(finding.fix.is_none(), "{finding:?}");
        assert_eq!(finding.hint.as_deref(), Some(hint), "{theirs}");
    }
}

/// The mathematics of other languages. What gives the same is put in its place, and what
/// would have to compute its value twice is only shown.
#[test]
fn the_mathematics_of_another_language_is_told() {
    let source = |value: &str| format!("fn f(t, x, xs, a, b) = {value}\n");
    for (theirs, ours) in [
        ("math.floor(x)", "floor(x)"),
        ("Math.floor(x / 2)", "floor(x / 2)"),
        ("math.ceil(x)", "ceil(x)"),
        ("Math.ceil(x)", "ceil(x)"),
        ("math.fabs(x)", "abs(x)"),
        ("Math.abs(x)", "abs(x)"),
        ("math.pow(a, b)", "pow(a, b)"),
        ("Math.pow(a, 2)", "pow(a, 2)"),
        ("Math.sqrt(x)", "math.sqrt(x)"),
        ("Math.exp(x)", "math.exp(x)"),
        ("Math.log(x)", "math.log(x)"),
        ("Math.sin(x)", "math.sin(x)"),
        ("Math.cos(x)", "math.cos(x)"),
        ("Math.atan2(a, b)", "math.atan2(a, b)"),
        ("Math.max(a, b)", "max([a, b])"),
        ("Math.min(a, b, x + 1)", "min([a, b, x + 1])"),
        ("math.max(a)", "max([a])"),
        ("math.atan(x)", "math.atan2(x, 1)"),
        ("Math.atan(a - b)", "math.atan2(a - b, 1)"),
        ("Math.PI", "math.pi"),
        ("x / math.tau", "x / (2 * math.pi)"),
        ("math.e", "math.exp(1)"),
        ("Math.E", "math.exp(1)"),
        ("math.pi()", "math.pi"),
        ("math.pi( )", "math.pi"),
    ] {
        let theirs = source(theirs);
        let finding = one("rules", &theirs);
        assert_eq!(finding.fixed(&theirs).as_deref(), Some(&*source(ours)));
        fine("rules", &source(ours));
    }
    for (theirs, hint) in [
        ("math.tan(x)", "`math.sin(x) / math.cos(x)`"),
        ("Math.tan(a + b)", "`math.sin(a + b) / math.cos(a + b)`"),
        (
            "math.asin(x)",
            "`math.atan2(x, math.sqrt((1 - x) * (1 + x)))`",
        ),
        (
            "Math.acos(x)",
            "`math.atan2(math.sqrt((1 - x) * (1 + x)), x)`",
        ),
        (
            "math.asin(a + b)",
            "`math.atan2(a + b, math.sqrt((1 - (a + b)) * (1 + (a + b))))`",
        ),
        ("math.radians(a + b)", "`(a + b) * math.pi / 180`"),
        ("math.degrees(a)", "`a * 180 / math.pi`"),
        ("math.radians()", "`x * math.pi / 180`"),
        ("math.atan(a, b)", "`math.atan2(x, 1)`"),
        ("math.atan(x=a)", "`math.atan2(x, 1)`"),
        ("Math.max()", "`max([a, b])`"),
        (
            "Math.round(x)",
            "`round(x, digits?)` takes a half away from 0: -2.5 is -3, where another language may have it -2",
        ),
    ] {
        let finding = one("rules", &source(theirs));
        assert!(finding.fix.is_none(), "{finding:?}");
        assert_eq!(finding.hint.as_deref(), Some(hint), "{theirs}");
    }
    let finding = one("rules", &source("math.pi(x)"));
    assert!(finding.fix.is_none(), "{finding:?}");
    assert_eq!(
        finding.message,
        "`math.pi` is a value, and stands without brackets"
    );
}

/// `math.pi` is the language's where nothing else has the name.
#[test]
fn the_name_of_pi_gives_way_to_every_other() {
    fine("rules", "let turn = 2 * math.pi\nfn f(x) = x * math.pi\n");
    // A name of the lines, of the file, and a field of its value.
    for source in [
        "fn f(math) = math.pi\n",
        "let math = {pi: 3}\nlet a = math.pi\n",
        "keep math = {pi: 3}\nfn f(x) = [math.pi for math in x]\n",
    ] {
        fine("rules", source);
    }
    let found = one("rules", "let a = math.py\n");
    assert_eq!(found.nearest, ["math.pi"], "{found:?}");
    // A number has no field.
    let found = one("rules", "let a = math.pi.x\n");
    assert_eq!(found.code, crate::Code::BadKind, "{found:?}");
}

#[test]
fn a_function_of_another_language_that_is_a_form_here_is_written_out() {
    const PLACE: &str = "`find(x, what, from?)` gives the first place, and fails where there is none: `find(x, what) ?? none` is `none` there";
    let source = |value: &str| format!("fn f(t, x, xs, a, b) = {value}\n");
    for (theirs, ours) in [
        ("starts_with(t, \"a\")", "t starts \"a\""),
        ("startswith(t, x)", "t starts x"),
        ("t.startsWith(\"a\")", "t starts \"a\""),
        ("has_prefix(t, a ?? b)", "t starts (a ?? b)"),
        ("hasPrefix(t, (a ?? b))", "t starts (a ?? b)"),
        ("ends_with(t, \"a\")", "t ends \"a\""),
        ("t.endswith(x)", "t ends x"),
        ("t.x.endsWith(x)", "t.x ends x"),
        (
            "has_suffix(if a then t else b, x)",
            "(if a then t else b) ends x",
        ),
        ("hasSuffix(t, x)", "t ends x"),
        ("contains(xs, x)", "x in xs"),
        ("contains(xs, 1 + 2)", "(1 + 2) in xs"),
        ("contains(xs, (1) + (2))", "((1) + (2)) in xs"),
        ("xs.includes(-a)", "(-a) in xs"),
        ("has(xs, a == b)", "(a == b) in xs"),
        ("xs.map(x => x + 1)", "[x + 1 for x in xs]"),
        ("map(y => y.n, xs)", "[y.n for y in xs]"),
        ("map(xs, y => y.n)", "[y.n for y in xs]"),
        ("filter(xs, y => y > 1)", "[y for y in xs where y > 1]"),
        ("push(xs, x)", "xs + [x]"),
        ("xs.append([x, 2])", "xs + [[x, 2]]"),
        ("delete(x, t)", "without(x, t)"),
        ("remove(x, \"a\")", "without(x, \"a\")"),
        ("omit(x, [t, \"a\"])", "without(x, [t, \"a\"])"),
        ("x.delete(t)", "without(x, t)"),
        ("x.b.remove(a ?? b)", "without(x.b, (a ?? b))"),
        ("x.pop(t)", "without(x, t)"),
        ("t.strip()", "trim(t)"),
        ("x.toString(16)", "text(x, 16)"),
        ("t.toLowerCase()", "lower(t)"),
        ("xs.length()", "len(xs)"),
    ] {
        let finding = one("rules", &source(theirs));
        assert_eq!(finding.code, crate::Code::NoFunction);
        assert!(finding.fix.is_none(), "{finding:?}");
        let hint = finding.hint.as_deref().unwrap_or_default();
        assert_eq!(first_written(hint), ours, "{theirs}");
        fine("rules", &source(ours));
    }
    let long = "\"a text of more than forty characters, so it is long\"";
    for (theirs, hint) in [
        // What is given does not say what is meant, or is long.
        ("contains(t)", "`VALUE in LIST`"),
        ("starts_with(t, x, 1)", "`TEXT starts PART`"),
        ("map(a, b)", "`[VALUE for x in LIST]`"),
        ("xs.map(a)", "`[VALUE for x in xs]`"),
        ("filter(xs)", "`[x for x in LIST where CONDITION]`"),
        (&*format!("starts_with(t, {long})"), "`t starts …`"),
        (
            "push(xs)",
            "`LIST + [VALUE]` is the list with one more; among the steps, `set LIST += [VALUE]` puts it into a name",
        ),
        (
            "xs.pop()",
            "`without(xs, …)` is a record without a field, and `[x for x in xs where x != …]` a list without an element",
        ),
        (
            "omit(x)",
            "`without(RECORD, NAME)` is a record without a field, and `[x for x in LIST where x != VALUE]` a list without an element",
        ),
        // After a value that is no name.
        ("xs[0].startsWith(a)", "`xs[0] starts …`"),
        ("xs[0].includes(a)", "`… in xs[0]`"),
        ("xs[0].strip()", "`trim(xs[0])`"),
        ("xs[0].toString(16)", "`text(xs[0], …)`"),
        ("xs[0].map(a)", "`[VALUE for x in xs[0]]`"),
        ("xs[0].first_of(a)", "`first_of(xs[0], …)`"),
        // What gives a -1 there fails here, so it is never written out as the same.
        ("t.indexOf(\",\")", PLACE),
        ("t.index(\",\")", PLACE),
        ("index_of(xs, a)", PLACE),
    ] {
        let finding = one("rules", &source(theirs));
        assert_eq!(finding.code, crate::Code::NoFunction);
        assert_eq!(finding.hint.as_deref(), Some(hint), "{theirs}");
        assert!(finding.fix.is_none(), "{finding:?}");
    }
}

/// A step that would change a list, and names that are the file's own.
#[test]
fn a_step_that_adds_to_a_list_and_names_of_the_file() {
    for step in ["xs.push 1", "xs.append(1)"] {
        let source = format!("action a() {{\n  let xs = []\n  {step}\n}}\n");
        let finding = one("rules", &source);
        assert_eq!(finding.code, crate::Code::NoAction);
        assert_eq!(
            finding.hint.as_deref(),
            Some("`set xs += [VALUE]` puts one more element into the list of a name")
        );
    }
    let finding = one(
        "rules",
        "action a() {\n  let r = {}\n  r.b.delete \"c\"\n}\n",
    );
    assert_eq!(finding.code, crate::Code::NoAction);
    assert_eq!(
        finding.hint.as_deref(),
        Some(
            "`set r.b = without(r.b, NAME)` takes a field out of the record of a name, and `set r.b = [x for x in r.b where x != VALUE]` an element out of a list"
        )
    );
    fine(
        "rules",
        "fn contains(a, b) = b in a\nfn length(x) = 1\nfn f(xs) = contains(xs, length(xs))\n",
    );
    // A name that is not there is no value before a dot.
    let finding = one("rules", "let a = nowhere.contains(1)\n");
    assert_eq!(finding.hint, None);
}

/// An action that has nothing to do where a `stop` stands at its head, and then does
/// something.
const TIDY: &str = "action _tidy(day) {\n  if day == \"x\" { stop }\n  notify \"a\"\n}\n";

#[test]
fn a_stop_that_ends_what_used_its_action_is_told() {
    let source = format!("{TIDY}action a() {{\n  _tidy \"x\"\n  notify \"b\"\n}}\n");
    let found = one("run", &source);
    assert_eq!(
        (found.code.as_str(), found.start.line, found.start.column),
        ("stops_caller", 2, 19)
    );
    assert_eq!(
        found.message,
        "`stop` ends the whole run, and `a` has more to do after it uses `_tidy` on line 6"
    );
    assert_eq!(
        found.hint.as_deref(),
        Some("`return none` ends `_tidy` alone")
    );
    // What a user has left to do: a step in its block or in one outside, a later element,
    // a later turn.
    for steps in [
        "if true { _tidy \"x\" }; notify \"b\"",
        "notify \"b\" else { _tidy \"x\" }; notify \"c\"",
        "_tidy \"x\" else { stop }; return 1",
        "_tidy d each d in [\"x\"]",
        "for d in [\"x\"] { _tidy d }",
        "for d in [\"x\"] { if d == \"y\" { _tidy d } }; stop",
        "while true { notify \"b\"; _tidy \"x\" }",
    ] {
        let source = format!("{TIDY}action a() {{ {steps} }}\n");
        assert_eq!(codes("run", &source), ["2:19 stops_caller"], "{steps}");
    }
    // Nothing is lost.
    for steps in [
        "_tidy \"x\"",
        "notify \"b\"; _tidy \"x\"",
        "_tidy \"x\"; stop",
        "if true { _tidy \"x\" } else { notify \"b\" }",
        "for d in [\"x\"] { notify d }; _tidy \"x\"",
    ] {
        fine("run", &format!("{TIDY}action a() {{ {steps} }}\n"));
    }
    let of_rule = "on state { _tidy \"x\"; notify \"b\" }\n";
    let found = one("rules", &format!("{of_rule}{TIDY}"));
    assert_eq!(
        found.message,
        "`stop` ends the whole run, and the rule has more to do after it uses `_tidy` on line 1"
    );
}

#[test]
fn a_stop_that_is_meant_for_the_run_is_not_told() {
    let used = "action a() { _b; notify \"c\" }\n";
    let told = |steps: &str| codes("run", &format!("action _b() {{\n{steps}\n}}\n{used}"));
    for (steps, stops) in [
        ("if true { stop }; notify \"d\"", 1),
        ("let x = 1; if x == 1 { notify \"d\"; stop }; return x", 1),
        (
            "if true { if false { stop } } else { stop }; notify \"d\"",
            2,
        ),
        ("if true { stop }; if false { stop }; notify \"d\"", 2),
        // Behind the first use of an action, also of one in an `if`.
        ("notify \"d\"; if true { stop }; notify \"e\"", 0),
        (
            "if true { notify \"d\" }; if false { stop }; notify \"e\"",
            0,
        ),
        // An action that only looks and stops.
        ("if true { stop }", 0),
        ("let x = 1; if x == 1 { stop } else { stop }", 0),
        // For the run on its face: of no `if`, of a call that failed, of a loop.
        ("notify \"d\" else { stop }; notify \"e\"", 0),
        ("if true { notify \"d\" else { stop } }; notify \"e\"", 0),
        ("for x in [1] { if x == 1 { stop } }; notify \"e\"", 0),
    ] {
        let told = told(steps);
        assert_eq!(told.len(), stops, "{steps}: {told:?}");
        assert!(
            told.iter().all(|one| one.ends_with(" stops_caller")),
            "{steps}: {told:?}"
        );
    }
}

/// A fact of which every argument may be left out is read by its name alone as well, and
/// is then all that it is with brackets behind it.
#[test]
fn a_fact_that_needs_no_argument_is_read_by_its_name_alone() {
    for value in [
        "branch",
        "branch()",
        "branch(\"/a\")",
        "branch(short=true)",
        "upper(branch)",
        "f\"{branch} {branch()}\"",
    ] {
        fine("run", &format!("action a() {{\n  notify {value}\n}}\n"));
    }
    fine(
        "run",
        "action a() {\n  for line in typed.lines { notify line ?? \"\" }\n  for line in typed.lines() { notify line ?? \"\" }\n  for line in typed.lines(raw=true) { notify line ?? \"\" }\n}\n",
    );
    // It is of the run, a stream, and of one type, whichever way it is written.
    for written in ["branch", "branch()"] {
        let beside = |written: &str| {
            let of_run = "action a() {\n  b n each n in [1] parallel 2\n}\naction b(n) {\n  notify WRITTEN\n}\n";
            one("run", &of_run.replace("WRITTEN", written))
        };
        assert_eq!(
            beside(written).message,
            beside("branch(short=true)").message
        );
        assert!(beside(written).message.contains("`branch`"), "{written}");
        assert_eq!(
            one(
                "run",
                &format!("action a() {{\n  let n = {written} + 1\n}}\n")
            )
            .code
            .as_str(),
            "bad_kind",
            "{written}"
        );
    }
    for written in ["typed.lines", "typed.lines()"] {
        for (place, text) in [
            ("run", format!("action a() {{\n  let all = {written}\n}}\n")),
            (
                "run",
                format!("fn f() {{\n  for line in {written} {{ return line }}\n}}\n"),
            ),
            (
                "rules",
                format!("action a() {{\n  for line in {written} {{ }}\n}}\n"),
            ),
        ] {
            let bracket = text.replace(written, "typed.lines(raw=true)");
            let codes = |text: &str| -> Vec<String> {
                let all = findings(place, text);
                all.iter().map(|one| one.code.as_str().to_owned()).collect()
            };
            assert_eq!(codes(&text), codes(&bracket), "{text}");
            assert!(!codes(&text).is_empty(), "{text}");
        }
    }
    // One that needs an argument is asked with it, as it was.
    assert_eq!(
        one("run", "let a = env\n").message,
        "the fact `env` is asked with its arguments: `env(name)`"
    );
}
