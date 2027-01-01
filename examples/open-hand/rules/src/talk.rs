//! A game for a page: what it asks is a text of JSON, and so is each answer.
//!
//! Stacks are numbers here, in their order on the table, and the cards have their names.

use crate::card::{Card, Mistake};
use crate::data::{self, record};
use crate::game::{End, Game, Move, Step, Way};
use crate::level::Level;
use crate::table::{Event, Name, Table};
use cotl_core::{Record, Value};
use std::rc::Rc;

/// The game of a page, and the level as it was written.
#[derive(Default)]
pub struct Talk {
    game: Option<(Game, Rc<Level>)>,
}

impl Talk {
    /// Answers one question. What is wrong with it is `{"wrong": …}`, and then nothing has changed.
    ///
    /// | `do` | takes | gives |
    /// |---|---|---|
    /// | `open` | `level`, `cards`, `texts`, `save` | the state, and `taken_back` |
    /// | `play` | `card`, `on` | `events`, `end` and the state |
    /// | `choose` | `stack` or `null` | the same |
    /// | `change` | `card`, `text` | the same |
    /// | `undo` | | the state |
    /// | `preview` | `card` | `ways`, for each stack and each answer |
    /// | `choices` | | `ways`, for each answer to the card that waits |
    /// | `read` | `card`, `text` | `mistakes`, and where there is no error `cost` and `uses` |
    ///
    /// `texts` has the cards that a person changed, and `save` is the `save` of a state. `taken_back`
    /// names the card that waited in that save, where its text is another one now: it is in the hand
    /// again, and the table is as it was before it.
    pub fn ask(&mut self, question: &str) -> String {
        let answer = data::read(question).and_then(|question| self.answer(&question));
        let answer = answer.unwrap_or_else(|why| record([("wrong", Value::text(why))]));
        String::from_utf8(data::write(&answer)).expect("JSON is a text")
    }

    fn answer(&mut self, of: &Record) -> Result<Record, String> {
        match data::text(of, "do")? {
            "open" => {
                let taken_back = self.open(of)?;
                let mut state = self.state()?;
                let name = taken_back.map_or(Value::None, |name| Value::text(&*name));
                state.set("taken_back".into(), name);
                Ok(state)
            }
            "play" => {
                let on = data::whole(of, "on", 9)? as usize;
                let game = self.game()?;
                let on = game
                    .table()
                    .stacks
                    .get(on)
                    .ok_or("there is no such stack")?
                    .name
                    .clone();
                let step = game.play(data::text(of, "card")?, &on);
                self.step(step.map_err(|why| why.to_string())?)
            }
            "choose" => {
                let game = self.game()?;
                let stack = match data::field(of, "stack")? {
                    Value::Int(at) => {
                        let stack = usize::try_from(*at)
                            .ok()
                            .and_then(|at| game.table().stacks.get(at));
                        Some(stack.ok_or("there is no such stack")?.name.clone())
                    }
                    _ => None,
                };
                let step = game.choose(stack.as_deref());
                self.step(step.map_err(|why| why.to_string())?)
            }
            "change" => {
                let step = self
                    .game()?
                    .change(data::text(of, "card")?, data::text(of, "text")?);
                self.step(step.map_err(|why| why.to_string())?)
            }
            "undo" => {
                self.game()?.undo(1).map_err(|why| why.to_string())?;
                self.state()
            }
            "preview" => {
                let ways = self.game()?.preview(data::text(of, "card")?);
                self.ways(&ways.map_err(|why| why.to_string())?)
            }
            "choices" => {
                let ways = self.game()?.preview_choices();
                self.ways(&ways.map_err(|why| why.to_string())?)
            }
            "read" => Ok(read(
                &data::text(of, "card")?.into(),
                data::text(of, "text")?,
            )),
            other => Err(format!("`{other}` is nothing that can be asked")),
        }
    }

    fn game(&mut self) -> Result<&mut Game, String> {
        self.game
            .as_mut()
            .map(|(game, _)| game)
            .ok_or("no level is open".into())
    }

