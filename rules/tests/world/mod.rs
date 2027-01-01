//! A host for the tests: a clock that stands until a test moves it, facts that a test
//! sets, and a row of short lines for what the rules say.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use cotl_core::{
    Duration, Failure, FailureCode, Fallible, Files, Host, Pack, Place, Record, StopWord, Time,
    UseApart, UseError, Used, Value, Zone, read_value,
};
use cotl_rules::{
    Asker, End, Ended, NotRead, NotStarted, Now, Occurrence, Output, RuleFacts, Rules, Setup,
    Source, Start, WhyNot,
};

/// 1 May 2026, 08:00 in UTC.
const START: i64 = 1_777_622_400;

/// Events with an answer and without one, an action, a stream, and facts.
const PACK: &str = r#"{
  "pack": "t",
  "version": 0,
  "facts": [
    {"name": "door", "type": {"type": "boolean"}},
    {"name": "level", "type": {"type": "integer"}},
    {"name": "folder", "type": {"type": "string"}, "of_file": true},
    {"name": "knocks", "type": {"type": "string"}, "stream": true, "effect": ["reads"],
     "params": {"type": "object", "properties": {"at": {"type": "string"}}, "required": ["at"]}}
  ],
  "actions": [
    {"name": "note", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "ask.name", "main": "what", "effect": ["reads"], "gives": {"type": "string"},
     "params": {"type": "object", "properties": {"what": {}}}}
  ],
  "events": [
    {"name": "came", "fields": {"type": "object"}},
    {"name": "left", "fields": {"type": "object"}},
    {"name": "went", "fields": {"type": "object"}},
    {"name": "saw", "gathers": "at", "fields": {"type": "object", "properties": {"at": {"type": "array"}}}},
    {"name": "heard", "gathers": "at", "fields": {"type": "object", "properties": {"at": {"type": "array"}}}},
    {"name": "may", "within": 5, "fields": {"type": "object"},
     "answers": [{"name": "deny"}, {"name": "allow"}, {"name": "ask"}],
     "combine": ["deny", "ask", "allow"]},
    {"name": "who", "fields": {"type": "object"},
     "answers": [{"name": "it", "main": "text",
       "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}],
     "combine": "first"}
  ]
}"#;

/// A zone that a test puts forward.
#[derive(Debug, Default)]
pub(crate) struct Clocks(Cell<i32>);

impl Zone for Clocks {
    fn ahead(&self, _: Time) -> i32 {
        self.0.get()
    }
}

/// The files that the rules use, by their names.
struct Others(BTreeMap<String, String>);

impl Files for Others {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        let text = self.0.get(path);
        let text = text.ok_or_else(|| UseError::new(format!("no file `{path}`")))?;
        Ok(Used {
            name: path.to_owned(),
            text: text.clone(),
        })
    }
}

/// The facts that a test sets, and the actions whose calls outlast the host.
#[derive(Debug, Default)]
struct Set(BTreeMap<String, Value>, Vec<String>);

impl RuleFacts for Set {
    fn fact(&mut self, _: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        Set::fact(self, name, args)
    }

    fn outlasts(&mut self, _: Asker, action: &str, _: &Record) -> bool {
        self.1.iter().any(|of| of == action)
    }
}

impl Set {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        let value = self.0.get(name).cloned();
        value.ok_or_else(|| {
            let message = format!("no fact `{name}` is set");
            Failure::new(FailureCode::NotThere, message)
        })
    }
}

/// How a test's host is made.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    pub(crate) files: Vec<(String, String)>,
    pub(crate) used: BTreeMap<String, String>,
    pub(crate) place: String,
    pub(crate) look_every: Option<i64>,
    pub(crate) stop: Option<StopWord>,
    pub(crate) worked_out: bool,
    pub(crate) says_why_not: bool,
    /// The most uses that are done apart from a run at a time.
    pub(crate) apart: u32,
    /// The bytes of each, or why the host does not read them.
    pub(crate) states: BTreeMap<String, Result<Vec<u8>, String>>,
    /// The time that has passed, in microseconds, and the time of the wall.
    pub(crate) passed: i64,
    pub(crate) wall: i64,
}

