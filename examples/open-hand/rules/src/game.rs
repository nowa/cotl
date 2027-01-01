//! A game: a table, the card that may wait on it, and the list of what the player did.

use crate::card::{self, Card, Mistake, Ran, Stop, Waiting};
use crate::data;
use crate::level::{self, Level};
use crate::random::Random;
use crate::table::{Event, Name, Table, names};
use cotl_core::{Record, Value};
use std::fmt;
use std::rc::Rc;

/// What a saved game begins with. It changes when the rules do, or the version of `cotl-core`, which
/// does not say that one version reads the waiting run of another.
const RULES: &str = "open-hand 1, cotl-core 0.2.2";

/// One thing that the player did. A game is its level, its seed and a list of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Move {
    Play {
        card: Name,
        on: Name,
    },
    /// The answer to a card that asks. `None` chooses none.
    Choose(Option<Name>),
    /// The text of a card was replaced.
    Change {
        card: Name,
        text: Rc<str>,
    },
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Move::Play { card, on } => write!(f, "play {card} {on}"),
            Move::Choose(Some(stack)) => write!(f, "choose {stack}"),
            Move::Choose(None) => write!(f, "choose -"),
            Move::Change { card, .. } => write!(f, "change {card}"),
        }
    }
}

/// Why a move was not made. The game is as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    Won,
    Waits {
        card: Name,
    },
    WaitsForNothing,
    NotInHand {
        card: Name,
    },
    TooLittleForce {
        card: Name,
        cost: u32,
        force: u32,
    },
    NoSuchStack {
        stack: Name,
    },
    NotOffered {
        stack: Name,
        of: Vec<Name>,
    },
    NoSuchCard {
        card: Name,
    },
    TooFewMoves {
        made: usize,
    },
    /// The new text of a card has mistakes.
    Mistakes(Vec<Mistake>),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Won => write!(f, "the level is won"),
            Refused::Waits { card } => write!(f, "`{card}` waits for a choice"),
            Refused::WaitsForNothing => write!(f, "no card waits for a choice"),
            Refused::NotInHand { card } => write!(f, "`{card}` is not in the hand"),
            Refused::TooLittleForce { card, cost, force } => {
                write!(f, "`{card}` costs {cost}, and the force left is {force}")
            }
            Refused::NoSuchStack { stack } => write!(f, "no stack `{stack}` stands"),
            Refused::NotOffered { stack, of } => {
                write!(f, "`{stack}` is not offered, but {}", of.join(", "))
            }
            Refused::NoSuchCard { card } => write!(f, "the level has no card `{card}`"),
            Refused::TooFewMoves { made } => write!(f, "only {made} moves were made"),
            Refused::Mistakes(found) => {
                let lines: Vec<String> = found.iter().map(Mistake::to_string).collect();
                write!(f, "{}", lines.join("\n"))
            }
        }
    }
}

/// What a move did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub events: Vec<Event>,
    pub end: End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Done,
    /// A step of the card failed in the ordinary way. What the card did before stays.
    Failed(String),
    /// The card asks for one of these stacks, or none.
    Waits(Vec<Name>),
    /// The card went past a limit of the game. The game is as it was before the card was played.
    PastLimit(String),
    /// The text of a card was replaced. A card that waited and whose text it was is taken back.
    Changed {
        taken_back: bool,
    },
}

/// What a card would do on one stack, for one list of answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub on: Name,
    pub answers: Vec<Option<Name>>,
    pub events: Vec<Event>,
    /// `Done`, `Failed` or `PastLimit`.
    pub end: End,
    pub table: Table,
}

/// A table and the card that waits on it: its name, its stack, its questions, its run, the table before.
pub(crate) type Place = (Table, Option<(Name, Name, u32, String, Table)>);

/// The cards whose files were changed when a saved game was read, and what came of each change.
pub type Changes = Vec<(Name, Result<Step, Refused>)>;

/// The game before a move, for [`Game::undo`].
#[derive(Clone, Debug)]
struct Past {
    table: Table,
    waiting: Option<Waiting>,
    /// The card whose text the move replaced.
    card: Option<Card>,
}

#[derive(Clone, Debug)]
pub struct Game {
    level: Rc<Level>,
    cards: Vec<Card>,
    table: Table,
    waiting: Option<Waiting>,
    made: Vec<Move>,
    /// The games before the last moves. Fewer than `made` where the game was read from bytes.
    past: Vec<Past>,
}

