//! Makes the form that is run from the tree of a file that has no error.
//!
//! It goes through the file with the same names open and the same order of looking as
//! the part that finds what is wrong, so that a name is read here as it was there. A
//! name of a value or of the steps becomes the number of its slot.

mod matches;

use crate::tables::HashMap;
use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use self::matches::{Narrowed, Root};
use super::arguments::Slot;
use super::records::Records;
use super::{Called, Finder, Local, Lookup, Used};
use crate::effects;
use crate::form::{
    Action, Answered, At, Block, BlockAt, Body, Call, Callee, Each, Else, FieldKey, Fits, Form,
    Function, Given, Node, Order, PackAction, Param, Part, PatternUse, Retry, Row, Rule, Step,
    Trigger,
};
use crate::functions::{self, FUNCTIONS, Run, Takes};
use crate::head::{ActionHead, HeadParam, ParamType};
use crate::host::{Host, Mounted};
use crate::ops::{self, Stars};
use crate::pack::{Answer, Fact, Kinds, Schema};
use crate::pattern::Pattern;
use crate::reads::Declaration;
use crate::rules::MODE_OF_A_QUESTION;
use crate::span::{Lines, Span};
use crate::tree::{
    self, Argument, Compare, File, FunctionBody, ItemKind, Key, ModifierKind, Name, Place,
    StepKind, TextPart, Then, ValueKind, Word,
};
use crate::value::{Names, Text, Value};

/// Makes the form of a file whose names were found, with no error. `own` is its
/// number among the files that are loaded together: those that it uses have theirs.
pub(crate) fn lower<'a>(
    file: &'a File,
    lines: &'a Lines<'a>,
    host: &'a Host,
    used: &'a [Used<'a>],
    records: &'a Records,
    own: u32,
) -> Form {
    let mut finder = Finder::new(lines, host, used, records, Vec::new());
    finder.collect(file);
    let mut lower = Lower {
        finder,
        own,
        form: Form::default(),
        let_at: HashMap::default(),
        keep_at: HashMap::default(),
        lets: 0,
        function_at: HashMap::default(),
        action_at: HashMap::default(),
        fact_at: HashMap::default(),
        pack_action_at: HashMap::default(),
        pack_names: Vec::new(),
        record_at: HashMap::default(),
        pattern_at: HashMap::default(),
        failed: Vec::new(),
        known: Vec::new(),
    };
    for item in &file.items {
        if let ItemKind::Record(declared) = &item.kind
            && let Some(record) = records.get(&declared.name.text)
        {
            lower.record(record.clone());
        }
    }
    lower.names_of_records();
    // The `let`s, the functions and the actions have their numbers before any of them
    // is read: one may be used above the line that writes it.
    for item in &file.items {
        match &item.kind {
            // A pattern is no value: it is put in where its name stands.
            ItemKind::Let {
                value:
                    tree::Value {
                        kind: ValueKind::Pattern(_),
                        ..
                    },
                ..
            } => {}
            ItemKind::Let { name, .. } => {
                let at = lower.let_at.len() as u32;
                lower.let_at.entry(&name.text).or_insert(at);
                lower.lets += 1;
            }
            ItemKind::Keep { name, .. } => {
                let at = lower.keep_at.len() as u32;
                lower.keep_at.entry(&name.text).or_insert(at);
            }
            ItemKind::Function(function) => {
                let at = lower.function_at.len() as u32;
                lower.function_at.entry(&function.name.text).or_insert(at);
            }
            ItemKind::Action(action) => {
                let at = lower.action_at.len() as u32;
                lower.action_at.entry(&action.name.text).or_insert(at);
            }
            _ => {}
        }
    }
    for item in &file.items {
        match &item.kind {
            ItemKind::Let {
                value:
                    tree::Value {
                        kind: ValueKind::Pattern(_),
                        ..
                    },
                ..
            } => {}
            ItemKind::Let { name, value } => {
                let row = lower.row(value);
                lower.form.lets.push((name.text.clone(), row));
            }
            ItemKind::Function(function) => lower.function(function, item.span),
            ItemKind::Action(action) => lower.action(action, &item.comment),
            _ => {}
        }
    }
    // The value of each `keep` is a row after the `let`s, under a name with a space,
    // which no text writes: it is computed as a `let` is, where the kept value is
    // read and nothing was set.
    for item in &file.items {
        if let ItemKind::Keep { name, value } = &item.kind {
            let row = lower.row(value);
            let number = lower.form.lets.len() as u32;
            lower
                .form
                .lets
                .push((format!("keep {}", name.text).into(), row));
            let read = Node::FileLet {
                form: lower.own,
                number,
            };
            let begins = lower.form.node(read, name.span);
            lower.form.keeps.push(crate::form::Keep {
                name: name.text.clone(),
                begins,
            });
        }
    }
    // The actions of the rules stand after those of the text, which keep their numbers.
    for item in &file.items {
        if let ItemKind::Rule(rule) = &item.kind {
            lower.rule(rule, item.span);
        }
    }
    // The values of the examples are rows after the `let`s, under names with a space,
    // which no text writes: they are computed as a `let` is.
    let after = super::stood_after(file);
    // The rules of the form stand in the order of the text: the number of a rule is
    // that of the rules before it.
    let mut rules = 0;
    let mut number_of_rule = vec![0; file.items.len()];
    for (at, item) in file.items.iter().enumerate() {
        number_of_rule[at] = rules;
        rules += usize::from(matches!(item.kind, ItemKind::Rule(_)));
    }
    for (item, after) in file.items.iter().zip(after) {
        let ItemKind::Example(example) = &item.kind else {
            continue;
        };
        let number = lower.form.examples.len() + lower.form.action_examples.len();
        let put = |lower: &mut Lower<'a>, what: &str, value: &'a tree::Value| {
            let row = match what {
                "given" => lower.given_row(value),
                _ => lower.row(value),
            };
            lower
                .form
                .lets
                .push((format!("example {number} {what}").into(), row));
            lower.form.lets.len() as u32 - 1
        };
        if super::of_steps(file, after, example) {
            // The example of the action or of the rule that it stands after.
            let of = match after.map(|after| &file.items[after].kind) {
                Some(ItemKind::Action(action)) => lower
                    .action_at
                    .get(&*action.name.text)
                    .map(|action| (*action, None)),
                Some(ItemKind::Rule(_)) => {
                    let number = number_of_rule[after.unwrap_or(0)];
                    lower
                        .form
                        .rules
                        .get(number)
                        .map(|rule| (rule.then, Some(number as u32)))
                }
                _ => None,
            };
            if let Some((action, rule)) = of {
                let given = put(&mut lower, "given", &example.value);
                if let Some(rule) = super::rule_before(file, after).filter(|_| !example.fails) {
                    lower.finder.answers_of(rule);
                }
                let wanted = example.wanted.as_ref();
                let wanted = wanted.map(|wanted| put(&mut lower, "wanted", wanted));
                lower.finder.no_answers();
                let keeps = example.keeps.as_ref();
                let keeps = keeps.map(|keeps| put(&mut lower, "keeps", keeps));
                lower.form.action_examples.push(crate::form::ActionExample {
                    span: item.span,
                    at: lines.position(item.span.start),
                    action,
                    rule,
                    given,
                    wanted,
                    fails: example.fails,
                    keeps,
                });
            }
            continue;
        }
        let value = put(&mut lower, "value", &example.value);
        let given = example
            .given
            .as_ref()
            .map(|given| put(&mut lower, "given", given));
        // One with `keeps` alone is one of a run, which the names were held to.
        let Some(wanted) = &example.wanted else {
            continue;
        };
        let wanted = put(&mut lower, "wanted", wanted);
        lower.form.examples.push(crate::form::Example {
            span: item.span,
            at: lines.position(item.span.start),
            value,
            given,
            wanted,
            fails: example.fails,
        });
    }
    lower.form
}