    fn open(&mut self, of: &Record) -> Result<Option<Name>, String> {
        let (Value::Record(level), Value::Record(cards)) =
            (data::field(of, "level")?, data::field(of, "cards")?)
        else {
            return Err("`level` and `cards` are objects".into());
        };
        let level = String::from_utf8(data::write(level)).map_err(|why| why.to_string())?;
        let text = |from: &Record, name: &str| data::text(from, name).map(str::to_owned);
        let written = Level::read(&level, &mut |name| text(cards, name))?;
        let now = match of.get_str("texts") {
            Some(Value::Record(texts)) => Level::read(&level, &mut |name| {
                text(texts, name).or_else(|_| text(cards, name))
            })?,
            _ => written.clone(),
        };
        let saved = match of.get_str("save") {
            Some(Value::Text(save)) => Game::read(save.as_str().as_bytes(), &now).ok(),
            _ => None,
        };
        let (game, changes) = match saved {
            Some(saved) => saved,
            None => {
                let game = Game::new(Rc::new(now)).map_err(|found| found[0].to_string())?;
                (game, Vec::new())
            }
        };
        self.game = Some((game, Rc::new(written)));
        let taken_back = changes.into_iter().find(|(_, step)| {
            let end = step.as_ref().map(|step| &step.end);
            matches!(end, Ok(End::Changed { taken_back: true }))
        });
        Ok(taken_back.map(|(name, _)| name))
    }

    fn state(&self) -> Result<Record, String> {
        let (game, written) = self.game.as_ref().ok_or("no level is open")?;
        let table = game.table();
        let all =
            |names: &[Name]| Value::list(names.iter().map(|name| Value::text(&**name)).collect());
        let waiting = game.waiting().map_or(Value::None, |waiting| {
            let of = waiting.of.iter().map(|name| number(table, name)).collect();
            Value::Record(record([
                ("card", Value::text(&*waiting.card)),
                ("on", number(table, &waiting.on)),
                ("of", Value::list(of)),
            ]))
        });
        let cards = game.cards().iter().map(|card| {
            let text = written.cards.iter().find(|(name, _)| *name == card.name);
            let is_changed = text.is_none_or(|(_, text)| *text != card.text);
            Value::Record(record([
                ("name", Value::text(&*card.name)),
                ("cost", Value::Int(card.cost.into())),
                ("text", Value::text(&*card.text)),
                ("changed", Value::bool(is_changed)),
                ("uses", uses(card)),
            ]))
        });
        let moves = game.moves().iter().filter_map(|one| match one {
            Move::Play { card, on } => Some(record([
                ("card", Value::text(&**card)),
                ("on", number(table, on)),
            ])),
            Move::Choose(stack) => {
                let stack = stack
                    .as_ref()
                    .map_or(Value::None, |stack| number(table, stack));
                Some(record([("stack", stack)]))
            }
            Move::Change { .. } => None,
        });
        let save = String::from_utf8(game.to_bytes()).map_err(|why| why.to_string())?;
        Ok(record([
            ("stacks", heights(table)),
            ("force", Value::Int(table.force.into())),
            ("hand", all(&table.hand)),
            ("pile", all(&table.pile)),
            ("waiting", waiting),
            ("won", Value::bool(table.won())),
            ("done", Value::Int(game.moves().len() as i64)),
            ("moves", Value::list(moves.map(Value::Record).collect())),
            ("cards", Value::list(cards.collect())),
            ("save", Value::text(save)),
        ]))
    }

    fn step(&self, step: Step) -> Result<Record, String> {
        let mut told = self.state()?;
        let (game, _) = self.game.as_ref().ok_or("no level is open")?;
        told.set("events".into(), events(game.table(), &step.events));
        told.set("end".into(), end(&step.end));
        Ok(told)
    }

    fn ways(&self, ways: &[Way]) -> Result<Record, String> {
        let (game, _) = self.game.as_ref().ok_or("no level is open")?;
        let table = game.table();
        let ways = ways.iter().map(|way| {
            let answers = way.answers.iter();
            let answers = answers.map(|one| {
                one.as_ref()
                    .map_or(Value::None, |stack| number(table, stack))
            });
            Value::Record(record([
                ("on", number(table, &way.on)),
                ("answers", Value::list(answers.collect())),
                ("events", events(table, &way.events)),
                ("end", end(&way.end)),
                ("stacks", heights(&way.table)),
                ("force", Value::Int(way.table.force.into())),
            ]))
        });
        Ok(record([("ways", Value::list(ways.collect()))]))
    }
}

