//! The names of steps (RFC 0017, "The language: steps").

use super::arguments::{Slot, Taker, Written, kind};
use super::only::Of;
use super::values::Stands;
use super::{Called, Finder, Local, PUT_OFF, Unit, WAITS_FOR_CALLS};
use crate::about::{About, Spot};
use crate::elsewhere::step_that_changes;
use crate::finding::{Code, Found};
use crate::host::{Mounted, nearest_within};
use crate::parse::other_language;
use crate::shell::{ShellCode, shell_code};
use crate::span::Span;
use crate::tree::{
    Block, Call, Else, Match, Name, Place, Step, StepKind, TextPart, Value, ValueKind, Word,
};

impl<'a> Finder<'a> {
    pub(super) fn block(&mut self, block: &'a Block) {
        self.open();
        for step in &block.steps {
            self.step(step);
        }
        self.close();
    }

    fn step(&mut self, step: &'a Step) {
        if self.full() {
            return;
        }
        match &step.kind {
            StepKind::Call(call) => self.call_step(call),
            StepKind::Let { name, value } => {
                self.value(value);
                let slot = self.declare(name, Local::Let);
                self.shadow_begins(name, slot, Some(step.span.start));
            }
            StepKind::Set {
                name,
                places,
                value,
                ..
            } => {
                self.step_word(step, "set");
                self.set(name);
                for place in places {
                    if let Place::At(at) = place {
                        self.value(at);
                    }
                }
                self.value(value);
            }
            StepKind::If { arms, otherwise } => {
                for (test, block) in arms {
                    self.value(test);
                    self.block(block);
                }
                if let Some(block) = otherwise {
                    self.block(block);
                }
            }
            StepKind::Match(of) => {
                self.value(&of.of);
                self.cases(of);
                for part in &of.parts {
                    if let Else::Steps(block) = &part.then {
                        self.block(block);
                    }
                }
            }
            StepKind::For {
                name,
                list,
                filter,
                take,
                block,
            } => {
                // The list and the number of `take` are computed once, before any element.
                self.value_at(list, Stands::AFTER_IN);
                if let Some(take) = take {
                    self.value(take);
                }
                self.open_with(name, Local::Element);
                if let Some(filter) = filter {
                    self.value(filter);
                }
                self.block(block);
                self.close();
            }
            StepKind::While { test, block } => {
                self.step_word(step, "while");
                let word = Span {
                    start: step.span.start,
                    end: step.span.start + 5,
                };
                if self.level < 3 {
                    let message = format!(
                        "`while` is of level 3, and the place `{}` is of level {}: here every run ends by its form",
                        self.place(),
                        self.level
                    );
                    let hint = if self.host.place().waits {
                        "`for NAME in LIST { }` goes through a list, `wait until VALUE up to DURATION` waits for something, and `every DURATION` on a rule does its steps again"
                    } else {
                        "`for NAME in LIST { }` goes through a list"
                    };
                    self.report(Found::error(Code::NotHere, word, message).hint(hint));
                }
                self.shadows.condition(self.slots);
                self.value(test);
                self.shadows.turns();
                self.block(block);
                self.shadows_of_loop();
                let waits = has(block, &|kind| {
                    matches!(kind, StepKind::Wait(_) | StepKind::WaitUntil { .. })
                });
                if self.level >= 3
                    && waits
                    && !has(block, &|kind| matches!(kind, StepKind::Call(_)))
                {
                    let message =
                        "this `while` waits and uses no action: it only asks again and again";
                    let hint = "`wait until VALUE up to DURATION` goes on when the value holds, and `retry N wait DURATION` after a call tries the call again";
                    self.report(Found::warning(Code::Polling, word, message).hint(hint));
                }
            }
            StepKind::Wait(value) => {
                self.step_word(step, "wait");
                self.no_wait(step.span, "`wait`", WAITS_FOR_CALLS);
                self.holds("a `wait`");
                self.value(value);
            }
            StepKind::WaitUntil {
                test,
                limit,
                otherwise,
            } => {
                self.step_word(step, "wait");
                let of = step.span.to(limit.span);
                self.no_wait(of, "`wait until`", WAITS_FOR_CALLS);
                self.holds("a `wait until`");
                self.value(test);
                self.value(limit);
                self.otherwise(otherwise.as_ref());
            }
            StepKind::Defer(block) => {
                self.step_word(step, "defer");
                let outside = std::mem::replace(&mut self.in_defer, true);
                self.block(block);
                self.in_defer = outside;
            }
            StepKind::Return(value) => {
                self.step_word(step, "return");
                self.value(value);
                if self.rule.is_some() {
                    self.answer(value);
                }
            }
            StepKind::Stop => {
                self.step_word(step, "stop");
                self.holds("a `stop`");
            }
            StepKind::Break => self.step_word(step, "break"),
            StepKind::Continue => self.step_word(step, "continue"),
            StepKind::Fail(value) => {
                self.step_word(step, "fail");
                self.value(value);
            }
        }
    }