impl Made {
    pub(crate) fn of(rules: &str) -> Self {
        Self {
            files: vec![("house.cotl".to_owned(), rules.to_owned())],
            used: BTreeMap::new(),
            place: r#"{"place": "test", "level": 2, "packs": ["t", "clock"], "keeps": true, "units": 100000, "calls": 1000}"#
                .to_owned(),
            look_every: None,
            stop: None,
            worked_out: false,
            says_why_not: false,
            apart: 0,
            states: BTreeMap::new(),
            passed: 0,
            wall: START * Duration::SECOND,
        }
    }

    pub(crate) fn now(&self) -> Now {
        Now {
            passed: Duration(self.passed),
            wall: Time::at(self.wall).expect("a moment"),
        }
    }

    /// The host of the place.
    pub(crate) fn host(&self) -> Host {
        let place = Place::from_json(&self.place).expect("the place");
        let own = Pack::from_json(PACK).expect("the pack");
        Host::new(place, vec![own, cotl_rules::clock()]).expect("the host")
    }

    pub(crate) fn starts(self) -> Result<World, NotRead> {
        let host = self.host();
        let sources = self.files.iter();
        let sources: Vec<Source<'_>> = sources.map(|(name, text)| Source { name, text }).collect();
        let zone = Rc::new(Clocks::default());
        let mut files = Others(self.used.clone());
        let mut states = |name: &str| self.states.get(name).cloned().transpose();
        let mut setup = Setup::new(host, zone.clone(), &mut files, &mut states);
        if let Some(every) = self.look_every {
            setup = setup.look_every(Duration(every * Duration::SECOND));
        }
        if let Some(word) = &self.stop {
            setup = setup.stop_at(word.clone());
        }
        let setup = setup
            .worked_out(self.worked_out)
            .says_why_not(self.says_why_not)
            .apart(self.apart);
        let rules = Rules::new(&sources, setup, self.now())?;
        Ok(World {
            rules,
            made: self,
            facts: Set::default(),
            zone,
            answers: BTreeMap::new(),
            kept: 0,
            awaited: 0,
            opens_at: None,
            uses: BTreeMap::new(),
        })
    }
}

/// The host, while the rules run.
pub(crate) struct World {
    pub(crate) rules: Rules,
    pub(crate) made: Made,
    facts: Set,
    pub(crate) zone: Rc<Clocks>,
    /// What a call of an action gives at once. Without an entry, the test says how the
    /// call ends.
    answers: BTreeMap<String, Fallible<Value>>,
    /// How many states were given.
    pub(crate) kept: usize,
    /// How many events came that take an answer: each is called by its number.
    awaited: i64,
    /// The text of the note that opens the door once it is done.
    pub(crate) opens_at: Option<String>,
    /// The uses that are to be done apart, by their numbers.
    pub(crate) uses: BTreeMap<u64, UseApart>,
}

/// Rules that are read, at a place that keeps.
pub(crate) fn world(rules: &str) -> World {
    let made = Made::of(rules).starts();
    made.unwrap_or_else(|why| panic!("{why}\n{rules}"))
}

fn said(value: &Value) -> String {
    match value {
        Value::None => "none".to_owned(),
        Value::Text(text) => text.as_str().to_owned(),
        Value::Int(int) => int.to_string(),
        Value::Time(time) => format!("+{}s", time.micros() / Duration::SECOND - START),
        other => format!("{other:?}"),
    }
}

/// A ticket of the first second of a test, without what is the same in each.
fn short(ticket: &str) -> String {
    ticket.replace(&format!(":{START}000000:"), "#")
}

fn said_fields(fields: &Record) -> String {
    let fields = fields.iter().map(|(_, value)| said(value));
    fields.collect::<Vec<_>>().join(" ")
}