fn read(name: &Name, text: &str) -> Record {
    let told = |found: &[Mistake]| {
        let one = |one: &Mistake| {
            let hint = one
                .hint
                .as_ref()
                .map_or(Value::None, |hint| Value::text(&**hint));
            Value::Record(record([
                ("line", Value::Int(one.line.into())),
                ("column", Value::Int(one.column.into())),
                ("error", Value::bool(one.is_error)),
                ("code", Value::text(&*one.code)),
                ("message", Value::text(&*one.message)),
                ("hint", hint),
            ]))
        };
        Value::list(found.iter().map(one).collect())
    };
    match Card::read(name, text) {
        Err(found) => record([("mistakes", told(&found))]),
        Ok(card) => record([
            ("mistakes", told(&card.warnings)),
            ("cost", Value::Int(card.cost.into())),
            ("uses", uses(&card)),
        ]),
    }
}

/// Each use of an action that the file can reach, as it is written there.
fn uses(card: &Card) -> Value {
    let reach = card.reach().unwrap_or_default();
    let uses = reach.iter().flat_map(|one| &one.uses);
    Value::list(uses.map(|one| Value::text(&**one)).collect())
}

fn number(table: &Table, name: &Name) -> Value {
    let at = table.stacks.iter().position(|stack| stack.name == *name);
    at.map_or(Value::None, |at| Value::Int(at as i64))
}

fn heights(table: &Table) -> Value {
    let heights = table
        .stacks
        .iter()
        .map(|stack| Value::Int(stack.height.into()));
    Value::list(heights.collect())
}

fn events(table: &Table, all: &[Event]) -> Value {
    let whole = |number: &u32| Value::Int((*number).into());
    let one = |event: &Event| {
        Value::Record(match event {
            Event::Played {
                card,
                on,
                cost,
                force,
            } => record([
                ("kind", Value::text("played")),
                ("card", Value::text(&**card)),
                ("on", number(table, on)),
                ("cost", whole(cost)),
                ("force", whole(force)),
            ]),
            Event::Knocked { at, blocks, height } => record([
                ("kind", Value::text("knocked")),
                ("at", number(table, at)),
                ("blocks", whole(blocks)),
                ("height", whole(height)),
            ]),
            Event::Added { at, blocks, height } => record([
                ("kind", Value::text("added")),
                ("at", number(table, at)),
                ("blocks", whole(blocks)),
                ("height", whole(height)),
            ]),
            Event::Drew { card } => record([
                ("kind", Value::text("drew")),
                ("card", Value::text(&**card)),
            ]),
            Event::PileEmpty => record([("kind", Value::text("pile_empty"))]),
            Event::Refunded { back, force } => record([
                ("kind", Value::text("refunded")),
                ("back", whole(back)),
                ("force", whole(force)),
            ]),
            Event::Rolled { sides, number } => record([
                ("kind", Value::text("rolled")),
                ("sides", whole(sides)),
                ("number", whole(number)),
            ]),
            Event::Asked { of } => {
                let of = of.iter().map(|name| number(table, name)).collect();
                record([("kind", Value::text("asked")), ("of", Value::list(of))])
            }
            Event::Picked { stack } => {
                let stack = stack
                    .as_ref()
                    .map_or(Value::None, |stack| number(table, stack));
                record([("kind", Value::text("picked")), ("stack", stack)])
            }
        })
    };
    Value::list(all.iter().map(one).collect())
}

fn end(end: &End) -> Value {
    let (kind, why) = match end {
        End::Done => ("done", ""),
        End::Failed(why) => ("failed", &**why),
        End::Waits(_) => ("waits", ""),
        End::PastLimit(why) => ("past_limit", &**why),
        End::Changed { .. } => ("changed", ""),
    };
    Value::Record(record([
        ("kind", Value::text(kind)),
        ("why", Value::text(why)),
    ]))
}
