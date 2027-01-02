//! What is given for one call of a fact or of an action, and not for every call of its name:
//! `file.read("a.txt"): "red"` in the record of an example, and
//! `--assume 'file.read("a.txt")="red"'` of a command (RFC 0017, "The language: examples").
//!
//! Such a one stands in the record under its call as a text, as it was written. That is no
//! name that a fact, an action, a parameter or a kept value can have, so what looks for one
//! of those passes over it.
//!
//! A failure that is given stands there as well, under [`failing`] of its name or its call.

use crate::examples::failing::failure_of;
use crate::failure::{Failure, Fallible, Work};
use crate::finding::Level;
use crate::fits::Taker;
use crate::gathered::Seen;
use crate::host::{Host, Mounted};
use crate::names::arguments::counted;
use crate::names::listed;
use crate::names::records::written;
use crate::pack::{Limits, Schema};
use crate::tree::{Argument, Given, ItemKind, Key, ValueKind};
use crate::value::{Record, Text, Value};
use crate::{ValueError, parse, read_value, token};

/// What is given for calls with certain arguments, by the names of their facts and actions.
#[derive(Debug, Default)]
pub struct Assumed {
    names: Vec<OfName>,
    /// What fails at every use, by the names of the facts and the actions.
    failures: Vec<(Box<str>, Fallible<Value>)>,
}

#[derive(Debug)]
struct OfName {
    name: Box<str>,
    /// Whether the name is that of a fact, and not of an action.
    is_fact: bool,
    /// Its parameters in the order of its pack, each with what a call that leaves it out
    /// has for it.
    params: Vec<(Text, Value)>,
    /// The calls in the order in which they are written.
    calls: Vec<OfCall>,
    /// Them by what they write. A file has room for a hundred thousand calls, so none of
    /// them is sought by going through the others.
    forms: Vec<Form>,
}

#[derive(Debug)]
struct OfCall {
    /// The call as it was written.
    said: Box<str>,
    gives: Fallible<Value>,
}

/// The calls that write arguments for the same parameters.
#[derive(Debug, Default)]
struct Form {
    /// The places of those parameters, the least one first.
    writes: Vec<usize>,
    /// Of each call the arguments for them, as a list.
    args: Vec<Value>,
    seen: Seen,
    /// The place of each among the calls of the name.
    calls: Vec<usize>,
}

/// What stands before a name or a call that fails, where it stands in the record. A name has no
/// space.
const FAILS: &str = "fails ";

/// Under what a failure stands in the record of what is given, for a fact, an action, or one call
/// of it.
#[must_use]
pub fn failing(said: &str) -> String {
    format!("{FAILS}{said}")
}

/// Whether it is such a one. A text that a file writes as a key may look like one.
pub(crate) fn is_failing(said: &str) -> bool {
    said.starts_with(FAILS)
}

/// The name or the call that such a one stands for, or any other as it is.
#[must_use]
pub fn given_name(said: &str) -> &str {
    said.strip_prefix(FAILS).unwrap_or(said)
}

/// What `NAME=VALUE` of a command gives, as it stands in the record of what is given: the value
/// under its name or its call, or, with `fails` before it, the failure.
///
/// # Errors
///
/// As [`crate::read_value`] has them.
pub fn read_given(name: &str, written: &str) -> Result<(String, Value), ValueError> {
    // A value that is written has no names, so this word is none of it.
    let fails = written.trim_start().strip_prefix("fails");
    match fails.filter(|failure| !failure.starts_with(|next: char| next.is_alphanumeric())) {
        Some(failure) => Ok((failing(name), read_value(failure)?)),
        None => Ok((name.to_owned(), read_value(written)?)),
    }
}

/// The failure that is given by what stands behind `fails`.
///
/// # Errors
///
/// What is wrong with it, in a sentence.
pub fn given_failure(said: &Value) -> Result<Box<Failure>, String> {
    failure_of(said)
}

/// The most of the calls of a name that a sentence lists.
const LISTED: usize = 3;