/// The name under which a used file gives something: the words after the file's.
fn given_name(name: &Name) -> String {
    let words: Vec<&str> = name.words[1..].iter().map(|word| &*word.text).collect();
    words.join(".")
}

/// Whether a sum is the name with one value added: `NAME + VALUE`.
fn is_added_to(
    name: &tree::Word,
    first: &tree::Value,
    rest: &[(tree::Operator, tree::Value)],
) -> bool {
    let is_name = matches!(
        &first.kind,
        ValueKind::Name(first) if first.words.len() == 1 && first.words[0].text == name.text
    );
    is_name && matches!(rest, [(tree::Operator::Add, _)])
}

struct Lower<'a> {
    finder: Finder<'a>,
    /// The number of the file among those that are loaded together.
    own: u32,
    form: Form,
    let_at: HashMap<&'a str, u32>,
    /// The kept values by their names, and how many `let`s the text has: the value
    /// of each `keep` is a row after those.
    keep_at: HashMap<&'a str, u32>,
    lets: u32,
    function_at: HashMap<&'a str, u32>,
    action_at: HashMap<&'a str, u32>,
    fact_at: HashMap<String, u32>,
    pack_action_at: HashMap<String, u32>,
    /// For each action of a pack that the file uses, the names of the arguments of its
    /// last use. Most uses of an action give it the same ones, and hold them together.
    pack_names: Vec<Rc<Names>>,
    /// The declared records that values are read by, by where each lies.
    record_at: HashMap<*const Declaration, u32>,
    /// The patterns that have a name, by their texts: each is made once.
    pattern_at: HashMap<&'a str, u32>,
    /// The slots of `failed` in the blocks after `else` that are open, the innermost
    /// last.
    failed: Vec<u32>,
    /// The values that the parts of the `match`es which are open fit, the innermost last.
    known: Vec<Narrowed<'a>>,
}

/// The arguments of a use, each at the place of the parameter that takes it: those
/// without a name in order, and the others by their names.
fn placed<'v>(names: &[&str], arguments: &'v [Argument]) -> Vec<Option<&'v Argument>> {
    let mut placed = vec![None; names.len()];
    let mut next = 0;
    for argument in arguments {
        let at = match &argument.name {
            Some(name) => names.iter().position(|param| *param == &*name.text),
            None => {
                next += 1;
                Some(next - 1)
            }
        };
        if let Some(slot) = at.and_then(|at| placed.get_mut(at)) {
            *slot = Some(argument);
        }
    }
    placed
}

/// The comment lines above an item, each without the space after its `#`.
pub(crate) fn description_of(source: &str, comment: &[Span]) -> Vec<String> {
    comment
        .iter()
        .map(|line| {
            let line = line.of(source);
            line.strip_prefix(' ').unwrap_or(line).trim_end().to_owned()
        })
        .collect()
}

