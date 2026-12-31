//! A `stop` where `return none` was meant (RFC 0017, "The language: steps").
//!
//! `stop` ends the whole run, in whatever action it stands. An action that looks first
//! whether it has anything to do, and stops where it has not, ends what used it as well.
//! Nothing says so: the run ends as done, and what was left of the other steps is not
//! done. So a `stop` of that shape is told where a step of the same file loses by it.
//!
//! The shape is a narrow one. A `stop` behind the first use of an action, one in the
//! `else` of a call and one in an action that does nothing but look and stop are what
//! people write who mean the whole run.

use super::Finder;
use crate::finding::{Code, Found};
use crate::span::{Lines, Span};
use crate::tables::HashMap;
use crate::tree::{Action, Block, Else, File, ItemKind, Step, StepKind, Then};

/// What uses an action and has something left to do after it.
#[derive(Clone, Copy)]
struct Loses<'a> {
    /// The action that uses it, or `None` for a rule.
    user: Option<&'a str>,
    /// Where the step stands that uses it.
    at: Span,
}

impl<'a> Finder<'a> {
    /// Warns of each `stop` of the file that ends more than its own action.
    pub(super) fn stops(&mut self, file: &'a File) {
        let mut stops: HashMap<&str, Vec<Span>> = HashMap::default();
        for item in &file.items {
            if let ItemKind::Action(action) = &item.kind {
                let found = stops_at_its_head(action);
                if !found.is_empty() {
                    stops.insert(&action.name.text, found);
                }
            }
        }
        if stops.is_empty() {
            return;
        }
        // The first use of each that loses by it, in the order of the text.
        let mut losers: HashMap<&str, Loses<'a>> = HashMap::default();
        for item in &file.items {
            let (user, block) = match &item.kind {
                ItemKind::Action(action) => (Some(&*action.name.text), &action.block),
                ItemKind::Rule(rule) => match &rule.then {
                    Then::Steps(block) => (None, block),
                    Then::Value(_) => continue,
                },
                _ => continue,
            };
            uses_with_more_to_do(block, false, &mut |name, at| {
                if let Some((name, _)) = stops.get_key_value(name) {
                    losers.entry(name).or_insert(Loses { user, at });
                }
            });
        }
        if losers.is_empty() {
            return;
        }
        let lines = Lines::new(self.source);
        for item in &file.items {
            let ItemKind::Action(action) = &item.kind else {
                continue;
            };
            let name = &*action.name.text;
            let Some(Loses { user, at }) = losers.get(name).copied() else {
                continue;
            };
            let line = lines.position(at.start).line;
            let user = user.map_or_else(|| "the rule".to_owned(), |user| format!("`{user}`"));
            // An action that stands twice in the file is an error of it, and is told of
            // once here.
            for span in stops.remove(name).unwrap_or_default() {
                let message = format!(
                    "`stop` ends the whole run, and {user} has more to do after it uses `{name}` on line {line}"
                );
                let hint = format!("`return none` ends `{name}` alone");
                self.report(Found::warning(Code::StopsCaller, span, message).hint(hint));
            }
        }
    }
}

/// The `stop`s in those `if`s of an action that come before its first use of an action,
/// each with a step of the action after the `if`. An `if` inside such an `if` is one with
/// it, and a `match` is an `if`. A `stop` in a loop or in the `else` of a call is not of this shape.
fn stops_at_its_head(action: &Action) -> Vec<Span> {
    let mut stops = Vec::new();
    // The last step has none after it.
    let steps = action
        .block
        .steps
        .split_last()
        .map_or(&[][..], |(_, before)| before);
    for step in steps {
        stops_of_if(step, &mut stops);
        if super::steps::is_in(step, &|kind| matches!(kind, StepKind::Call(_))) {
            break;
        }
    }
    stops
}

fn stops_of_if(step: &Step, stops: &mut Vec<Span>) {
    for step in choices(step).into_iter().flat_map(|block| &block.steps) {
        match step.kind {
            StepKind::Stop => stops.push(step.span),
            _ => stops_of_if(step, stops),
        }
    }
}

/// The blocks of which an `if` or a `match` does one. Of any other step there are none.
fn choices(step: &Step) -> Vec<&Block> {
    match &step.kind {
        StepKind::If { arms, otherwise } => {
            let arms = arms.iter().map(|(_, block)| block);
            arms.chain(otherwise).collect()
        }
        StepKind::Match(of) => super::steps::blocks_of(of).collect(),
        _ => Vec::new(),
    }
}

/// Gives each step of a block that uses an action and that has something left to do after
/// it: a step other than a `stop`, a later element of its own `each`, or a later turn of a
/// loop that it stands in. `follows` says it of what comes after the block.
fn uses_with_more_to_do<'a>(block: &'a Block, follows: bool, found: &mut impl FnMut(&str, Span)) {
    for (at, step) in block.steps.iter().enumerate() {
        let follows = match block.steps.get(at + 1) {
            Some(next) => !matches!(next.kind, StepKind::Stop),
            None => follows,
        };
        let mut inside = |block: &'a Block, follows| uses_with_more_to_do(block, follows, found);
        match &step.kind {
            StepKind::Call(call) => {
                if let Some(Else::Steps(block)) = &call.otherwise {
                    inside(block, follows);
                }
                if let ([name], true) = (&*call.name.words, follows || call.each.is_some()) {
                    found(&name.text, call.name.span());
                }
            }
            StepKind::If { .. } | StepKind::Match(_) => {
                for block in choices(step) {
                    inside(block, follows);
                }
            }
            StepKind::For { block, .. } | StepKind::While { block, .. } => inside(block, true),
            StepKind::WaitUntil {
                otherwise: Some(Else::Steps(block)),
                ..
            } => inside(block, follows),
            // What is put off uses no action that stops: that is an error of the file.
            _ => {}
        }
    }
}
