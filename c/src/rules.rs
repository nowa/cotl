//! The rules of some files: the host tells what came, and takes what is to be done.

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use ::cotl_rules::{
    Asker, End, Ended, Missed, NotRead, Now, Occurrence, Output, Rule, RuleFacts, Rules, Setup,
    Source, Start, WhyNot,
};
use cotl_core::{
    Act, Duration, Facts, Failure, FailureCode, Fallible, Origin, Record, Time, Value,
};

use crate::entry::{
    Gives, Misuse, Owned, at, entry, fails, hand, is, lent, looked_up, nested, place,
    value_of_failure,
};
use crate::file::{OfProgram, cotl_open_fn, findings};
use crate::host::{By, Program, Ready, Sites, cotl_host};
use crate::stop::{cotl_stop, word};
use crate::value::{cotl_value, failure, read, seen};

/// When something happened.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct cotl_now {
    passed_us: i64,
    wall_us: i64,
}

#[cfg(test)]
impl cotl_now {
    pub(crate) const fn of(passed_us: i64, wall_us: i64) -> Self {
        Self { passed_us, wall_us }
    }
}

/// # Safety
///
/// `now` is NULL or a moment.
unsafe fn moment(now: *const cotl_now) -> Result<Now, Misuse> {
    // SAFETY: the caller says so.
    let now = unsafe { at(now, "the moment") }?;
    let wall = Time::at(now.wall_us);
    Ok(Now {
        passed: Duration(now.passed_us),
        wall: wall.ok_or("the time of the wall is in the years 0000 to 9999")?,
    })
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_clock_pack(len: *mut usize) -> *const c_char {
    // SAFETY: C gives a place.
    unsafe { lent(::cotl_rules::CLOCK, len) }
}

#[derive(Debug)]
struct Ruled {
    rules: Rules,
    sites: Sites,
    host: Arc<Ready>,
    stop: Option<Arc<AtomicBool>>,
    /// What waits for an answer, by its number, and whether it is an element of a stream.
    asked: HashMap<u64, bool>,
    /// The highest number that was given so far.
    highest: u64,
}

/// `cotl_rules`.
#[derive(Debug)]
pub struct cotl_rules(Owned<Ruled>);

/// The functions of the program, each called with the rule and the run that use it. The word
/// that stops ends a run, which puts it back: the condition of a rule does not look at it.
struct ByRule<'a>(Program<'a>, Option<&'a AtomicBool>);

impl<'a> ByRule<'a> {
    fn asked_by(&mut self, by: Asker) -> &mut Program<'a> {
        self.0.by = By {
            rule: by.rule as u32 + 1,
            run: by.run.unwrap_or(0),
        };
        self.0.stop = by.run.and(self.1);
        &mut self.0
    }
}

impl RuleFacts for ByRule<'_> {
    fn fact(&mut self, by: Asker, name: &str, args: &[Value]) -> Fallible<Value> {
        Facts::fact(self.asked_by(by), name, args)
    }

    fn fact_of_file(&mut self, by: Asker, file: &str, name: &str) -> Fallible<Value> {
        Facts::fact_of_file(self.asked_by(by), file, name)
    }

    fn act(&mut self, by: Asker, act: &Act<'_>) -> Option<Fallible<Value>> {
        Facts::act(self.asked_by(by), act)
    }

    /// C has no word for a call that outlasts its host.
    fn may_outlast(&self) -> bool {
        false
    }
}

/// A record that is given to C, field by field.
#[derive(Debug, Default)]
struct Said(Record);

impl Said {
    fn of(kind: &str) -> Self {
        Self::default().text("kind", kind)
    }

    fn with(mut self, name: &str, value: Value) -> Self {
        self.0.set(name.into(), value);
        self
    }

    fn text(self, name: &str, text: &str) -> Self {
        self.with(name, Value::text(text))
    }