/// The type that a parameter is written with, as a host is told of it. `records` are those of
/// the file, and `used` the files that it uses.
pub(crate) fn type_of(kind: &tree::Type, records: &Records, used: &[Used<'_>]) -> ParamType {
    match kind {
        tree::Type::Any => ParamType::Any,
        tree::Type::Text => ParamType::Text,
        tree::Type::Int => ParamType::Int,
        tree::Type::Num => ParamType::Num,
        tree::Type::Duration => ParamType::Duration,
        tree::Type::Time => ParamType::Time,
        tree::Type::Bytes => ParamType::Bytes,
        tree::Type::Bool => ParamType::Bool,
        tree::Type::List => ParamType::List,
        tree::Type::Words => ParamType::Words,
        tree::Type::Record => ParamType::Record,
        tree::Type::OneOf(texts) => {
            ParamType::OneOf(texts.iter().map(|text| text.to_string()).collect())
        }
        tree::Type::ListOf(of) => ParamType::ListOf(Box::new(type_of(&of.0, records, used))),
        tree::Type::Named(name) => match records.elements(name, used) {
            Some(elements) => ParamType::NamedList(name.text().into(), elements),
            None => ParamType::Named(name.text().into()),
        },
    }
}

/// The head of an action as its file writes it: the comment lines above it, and
/// each parameter with its type and the text of the value after its `=`.
pub(crate) fn head_of(
    source: &str,
    action: &tree::Action,
    comment: &[Span],
    records: &Records,
    used: &[Used<'_>],
) -> ActionHead {
    let params = action
        .params
        .iter()
        .map(|param| HeadParam {
            name: param.name.text.to_string(),
            kind: param
                .kind
                .as_ref()
                .map_or(ParamType::Text, |(kind, _)| type_of(kind, records, used)),
            default: param
                .default
                .as_ref()
                .map(|value| value.span.of(source).to_owned()),
            or_none: matches!(
                param.default.as_ref().map(|value| &value.kind),
                Some(ValueKind::None)
            ),
        })
        .collect();
    ActionHead {
        name: action.name.text.to_string(),
        description: description_of(source, comment),
        params,
    }
}

impl<'a> Lower<'a> {
    fn none(&mut self, span: Span) -> At {
        self.form.node(Node::Constant(Value::None), span)
    }

    /// A value that is computed in slots of its own.
    fn row(&mut self, value: &'a tree::Value) -> Row {
        self.finder.slots = 0;
        self.finder.open();
        let value = self.value(value);
        self.finder.close();
        Row {
            value,
            slots: self.finder.slots,
            kinds: Vec::new(),
        }
    }

    /// The same of what an example is given.
    fn given_row(&mut self, value: &'a tree::Value) -> Row {
        let ValueKind::Record(fields) = &value.kind else {
            return self.row(value);
        };
        self.finder.slots = 0;
        self.finder.open();
        let mut failures = Vec::new();
        let mut given = self.given_fields(fields, None, &mut failures);
        given.append(&mut failures);
        let value = self.form.node(Node::Record(given), value.span);
        self.finder.close();
        Row {
            value,
            slots: self.finder.slots,
            kinds: Vec::new(),
        }
    }

    /// The parameters of a head. The value after `=` of one reads the names of the
    /// file, and not the other parameters.
    fn params(&mut self, params: &'a [tree::Param], of_action: bool) -> Vec<Param> {
        let (records, used) = (self.finder.records, self.finder.used);
        params
            .iter()
            .map(|param| {
                let slot = Slot::of_param(param, of_action, records, used);
                // Every other type takes a value as it is, which the schema says.
                let reads =
                    param.kind.as_ref().map(|(kind, _)| kind).filter(|kind| {
                        matches!(kind, tree::Type::ListOf(_) | tree::Type::Named(_))
                    });
                Param {
                    reads: reads
                        .and_then(|kind| records.reads(kind, used))
                        .map(Box::new),
                    name: Text::new(&*param.name.text),
                    default: param.default.as_ref().map(|value| self.row(value)),
                    schema: slot.schema.map(Cow::into_owned),
                    untyped: slot.untyped,
                    at: param.name.span,
                }
            })
            .collect()
    }

    fn function(&mut self, function: &'a tree::Function, span: Span) {
        let params = self.params(&function.params, false);
        self.finder.slots = 0;
        self.finder.open_params(&function.params, false);
        let body = match &function.body {
            FunctionBody::Value(body) => Body::Value(self.body(body, span)),
            FunctionBody::Steps(block) => Body::Steps(self.block(block)),
        };
        self.finder.close();
        self.form.functions.push(Function {
            name: function.name.text.clone(),
            params,
            body,
            slots: self.finder.slots,
            kinds: Vec::new(),
            gives: crate::kinds::Known::Any,
            versions: crate::kinds::Versions::default(),
        });
    }

    fn action(&mut self, action: &'a tree::Action, comment: &[Span]) {
        let (records, used) = (self.finder.records, self.finder.used);
        let head = head_of(self.finder.source, action, comment, records, used);
        let params = self.params(&action.params, true);
        self.finder.slots = 0;
        self.finder.named.clear();
        self.finder.open_params(&action.params, true);
        let block = self.block(&action.block);
        self.finder.close();
        let names = self.names(None);
        self.form.actions.push(Action {
            name: action.name.text.clone(),
            span: action.name.span.to(action.block.span),
            params,
            head,
            block,
            slots: self.finder.slots,
            names,
            kinds: Vec::new(),
            gives: crate::kinds::Known::Any,
            side_by_side: false,
            may_rest: false,
            asks_outside: false,
            is_used_whole: false,
        });
    }

    /// A rule: its condition, and what follows when it is set off, each as an action
    /// that no text can name, since its name has a space. The event is the one
    /// argument of both, in the first slot.
    ///
    /// `held D` and `every D` are steps around what follows, which the text could not
    /// write at this level:
    ///
    /// ```text
    /// wait until not (WHEN ?? false) up to D else {      # held
    ///   while true {                                     # every
    ///     STEPS
    ///     wait D, and the calls are anew
    ///     if not (WHEN ?? false) { break }
    ///   }
    /// }
    /// stop
    /// ```
    ///
    /// A `when` that stops holding in the time of `held` ends the wait, and the run
    /// with nothing done. One that fails does not hold, by the `?? false`.
    fn rule(&mut self, rule: &'a tree::Rule, span: Span) {
        let host: &'a Host = self.finder.host;
        let number = self.form.rules.len();
        let mut answers = None;
        // Whether one of its events is a question, whose pack says `answers`.
        let mut is_asked = false;
        let mut triggers = Vec::with_capacity(rule.triggers.len());
        for trigger in &rule.triggers {
            let name = trigger.name.text();
            if let Mounted::Here(event) = host.event(&name) {
                super::takes_too(&mut answers, event);
                is_asked |= !event.answers.is_empty();
            }
            // What an event is asked for is a value that is written.
            let asked = trigger.asked.as_ref().and_then(|asked| {
                let row = self.row(asked);
                effects::written(&self.form, row.value)
            });
            triggers.push(Trigger {
                event: name.into(),
                asked,
            });
        }
        let last = rule.triggers.last().map_or(span, |trigger| {
            let name = trigger.name.span();
            trigger
                .asked
                .as_ref()
                .map_or(name, |asked| name.to(asked.span))
        });
        let head = Span {
            start: span.start,
            end: last.end,
        };
        // The head on one line, whatever lines and comments the text has in it.
        let mut said = String::from("on");
        for (at, trigger) in triggers.iter().enumerate() {
            said.push_str(if at == 0 { " " } else { ", " });
            said.push_str(&trigger.event);
            if let Some(asked) = &trigger.asked {
                said.push(' ');
                ops::write(asked, &mut said);
            }
        }
        let said: Box<str> = said.into();
        let by: Box<str> = triggers
            .first()
            .map_or("".into(), |first| first.event.clone());
        let mut mode = None;
        let (mut held, mut every) = (None, None);
        for modifier in &rule.modifiers {
            match &modifier.kind {
                ModifierKind::Held(time) => held = Some((time, modifier.span)),
                ModifierKind::Every(time) => every = Some((time, modifier.span)),
                ModifierKind::Mode(said) => mode = Some(*said),
            }
        }
        self.finder.rule = Some(rule);
        self.finder.answers_are(rule, answers);

        // The condition: an action that gives its value.
        let when = rule.when.as_ref().map(|when| {
            self.finder.slots = 2;
            self.finder.open();
            let value = self.value(when);
            self.finder.close();
            let block = self.steps(vec![(Step::Return(value), when.span)]);
            self.of_rule(format!("_when {number}"), &by, span, block)
        });

        // What follows.
        self.finder.slots = 2;
        self.finder.named.clear();
        self.finder.open();
        let mut block = match &rule.then {
            Then::Steps(block) => self.block(block),
            Then::Value(value) => {
                let at = self.value(value);
                self.steps(vec![(Step::Return(at), value.span)])
            }
        };
        let gives = matches!(rule.then, Then::Value(_)) || self.form.returns_a_value(block);
        let mut wrapped = false;
        if let (Some((time, at)), Some(when)) = (every, &rule.when) {
            let time = self.value(time);
            let leaves = self.steps(vec![(Step::Break, at)]);
            let stays = self.form.node(Node::Constant(Value::bool(true)), at);
            let again = self.form.node(Node::Constant(Value::bool(true)), at);
            let gone = self.holds_no_more(when, at);
            let turn = self.steps(vec![
                (
                    Step::If {
                        arms: vec![(stays, block)],
                        otherwise: None,
                    },
                    at,
                ),
                (Step::Every(time), at),
                (
                    Step::If {
                        arms: vec![(gone, leaves)],
                        otherwise: None,
                    },
                    at,
                ),
            ]);
            block = self.steps(vec![(
                Step::While {
                    test: again,
                    block: turn,
                },
                at,
            )]);
            wrapped = true;
        }
        if let (Some((time, at)), Some(when)) = (held, &rule.when) {
            let limit = self.value(time);
            let test = self.holds_no_more(when, at);
            let failed = self.slot();
            block = self.steps(vec![(
                Step::WaitUntil {
                    test,
                    limit,
                    otherwise: Some(Else::Steps { block, failed }),
                },
                at,
            )]);
            wrapped = true;
        }
        if wrapped {
            // Steps that came to their end inside the waits end the run.
            let inside = self.form.node(Node::Constant(Value::bool(true)), head);
            block = self.steps(vec![
                (
                    Step::If {
                        arms: vec![(inside, block)],
                        otherwise: None,
                    },
                    head,
                ),
                (Step::Stop, head),
            ]);
        }
        self.finder.close();
        let then = self.of_rule(format!("_rule {number}"), &by, span, block);
        self.finder.rule = None;
        let answers: Vec<_> = self.finder.answers.drain(..).cloned().collect();
        self.finder.no_answers();
        self.form.rules.push(Rule {
            span,
            said,
            triggers,
            may_answer: gives && !answers.is_empty(),
            answers,
            // Whoever asks waits for what comes: each question has a run of its own.
            mode: mode.unwrap_or(match is_asked {
                true => tree::Mode::Parallel(Some(MODE_OF_A_QUESTION)),
                false => tree::Mode::Single,
            }),
            held: held.is_some(),
            every: every.is_some(),
            when,
            condition: rule.when.as_ref().map(|when| when.span),
            then,
        });
    }

    /// `not (WHEN ?? false)`: whether the condition of a rule holds no more. One that
    /// fails does not hold.
    fn holds_no_more(&mut self, when: &'a tree::Value, at: Span) -> At {
        let first = self.value(when);
        let second = self.form.node(Node::Constant(Value::bool(false)), at);
        let holds = self.form.node(
            Node::Default {
                first,
                second,
                all: true,
            },
            at,
        );
        self.form.node(
            Node::Not {
                value: holds,
                times: 1,
            },
            at,
        )
    }

    /// A block of steps that the text does not write as one.
    fn steps(&mut self, steps: Vec<(Step, Span)>) -> BlockAt {
        let mut made = Block::default();
        for (step, span) in steps {
            made.steps.push(step);
            made.spans.push(span);
        }
        self.form.blocks.push(made);
        self.form.blocks.len() as BlockAt - 1
    }

    /// An action of a rule, with the event and its name as its arguments. The slots are those
    /// that the part that finds names has counted since the rule's began.
    fn of_rule(&mut self, name: String, by: &str, span: Span, block: BlockAt) -> u32 {
        // An event that is not given, as in an example of a rule on the clock, is one
        // without fields.
        let slots = self.finder.slots;
        // The event and its name have the first two slots, given where the rule begins.
        let names = self.names(Some(span));
        let without = self.form.node(Node::Record(Vec::new()), span);
        // Where nobody says which event came, it is the first that the rule names.
        let first = self.form.node(Node::Constant(Value::text(by)), span);
        self.form.actions.push(Action {
            name: name.clone().into(),
            span,
            params: vec![
                Param {
                    name: Text::new("event"),
                    default: Some(Row {
                        value: without,
                        slots: 0,
                        kinds: Vec::new(),
                    }),
                    schema: None,
                    reads: None,
                    untyped: false,
                    at: span,
                },
                Param {
                    name: Text::new("event_name"),
                    default: Some(Row {
                        value: first,
                        slots: 0,
                        kinds: Vec::new(),
                    }),
                    reads: None,
                    schema: Some(Schema {
                        kinds: Kinds::TEXT,
                        ..Schema::any()
                    }),
                    untyped: false,
                    at: span,
                },
            ],
            head: ActionHead {
                name,
                description: Vec::new(),
                params: vec![
                    HeadParam {
                        name: "event".to_owned(),
                        kind: ParamType::Record,
                        default: Some("{}".to_owned()),
                        or_none: false,
                    },
                    HeadParam {
                        name: "event_name".to_owned(),
                        kind: ParamType::Text,
                        default: Some({
                            let mut written = String::new();
                            crate::json::write_text(&mut written, by);
                            written
                        }),
                        or_none: false,
                    },
                ],
            },
            block,
            slots,
            names,
            kinds: Vec::new(),
            gives: crate::kinds::Known::Any,
            side_by_side: false,
            may_rest: false,
            asks_outside: false,
            is_used_whole: false,
        });
        self.form.actions.len() as u32 - 1
    }

    /// The names of the slots that were given since the names were last taken, by
    /// their slots. With `event`, the first two slots are the event of a rule and its
    /// name, given where the rule begins.
    fn names(&mut self, event: Option<Span>) -> Vec<Option<(Box<str>, Span)>> {
        let mut names = vec![None; self.finder.slots as usize];
        for (slot, name, at) in std::mem::take(&mut self.finder.named) {
            if let Some(of) = names.get_mut(slot as usize) {
                *of = Some((name.into(), at));
            }
        }
        if let Some(at) = event {
            for (slot, name) in names.iter_mut().zip(["event", "event_name"]) {
                *slot = Some((name.into(), at));
            }
        }
        names
    }

    /// A slot that no name of the text has.
    fn slot(&mut self) -> u32 {
        self.finder.slots += 1;
        self.finder.slots - 1
    }

    fn block(&mut self, block: &'a tree::Block) -> BlockAt {
        self.finder.open();
        let mut made = Block::default();
        let mut before = Vec::new();
        for step in &block.steps {
            let lowered = self.step(step, &mut before);
            if !before.is_empty() {
                for (step, span) in before.drain(..) {
                    made.steps.push(step);
                    made.spans.push(span);
                }
            }
            made.steps.push(lowered);
            made.spans.push(step.span);
        }
        self.finder.close();
        self.form.blocks.push(made);
        self.form.blocks.len() as BlockAt - 1
    }

    /// A step, with the steps that it needs `before` it.
    fn step(&mut self, step: &'a tree::Step, before: &mut Vec<(Step, Span)>) -> Step {
        match &step.kind {
            StepKind::Match(of) => self.match_step(of, step.span, before),
            StepKind::Call(call) => self.call_step(call),
            StepKind::Let { name, value } => {
                let value = self.value(value);
                Step::Let {
                    slot: self.finder.declare(name, Local::Let),
                    value,
                }
            }
            StepKind::Set {
                name,
                places,
                add,
                value,
            } => {
                let places: Vec<At> = places
                    .iter()
                    .map(|place| match place {
                        Place::Field(name) => self
                            .form
                            .node(Node::Constant(Value::text(&*name.text)), name.span),
                        Place::At(key) => self.value(key),
                    })
                    .collect();
                // `set NAME = NAME + VALUE` is `set NAME += VALUE`: the value is put
                // at the end of what the name has.
                let (add, value) = match &value.kind {
                    ValueKind::Chain { first, rest }
                        if !*add && places.is_empty() && is_added_to(name, first, rest) =>
                    {
                        (true, &rest[0].1)
                    }
                    _ => (*add, value),
                };
                let value = self.value(value);
                match self.finder.slot_of(&name.text) {
                    Some(slot) => {
                        self.is_set(slot);
                        Step::Set {
                            slot,
                            places,
                            add,
                            value,
                        }
                    }
                    None => match self.keep_at.get(&*name.text) {
                        Some(keep) => Step::Keep {
                            keep: *keep,
                            places,
                            add,
                            value,
                        },
                        None => Step::Unbuilt("a `set` of a name that nothing gave"),
                    },
                }
            }
            StepKind::If { arms, otherwise } => {
                let mut ways = self.ways();
                let arms = arms.iter();
                let arms = arms.map(|(test, block)| (self.value(test), self.way(&mut ways, block)));
                let arms = arms.collect();
                let otherwise = otherwise.as_ref();
                let otherwise = otherwise.map(|block| self.way(&mut ways, block));
                self.behind(ways);
                Step::If { arms, otherwise }
            }
            StepKind::For {
                name,
                list,
                filter,
                take,
                block,
            } => {
                // The list and the number of `take` are computed once, before any element.
                let list = self.value(list);
                let stream = self.stream(list);
                let take = take.as_ref().map(|take| self.value(take));
                self.is_done_again(block);
                self.finder.open();
                let slot = self.finder.declare(name, Local::Element);
                let filter = filter.as_ref().map(|filter| self.value(filter));
                let block = self.block(block);
                self.finder.close();
                if let Some((fact, args)) = stream {
                    let host: &Host = self.finder.host;
                    let of = host.fact(&self.form.facts[fact as usize]);
                    return Step::ForStream {
                        slot,
                        fact,
                        asks_outside: matches!(of, Mounted::Here(fact) if fact.is_asked_for),
                        args,
                        filter,
                        take,
                        block,
                    };
                }
                Step::For {
                    slot,
                    list,
                    filter,
                    take,
                    block,
                }
            }
            StepKind::While { test, block } => {
                self.is_done_again(block);
                Step::While {
                    test: self.value(test),
                    block: self.block(block),
                }
            }
            StepKind::Wait(value) => Step::Wait(self.value(value)),
            StepKind::WaitUntil {
                test,
                limit,
                otherwise,
            } => Step::WaitUntil {
                test: self.value(test),
                limit: self.value(limit),
                otherwise: self.otherwise(otherwise.as_ref()),
            },
            StepKind::Defer(block) => Step::Defer(self.deferred(block)),
            StepKind::Return(value) => Step::Return(self.value(value)),
            StepKind::Stop => Step::Stop,
            StepKind::Break => Step::Break,
            StepKind::Continue => Step::Continue,
            StepKind::Fail(value) => Step::Fail(self.value(value)),
        }
    }

    /// The fact after the `in` of a `for`, with its arguments, where it is one that gives
    /// its elements one at a time. The node says what the name was found to be: a name
    /// of the file, or of one that it uses, may be that of such a fact as well.
    fn stream(&self, list: At) -> Option<(u32, Vec<At>)> {
        let Node::Fact { fact, args, .. } = &self.form.nodes[list as usize] else {
            return None;
        };
        let host: &Host = self.finder.host;
        let name = &self.form.facts[*fact as usize];
        matches!(host.fact(name), Mounted::Here(fact) if fact.stream).then(|| (*fact, args.clone()))
    }

    /// The block after `else`, in which `failed` is there.
    fn otherwise(&mut self, otherwise: Option<&'a tree::Else>) -> Option<Else> {
        match otherwise? {
            tree::Else::Pass(_) => Some(Else::Pass),
            tree::Else::Steps(block) => {
                let failed = self.slot();
                // `failed` is the name of that slot, given where the block begins.
                self.finder.named.push((failed, "failed", block.span));
                self.failed.push(failed);
                let outside = std::mem::replace(&mut self.finder.failed, true);
                let mut ways = self.ways();
                let block = self.way(&mut ways, block);
                self.behind(ways);
                self.finder.failed = outside;
                self.failed.pop();
                Some(Else::Steps { block, failed })
            }
        }
    }

    /// One use of an action. The list of a call for each element is computed once,
    /// before any use, and the arguments anew for each element, which they may read.
    fn call_step(&mut self, call: &'a tree::Call) -> Step {
        let each = call.each.as_ref().map(|each| {
            let list = self.value(&each.list);
            let take = each.take.as_ref().map(|take| self.value(take));
            let most = each.most.as_ref().map(|most| self.value(most));
            self.finder.open();
            let slot = self.finder.declare(&each.name, Local::Element);
            let filter = each.filter.as_ref().map(|filter| self.value(filter));
            Each {
                slot,
                list,
                filter,
                take,
                most,
                apart: each.apart.is_some(),
            }
        });
        let action = self.callee(call);
        let retry = call.retry.as_ref().map(|retry| Retry {
            times: match &retry.times.kind {
                ValueKind::Int(times) if u32::try_from(*times).is_ok() => {
                    crate::form::Tries::Written(*times as u32)
                }
                _ => crate::form::Tries::Value(self.value(&retry.times)),
            },
            wait: retry.wait.as_ref().map(|wait| self.value(wait)),
        });
        if call.each.is_some() {
            self.finder.close();
        }
        let otherwise = self.otherwise(call.otherwise.as_ref());
        let result = call
            .result
            .as_ref()
            .map(|result| self.finder.declare(result, Local::As));
        match action {
            Ok(action) => Step::Call(Box::new(Call {
                action,
                retry,
                each,
                result,
                otherwise,
                is_whole: false,
                line: Cell::new(0),
            })),
            Err(what) => Step::Unbuilt(what),
        }
    }

    /// The action that a call uses, with its arguments: an action of the file, or one of
    /// a pack that the place mounts.
    fn callee(&mut self, call: &'a tree::Call) -> Result<Callee, &'static str> {
        let text = call.name.text();
        let first = &*call.name.words[0].text;
        let single = call.name.words.len() == 1;
        if single && let Some(action) = self.finder.actions.get(first).copied() {
            // The argument that is written first is that of the first parameter.
            let mut args = vec![None; action.params.len()];
            if let (Some(main), Some(slot)) = (&call.main, args.first_mut()) {
                *slot = Some(self.value(main));
            }
            for (name, value) in &call.arguments {
                let value = self.value(value);
                let params = action.params.iter();
                let at = params
                    .into_iter()
                    .position(|param| param.name.text == name.text);
                if let Some(slot) = at.and_then(|at| args.get_mut(at)) {
                    *slot = Some(value);
                }
            }
            let action = self.action_at.get(first).copied().unwrap_or(0);
            return Ok(Callee::OfFile {
                form: self.own,
                action,
                args,
            });
        }
        if !single && self.finder.uses.contains_key(first) {
            // An action that a used file gives: `ver.tag "v2"`.
            let given = given_name(&call.name);
            let exports = self.finder.given_by(first);
            let found = exports.and_then(|exports| {
                let action = *exports.action_at.get(&given)?;
                Some((exports.form?, action, exports.actions.get(&given)?))
            });
            let Some((form, action, heads)) = found else {
                return Err("an action of a file that was not read");
            };
            let mut args = vec![None; heads.len()];
            if let (Some(main), Some(slot)) = (&call.main, args.first_mut()) {
                *slot = Some(self.value(main));
            }
            for (name, value) in &call.arguments {
                let value = self.value(value);
                let at = heads.iter().position(|head| head.name == *name.text);
                if let Some(slot) = at.and_then(|at| args.get_mut(at)) {
                    *slot = Some(value);
                }
            }
            return Ok(Callee::OfFile { form, action, args });
        }
        let host: &'a Host = self.finder.host;
        let Mounted::Here(action) = host.action(&text) else {
            return Err("an action that the place does not have");
        };
        let mut args = Vec::with_capacity(call.arguments.len() + 1);
        if let (Some(main), Some(name)) = (&call.main, &action.main) {
            args.push((Text::new(name.as_str()), self.value(main)));
        }
        for (name, value) in &call.arguments {
            args.push((Text::new(&*name.text), self.value(value)));
        }
        let at = match self.pack_action_at.get(&*text) {
            Some(at) => *at,
            None => {
                let at = self.form.pack_actions.len() as u32;
                self.form.pack_actions.push(PackAction {
                    name: (&*text).into(),
                    pack: host.pack_of_action(&text).unwrap_or_default().into(),
                    params: action.params.clone(),
                    gives: (action.gives != Schema::any()).then(|| action.gives.clone().into()),
                    is_asked_for: action.is_asked_for,
                });
                self.pack_action_at.insert(text.into_owned(), at);
                self.pack_names.push(Rc::default());
                at
            }
        };
        let written = || args.iter().map(|(name, _)| name);
        let names = &mut self.pack_names[at as usize];
        if !written().eq(names.as_slice()) {
            *names = Names::of(written().cloned());
        }
        Ok(Callee::OfPack {
            action: at,
            names: names.clone(),
            args,
            fits: Cell::new(Fits::Unused),
        })
    }

    fn fact(&mut self, name: &str) -> u32 {
        if let Some(at) = self.fact_at.get(name) {
            return *at;
        }
        let at = self.form.facts.len() as u32;
        self.form.facts.push(name.into());
        let host: &Host = self.finder.host;
        if let Mounted::Here(fact) = host.fact(name)
            && let Some(params) = &fact.params
            && params.names_hosts()
        {
            let reaching = self.form.reaching.get_or_insert_default();
            reaching.0.push((at, Rc::new(params.clone())));
        }
        self.fact_at.insert(name.to_owned(), at);
        at
    }

    fn pattern(&mut self, text: &str) -> u32 {
        // The pattern was read with the names: one that is none never comes here.
        let pattern = Pattern::new(text)
            .or_else(|_| Pattern::new(""))
            .expect("the empty pattern is one");
        self.form.patterns.push(pattern);
        self.form.patterns.len() as u32 - 1
    }

    /// A pattern that has a name, which may stand in many places.
    fn named_pattern(&mut self, text: &'a str) -> u32 {
        if let Some(at) = self.pattern_at.get(text) {
            return *at;
        }
        let at = self.pattern(text);
        self.pattern_at.insert(text, at);
        at
    }

    fn body(&mut self, body: &'a tree::Body, span: Span) -> At {
        self.finder.open();
        let mut lets = Vec::with_capacity(body.lets.len());
        for (name, value) in &body.lets {
            let value = self.value(value);
            lets.push((self.finder.declare(name, Local::Element), value));
        }
        let mut at = self.value(&body.value);
        self.finder.close();
        for (slot, value) in lets.into_iter().rev() {
            at = self.form.node(
                Node::Let {
                    slot,
                    value,
                    then: at,
                },
                span,
            );
        }
        at
    }

    /// A function that is written where it is given.
    fn given(&mut self, name: &'a tree::Word, value: &'a tree::Value) -> Given {
        self.finder.open();
        let slot = self.finder.declare(name, Local::Element);
        let value = self.value(value);
        self.finder.close();
        Given { slot, value }
    }

    /// The fields of a record of what an example is given. A failure is none of them: it goes
    /// to `failures`, under the whole name of its fact or action, of which `name` is what stands
    /// before this record. What gives a failure is found there, and no data is taken for one: where
    /// a text that the file writes looks like the name of a failure, it is a key that is computed,
    /// and [`crate::examples`] tells the two apart by that.
    fn given_fields(
        &mut self,
        fields: &'a [tree::Field],
        name: Option<&str>,
        failures: &mut Vec<(FieldKey, At)>,
    ) -> Vec<(FieldKey, At)> {
        let mut given = Vec::with_capacity(fields.len());
        for tree::Field {
            key: written,
            value,
        } in fields
        {
            let key = self.field_key(written);
            let whole = match (&key, name) {
                (FieldKey::Name(word), Some(name)) => format!("{name}.{word}"),
                (FieldKey::Name(word), None) => word.to_string(),
                (FieldKey::Computed(_), _) => String::new(),
            };
            let value = match &value.kind {
                ValueKind::Fails(failure) => {
                    let name = Text::new(crate::assumed::failing(&whole));
                    failures.push((FieldKey::Name(name), self.value(failure)));
                    continue;
                }
                ValueKind::Record(inside) => {
                    let inside = self.given_fields(inside, Some(&whole), failures);
                    self.form.node(Node::Record(inside), value.span)
                }
                _ => self.value(value),
            };
            let key = match (key, written) {
                (FieldKey::Name(word), Key::Text(at))
                    if name.is_none() && crate::assumed::is_failing(word.as_str()) =>
                {
                    let word = Node::Constant(Value::Text(word));
                    FieldKey::Computed(self.form.node(word, at.span))
                }
                (key, _) => key,
            };
            given.push((key, value));
        }
        given
    }

    fn field_key(&mut self, key: &'a Key) -> FieldKey {
        match key {
            Key::Word(name) | Key::Text(name) => FieldKey::Name(Text::new(&*name.text)),
            Key::Computed(key) => FieldKey::Computed(self.value(key)),
            // The call as it is written, which `Assumed` reads.
            Key::Use(call) => FieldKey::Name(Text::new(call.span.of(self.finder.source))),
        }
    }

    fn value(&mut self, value: &'a tree::Value) -> At {
        let span = value.span;
        let node = match &value.kind {
            ValueKind::None => Node::Constant(Value::None),
            ValueKind::Bool(truth) => Node::Constant(Value::bool(*truth)),
            ValueKind::Int(int) => Node::Constant(Value::Int(*int)),
            ValueKind::Num(num) => Node::Constant(Value::Num(*num)),
            ValueKind::Duration(duration) => Node::Constant(Value::Duration(*duration)),
            ValueKind::Text { text, .. } => Node::Constant(Value::text(&**text)),
            ValueKind::Bytes(bytes) => Node::Constant(Value::bytes(&**bytes)),
            ValueKind::TextWith(parts) => {
                let mut white = "";
                let parts = parts.iter().map(|part| match part {
                    TextPart::Text(text) => Part::Text(Text::new(&**text)),
                    TextPart::Aligns(text) => {
                        white = text.rsplit('\n').next().unwrap_or_default();
                        Part::Text(Text::new(&**text))
                    }
                    TextPart::Value(value) => {
                        let (value, white) = (self.value(value), std::mem::take(&mut white));
                        if white.is_empty() {
                            Part::Value(value)
                        } else {
                            Part::Aligned(Box::new((value, Text::new(white))))
                        }
                    }
                });
                Node::TextWith(parts.collect())
            }
            // A pattern stands where it is used, and those places read it themselves.
            ValueKind::Pattern(_) => Node::Unbuilt("a pattern that stands as a value"),
            ValueKind::Name(name) => return self.name(name),
            ValueKind::Call { name, arguments } => return self.call(name, arguments, span),
            ValueKind::List(values) => {
                Node::List(values.iter().map(|value| self.value(value)).collect())
            }
            ValueKind::Build(build) => {
                let list = self.value(&build.list);
                let take = build.take.as_ref().map(|take| self.value(take));
                self.finder.open();
                let slot = self.finder.declare(&build.name, Local::Element);
                let filter = build.filter.as_ref().map(|filter| self.value(filter));
                let key = build.key.as_ref().map(|key| self.value(key));
                let value = self.value(&build.value);
                self.finder.close();
                Node::Build {
                    key,
                    value,
                    slot,
                    list,
                    filter,
                    take,
                }
            }
            ValueKind::Record(fields) => {
                let fields = (fields.iter())
                    .map(|field| (self.field_key(&field.key), self.value(&field.value)));
                Node::Record(fields.collect())
            }
            // What an example is given is read by `given_row`.
            ValueKind::Fails(failure) => return self.value(failure),
            ValueKind::Search(search) => {
                let list = self.value(&search.list);
                self.finder.open();
                let slot = self.finder.declare(&search.name, Local::Element);
                let filter = search.filter.as_ref().map(|filter| self.value(filter));
                self.finder.close();
                Node::Search {
                    quantity: search.quantity,
                    slot,
                    list,
                    filter,
                }
            }
            ValueKind::Body(body) => return self.body(body, span),
            ValueKind::Match(of) => return self.match_value(of, span),
            ValueKind::Piece { base, places } => {
                let mut at = self.value(base);
                for (number, place) in places.iter().enumerate() {
                    let (key, end) = match place {
                        Place::Field(name) => (
                            self.form
                                .node(Node::Constant(Value::text(&*name.text)), name.span),
                            name.span,
                        ),
                        Place::At(key) => (self.value(key), key.span),
                    };
                    // The last place ends where the value does, which holds the `]`
                    // after a key: a place before it ends with its key.
                    let whole = if number + 1 == places.len() {
                        span
                    } else {
                        base.span.to(end)
                    };
                    at = self.form.node(Node::Index { base: at, key }, whole);
                }
                return at;
            }
            ValueKind::Negative(inside) => Node::Negative(self.value(inside)),
            ValueKind::Not { times, value } => Node::Not {
                value: self.value(value),
                times: *times,
            },
            ValueKind::Chain { first, rest } => {
                let mut at = self.value(first);
                for (operator, right) in rest {
                    let right_at = self.value(right);
                    at = self.form.node(
                        Node::Arithmetic {
                            operator: *operator,
                            left: at,
                            right: right_at,
                        },
                        first.span.to(right.span),
                    );
                }
                return at;
            }
            ValueKind::Default(values) | ValueKind::And(values) | ValueKind::Or(values) => {
                let Some((first, rest)) = values.split_first() else {
                    return self.none(span);
                };
                let mut at = self.value(first);
                for second in rest {
                    let second_at = self.value(second);
                    let node = match &value.kind {
                        ValueKind::Default(_) => Node::Default {
                            first: at,
                            second: second_at,
                            all: false,
                        },
                        ValueKind::And(_) => Node::And {
                            first: at,
                            second: second_at,
                        },
                        _ => Node::Or {
                            first: at,
                            second: second_at,
                        },
                    };
                    at = self.form.node(node, first.span.to(second.span));
                }
                return at;
            }
            ValueKind::Test {
                left,
                compare,
                right,
            } => {
                let left = self.value(left);
                let named = match (compare, &right.kind) {
                    (Compare::Matches, ValueKind::Name(name)) => self.finder.pattern_named(name),
                    _ => None,
                };
                match (compare, &right.kind, named) {
                    (Compare::Matches, ValueKind::Pattern(text), _) => Node::Matches {
                        left,
                        pattern: self.pattern(text),
                    },
                    (Compare::Matches, _, Some(pattern)) => Node::Matches {
                        left,
                        pattern: self.named_pattern(pattern),
                    },
                    (Compare::Matches, ValueKind::Text { text, .. }, _) => {
                        self.form.stars.push(Stars::new(text));
                        Node::Stars {
                            left,
                            stars: self.form.stars.len() as u32 - 1,
                        }
                    }
                    (compare, _, _) => {
                        let right = self.value(right);
                        match compare {
                            Compare::Matches => Node::StarsOf { left, right },
                            Compare::Equal => Node::Equal {
                                left,
                                right,
                                negated: false,
                            },
                            Compare::NotEqual => Node::Equal {
                                left,
                                right,
                                negated: true,
                            },
                            Compare::Less => Node::Order {
                                left,
                                right,
                                order: Order::Less,
                            },
                            Compare::LessEqual => Node::Order {
                                left,
                                right,
                                order: Order::LessEqual,
                            },
                            Compare::Greater => Node::Order {
                                left,
                                right,
                                order: Order::Greater,
                            },
                            Compare::GreaterEqual => Node::Order {
                                left,
                                right,
                                order: Order::GreaterEqual,
                            },
                            Compare::In => Node::In {
                                left,
                                right,
                                negated: false,
                            },
                            Compare::NotIn => Node::In {
                                left,
                                right,
                                negated: true,
                            },
                            Compare::Starts => Node::Starts {
                                left,
                                right,
                                at_end: false,
                            },
                            Compare::Ends => Node::Starts {
                                left,
                                right,
                                at_end: true,
                            },
                        }
                    }
                }
            }
            ValueKind::If { arms, otherwise } => {
                let mut at = self.value(otherwise);
                for (number, (test, then)) in arms.iter().enumerate().rev() {
                    let (test_at, then_at) = (self.value(test), self.value(then));
                    // The first `if` stands where the value does, from its word: one
                    // after an `else` begins with its condition.
                    let whole = if number == 0 {
                        span
                    } else {
                        test.span.to(otherwise.span)
                    };
                    at = self.form.node(
                        Node::If {
                            test: test_at,
                            then: then_at,
                            otherwise: at,
                        },
                        whole,
                    );
                }
                return at;
            }
        };
        self.form.node(node, span)
    }

    /// A name: what it is, and the words after that as fields of its value.
    fn name(&mut self, name: &'a Name) -> At {
        let words: Vec<&str> = name.words.iter().map(|word| &*word.text).collect();
        // What a part of a `match` fits, which its value is known to be there.
        let root = if self.known.is_empty() {
            None
        } else {
            self.root(&words)
        };
        if let Some((root, taken)) = root {
            for fields in (0..=words.len() - taken).rev() {
                let place = &name.words[taken..taken + fields];
                let Some((slot, of)) = self.slot_of_part(root, place) else {
                    continue;
                };
                let first = name.words[0].span;
                let end = name.words[taken + fields - 1].span;
                let at = self.form.node(Node::Slot(slot), first.to(end));
                self.form.matches_mut().in_part.insert(at, of);
                return self.fields_of(at, first, &name.words[taken + fields..], None);
            }
        }
        let (node, taken) = match self.finder.lookup(&words) {
            Lookup::Local(slot) => (Node::Slot(slot), 1),
            Lookup::Let(target) => (
                Node::FileLet {
                    form: self.own,
                    number: self.let_at.get(target).copied().unwrap_or(0),
                },
                1,
            ),
            // Its name alone is what empty brackets behind it are.
            Lookup::Fact {
                fact,
                name: of_fact,
                words: count,
            } => {
                let args = self.of_fact(fact, &[], name.span());
                let of_file = fact.of_file;
                let fact = self.fact(&of_fact);
                let fact = Node::Fact {
                    fact,
                    of_file,
                    args,
                };
                (fact, count)
            }
            Lookup::Keep => {
                // Where nothing was set, the value of its `keep`: the row of that
                // value stands after the `let`s of the text.
                let keep = self.keep_at.get(words[0]).copied().unwrap_or(0);
                let read = Node::FileLet {
                    form: self.own,
                    number: self.lets + keep,
                };
                let begins = self.form.node(read, name.words[0].span);
                (Node::Kept { keep, begins }, 1)
            }
            // A `let` that a used file gives: `ver.limit`.
            Lookup::Used => {
                let exports = self.finder.given_by(words[0]);
                let found = exports.and_then(|exports| {
                    let number = *exports.let_at.get(*words.get(1)?)?;
                    Some(Node::FileLet {
                        form: exports.form?,
                        number,
                    })
                });
                let unread = Node::Unbuilt("a name of a file that was not read");
                (found.unwrap_or(unread), 2.min(words.len()))
            }
            Lookup::Pi => {
                let pi = Value::num(std::f64::consts::PI).expect("pi is in the range");
                (Node::Constant(pi), 2)
            }
            Lookup::Event => (Node::Slot(0), 1),
            Lookup::EventName => (Node::Slot(1), 1),
            Lookup::Failed => match self.failed.last() {
                Some(slot) => (Node::Slot(*slot), 1),
                None => (Node::Unbuilt("`failed`"), 1),
            },
            Lookup::Pattern(_) => (Node::Unbuilt("the name of a pattern as a value"), 1),
            Lookup::NotMounted(_) | Lookup::Nothing => {
                (Node::Unbuilt("a name that nothing has"), words.len())
            }
        };
        let first = name.words[0].span;
        let taken = taken.max(1);
        let at = self.form.node(node, first.to(name.words[taken - 1].span));
        let fields = &name.words[taken..];
        if fields.is_empty() && root.is_none() {
            return at;
        }
        self.fields_of(at, first, fields, root.map(|(root, _)| root))
    }

    /// The fields of a value, one in the other. Where a part of a `match` that is open may fit
    /// the value or one of them, the value is that of `root`.
    #[inline]
    fn fields_of(&mut self, mut at: At, first: Span, names: &[Word], root: Option<Root>) -> At {
        if let Some(root) = root {
            self.is_of_part(at, root, &[]);
        }
        for (before, word) in names.iter().enumerate() {
            let key = Node::Constant(Value::text(&*word.text));
            let key = self.form.node(key, word.span);
            let whole = first.to(word.span);
            at = self.form.node(Node::Index { base: at, key }, whole);
            if let Some(root) = root {
                self.is_of_part(at, root, &names[..=before]);
            }
        }
        at
    }

    /// One argument as a value.
    fn argument(&mut self, argument: Option<&'a Argument>, span: Span) -> At {
        match argument.map(|argument| &argument.value) {
            Some(tree::Given::Value(value)) => self.value(value),
            Some(tree::Given::Function { .. }) => self.form.node(
                Node::Unbuilt("a function that is given where none is taken"),
                span,
            ),
            None => self.none(span),
        }
    }

    /// The arguments of a use of a fact, in the order of its parameters: one that is left
    /// out has its place among them.
    fn of_fact(&mut self, fact: &Fact, arguments: &'a [Argument], span: Span) -> Vec<At> {
        let params = fact.params.iter();
        let params = params.flat_map(|params| params.properties.iter());
        let names: Vec<&str> = params.map(|(name, _)| &**name).collect();
        let args = placed(&names, arguments).into_iter();
        args.map(|argument| {
            let at = self.argument(argument, span);
            if argument.is_none() {
                self.form.left_out.push(at);
            }
            at
        })
        .collect()
    }

    /// A name with brackets after it, which is what the part that finds names says.
    fn call(&mut self, name: &'a Name, arguments: &'a [Argument], span: Span) -> At {
        let text = name.text();
        match self.finder.called(name) {
            Called::OfFile(function) => {
                let params = function.params.iter();
                let names: Vec<&str> = params.map(|param| &*param.name.text).collect();
                let of_file = &*function.name.text;
                let function = self.function_at.get(of_file).copied().unwrap_or(0);
                self.call_file(self.own, function, &names, arguments, span)
            }
            Called::Declared => {
                let record = self.finder.records.get(&text).cloned();
                self.read_by(record, arguments, span)
            }
            // A function that a used file gives: `ver.parse(tag)`.
            Called::OfUsed => {
                let given = given_name(name);
                let exports = self.finder.given_by(&name.words[0].text);
                if let Some(record) = exports.and_then(|exports| exports.records.get(&given)) {
                    return self.read_by(Some(record.clone()), arguments, span);
                }
                let found = exports.and_then(|exports| {
                    let function = *exports.function_at.get(&given)?;
                    Some((exports.form?, function, exports.functions.get(&given)?))
                });
                let Some((form, function, heads)) = found else {
                    let unread = Node::Unbuilt("a function of a file that was not read");
                    return self.form.node(unread, span);
                };
                let names: Vec<&str> = heads.iter().map(|head| head.name.as_str()).collect();
                self.call_file(form, function, &names, arguments, span)
            }
            Called::OfLanguage(function) => self.language(function, arguments, span),
            Called::Fact(fact) | Called::PlainFact(fact) => {
                let args = self.of_fact(fact, arguments, span);
                let of_file = fact.of_file;
                let fact = self.fact(&text);
                let fact = Node::Fact {
                    fact,
                    of_file,
                    args,
                };
                self.form.node(fact, span)
            }
            Called::Answer(answer) => self.answer(answer, arguments, span),
            // A file with such a name has an error, and is not run.
            Called::NotMounted | Called::Nothing => self
                .form
                .node(Node::Unbuilt("a name that is no function"), span),
        }
    }

    /// The number of a declared record in the form.
    fn record(&mut self, record: Rc<Declaration>) -> u32 {
        let next = self.form.records.len() as u32;
        let number = *self.record_at.entry(Rc::as_ptr(&record)).or_insert(next);
        if number == next {
            self.form.records.push(record);
        }
        number
    }

    /// `NAME(x)` of a declared record.
    fn read_by(
        &mut self,
        record: Option<Rc<Declaration>>,
        arguments: &'a [Argument],
        span: Span,
    ) -> At {
        // Where nothing is made of a declaration, the file has an error, and is not run.
        let Some(record) = record else {
            let unread = Node::Unbuilt("a record whose declaration has an error");
            return self.form.node(unread, span);
        };
        let value = self.argument(arguments.first(), span);
        let number = self.record(record);
        let node = Node::Read {
            record: number,
            value,
        };
        self.form.node(node, span)
    }

    /// A use of a function of a file, with its arguments in the order of its head.
    fn call_file(
        &mut self,
        form: u32,
        function: u32,
        names: &[&str],
        arguments: &'a [Argument],
        span: Span,
    ) -> At {
        let args = placed(names, arguments)
            .into_iter()
            .map(|argument| argument.map(|argument| self.argument(Some(argument), span)))
            .collect();
        let node = Node::CallFile {
            form,
            function,
            args,
        };
        self.form.node(node, span)
    }

    /// An answer of the rule's events: a record with the answer's name in its field
    /// `answer`, and each argument under the name of its parameter.
    fn answer(&mut self, answer: &'a Answer, arguments: &'a [Argument], span: Span) -> At {
        let said = Node::Constant(Value::text(answer.name.as_str()));
        let said = self.form.node(said, span);
        let mut fields = vec![(FieldKey::Name(Text::new("answer")), said)];
        for argument in arguments {
            let key = match (&argument.name, &answer.main) {
                (Some(name), _) => &*name.text,
                (None, Some(main)) => main.as_str(),
                (None, None) => continue,
            };
            let value = self.argument(Some(argument), span);
            if let Some(schema) = answer.params.property(key) {
                self.form.answered.push(Answered {
                    at: value,
                    kinds: schema.kinds,
                    items: schema.items.as_ref().map(|items| items.kinds),
                    param: key.into(),
                    answer: answer.name.as_str().into(),
                });
            }
            fields.push((FieldKey::Name(Text::new(key)), value));
        }
        self.form.node(Node::Record(fields), span)
    }

    /// A use of a function of the language.
    fn language(
        &mut self,
        function: &'static functions::Function,
        arguments: &'a [Argument],
        span: Span,
    ) -> At {
        let names: Vec<&str> = function.params.iter().map(|param| param.name).collect();
        let (mut args, mut by, mut pattern) = (Vec::with_capacity(names.len()), None, 0);
        for (param, argument) in function.params.iter().zip(placed(&names, arguments)) {
            let at = match (param.takes, argument.map(|argument| &argument.value)) {
                (
                    Takes::Pattern,
                    Some(tree::Given::Value(tree::Value {
                        kind: ValueKind::Pattern(text),
                        ..
                    })),
                ) => {
                    pattern = self.pattern(text);
                    self.none(span)
                }
                (
                    Takes::Pattern,
                    Some(tree::Given::Value(tree::Value {
                        kind: ValueKind::Name(name),
                        ..
                    })),
                ) => {
                    let named = self.finder.pattern_named(name);
                    debug_assert!(named.is_some(), "a name that is no pattern was found");
                    pattern = self.named_pattern(named.unwrap_or_default());
                    self.none(span)
                }
                (Takes::ValueOrFunction, Some(tree::Given::Function { name, value })) => {
                    by = Some(self.given(name, value));
                    self.none(span)
                }
                _ => self.argument(argument, span),
            };
            args.push(at);
        }
        let node = match function.run {
            Run::Pattern => {
                let which = PatternUse::of(function.name).unwrap_or(PatternUse::Replace);
                let new = (which == PatternUse::Replace && by.is_none()).then(|| args[2]);
                // One that is left out, or `none`, is no number to hold the matches to.
                let exactly = args.get(3).copied().filter(|exactly| {
                    let node = &self.form.nodes[*exactly as usize];
                    !matches!(node, Node::Constant(Value::None))
                });
                Node::Pattern {
                    which,
                    text: args[0],
                    pattern,
                    new,
                    exactly,
                    each: by,
                }
            }
            _ => {
                let function = FUNCTIONS
                    .iter()
                    .position(|listed| listed.name == function.name)
                    .unwrap_or(0) as u32;
                Node::Call { function, args, by }
            }
        };
        let at = self.form.node(node, span);
        let is_unnamed = arguments.iter().all(|argument| argument.name.is_none());
        if function.of_one_list.is_some() && arguments.len() > 1 && is_unnamed {
            self.form.unnamed.push(at);
        }
        at
    }
}
