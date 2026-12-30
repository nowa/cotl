//! What a host reads and writes as text (the page Compatibility, "The Rust interface"): a
//! value from JSON and as JSON, as a file writes it and as `f"{x}"` shows it, a moment from
//! a text, as one and by its fields, and the times that a value of JSON has lost.
//!
//! JSON has no times: a time is written as its text of RFC 3339. The schema of a pack says
//! with the `format` `date-time` where a text is one, so a host that is told an event or
//! the answer of a call as JSON has the times back by it. Every host does that here, so
//! that a rule reads `event.time.hour` wherever it runs.

use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::functions::{read_json, write_json};
use crate::host::{Host, Mounted};
use crate::ops;
use crate::pack::{Event, Limits, Pack, Schema};
use crate::time::{self, Zone};
use crate::value::{Record, Time, Value};

impl Value {
    /// The value that a text of JSON is, as `json.parse` reads it: an object is a record,
    /// an array a list, and `null` is `none`. A text that is a time stays a text:
    /// [`Schema::with_times`] makes one of it.
    ///
    /// # Errors
    ///
    /// `bad_input` where the text is no JSON or has a number that the language does not
    /// hold, and `limit` where a text, the name of a member, a list or an object of it is
    /// more than `limits` let a value be. They bound each part, and not the whole: the text
    /// is read to its end first, so a program that is sent one looks at its length before.
    pub fn from_json(text: &str, limits: Limits) -> Fallible<Self> {
        read_json(text, "", &mut Work::new(None, limits))
    }

    /// The value as JSON on one line, as `json.text` writes it: a duration as its seconds,
    /// and a time as its text in this zone.
    ///
    /// # Errors
    ///
    /// `limit` where the text would be longer than `limits` let a text be. The writing ends
    /// there, so a value that holds one list many times over does not fill the memory.
    /// `wrong_kind` where it holds bytes, which JSON has not.
    pub fn to_json(&self, zone: &dyn Zone, limits: Limits) -> Fallible<String> {
        let mut work = Work::new(None, limits);
        let mut out = String::new();
        write_json(self, None, false, zone, &mut out, &mut work)?;
        work.text_fits(out.len())?;
        Ok(out)
    }

    /// The value as a file writes one, so that the text, read by [`crate::read_value`],
    /// gives the value again: `none`, a text in double quotes with its escapes, a list in
    /// square brackets, a record in braces. A time is the use of `time.parse` that gives it.
    ///
    /// It is one line, and has no character that a terminal acts on.
    ///
    /// A value that a file made may hold one list many times over, and be small in memory
    /// and longer than any memory as a text. [`Value::written_most`] is for such a one.
    #[must_use]
    pub fn written(&self) -> String {
        let mut out = String::new();
        ops::write(self, &mut out);
        out
    }

    /// The same text, where it is of no more than so many bytes, and nothing where it is
    /// longer: the writing ends there.
    pub fn written_most(&self, most: usize) -> Option<String> {
        let mut out = String::new();
        ops::write_most(self, &mut out, most).then_some(out)
    }

    /// The value as `f"{x}"` shows it, with a time in this zone: a text as it is, a number
    /// in decimal, `true` and `false`, a duration as a file writes one.
    ///
    /// # Errors
    ///
    /// `none`, a list and a record are not shown so: `not_there` and `wrong_kind`.
    pub fn shown(&self, zone: &dyn Zone) -> Fallible<String> {
        let mut out = String::new();
        ops::show(self, zone, &mut out)?;
        Ok(out)
    }
}

impl Record {
    /// The record that a text of JSON is, as [`Value::from_json`] reads it.
    ///
    /// # Errors
    ///
    /// Those of [`Value::from_json`], and `bad_input` where the text is JSON of another
    /// kind than an object.
    pub fn from_json(text: &str, limits: Limits) -> Fallible<Self> {
        match Value::from_json(text, limits)? {
            Value::Record(record) => Ok(record),
            _ => Err(Failure::by_language(
                FailureCode::BadInput,
                "the text is no object of JSON",
            )),
        }
    }