    /// A number. None of these comes near the end of an int: a host would count for longer than
    /// any has run.
    fn number(self, name: &str, number: u64) -> Self {
        self.with(name, Value::Int(i64::try_from(number).unwrap_or(i64::MAX)))
    }

    /// A rule, by its number from 1.
    fn rule(self, rule: usize) -> Self {
        self.number("rule", rule as u64 + 1)
    }

    fn at(self, at: &Origin) -> Self {
        self.text("file", &at.file)
            .number("line", u64::from(at.line))
    }

    /// A field that is there where it says something.
    fn where_some(self, name: &str, value: Value) -> Self {
        match value {
            Value::None => self,
            value => self.with(name, value),
        }
    }

    fn value(self) -> Value {
        Value::Record(self.0)
    }
}

fn answered(event: Value, name: &str, answer: Option<Record>, missed: Missed) -> Said {
    let mut said = Said::of("answer")
        .where_some("event", event)
        .text("name", name);
    if let Some(answer) = answer {
        let mut with = Record::default();
        for (name, value) in answer.iter() {
            match name.as_str() {
                "answer" => said = said.with("answer", value.clone()),
                _ => with.set(name.clone(), value.clone()),
            }
        }
        said = said.with("with", Value::Record(with));
    }
    let missed = [
        ("busy", missed.busy),
        ("failed", missed.failed),
        ("late", missed.late),
    ];
    for (name, count) in missed.into_iter().filter(|(_, count)| *count > 0) {
        said = said.number(name, u64::from(count));
    }
    said
}

fn why_not(why: WhyNot) -> &'static str {
    match why {
        WhyNot::Condition { .. } => "its condition does not hold",
        WhyNot::Full(_) => "its queue is full",
        WhyNot::GoesOn => "a run of it goes on",
        WhyNot::Joined => "the event was joined to one that waits",
        WhyNot::Overtaken => "a later event took its place",
        WhyNot::Parallel(_) => "as many runs of it go on as may",
        WhyNot::Waits => "it waits for its turn",
        _ => "another reason",
    }
}

impl Ruled {
    fn asks(&mut self, number: u64, is_element: bool) {
        self.asked.insert(number, is_element);
        self.highest = self.highest.max(number);
    }

    /// What the rules say, as `cotl.h` lists it.
    fn said(&mut self, output: Output) -> Value {
        let said = match output {
            Output::Keep { file, state, .. } => Said::of("keep")
                .text("file", &file)
                .with("state", Value::bytes(state.bytes())),
            Output::Call {
                number,
                run,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                self.asks(number, false);
                let said = Said::of("call").number("call", number).number("run", run);
                let said = said
                    .text("do", &action)
                    .with("with", Value::Record(args))
                    .at(&at);
                match deferred {
                    true => said.with("deferred", Value::bool(true)),
                    false => said,
                }
            }
            Output::Open {
                stream,
                run,
                fact,
                args,
                ..
            } => Said::of("open")
                .number("stream", stream)
                .number("run", run)
                .text("name", &fact)
                .with("args", Value::list(args)),
            Output::Next { number, stream, .. } => {
                self.asks(number, true);
                Said::of("next")
                    .number("call", number)
                    .number("stream", stream)
            }
            Output::Close { stream, .. } => Said::of("close").number("stream", stream),
            Output::GiveUp { number, .. } => {
                self.asked.remove(&number);
                Said::of("give_up").number("call", number)
            }
            Output::Answer {
                event,
                name,
                answer,
                missed,
                ..
            } => answered(event, &name, answer, missed),
            Output::Began {
                run,
                rule,
                event,
                goes_on,
                id,
                ..
            } => {
                let said = Said::of("began").number("run", run).rule(rule);
                let said = said.where_some("event", event).where_some("id", id);
                match goes_on {
                    true => said.with("goes_on", Value::bool(true)),
                    false => said,
                }
            }
            Output::Ended {
                run,
                rule,
                how,
                gave,
                ..
            } => {
                let said = Said::of("ended").number("run", run).rule(rule);
                match how {
                    Ended::Done => said.text("how", "done").where_some("gives", gave),
                    Ended::Failed(failure) => {
                        let said = said.text("how", "failed");
                        said.with("failure", value_of_failure(&failure))
                    }
                    Ended::Stands => said.text("how", "stands"),
                    _ => said.text("how", "stopped"),
                }
            }
            Output::ConditionFailed {
                rule,
                event,
                failure,
                ..
            } => Said::of("condition_failed")
                .rule(rule)
                .where_some("event", event)
                .with("failure", value_of_failure(&failure)),
            Output::NotSetOff {
                rule, event, why, ..
            } => {
                let said = Said::of("not_set_off").rule(rule);
                said.where_some("event", event).text("why", why_not(why))
            }
            Output::Circles { rule, elements, .. } => {
                Said::of("circles").rule(rule).with("elements", elements)
            }
            Output::Overfull { rule, most, .. } => {
                Said::of("overfull").rule(rule).number("most", most)
            }
            Output::LetGo {
                file,
                line,
                why,
                id,
                ..
            } => {
                let said = Said::of("let_go").text("file", &file);
                let said = said.where_some("line", line.map_or(Value::None, Value::Int));
                said.text("why", &why).where_some("id", id)
            }
            _ => unreachable!("an output of this version"),
        };
        said.value()
    }
}

