//! `cotl serve` and `cotl-rules` do the same with the same events (RFC 0019, "The rules
//! in a program of one's own"): files and events are made by a number, and what the one
//! says to its source is what the other says to its host.

use std::fmt::Write as _;
use std::rc::Rc;

use cotl_core::{
    Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Pack, Record, Time, UseError,
    Used, Value,
};
use cotl_rules::{Now, Occurrence, Output, Rules, Setup, Source};
use cotl_run::{fed, host_of_rules};

const PACK: &str = r#"{
  "pack": "t",
  "version": 1,
  "actions": [
    {"name": "note", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "came", "fields": {"type": "object"}},
    {"name": "may", "fields": {"type": "object"},
     "answers": [{"name": "deny"}, {"name": "allow"}, {"name": "ask"}],
     "combine": ["deny", "ask", "allow"]},
    {"name": "who", "fields": {"type": "object"},
     "answers": [{"name": "it"}, {"name": "other"}],
     "combine": "first"}
  ]
}"#;

struct Nothing;

impl Facts for Nothing {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let message = format!("no fact `{name}`");
        Err(Failure::new(FailureCode::NotThere, message))
    }
}

impl Files for Nothing {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(UseError::new(format!("no file `{path}`")))
    }
}

/// Numbers made of a number: SplitMix64.
struct Made(u64);

impl Made {
    fn below(&mut self, most: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % most
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len() as u64) as usize]
    }

    /// A file of a few rules: what they are set off by, their modes, and steps with
    /// calls that end well or not, deferred ones, waits and answers.
    fn rules(&mut self) -> String {
        let mut text = String::new();
        for rule in 0..=self.below(4) {
            let (event, answers): (_, &[&str]) = match self.below(4) {
                0 => ("came", &[]),
                1 => ("who", &["it()", "other()"]),
                _ => ("may", &["deny()", "ask()", "allow()"]),
            };
            let when = self.of(&[
                "",
                "",
                " when event.n > 1",
                " when event.n == 2",
                " when event.gone",
            ]);
            let mode = self.of(&[
                "",
                " mode single",
                " mode restart",
                " mode restart",
                " mode queue 1",
                " mode queue 3",
                " mode parallel 2",
            ]);
            let _ = writeln!(text, "on {event}{mode}{when} {{");
            if self.below(3) == 0 {
                let _ = writeln!(text, "  defer {{ note f\"out {rule} {{event.n}}\" }}");
            }
            for step in 0..self.below(3) {
                match self.below(5) {
                    0 => {
                        let _ = writeln!(text, "  note \"{rule}.{step}\" else {{ note \"else\" }}");
                    }
                    1 if !text.contains("defer") => text.push_str("  wait 1h\n"),
                    2 => {
                        let ends = self.of(&["return none", "stop", "fail \"three\""]);
                        let _ = writeln!(text, "  if event.n == 3 {{ {ends} }}");
                    }
                    _ => {
                        let _ = writeln!(text, "  note f\"{rule}.{step} {{event.n}}\"");
                    }
                }
            }
            if !answers.is_empty() && self.below(5) > 0 {
                let _ = writeln!(text, "  return {}", self.of(answers));
            }
            text.push_str("}\n");
        }
        text
    }
}

/// The rules in this process, and what they said as lines of the protocol.
struct Ours {
    rules: Rules,
    said: Vec<String>,
    /// The calls that go on.
    open: Vec<u64>,
}

const NOW: Now = Now {
    passed: Duration(0),
    wall: Time::FIRST,
};

impl Ours {
    fn new(text: &str, pack: &Pack) -> Self {
        let rules = Rules::new(
            &[Source {
                name: "/rules.cotl",
                text,
            }],
            Setup {
                host: host_of_rules(None, Some(pack), false).expect("the place"),
                zone: Rc::new(Ahead(0)),
                look_every: None,
                files: &mut Nothing,
                states: &mut |_| Ok(None),
                stop: None,
                worked_out: false,
            },
            NOW,
        );
        Self {
            rules: rules.unwrap_or_else(|why| panic!("{why}\n{text}")),
            said: Vec::new(),
            open: Vec::new(),
        }
    }