impl Game {
    /// Begins a game. The mistakes are those of all cards, warnings among them.
    pub fn new(level: Rc<Level>) -> Result<Self, Vec<Mistake>> {
        let (mut cards, mut mistakes) = (Vec::new(), Vec::new());
        for (name, text) in &level.cards {
            match Card::read(name, text) {
                Ok(card) => cards.push(card),
                Err(found) => mistakes.extend(found),
            }
        }
        if !mistakes.is_empty() {
            return Err(mistakes);
        }
        let table = level.table();
        Ok(Game {
            level,
            cards,
            table,
            waiting: None,
            made: Vec::new(),
            past: Vec::new(),
        })
    }

    /// Plays a game again from its level and what the player did.
    pub fn replay(level: Rc<Level>, moves: &[Move]) -> Result<Self, Refused> {
        let mut game = Self::new(level).map_err(Refused::Mistakes)?;
        for one in moves {
            game.make(one.clone())?;
        }
        Ok(game)
    }

    pub fn level(&self) -> &Rc<Level> {
        &self.level
    }

    pub fn table(&self) -> &Table {
        &self.table
    }

    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// The card that waits for the player, if one does.
    pub fn waiting(&self) -> Option<&Waiting> {
        self.waiting.as_ref()
    }

    /// What the player did. A card that went past a limit, and what was undone, is not in it.
    pub fn moves(&self) -> &[Move] {
        &self.made
    }

    pub fn card(&self, name: &str) -> Result<&Card, Refused> {
        self.cards
            .iter()
            .find(|card| *card.name == *name)
            .ok_or_else(|| Refused::NoSuchCard { card: name.into() })
    }

    /// Makes one move.
    pub fn make(&mut self, one: Move) -> Result<Step, Refused> {
        match one {
            Move::Play { card, on } => self.play(&card, &on),
            Move::Choose(stack) => self.choose(stack.as_deref()),
            Move::Change { card, text } => self.change(&card, &text),
        }
    }

    /// Plays a card of the hand on a stack.
    pub fn play(&mut self, card: &str, on: &str) -> Result<Step, Refused> {
        let (card, on) = self.may_play(card, on)?;
        let ran = card::begin(card, &self.table, &on);
        let made = Move::Play {
            card: card.name.clone(),
            on,
        };
        Ok(self.take(ran, made))
    }

    /// Chooses a stack for the card that waits, or none.
    pub fn choose(&mut self, stack: Option<&str>) -> Result<Step, Refused> {
        let (card, waiting, choice) = self.may_choose(stack)?;
        let ran = card::go_on(card, &self.table, waiting, choice.clone());
        Ok(self.take(ran, Move::Choose(choice)))
    }

    /// Replaces the text of a card. With mistakes in it, or with the same text, nothing changes. A
    /// card that waits is not gone on with in another text: it is taken back.
    pub fn change(&mut self, name: &str, text: &str) -> Result<Step, Refused> {
        let old = self.card(name)?.clone();
        let mut taken_back = false;
        if *old.text != *text {
            let new = Card::read(&old.name, text).map_err(Refused::Mistakes)?;
            if self
                .waiting
                .as_ref()
                .is_some_and(|waiting| *waiting.card == *name)
            {
                self.take_back();
                taken_back = true;
            }
            self.past.push(Past {
                card: Some(old),
                ..self.past_now()
            });
            self.made.push(Move::Change {
                card: new.name.clone(),
                text: new.text.clone(),
            });
            self.put_card(new);
        }
        Ok(Step {
            events: Vec::new(),
            end: End::Changed { taken_back },
        })
    }

    /// Takes back the last moves.
    pub fn undo(&mut self, moves: usize) -> Result<(), Refused> {
        let Some(left) = self.made.len().checked_sub(moves) else {
            return Err(Refused::TooFewMoves {
                made: self.made.len(),
            });
        };
        if moves > self.past.len() {
            // The game was read from bytes, which hold what was done and not what was before.
            *self = Self::replay(self.level.clone(), &self.made[..left])?;
            return Ok(());
        }
        for past in self
            .past
            .split_off(self.past.len() - moves)
            .into_iter()
            .rev()
        {
            self.table = past.table;
            self.waiting = past.waiting;
            if let Some(card) = past.card {
                self.put_card(card);
            }
        }
        self.made.truncate(left);
        Ok(())
    }

