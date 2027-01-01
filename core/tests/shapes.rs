//! What the list of effects says of an argument that is computed in part: each part that
//! is written stands there, and what it says holds in every run.

use std::fmt::Write as _;
use std::time::Instant;

use cotl_core::{
    Ahead, Effect, Facts, Failure, FailureCode, Fallible, Files, Host, Needs, Pack, Place, Record,
    Reply, Shape, UseError, Used, Value, load,
};
use cotl_made::{Choices, Numbers};

struct Lib(&'static str);

impl Files for Lib {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Ok(Used {
            name: path.to_owned(),
            text: self.0.to_owned(),
        })
    }
}

struct NoFacts;

impl Facts for NoFacts {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(FailureCode::NotThere, "no such fact"))
    }
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["p"], "keeps": true}"#;
    let pack = r#"{"pack": "p",
        "facts": [{"name": "look", "effect": ["reads"],
             "params": {"type": "object", "properties": {"at": {}}, "required": ["at"]}}],
        "actions": [{"name": "act", "main": "value", "effect": ["writes"],
            "params": {"type": "object", "properties": {"value": {}, "more": {}}}}]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// The uses in the list of a file, as the tool prints them.
fn uses(source: &str, lib: &'static str) -> Vec<String> {
    let host = host();
    let loaded = load("a.cotl", source, &host, &mut Lib(lib))
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let effects = loaded.effects(&host).expect("a list");
    effects.iter().map(|effect| host.use_of(effect)).collect()
}

/// What the list says of `act` with a value, after some steps.
fn said(steps: &str, value: &str) -> String {
    let source = format!(
        "let top = [\"env\", \"-i\"]\naction main(x: text, xs: list, n: int = 1) {{\n{steps}\nact {value}\n}}\n"
    );
    let uses = uses(&source, "");
    uses.last().expect("a use").clone()
}

