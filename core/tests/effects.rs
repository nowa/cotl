//! The list of effects holds every fact that a file may read, wherever it stands.
//!
//! What `cotl effects` leaves out, a person agrees to without having seen it. So a fact
//! is put here at each place at which the grammar takes a value, one at a time, and must
//! be in the list each time.

use cotl_core::{Files, Host, Pack, Place, UseError, Used, load};

/// A file that is used as `lib.cotl`.
struct Lib(String);

impl Files for Lib {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: self.0.clone(),
        })
    }
}

/// A place of level 3 that keeps, with the fact `probe`, the stream `flow`, the action
/// `act` and the event `tick`.
fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["p"], "keeps": true, "parallel": 4}"#;
    let pack = r#"{"pack": "p",
        "facts": [{"name": "probe", "effect": ["reads"]},
            {"name": "flow", "stream": true, "effect": ["reads"],
             "params": {"type": "object", "properties": {"of": {}}, "required": ["of"]}}],
        "actions": [{"name": "act", "main": "value", "effect": ["writes"],
            "params": {"type": "object", "properties": {"value": {}, "more": {}}}}],
        "events": [{"name": "tick"}]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// How often the list of effects of this file, with `lib.cotl` beside it, has a name.
fn listed(source: &str, lib: &str, name: &str) -> usize {
    let host = host();
    let loaded = load("a.cotl", source, &host, &mut Lib(lib.to_owned()))
        .unwrap_or_else(|findings| panic!("{source}\n{lib}\n{findings:#?}"));
    let effects = loaded.effects(&host).expect("a list");
    let pieces = loaded.pieces(&host);
    let of = |effect: &&cotl_core::Effect| effect.name == name;
    let count = effects.iter().filter(of).count();
    // The other list, from which a host puts together what an action does, has it too.
    // What a rule does is not in it.
    if !source.contains("\non ") && !source.starts_with("on ") {
        let there = pieces.iter().flat_map(|piece| &piece.uses);
        assert_eq!(there.filter(of).count(), count, "{source}\n{lib}");
    }
    count
}

/// Each place at which a value takes another, with `@` for the other.
const VALUES: &[&str] = &[
    "@",
    "if @ then 1 else 2",
    "if b then @ else 2",
    "if b then 1 else @",
    "@ or b",
    "b or @",
    "@ and b",
    "b and @",
    "not @",
    "@ == s",
    "s == @",
    "s != @",
    "@ < s",
    "s >= @",
    "@ in xs",
    "s in @",
    "s not in @",
    "@ starts s",
    "s starts @",
    "s ends @",
    "@ matches re\"x\"",
    "s not in [@]",
    "@ ?? 1",
    "r.a ?? @",
    "@ + n",
    "n + @",
    "n - @",
    "n * @",
    "n / @",
    "@ % n",
    "-@",
    "@.name",
    "@[0]",
    "r[@]",
    "text(@)",
    "pad(s, @)",
    "round(1.5, digits=@)",
    "sort(xs, by=x => @)",
    "[1, @]",
    "[@ for x in xs]",
    "[x for x in @]",
    "[x for x in xs where @]",
    "[x for x in xs take @]",
    "{a: @}",
    "{(@): 1}",
    "{(@): 1 for x in xs}",
    "{(x): @ for x in xs}",
    "{(x): 1 for x in @}",
    "{(x): 1 for x in xs where @}",
    "{(x): 1 for x in xs take @}",
    "any x in @ where x",
    "any x in xs where @",
    "all x in xs where @",
    "count x in xs where @",
    "first x in xs where @",
    "(let y = @\n y)",
    "(let y = 1\n [y, @])",
    "f\"a {@}\"",
    "re.replace(@, re\"x\", \"y\")",
    "re.replace(s, re\"x\", @)",
    "re.replace(s, re\"x\", m => @)",
    "re.replace(s, re\"x\", \"y\", exactly=@)",
    "re.replace(s, re\"x\", m => \"y\", exactly=@)",
    "replace(s, \"x\", \"y\", exactly=@)",
    "one(@)",
    "one(1, y=@)",
];