    /// A step that begins with a word of the language which is also an action of the
    /// file: the step is the language's.
    fn step_word(&mut self, step: &Step, word: &str) {
        if !self.actions.contains_key(word) {
            return;
        }
        let span = Span {
            start: step.span.start,
            end: step.span.start + word.len() as u32,
        };
        let message = format!(
            "`{word}` begins a step of the language here, and does not use the action `{word}` of this file"
        );
        let hint = "a key or a command line uses that action; a step that begins with this word never does";
        self.report(Found::warning(Code::StepWord, span, message).hint(hint));
    }

    /// The name that a `set` changes: one that a `let` or an `as` of these steps gave,
    /// or a kept value of the file.
    fn set(&mut self, name: &'a Word) {
        let word = &*name.text;
        if let Some(slot) = self.slot_of(word) {
            self.shadows.set(word, slot);
        }
        let refuse = |what: &str| {
            let message = format!(
                "`{word}` is {what}, and `set` changes a name that a `let` or an `as` of these steps gave, or a kept value"
            );
            Found::syntax(name.span, message).hint(format!(
                "`let NAME = {word}` gives a name that `set` changes"
            ))
        };
        match self.local(word) {
            Some(Local::Let | Local::As) => return,
            Some(Local::Param { .. }) => return self.report(refuse("a parameter")),
            Some(Local::Element) => return self.report(refuse("the element of a `for`")),
            None => {}
        }
        if self.keeps.contains(&word) {
            // A kept value is of the run that sets it.
            self.binds(|| format!("the kept value `{word}`"));
            if self.in_function {
                let message =
                    format!("`{word}` is a kept value, and a function sets none: it only computes");
                let hint = "what sets a kept value is written as an action";
                self.report(Found::error(Code::NotHere, name.span, message).hint(hint));
            }
            return;
        }
        if self.patterns.contains_key(word) {
            let message = format!("`{word}` names a pattern, and `set` does not change it");
            return self.report(Found::syntax(name.span, message));
        }
        if self.lets.contains(&word) {
            let message = format!(
                "`{word}` is a `let` of the file, which is computed where it is read, and `set` does not change it"
            );
            let hint = format!(
                "`keep {word} = VALUE` makes a value that `set` changes, at a place that keeps"
            );
            return self.report(Found::syntax(name.span, message).hint(hint));
        }
        let given = self
            .locals()
            .filter(|(_, how)| matches!(how, Local::Let | Local::As))
            .map(|(name, _)| name);
        let known: Vec<&str> = given.chain(self.keeps.iter().copied()).collect();
        let near = nearest_within(word, known.iter().copied(), &mut self.near);
        let message =
            format!("`set` changes a name that `let`, `as` or `keep` gave, and none gave `{word}`");
        let hint = format!("`let {word} = VALUE` gives the name first");
        self.report(
            Found::error(Code::NoFact, name.span, message)
                .hint(hint)
                .nearest(near),
        );
    }

    /// The block after `else`, in which `failed` is there.
    fn otherwise(&mut self, otherwise: Option<&'a Else>) {
        if let Some(Else::Steps(block)) = otherwise {
            let outside = std::mem::replace(&mut self.failed, true);
            self.block(block);
            self.failed = outside;
        }
    }