impl World {
    /// Lets time pass, so many seconds, without telling the rules.
    pub(crate) fn later(&mut self, seconds: f64) -> &mut Self {
        let micros = (seconds * 1e6).round() as i64;
        self.made.passed += micros;
        self.made.wall += micros;
        self
    }

    /// Sets a fact without telling the rules.
    pub(crate) fn is(&mut self, fact: &str, value: Value) -> &mut Self {
        self.facts.0.insert(fact.to_owned(), value);
        self
    }

    /// Says that every call of an action ends at once, with this.
    pub(crate) fn gives(&mut self, action: &str, value: Fallible<Value>) -> &mut Self {
        self.answers.insert(action.to_owned(), value);
        self
    }

    /// Says that every call of an action outlasts the host.
    pub(crate) fn outlasts(&mut self, action: &str) -> &mut Self {
        self.facts.1.push(action.to_owned());
        self
    }

    /// The host says of no call by now that it outlasts it.
    pub(crate) fn nothing_outlasts(&mut self) -> &mut Self {
        self.facts.1.clear();
        self
    }

    /// The clocks of the zone, so many hours ahead of UTC.
    pub(crate) fn hours_ahead(&mut self, hours: i32) -> &mut Self {
        self.zone.0.set(hours * 3600);
        self
    }

    /// Lets time pass, and tells the rules, however often they want to be told.
    pub(crate) fn after(&mut self, seconds: f64) -> Vec<String> {
        let until = self.made.passed + (seconds * 1e6).round() as i64;
        let mut said = self.says();
        while let Some(at) = self.rules.wake_at().filter(|at| at.0 <= until) {
            let step = (at.0 - self.made.passed).max(0);
            self.made.passed += step;
            self.made.wall += step;
            let now = self.made.now();
            self.rules.time_passed(now);
            said.extend(self.says());
        }
        let step = until - self.made.passed;
        self.made.passed += step;
        self.made.wall += step;
        said
    }

    /// Tells the rules the time, once.
    pub(crate) fn told(&mut self) -> Vec<String> {
        let now = self.made.now();
        self.rules.time_passed(now);
        self.says()
    }

    /// An event comes, with fields written as a record of cotl, or with none.
    pub(crate) fn event(&mut self, name: &str, fields: &str) -> Vec<String> {
        self.event_for(name, fields, None)
    }

    pub(crate) fn event_for(
        &mut self,
        name: &str,
        fields: &str,
        rules: Option<Vec<usize>>,
    ) -> Vec<String> {
        let came = occurrence(name, fields, rules);
        let takes = ["may", "who"].contains(&name);
        self.awaited += i64::from(takes);
        let came = came.id(Value::Int(self.awaited));
        let answered = self.rules.event(came, self.made.now());
        assert_eq!(answered.expect("an event of the place"), takes);
        self.says()
    }

    /// The host starts an action of the first file, and calls the run by a text, or by none.
    pub(crate) fn starts(&mut self, action: &str, args: &str, id: &str) -> Vec<String> {
        let started = self.starts_only(action, args, id);
        started.expect("an action of the file");
        self.says()
    }

    /// The same, and takes nothing of what the rules say then. Gives the number of the run.
    pub(crate) fn starts_only(
        &mut self,
        action: &str,
        args: &str,
        id: &str,
    ) -> Result<u64, NotStarted> {
        let start = Start::new(self.made.files[0].0.as_str(), action, record(args));
        let id = match id {
            "" => Value::None,
            id => Value::text(id),
        };
        let now = self.made.now();
        self.rules.start(start.id(id), now)
    }

    /// The host stops one run.
    pub(crate) fn stops(&mut self, run: u64) -> Vec<String> {
        let now = self.made.now();
        self.rules.stop(run, now);
        self.says()
    }

    /// Whoever asked an event needs its answer no more: the event is called by its number.
    pub(crate) fn cancels(&mut self, event: i64) -> Vec<String> {
        let now = self.made.now();
        self.rules.cancel(&Value::Int(event), now);
        self.says()
    }

