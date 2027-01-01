//! What lies on the table, and what can happen to it.

use crate::random::Random;
use cotl_core::{Failure, FailureCode, Record, Value};
use std::fmt;
use std::rc::Rc;

/// The name of a card or of a stack.
pub type Name = Rc<str>;

/// The highest that a stack can be. What is put on it beyond that falls off.
pub const HIGHEST: u32 = 20;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stack {
    pub name: Name,
    pub height: u32,
}

/// The table: all that a card can read or change.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Table {
    pub stacks: Vec<Stack>,
    pub force: u32,
    pub hand: Vec<Name>,
    /// The cards still to be drawn, the next one first.
    pub pile: Vec<Name>,
    /// How many cards were played to their end.
    pub played: u32,
    /// Where the numbers still to come begin.
    pub random: Random,
}

/// One change, in the order in which it happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Played {
        card: Name,
        on: Name,
        cost: u32,
        force: u32,
    },
    Knocked {
        at: Name,
        blocks: u32,
        height: u32,
    },
    Added {
        at: Name,
        blocks: u32,
        height: u32,
    },
    Drew {
        card: Name,
    },
    PileEmpty,
    Refunded {
        back: u32,
        force: u32,
    },
    Rolled {
        sides: u32,
        number: u32,
    },
    Asked {
        of: Vec<Name>,
    },
    Picked {
        stack: Option<Name>,
    },
}

impl fmt::Display for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Played {
                card,
                on,
                cost,
                force,
            } => {
                write!(f, "played {card} on {on} for {cost}, {force} force left")
            }
            Event::Knocked { at, blocks, height } => {
                write!(f, "knocked {blocks} out of {at}, {height} left")
            }
            Event::Added { at, blocks, height } => write!(f, "put {blocks} on {at}, {height} now"),
            Event::Drew { card } => write!(f, "drew {card}"),
            Event::PileEmpty => write!(f, "drew nothing, the pile is empty"),
            Event::Refunded { back, force } => write!(f, "gave {back} force back, {force} now"),
            Event::Rolled { sides, number } => write!(f, "rolled {number} of {sides}"),
            Event::Asked { of } => write!(f, "asked for one of {}", of.join(", ")),
            Event::Picked { stack: Some(stack) } => write!(f, "picked {stack}"),
            Event::Picked { stack: None } => write!(f, "picked none"),
        }
    }
}

impl fmt::Display for Table {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for stack in &self.stacks {
            write!(f, "{} {}  ", stack.name, stack.height)?;
        }
        let (hand, pile) = (self.hand.join(" "), self.pile.join(" "));
        write!(f, "force {}  hand [{hand}]  pile [{pile}]", self.force)
    }
}

impl Table {
    /// Whether every stack is at 0.
    pub fn won(&self) -> bool {
        self.stacks.iter().all(|stack| stack.height == 0)
    }

    /// The names of the stacks that stand. One at 0 is gone.
    pub fn standing(&self) -> impl Iterator<Item = &Name> {
        self.stacks
            .iter()
            .filter(|stack| stack.height > 0)
            .map(|stack| &stack.name)
    }

    /// The name of a stack that stands, as the table holds it.
    pub fn stands(&self, name: &str) -> Option<Name> {
        self.standing().find(|stack| ***stack == *name).cloned()
    }

    /// The stacks that `pick` offers.
    pub(crate) fn offers(&self, args: &Record) -> Vec<Name> {
        let but = match args.get_str("other_than") {
            Some(Value::Text(name)) => name.as_str(),
            _ => "",
        };
        self.standing()
            .filter(|name| ***name != *but)
            .cloned()
            .collect()
    }

    /// The value of a fact of the pack.
    pub(crate) fn fact(&self, name: &str, args: &[Value]) -> Result<Value, Box<Failure>> {
        Ok(match (name, args) {
            ("force", _) => Value::Int(self.force.into()),
            ("played", _) => Value::Int(self.played.into()),
            ("stacks", _) => names(self.standing()),
            ("height", [Value::Text(stack)]) => {
                let found = self.stacks.iter().find(|one| *one.name == *stack.as_str());
                let Some(found) = found else {
                    let why = format!("there is no stack `{}`", stack.as_str());
                    return Err(Failure::new(FailureCode::NotThere, why));
                };
                Value::Int(found.height.into())
            }
            _ => {
                let why = format!("the table has no fact `{name}`");
                return Err(Failure::new(FailureCode::Refused, why));
            }
        })
    }

    /// Does an action of the pack. What it changed is added to the events.
    pub(crate) fn act(
        &mut self,
        action: &str,
        args: &Record,
        events: &mut Vec<Event>,
    ) -> Result<Value, Box<Failure>> {
        match action {
            "knock" => {
                let stack = self.stack(args)?;
                let blocks = count(args, "blocks").min(stack.height);
                stack.height -= blocks;
                let (at, height) = (stack.name.clone(), stack.height);
                if blocks > 0 {
                    events.push(Event::Knocked { at, blocks, height });
                }
                Ok(Value::Int(blocks.into()))
            }
            "add" => {
                let stack = self.stack(args)?;
                let blocks = count(args, "blocks").min(HIGHEST - stack.height);
                stack.height += blocks;
                let (at, height) = (stack.name.clone(), stack.height);
                if blocks > 0 {
                    events.push(Event::Added { at, blocks, height });
                }
                Ok(Value::Int(height.into()))
            }
            "draw" => {
                let mut drawn = 0;
                for _ in 0..count(args, "cards") {
                    if self.pile.is_empty() {
                        events.push(Event::PileEmpty);
                        break;
                    }
                    let card = self.pile.remove(0);
                    events.push(Event::Drew { card: card.clone() });
                    self.hand.push(card);
                    drawn += 1;
                }
                Ok(Value::Int(drawn))
            }
            "refund" => {
                let back = count(args, "force").min(99 - self.force.min(99));
                self.force += back;
                if back > 0 {
                    let force = self.force;
                    events.push(Event::Refunded { back, force });
                }
                Ok(Value::Int(self.force.into()))
            }
            "roll" => {
                let sides = count(args, "sides").max(1);
                let number = 1 + self.random.below(sides.into()) as u32;
                events.push(Event::Rolled { sides, number });
                Ok(Value::Int(number.into()))
            }
            _ => {
                let why = format!("the table has no action `{action}`");
                Err(Failure::new(FailureCode::Refused, why))
            }
        }
    }

    fn stack(&mut self, args: &Record) -> Result<&mut Stack, Box<Failure>> {
        let name = match args.get_str("at") {
            Some(Value::Text(name)) => name.as_str(),
            _ => "",
        };
        let found = self.stacks.iter_mut().find(|stack| *stack.name == *name);
        match found {
            Some(stack) if stack.height > 0 => Ok(stack),
            Some(_) => Err(Failure::new(
                FailureCode::NotThere,
                format!("the stack `{name}` is gone"),
            )),
            None => Err(Failure::new(
                FailureCode::NotThere,
                format!("there is no stack `{name}`"),
            )),
        }
    }
}

/// The pack holds these arguments to whole numbers between bounds before the game sees them.
fn count(args: &Record, name: &str) -> u32 {
    match args.get_str(name) {
        Some(Value::Int(number)) => u32::try_from(*number).unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn names<'a>(of: impl IntoIterator<Item = &'a Name>) -> Value {
    Value::list(of.into_iter().map(|name| Value::text(&**name)).collect())
}