    /// The record as an object of JSON, as [`Value::to_json`] writes it.
    ///
    /// # Errors
    ///
    /// `limit` where the text would be longer than `limits` let a text be.
    pub fn to_json(&self, zone: &dyn Zone, limits: Limits) -> Fallible<String> {
        Value::Record(self.clone()).to_json(zone, limits)
    }
}

impl Time {
    /// The moment that a text of RFC 3339 says, as `2026-11-30T09:05:00+08:00`, read as
    /// `time.parse` reads it. The text says itself how far its clocks stand from UTC.
    ///
    /// # Errors
    ///
    /// `bad_input` where the text says none.
    pub fn parse(text: &str) -> Fallible<Self> {
        time::read(text.trim())
            .ok_or_else(|| Failure::by_language(FailureCode::BadInput, time::NO_TIME))
    }

    /// The moment as a text of RFC 3339 in this zone, as `time.text` writes it.
    #[must_use]
    pub fn text(self, zone: &dyn Zone) -> String {
        let mut out = String::new();
        time::write(self, zone, &mut out);
        out
    }

    /// The moment as the clocks and the calendar of this zone show it, as a file has it
    /// with `event.time.hour`.
    #[must_use]
    pub fn fields(self, zone: &dyn Zone) -> TimeFields {
        let shown = time::shown(self, zone);
        TimeFields {
            year: shown.year,
            month: shown.month,
            day: shown.day,
            hour: shown.hour,
            minute: shown.minute,
            second: shown.second,
            weekday: shown.weekday,
        }
    }
}

/// What [`Time::fields`] gives: the fields that a time has in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TimeFields {
    /// 0 to 9999.
    pub year: i64,
    /// 1 to 12.
    pub month: i64,
    /// 1 to 31.
    pub day: i64,
    /// 0 to 23.
    pub hour: i64,
    /// 0 to 59.
    pub minute: i64,
    /// 0 to 59.
    pub second: i64,
    /// 1 for Monday, and 7 for Sunday.
    pub weekday: i64,
}

impl Schema {
    /// A value that was read from JSON, with a time in the place of each text that this
    /// schema says is one, with the `format` `date-time`: in the members that it names and
    /// in the elements of a list too. A text that says no moment stays as it is.
    ///
    /// The types of the arguments that a host is handed are the language's own already, so
    /// this is for what comes from outside: the fields of an event ([`Event::with_times`]),
    /// what an action gave ([`Host::gives`]) and the value of a fact
    /// ([`Host::fact_type`]).
    #[must_use]
    pub fn with_times(&self, mut value: Value) -> Value {
        if self.has_times() {
            self.puts_times(&mut value);
        }
        value
    }

    /// Whether it says of a text in it that it is a time.
    fn has_times(&self) -> bool {
        self.is_time()
            || self.properties.iter().any(|(_, of)| of.has_times())
            || self.items.as_ref().is_some_and(|of| of.has_times())
    }

    /// Whether it says anything of a value by which that, or something in it, may be a time.
    fn may_have_times(&self) -> bool {
        self.is_time() || !self.properties.is_empty() || self.items.is_some()
    }

    /// Goes through the value and asks the schema for what stands in it: so the work is that
    /// of the value, however much more the schema names.
    fn puts_times(&self, value: &mut Value) {
        match value {
            // A text is read as `time.parse` reads it, with the space round it.
            Value::Text(text) if self.is_time() => {
                if let Some(moment) = time::read(text.as_str().trim()) {
                    *value = Value::Time(moment);
                }
            }
            Value::List(list) => {
                let items = self.items.as_ref();
                if let Some(items) = items.filter(|items| items.may_have_times()) {
                    for element in list.change() {
                        items.puts_times(element);
                    }
                }
            }
            Value::Record(record) => {
                for at in 0..record.len() {
                    let member = record.field(at);
                    let member = member.and_then(|(name, _)| self.property(name.as_str()));
                    if let Some(member) = member.filter(|member| member.may_have_times()) {
                        member.puts_times(record.value_mut(at));
                    }
                }
            }
            _ => {}
        }
    }
}