    /// A call ends.
    pub(crate) fn ended(&mut self, number: u64, how: Fallible<Value>) -> Vec<String> {
        let now = self.made.now();
        self.rules.call_ended(number, how, now);
        self.says()
    }

    /// The next element of a stream comes, or its end.
    pub(crate) fn element(&mut self, number: u64, element: Option<&str>) -> Vec<String> {
        let now = self.made.now();
        let element = Ok(element.map(Value::text));
        self.rules.next_element(number, element, now);
        self.says()
    }

    pub(crate) fn facts_changed(&mut self) -> Vec<String> {
        let now = self.made.now();
        self.rules.facts_changed(now);
        self.says()
    }

    pub(crate) fn not_kept(&mut self, file: &str) -> Vec<String> {
        self.rules.not_kept(file);
        self.says()
    }

    pub(crate) fn end(&mut self, how: End) -> Vec<String> {
        let now = self.made.now();
        self.rules.end(how, now);
        self.says()
    }

    /// The host is killed, and another starts with what it kept, so many seconds after.
    pub(crate) fn starts_again(
        &self,
        after: f64,
        change: impl FnOnce(&mut Made),
    ) -> Result<World, NotRead> {
        let mut made = self.made.clone();
        made.wall += (after * 1e6).round() as i64;
        // Another host counts the time that has passed from a moment of its own.
        made.passed = 77;
        change(&mut made);
        let mut again = made.starts()?;
        again.facts.0.clone_from(&self.facts.0);
        again.facts.1.clone_from(&self.facts.1);
        again.answers.clone_from(&self.answers);
        Ok(again)
    }

    /// Does what the rules say, and gives it as lines.
    pub(crate) fn says(&mut self) -> Vec<String> {
        std::iter::from_fn(|| self.next()).collect()
    }

    /// What the host calls the events that begin a run now. What else the rules say is
    /// passed over.
    pub(crate) fn began(&mut self) -> Vec<Value> {
        let mut of = Vec::new();
        while let Some(output) = self.rules.next_output(&mut self.facts) {
            if let Output::Began { event, .. } = output {
                of.push(event);
            }
        }
        of
    }

