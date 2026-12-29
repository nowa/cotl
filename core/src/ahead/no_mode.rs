//! A rule that answers and whose head names no `mode` (RFC 0017, "The language: rules").
//!
//! An event whose pack says `answers` is a question: whoever sets it off waits for what
//! comes. A rule is in the mode `single` where its head names none, so while a run of it
//! waits, the next question is passed over and has no answer of this rule. For a rule that
//! denies, that is a door left open. In which branch the run waits makes no difference,
//! since the rule is not set off at all as long as its run goes on.

use super::Look;
use crate::finding::{Code, Found};
use crate::form::{BlockAt, Callee, Form, Rule, Step};
use crate::host::{Host, Mounted};
use crate::span::Span;
use crate::tables::HashMap;

impl Look<'_, '_, '_> {
    /// Warns of each rule for an event with answers that names no `mode` and may wait.
    pub(super) fn no_mode(&mut self) {
        let form = self.form;
        let Some(host) = self.ahead.host else { return };
        let is_asked = |rule: &Rule| {
            let mut events = rule
                .triggers
                .iter()
                .map(|trigger| host.event(&trigger.event));
            events.any(|event| matches!(event, Mounted::Here(event) if !event.answers.is_empty()))
        };
        let without = form.rules.iter().filter_map(|rule| {
            let head = rule.without_mode.filter(|_| is_asked(rule))?;
            Some((rule, head))
        });
        let without: Vec<(&Rule, Span)> = without.collect();
        if without.is_empty() {
            return;
        }
        let mut waits = Waits {
            forms: self.forms,
            own: form,
            host,
            numbers: HashMap::default(),
            actions: Vec::new(),
        };
        let places: Vec<Vec<Place<'_>>> = without
            .iter()
            .map(|(rule, _)| waits.places(form, form.actions[rule.then as usize].block))
            .collect();
        let waits = waits.that_wait();
        for ((rule, head), places) in without.into_iter().zip(places) {
            // What `held` is made of has no word of its own in the text, as `every` has.
            let place = if rule.held {
                "held"
            } else {
                let first = places
                    .iter()
                    .filter(|place| place.uses.is_none_or(|action| waits[action]))
                    .min_by_key(|place| place.span.start);
                let Some(first) = first else { continue };
                first.name
            };
            self.found.keep(
                Found::warning(
                    Code::NoMode,
                    head,
                    format!("a run of this rule may wait at `{place}`, and until it ends the rule passes over each event that comes: that event has no answer of this rule"),
                )
                .hint("write `mode parallel 64` in the head, before a `when`: each event then has a run of its own, 64 at a time; or write `mode single`, where such events are meant to be passed over"),
            );
        }
    }
}

/// A step at which a run may wait.
struct Place<'l> {
    span: Span,
    /// What the text has there: a word of the language, or the name of an action.
    name: &'l str,
    /// Where it uses an action of a file: its number, since the run waits only where that
    /// action does.
    uses: Option<usize>,
}

/// The actions of files that the rules use, each of them once: rules share actions, and
/// actions use one another, in a ring too. Each is read once, and what waits is then
/// carried back from each to those that use it. So all of it takes the time of reading the
/// files once, however many rules there are.
struct Waits<'l> {
    forms: &'l [Form],
    own: &'l Form,
    host: &'l Host,
    /// The number of each action, by that of its file and its own there.
    numbers: HashMap<(u32, u32), usize>,
    /// The actions by their number, each with those that use it.
    actions: Vec<((u32, u32), Vec<usize>)>,
}

impl<'l> Waits<'l> {
    /// The number of an action, which is a new one where it was not met.
    fn number(&mut self, action: (u32, u32)) -> usize {
        let next = self.actions.len();
        let number = *self.numbers.entry(action).or_insert(next);
        if number == next {
            self.actions.push((action, Vec::new()));
        }
        number
    }

    /// The steps of a block, and of the blocks inside it, at which a run may wait.
    fn places(&mut self, form: &'l Form, block: BlockAt) -> Vec<Place<'l>> {
        let mut places = Vec::new();
        form.each_step(block, |step, span| {
            #[cfg(test)]
            tests::READ.set(tests::READ.get() + 1);
            let (name, uses) = match step {
                Step::Call(call) => {
                    let (name, uses) = match &call.action {
                        Callee::OfPack { action, .. } => {
                            let name = &*form.pack_actions[*action as usize].name;
                            (self.waits(name).then_some(name), None)
                        }
                        Callee::OfFile { form, action, .. } => {
                            let of = self.forms.get(*form as usize).unwrap_or(self.own);
                            let name = &*of.actions[*action as usize].name;
                            (Some(name), Some(self.number((*form, *action))))
                        }
                    };
                    // The wait before another try is one, whatever the action does.
                    if call
                        .retry
                        .as_ref()
                        .is_some_and(|retry| retry.wait.is_some())
                    {
                        (Some("retry"), None)
                    } else {
                        (name, uses)
                    }
                }
                Step::Wait(_) => (Some("wait"), None),
                Step::Every(_) => (Some("every"), None),
                Step::WaitUntil { .. } => (Some("wait until"), None),
                Step::ForStream { fact, .. } => (Some(&*form.facts[*fact as usize]), None),
                _ => (None, None),
            };
            if let Some(name) = name {
                places.push(Place { span, name, uses });
            }
        });
        places
    }

    /// Whether a run may wait at a use of an action of a pack. One that the place has not is
    /// an error of its own.
    fn waits(&self, name: &str) -> bool {
        matches!(self.host.action(name), Mounted::Here(action) if action.waits)
    }

    /// Whether a run may wait in each of the actions, itself or in one that it uses.
    fn that_wait(mut self) -> Vec<bool> {
        let mut waits = Vec::new();
        // The list grows by the actions that each one uses.
        while let Some(&((file, action), _)) = self.actions.get(waits.len()) {
            let user = waits.len();
            // The file itself has the number after those of the files that it uses.
            let form = self.forms.get(file as usize).unwrap_or(self.own);
            let places = self.places(form, form.actions[action as usize].block);
            waits.push(places.iter().any(|place| place.uses.is_none()));
            for used in places.iter().filter_map(|place| place.uses) {
                self.actions[used].1.push(user);
            }
        }
        let mut open: Vec<usize> = (0..waits.len()).filter(|&at| waits[at]).collect();
        while let Some(number) = open.pop() {
            for &user in &self.actions[number].1 {
                if !std::mem::replace(&mut waits[user], true) {
                    open.push(user);
                }
            }
        }
        waits
    }
}

#[cfg(test)]
mod tests;
