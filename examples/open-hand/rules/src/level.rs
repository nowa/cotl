//! A level: the stacks, the force, the cards in the hand and in the pile, and the texts of the cards.

use crate::data;
use crate::random::Random;
use crate::table::{HIGHEST, Name, Stack, Table, names};
use cotl_core::{Record, Value};
use std::rc::Rc;

/// The stacks of a level have these names, in this order.
pub const STACKS: [&str; 4] = ["round", "square", "arch", "leaf"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    pub name: Name,
    /// Where the numbers of its dice begin.
    pub seed: u64,
    pub force: u32,
    pub stacks: Vec<u32>,
    pub hand: Vec<Name>,
    pub pile: Vec<Name>,
    /// Each card of the hand and of the pile once, with the text of its file.
    pub cards: Vec<(Name, Rc<str>)>,
}

impl Level {
    /// Reads a level from JSON. `text` gives the file of a card by its name.
    pub fn read(
        json: &str,
        text: &mut dyn FnMut(&str) -> Result<String, String>,
    ) -> Result<Self, String> {
        let mut level = Self::of(&data::read(json)?)?;
        for name in level.hand.iter().chain(&level.pile) {
            if !level.cards.iter().any(|(had, _)| had == name) {
                let text = text(name).map_err(|why| format!("the card `{name}`: {why}"))?;
                level.cards.push((name.clone(), text.into()));
            }
        }
        Ok(level)
    }

    /// The level of a saved game, which holds the texts itself.
    pub(crate) fn saved(of: &Record) -> Result<Self, String> {
        let mut level = Self::of(of)?;
        for card in data::records(of, "cards")? {
            level.cards.push((
                data::text(card, "name")?.into(),
                data::text(card, "text")?.into(),
            ));
        }
        let has = |name: &Name| level.cards.iter().any(|(had, _)| had == name);
        match level.hand.iter().chain(&level.pile).find(|name| !has(name)) {
            Some(name) => Err(format!("the card `{name}` has no text")),
            None => Ok(level),
        }
    }

    fn of(of: &Record) -> Result<Self, String> {
        let level = Level {
            name: data::text(of, "level")?.into(),
            seed: data::whole(of, "seed", u32::MAX)?.into(),
            force: data::whole(of, "force", 99)?,
            stacks: heights(of)?,
            hand: data::names(of, "hand")?,
            pile: data::names(of, "pile")?,
            cards: Vec::new(),
        };
        if level.stacks.contains(&0) {
            return Err("a stack has a block at least".into());
        }
        Ok(level)
    }

    /// The same level, but for the texts of the cards.
    pub fn is_as(&self, other: &Level) -> bool {
        let but_texts = |level: &Level| Level {
            cards: Vec::new(),
            ..level.clone()
        };
        but_texts(self) == but_texts(other)
    }

    /// The table at the start of a game.
    pub(crate) fn table(&self) -> Table {
        Table {
            stacks: stacks(&self.stacks),
            force: self.force,
            hand: self.hand.clone(),
            pile: self.pile.clone(),
            played: 0,
            random: Random(self.seed),
        }
    }

    pub(crate) fn to_value(&self) -> Value {
        let cards = self.cards.iter().map(|(name, text)| {
            Value::Record(data::record([
                ("name", Value::text(&**name)),
                ("text", Value::text(&**text)),
            ]))
        });
        Value::Record(data::record([
            ("level", Value::text(&*self.name)),
            ("seed", Value::Int(self.seed as i64)),
            ("force", Value::Int(self.force.into())),
            ("stacks", whole_numbers(self.stacks.iter())),
            ("hand", names(&self.hand)),
            ("pile", names(&self.pile)),
            ("cards", Value::list(cards.collect())),
        ]))
    }
}

/// The stacks of these heights, each with its name.
pub(crate) fn stacks(heights: &[u32]) -> Vec<Stack> {
    let named = STACKS.iter().zip(heights);
    let stack = |(name, height): (&&str, &u32)| Stack {
        name: (*name).into(),
        height: *height,
    };
    named.map(stack).collect()
}

/// The heights of the stacks, as a level and a saved table write them.
pub(crate) fn heights(of: &Record) -> Result<Vec<u32>, String> {
    let heights = data::list(of, "stacks")?.iter().map(|one| match one {
        Value::Int(height) if (0..=i64::from(HIGHEST)).contains(height) => Ok(*height as u32),
        _ => Err(format!("a stack has no more than {HIGHEST} blocks")),
    });
    let heights: Vec<u32> = heights.collect::<Result<_, _>>()?;
    if (1..=STACKS.len()).contains(&heights.len()) {
        Ok(heights)
    } else {
        Err(format!("there are one to {} stacks", STACKS.len()))
    }
}

pub(crate) fn whole_numbers<'a>(all: impl Iterator<Item = &'a u32>) -> Value {
    Value::list(all.map(|one| Value::Int((*one).into())).collect())
}