impl Assumed {
    /// What a record gives for calls, at the place of a host. Most records give nothing so,
    /// and this is then empty.
    ///
    /// # Errors
    ///
    /// What is wrong, in a sentence: a call of something that the place does not have, or
    /// with an argument that it does not take; two calls of one name that could be the same
    /// one; and a name that the record gives a value twice.
    pub fn read(given: &Record, host: &Host) -> Result<Self, String> {
        let mut assumed = Self::default();
        let is_plain = |name: &Text| !name.as_str().contains(['.', '(', ' ']);
        if given.iter().all(|(name, _)| is_plain(name)) {
            return Ok(assumed);
        }
        for (said, gives) in given.iter() {
            let fails = is_failing(said.as_str());
            let said = given_name(said.as_str());
            let is_call = said.ends_with(')');
            if !fails {
                if is_call {
                    assumed.add(said, Ok(gives.clone()), host)?;
                }
                continue;
            }
            let failure = failure_of(gives).map_err(|why| format!("`{said}`: {why}"))?;
            if is_call {
                assumed.add(said, Err(failure), host)?;
            } else if host.has(said) {
                assumed.failures.push((said.into(), Err(failure)));
            } else {
                let place = host.place().name();
                return Err(format!(
                    "`{said}` cannot fail: the place `{place}` has no action and no fact of that name"
                ));
            }
        }
        given_once(given, host)?;
        for of in &assumed.names {
            of.hold_apart()?;
        }
        Ok(assumed)
    }

    fn add(&mut self, said: &str, gives: Fallible<Value>, host: &Host) -> Result<(), String> {
        let (name, arguments) = call_of(said)?;
        let place = host.place().name();
        let fact = match host.fact(&name) {
            Mounted::Here(fact) => Some((true, None, fact.params.as_ref())),
            _ => None,
        };
        let action = match host.action(&name) {
            Mounted::Here(action) => Some((false, action.main.as_deref(), Some(&action.params))),
            _ => None,
        };
        // A name may be that of both. The call is then one of the fact where it fits that.
        let mut wrong = None;
        for (is_fact, main, params) in [fact, action].into_iter().flatten() {
            let args = params.ok_or_else(|| format!("the fact `{name}` takes no arguments"));
            let args = args.and_then(|params| {
                let args = args_of(&name, &arguments, (is_fact, main), params)?;
                Ok((args, params))
            });
            match args {
                Ok((args, params)) => {
                    let one = OfCall {
                        said: said.into(),
                        gives,
                    };
                    return self.of_name(&name, is_fact, params).add(one, args);
                }
                Err(why) => wrong = wrong.or(Some(why)),
            }
        }
        Err(wrong.unwrap_or_else(|| {
            format!("`{said}`: the place `{place}` has no action and no fact of that name")
        }))
    }

    fn of_name(&mut self, name: &str, is_fact: bool, params: &Schema) -> &mut OfName {
        let found = (self.names.iter()).position(|of| *of.name == *name && of.is_fact == is_fact);
        let at = found.unwrap_or_else(|| {
            let all = params.properties.iter();
            self.names.push(OfName {
                name: name.into(),
                is_fact,
                params: all
                    .map(|(name, schema)| (Text::from(&**name), left_out(schema)))
                    .collect(),
                calls: Vec::new(),
                forms: Vec::new(),
            });
            self.names.len() - 1
        });
        &mut self.names[at]
    }

    fn named(&self, name: &str, is_fact: bool) -> Option<&OfName> {
        (self.names.iter()).find(|of| *of.name == *name && of.is_fact == is_fact)
    }

    /// What is given for a use of a fact with these arguments, in the order of its
    /// parameters: a value, or the failure that it has. One that the use left out is `none`, or is
    /// missing at the end. A value for every use of the fact is not among it: that stands in the
    /// record under the name of the fact.
    #[must_use]
    pub fn of_fact(&self, name: &str, args: &[Value]) -> Option<&Fallible<Value>> {
        let given = |at: usize| args.get(at).filter(|arg| !matches!(arg, Value::None));
        let of_call = (self.named(name, true))
            .and_then(|of| of.find(|at| given(at).unwrap_or(&of.params[at].1)));
        of_call.or_else(|| self.failure(name))
    }