    /// Does the next thing that the rules say, and gives it as a line.
    pub(crate) fn next(&mut self) -> Option<String> {
        let output = self.rules.next_output(&mut self.facts)?;
        Some(match output {
            Output::Keep { file, state, .. } => {
                self.kept += 1;
                // A host may take away what it has of a file that keeps nothing.
                if state.is_empty() {
                    self.made.states.remove(&*file);
                } else {
                    self.made.states.insert(file.to_string(), Ok(state.bytes()));
                }
                format!("keep {file}")
            }
            Output::Call {
                number,
                action,
                args,
                at,
                deferred,
                ticket,
                ..
            } => {
                let put_off = if deferred { " (deferred)" } else { "" };
                let args = said_fields(&args);
                assert!(at.line > 0, "a call stands on a line");
                let ticket = ticket.map(|ticket| format!(" [{}]", short(&ticket)));
                let ticket = ticket.unwrap_or_default();
                let line = format!("{number}: {action} {args}{put_off}{ticket}");
                if self.opens_at.as_ref() == Some(&args) {
                    self.is("door", Value::bool(true));
                }
                if let Some(gives) = self.answers.get(&*action).cloned() {
                    let now = self.made.now();
                    self.rules.call_ended(number, gives, now);
                }
                line
            }
            Output::Awaits {
                number,
                run,
                action,
                args,
                at,
                ticket,
                ..
            } => {
                assert!(at.line > 0, "a call stands on a line");
                let args = said_fields(&args);
                format!(
                    "{number}: run {run} awaits {action} {args} [{}]",
                    short(&ticket)
                )
            }
            Output::Open {
                stream, fact, args, ..
            } => {
                let args: Vec<String> = args.iter().map(said).collect();
                format!("open {stream}: {fact} {}", args.join(" "))
            }
            Output::Next { number, stream, .. } => format!("{number}: next of {stream}"),
            Output::Close { stream, .. } => format!("close {stream}"),
            Output::GiveUp { number, .. } => format!("give up {number}"),
            Output::Use {
                number, run, of, ..
            } => {
                self.uses.insert(number, of);
                format!("{number}: use for run {run}")
            }
            Output::EndUse { number, .. } => format!("end use {number}"),
            Output::Answer {
                event,
                answer,
                missed,
                ..
            } => {
                let answer = answer.map_or("nothing".to_owned(), |answer| said_fields(&answer));
                let missed = [
                    (missed.busy, "busy"),
                    (missed.failed, "failed"),
                    (missed.late, "late"),
                ];
                let missed = missed.iter().filter(|(many, _)| *many > 0);
                let missed: Vec<String> =
                    missed.map(|(many, why)| format!("{many} {why}")).collect();
                let missed = match missed.as_slice() {
                    [] => String::new(),
                    missed => format!(" ({})", missed.join(", ")),
                };
                format!("answer {}: {answer}{missed}", said(&event))
            }
            Output::Began {
                run,
                rule,
                goes_on,
                id,
                ..
            } => {
                let begins = if goes_on { "goes on" } else { "begins" };
                let called = match id {
                    Value::None => String::new(),
                    id => format!(" for {}", said(&id)),
                };
                format!("run {run} of rule {rule} {begins}{called}")
            }
            Output::Ended { run, how, gave, .. } => match how {
                Ended::Done if !matches!(gave, Value::None) => {
                    format!("run {run} done: {}", said(&gave))
                }
                _ if !matches!(gave, Value::None) => panic!("only a run that is done gives"),
                Ended::Done => format!("run {run} done"),
                Ended::Stopped => format!("run {run} stopped"),
                Ended::Stands => format!("run {run} stands"),
                Ended::Failed(failure) => {
                    format!(
                        "run {run} failed: {}: {}",
                        failure.code.as_str(),
                        failure.message
                    )
                }
                other => panic!("an end that the tests do not know: {other:?}"),
            },
            Output::ConditionFailed { rule, failure, .. } => {
                format!("condition of rule {rule} failed: {}", failure.message)
            }
            Output::Circles { rule, elements, .. } => {
                format!("rule {rule} goes round: {}", said(&elements))
            }
            Output::Overfull { rule, most, .. } => format!("rule {rule} takes no more than {most}"),
            Output::NotSetOff {
                rule, event, why, ..
            } => {
                let why = match why {
                    WhyNot::Condition { read, more, .. } => {
                        let read = read.iter().take(9);
                        let read = read.map(|(name, value)| format!("{name} = {}", said(value)));
                        let read = read.collect::<Vec<_>>().join(", ");
                        format!("its condition read [{read}] and {more} more")
                    }
                    other => format!("{other:?}"),
                };
                format!("not rule {rule} for {}: {why}", said(&event))
            }
            Output::LetGo {
                file,
                line,
                why,
                id,
                ..
            } => {
                let called = match id {
                    Value::None => String::new(),
                    id => format!(" for {}", said(&id)),
                };
                format!("let go {file}:{line:?}{called}: {why}")
            }
            other => panic!("an output that the tests do not know: {other:?}"),
        })
    }
}

/// A record as a file of cotl writes one, or an empty one.
fn record(fields: &str) -> Record {
    match read_value(if fields.is_empty() { "{}" } else { fields }) {
        Ok(Value::Record(fields)) => fields,
        other => panic!("the fields are a record: {other:?}"),
    }
}

pub(crate) fn occurrence(name: &str, fields: &str, rules: Option<Vec<usize>>) -> Occurrence {
    let fields = record(fields);
    let came = Occurrence::new(name, fields).awaited(true);
    match rules {
        Some(rules) => came.for_rules(rules),
        None => came,
    }
}