/// Each place at which a step takes a value.
const STEPS: &[&str] = &[
    "act @",
    "act 1 more=@",
    "act 1 retry @",
    "act 1 retry 1 wait @",
    "act x each x in @",
    "act x each x in xs where @",
    "act x each x in xs take @",
    "act x each x in xs concurrent @",
    "act x each x in xs parallel @",
    "act @ each x in xs",
    "act 1 else {\n act @\n }",
    "let y = @",
    "let y = []\n set y = @",
    "let y = {}\n set y[@] = 1",
    "let y = {}\n set y.a = @",
    "let y = 1\n set y += @",
    "set kept = @",
    "set kept[@] = 1",
    "if @ {\n }",
    "if b {\n } else if @ {\n }",
    "if b {\n act @\n }",
    "if b {\n } else {\n act @\n }",
    "for x in @ {\n }",
    "for x in xs where @ {\n }",
    "for x in xs take @ {\n }",
    "for x in xs {\n act @\n }",
    "for x in flow(@) {\n }",
    "for x in flow(1) where @ {\n }",
    "for x in flow(1) take @ {\n }",
    "for x in flow(1) {\n act @\n }",
    "while @ {\n }",
    "while b {\n act @\n }",
    "wait @",
    "wait until @ up to 1s",
    "wait until b up to @",
    "wait until b up to 1s else {\n act @\n }",
    "defer {\n act @\n }",
    "return @",
    "fail @",
    "_own @",
    "_own x=@",
    "_own r else {\n act @\n }",
];

/// The parts of a file around steps, with `%` for the steps.
const HEAD: &str =
    "keep kept = {}\nfn one(x, y = 0) = [x, y]\naction _own(x: record) {\n  act x\n}\n";
const MAIN: &str = "action main(b: bool, n: int, s: text, xs: list, r: record) {\n%\n}\n";

fn of_steps(steps: &str) -> String {
    format!("{HEAD}{}", MAIN.replace('%', steps))
}

#[test]
fn a_fact_is_listed_wherever_a_value_stands() {
    for value in VALUES {
        let source = of_steps(&format!("let v = {}", value.replace('@', "probe")));
        assert_eq!(listed(&source, "", "probe"), 1, "{source}");
    }
    for steps in STEPS {
        let source = of_steps(&steps.replace('@', "probe"));
        assert_eq!(listed(&source, "", "probe"), 1, "{source}");
    }
    let streams = STEPS.iter().filter(|steps| steps.contains("flow("));
    for steps in streams {
        let source = of_steps(&steps.replace('@', "r.a"));
        assert_eq!(listed(&source, "", "flow"), 1, "{source}");
    }
}

/// What the lists of `only` find in a file that takes the action `main` of this one.
fn outside(lib: &str, only: &str) -> Vec<String> {
    let source = format!(
        "use \"lib.cotl\" as lib only [{only}]\naction main() {{\n  lib.main true n=1 s=\"s\" xs=[] r={{}}\n}}\n"
    );
    match load("a.cotl", &source, &host(), &mut Lib(lib.to_owned())) {
        Ok(_) => Vec::new(),
        Err(findings) => findings.iter().map(|found| found.message.clone()).collect(),
    }
}