    /// What is given for a use of an action with these arguments, by their names.
    #[must_use]
    pub fn of_action(&self, name: &str, args: &Record) -> Option<&Fallible<Value>> {
        let of_call = self.named(name, false).and_then(|of| {
            of.find(|at| {
                let (param, left_out) = &of.params[at];
                args.get_str(param.as_str()).unwrap_or(left_out)
            })
        });
        of_call.or_else(|| self.failure(name))
    }

    /// The failure that is given for every use of a fact or an action.
    fn failure(&self, name: &str) -> Option<&Fallible<Value>> {
        let found = self.failures.iter().find(|(of, _)| **of == *name);
        found.map(|(_, failure)| failure)
    }

    /// Of a fact for which something is given for calls with certain arguments: that the
    /// use, as a file writes it, is none of them. `None` for any other fact.
    #[must_use]
    pub fn missed_fact(&self, name: &str, args: &[Value]) -> Option<String> {
        let of = self.named(name, true)?;
        // What a call leaves out is `none` behind what it gives.
        let given = args.iter().rposition(|arg| !matches!(arg, Value::None));
        let args = &args[..given.map_or(0, |last| last + 1)];
        Some(of.missed(&crate::examples::use_of(name, args)))
    }

    /// The same of an action.
    #[must_use]
    pub fn missed_action(&self, name: &str, args: &Record, host: &Host) -> Option<String> {
        let of = self.named(name, false)?;
        let said = host.written_most(name, args, SAID);
        Some(of.missed(said.as_deref().unwrap_or(name)))
    }
}

/// The most bytes that a sentence writes of a use.
const SAID: usize = 1_000;

impl OfName {
    fn find<'v>(&self, given: impl Fn(usize) -> &'v Value) -> Option<&Fallible<Value>> {
        self.forms.iter().find_map(|form| {
            let args = form.writes.iter().map(|at| given(*at).clone());
            let at = form.seen.find(&Value::list(args.collect()), &form.args)?;
            Some(&self.calls[form.calls[at]].gives)
        })
    }

    /// One more call, with the place of its parameter for each argument that it writes.
    fn add(&mut self, one: OfCall, mut args: Vec<(usize, Value)>) -> Result<(), String> {
        args.sort_unstable_by_key(|(at, _)| *at);
        let (writes, args): (Vec<usize>, Vec<Value>) = args.into_iter().unzip();
        let found = self.forms.iter().position(|form| form.writes == writes);
        let found = found.unwrap_or_else(|| {
            self.forms.push(Form {
                writes,
                ..Form::default()
            });
            self.forms.len() - 1
        });
        let form = &mut self.forms[found];
        if let Some(at) = form.seen.add(Value::list(args), &mut form.args) {
            return Err(may_be_one(&self.calls[form.calls[at]], &one));
        }
        form.calls.push(self.calls.len());
        self.calls.push(one);
        Ok(())
    }

    /// That no two of the calls may be one: of two that do not write the same parameters,
    /// that they differ in one that both write.
    fn hold_apart(&self) -> Result<(), String> {
        for (at, form) in self.forms.iter().enumerate() {
            for other in &self.forms[at + 1..] {
                let of_both = |writes: usize| other.writes.contains(&writes);
                let shared: Vec<usize> = (form.writes.iter().copied())
                    .filter(|at| of_both(*at))
                    .collect();
                let (mut seen, mut all) = (Seen::default(), Vec::new());
                let mut first = Vec::new();
                for (args, call) in form.args.iter().zip(&form.calls) {
                    if seen.add(form.part(args, &shared), &mut all).is_none() {
                        first.push(*call);
                    }
                }
                for (args, call) in other.args.iter().zip(&other.calls) {
                    if let Some(met) = seen.find(&other.part(args, &shared), &all) {
                        let (one, other) = (first[met].min(*call), first[met].max(*call));
                        return Err(may_be_one(&self.calls[one], &self.calls[other]));
                    }
                }
            }
        }
        Ok(())
    }

    fn missed(&self, said: &str) -> String {
        let calls = self.calls.iter().take(LISTED);
        let mut given: Vec<String> = calls.map(|call| format!("`{}`", call.said)).collect();
        if let more @ 1.. = self.calls.len().saturating_sub(LISTED) {
            given.push(format!("{more} more"));
        }
        format!(
            "nothing is given for `{said}`, only for {}: `{}` alone gives a value for every other call",
            listed(&given, "and"),
            self.name
        )
    }
}

