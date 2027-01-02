//! A card: a file of cotl, read, looked at, and run on a table.
//!
//! Nothing here changes a game. [`begin`] and [`go_on`] take a table and give another one, so a
//! preview is the same run as the real one, on a copy.

use crate::table::{Event, Name, Table};
use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    Reply, Run, UseError, Used, Value, Waiting as Waits, load, read_value,
};
use std::fmt;
use std::rc::Rc;
use std::sync::OnceLock;

/// How often a card may ask the player. A limit of the game, as the place has one on the work
/// (`units`) and one on the actions (`calls`) of a card. It also bounds a preview.
pub const QUESTIONS: u32 = 3;

/// The highest cost that a card can have.
const COSTLY: i64 = 9;

/// Cards have no zone and no clock.
const ZONE: Ahead = Ahead(0);

/// What a card may use, as the files `pack.json` and `place.json` say it.
pub fn host() -> &'static Host {
    static HOST: OnceLock<Host> = OnceLock::new();
    HOST.get_or_init(|| {
        let pack = Pack::from_json(include_str!("pack.json")).expect("pack.json is a pack");
        let place = Place::from_json(include_str!("place.json")).expect("place.json is a place");
        Host::new(place, vec![pack]).expect("the place has its pack")
    })
}

/// Something that is wrong, or looks wrong, in the file of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mistake {
    /// The card in whose file it is.
    pub card: Name,
    pub line: u32,
    pub column: u32,
    /// Whether the card cannot be used. The others are warnings.
    pub is_error: bool,
    pub code: String,
    pub message: String,
    pub hint: Option<String>,
}

impl fmt::Display for Mistake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = if self.is_error { "error" } else { "warning" };
        write!(
            f,
            "{}:{}:{}: {level} {}: {}",
            self.card, self.line, self.column, self.code, self.message
        )?;
        if let Some(hint) = &self.hint {
            write!(f, " ({hint})")?;
        }
        Ok(())
    }
}

/// An action that the file of a card can reach.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reach {
    pub action: String,
    /// The uses of it in the file, as written there, with `…` for what is computed.
    pub uses: Vec<String>,
}

/// A card whose file was read without an error.
#[derive(Clone, Debug)]
pub struct Card {
    pub name: Name,
    /// The `let cost` of its file, or 1.
    pub cost: u32,
    pub text: Rc<str>,
    pub warnings: Rc<[Mistake]>,
    /// What the file calls the stack on which the card is played.
    on: Rc<str>,
    loaded: Rc<Loaded>,
}

/// A card is one file, and its facts are read from the table while it runs.
struct Alone;

impl Files for Alone {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err("a card is one file".to_owned().into())
    }
}

/// The cost of a card is the same wherever it lies.
struct NoTable;

impl Facts for NoTable {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(
            FailureCode::Refused,
            "the cost of a card does not read the table",
        ))
    }
}

impl Card {
    /// Reads the file of a card. An example in it that does not hold is an error, as the others are.
    pub fn read(name: &Name, text: &str) -> Result<Self, Vec<Mistake>> {
        let told = |finding: &cotl_core::Finding, is_error: bool| Mistake {
            card: name.clone(),
            line: finding.start.line,
            column: finding.start.column,
            is_error,
            code: finding.code.to_string(),
            message: finding.message.clone(),
            hint: finding.hint.clone(),
        };
        let own = |code: &str, message: String, hint: &str| Mistake {
            card: name.clone(),
            line: 1,
            column: 1,
            is_error: true,
            code: code.into(),
            message,
            hint: Some(hint.into()),
        };
        let loaded = load(&format!("{name}.cotl"), text, host(), &mut Alone).map_err(|found| {
            found
                .iter()
                .map(|one| told(one, one.is_error()))
                .collect::<Vec<_>>()
        })?;
        let mut found: Vec<Mistake> = loaded
            .warnings()
            .iter()
            .map(|one| told(one, false))
            .collect();
        found.extend(
            loaded
                .examples(text, host(), &ZONE)
                .iter()
                .map(|one| told(one, true)),
        );
        let play = loaded.heads().find(|action| action.name == "play");
        let on = match play.as_ref().map(|action| action.params.as_slice()) {
            Some([on]) => Rc::from(&*on.name),
            _ => {
                let why = "a card has an action `play` with one parameter, the stack on which it is played";
                found.push(own("no_play", why.into(), "action play(stack) { … }"));
                "".into()
            }
        };
        let cost = match loaded
            .compute("cost", &mut NoTable, &ZONE)
            .map(|computed| computed.value)
        {
            None => 1,
            Some(Ok(Value::Int(cost))) if (0..=COSTLY).contains(&cost) => cost as u32,
            Some(other) => {
                let why = match other {
                    Err(failure) => failure.to_string(),
                    Ok(_) => format!("the cost of a card is a whole number from 0 to {COSTLY}"),
                };
                found.push(own("no_cost", why, "let cost = 1"));
                1
            }
        };
        if found.iter().any(|one| one.is_error) {
            return Err(found);
        }
        Ok(Card {
            name: name.clone(),
            cost,
            text: text.into(),
            warnings: found.into(),
            on,
            loaded: Rc::new(loaded),
        })
    }