impl Event {
    /// The fields of an event that were read from JSON, with their times:
    /// [`Schema::with_times`] by what its pack says of them.
    #[must_use]
    pub fn with_times(&self, fields: Record) -> Record {
        match self.fields.with_times(Value::Record(fields)) {
            Value::Record(fields) => fields,
            _ => unreachable!("a record stays one"),
        }
    }
}

impl Pack {
    /// What an action of the pack gives, by the name of the action.
    pub fn gives(&self, action: &str) -> Option<&Schema> {
        let mut actions = self.actions.iter();
        actions.find(|of| of.name == action).map(|of| &of.gives)
    }
}

impl Host {
    /// What an action that the place mounts gives.
    pub fn gives(&self, action: &str) -> Option<&Schema> {
        match self.action(action) {
            Mounted::Here(action) => Some(&action.gives),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Place;
    use crate::time::Ahead;

    const PACK: &str = r#"{"pack": "build",
      "facts": [{"name": "build.last", "type": {"type": "string", "format": "date-time"}}],
      "actions": [{"name": "build.start", "effect": ["starts"], "gives": {"type": "array", "items":
        {"type": "object", "properties": {"at": {"type": "string", "format": "date-time"}, "of": {"type": "string"}}}}}],
      "events": [{"name": "build.done", "fields": {"type": "object", "properties": {
        "at": {"type": ["string", "null"], "format": "date-time"},
        "note": {"type": "string"},
        "steps": {"type": "array", "items": {"type": "string", "format": "date-time"}},
        "by": {"type": "object", "properties": {"since": {"type": "string", "format": "date-time"}}}}}}]}"#;

    fn host() -> Host {
        let place = r#"{"place": "p", "level": 3, "packs": ["build"]}"#;
        let place = Place::from_json(place).expect("the place");
        Host::new(place, vec![Pack::from_json(PACK).expect("the pack")]).expect("the host")
    }

    fn read(text: &str) -> Value {
        Value::from_json(text, Limits::default()).expect(text)
    }

    fn at(text: &str) -> Value {
        Value::Time(Time::parse(text).expect(text))
    }

    #[test]
    fn a_value_goes_through_json() {
        let limits = Limits::default();
        let text = r#"{"a": [1, 2.5, true, null, "é\n"], "b": {}}"#;
        assert_eq!(read(text).to_json(&Ahead(0), limits).unwrap(), text);
        let mut fields = Record::default();
        fields.set("wait".into(), Value::Duration(crate::Duration(1_500_000)));
        fields.set("at".into(), at("2026-12-27T01:00:00Z"));
        let written = fields.to_json(&Ahead(8 * 3600), limits).unwrap();
        assert_eq!(
            written,
            r#"{"wait": 1.5, "at": "2026-12-27T09:00:00+08:00"}"#
        );
        // What is no text for them, and by whom it is refused.
        for (text, code, message) in [
            ("{", FailureCode::BadInput, "the text is no JSON: "),
            ("1e999", FailureCode::BadInput, "the text is no JSON: "),
        ] {
            let failure = Value::from_json(text, limits).expect_err(text);
            assert_eq!(
                (failure.code.clone(), failure.by),
                (code, crate::By::Language)
            );
            assert!(failure.message.starts_with(message), "{}", failure.message);
        }
        let failure = Record::from_json("[1]", limits).expect_err("a list");
        assert_eq!(failure.code, FailureCode::BadInput);
        assert_eq!(failure.message, "the text is no object of JSON");
    }

    /// Ten lists that each hold the one before ten times: a text of 10^10 elements.
    #[test]
    fn what_a_value_is_written_as_is_bounded() {
        let mut value = Value::Int(1);
        for _ in 0..10 {
            value = Value::list(vec![value; 10]);
        }
        let limits = Limits {
            text: 1000,
            ..Limits::default()
        };
        let failure = value.to_json(&Ahead(0), limits).expect_err("too long");
        assert_eq!(failure.code, FailureCode::Limit);
        // The bound is the length of the whole, with the brackets that end it.
        for (most, fits) in [(6, true), (5, false)] {
            let limits = Limits {
                text: most,
                ..Limits::default()
            };
            let written =
                Value::list(vec![Value::Int(1), Value::Int(2)]).to_json(&Ahead(0), limits);
            assert_eq!(written.is_ok(), fits, "{most}: {written:?}");
        }
        // So is what is read.
        let failure = Value::from_json(r#"["123456"]"#, Limits { text: 5, ..limits });
        assert_eq!(failure.expect_err("too long").code, FailureCode::Limit);
    }

    /// A name of a member is a text of the value as any other.
    #[test]
    fn the_name_of_a_member_is_held_to_the_limit_of_a_text() {
        let limits = Limits {
            text: 5,
            ..Limits::default()
        };
        for (text, fits) in [(r#"{"12345": 1}"#, true), (r#"[{"123456": 1}]"#, false)] {
            let read = Value::from_json(text, limits);
            assert_eq!(read.is_ok(), fits, "{text}");
            if let Err(failure) = read {
                assert_eq!(failure.code, FailureCode::Limit);
            }
        }
    }

    /// The times of a value are looked for by what stands in it. Each level of a schema was
    /// gone through anew for each element, which took minutes for a schema as this one.
    #[test]
    fn times_are_put_in_in_time_in_proportion_to_the_value() {
        use std::fmt::Write as _;
        const LEVELS: usize = 16;
        let mut members = String::new();
        for at in 0..2_000 {
            let _ = write!(members, r#""m{at}": {{"type": "string"}}, "#);
        }
        let moment = r#""at": {"type": "string", "format": "date-time"}"#;
        let mut schema = format!(r#"{{"type": "object", "properties": {{{members}{moment}}}}}"#);
        let mut value = String::from(r#"{"at": "2026-12-27T01:00:00Z"}"#);
        for _ in 0..LEVELS {
            let items = format!(r#"{{"type": "array", "items": {schema}}}"#);
            schema = format!(r#"{{"type": "object", "properties": {{"in": {items}}}}}"#);
            value = format!(r#"{{"in": [{value}]}}"#);
        }
        let pack = format!(
            r#"{{"pack": "p", "actions": [{{"name": "p.a", "effect": [], "gives": {{"type": "array", "items": {schema}}}}}]}}"#
        );
        let pack = Pack::from_json(&pack).expect("the pack");
        let gives = pack.gives("p.a").expect("it gives a list");
        let all = Value::list(vec![read(&value); 40_000]);
        let began = std::time::Instant::now();
        let Value::List(all) = gives.with_times(all) else {
            panic!("a list stays one");
        };
        assert!(began.elapsed() < std::time::Duration::from_secs(20));
        assert_eq!(all.len(), 40_000);
        for one in [all.iter().next(), all.iter().last()] {
            let mut one = one.expect("there are many").clone();
            for _ in 0..LEVELS {
                let Value::Record(of) = &one else {
                    panic!("a level is a record")
                };
                let Some(Value::List(of)) = of.get_str("in") else {
                    panic!("one with a list")
                };
                one = of.get(0).expect("one stands in it");
            }
            let Value::Record(of) = &one else {
                panic!("the last is a record")
            };
            assert!(
                of.get_str("at")
                    .expect("it")
                    .equals(&at("2026-12-27T01:00:00Z"))
            );
        }
    }

    #[test]
    fn a_moment_goes_through_its_text() {
        let moment = Time::parse(" 2026-11-30T09:05:00.25+08:00\n").unwrap();
        assert_eq!(moment.text(&Ahead(0)), "2026-11-30T01:05:00.25Z");
        for text in ["", "2026-11-30", "2026-11-30T09:05:00"] {
            let failure = Time::parse(text).expect_err(text);
            assert_eq!(failure.code, FailureCode::BadInput);
            assert!(failure.message.contains("RFC 3339"), "{}", failure.message);
        }
    }

    #[test]
    fn a_text_is_a_time_where_the_pack_says_so() {
        let host = host();
        let event = host.event_named("build.done").expect("the event");
        let text = r#"{"at": "2026-12-27T01:00:00Z", "note": "2026-12-27T01:00:00Z",
          "steps": [" 2026-12-27T01:00:01Z\n", "soon", 3], "by": {"since": "2026-12-27T01:00:02Z"},
          "more": "2026-12-27T01:00:00Z"}"#;
        let fields = Record::from_json(text, Limits::default()).unwrap();
        let fields = event.with_times(fields);
        let is = |name: &str, value: &Value| {
            let found = fields.get_str(name).expect(name);
            assert!(found.equals(value), "{name}: {found:?}");
        };
        is("at", &at("2026-12-27T01:00:00Z"));
        // A text that the pack does not call a time, and one that it does not name.
        is("note", &Value::text("2026-12-27T01:00:00Z"));
        is("more", &Value::text("2026-12-27T01:00:00Z"));
        // What says no moment stays as it is.
        let steps = [
            at("2026-12-27T01:00:01Z"),
            Value::text("soon"),
            Value::Int(3),
        ];
        is("steps", &Value::list(steps.to_vec()));
        let mut by = Record::default();
        by.set("since".into(), at("2026-12-27T01:00:02Z"));
        is("by", &Value::Record(by));
        // None at all, and a value of another type.
        let of = |text: &str| event.with_times(Record::from_json(text, Limits::default()).unwrap());
        assert!(
            of(r#"{"at": null}"#)
                .get_str("at")
                .unwrap()
                .equals(&Value::None)
        );
        assert!(of("{}").is_empty());
        // A text that stands where the pack says a record or a list with times.
        for text in [
            r#"{"by": "2026-12-27T01:00:00Z"}"#,
            r#"{"steps": "2026-12-27T01:00:00Z"}"#,
        ] {
            let fields = of(text);
            let (_, value) = fields.iter().next().expect(text);
            assert!(value.equals(&Value::text("2026-12-27T01:00:00Z")), "{text}");
        }

        // What an action gives, and what a fact is.
        let gives = host.gives("build.start").expect("the action");
        let gave = gives.with_times(read(r#"[{"at": "2026-12-27T01:00:00Z", "of": "a"}]"#));
        let Value::List(gave) = &gave else {
            panic!("{gave:?}");
        };
        let Some(Value::Record(first)) = gave.get(0) else {
            panic!("{gave:?}");
        };
        let moment = first.get_str("at").expect("the time");
        assert!(moment.equals(&at("2026-12-27T01:00:00Z")), "{moment:?}");
        assert_eq!(host.packs()[0].gives("build.start"), Some(gives));
        assert!(host.gives("build.stop").is_none() && host.gives("build.last").is_none());
        let last = host.fact_type("build.last").expect("the fact");
        let last = last.with_times(Value::text("2026-12-27T01:00:00Z"));
        assert!(last.equals(&at("2026-12-27T01:00:00Z")));
    }

    /// A value that another holds too is not changed there.
    #[test]
    fn a_value_with_another_holder_stays_as_it_is_there() {
        let host = host();
        let gives = host.gives("build.start").expect("the action");
        let given = read(r#"[{"at": "2026-12-27T01:00:00Z"}]"#);
        let kept = given.clone();
        let made = gives.with_times(given);
        assert!(!made.equals(&kept));
        assert!(kept.equals(&read(r#"[{"at": "2026-12-27T01:00:00Z"}]"#)));
    }
}