impl Form {
    /// Of the arguments of one of its calls those for some of its parameters, as a list.
    fn part(&self, args: &Value, of: &[usize]) -> Value {
        let Value::List(args) = args else {
            return Value::None;
        };
        let all = self.writes.iter().zip(args.iter());
        let part = all.filter(|(at, _)| of.contains(at));
        Value::list(part.map(|(_, arg)| arg.clone()).collect())
    }
}

/// That two calls for which something is given may be one call.
fn may_be_one(one: &OfCall, other: &OfCall) -> String {
    format!(
        "`{}` and `{}` may be one call: two that are given for one name differ in an argument that both write",
        one.said, other.said
    )
}

/// What a call that leaves an argument out has for it: its `default`, or `none`.
fn left_out(schema: &Schema) -> Value {
    let Some(default) = schema.default() else {
        return Value::None;
    };
    let mut free = Work::new(None, Limits::default());
    let read = Value::of_json(default, &mut free).ok();
    (read.and_then(|value| schema.read_wire(value).ok())).unwrap_or(Value::None)
}

/// An argument as it is written: its name, where it has one, and its value.
type Said = (Option<Box<str>>, Value);

/// The name and the arguments of a call that stands as a text, as `file.read("a.txt")`.
fn call_of(said: &str) -> Result<(String, Vec<Said>), String> {
    // An example has the one place where a call may stand so.
    let text = format!("example {{{said}: none}} gives none");
    let parsed = parse::parse(&text, usize::MAX);
    if let Some(found) = parsed
        .findings
        .iter()
        .find(|found| found.level == Level::Error)
    {
        return Err(format!("`{said}`: {}", found.message));
    }
    let field = match parsed.file.items.first().map(|item| &item.kind) {
        Some(ItemKind::Example(example)) => match &example.value.kind {
            ValueKind::Record(fields) => fields.first(),
            _ => None,
        },
        _ => None,
    };
    let call = match field.map(|field| &field.key) {
        Some(Key::Use(call)) => match &call.kind {
            ValueKind::Call { name, arguments } => Some((name.text(), arguments)),
            _ => None,
        },
        _ => None,
    };
    let no_call = || format!("`{said}` is no call, as `file.read(\"a.txt\")` is one");
    let (name, arguments) = call.ok_or_else(no_call)?;
    let arguments = arguments.iter().map(said_of);
    let arguments: Option<Vec<Said>> = arguments.collect();
    Ok((name.into_owned(), arguments.ok_or_else(no_call)?))
}

fn said_of(argument: &Argument) -> Option<Said> {
    let Given::Value(value) = &argument.value else {
        return None;
    };
    let name = argument.name.as_ref().map(|name| name.text.clone());
    Some((name, written(value)?))
}

