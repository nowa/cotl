//! The recording of a host of rules (RFC 0019, "Recording"): all that its rules go by, in
//! the order in which they had it, as lines that `cotl try --events` plays.
//!
//! The rules are told one thing after another, and work each through before the next. So a
//! play has only to tell them the same things with the same times, and to say the same of
//! the facts, the clock and the zone in between. What was read while something was worked
//! through stands before the line of it, since the play is to know it by then; and what was
//! read after the rules asked for a call or a stream stands behind that line. A line is
//! therefore held back until the first thing that comes of it, or until the host goes on.
//!
//! Two moments are never the same, but for an answer that is there at once: that has the
//! moment of what asked for it, by which a play gives it at once as well.

use crate::tables::HashMap;
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::ops::Bound;
use std::rc::Rc;

use cotl_core::{Failure, Fallible, Record, Time, Value, Zone};

use crate::recording::{LINE, Line, Sheet, SourceFile, alike, failed, written};
use crate::told;

/// The form of such a recording.
const FORMAT: i64 = 1;
/// The most bytes that a recording of a host of rules has.
pub const RECORDING: u64 = LINE as u64;
/// The same, as the length of a text.
const MOST: usize = LINE;
/// The bytes that are left for the line which says that the recording ends there.
const ROOM: usize = 256;
/// How far the clock of the wall is from the steady one before it counts as set, in
/// microseconds.
const APART: i64 = 1000;

/// The zone of a play: how far it is ahead of UTC from each of these moments on, in their
/// order, up to the next of them.
#[derive(Debug)]
pub struct Zones(RefCell<Vec<(Time, i32)>>);

impl Zones {
    /// The zone is so many seconds ahead of UTC at every moment.
    #[must_use]
    pub fn new(ahead: i32) -> Self {
        Self(RefCell::new(vec![(Time::FIRST, ahead)]))
    }

    /// The zone is another from this moment on, up to the next one of which it was said.
    pub fn is(&self, from: Time, ahead: i32) {
        let mut all = self.0.borrow_mut();
        let at = all.partition_point(|(of, _)| *of < from);
        if all.get(at).is_some_and(|(of, _)| *of == from) {
            all[at].1 = ahead;
        } else {
            all.insert(at, (from, ahead));
        }
    }

    /// The zone is another from this moment on, whatever was said of a later one.
    pub fn is_from_here(&self, now: Time, ahead: i32) {
        self.0.borrow_mut().retain(|(of, _)| *of <= now);
        self.is(now, ahead);
    }
}

impl Zone for Zones {
    fn ahead(&self, at: Time) -> i32 {
        let all = self.0.borrow();
        let until = all.partition_point(|(of, _)| *of <= at);
        all[until.saturating_sub(1)].1
    }
}

/// The zone of the host, with what a play of the recording is told of it.
#[derive(Debug)]
pub(crate) struct Noted<Z> {
    zone: Z,
    /// Nothing where nothing is recorded.
    told: Option<RefCell<Told>>,
}

#[derive(Debug)]
struct Told {
    /// What a play knows by the lines so far.
    knows: Zones,
    /// What was looked up since the last line.
    asked: BTreeMap<Time, i32>,
    /// What stands in no line yet.
    news: Vec<(Time, i32)>,
}

impl<Z: Zone> Noted<Z> {
    pub(crate) fn new(zone: Z, records: bool, now: Time) -> Self {
        let told = records.then(|| {
            RefCell::new(Told {
                knows: Zones::new(zone.ahead(now)),
                asked: BTreeMap::new(),
                news: Vec::new(),
            })
        });
        Self { zone, told }
    }
}

impl<Z: Zone> Zone for Noted<Z> {
    fn ahead(&self, at: Time) -> i32 {
        let ahead = self.zone.ahead(at);
        if let Some(told) = &self.told {
            told.borrow_mut().was_asked(at, ahead);
        }
        ahead
    }
}