#[test]
fn only_holds_a_name_wherever_a_value_stands() {
    let values = VALUES.iter();
    let values = values.map(|value| format!("let v = {}\n act 1", value.replace('@', "probe")));
    let steps = STEPS.iter();
    let steps = steps.map(|steps| format!("{}\n act 1", steps.replace('@', "probe")));
    let steps: Vec<String> = steps
        .filter(|steps| !steps.starts_with("return") && !steps.starts_with("fail"))
        .collect();
    for steps in values.chain(steps) {
        let lib = of_steps(&steps);
        assert_eq!(outside(&lib, r#""probe", "act", "flow""#), [""; 0], "{lib}");
        let line = lib.lines().position(|line| line.contains("probe"));
        let line = line.expect("the fact stands in the file") + 1;
        let stands = format!("`lib.main` reaches the fact `probe`, at lib.cotl:{line}, ");
        for only in [r#""act", "flow""#, r#""act", "f*""#] {
            let found = outside(&lib, only);
            assert_eq!(found.len(), 1, "{lib}\n{found:#?}");
            assert!(found[0].starts_with(&stands), "{lib}\n{found:#?}");
        }
        assert_eq!(outside(&lib, r#""probe", "flow""#).len(), 1, "{lib}");
        if lib.contains("flow(") {
            assert_eq!(outside(&lib, r#""probe", "act""#).len(), 1, "{lib}");
        }
    }
}

#[test]
fn a_fact_after_the_sign_of_a_parameter_is_listed() {
    // A use that leaves the argument out works the value out, and a host or a command
    // line begins `main` without it.
    for source in [
        "fn load(s = probe) = s\naction main() {\n  act load()\n}\n",
        "fn load(s = probe) {\n  return s\n}\naction main() {\n  act load()\n}\n",
        "fn load(n: int, s = [1, probe]) = [n, s]\naction main() {\n  act load(1)\n}\n",
        "fn deep(s = probe) = s\nfn load(s = deep()) = s\naction main() {\n  act load()\n}\n",
        "let top = probe\nfn load(s = top) = s\naction main() {\n  act load()\n}\n",
        "action main(s = probe) {\n  act s\n}\n",
        "action _in(s = probe) {\n  act s\n}\naction main() {\n  _in\n}\n",
        "action _in(s = probe) {\n  act s\n}\naction main() {\n  defer {\n    _in\n  }\n}\n",
        "fn load(s = probe) = s\non tick when load() {\n  act 1\n}\n",
        "action _in(s = probe) {\n  act s\n}\non tick {\n  _in\n}\n",
    ] {
        assert_eq!(listed(source, "", "probe"), 1, "{source}");
    }
}

#[test]
fn what_a_rule_reads_is_listed() {
    for source in [
        "on tick when probe {\n  act 1\n}\n",
        "on tick held 1s when probe {\n  act 1\n}\n",
        "on tick every 1s when probe {\n  act 1\n}\n",
        "on tick {\n  act probe\n}\n",
        "let top = probe\non tick when top {\n  act 1\n}\n",
    ] {
        assert_eq!(listed(source, "", "probe"), 1, "{source}");
    }
}

#[test]
fn what_a_used_file_reads_is_listed() {
    let main = |steps: &str| format!("use \"lib.cotl\" as lib\naction main() {{\n  {steps}\n}}\n");
    for (steps, lib) in [
        ("act lib.top", "let top = probe\n"),
        ("act lib.load()", "fn load() = probe\n"),
        ("act lib.load()", "fn load(s = probe) = s\n"),
        ("lib.go", "action go() {\n  act probe\n}\n"),
        ("lib.go", "action go(s = probe) {\n  act s\n}\n"),
        (
            "lib.go",
            "let _top = probe\nfn _f(s = _top) = s\naction go(s = _f()) {\n  act s\n}\n",
        ),
    ] {
        assert_eq!(listed(&main(steps), lib, "probe"), 1, "{steps}\n{lib}");
        // What nobody takes is not listed.
        assert_eq!(listed(&main("act 1"), lib, "probe"), 0, "{lib}");
    }
}

/// A list says the most times of a use, and never too small a number: where the count
/// passes what a whole number holds, it says none.
#[test]
fn a_count_that_no_number_holds_is_not_said() {
    let times = |loops: usize| {
        let source = format!(
            "action main() {{\n{}  act 1\n{}}}\n",
            "for x in range(60000) {\n".repeat(loops),
            "}\n".repeat(loops)
        );
        let host = host();
        let loaded = load("a.cotl", &source, &host, &mut Lib(String::new())).expect("it loads");
        loaded.effects(&host).expect("a list")[0].times
    };
    assert_eq!(times(0), Some(1));
    assert_eq!(times(3), Some(60_000_u64.pow(3)));
    // 60,000 to the fourth is more than an `i64` holds and less than a `u64`, and to the
    // fifth it is more than either.
    assert_eq!([times(4), times(5)], [None, None]);
}