/// The arguments of a call, each with the place of its parameter. Those of a fact stand in
/// the order of its parameters, and behind them by their names; of an action the first may
/// be its main one without its name. Any of them may be left out.
fn args_of(
    name: &str,
    arguments: &[Said],
    (is_fact, main): (bool, Option<&str>),
    params: &Schema,
) -> Result<Vec<(usize, Value)>, String> {
    let position = |wanted: &str| {
        let mut all = params.properties.iter();
        all.position(|(param, _)| **param == *wanted)
    };
    let mut args: Vec<(usize, Value)> = Vec::with_capacity(arguments.len());
    let mut behind: Option<&str> = None;
    for (number, (named, value)) in arguments.iter().enumerate() {
        let at = match (named.as_deref(), is_fact) {
            (Some(named), _) => {
                let at = position(named);
                let at = at.ok_or_else(|| format!("`{name}` has no parameter `{named}`"))?;
                // As in a use: what a fact works on says so by its place.
                if is_fact && at == 0 && params.required.iter().any(|of| of == named) {
                    return Err(format!(
                        "`{named}` of `{name}` stands first, without its name"
                    ));
                }
                behind = Some(named);
                at
            }
            (None, true) => {
                if let Some(behind) = behind {
                    return Err(format!(
                        "an argument of `{name}` without its name after `{behind}=`: those that are taken in order stand first"
                    ));
                }
                if number >= params.properties.len() {
                    return Err(format!(
                        "`{name}` takes {}, and {} are written",
                        counted(params.properties.len()),
                        arguments.len()
                    ));
                }
                number
            }
            (None, false) => match main.filter(|_| number == 0).and_then(position) {
                Some(at) => at,
                None if main.is_none() => {
                    return Err(format!(
                        "`{name}` is an action that takes no argument without its name"
                    ));
                }
                None => {
                    return Err(format!(
                        "`{name}` is an action: only its first argument may stand without its name"
                    ));
                }
            },
        };
        let (param, schema) = &params.properties[at];
        if args.iter().any(|(of, _)| *of == at) {
            return Err(format!("`{param}` of `{name}` is given twice"));
        }
        let of = Taker::Parameter {
            name: param,
            of: name,
        };
        if let Some(misfit) = schema.refuses(value, of) {
            return Err(misfit.message);
        }
        args.push((at, value.clone()));
    }
    Ok(args)
}

/// A name with a dot may be written as a text, and as a record in a record. It has one value
/// all the same.
fn given_once(given: &Record, host: &Host) -> Result<(), String> {
    let mut met: Vec<String> = Vec::new();
    for (name, value) in given.iter() {
        match name.as_str().strip_prefix(FAILS) {
            // What stands behind it is a failure, and holds no name.
            Some(name) => name_met(name.to_owned(), &Value::None, host, &mut met)?,
            None => name_met(name.as_str().to_owned(), value, host, &mut met)?,
        }
    }
    Ok(())
}

fn name_met(name: String, value: &Value, host: &Host, met: &mut Vec<String>) -> Result<(), String> {
    let first = name.split('.').next().unwrap_or_default();
    if !host.begins_a_name(first) {
        return Ok(());
    }
    // What lies in the value of a fact is no name, and a name may begin another.
    if let Value::Record(inside) = value
        && name.matches('.').count() < DOTS
    {
        for (word, value) in inside.iter() {
            name_met(format!("{name}.{word}"), value, host, met)?;
        }
    }
    if host.has(&name) {
        if met.contains(&name) {
            return Err(format!("`{name}` is given twice"));
        }
        met.push(name);
    }
    Ok(())
}

/// More dots than any name of a pack has.
const DOTS: usize = 8;

/// `NAME=VALUE` of a command in its two parts. The `NAME` may be a call, `NAME(ARGUMENTS)`,
/// with a `=` of its own. No name has a space, so a word that has one before its `=` is no such
/// thing: `fails NAME` is how the record of what is given has a failure.
#[must_use]
pub fn name_and_value(word: &str) -> Option<(&str, &str)> {
    let name = word.split(['=', '(']).next()?;
    if name.is_empty() || name.trim().contains(char::is_whitespace) {
        return None;
    }
    let rest = &word[name.len()..];
    let end = if rest.starts_with('(') {
        name.len() + closes(rest)?
    } else {
        name.len()
    };
    let value = word[end..].trim_start().strip_prefix('=')?;
    Some((&word[..end], value))
}

/// Where the brackets end with which a text begins.
fn closes(text: &str) -> Option<usize> {
    let mut depth = 0u32;
    for token in &token::lex(text).tokens {
        match token.opens() {
            Some(true) => depth += 1,
            Some(false) if depth <= 1 => return Some(token.span.end as usize),
            Some(false) => depth -= 1,
            None => {}
        }
    }
    None
}