    /// What a card of the hand would do, on each stack and for each list of answers.
    pub fn preview(&self, card: &str) -> Result<Vec<Way>, Refused> {
        let on: Vec<Name> = self.table.standing().cloned().collect();
        if on.is_empty() {
            return Err(Refused::Won);
        }
        let mut ways = Vec::new();
        for on in on {
            let (card, on) = self.may_play(card, &on)?;
            let ran = card::begin(card, &self.table, &on);
            follow(card, &on, ran, &mut Vec::new(), Vec::new(), &mut ways);
        }
        Ok(ways)
    }

    /// What the card that waits would do, for each list of answers.
    pub fn preview_choices(&self) -> Result<Vec<Way>, Refused> {
        let (card, waiting, _) = self.may_choose(None)?;
        let ran = Ran {
            table: self.table.clone(),
            events: Vec::new(),
            stop: Stop::Waits(waiting.clone()),
        };
        let mut ways = Vec::new();
        follow(
            card,
            &waiting.on,
            ran,
            &mut Vec::new(),
            Vec::new(),
            &mut ways,
        );
        Ok(ways)
    }

    /// The moves that can be made now, but for a change of a card. Cards of one name are one.
    pub fn open_moves(&self) -> Vec<Move> {
        if let Some(waiting) = &self.waiting {
            return waiting
                .of
                .iter()
                .cloned()
                .map(Some)
                .chain([None])
                .map(Move::Choose)
                .collect();
        }
        let mut hand = self.table.hand.clone();
        hand.sort();
        hand.dedup();
        let mut moves = Vec::new();
        for card in hand {
            for on in self.table.standing() {
                if self.may_play(&card, on).is_ok() {
                    moves.push(Move::Play {
                        card: card.clone(),
                        on: on.clone(),
                    });
                }
            }
        }
        moves
    }

    /// The whole state of the game as bytes: the same game has the same bytes on each machine.
    pub fn to_bytes(&self) -> Vec<u8> {
        let waiting = self.waiting.as_ref().map_or(Value::None, |waiting| {
            Value::Record(data::record([
                ("card", Value::text(&*waiting.card)),
                ("on", Value::text(&*waiting.on)),
                ("of", names(&waiting.of)),
                ("asked", Value::Int(waiting.asked.into())),
                ("run", Value::text(&*waiting.run)),
                ("before", table_to_value(&waiting.before)),
            ]))
        });
        let moves = self.made.iter().map(|one| {
            Value::Record(match one {
                Move::Play { card, on } => {
                    data::record([("play", Value::text(&**card)), ("on", Value::text(&**on))])
                }
                Move::Choose(stack) => data::record([(
                    "choose",
                    stack
                        .as_ref()
                        .map_or(Value::None, |stack| Value::text(&**stack)),
                )]),
                Move::Change { card, text } => data::record([
                    ("change", Value::text(&**card)),
                    ("text", Value::text(&**text)),
                ]),
            })
        });
        data::write(&data::record([
            ("rules", Value::text(RULES)),
            ("level", self.level.to_value()),
            ("moves", Value::list(moves.collect())),
            ("table", table_to_value(&self.table)),
            ("waiting", waiting),
        ]))
    }

