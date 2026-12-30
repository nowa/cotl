//! What is kept of a file: its kept values, and its runs that wait for a time or for a
//! call that outlasts the host (RFC 0019, "State" and "The rules in a program of one's
//! own").
//!
//! A state is written with two numbers, one for the form of the kept values and one
//! for that of the runs. The kept values are a person's, and every version reads those
//! that a version before it wrote. A run is of the moment: one in another form is let
//! go, and the kept values beside it stay. So does the count of the tickets, since no
//! two calls may have the same.

use std::fmt;

use cotl_core::tools::{kept_size, same, write_sent};
use cotl_core::{Failure, FailureCode, Fallible, Record, Sent, Value};

/// The form in which the kept values are written. A version that writes another still
/// reads this one.
const KEPT: u32 = 0;
/// What the form has more where the count of the tickets stands before the kept values. A
/// state that never gave one is written without it, as every version reads it.
const WITH_TICKETS: u32 = 1;
/// What the form has more where a kept value holds bytes, which no version before 0.2
/// reads. It would take the state for none, and says so that a later version wrote it.
const WITH_BYTES: u32 = 2;
/// The last form that this version reads.
const KEPT_MOST: u32 = KEPT + WITH_TICKETS + WITH_BYTES;
/// The form in which the runs are written.
const RUNS: u32 = 1;
/// The form of runs that hold bytes: a version before 0.2 lets them go.
const RUNS_WITH_BYTES: u32 = 2;
/// What a state begins with, before the two numbers.
const MARK: &str = "cotl state ";

/// The tickets that a state has given: the time of the first, in microseconds, and how
/// many there were. They are in the state for as long as it is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Tickets {
    since: i64,
    given: i64,
}

impl Tickets {
    fn written(self) -> Record {
        let mut record = Record::default();
        record.set("since".into(), Value::Int(self.since));
        record.set("given".into(), Value::Int(self.given));
        record
    }

    fn read(record: &Record) -> Option<Self> {
        let (Some(Value::Int(since)), Some(Value::Int(given))) =
            (record.get_str("since"), record.get_str("given"))
        else {
            return None;
        };
        let (since, given) = (*since, *given);
        // A state holds the count from its first ticket on.
        (1..=i64::MAX)
            .contains(&given)
            .then_some(Self { since, given })
    }

    /// The ticket with this number, of the file with this name.
    fn named(self, file: &str, number: i64) -> String {
        format!("{file}:{}:{number}", self.since)
    }

    /// Whether this is a ticket that was given, letter by letter as it was.
    fn has_given(self, file: &str, ticket: &str) -> bool {
        let number = ticket.rsplit(':').next();
        let number = number.and_then(|number| number.parse::<i64>().ok());
        number.is_some_and(|number| {
            (1..=self.given).contains(&number) && ticket == self.named(file, number)
        })
    }
}

/// A state to keep, for one file of cotl: its kept values and its runs that wait. It
/// is written out where [`State::bytes`] is asked for, so a host that has another state
/// of the same file before it kept this one need not write this one.
#[derive(Clone, Debug)]
pub struct State {
    tickets: Option<Tickets>,
    values: Record,
    runs: Vec<Value>,
}