    /// Which actions the file can reach when the card is played, without running it.
    pub fn reach(&self) -> Result<Vec<Reach>, Mistake> {
        let uses = self.loaded.effects(host()).map_err(|finding| Mistake {
            card: self.name.clone(),
            line: finding.start.line,
            column: finding.start.column,
            is_error: false,
            code: finding.code.to_string(),
            message: finding.message.clone(),
            hint: finding.hint.clone(),
        })?;
        let mut reach: Vec<Reach> = Vec::new();
        for of in uses.iter().filter(|of| &*of.within == "play") {
            let written = host().use_of(of);
            match reach.iter_mut().find(|one| one.action == of.name) {
                Some(one) if one.uses.contains(&written) => {}
                Some(one) => one.uses.push(written),
                None => reach.push(Reach {
                    action: of.name.clone(),
                    uses: vec![written],
                }),
            }
        }
        reach.sort_by(|a, b| a.action.cmp(&b.action));
        Ok(reach)
    }
}

/// A card that waits for the player. Two are equal where all but `record` is, which is `run` again.
#[derive(Clone, Debug)]
pub struct Waiting {
    pub card: Name,
    /// The stack on which it was played.
    pub on: Name,
    /// The stacks of which the player may choose one, or none.
    pub of: Vec<Name>,
    /// The table before the card was played.
    pub before: Table,
    /// How often the card has asked, this time included.
    pub(crate) asked: u32,
    /// The run, as [`cotl_core::Value::written`] writes it. JSON would do for most cards, and change
    /// the values of the others: it has no bytes, no durations and no times.
    pub(crate) run: String,
    /// The same, as it is given to cotl. To read it out of the text takes most of the time of a step.
    pub(crate) record: Record,
}

impl Waiting {
    fn whole(&self) -> (&Name, &Name, &[Name], &Table, u32, &str) {
        (
            &self.card,
            &self.on,
            &self.of,
            &self.before,
            self.asked,
            &self.run,
        )
    }
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.whole() == other.whole()
    }
}

impl Eq for Waiting {}

/// How a run of a card stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    Done,
    /// A step failed in the ordinary way. What the card did stays.
    Failed(String),
    Waits(Waiting),
    /// The card went past a limit of the game. Nothing of it stays.
    PastLimit(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Ran {
    pub table: Table,
    pub events: Vec<Event>,
    pub stop: Stop,
}

/// Plays a card on a stack of a copy of the table. Cost, hand and stack were looked at before.
pub(crate) fn begin(card: &Card, before: &Table, on: &Name) -> Ran {
    let mut table = before.clone();
    if let Some(at) = table.hand.iter().position(|one| *one == card.name) {
        table.hand.remove(at);
    }
    table.force = table.force.saturating_sub(card.cost);
    let events = vec![Event::Played {
        card: card.name.clone(),
        on: on.clone(),
        cost: card.cost,
        force: table.force,
    }];
    let mut args = Record::default();
    args.set((&*card.on).into(), Value::text(&**on));
    let Some(mut run) = card.loaded.start("play", args) else {
        return Ran {
            table: before.clone(),
            events: Vec::new(),
            stop: Stop::PastLimit("the card has no `play`".into()),
        };
    };
    let mut desk = Desk { table, events };
    let needs = run.go(None, &mut desk, &ZONE);
    drive(Played { card, on, before }, desk, run, needs, 0)
}

/// Goes on with a waiting card, on a copy of the table. The choice was looked at before.
pub(crate) fn go_on(card: &Card, table: &Table, waiting: &Waiting, choice: Option<Name>) -> Ran {
    let before = &waiting.before;
    let (mut run, id) = match resumed(card, &waiting.record) {
        Ok(again) => again,
        Err(why) => {
            return Ran {
                table: before.clone(),
                events: Vec::new(),
                stop: Stop::PastLimit(why),
            };
        }
    };
    let events = vec![Event::Picked {
        stack: choice.clone(),
    }];
    let mut desk = Desk {
        table: table.clone(),
        events,
    };
    let needs = run.go(Some((id, picked(choice))), &mut desk, &ZONE);
    let on = &waiting.on;
    drive(Played { card, on, before }, desk, run, needs, waiting.asked)
}

/// Reads the text of a run that waits.
pub(crate) fn read_run(written: &str) -> Result<Record, String> {
    match read_value(written) {
        Ok(Value::Record(run)) => Ok(run),
        _ => Err("the saved run is not readable".into()),
    }
}

/// Makes a run again, and the number under which it waits for its answer. The number is a new one.
pub(crate) fn resumed(card: &Card, written: &Record) -> Result<(Run, u32), String> {
    let run = card
        .loaded
        .resume(written)
        .map_err(|why| format!("the saved run does not fit its card: {why}"))?;
    match run.waits() {
        Some(Waits::Call { id, action, .. }) if &*action == "pick" => Ok((run, id)),
        _ => Err("the saved run does not wait for a choice".into()),
    }
}

/// The table while a card runs on it.
struct Desk {
    table: Table,
    events: Vec<Event>,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        self.table.fact(name, args)
    }
}