    /// Reads a saved game and meets the files of its cards as they are `now`: each text that is another
    /// one is changed, as by [`Game::change`], and a card that waited in it is taken back. The steps say
    /// so, each with the name of its card. Where a new text has mistakes, the game keeps the old one,
    /// and a card that waited in it is taken back all the same.
    pub fn read(bytes: &[u8], now: &Level) -> Result<(Self, Changes), String> {
        let text =
            std::str::from_utf8(bytes).map_err(|_| "the saved game is not a text".to_owned())?;
        let of = data::read(text)?;
        if data::text(&of, "rules")? != RULES {
            return Err(format!("the saved game is not of these rules ({RULES})"));
        }
        let Value::Record(level) = data::field(&of, "level")? else {
            return Err("`level` is not an object".into());
        };
        let level = Level::saved(level)?;
        if !level.is_as(now) {
            return Err("the saved game is of another level".into());
        }
        let wrong = |why: Refused| format!("the saved game does not hold together: {why}");
        let mut game =
            Self::new(Rc::new(level)).map_err(|found| wrong(Refused::Mistakes(found)))?;
        for one in data::records(&of, "moves")? {
            let one = game.saved_move(one)?;
            if let Move::Change { card, text } = &one {
                game.card(card).map_err(wrong)?;
                game.put_card(
                    Card::read(card, text).map_err(|found| wrong(Refused::Mistakes(found)))?,
                );
            }
            game.made.push(one);
        }
        let Value::Record(table) = data::field(&of, "table")? else {
            return Err("`table` is not an object".into());
        };
        game.table = game.saved_table(table)?;
        if let Value::Record(waiting) = data::field(&of, "waiting")? {
            let Value::Record(before) = data::field(waiting, "before")? else {
                return Err("`before` is not an object".into());
            };
            let run = data::text(waiting, "run")?.to_owned();
            let waiting = Waiting {
                card: data::text(waiting, "card")?.into(),
                on: data::text(waiting, "on")?.into(),
                of: data::names(waiting, "of")?,
                asked: data::whole(waiting, "asked", card::QUESTIONS)?,
                record: card::read_run(&run)?,
                run,
                before: game.saved_table(before)?,
            };
            card::resumed(game.card(&waiting.card).map_err(wrong)?, &waiting.record)?;
            if !game.made.iter().any(|one| matches!(one, Move::Play { .. })) {
                return Err("a card waits that was not played".into());
            }
            game.waiting = Some(waiting);
        }
        let mut changes = Vec::new();
        for (name, text) in &now.cards {
            if *game.card(name).map_err(wrong)?.text == **text {
                continue;
            }
            let waited = game
                .waiting
                .as_ref()
                .is_some_and(|waiting| waiting.card == *name);
            let step = game.change(name, text);
            if waited && step.is_err() {
                game.take_back();
            }
            changes.push((name.clone(), step));
        }
        Ok((game, changes))
    }

    /// What decides how the game goes on, and nothing of how it came here.
    pub(crate) fn place(&self) -> Place {
        let mut table = self.table.clone();
        table.hand.sort();
        let waiting = self.waiting.as_ref();
        let waiting = waiting.map(|one| {
            (
                one.card.clone(),
                one.on.clone(),
                one.asked,
                one.run.clone(),
                one.before.clone(),
            )
        });
        (table, waiting)
    }

    fn may_play(&self, card: &str, on: &str) -> Result<(&Card, Name), Refused> {
        if let Some(waiting) = &self.waiting {
            return Err(Refused::Waits {
                card: waiting.card.clone(),
            });
        }
        if self.table.won() {
            return Err(Refused::Won);
        }
        let card = self.card(card)?;
        let Card { name, cost, .. } = card;
        if !self.table.hand.contains(name) {
            return Err(Refused::NotInHand { card: name.clone() });
        }
        if *cost > self.table.force {
            let (card, cost, force) = (name.clone(), *cost, self.table.force);
            return Err(Refused::TooLittleForce { card, cost, force });
        }
        let stack = self
            .table
            .stands(on)
            .ok_or_else(|| Refused::NoSuchStack { stack: on.into() })?;
        Ok((card, stack))
    }

    fn may_choose(&self, stack: Option<&str>) -> Result<(&Card, &Waiting, Option<Name>), Refused> {
        let waiting = self.waiting.as_ref().ok_or(Refused::WaitsForNothing)?;
        let choice = match stack {
            None => None,
            Some(stack) => match waiting.of.iter().find(|one| ***one == *stack) {
                Some(stack) => Some(stack.clone()),
                None => {
                    return Err(Refused::NotOffered {
                        stack: stack.into(),
                        of: waiting.of.clone(),
                    });
                }
            },
        };
        Ok((self.card(&waiting.card)?, waiting, choice))
    }

    fn past_now(&self) -> Past {
        Past {
            table: self.table.clone(),
            waiting: self.waiting.clone(),
            card: None,
        }
    }

    /// Takes what a run led to, and the move into the list.
    fn take(&mut self, ran: Ran, made: Move) -> Step {
        let Ran {
            table,
            events,
            stop,
        } = ran;
        if let Stop::PastLimit(why) = stop {
            self.take_back();
            return Step {
                events: Vec::new(),
                end: End::PastLimit(why),
            };
        }
        self.past.push(self.past_now());
        self.made.push(made);
        self.table = table;
        let (waiting, end) = match stop {
            Stop::Done | Stop::PastLimit(_) => (None, End::Done),
            Stop::Failed(why) => (None, End::Failed(why)),
            Stop::Waits(waiting) => {
                let of = waiting.of.clone();
                (Some(waiting), End::Waits(of))
            }
        };
        self.waiting = waiting;
        Step { events, end }
    }