/// Why a state is not read. The host does not start with nothing in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unread {
    /// The kept values are in a form of a later version, by its number.
    Later(u32),
    /// It is no state, or not all of one.
    NoState,
    /// The host has one and could not read it, for the reason that it gave.
    ByTheHost(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Later(form) => write!(
                f,
                "the kept values are in the form {form} of a later version, and this version reads the forms up to {KEPT_MOST}"
            ),
            Self::NoState => f.write_str("it is no state, or not all of one"),
            Self::ByTheHost(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Unread {}

impl State {
    /// Whether nothing is kept: a host may take away what it has of the file. A state
    /// that gave a ticket once holds the count of them, and is never empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tickets.is_none() && self.values.is_empty() && self.runs.is_empty()
    }

    /// The kept values of the file that were set, by their names. One that no run has set is
    /// not among them: it is what its `keep` says.
    #[must_use]
    pub const fn values(&self) -> &Record {
        &self.values
    }

    /// The state written out, which the `states` of [`crate::Setup::new`] give again.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        // Whether there are bytes in it is known once it is written. Either form is one digit.
        let mut bytes = format!("{MARK}{KEPT} {RUNS}\n").into_bytes();
        let (of_kept, of_runs) = (MARK.len(), MARK.len() + 2);
        if let Some(tickets) = self.tickets {
            write_sent(&Value::Record(tickets.written()), &mut bytes);
            bytes[of_kept] += WITH_TICKETS as u8;
        }
        if write_sent(&Value::Record(self.values.clone()), &mut bytes) {
            bytes[of_kept] += WITH_BYTES as u8;
        }
        if write_sent(&Value::list(self.runs.clone()), &mut bytes) {
            bytes[of_runs] += (RUNS_WITH_BYTES - RUNS) as u8;
        }
        bytes
    }

    /// Reads the bytes of a state, as the rules read what the host gives them. Runs in a form
    /// of another version are not among those of the state.
    ///
    /// # Errors
    ///
    /// The bytes are no state, or the kept values are in a form of a later version.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Unread> {
        let StateRead {
            tickets,
            values,
            runs,
        } = Self::read(bytes)?;
        Ok(Self {
            tickets,
            values,
            runs: runs.unwrap_or_default(),
        })
    }

    /// The state as a record, for a host that writes it among values of its own: the kept
    /// values in `values`, and beside them in `waiting` the runs that wait and the count of
    /// the tickets, where there are some. What stands in `waiting` is for
    /// [`State::from_record`] alone, and another from one version to the next.
    #[must_use]
    pub fn to_record(&self) -> Record {
        let mut record = Record::default();
        record.set("values".into(), Value::Record(self.values.clone()));
        if self.tickets.is_some() || !self.runs.is_empty() {
            let mut waiting = Record::default();
            waiting.set("form".into(), Value::Int(i64::from(RUNS)));
            if let Some(tickets) = self.tickets {
                waiting.set("tickets".into(), Value::Record(tickets.written()));
            }
            waiting.set("runs".into(), Value::list(self.runs.clone()));
            record.set("waiting".into(), Value::Record(waiting));
        }
        record
    }

    /// The state that [`State::to_record`] made a record of: without the runs where they are
    /// in a form of another version. `None` where the record is of no state.
    #[must_use]
    pub fn from_record(record: &Record) -> Option<Self> {
        let Some(Value::Record(values)) = record.get_str("values") else {
            return None;
        };
        let mut state = Self {
            tickets: None,
            values: values.clone(),
            runs: Vec::new(),
        };
        let Some(waiting) = record.get_str("waiting") else {
            return Some(state);
        };
        let Value::Record(waiting) = waiting else {
            return None;
        };
        if let Some(tickets) = waiting.get_str("tickets") {
            let Value::Record(tickets) = tickets else {
                return None;
            };
            state.tickets = Some(Tickets::read(tickets)?);
        }
        let (Some(Value::Int(form)), Some(Value::List(runs))) =
            (waiting.get_str("form"), waiting.get_str("runs"))
        else {
            return None;
        };
        if *form == i64::from(RUNS) {
            state.runs = runs.iter().cloned().collect();
        }
        Some(state)
    }

    /// The state at a host that knows the files under other names: `name` gives the one of a
    /// file, or `None` where it has the same. A run goes on only where the files that it uses
    /// have the names and the texts with which it was kept.
    #[must_use]
    pub fn renamed(mut self, name: impl Fn(&str) -> Option<String>) -> Self {
        let own = |run: &Value| {
            let Value::Record(run) = run else {
                return run.clone();
            };
            let mut run = run.clone();
            if let Some(Value::List(files)) = run.get_str("files") {
                let mut files: Vec<(String, Value)> = files
                    .iter()
                    .filter_map(|file| {
                        let Value::Record(file) = file else {
                            return None;
                        };
                        let Some(Value::Text(known)) = file.get_str("file") else {
                            return None;
                        };
                        let known = name(known.as_str()).unwrap_or(known.as_str().to_owned());
                        let mut file = file.clone();
                        file.set("file".into(), Value::text(&known));
                        Some((known, Value::Record(file)))
                    })
                    .collect();
                // They stand in the order of their names.
                files.sort_by(|(one, _), (other, _)| one.cmp(other));
                let files = files.into_iter().map(|(_, file)| file);
                run.set("files".into(), Value::list(files.collect()));
            }
            Value::Record(run)
        };
        self.runs = self.runs.iter().map(own).collect();
        self
    }

    /// Reads what [`State::bytes`] of this version or of one before it wrote.
    pub(crate) fn read(bytes: &[u8]) -> Result<StateRead, Unread> {
        let end = bytes.iter().position(|byte| *byte == b'\n');
        let end = end.ok_or(Unread::NoState)?;
        let forms = std::str::from_utf8(&bytes[..end]).ok();
        let forms = forms.and_then(|line| line.strip_prefix(MARK)?.split_once(' '));
        let (kept, runs) = forms.ok_or(Unread::NoState)?;
        let form = |text: &str| text.parse::<u32>().map_err(|_| Unread::NoState);
        let (kept, runs) = (form(kept)?, form(runs)?);
        if kept > KEPT_MOST {
            return Err(Unread::Later(kept));
        }
        let mut rest = &bytes[end + 1..];
        let mut tickets = None;
        if kept & WITH_TICKETS != 0 {
            let read = Sent::read(&mut rest).map(Sent::into_value);
            let Some(Value::Record(read)) = read else {
                return Err(Unread::NoState);
            };
            tickets = Some(Tickets::read(&read).ok_or(Unread::NoState)?);
        }
        let Some(Value::Record(values)) = Sent::read(&mut rest).map(Sent::into_value) else {
            return Err(Unread::NoState);
        };
        if ![RUNS, RUNS_WITH_BYTES].contains(&runs) {
            return Ok(StateRead {
                tickets,
                values,
                runs: None,
            });
        }
        let read = Sent::read(&mut rest).filter(|_| rest.is_empty());
        let Some(Value::List(runs)) = read.map(Sent::into_value) else {
            return Err(Unread::NoState);
        };
        Ok(StateRead {
            tickets,
            values,
            runs: Some(runs.iter().cloned().collect()),
        })
    }
}