    /// One use of an action.
    fn call_step(&mut self, call: &'a Call) {
        let text = call.name.text();
        let at = call.name.span();
        let host = self.host;
        // The list of a call for each element is computed once, before any use, and
        // the arguments anew for each element, which they may read.
        if let Some(each) = &call.each {
            self.value(&each.list);
            for value in [&each.take, &each.most].into_iter().flatten() {
                self.value(value);
            }
            self.open_with(&each.name, Local::Element);
            if let Some(filter) = &each.filter {
                self.value(filter);
            }
        }
        let unnamed: Vec<&'a Value> = call.unnamed.iter().collect();
        let named: Vec<(&'a Word, &'a Value)> = call
            .arguments
            .iter()
            .map(|(name, value)| (name, value))
            .collect();
        let written = Written {
            main: call.main.as_ref(),
            unnamed: &unnamed,
            named: &named,
            at,
            step: true,
        };
        let first = &*call.name.words[0].text;
        let single = call.name.words.len() == 1;
        if single && let Some(action) = self.actions.get(first).copied() {
            self.reach(Unit::Action(&action.name.text));
            if self.in_defer {
                self.deferred.push((at, &action.name.text));
            }
            if let Some(word) = call.each.as_ref().and_then(|each| each.apart) {
                self.apart.push((word, &action.name.text));
            }
            let (records, used) = (self.records, self.used);
            let callee = self.callee(kind::ACTION, action, || {
                let params = action.params.iter();
                let slot = |param| Slot::of_param(param, true, records, used);
                params.map(slot).collect()
            });
            let main = action.params.first().map(|param| &*param.name.text);
            self.by_name(
                &Taker {
                    what: Spot::Named(&text),
                    name: &text,
                    callee: &callee,
                    closed: true,
                    main,
                    of_file: true,
                },
                &written,
            );
        } else if !single && self.uses.contains_key(first) {
            self.used_action(call, &written);
        } else {
            match host.action(&text) {
                Mounted::Here(action) => {
                    if action.of_run {
                        self.binds(|| format!("the action `{}`", action.name));
                    }
                    self.touches(&text, true, call.name.span());
                    let params = &action.params;
                    let callee = self.callee(kind::OF_PACK, params, || Slot::of_schema(params));
                    let taker = Taker {
                        what: Spot::Named(&text),
                        name: &text,
                        callee: &callee,
                        closed: action.params.closed,
                        main: action.main.as_deref(),
                        of_file: false,
                    };
                    self.by_name(&taker, &written);
                    self.shell_placeholder(call, action.main.as_deref());
                }
                Mounted::NotHere => {
                    let message = format!(
                        "the place `{}` does not mount the action `{text}`",
                        self.place()
                    );
                    self.not_mounted(&text, at, message);
                    self.unchecked_call(&written);
                }
                Mounted::Nothing => {
                    self.no_action(&call.name);
                    self.unchecked_call(&written);
                }
            }
        }
        if let Some(retry) = &call.retry {
            self.value(&retry.times);
            if let Some(wait) = &retry.wait {
                let hint = "`retry N` without `wait` tries again at once";
                self.no_wait(retry.span, "`wait` of a `retry`", hint);
                self.holds("a `retry` with a `wait`");
                self.value(wait);
            }
        }
        if call.each.is_some() {
            self.close();
        }
        self.otherwise(call.otherwise.as_ref());
        if let Some(result) = &call.result {
            let slot = self.declare(result, Local::As);
            self.shadow_begins(result, slot, None);
        }
    }