    /// Takes back the card that waits, with what was chosen for it. Texts that were replaced since it
    /// was played stay replaced.
    fn take_back(&mut self) {
        let Some(waiting) = self.waiting.take() else {
            return;
        };
        let began = self
            .made
            .iter()
            .rposition(|one| matches!(one, Move::Play { .. }))
            .unwrap_or(self.made.len());
        let moves = self.made.split_off(began);
        let whole = self.past.len() >= moves.len();
        let past = self
            .past
            .split_off(self.past.len().saturating_sub(moves.len()));
        self.table = waiting.before;
        if !whole {
            self.past.clear();
        }
        let old = past
            .into_iter()
            .rev()
            .map(|one| one.card)
            .chain(std::iter::repeat_with(|| None));
        let kept: Vec<(Move, Option<Card>)> = moves
            .into_iter()
            .rev()
            .zip(old)
            .filter(|(one, _)| matches!(one, Move::Change { .. }))
            .collect();
        for (one, card) in kept.into_iter().rev() {
            self.made.push(one);
            if whole {
                self.past.push(Past {
                    card,
                    ..self.past_now()
                });
            }
        }
    }

    fn put_card(&mut self, card: Card) {
        if let Some(old) = self.cards.iter_mut().find(|old| old.name == card.name) {
            *old = card;
        }
    }

    fn saved_move(&self, one: &Record) -> Result<Move, String> {
        if one.get_str("play").is_some() {
            return Ok(Move::Play {
                card: data::text(one, "play")?.into(),
                on: data::text(one, "on")?.into(),
            });
        }
        if one.get_str("change").is_some() {
            return Ok(Move::Change {
                card: data::text(one, "change")?.into(),
                text: data::text(one, "text")?.into(),
            });
        }
        Ok(Move::Choose(
            data::as_text(data::field(one, "choose")?).map(Name::from),
        ))
    }

    fn saved_table(&self, of: &Record) -> Result<Table, String> {
        let table = Table {
            stacks: level::stacks(&level::heights(of)?),
            force: data::whole(of, "force", 99)?,
            hand: data::names(of, "hand")?,
            pile: data::names(of, "pile")?,
            played: data::whole(of, "played", u32::MAX)?,
            random: Random(data::bits(of, "random")?),
        };
        match table
            .hand
            .iter()
            .chain(&table.pile)
            .find(|name| self.card(name).is_err())
        {
            Some(name) => Err(format!(
                "the saved game has a card `{name}` that the level has not"
            )),
            None => Ok(table),
        }
    }
}

/// Goes through all answers from where a run stopped.
fn follow(
    card: &Card,
    on: &Name,
    ran: Ran,
    answers: &mut Vec<Option<Name>>,
    mut events: Vec<Event>,
    ways: &mut Vec<Way>,
) {
    let Ran {
        table,
        events: more,
        stop,
    } = ran;
    events.extend(more);
    let end = match stop {
        Stop::Done => End::Done,
        Stop::Failed(why) => End::Failed(why),
        Stop::PastLimit(why) => {
            events.clear();
            End::PastLimit(why)
        }
        Stop::Waits(waiting) => {
            for choice in waiting.of.iter().cloned().map(Some).chain([None]) {
                answers.push(choice.clone());
                let ran = card::go_on(card, &table, &waiting, choice);
                follow(card, on, ran, answers, events.clone(), ways);
                answers.pop();
            }
            return;
        }
    };
    ways.push(Way {
        on: on.clone(),
        answers: answers.clone(),
        events,
        end,
        table,
    });
}

fn table_to_value(table: &Table) -> Value {
    Value::Record(data::record([
        (
            "stacks",
            level::whole_numbers(table.stacks.iter().map(|stack| &stack.height)),
        ),
        ("force", Value::Int(table.force.into())),
        ("hand", names(&table.hand)),
        ("pile", names(&table.pile)),
        ("played", Value::Int(table.played.into())),
        ("random", data::of_bits(table.random.0)),
    ]))
}