    fn event(&mut self, id: usize, name: &str, n: u64) -> String {
        let mut fields = Record::default();
        fields.set("n".into(), Value::Int(n as i64));
        let came = Occurrence {
            name: name.to_owned(),
            fields,
            id: Value::text(format!("e{id}")),
            awaited: true,
            rules: None,
        };
        let answered = self.rules.event(came, NOW).expect("an event");
        assert_eq!(answered, name != "came");
        self.takes();
        format!(
            r#"{{"kind": "event", "event": "e{id}", "name": "{name}", "fields": {{"n": {n}}}}}"#
        )
    }

    /// The call that is the first, the last or another of those that go on ends.
    fn ends(&mut self, at: usize, fails: bool) -> String {
        let number = self.open.remove(at);
        let how = if fails {
            Err(Failure::new(FailureCode::Refused, "no"))
        } else {
            Ok(Value::None)
        };
        self.rules.call_ended(number, how, NOW);
        self.takes();
        if fails {
            format!(r#"{{"kind": "failed", "call": {number}, "code": "refused", "message": "no"}}"#)
        } else {
            format!(r#"{{"kind": "done", "call": {number}}}"#)
        }
    }

    fn takes(&mut self) {
        while let Some(output) = self.rules.next_output(&mut Nothing) {
            match output {
                Output::Call { number, args, .. } => {
                    let Some(Value::Text(text)) = args.get_str("text") else {
                        panic!("a note has a text");
                    };
                    self.open.push(number);
                    self.said.push(format!("call {number}: {}", text.as_str()));
                }
                Output::GiveUp { number } => self.open.retain(|of| *of != number),
                Output::Answer { event, answer } => {
                    let Value::Text(of) = event else {
                        panic!("the event comes back as it was called: {event:?}");
                    };
                    let of = of.as_str();
                    let answer = answer.map_or("nothing".to_owned(), |answer| {
                        match answer.get_str("answer") {
                            Some(Value::Text(name)) => name.as_str().to_owned(),
                            other => panic!("an answer has a name: {other:?}"),
                        }
                    });
                    self.said.push(format!("answer {of}: {answer}"));
                }
                _ => {}
            }
        }
    }
}

/// A line that the host says to its source, as `Ours` writes what it says.
fn short(line: &str) -> Option<String> {
    let between = |from: &str, to: &str| {
        let rest = &line[line.find(from)? + from.len()..];
        rest.find(to).map(|end| rest[..end].to_owned())
    };
    if line.contains(r#""kind": "call""#) {
        let (number, text) = (
            between(r#""call": "#, ",")?,
            between(r#"{"text": ""#, "\"")?,
        );
        return Some(format!("call {number}: {text}"));
    }
    if line.contains(r#""kind": "answer""#) {
        let of = between(r#""event": ""#, "\"")?;
        let answer = between(r#""answer": ""#, "\"").unwrap_or("nothing".to_owned());
        return Some(format!("answer {of}: {answer}"));
    }
    None
}

#[test]
fn the_same_events_have_the_same_calls_and_answers() {
    let pack = Pack::from_json(PACK).expect("the pack");
    let (mut calls, mut answers) = (0, 0);
    for number in 0..600 {
        let mut made = Made(number);
        let text = made.rules();
        let mut ours = Ours::new(&text, &pack);
        let mut lines = Vec::new();
        for id in 0..12 {
            if ours.open.is_empty() || made.below(3) > 0 {
                let name = made.of(&["came", "may", "may", "who"]);
                let n = made.below(4);
                lines.push(ours.event(id, name, n));
            } else {
                let at = made.below(ours.open.len() as u64) as usize;
                lines.push(ours.ends(at, made.below(4) == 0));
            }
        }
        // Every call ends before the source does.
        while !ours.open.is_empty() {
            lines.push(ours.ends(0, false));
        }
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let theirs = fed(&text, &pack, &lines).expect("the rules are read");
        let theirs: Vec<String> = theirs.said.iter().filter_map(|line| short(line)).collect();
        // The source has ended by then, and the runs that wait are ended with it. What
        // an event that is not decided by then is answered is said after that.
        let count = ours.said.len().min(theirs.len());
        assert_eq!(
            ours.said,
            theirs[..count],
            "number {number}\n{text}\n{lines:#?}\n{theirs:#?}"
        );
        calls += ours
            .said
            .iter()
            .filter(|line| line.starts_with("call"))
            .count();
        answers += ours
            .said
            .iter()
            .filter(|line| line.starts_with("answer"))
            .count();
    }
    // The files are such that something happens in them.
    assert!(
        calls > 1500 && answers > 3000,
        "{calls} calls, {answers} answers"
    );
}