    /// A written command for a shell, with `-c` and then a text with values in it
    /// (RFC 0018, "A text for a shell with a value inside it"): the shell would read
    /// each value as code. The commands of a call are what is written for `command`
    /// and each command of what is written for `pipe`, of an action of a pack.
    fn shell_placeholder(&mut self, call: &'a Call, main: Option<&str>) {
        let mut commands: Vec<&'a Value> = Vec::new();
        if main == Some("command") {
            commands.extend(&call.main);
        }
        for (name, value) in &call.arguments {
            match (&*name.text, &value.kind) {
                ("command", _) => commands.push(value),
                ("pipe", ValueKind::List(each)) => commands.extend(each),
                _ => {}
            }
        }
        for command in commands {
            let ValueKind::List(elements) = &command.kind else {
                continue;
            };
            let written = elements.iter().map(|element| match &element.kind {
                ValueKind::Text { text, .. } => Some(&**text),
                _ => None,
            });
            let written: Vec<Option<&'a str>> = written.collect();
            let Some(found) = shell_code(&written) else {
                continue;
            };
            let ShellCode {
                program,
                shell,
                option,
                ..
            } = found;
            let code = &elements[found.code];
            let ValueKind::TextWith(parts) = &code.kind else {
                continue;
            };
            let values: Vec<&str> = (parts.iter().filter_map(TextPart::value))
                .map(|value| value.span.of(self.source))
                .collect();
            let Some(first) = values.first() else {
                continue;
            };
            let message = format!(
                "this text is code for `{shell}`, and `{{{first}}}` in it is read as code too: a space, a quote or a `;` in the value changes what is run"
            );
            // Each value as an argument of its own, which the shell has as `"$1"`, `"$2"`.
            let places: Vec<String> = (1..=values.len())
                .map(|number| format!("… \\\"${number}\\\""))
                .collect();
            let hint = format!(
                "hand the value over as an argument of its own: [\"{program}\", \"{option}\", \"{} …\", \"{shell}\", {}]",
                places.join(" "),
                values.join(", ")
            );
            self.report(Found::error(Code::ShellPlaceholder, code.span, message).hint(hint));
        }
    }

    /// An action that a used file gives: `ver.tag "v2"`.
    fn used_action(&mut self, call: &'a Call, written: &Written<'a, '_>) {
        let file = &*call.name.words[0].text;
        let Some(exports) = self.given_by(file) else {
            // A file that was not read is not checked here.
            self.unchecked_call(written);
            return;
        };
        let text = call.name.text();
        let given = call.name.words[1..]
            .iter()
            .map(|word| &*word.text)
            .collect::<Vec<_>>()
            .join(".");
        if let Some(heads) = exports.actions.get(&given) {
            self.takes(file, Of::Action, &given, call.name.span());
            // An action of a used file that uses something of the run makes the
            // action that uses it one that does, and no call with `parallel` uses it.
            if let Some(what) = exports.of_run.actions.get(&given) {
                self.binds_by(what, text.to_string());
                if let Some(word) = call.each.as_ref().and_then(|each| each.apart) {
                    let message = format!(
                        "the action `{text}` uses or reaches {what}, which is {}",
                        super::OF_RUN
                    );
                    self.not_apart(word, message);
                }
            }
            // An action of a used file that waits or ends the run makes the action
            // that uses it one that does, and is not used by what is put off.
            if let Some(step) = exports.held.get(&given).copied() {
                self.holds(step);
                if self.in_defer {
                    let message = format!(
                        "the action `{text}` has or reaches {step}, and what is put off does its calls and nothing else"
                    );
                    self.report(Found::error(Code::NotHere, written.at, message).hint(PUT_OFF));
                }
            }
            let callee = self.callee(kind::OF_USED, heads, || {
                heads.iter().map(Slot::of_head).collect()
            });
            let main = heads.first().map(|head| head.name.as_str());
            self.by_name(
                &Taker {
                    what: Spot::Named(&text),
                    name: &text,
                    callee: &callee,
                    closed: true,
                    main,
                    of_file: true,
                },
                written,
            );
            return;
        }
        self.unchecked_call(written);
        let found = if given.starts_with('_') {
            let message = format!(
                "`{given}` is the own action of the file that `{file}` names, and is not taken from it"
            );
            Found::error(Code::NoAction, written.at, message)
        } else if exports.functions.contains_key(&given) {
            let message =
                format!("`{text}` is a function: it gives a value, and a step uses an action");
            Found::error(Code::NoAction, written.at, message)
        } else {
            let known: Vec<String> = exports
                .actions
                .keys()
                .map(|name| format!("{file}.{name}"))
                .collect();
            let known = known.iter().map(String::as_str);
            let near = nearest_within(&text, known, &mut self.near);
            let message = format!("the file that `{file}` names gives no action `{given}`");
            let of_place = matches!(self.host.action(&text), Mounted::Here(_));
            let mut found = Found::error(Code::NoAction, written.at, message).nearest(near);
            if of_place && let Some(hint) = self.hidden_by_use(file, &text, true) {
                found = found.hint(hint);
            }
            found
        };
        self.report(found.about(About::named_in(&given, file)));
    }