/// A file as the host gives it.
struct Given {
    name: String,
    text: String,
    state: Option<Vec<u8>>,
}

fn given(files: &Value) -> Result<Vec<Given>, Misuse> {
    let wrong = "the files are a list of records with `name`, `text` and, where there is one, `state`, which is bytes";
    let Value::List(files) = files else {
        return Err(wrong.into());
    };
    let one = |file: &Value| {
        let Value::Record(file) = file else {
            return None;
        };
        let text = |name: &str| match file.get_str(name) {
            Some(Value::Text(text)) => Some(text.as_str().to_owned()),
            _ => None,
        };
        let state = match file.get_str("state") {
            None | Some(Value::None) => None,
            Some(Value::Bytes(state)) => Some(state.as_slice().to_vec()),
            Some(_) => return None,
        };
        Some(Given {
            name: text("name")?,
            text: text("text")?,
            state,
        })
    };
    let all: Option<Vec<_>> = files.iter().map(one).collect();
    all.ok_or_else(|| wrong.into())
}

/// Why the rules could not be made.
fn not_read(why: NotRead) -> Result<Gives, Misuse> {
    let bad = |file: &str, line: Option<u32>, message: String| {
        let failure = Failure::new(FailureCode::BadInput, message);
        let Value::Record(said) = value_of_failure(&failure) else {
            unreachable!("a failure is a record")
        };
        let said = Said(said).text("file", file);
        let said = match line {
            Some(line) => said.number("line", u64::from(line)),
            None => said,
        };
        Ok((is::FAILED, said.value()))
    };
    let message = why.to_string();
    match why {
        NotRead::Files(files) => {
            let mut all = Vec::new();
            for (name, of) in &files {
                if let Value::List(of) = findings(name, of) {
                    all.extend(of.iter().cloned());
                }
            }
            Ok((is::FINDINGS, Value::list(all)))
        }
        NotRead::State { file, .. } => bad(&file, None, message),
        NotRead::Clock { file, line, .. } => bad(&file, Some(line), message),
        _ => Err(Misuse(message)),
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_new(
    host: *const cotl_host,
    files: *const cotl_value,
    open: Option<cotl_open_fn>,
    open_user: *mut c_void,
    stop: *const cotl_stop,
    now: *const cotl_now,
    rules: *mut *mut cotl_rules,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a value, a word or NULL, a moment and places.
    unsafe {
        entry(out, || {
            place(rules, "the rules")?;
            let host = at(host, "the host")?.ready()?.clone();
            let (files, now, stop) = (seen(files, given)??, moment(now)?, word(stop));
            let sources: Vec<_> = files
                .iter()
                .map(|file| Source {
                    name: &file.name,
                    text: &file.text,
                })
                .collect();
            let mut used = OfProgram::new(open, open_user);
            let mut states = |name: &str| {
                let of = files.iter().find(|file| file.name == name);
                Ok(of.and_then(|file| file.state.clone()))
            };
            let mut setup = Setup::new(host.host.clone(), host.zone, &mut used, &mut states);
            if let Some(stop) = &stop {
                setup = setup.stop_at(stop.clone());
            }
            let made = Rules::new(&sources, setup, now);
            used.held()?;
            match made {
                Ok(made) => {
                    let ruled = Ruled {
                        rules: made,
                        sites: Sites::default(),
                        host,
                        stop,
                        asked: HashMap::new(),
                        highest: 0,
                    };
                    hand(rules, cotl_rules(Owned::new("the rules", ruled)));
                    Ok((is::DONE, Value::None))
                }
                Err(why) => not_read(why),
            }
        })
    }
}

fn listed((at, rule): (usize, &Rule)) -> Value {
    let said = Said::default().number("number", at as u64 + 1);
    let said = said.text("file", &rule.file);
    let said = said.number("line", u64::from(rule.head.line));
    let said = said.text("head", &rule.head.said);
    let said = match &rule.action {
        Some(action) => said.text("action", action),
        None => said,
    };
    let events = rule.head.events.iter().map(|event| {
        let asked = event.asked.clone().unwrap_or_default();
        let said = Said::default().text("name", &event.event);
        said.where_some("asked", asked).value()
    });
    said.with("events", Value::list(events.collect())).value()
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_list(rules: *const cotl_rules, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives rules and a place.
    unsafe {
        entry(out, || {
            at(rules, "the rules")?.0.look(|ruled| {
                let all = ruled.rules.rules().iter().enumerate().map(listed);
                (is::DONE, Value::list(all.collect()))
            })
        })
    }
}

/// The event that a host tells of.
fn occurrence(event: &Value, rules: usize) -> Result<Occurrence, Misuse> {
    let Value::Record(event) = event else {
        return Err("an event is a record with `name`".into());
    };
    let Some(Value::Text(name)) = event.get_str("name") else {
        return Err("the `name` of an event is a text".into());
    };
    let fields = match event.get_str("fields") {
        None | Some(Value::None) => Record::default(),
        Some(Value::Record(fields)) => fields.clone(),
        Some(_) => return Err("the `fields` of an event are a record".into()),
    };
    let mut came = Occurrence::new(name.as_str(), fields);
    if let Some(id) = event.get_str("id") {
        came = came.id(id.clone());
    }
    came = match event.get_str("awaited") {
        None | Some(Value::None) => came,
        Some(is @ Value::Bool(_)) => came.awaited(is.holds()),
        Some(_) => return Err("`awaited` is a bool".into()),
    };
    let number = |number: &Value| match number {
        Value::Int(number) => {
            let at = usize::try_from(*number)
                .ok()
                .filter(|at| (1..=rules).contains(at));
            at.map(|at| at - 1)
        }
        _ => None,
    };
    match event.get_str("rules") {
        None | Some(Value::None) => Ok(came),
        Some(Value::List(all)) => {
            let all: Option<Vec<_>> = all.iter().map(number).collect();
            let all = all.ok_or("`rules` are numbers that `cotl_rules_list` gives")?;
            Ok(came.for_rules(all))
        }
        Some(_) => Err("`rules` is a list of numbers".into()),
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_event(
    rules: *mut cotl_rules,
    event: *const cotl_value,
    now: *const cotl_now,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives rules, a value, a moment and a place.
    unsafe {
        entry(out, || {
            let (event, now) = (read(event)?, moment(now)?);
            at(rules, "the rules")?.0.with(|ruled| {
                let came = occurrence(&event, ruled.rules.rules().len())?;
                let is_answered = ruled.rules.event(came, now);
                let is_answered = is_answered.map_err(|no| Misuse(no.to_string()))?;
                Ok((is::DONE, Value::bool(is_answered)))
            })
        })
    }
}

/// Tells the rules something, and gives nothing back.
///
/// # Safety
///
/// `rules` is NULL or rules that were not freed, and `now` is NULL or a moment.
unsafe fn tells(
    rules: *mut cotl_rules,
    now: *const cotl_now,
    tell: impl FnOnce(&mut Ruled, Now) -> Result<(), Misuse>,
) -> c_int {
    // SAFETY: the caller says so, and nothing is written.
    unsafe {
        entry(std::ptr::null_mut(), || {
            let now = moment(now)?;
            at(rules, "the rules")?.0.with(|ruled| tell(ruled, now))?;
            Ok((is::DONE, Value::None))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_cancel(
    rules: *mut cotl_rules,
    id: *const cotl_value,
    now: *const cotl_now,
    was: *mut c_int,
) -> c_int {
    // SAFETY: C gives rules, a value, a moment and a place.
    unsafe {
        tells(rules, now, |ruled, now| {
            let waited = ruled.rules.cancel(&read(id)?, now);
            if !was.is_null() {
                was.write(c_int::from(waited));
            }
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_changed(rules: *mut cotl_rules, now: *const cotl_now) -> c_int {
    // SAFETY: C gives rules and a moment.
    unsafe {
        tells(rules, now, |ruled, now| {
            ruled.rules.facts_changed(now);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_time(rules: *mut cotl_rules, now: *const cotl_now) -> c_int {
    // SAFETY: C gives rules and a moment.
    unsafe {
        tells(rules, now, |ruled, now| {
            ruled.rules.time_passed(now);
            Ok(())
        })
    }
}

/// The run that a host starts.
fn start_of(start: &Value) -> Result<Start, Misuse> {
    let wrong =
        "a start is a record with `file`, `action` and, where they are said, `args` and `id`";
    let Value::Record(start) = start else {
        return Err(wrong.into());
    };
    let (Some(Value::Text(file)), Some(Value::Text(action))) =
        (start.get_str("file"), start.get_str("action"))
    else {
        return Err(wrong.into());
    };
    let args = match start.get_str("args") {
        None | Some(Value::None) => Record::default(),
        Some(Value::Record(args)) => args.clone(),
        Some(_) => return Err("the `args` of a start are a record".into()),
    };
    let of = Start::new(file.as_str(), action.as_str(), args);
    Ok(match start.get_str("id") {
        Some(id) => of.id(id.clone()),
        None => of,
    })
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_start(
    rules: *mut cotl_rules,
    start: *const cotl_value,
    now: *const cotl_now,
    run: *mut u64,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives rules, a value, a moment and places.
    unsafe {
        entry(out, || {
            let (start, now) = (seen(start, start_of)??, moment(now)?);
            at(rules, "the rules")?.0.with(|ruled| {
                let number = ruled.rules.start(start, now);
                let number = number.map_err(|why| Misuse(why.to_string()))?;
                if !run.is_null() {
                    run.write(number);
                }
                Ok((is::DONE, Value::None))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_stop(
    rules: *mut cotl_rules,
    run: u64,
    now: *const cotl_now,
) -> c_int {
    // SAFETY: C gives rules and a moment.
    unsafe {
        tells(rules, now, |ruled, now| {
            ruled.rules.stop(run, now);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_answer(
    rules: *mut cotl_rules,
    number: u64,
    reply: c_int,
    value: *const cotl_value,
    now: *const cotl_now,
) -> c_int {
    // SAFETY: C gives rules, a value or NULL, and a moment.
    unsafe {
        tells(rules, now, |ruled, now| {
            let value = match value.is_null() {
                true => Value::None,
                false => read(value)?,
            };
            let Some(is_element) = ruled.asked.get(&number).copied() else {
                // What was given up may be answered still, as it may be on its way.
                return match (1..=ruled.highest).contains(&number) {
                    true => Ok(()),
                    false => Err(format!("nothing was asked as {number}").into()),
                };
            };
            match (reply, is_element) {
                (is::GAVE, true) => ruled.rules.next_element(number, Ok(Some(value)), now),
                (is::ENDED, true) => ruled.rules.next_element(number, Ok(None), now),
                (is::FAILED, true) => ruled.rules.next_element(number, Err(failure(&value)?), now),
                (is::GAVE, false) => ruled.rules.call_ended(number, Ok(value), now),
                (is::FAILED, false) => ruled.rules.call_ended(number, Err(failure(&value)?), now),
                _ => return Err(format!("{reply} is no answer to what was asked").into()),
            }
            ruled.asked.remove(&number);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_next(
    rules: *mut cotl_rules,
    user: *mut c_void,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives rules and a place.
    unsafe {
        entry(out, || {
            at(rules, "the rules")?.0.work(|ruled| {
                let (host, stop) = (ruled.host.clone(), ruled.stop.clone());
                let program = Program::new(&host, &ruled.sites, user);
                let mut program = ByRule(program, stop.as_deref());
                let rules = &mut ruled.rules;
                // A state that another host kept may have a run that waits for a call of it. Here
                // no call outlasts its host, and such a run is let go. Where the rules end before
                // that, and leave it in the state, the call is not this host's to look up.
                let next = || loop {
                    let output = rules.next_output(&mut program);
                    if !matches!(output, Some(Output::Awaits { .. })) {
                        return output;
                    }
                };
                let output = match nested(next) {
                    Ok(output) => output,
                    Err(too_deep) => return Ok(Ok(fails(&too_deep))),
                };
                let output = match program.0.held(output) {
                    Ok(output) => output,
                    Err(wrong) => return Ok(Err(wrong)),
                };
                Ok(Ok(match output {
                    Some(output) => (is::DONE, ruled.said(output)),
                    None => (is::NOTHING, Value::None),
                }))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_not_kept(
    rules: *mut cotl_rules,
    file: *const c_char,
    len: usize,
) -> c_int {
    // SAFETY: C gives rules and a name, and nothing is written.
    unsafe {
        entry(std::ptr::null_mut(), || {
            let file = crate::entry::text(file, len, "the name of the file")?;
            at(rules, "the rules")?.0.with(|ruled| {
                if ruled.rules.loaded(file).is_none() {
                    return Err(format!("the rules have no file `{file}`").into());
                }
                ruled.rules.not_kept_and_refused(file);
                Ok((is::DONE, Value::None))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_wake(rules: *const cotl_rules, passed_us: *mut i64) -> c_int {
    // SAFETY: C gives rules and a place.
    unsafe {
        let wake = looked_up(None, || {
            at(rules, "the rules")?
                .0
                .look(|ruled| ruled.rules.wake_at())
        });
        if let (Some(wake), false) = (wake, passed_us.is_null()) {
            passed_us.write(wake.0);
        }
        c_int::from(wake.is_some())
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_end(
    rules: *mut cotl_rules,
    leaves_kept: c_int,
    now: *const cotl_now,
) -> c_int {
    let how = match leaves_kept != 0 {
        true => End::WaitingStand,
        false => End::All,
    };
    // SAFETY: C gives rules and a moment.
    unsafe {
        tells(rules, now, |ruled, now| {
            ruled.rules.end(how, now);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_over(rules: *const cotl_rules) -> c_int {
    // SAFETY: C gives rules.
    let is_over = looked_up(false, || unsafe {
        at(rules, "the rules")?
            .0
            .look(|ruled| ruled.rules.is_over())
    });
    c_int::from(is_over)
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_rules_free(rules: *mut cotl_rules) -> c_int {
    // SAFETY: C gives rules that it did not free, or NULL.
    unsafe {
        entry(std::ptr::null_mut(), || {
            if let Some(of) = rules.as_ref() {
                of.0.may_go()?;
                drop(Box::from_raw(rules));
            }
            Ok((is::DONE, Value::None))
        })
    }
}