/// A state as it was read. The runs are `None` where their form is another.
#[derive(Debug)]
pub(crate) struct StateRead {
    pub(crate) tickets: Option<Tickets>,
    pub(crate) values: Record,
    pub(crate) runs: Option<Vec<Value>>,
}

/// What is kept of one file while the rules run, held to what the place keeps for a
/// file (RFC 0017, "The language: limits").
#[derive(Debug, Default)]
pub(crate) struct Kept {
    /// The tickets that were given, once there was one.
    tickets: Option<Tickets>,
    /// The kept values that were set, in the order in which they first were, each with
    /// what it counts as.
    values: Vec<(String, Value, u64)>,
    /// The runs that wait, each under its number, with what it counts as.
    runs: Vec<(u64, Value, u64)>,
    /// Whether the host has not been given what is kept now.
    pub(crate) changed: bool,
    /// Whether a run set a value to something else, of which the waits are not told yet.
    pub(crate) set_anew: bool,
    /// Whether the host said that it could not keep the last state.
    pub(crate) failed: bool,
}

impl Kept {
    fn counts_as(&self) -> u64 {
        let values = self.values.iter().map(|(_, _, size)| size);
        let runs = self.runs.iter().map(|(_, _, size)| size);
        values
            .chain(runs)
            .fold(0, |all, size| all.saturating_add(*size))
    }