impl Told {
    fn was_asked(&mut self, at: Time, ahead: i32) {
        self.asked.insert(at, ahead);
        let knew = self.knows.ahead(at);
        if knew == ahead {
            return;
        }
        // A play knows all of it before the first of these is asked, so what is said now
        // is not to change what was asked before: the next of them has what it had.
        let next = self
            .asked
            .range((Bound::Excluded(at), Bound::Unbounded))
            .next();
        let next = next.map(|(of, is)| (*of, *is));
        for (of, is) in [Some((at, ahead)), next].into_iter().flatten() {
            if self.knows.ahead(of) != is {
                self.knows.is(of, is);
                self.news.push((of, is));
            }
        }
    }
}

/// What came to the rules, of which they are told with a time of its own or at once with
/// what they asked.
pub(crate) enum Came<'a> {
    Event {
        name: &'a str,
        fields: &'a Record,
        /// What the watches ask for that it is of, with `none` for one that asks for
        /// nothing. `None` where each of them asks for nothing.
        asks: Option<Vec<Value>>,
        /// Whether it is for the rules alone that ask for all of these and for nothing else.
        just: bool,
        /// Whether it takes an answer, and none is awaited.
        unawaited: bool,
        /// What the source calls it, where it awaits an answer.
        id: Option<&'a Value>,
    },
    /// The answer to the event that the source calls this is not needed any more.
    Cancel(&'a Value),
    /// A call ended. `holds` says that the host holds something for its run.
    Ended {
        number: u64,
        how: &'a Fallible<Value>,
        holds: bool,
    },
    /// The next element of a stream, or its end.
    Next {
        stream: u64,
        next: &'a Fallible<Option<Value>>,
    },
    /// The time alone.
    Time,
    /// The rules look again at what they wait for.
    Look,
    /// The host ends, in this way.
    End(&'static str),
}

/// The line of something that is worked through still.
struct Held {
    line: Line,
    /// Whether it is that of a look, which has the facts that were read in it.
    looks: bool,
    /// Whether something came of it. A line of which nothing came is not written.
    brought: bool,
}

/// What a file of the host kept when it began: its place among the files of the recording,
/// and its state as a value.
pub(crate) type Kept = (usize, Record);

/// The recording of a host of rules while it is made.
pub(crate) struct Book {
    sheet: Sheet,
    /// How many bytes it may have still.
    left: usize,
    /// Whether it has ended before the host.
    is_over: bool,
    /// When the rules began, as the steady clock counts.
    began: i64,
    /// The moment of what the rules were told last.
    at: i64,
    /// How long before that something of theirs was due.
    late: Option<i64>,
    /// What the clock of the wall shows, and from which moment on.
    clock: (i64, i64),
    zone: Rc<dyn AsTold>,
    /// The value of each use of a fact that a play knows.
    said: HashMap<String, Fallible<Value>>,
    /// What was read since the last line.
    read: HashMap<String, Fallible<Value>>,
    /// The uses of facts whose value no line has yet, written as a line has them.
    news: Vec<(String, String)>,
    held: Option<Held>,
    /// The numbers under which the recording has the calls that go on, and the streams that
    /// are open, by those of the rules.
    calls: HashMap<u64, i64>,
    streams: HashMap<u64, i64>,
    /// The numbers of the events that await an answer, by what the source calls them, as JSON
    /// has it: a source may call more than one alike, and means the one that waits longest.
    /// The rules count them as the recording does.
    awaited: HashMap<String, VecDeque<u64>>,
    /// How many calls and streams there were, and events that awaited an answer.
    named: (i64, i64, u64),
}

/// A zone that says what a play is to be told of it.
pub(crate) trait AsTold {
    /// What stands in no line yet, and whatever was asked is forgotten.
    fn news(&self) -> Vec<(Time, i32)>;
}

impl<Z: Zone> AsTold for Noted<Z> {
    fn news(&self) -> Vec<(Time, i32)> {
        let Some(told) = &self.told else {
            return Vec::new();
        };
        let mut told = told.borrow_mut();
        told.asked.clear();
        std::mem::take(&mut told.news)
    }
}

/// Microseconds as a number of seconds, exactly.
fn seconds(micros: i64) -> String {
    let mut out = format!("{}", micros / 1_000_000);
    let part = micros % 1_000_000;
    if part != 0 {
        let _ = write!(out, ".{part:06}");
        out.truncate(out.trim_end_matches('0').len());
    }
    out
}

/// What two readings of a fact gave: whether a line would have them alike.
fn is_same(one: &Fallible<Value>, other: &Fallible<Value>) -> bool {
    match (one, other) {
        (Ok(one), Ok(other)) => alike(one, other),
        (Err(one), Err(other)) => alike(&failed(one), &failed(other)),
        _ => false,
    }
}

fn given(value: &Fallible<Value>) -> String {
    match value {
        Ok(value) => written(value),
        Err(failure) => failing(failure),
    }
}

fn failing(failure: &Failure) -> String {
    format!("{{\"$fails\": {}}}", written(&failed(failure)))
}

/// A use of a fact, as a file writes it: by this text a recording names it.
#[must_use]
pub fn use_of(name: &str, args: &[Value]) -> String {
    let given = args.iter().rposition(|arg| !matches!(arg, Value::None));
    let Some(last) = given else {
        return name.to_owned();
    };
    let mut said = format!("{name}(");
    for (at, arg) in args[..=last].iter().enumerate() {
        if at > 0 {
            said.push_str(", ");
        }
        cotl_core::tools::ops::write(arg, &mut said);
    }
    said.push(')');
    said
}

impl Book {
    /// Begins the recording in this file: the rules begin at this moment of the steady
    /// clock, and the clock of the wall shows this. `files` are those of the rules, of the
    /// place and of the packs, each with the whole name by which the host knows it.
    pub(crate) fn begin(
        path: &str,
        (began, wall): (i64, Time),
        zone: Rc<dyn AsTold>,
        ahead: i32,
        files: &[(SourceFile, String)],
        kept: Option<&[Kept]>,
    ) -> Result<Self, String> {
        let files = files.iter().map(|(file, known)| {
            let mut of = file.to_record();
            of.set("absolute".into(), Value::text(known));
            Value::Record(of)
        });
        let mut line = Line::new()
            .raw("at", "0")
            .with("recording", &Value::Int(FORMAT))
            .with("cotl", &Value::text(env!("CARGO_PKG_VERSION")))
            .raw("start", &time(wall))
            .with("zone", &Value::Int(i64::from(ahead)))
            .with("files", &Value::list(files.collect()));
        if let Some(kept) = kept {
            let kept = kept.iter().map(|(file, state)| {
                let mut of = Record::default();
                of.set("file".into(), Value::Int(*file as i64));
                for (name, value) in state.iter() {
                    of.set(name.clone(), value.clone());
                }
                Value::Record(of)
            });
            line = line.with("kept", &Value::list(kept.collect()));
        }
        let left = MOST.saturating_sub(line.len());
        if line.is_over() || left < ROOM {
            return Err("what the rules begin with takes more than a recording has".to_owned());
        }
        Ok(Self {
            sheet: Sheet::begin(path, line, told::host)?,
            left,
            is_over: false,
            began,
            at: 0,
            late: None,
            clock: (began, wall.micros()),
            zone,
            said: HashMap::default(),
            read: HashMap::default(),
            news: Vec::new(),
            held: None,
            calls: HashMap::default(),
            streams: HashMap::default(),
            awaited: HashMap::default(),
            named: (0, 0, 0),
        })
    }

    /// What the clock of the wall shows at a moment: it goes on with the steady one, and is
    /// set anew where the two are apart. `is` is what the system says.
    pub(crate) fn wall(&self, passed: i64, is: i64) -> i64 {
        let (since, shows) = self.clock;
        let goes = shows.saturating_add(passed.saturating_sub(since));
        if self.is_over || is.saturating_sub(goes).saturating_abs() > APART {
            is
        } else {
            goes
        }
    }

    /// The rules are about to be told something, at a moment of the steady clock at which
    /// the clock of the wall shows this. `late` is how long before that something of theirs
    /// was due, and `after` how many things they have said since they were told the last,
    /// where they had more to say.
    pub(crate) fn comes(
        &mut self,
        (passed, wall): (i64, i64),
        late: Option<i64>,
        after: Option<usize>,
        came: &Came<'_>,
    ) {
        self.settles();
        if self.is_over {
            return;
        }
        let was = self.clock;
        self.clock = (passed, wall);
        self.at = passed.saturating_sub(self.began);
        self.late = late;
        self.read.clear();
        let is_set = wall != was.1.saturating_add(passed.saturating_sub(was.0));
        if is_set && let Some(shows) = Time::at(wall) {
            let line = self.line().raw("clock", &time(shows));
            self.add(line);
        }
        let mut line = self.line();
        if let Some(after) = after {
            line = line.with("after", &Value::Int(after as i64));
        }
        self.held = Some(Held {
            line: self.says(line, came),
            looks: matches!(came, Came::Look),
            brought: is_set || late.is_some() || !matches!(came, Came::Look | Came::Time),
        });
    }

    /// What the rules asked for is there at once, and they are told so at the same moment.
    pub(crate) fn is_there(&mut self, came: &Came<'_>) {
        self.settles();
        if self.is_over {
            return;
        }
        self.read.clear();
        let line = self.says(self.line(), came);
        self.add(line);
    }

    /// Something came of what the rules were told.
    pub(crate) fn brings(&mut self) {
        if let Some(held) = &mut self.held {
            held.brought = true;
        }
    }

    /// The rules use an action. The system has the line before the host does it.
    pub(crate) fn calls(&mut self, number: u64, action: &str, args: &Record) {
        self.settles();
        if self.is_over {
            return;
        }
        self.named.0 += 1;
        self.calls.insert(number, self.named.0);
        let line = self
            .line()
            .with("call", &Value::Int(self.named.0))
            .with("action", &Value::text(action))
            .with("with", &Value::Record(args.clone()));
        self.add(line);
        self.sheet.flush();
    }

    /// A run waits for a call no longer.
    pub(crate) fn gives_up(&mut self, number: u64) {
        if let Some(call) = self.calls.remove(&number) {
            self.settles();
            let line = self.line().with("given_up", &Value::Int(call));
            self.add(line);
        }
    }

    /// The rules open a stream.
    pub(crate) fn opens(&mut self, stream: u64, fact: &str, args: &[Value]) {
        self.settles();
        if self.is_over {
            return;
        }
        self.named.1 += 1;
        self.streams.insert(stream, self.named.1);
        let line = self
            .line()
            .with("stream", &Value::Int(self.named.1))
            .with("fact", &Value::text(fact))
            .with("with", &Value::list(args.to_vec()));
        self.add(line);
    }

    /// The event of this number, which the source calls so, has its answer, and no line
    /// names it any more.
    pub(crate) fn answers(&mut self, event: &Value, number: u64) {
        let of = written(event);
        let Some(numbers) = self.awaited.get_mut(&of) else {
            return;
        };
        if let Some(at) = numbers.iter().position(|of| *of == number) {
            numbers.remove(at);
        }
        if numbers.is_empty() {
            self.awaited.remove(&of);
        }
    }

    pub(crate) fn closes(&mut self, stream: u64) {
        self.streams.remove(&stream);
    }

    /// The value of a fact, which is read once between two lines.
    pub(crate) fn fact(
        &mut self,
        name: &str,
        args: &[Value],
        read: impl FnOnce() -> Fallible<Value>,
    ) -> Fallible<Value> {
        if self.is_over {
            return read();
        }
        if name == "clock.now" {
            return Ok(Value::Time(Time::at(self.clock.1).unwrap_or(Time::FIRST)));
        }
        let of = use_of(name, args);
        if let Some(known) = self.read.get(&of) {
            return known.clone();
        }
        let value = read();
        if !self.said.get(&of).is_some_and(|said| is_same(said, &value)) {
            self.news.push((of.clone(), given(&value)));
            self.said.insert(of.clone(), value.clone());
        }
        self.read.insert(of, value.clone());
        value
    }

    /// The host is about to wait: the system has all that came before.
    pub(crate) fn rests(&mut self) {
        self.settles();
        self.sheet.flush();
    }

    /// The host ends at this moment, and the recording with it.
    pub(crate) fn ends(&mut self, passed: i64) {
        self.settles();
        self.at = passed.saturating_sub(self.began).max(self.at);
        self.late = None;
        let line = self.line().with("over", &Value::text("host"));
        self.add(line);
        self.sheet.flush();
    }

    /// Writes what was read since the last line, and the line that was held back for it.
    fn settles(&mut self) {
        let held = self.held.take();
        let news = std::mem::take(&mut self.news);
        let zones = self.zone.news();
        if self.is_over {
            return;
        }
        for (from, ahead) in &zones {
            let line = self
                .line()
                .with("zone", &Value::Int(i64::from(*ahead)))
                .raw("from", &time(*from));
            self.add(line);
        }
        let looks = held.as_ref().is_some_and(|held| held.looks);
        let is_new = !news.is_empty() || !zones.is_empty();
        let mut facts = Line::of_most(self.left.min(LINE));
        for (of, value) in &news {
            facts = facts.raw(of, value);
        }
        if facts.is_over() {
            // No line has room for them, so the recording ends here.
            self.add(facts);
            return;
        }
        let facts = facts.closed();
        if !looks && !news.is_empty() {
            let line = self
                .line()
                .raw("facts", &facts)
                .with("told", &Value::bool(false));
            self.add(line);
        }
        if let Some(held) = held.filter(|held| held.brought || is_new) {
            let line = if looks {
                held.line.raw("facts", &facts)
            } else {
                held.line
            };
            self.add(line);
        }
        // The lines behind the one that was late are of the same moment.
        self.late = None;
    }

    /// A line of the last moment. One that stands before the line which came late says so
    /// as well, so that nothing is done before it that was due.
    fn line(&self) -> Line {
        let line = Line::of_most(self.left.min(LINE)).raw("at", &seconds(self.at));
        match self.late {
            Some(late) => line.raw("late", &seconds(late)),
            None => line,
        }
    }

    fn says(&mut self, line: Line, came: &Came<'_>) -> Line {
        match came {
            Came::Event {
                name,
                fields,
                asks,
                just,
                unawaited,
                id,
            } => {
                let mut line = line
                    .with("event", &Value::text(*name))
                    .with("fields", &Value::Record((*fields).clone()));
                if let Some(asks) = asks {
                    line = line.with("asks", &Value::list(asks.clone()));
                }
                if *just {
                    line = line.with("just", &Value::bool(true));
                }
                if *unawaited {
                    line = line.with("awaited", &Value::bool(false));
                }
                if let Some(id) = id {
                    self.named.2 += 1;
                    let of = self.awaited.entry(written(id)).or_default();
                    of.push_back(self.named.2);
                    line = line.with("number", &Value::Int(self.named.2 as i64));
                }
                line
            }
            Came::Cancel(event) => {
                // Its answer comes next, and takes it out.
                let waits = self.awaited.get(&written(event));
                let number = waits.and_then(|numbers| numbers.front()).copied();
                line.with("cancel", &Value::Int(number.unwrap_or(0) as i64))
            }
            Came::Ended { number, how, holds } => {
                let call = self.calls.remove(number).unwrap_or(0);
                let mut line = line.with("ended", &Value::Int(call));
                if !matches!(how, Ok(Value::None)) {
                    line = line.given(how);
                }
                if *holds {
                    line = line.with("holds", &Value::bool(true));
                }
                line
            }
            Came::Next { stream, next } => {
                let of = Value::Int(self.streams.get(stream).copied().unwrap_or(0));
                match next {
                    Ok(Some(element)) => line.with("element", element).with("of", &of),
                    Ok(None) => line.with("no_more", &of),
                    Err(failure) => line.with("no_more", &of).given(&Err(failure.clone())),
                }
            }
            Came::Time | Came::Look => line,
            Came::End(how) => line.with("end", &Value::text(*how)),
        }
    }

    fn add(&mut self, line: Line) {
        if self.is_over {
            return;
        }
        let bytes = line.len();
        if line.is_over() || bytes + ROOM > self.left {
            let last = Line::new()
                .raw("at", &seconds(self.at))
                .with("over", &Value::text("limit"));
            self.sheet.add(last);
            self.sheet.flush();
            if !self.sheet.is_broken() {
                self.sheet.ends_here(
                    "limit",
                    "a recording has at most 256 MiB, and the host goes on without one",
                );
            }
        } else {
            self.left -= bytes;
            self.sheet.add(line);
        }
        self.is_over = self.sheet.is_broken();
        if self.is_over {
            // What a play would know is of no use any more, and may be large.
            self.said = HashMap::default();
            self.read = HashMap::default();
        }
    }
}

fn time(time: Time) -> String {
    let mut out = String::from("\"");
    let shown = cotl_core::tools::ops::show(&Value::Time(time), &cotl_core::Ahead(0), &mut out);
    debug_assert!(shown.is_ok(), "a time has a text");
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::Ahead;

    const BEGAN: i64 = 5_000_000;

    /// 2026-10-25 at 00:59:58 in UTC, two seconds before the end of summer time in Europe.
    fn wall() -> Time {
        Time::parse("2026-10-25T00:59:58Z").expect("a time")
    }

    /// A zone that is two hours ahead of UTC in summer, and one hour from the end of it.
    #[derive(Debug)]
    struct Europe;

    impl Zone for Europe {
        fn ahead(&self, at: Time) -> i32 {
            let ends = Time::parse("2026-10-25T01:00:00Z").expect("a time");
            if at < ends { 7200 } else { 3600 }
        }
    }

    fn book(name: &str, zone: Rc<dyn AsTold>) -> (Book, String) {
        let file = std::env::temp_dir().join(format!("cotl-book-{}-{name}", std::process::id()));
        let file = file.to_str().expect("a path of UTF-8").to_owned();
        let book = Book::begin(&file, (BEGAN, wall()), zone, 7200, &[], None);
        (book.expect("the recording begins"), file)
    }

    /// What the file has behind its first line, which is then gone.
    fn made(file: &str) -> Vec<String> {
        let read = std::fs::read_to_string(file).expect("the recording");
        std::fs::remove_file(file).expect("the file is removed");
        read.lines().skip(1).map(str::to_owned).collect()
    }

    fn at(micros: i64) -> (i64, i64) {
        (BEGAN + micros, wall().micros() + micros)
    }

    /// A clock that is set stands before the line of what came by then, and one that is off
    /// by less goes on as it was.
    #[test]
    fn a_clock_that_was_set_has_a_line() {
        let zone = Rc::new(Noted::new(Ahead(7200), true, wall()));
        let (mut book, file) = book("clock", zone);
        let (passed, goes) = at(1_000_000);
        assert_eq!(book.wall(passed, goes + APART), goes);
        assert_eq!(book.wall(passed, goes - APART), goes);
        let set = book.wall(passed, goes + 3_600_000_000);
        assert_eq!(set, goes + 3_600_000_000);
        book.comes((passed, set), None, None, &Came::Time);
        let now = book.fact("clock.now", &[], || panic!("the clock of the recording"));
        assert!(matches!(now, Ok(Value::Time(now)) if now.micros() == set));
        // From here on it goes on from what it was set to.
        let (passed, goes) = at(2_000_000);
        assert_eq!(book.wall(passed, set + 1_000_000), set + 1_000_000);
        book.comes((passed, set + 1_000_000), None, None, &Came::Look);
        assert_ne!(book.wall(passed, goes), set + 1_000_000);
        book.ends(passed);
        let lines = [
            r#"{"at": 1, "clock": "2026-10-25T01:59:59Z"}"#,
            r#"{"at": 1}"#,
            r#"{"at": 2, "over": "host"}"#,
        ];
        assert_eq!(made(&file), lines);
    }

    /// Of a zone a play knows what it was at each time that was looked up, before the line of
    /// what looked it up.
    #[test]
    fn a_zone_that_changes_has_a_line_for_each_time_that_needs_it() {
        let zone = Rc::new(Noted::new(Europe, true, wall()));
        let (mut book, file) = book("zone", Rc::clone(&zone) as Rc<dyn AsTold>);
        let time = |micros: i64| Time::at(wall().micros() + micros).expect("a time");
        let play = Zones::new(7200);
        let mut asked = Vec::new();
        for (micros, looks_up) in [
            (1_000_000, vec![1_000_000, 500_000]),
            (1_500_000, vec![86_400_000_000, 1_500_000]),
            (3_000_000, vec![3_000_000, 1_000_000, 2_000_000]),
        ] {
            book.comes(at(micros), None, None, &Came::Time);
            book.brings();
            for of in looks_up {
                asked.push((time(of), zone.ahead(time(of))));
            }
        }
        book.ends(BEGAN + 3_000_000);
        let lines = made(&file);
        for line in &lines {
            let line = crate::recording::recorded(line).expect("a line");
            if let (Some(Value::Int(ahead)), Some(Value::Text(from))) =
                (line.get_str("zone"), line.get_str("from"))
            {
                play.is(Time::parse(from.as_str()).expect("a time"), *ahead as i32);
            }
        }
        for (of, ahead) in asked {
            assert_eq!(play.ahead(of), ahead, "{of:?}: {lines:?}");
        }
    }

    /// The source calls two events alike, and a line names each by its own number: the one
    /// that it cancels is the one that waits longest, whichever the rules answered before.
    #[test]
    fn events_that_the_source_calls_alike_have_a_number_each() {
        let zone = Rc::new(Noted::new(Ahead(0), true, wall()));
        let (mut book, file) = book("alike", zone);
        let (called, fields) = (Value::text("s1"), Record::default());
        for number in 1..=4 {
            let came = Came::Event {
                name: "tool.use",
                fields: &fields,
                asks: None,
                just: false,
                unawaited: false,
                id: Some(&called),
            };
            book.comes(at(number * 1_000_000), None, None, &came);
        }
        // A rule that is busy answers a later one at once.
        book.answers(&called, 2);
        for (micros, number) in [(5_000_000, 1), (6_000_000, 3), (7_000_000, 4)] {
            book.comes(at(micros), None, None, &Came::Cancel(&called));
            book.answers(&called, number);
        }
        assert!(book.awaited.is_empty());
        book.ends(BEGAN + 8_000_000);
        let lines = made(&file);
        let cancels = lines.iter().filter(|line| line.contains("cancel"));
        let cancels: Vec<&String> = cancels.collect();
        assert_eq!(
            cancels,
            [
                r#"{"at": 5, "cancel": 1}"#,
                r#"{"at": 6, "cancel": 3}"#,
                r#"{"at": 7, "cancel": 4}"#
            ]
        );
    }

    /// Facts for which a line has no room end the recording, and no line is written that is
    /// none.
    #[test]
    fn facts_that_no_line_has_room_for_end_the_recording() {
        for came in [Came::Time, Came::Look] {
            let zone = Rc::new(Noted::new(Ahead(0), true, wall()));
            let (mut book, file) = book("facts", zone);
            book.left = 2000;
            book.comes(at(1_000_000), None, None, &came);
            for (path, bytes) in [("/a", 100), ("/b", 3000), ("/c", 100)] {
                let read = || Ok(Value::text("x".repeat(bytes)));
                book.fact("file.read", &[Value::text(path)], read)
                    .expect("a text");
            }
            book.ends(BEGAN + 2_000_000);
            assert_eq!(made(&file), [r#"{"at": 1, "over": "limit"}"#]);
        }
    }

    /// At its bound a recording ends with a line that says so, and never within a line.
    #[test]
    fn a_recording_ends_at_its_bound() {
        let zone = Rc::new(Noted::new(Ahead(0), true, wall()));
        let (mut book, file) = book("bound", zone);
        book.left = 1000;
        for number in 1..100 {
            book.comes(at(number * 1_000_000), None, None, &Came::Time);
            let mut args = Record::default();
            args.set("text".into(), Value::text("x".repeat(100)));
            book.calls(number as u64, "note.add", &args);
            // What is read when it is over is read as if nothing was recorded.
            let read = book.fact("file.read", &[Value::Int(number)], || {
                Ok(Value::Int(number))
            });
            assert!(matches!(read, Ok(Value::Int(of)) if of == number));
        }
        assert!(book.is_over && book.said.is_empty());
        book.ends(BEGAN + 200_000_000);
        let lines = made(&file);
        let bytes: usize = lines.iter().map(|line| line.len() + 1).sum();
        assert!(bytes <= 1000 && bytes > 600, "{bytes}");
        let last = lines.last().expect("a line");
        assert!(last.ends_with(r#", "over": "limit"}"#), "{last}");
        assert!(
            lines
                .iter()
                .all(|line| crate::recording::recorded(line).is_some())
        );
    }
}