    /// The names in the arguments of a call whose action is not known here.
    fn unchecked_call(&mut self, written: &Written<'a, '_>) {
        let named = written.named.iter().map(|(_, value)| *value);
        for value in written
            .main
            .into_iter()
            .chain(written.unnamed.iter().copied())
            .chain(named)
        {
            self.value(value);
        }
    }

    /// A step that names no action. Where the name gives a value, it is what the name
    /// is before brackets, which is what the hint writes.
    fn no_action(&mut self, name: &'a Name) {
        let (text, at) = (name.text(), name.span());
        let text = &*text;
        // A word that another language begins a step with says more than a missing name.
        if let Some(other) = other_language(text) {
            return self.report(Found::syntax(at, other));
        }
        let named = |form: String| {
            format!("`let NAME = {form}` names its value, and an argument may hold it")
        };
        let gives_a_value = match self.called(name) {
            Called::OfFile(_) | Called::Declared | Called::OfLanguage(_) => {
                Some(("a function", named(format!("{text}(…)"))))
            }
            Called::Fact(_) => Some(("a fact", named(format!("{text}(…)")))),
            Called::PlainFact(_) => Some(("a fact", named(text.to_owned()))),
            Called::Answer(_) => {
                let hint = format!("a rule gives its answer with `return {text}(…)`");
                Some(("an answer", hint))
            }
            Called::OfUsed | Called::NotMounted | Called::Nothing => None,
        };
        if let Some((kind, hint)) = gives_a_value {
            let message =
                format!("`{text}` is {kind}: it gives a value, and a step uses an action");
            self.report(Found::error(Code::NoAction, at, message).hint(hint));
            return;
        }
        if let Some(hint) = step_that_changes(text) {
            let message = format!("no action is named `{text}`");
            self.report(Found::error(Code::NoAction, at, message).hint(hint));
            return;
        }
        let message = format!("no action is named `{text}`");
        if let Some(why) = self.host.gave_way(text) {
            self.report(Found::error(Code::NoAction, at, message).hint(why));
            return;
        }
        let of_file = self.actions.keys().copied();
        let known = of_file.chain(self.host.actions().map(|action| action.name.as_str()));
        let near = nearest_within(text, known, &mut self.near);
        self.report(Found::error(Code::NoAction, at, message).nearest(near));
    }
}

/// Whether a block holds a step of some kind, at any depth.
pub(super) fn has(block: &Block, wanted: &impl Fn(&StepKind) -> bool) -> bool {
    block.steps.iter().any(|step| is_in(step, wanted))
}

/// The blocks of the parts of a `match`, in the order of the text.
pub(super) fn blocks_of(of: &Match<Else>) -> impl Iterator<Item = &Block> {
    of.parts.iter().filter_map(|part| match &part.then {
        Else::Steps(block) => Some(block),
        Else::Pass(_) => None,
    })
}

/// Whether a step, or a step inside it, is a wanted one.
pub(super) fn is_in(step: &Step, wanted: &impl Fn(&StepKind) -> bool) -> bool {
    if wanted(&step.kind) {
        return true;
    }
    let after = |otherwise: &Option<Else>| matches!(otherwise, Some(Else::Steps(block)) if has(block, wanted));
    match &step.kind {
        StepKind::Call(call) => after(&call.otherwise),
        StepKind::If { arms, otherwise } => {
            arms.iter().any(|(_, block)| has(block, wanted))
                || otherwise.as_ref().is_some_and(|block| has(block, wanted))
        }
        StepKind::Match(of) => blocks_of(of).any(|block| has(block, wanted)),
        StepKind::For { block, .. } | StepKind::While { block, .. } | StepKind::Defer(block) => {
            has(block, wanted)
        }
        StepKind::WaitUntil { otherwise, .. } => after(otherwise),
        _ => false,
    }
}
