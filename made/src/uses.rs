//! Functions and `let`s that use one another, written in any order.
//!
//! What is known ahead of a value goes from one function to the next, and what a file says
//! first is not what is known first. So here a function may stand before those that it uses,
//! its head names no type, or one, or it takes nothing, and a `let` may stand among them.

use std::fmt::Write as _;

use crate::{Choices, Numbers};

/// What a parameter takes.
enum Takes {
    /// Any value.
    Any,
    /// An `int`.
    Int,
    /// Any value, and one is written after its `=`.
    OrElse(String),
}

/// A function or a `let` that those behind it may use.
struct Item {
    name: String,
    /// `None` for a `let`.
    params: Option<Vec<Takes>>,
}

struct Maker<'a> {
    choices: &'a mut dyn Choices,
    items: Vec<Item>,
}

impl Maker<'_> {
    /// A value of any kind, with names that hold one.
    fn value(&mut self, names: &[&str], room: usize) -> String {
        let choice = self.choices.below(if room == 0 { 4 } else { 14 });
        match choice {
            0 => ["1", "2", "true", "0.5", "\"t\""][self.choices.below(5)].to_owned(),
            1..=3 if !names.is_empty() => names[self.choices.below(names.len())].to_owned(),
            1..=3 => self.choices.below(4).to_string(),
            4 | 5 => {
                let operator = ["+", "*", "/", "==", "<"][self.choices.below(5)];
                let left = self.value(names, room - 1);
                format!("({left} {operator} {})", self.value(names, room - 1))
            }
            6 => {
                let left = self.value(names, 0);
                let right = self.value(names, 0);
                let then = self.value(names, room - 1);
                let otherwise = self.value(names, room - 1);
                format!("(if {left} == {right} then {then} else {otherwise})")
            }
            _ => self.used(names, room),
        }
    }

    /// A use of an item that stands before this one in the order of what is computed.
    fn used(&mut self, names: &[&str], room: usize) -> String {
        if self.items.is_empty() {
            return self.value(names, 0);
        }
        // The last ones are used most: so rows of functions come about.
        let back = self
            .choices
            .below(self.items.len())
            .min(self.choices.below(4));
        let at = self.items.len() - 1 - back;
        let name = self.items[at].name.clone();
        let Some(params) = &self.items[at].params else {
            return name;
        };
        let takes: Vec<(bool, bool)> = params
            .iter()
            .map(|it| (matches!(it, Takes::Int), matches!(it, Takes::OrElse(_))))
            .collect();
        let mut args = Vec::new();
        for (is_int, may_be_left_out) in takes {
            if may_be_left_out && self.choices.chance(50) {
                break;
            }
            // One that is written decides which version is asked for, or that none is.
            let value = match self.choices.below(3) {
                0 => self.value(names, room - 1),
                _ => ["1", "2", "true", "\"t\""][self.choices.below(4)].to_owned(),
            };
            // A number that is computed: another value that is written is refused ahead.
            args.push(if is_int {
                format!("0 + {value}")
            } else {
                value
            });
        }
        format!("{name}({})", args.join(", "))
    }
}

/// A file of functions and `let`s in any order, none of which uses itself.
pub fn file(choices: &mut dyn Choices) -> String {
    let count = 3 + choices.below(8);
    let mut maker = Maker {
        choices,
        items: Vec::new(),
    };
    let mut lines: Vec<String> = Vec::new();
    for at in 0..count {
        let line = if maker.choices.chance(20) {
            let name = format!("v{at}");
            let value = maker.value(&[], 2);
            let line = format!("let {name} = {value}");
            maker.items.push(Item { name, params: None });
            line
        } else {
            let name = format!("f{at}");
            let params: Vec<Takes> = match maker.choices.below(6) {
                0 | 1 => Vec::new(),
                2 => vec![Takes::Int],
                3 => vec![Takes::Any],
                _ => vec![Takes::Any, Takes::OrElse(maker.used(&[], 1))],
            };
            let names = &["a", "b"][..params.len()];
            let head: Vec<String> = params
                .iter()
                .zip(names)
                .map(|(takes, name)| match takes {
                    Takes::Any => (*name).to_owned(),
                    Takes::Int => format!("{name}: int"),
                    Takes::OrElse(value) => format!("{name} = {value}"),
                })
                .collect();
            // Many only hand on what another gives.
            let value = match maker.choices.below(3) {
                0 => maker.used(names, 1),
                _ => maker.value(names, 2),
            };
            let line = format!("fn {name}({}) = {value}", head.join(", "));
            maker.items.push(Item {
                name,
                params: Some(params),
            });
            line
        };
        // Any place among those that are written.
        let place = maker.choices.below(lines.len() + 1);
        lines.insert(place, line);
    }
    let mut out = lines.join("\n");
    for at in 0..3 {
        let value = maker.used(&[], 1);
        let _ = write!(out, "\nlet r{at} = {value}");
    }
    out.push('\n');
    out
}

/// The file that a number names.
pub fn file_of(number: u64) -> String {
    let mut numbers = Numbers(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EED_0F05);
    file(&mut numbers)
}