    /// Takes the count of the tickets and the kept values that were read. A value under a
    /// name that no `keep` of the file has any more is let go.
    pub(crate) fn takes(&mut self, tickets: Option<Tickets>, values: &Record, keeps: &[&str]) {
        self.tickets = tickets;
        for (name, value) in values.iter() {
            let name = name.as_str();
            if keeps.contains(&name) {
                // A value that is more than the place keeps by now counts as what it is.
                let size = kept_size(value, u64::MAX).unwrap_or(u64::MAX);
                let size = (name.len() as u64).saturating_add(size);
                self.values.push((name.to_owned(), value.clone(), size));
            } else {
                self.changed = true;
            }
        }
    }

    /// What is wrong with the ticket of a run that was read: the state gave no such one,
    /// or a run that was taken up before this one has it. No two calls have the same.
    pub(crate) fn refuses_ticket(&self, file: &str, ticket: &str) -> Option<&'static str> {
        let was_given = |tickets: Tickets| tickets.has_given(file, ticket);
        if !self.tickets.is_some_and(was_given) {
            return Some("its state gave no such ticket");
        }
        let has_it = |(_, run, _): &(u64, Value, u64)| match run {
            Value::Record(run) => {
                matches!(run.get_str("ticket"), Some(Value::Text(of)) if of.as_str() == ticket)
            }
            _ => false,
        };
        let taken = self.runs.iter().any(has_it);
        taken.then_some("another run of its state has the same ticket")
    }

    /// The state as it is now.
    pub(crate) fn state(&self) -> State {
        let mut values = Record::default();
        for (name, value, _) in &self.values {
            values.set(name.as_str().into(), value.clone());
        }
        let runs = self.runs.iter().map(|(_, run, _)| run.clone());
        State {
            tickets: self.tickets,
            values,
            runs: runs.collect(),
        }
    }

    pub(crate) fn value(&self, name: &str) -> Option<Value> {
        let found = self.values.iter().find(|(of, _, _)| of == name);
        found.map(|(_, value, _)| value.clone())
    }

    /// What the value under a name counts as, without its name, where that is more
    /// than the place keeps for a file.
    pub(crate) fn past(&self, name: &str, most: u64) -> Option<u64> {
        let (_, _, size) = self.values.iter().find(|(of, _, _)| of == name)?;
        let size = size.saturating_sub(name.len() as u64);
        (size > most).then_some(size)
    }

    /// A `set` of a kept value, whose JSON has `size` bytes. What would make the state
    /// more than the place keeps is refused, and what makes it less never is.
    pub(crate) fn set(&mut self, name: &str, value: Value, size: u64, most: u64) -> Fallible<()> {
        let size = (name.len() as u64).saturating_add(size);
        let at = self.values.iter().position(|(of, _, _)| of == name);
        let before = at.map_or(0, |at| self.values[at].2);
        let others = self.counts_as().saturating_sub(before);
        if size > before && others.saturating_add(size) > most {
            let message = format!(
                "with this `{name}` what is kept for the file would be more than the {most} bytes that the place keeps for a file"
            );
            return Err(Failure::of_limit("kept", most, message));
        }
        match at {
            // What is set to what it was has not changed.
            Some(at) if self.values[at].2 == size && same(&self.values[at].1, &value) => {
                return Ok(());
            }
            Some(at) => (self.values[at].1, self.values[at].2) = (value, size),
            None => self.values.push((name.to_owned(), value, size)),
        }
        self.changed = true;
        self.set_anew = true;
        Ok(())
    }

    /// A run waits for a call that outlasts the host, and is kept under its number with
    /// the ticket of the call, which this gives: the name of the file, the time at which
    /// its state gave the first, and the number of this one. The last two are whole
    /// numbers, so no two files make the same of their names.
    ///
    /// Where the run is refused, as by [`Kept::waits`], no ticket was given, and so it is
    /// where the count is at its end.
    pub(crate) fn waits_for_a_call(
        &mut self,
        id: u64,
        file: &str,
        now: i64,
        run: impl FnOnce(&str) -> Value,
        most: u64,
    ) -> Fallible<String> {
        let mut tickets = self.tickets.unwrap_or(Tickets {
            since: now,
            given: 0,
        });
        let Some(number) = tickets.given.checked_add(1) else {
            let message = "the state of the file has given every name of a call that there is";
            return Err(Failure::new(FailureCode::Limit, message));
        };
        tickets.given = number;
        let ticket = tickets.named(file, number);
        self.waits(id, run(&ticket), most)?;
        self.tickets = Some(tickets);
        Ok(ticket)
    }

    /// A run waits, and is kept under its number. One that would make the
    /// state more than the place keeps is refused.
    pub(crate) fn waits(&mut self, id: u64, run: Value, most: u64) -> Fallible<()> {
        let all = self.counts_as();
        let size = kept_size(&run, most).filter(|size| all.saturating_add(*size) <= most);
        let Some(size) = size else {
            let message = format!(
                "with this run that waits, what is kept for the file would be more than the {most} bytes that the place keeps for a file"
            );
            return Err(Failure::of_limit("kept", most, message));
        };
        self.runs.push((id, run, size));
        self.changed = true;
        Ok(())
    }

    /// Takes a run that was read, unless the state is more with it than the place keeps
    /// by now. The state that the host has holds it already.
    pub(crate) fn takes_run(&mut self, id: u64, run: &Value, most: u64) -> bool {
        let all = self.counts_as();
        let size = kept_size(run, most).filter(|size| all.saturating_add(*size) <= most);
        self.runs.extend(size.map(|size| (id, run.clone(), size)));
        size.is_some()
    }

    /// A run waits no longer where it was kept.
    pub(crate) fn goes_on(&mut self, id: u64) {
        let before = self.runs.len();
        self.runs.retain(|(of, _, _)| *of != id);
        self.changed |= self.runs.len() != before;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::{By, FailureCode};

    fn set(kept: &mut Kept, name: &str, value: Value, most: u64) -> Fallible<()> {
        let size = kept_size(&value, u64::MAX).expect("a size");
        kept.set(name, value, size, most)
    }

    /// What is kept as a host has it that starts again.
    fn again(kept: &Kept, keeps: &[&str]) -> Kept {
        let values = State::read(&kept.state().bytes()).expect("a state").values;
        let mut again = Kept::default();
        again.takes(None, &values, keeps);
        again
    }

    fn texts(second: usize) -> Value {
        Value::list(vec![
            Value::text("x".repeat(30)),
            Value::text("y".repeat(second)),
        ])
    }

    #[test]
    fn a_value_past_what_the_place_keeps_is_counted_and_made_smaller() {
        let mut kept = Kept::default();
        set(&mut kept, "log", texts(30), 1 << 20).expect("kept");
        // A place that keeps 40 bytes has the 68 of the list, with the 3 of its name, as
        // what they are.
        let mut kept = again(&kept, &["log"]);
        assert_eq!(kept.past("log", 40), Some(68));
        assert_eq!(kept.past("other", 40), None);
        // One that is no larger is taken, though it is more than the place keeps; a
        // larger one is not.
        assert!(set(&mut kept, "log", texts(20), 40).is_ok());
        assert_eq!(kept.past("log", 40), Some(58));
        let refused = set(&mut kept, "log", texts(21), 40).expect_err("refused");
        assert_eq!(refused.code, FailureCode::Limit);
        // It is a limit of the place, whoever counts it.
        assert_eq!(refused.by, By::Language);
        let about = refused.about.as_ref().expect("the parts").to_json();
        assert_eq!(about, r#"{"name": "kept", "most": 40}"#);
        // Once it is within what the place keeps, it is past nothing.
        assert!(set(&mut kept, "log", Value::text("z"), 40).is_ok());
        assert_eq!(kept.past("log", 40), None);
    }

    /// What is set to what it was does not make the host write the state once more, whatever
    /// the two values share with themselves or with each other.
    #[test]
    fn what_is_set_to_what_it_was_has_not_changed() {
        let row = |turns: Value| {
            let mut row = Record::default();
            row.set("state".into(), Value::text("waits"));
            row.set("turns".into(), turns);
            Value::Record(row)
        };
        let table = |rows: [(&str, Value); 2]| {
            let mut table = Record::default();
            for (name, row) in rows {
                table.set(name.into(), row);
            }
            Value::Record(table)
        };
        let one = row(Value::Int(1));
        let was = table([("a", one.clone()), ("b", one.clone())]);
        let mut kept = Kept::default();
        set(&mut kept, "table", was.clone(), 1 << 20).expect("kept");
        let mut changes = |value: Value| {
            kept.changed = false;
            set(&mut kept, "table", value, 1 << 20).expect("kept");
            kept.changed
        };
        assert!(!changes(was.clone()));
        assert!(!changes(table([
            ("a", one.clone()),
            ("b", row(Value::Int(1)))
        ])));
        assert!(!changes(table([
            ("a", row(Value::Int(1))),
            ("b", row(Value::Int(1)))
        ])));
        // Of the same size in JSON, each time.
        assert!(changes(table([
            ("a", one.clone()),
            ("b", row(Value::Int(2)))
        ])));
        assert!(changes(was.clone()));
        assert!(changes(table([("b", one.clone()), ("a", one)])));
        assert!(changes(was));
        let of = |value: Value| table([("a", row(value)), ("b", Value::None)]);
        assert!(changes(of(Value::None)));
        assert!(changes(of(Value::bool(true))));
        assert!(!changes(of(Value::bool(true))));
    }

    #[test]
    fn a_value_that_holds_one_thing_many_times_over_is_counted_to_a_number() {
        // A list that holds a list twice, sixty times over: a few hundred bytes as it is
        // written out, and 8 EB of JSON. No run comes to such a value within its place:
        // the state is made by hand.
        let mut value = Value::text("x");
        for _ in 0..60 {
            value = Value::list(vec![value.clone(), value]);
        }
        let mut kept = Kept::default();
        kept.set("log", value, 1, 40).expect("kept");
        assert!(kept.state().bytes().len() < 2000);
        // It counts as what it is, 7 bytes for each `"x"` with what stands around it and
        // 4 less, and is counted by going through sixty lists and no more.
        let mut kept = again(&kept, &["log"]);
        assert_eq!(kept.past("log", 40), Some(7 * (1 << 60) - 4));
        assert!(set(&mut kept, "log", Value::text("z".repeat(50)), 40).is_ok());
        assert_eq!(kept.past("log", 40), Some(52));
    }

    #[test]
    fn what_is_kept_for_a_file_is_held_to_the_place() {
        let mut kept = Kept::default();
        set(&mut kept, "a", Value::text("x".repeat(10)), 30).expect("kept");
        set(&mut kept, "b", Value::text("y".repeat(10)), 30).expect("kept");
        // 13 and 13 are kept: more than 4 beside them is refused, and what was kept stays.
        let refused = set(&mut kept, "a", Value::text("x".repeat(20)), 30);
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        assert_eq!(kept.values[0].2, 13);
        // What makes the kept values less is taken.
        set(&mut kept, "a", Value::text(""), 30).expect("kept");
        set(&mut kept, "b", Value::text("y".repeat(20)), 30).expect("kept");
    }

    #[test]
    fn a_run_that_waits_counts_toward_the_same_limit() {
        // The text counts as 2 and what is in it.
        let run = |long: usize| Value::text("r".repeat(long));
        let mut kept = Kept::default();
        set(&mut kept, "a", Value::Int(1), 40).expect("kept");
        kept.waits(1, run(20), 40).expect("kept");
        let refused = kept.waits(2, run(15), 40);
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        kept.waits(2, run(14), 40).expect("kept");
        let refused = set(&mut kept, "a", Value::Int(10), 40);
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        kept.goes_on(1);
        set(&mut kept, "a", Value::Int(10), 40).expect("kept");
        assert_eq!(kept.state().runs.len(), 1);
    }
}