#[test]
fn each_part_that_is_written_is_said() {
    for (value, wanted) in [
        // A list, and what is joined to it.
        ("xs + []", "…"),
        (r#"["git", "tag", x]"#, r#"["git", "tag", …]"#),
        (r"[x, x]", "[…, …]"),
        (r#"["git"] + xs"#, r#"["git"] + …"#),
        (r#"xs + ["--"]"#, r#"… + ["--"]"#),
        (
            r#"["a"] + xs + ["b"] + ["c", x]"#,
            r#"["a"] + … + ["b", "c", …]"#,
        ),
        (r#"["a"] + ["b"]"#, r#"["a", "b"]"#),
        ("xs + xs", "…"),
        // A text, in both of the ways to join one.
        (r#"f"{x}/cotl""#, r#"f"{…}/cotl""#),
        (r#"x + "/cotl""#, r#"f"{…}/cotl""#),
        (r#""a" + x + "b""#, r#"f"a{…}b""#),
        (r#"f"{x}{x}""#, "…"),
        (r#"f"{x}{x}-""#, r#"f"{…}-""#),
        (r#"f"{{{x}}} \"q\"\n""#, r#"f"{{{…}}} \"q\"\n""#),
        // A record says each of its fields, where it says all of their names.
        (r#"{a: 1, "b-c": x}"#, r#"{a: 1, "b-c": …}"#),
        (r"{a: 1, (x): 2}", "…"),
        // Of anything else nothing is said.
        ("n + 1", "…"),
        (r#"if n > 1 then "a" else "b""#, "…"),
        (r#"join(["a", x], "")"#, "…"),
        ("xs[0]", "…"),
        // Inside one another.
        (
            r#"["sh", "-c", f"cd {x} && make", {a: [x]}]"#,
            r#"["sh", "-c", f"cd {…} && make", {a: […]}]"#,
        ),
    ] {
        assert_eq!(said("", value), format!("act {wanted}"), "{value}");
    }
}

/// A text block puts white space into a value of several lines. What is said of the value has
/// it, or is nothing where a part of it is computed: its lines end where no one knows.
#[test]
fn a_value_of_a_text_block_is_said_with_its_white_space() {
    for (steps, value, wanted) in [
        (
            "let c = \"a\\nb\"",
            "f\"\"\"\n  <p>\n    {c}\n  \"\"\"",
            r#""<p>\n  a\n  b""#,
        ),
        (
            "let c = \"a\\n\\n\"",
            "f\"\"\"\n    {c}{x}\n  \"\"\"",
            r#"f"  a\n\n{…}""#,
        ),
        (
            "let c = f\"a\\n{x}\"",
            "f\"\"\"\n  <p>\n    {c}\n  \"\"\"",
            r#"f"<p>\n  {…}""#,
        ),
        // Where nothing is added it is said as in any text with values.
        (
            "let c = f\"a\\n{x}\"",
            "f\"\"\"\n  <p>{c}\n  \"\"\"",
            r#"f"<p>a\n{…}""#,
        ),
        ("", "f'<a b=\"{x}\"/>'", r#"f"<a b=\"{…}\"/>""#),
        ("", "[\"\"\"\n  a\n  \"\"\", x]", r#"["a", …]"#),
    ] {
        assert_eq!(said(steps, value), format!("act {wanted}"), "{value}");
    }
}

#[test]
fn a_name_that_nothing_changes_is_what_its_let_says() {
    for (steps, value, wanted) in [
        (r#"let c = ["make", x]"#, "c", r#"["make", …]"#),
        (r#"let c = "/srv""#, r#"f"{c}/{x}""#, r#"f"/srv/{…}""#),
        ("", "top + [x]", r#"["env", "-i", …]"#),
        // A name is not followed where anything is written into it again, whether that
        // stands above the use or below it, and whether it is reached or not.
        (r#"let c = ["a"]; set c = ["b"]"#, "c", "…"),
        (r#"let c = ["a"]; set c += ["b"]"#, "c", "…"),
        (r#"let c = ["a"]; set c[0] = "b""#, "c", "…"),
        (r#"let c = {a: "b"}; set c.a = "d""#, "c", "…"),
        (r#"let c = ["a"]; if n > 1 { set c = ["b"] }"#, "c", "…"),
        // What a loop or an argument gives is another each time.
        ("", "x", "…"),
        ("", "n", "…"),
    ] {
        assert_eq!(
            said(steps, value),
            format!("act {wanted}"),
            "{steps}\n{value}"
        );
    }
    let later = "action main() {\n  let c = [\"a\"]\n  for i in range(2) {\n    act c\n    set c = [\"b\"]\n  }\n}\n";
    assert_eq!(uses(later, ""), ["act …"]);
}

/// Two blocks may give one name each, and they are two names.
#[test]
fn names_of_other_blocks_are_other_names() {
    let source = "action main(n: int, x: text) {\n  if n > 1 {\n    let c = [\"a\", x]\n    act c\n  } else {\n    let c = [\"b\", x]\n    act c\n  }\n}\n";
    assert_eq!(uses(source, ""), [r#"act ["a", …]"#, r#"act ["b", …]"#]);
}

#[test]
fn what_a_used_file_writes_is_said() {
    let lib = "let clean = [\"env\", \"-i\"]\naction go(x: text) {\n  let c = clean + [\"sh\", x]\n  act c\n}\n";
    let source =
        "use \"lib.cotl\" as lib\naction main(x: text) {\n  act lib.clean + [x]\n  lib.go x\n}\n";
    assert_eq!(
        uses(source, lib),
        [r#"act ["env", "-i", …]"#, r#"act ["env", "-i", "sh", …]"#]
    );
}

#[test]
fn a_fact_and_a_named_argument_are_said_as_well() {
    let source = "action main(x: text) {\n  act look(f\"{x}/log\") more=[\"a\", x]\n}\n";
    assert_eq!(
        uses(source, ""),
        [r#"look(f"{…}/log")"#, r#"act … more=["a", …]"#]
    );
}

/// The same for a program: a record with one field says what each part is.
#[test]
fn a_shape_is_a_value_that_says_what_it_is() {
    let host = host();
    let source =
        "action main(x: text, xs: list) {\n  act [\"a\", f\"{x}/b\"] + xs more={c: x, d: 1}\n}\n";
    let loaded = load("a.cotl", source, &host, &mut Lib("")).expect("a file");
    let effects = loaded.effects(&host).expect("a list");
    let written = |shape: &Shape| {
        let mut out = String::new();
        cotl_core::tools::ops::write(&cotl_core::tools::shape_as_value(shape), &mut out);
        out
    };
    let shapes = effects[0].shapes();
    assert_eq!(shapes[0].0, "value");
    assert_eq!(
        written(&shapes[0].1),
        r#"{joined: [{list: [{written: "a"}, {text: [none, "/b"]}]}, {computed: true}]}"#
    );
    assert_eq!(shapes[1].0, "more");
    assert_eq!(
        written(&shapes[1].1),
        r#"{record: {c: {computed: true}, d: {written: 1}}}"#
    );
    assert_eq!(effects[0].computed, ["value", "more"]);
}

/// What is cut off is said to be there. A name that is read twice by the next, and that
/// one twice by the one after it, is as long as no text is: what is looked at of an
/// argument is counted over all of it.
#[test]
fn a_long_argument_is_cut_and_says_so() {
    let many = vec!["\"a\""; 200].join(", ");
    let said_of = said("", &format!("[{many}, x]"));
    assert!(said_of.ends_with("\"a\"] + …"), "{said_of}");
    let long = "a".repeat(5_000);
    let said_of = said("", &format!("f\"{long}{{x}}\""));
    assert!(said_of.ends_with("a{…}\""), "{said_of}");
    assert!(said_of.len() < 1_100, "{}", said_of.len());

    let mut source = String::from("let n0 = [\"a\", \"b\"]\n");
    for at in 1..60 {
        let before = at - 1;
        let _ = writeln!(source, "let n{at} = n{before} + n{before}");
    }
    source.push_str("action main(x: text) {\n");
    for _ in 0..5_000 {
        source.push_str("  act n59 + [x]\n");
    }
    source.push_str("}\n");
    let begins = Instant::now();
    let uses = uses(&source, "");
    assert_eq!(uses.len(), 5_000);
    assert_eq!(uses[0], "act …");
    // A list that is doubled fifty-nine times has no end. The bound is wide, for a machine
    // that does other work beside this.
    assert!(begins.elapsed().as_secs() < 20, "{:?}", begins.elapsed());
}

/// Whether a value is one that the shape allows.
fn fits(shape: &Shape, value: &Value) -> bool {
    match (shape, value) {
        (Shape::Computed, _) => true,
        (Shape::Written(known), value) => {
            let text = |value: &Value| {
                let mut out = String::new();
                cotl_core::tools::ops::write(value, &mut out);
                out
            };
            text(known) == text(value)
        }
        (Shape::List(known), Value::List(list)) => {
            known.len() == list.len()
                && (known.iter().zip(list.iter())).all(|(shape, value)| fits(shape, value))
        }
        (Shape::Record(known), Value::Record(record)) => {
            known.len() == record.len()
                && known.iter().all(|(name, shape)| {
                    (record.get_str(name.as_str())).is_some_and(|value| fits(shape, value))
                })
        }
        (Shape::Text(parts), Value::Text(text)) => {
            // The written parts stand in the text in this order, the first at its begin
            // and the last at its end where nothing computed is there.
            let mut rest = text.as_str();
            let mut open = false;
            for (at, part) in parts.iter().enumerate() {
                let Some(part) = part else {
                    open = true;
                    continue;
                };
                let found = if at + 1 == parts.len() && open {
                    rest.ends_with(part.as_str())
                        .then(|| rest.len() - part.as_str().len())
                } else if open {
                    rest.find(part.as_str())
                } else {
                    rest.starts_with(part.as_str()).then_some(0)
                };
                let Some(found) = found else {
                    return false;
                };
                rest = &rest[found + part.as_str().len()..];
                open = false;
            }
            open || rest.is_empty()
        }
        (Shape::Joined(parts), Value::List(list)) => {
            // The first list stands at the begin and the last at the end, where nothing
            // computed is there.
            let values: Vec<Value> = list.iter().cloned().collect();
            let elements = |shape: &Shape| match shape {
                Shape::List(of) => Some(of.clone()),
                Shape::Written(Value::List(of)) => {
                    Some(of.iter().cloned().map(Shape::Written).collect())
                }
                _ => None,
            };
            let all = |of: &[Shape], values: &[Value]| {
                of.iter()
                    .zip(values)
                    .all(|(shape, value)| fits(shape, value))
            };
            let known: usize = parts.iter().filter_map(elements).map(|of| of.len()).sum();
            known <= values.len()
                && elements(&parts[0]).is_none_or(|of| all(&of, &values))
                && elements(&parts[parts.len() - 1])
                    .is_none_or(|of| all(&of, &values[values.len() - of.len()..]))
        }
        _ => false,
    }
}

/// Files with values of texts, lists and records that name one another, made by a
/// number.
struct Maker {
    choices: Numbers,
    out: String,
    /// The names that hold a text, a list and a record.
    names: [Vec<String>; 3],
    next: usize,
    /// Whether the arguments of `main` are there.
    inside: bool,
}

impl Maker {
    fn word(&mut self) -> String {
        ["a", "b c", "{", "}", "\\\"", "", "/x/", "…"][self.choices.below(8)].to_owned()
    }

    fn name(&mut self, kind: usize) -> Option<String> {
        let count = self.names[kind].len();
        (count > 0 && self.choices.chance(60))
            .then(|| self.names[kind][self.choices.below(count)].clone())
    }

    fn text(&mut self, room: usize) -> String {
        if let Some(name) = self.name(0) {
            return name;
        }
        let word = self.word();
        match self.choices.below(if room == 0 { 2 } else { 6 }) {
            0 => format!("\"{word}\""),
            1 if self.inside => "word".to_owned(),
            2 => format!("({} + {})", self.text(room - 1), self.text(room - 1)),
            3 => {
                let word = word.replace('{', "{{").replace('}', "}}");
                format!("f\"{word}{{{}}}{word}\"", self.text(room - 1))
            }
            4 => format!(
                "(if len(word) > {} then {} else {})",
                self.choices.below(12),
                self.text(room - 1),
                self.text(room - 1)
            ),
            5 => format!("lower({})", self.text(room - 1)),
            _ => "\"\"".to_owned(),
        }
    }

    fn list(&mut self, room: usize) -> String {
        if let Some(name) = self.name(1) {
            return name;
        }
        match self.choices.below(if room == 0 { 2 } else { 5 }) {
            0 if self.inside => "words".to_owned(),
            0 | 1 => "[]".to_owned(),
            2 => format!("({} + {})", self.list(room - 1), self.list(room - 1)),
            _ => {
                let count = self.choices.below(4);
                let elements: Vec<String> = (0..count).map(|_| self.any(room - 1)).collect();
                format!("[{}]", elements.join(", "))
            }
        }
    }

    fn any(&mut self, room: usize) -> String {
        match self.choices.below(5) {
            0 | 1 => self.text(room),
            2 => self.list(room),
            3 if room > 0 => {
                let (a, b) = (self.any(room - 1), self.any(room - 1));
                format!("{{a: {a}, \"b c\": {b}}}")
            }
            _ => self
                .name(2)
                .unwrap_or_else(|| self.choices.below(9).to_string()),
        }
    }

    fn steps(&mut self, depth: usize) {
        let outside = self.names.clone();
        for _ in 0..1 + self.choices.below(5) {
            let kind = self.choices.below(3);
            match self.choices.below(8) {
                0..=2 => {
                    let value = match kind {
                        0 => self.text(2),
                        1 => self.list(2),
                        _ => format!("{{a: {}}}", self.any(1)),
                    };
                    self.next += 1;
                    let name = format!("n{}", self.next);
                    let _ = writeln!(self.out, "let {name} = {value}");
                    self.names[kind].push(name);
                }
                3 => {
                    let count = self.names[kind].len();
                    if count == 0 {
                        continue;
                    }
                    let name = self.names[kind][self.choices.below(count)].clone();
                    let step = match (kind, self.choices.below(2)) {
                        (0, 0) => format!("set {name} += {}", self.text(1)),
                        (0, _) => format!("set {name} = {}", self.text(1)),
                        (1, 0) => format!("set {name} += {}", self.list(1)),
                        (1, _) => format!("set {name} = {}", self.list(1)),
                        _ => format!("set {name}.a = {}", self.text(1)),
                    };
                    let _ = writeln!(self.out, "{step}");
                }
                4 if depth > 0 => {
                    let _ = writeln!(self.out, "for i in range({}) {{", self.choices.below(3));
                    self.steps(depth - 1);
                    self.out.push_str("}\n");
                }
                5 if depth > 0 => {
                    let _ = writeln!(self.out, "if len(word) > {} {{", self.choices.below(12));
                    self.steps(depth - 1);
                    self.out.push_str("}\n");
                }
                _ => {
                    let (value, more) = (self.any(3), self.any(2));
                    let _ = writeln!(self.out, "act {value} more={more}");
                }
            }
        }
        self.names = outside;
    }
}

/// What the list says of an argument is true of every use that a run makes: the shape
/// is worked out from the text, and here it is held against what the host is asked for.
#[test]
fn what_is_said_of_an_argument_holds_in_every_run() {
    let host = host();
    let mut given = Record::default();
    given.set("word".into(), Value::text("w {o} \"r\""));
    let words = vec![Value::text("one"), Value::text("two")];
    given.set("words".into(), Value::list(words));
    let mut held = [0_usize; 2];
    let mut ran = 0;
    for number in 0..4_000 {
        let mut maker = Maker {
            choices: Numbers(number),
            out: String::new(),
            names: Default::default(),
            next: 0,
            inside: false,
        };
        let top = maker.list(2);
        maker.names[1].push("top".to_owned());
        maker.inside = true;
        maker.steps(2);
        let source = format!(
            "let top = {top}\naction main(word: text, words: list) {{\n{}}}\n",
            maker.out
        );
        // A file may be made in which a value cannot go well: that one is not run.
        let Ok(loaded) = load("a.cotl", &source, &host, &mut Lib("")) else {
            continue;
        };
        let effects = loaded.effects(&host).expect("a list");
        let of = |line: u32| -> &Effect {
            let found = effects
                .iter()
                .find(|of| of.line == line && of.name == "act");
            found.unwrap_or_else(|| panic!("line {line} is not in the list\n{source}"))
        };
        let mut run = loaded.start("main", given.clone()).expect("main");
        let mut answer = None;
        ran += 1;
        while let Needs::Call { id, args, at, .. } = run.go(answer.take(), &mut NoFacts, &Ahead(0))
        {
            let effect = of(at.line);
            for (name, value) in args.iter() {
                let shape = effect.shapes().iter().find(|(of, _)| of == name.as_str());
                if let Some((_, shape)) = shape {
                    held[0] += 1;
                    held[1] += usize::from(!matches!(shape, Shape::Written(_)));
                    let mut said = String::new();
                    shape.write(&mut said);
                    let mut asked = String::new();
                    cotl_core::tools::ops::write(value, &mut asked);
                    assert!(
                        fits(shape, value),
                        "{number}: line {}: {said} and {asked}\n{source}",
                        at.line
                    );
                }
            }
            answer = Some((id, Reply::Gave(Value::None)));
        }
    }
    // The files say something: most of them run, and most shapes have a part that is
    // computed.
    assert!(ran > 1_000, "{ran} ran");
    assert!(held[0] > 2_000 && held[1] > 500, "{held:?}");
}