/// The card, its stack and the table before it.
#[derive(Clone, Copy)]
struct Played<'a> {
    card: &'a Card,
    on: &'a Name,
    before: &'a Table,
}

fn picked(choice: Option<Name>) -> Reply {
    match choice {
        Some(stack) => Reply::Gave(Value::text(&*stack)),
        None => none("none was picked"),
    }
}

fn none(why: &str) -> Reply {
    Reply::Failed(Failure::new(FailureCode::NotThere, why))
}

fn drive(played: Played, mut desk: Desk, mut run: Run, mut needs: Needs, asked: u32) -> Ran {
    let past = |why: String| Ran {
        table: played.before.clone(),
        events: Vec::new(),
        stop: Stop::PastLimit(why),
    };
    let ends = |mut desk: Desk, stop: Stop| {
        desk.table.played = desk.table.played.saturating_add(1);
        Ran {
            table: desk.table,
            events: desk.events,
            stop,
        }
    };
    loop {
        let (id, reply) = match needs {
            Needs::Call {
                id, action, args, ..
            } if &*action == "pick" => {
                let of = desk.table.offers(&args);
                if of.is_empty() {
                    (id, none("no other stack stands"))
                } else if let Some(written) = run.written() {
                    if asked == QUESTIONS {
                        return past(format!("the card asked more than {QUESTIONS} times"));
                    }
                    desk.events.push(Event::Asked { of: of.clone() });
                    let waiting = Waiting {
                        card: played.card.name.clone(),
                        on: played.on.clone(),
                        of,
                        before: played.before.clone(),
                        asked: asked + 1,
                        run: Value::Record(written.clone()).written(),
                        record: written,
                    };
                    return Ran {
                        table: desk.table,
                        events: desk.events,
                        stop: Stop::Waits(waiting),
                    };
                } else {
                    let why = "a card cannot ask in a `defer`, nor for several elements at a time";
                    (id, Reply::Failed(Failure::new(FailureCode::Refused, why)))
                }
            }
            Needs::Call {
                id, action, args, ..
            } => match desk.table.act(&action, &args, &mut desk.events) {
                Ok(value) => (id, Reply::Gave(value)),
                Err(failure) => (id, Reply::Failed(failure)),
            },
            Needs::Done(_) => return ends(desk, Stop::Done),
            Needs::Failed(failure) if failure.code == FailureCode::Limit => {
                return past(failure.message);
            }
            Needs::Failed(failure) => return ends(desk, Stop::Failed(failure.message)),
            Needs::Wait { .. } | Needs::Until { .. } => {
                return past("the card waits for time to pass, and the game has no clock".into());
            }
            Needs::Next { .. }
            | Needs::Close { .. }
            | Needs::Use { .. }
            | Needs::Answers
            | Needs::Stopped => {
                return past("the card asked for what no card has".into());
            }
        };
        needs = run.go(Some((id, reply)), &mut desk, &ZONE);
    }
}
