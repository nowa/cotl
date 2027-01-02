//! The reference: a second way of running the form that is run, which walks its nodes.
//!
//! It is written to be read beside the specification, and not for speed: one arm for
//! each kind of node, which calls itself for the parts of a value. It counts a unit at
//! each operation, as RFC 0017 says. The tests and the fuzzer use it, to hold the
//! engine to what the text says.
//!
//! The steps of a run are here too, and those are what every run goes through: where it
//! is done with the rows of the engine, they hand each value to its row, and no node is
//! walked. So a module for the web, which holds nothing against anything, is built
//! without the walk ([`WALKS`]).

pub(crate) mod steps;

use std::cell::Cell;
use std::fmt;
use std::rc::Rc;

use crate::CHECKS;
use crate::about::Spot;
use crate::engine::{Ask, Engine, Files, Flow, Gave, Program, RowAt};
use crate::failure::{Failure, FailureCode, Fallible, Work, in_short};
use crate::fits;
use crate::form::{
    At, BlockAt, Body, Call, Callee, FieldKey, Fits, Form, Node, Order, PackAction, Param, Part,
    PatternUse, Row, Step,
};
use crate::functions::{FUNCTIONS, patterns};
use crate::kinds;
use crate::ops::{self, Stars};
use crate::run::{Counts, Reply};
use crate::span::Origin;
use crate::time::Zone;
use crate::tree::{Operator, Quantity};
use crate::value::{self, List, Names, Record, Text, Value};

/// What a host gives to a value that is computed: the facts of its place.
///
/// A host may hold what it gives and what it is asked with for as long as it likes, or let
/// go of it at once: a run counts the same units either way (RFC 0017, "The language:
/// limits").
pub trait Facts {
    /// The value of a fact, by its name, with its arguments in the order of its
    /// parameters, where it has some.
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value>;

    /// The value of a fact that its pack gives with `of_file`, for a use that is written in
    /// `file`: the name under which that file was loaded, or under which the host handed it
    /// over as a used file. Such a fact has no arguments.
    ///
    /// A host that does not give this method is asked by [`Facts::fact`], and gives each file
    /// the same value.
    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        let _ = file;
        self.fact(name, &[])
    }

    /// The kept value of a file under a name, where one was set: what the last
    /// [`Facts::keep`] of that name kept. `file` is the name under which the file
    /// was loaded, or under which the host handed it over as a used file. Where
    /// nothing was set, the value is what the `keep` of the text says, which is
    /// computed without the host.
    ///
    /// A host at a place that does not keep is never asked: no file has a `keep`
    /// there.
    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        let _ = (file, name);
        None
    }

    /// What the value that the host keeps under the name counts as, where that is
    /// more than its place keeps for a file. A host holds such a value only where a
    /// file of state was written at a place that keeps more. A `set` that makes what
    /// is kept smaller is never refused (RFC 0017, "The language: limits"), so a
    /// value that is set over such a one is counted up to this, and not only up to
    /// what the place keeps: the count of a value ends at a number in any case, since
    /// a value may hold one thing many times over. `None` where nothing so large is
    /// kept under the name, which is so for a host that wrote all it keeps itself.
    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        let _ = (file, name);
        None
    }

    /// A `set` of a kept value: the host keeps `value` under the name, for this
    /// run and for those after it. `size` is what the value counts as,
    /// `cotl_core::tools::kept_size`. A host refuses with `limit` what would pass what its
    /// place keeps for one file, and what it kept before then stays; a value that
    /// counts as no more than the one it kept is never refused.
    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let _ = (file, value, size);
        Err(Failure::by_language(
            FailureCode::Refused,
            format!("this host keeps nothing, and `{name}` is a kept value"),
        ))
    }

    /// The next element of a stream that the run goes through, where the host has it at
    /// hand: what it would answer to [`Needs::Next`](crate::Needs::Next) at once. With
    /// `None` the run asks by that need, as it does for the first element of each stream.
    ///
    /// It saves the way to the host and back for each element, and changes nothing else: the
    /// element is counted and checked as one that the host gives to [`Run::go`](crate::Run::go).
    /// The stream is one of this run, with the number that the need had. A host that wants to
    /// see each need, as one that writes them down, gives `None`. So does one that waits for
    /// something else as well, after some elements: a stream may have always one more.
    fn next_element(&mut self, stream: u32) -> Option<Reply> {
        let _ = stream;
        None
    }

    /// A use of an action of a pack, which the host may do at once: `Some` with what the
    /// action gave, or with its failure, and the run goes on with that. With `None` the run
    /// stops, and asks by [`Needs::Call`](crate::Needs::Call).
    ///
    /// Each use is asked for, and what a file means does not depend on the answer: the
    /// arguments were held to the pack, the use has counted toward the calls of the run, and
    /// what the host gives counts as what it answers to [`Run::go`](crate::Run::go) does. A
    /// host that wants to see each need, as one that writes them down or has a person allow
    /// them, gives `None`.
    ///
    /// A run may use many actions so before it gives anything back. A host that has other
    /// work gives `None` once in so many uses, or sets a limit of units. One that ends its
    /// runs by [`Run::stop_at`](crate::Run::stop_at) looks at its word here as well: the run
    /// looks at it once in so many units, and does not know how long an action takes. With
    /// the word set it gives a failure with the code `limit`.
    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        let _ = act;
        None
    }
}

/// A use of an action of a pack, where the host is asked whether it does the action at once:
/// [`Facts::act`].
pub struct Act<'a> {
    pub(crate) values: &'a [Value],
    pub(crate) by: UsedBy<'a>,
    pub(crate) deferred: bool,
}

/// The step that uses an action. What the action and its arguments are called is looked for
/// once a host asks: a host that does no action at once never does.
#[derive(Clone, Copy)]
pub(crate) enum UsedBy<'a> {
    Step {
        form: &'a Form,
        call: &'a Call,
        at: (BlockAt, u32),
    },
    /// The same step, where a row does it.
    Row { forms: &'a [Form], ask: &'a Ask },
    /// The run has stopped at it, and said the use.
    Told {
        action: &'a str,
        names: &'a Rc<Names>,
        at: &'a Origin,
    },
}

/// The step of a use in a row, with the file it stands in.
fn step_in_row<'a>(forms: &'a [Form], ask: &Ask) -> Option<(&'a Form, &'a Call)> {
    let form = &forms[ask.form as usize];
    match &form.blocks[ask.block as usize].steps[ask.step as usize] {
        Step::Call(call) => Some((form, call)),
        _ => None,
    }
}

/// Holds the arguments of a use in a row to what its action takes, until they are known to
/// fit it whatever they are.
#[cold]
#[inline(never)]
pub(crate) fn looks_at(forms: &[Form], ask: &Ask, values: &[Value]) -> Fallible<()> {
    let of = step_in_row(forms, ask).map(|(form, call)| (form, &call.action));
    let Some((
        form,
        Callee::OfPack {
            action,
            args,
            names,
            fits,
        },
    )) = of
    else {
        return Err(not_built(0));
    };
    let action = &form.pack_actions[*action as usize];
    looked_at(form, action, (args, fits), (names, values))?;
    ask.fits.set(matches!(fits.get(), Fits::Always));
    Ok(())
}

impl fmt::Debug for Act<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (action, at) = (self.action(), self.at());
        let mut told = f.debug_struct("Act");
        told.field("action", &action).field("args", &self.args());
        told.field("at", &at).field("deferred", &self.deferred);
        told.finish()
    }
}

impl<'a> Act<'a> {
    /// The name of the action, and those of what the use gives.
    fn named(&self) -> (&'a str, &'a Rc<Names>) {
        match self.by {
            UsedBy::Step { form, call, .. } => match &call.action {
                Callee::OfPack { action, names, .. } => {
                    (&form.pack_actions[*action as usize].name, names)
                }
                _ => unreachable!("a host is asked for the actions of packs alone"),
            },
            UsedBy::Row { ask, .. } => (&ask.action, &ask.names),
            UsedBy::Told { action, names, .. } => (action, names),
        }
    }

    /// The name of the action.
    #[must_use]
    pub fn action(&self) -> &str {
        self.named().0
    }

    /// What the use gives for a parameter. `None` where it gives nothing: what the pack
    /// says as the `default` of the parameter is for a person, and is not put in.
    #[must_use]
    pub fn get(&self, param: &str) -> Option<&Value> {
        self.values.get(self.named().1.place_of(param)?)
    }

    /// The names of what the use gives, each with its value.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        let names = self.named().1.iter().map(Text::as_str);
        names.zip(self.values)
    }

    /// The arguments as [`Needs::Call`](crate::Needs::Call) has them.
    #[must_use]
    pub fn args(&self) -> Record {
        Record::of_names(self.named().1.clone(), self.values.to_vec())
    }

    /// The step that uses the action.
    #[must_use]
    pub fn at(&self) -> Origin {
        match self.by {
            UsedBy::Step { form, call, at } => form.origin_of(call, at),
            UsedBy::Row { forms, ask } => {
                let (form, call) = step_in_row(forms, ask).expect("a row asks by a use");
                form.origin_of(call, (ask.block, ask.step))
            }
            UsedBy::Told { at, .. } => at.clone(),
        }
    }

    /// Whether a step that was put off makes the use, as `deferred` of
    /// [`Needs::Call`](crate::Needs::Call) says.
    #[must_use]
    pub fn is_deferred(&self) -> bool {
        self.deferred
    }
}

/// The rows of the engine, for a run that is done with them: the steps of the run
/// are gone through here, and what a step computes, or a step that does not wait, is
/// done by its row.
pub(crate) struct Rows<'a> {
    pub(crate) program: &'a Program,
    /// The places of the row that is done. They are those of no use of an action: the
    /// names of a use lie with the steps, and are in the places for one row at a time. Only
    /// a row that has stopped for the host has them there while the run waits.
    pub(crate) files: &'a mut Files,
}

pub(crate) struct Reference<'a> {
    /// The files that were loaded together: a file, and those that it uses.
    pub(crate) forms: &'a [Form],
    /// The file whose nodes are computed, and its number among those files.
    pub(crate) form: &'a Form,
    pub(crate) form_at: u32,
    /// The rows of the engine, where a run is done with them.
    pub(crate) rows: Option<Rows<'a>>,
    pub(crate) facts: &'a mut dyn Facts,
    pub(crate) zone: &'a dyn Zone,
    pub(crate) work: &'a mut Work,
    /// How deep the functions and the `let`s of the file stand inside one another.
    pub(crate) depth: u32,
}

fn wrong_kind(given: &[&Value], message: String) -> Box<Failure> {
    crate::failure::wrong_kind(given, message)
}

/// Whether this build can walk the nodes of a value. A module for the web cannot,
/// unless it checks itself: each kilobyte of it is fetched before a page can use it.
pub(crate) const WALKS: bool = CHECKS || cfg!(not(target_arch = "wasm32"));

/// A value that can be computed in neither way: it has no row in a run that is done with
/// rows, or this build does not walk its nodes. No text comes here, and a build that
/// checks itself ends where one does.
#[cold]
fn not_built(at: At) -> Box<Failure> {
    debug_assert!(false, "the value of the node {at} has no row");
    Failure::by_language(
        FailureCode::Other("not_built".into()),
        "a value of this run cannot be computed by this build",
    )
}

/// Holds the arguments of a use to what its action takes, where the engine does the use and
/// they have to be looked at, or may have to.
#[inline(never)]
fn looked_at(
    form: &Form,
    action: &PackAction,
    (args, fits): (&[(Text, At)], &Cell<Fits>),
    (names, values): (&Rc<Names>, &[Value]),
) -> Fallible<()> {
    match fits.get() {
        Fits::Always => return Ok(()),
        Fits::Looked => {}
        Fits::Unused => fits.set(Fits::Used),
        Fits::Used => {
            let always = kinds::are_fit(&action.params, (args, names), &form.nodes, &form.kinds);
            fits.set(if always { Fits::Always } else { Fits::Looked });
        }
    }
    refuses_given(action, names, values)
}

fn refuses_given(action: &PackAction, names: &Names, values: &[Value]) -> Fallible<()> {
    match fits::refuses_named(&action.params, (names, values), &Spot::Named(&action.name)) {
        Some(misfit) => Err(misfit.failure()),
        None => Ok(()),
    }
}

/// The name of a field, where a key in round brackets gives one: a text.
fn key_of(key: Value) -> Fallible<Text> {
    match key {
        Value::Text(key) => Ok(key),
        other => Err(wrong_kind(
            &[&other],
            format!(
                "a key in round brackets is a text, and this is {}",
                other.kind().with_article()
            ),
        )),
    }
}

impl Reference<'_> {
    /// The engine and its places, where a run is done with its rows.
    fn engine(&mut self) -> Option<(Engine<'_>, &mut Files)> {
        let rows = self.rows.as_mut()?;
        let engine = Engine {
            program: rows.program,
            forms: self.forms,
            facts: &mut *self.facts,
            zone: self.zone,
            work: &mut *self.work,
            counts: None,
        };
        Some((engine, &mut *rows.files))
    }

    /// Computes a value in slots of its own. One that a run needs is a unit of the
    /// engine: the value after `=` of a parameter of an action.
    pub(crate) fn row(&mut self, row: &Row) -> Fallible<Value> {
        let (form, depth) = (self.form_at, self.depth);
        if let Some((mut engine, files)) = self.engine() {
            let Some(of) = engine.program.value_row(form, row.value) else {
                return Err(not_built(row.value));
            };
            return engine.unit(files, of.unit, depth);
        }
        let mut slots = value::places(row.slots as usize);
        self.inside(|reference| reference.value(row.value, &mut slots))
    }

    /// Does something one level further inside the functions and the `let`s of the
    /// file, where the place lets them stand so deep.
    fn inside<T>(&mut self, run: impl FnOnce(&mut Self) -> Fallible<T>) -> Fallible<T> {
        let deepest = self.work.limits().depth;
        if self.depth >= deepest {
            let message =
                format!("functions of the file stand more than {deepest} deep inside one another");
            return Err(Failure::of_limit("depth", u64::from(deepest), message));
        }
        self.depth += 1;
        let given = run(self);
        self.depth -= 1;
        given
    }

    /// Does something in another of the files that were loaded together: what a file
    /// gives is computed among its own names.
    pub(crate) fn in_form<T>(&mut self, form: u32, run: impl FnOnce(&mut Self) -> T) -> T {
        let forms = self.forms;
        let outside = std::mem::replace(&mut self.form, &forms[form as usize]);
        let outside_at = std::mem::replace(&mut self.form_at, form);
        let given = run(self);
        (self.form, self.form_at) = (outside, outside_at);
        given
    }

    /// An argument that may be left out, which is `none` then.
    fn given_or_none(&mut self, at: Option<At>, slots: &mut [Value]) -> Fallible<Value> {
        at.map_or(Ok(Value::None), |at| self.value(at, slots))
    }

    /// The value of a node among the names of what is under way. Where a run is done
    /// with the rows of the engine, the row of the value computes it.
    fn value(&mut self, at: At, slots: &mut [Value]) -> Fallible<Value> {
        let (form, form_at, depth) = (self.form, self.form_at, self.depth);
        let Some((mut engine, files)) = self.engine() else {
            return self.compute(at, slots);
        };
        match &form.nodes[at as usize] {
            // A value that is written and a name that is read are read here: a row for
            // them would do nothing but hand the names over and back.
            Node::Constant(value) => return Ok(value.clone()),
            Node::Slot(slot) => return Ok(slots[*slot as usize].clone()),
            // A `let` of a file is a unit, and so is the value of a `keep`, which every
            // action of the file shares: a row is among the names of one of them.
            Node::FileLet { form, number } => {
                let unit = engine.program.of[*form as usize].lets[*number as usize];
                return engine.unit(files, unit, depth);
            }
            _ => {}
        }
        let Some(row) = engine.program.value_row(form_at, at) else {
            return Err(not_built(at));
        };
        match engine.row(files, row, slots, depth)? {
            Gave::Val(value) | Gave::Step(_, value) => Ok(value),
            Gave::Plain(plain) => Ok(Value::Int(plain)),
            // The row of a value stops for nothing.
            Gave::Asks(_) => Err(not_built(at)),
        }
    }

    /// A step of an action that is done as a whole, among the names of the use that
    /// goes on: how the steps go on after it, with the value of a `return`. `None`
    /// where the run is done without rows, or the step is none that has one.
    pub(crate) fn whole_step(
        &mut self,
        block: BlockAt,
        step: u32,
        slots: &mut [Value],
    ) -> Option<Fallible<(Flow, Value)>> {
        let (form, depth) = (self.form_at, self.depth);
        let (mut engine, files) = self.engine()?;
        let row = engine.program.step_row(form, block, step)?;
        Some(match engine.row(files, row, slots, depth) {
            Ok(Gave::Step(flow, value)) => Ok((flow, value)),
            Ok(Gave::Val(value)) => Ok((Flow::Next, value)),
            // A step that is done as a whole stops for nothing.
            Ok(Gave::Plain(_) | Gave::Asks(_)) => Ok((Flow::Next, Value::None)),
            Err(failure) => Err(failure),
        })
    }

    /// The row of a loop that stops for its host, which has not begun.
    pub(crate) fn row_that_stops(&self, (block, step): (BlockAt, u32)) -> Option<RowAt> {
        let rows = self.rows.as_ref()?;
        rows.program.row_that_stops(self.form_at, block, step)
    }

    /// Goes on with a row that stops for its host, from one of its instructions.
    pub(crate) fn goes_on(
        &mut self,
        (entry, unit): (u32, u32),
        counts: &mut Counts,
    ) -> Fallible<Gave> {
        let depth = self.depth;
        match self.engine() {
            Some((mut engine, files)) => {
                engine.counts = Some(counts);
                engine.run(files, entry, unit, depth, true)
            }
            None => Err(not_built(entry)),
        }
    }

    /// The values of some nodes, in their order.
    fn values(&mut self, nodes: &[At], slots: &mut [Value]) -> Fallible<Vec<Value>> {
        nodes.iter().map(|at| self.value(*at, slots)).collect()
    }

    /// What a function or an action of the file is given, in the order of its
    /// parameters: its arguments, and for one that is left out the value after `=` of
    /// its parameter, which is computed in the file `of` that has the head. An
    /// argument that the head does not take is `bad_arguments`, and so is a value
    /// after `=` that its own parameter does not take: what is written is told when
    /// the file is read, and what is computed here.
    pub(crate) fn given(
        &mut self,
        name: &str,
        params: &[Param],
        args: &[Option<At>],
        slots: &mut [Value],
        of: u32,
    ) -> Fallible<Vec<Value>> {
        let mut given = Vec::with_capacity(params.len());
        for (at, param) in params.iter().enumerate() {
            let value = match (args.get(at).copied().flatten(), &param.default) {
                (Some(arg), _) => {
                    let value = self.value(arg, slots)?;
                    self.fits(name, param, value)?
                }
                (None, Some(default)) => {
                    let value = self.in_form(of, |reference| reference.row(default))?;
                    self.fits(name, param, value)?
                }
                // The reader lets no use of the file leave out what is needed.
                (None, None) => {
                    return Err(fits::needs(name, param.name.as_str()));
                }
            };
            given.push(value);
        }
        Ok(given)
    }

    /// What an action of the file is given where a host begins it, with its arguments
    /// by their names. One that its head does not have, one that its parameter does not
    /// take, and one that is needed and not there are `bad_arguments`.
    pub(crate) fn given_by_host(
        &mut self,
        name: &str,
        params: &[Param],
        args: &Record,
    ) -> Fallible<Vec<Value>> {
        let unknown = args.iter().find(|(arg, _)| {
            params
                .iter()
                .all(|param| param.name.as_str() != arg.as_str())
        });
        if let Some((arg, _)) = unknown {
            let why = format!("`{name}` has no parameter `{}`", in_short(arg.as_str()));
            let about = Spot::Named(name).lacks_what_is_given();
            return Err(fits::bad_arguments(why).about(about));
        }
        // A parameter holds its value to the end of the use, so what a run counts would
        // be the same without this as long as no `set` may change a parameter.
        args.hand_over();
        // What a host hands over is held to the sizes of values, and counts as what
        // made it.
        for (_, value) in args.iter() {
            value.count_made(self.work)?;
        }
        let mut given = Vec::with_capacity(params.len());
        for param in params {
            let value = match (args.get(&param.name), &param.default) {
                (Some(value), _) => {
                    let value = fits::from_host(param, value);
                    self.fits(name, param, value)?
                }
                (None, Some(default)) => {
                    let value = self.row(default)?;
                    self.fits(name, param, value)?
                }
                (None, None) => {
                    return Err(fits::needs(name, param.name.as_str()));
                }
            };
            given.push(value);
        }
        Ok(given)
    }

    /// What a parameter of a head is, where it takes the value that it is given.
    pub(crate) fn fits(&mut self, name: &str, param: &Param, value: Value) -> Fallible<Value> {
        let read = fits::taken_by(param, name, &value, self.work)?;
        Ok(read.unwrap_or(value))
    }

    /// What an action of a pack is given: its arguments by their names. Arguments that
    /// its schema does not take are `bad_arguments`. Those that fit whatever the data is are
    /// held to it by the reference alone, which so holds what is known of them to what they are.
    pub(crate) fn given_to_pack(
        &mut self,
        action: &PackAction,
        names: &Rc<Names>,
        (args, fits): (&[(Text, At)], &Cell<Fits>),
        slots: &mut [Value],
    ) -> Fallible<Record> {
        let mut values = Vec::with_capacity(args.len());
        for (_, value) in args {
            values.push(self.value(*value, slots)?);
        }
        self.held_to_pack(action, names, (args, fits), values)
    }

    /// The same of arguments that were computed.
    #[inline(always)]
    pub(crate) fn held_to_pack(
        &self,
        action: &PackAction,
        names: &Rc<Names>,
        (args, fits): (&[(Text, At)], &Cell<Fits>),
        values: Vec<Value>,
    ) -> Fallible<Record> {
        if self.rows.is_none() {
            refuses_given(action, names, &values)?;
        } else if !matches!(fits.get(), Fits::Always) {
            looked_at(self.form, action, (args, fits), (names, &values))?;
        }
        Ok(Record::of_names(names.clone(), values))
    }

    /// Computes a value.
    ///
    /// A value that stands in brackets inside another is a call of this inside a call,
    /// and the reader lets brackets stand 64 deep. A chain is another matter: `a.b.c`,
    /// `a + b + c`, `a ?? b ?? c`, the `else if`s of a value and the `let`s at its head
    /// go on for as long as a file is. So a chain is gone along, and not into: the
    /// nodes whose left part is still to come are written down, the innermost part is
    /// computed, and each of them then takes what its left part gave. What stands after
    /// an `else`, after a `let`, and on the right of `and`, `or` and `??` is the next
    /// turn of the loop. The units, and the order in which the parts are computed, are
    /// those of the calls inside one another that this stands for.
    fn compute(&mut self, at: At, slots: &mut [Value]) -> Fallible<Value> {
        if !WALKS {
            return Err(not_built(at));
        }
        let form = self.form;
        // The nodes whose left part is being computed, the outermost first.
        let mut open: Vec<At> = Vec::new();
        let mut at = at;
        loop {
            // Down to the part that is computed first.
            let mut found = loop {
                let node = &form.nodes[at as usize];
                // A value that is written and a name that is read are no operation.
                let counted = match node {
                    Node::Constant(_)
                    | Node::Slot(_)
                    | Node::Let { .. }
                    | Node::FileLet { .. }
                    | Node::Kept { .. } => Ok(()),
                    _ => self.work.count(1),
                };
                if let Err(failure) = counted {
                    break Err(failure);
                }
                match node {
                    Node::Index { base: left, .. }
                    | Node::Arithmetic { left, .. }
                    | Node::Default { first: left, .. }
                    | Node::And { first: left, .. }
                    | Node::Or { first: left, .. } => {
                        open.push(at);
                        at = *left;
                    }
                    Node::Let { slot, value, then } => match self.value(*value, slots) {
                        Ok(value) => {
                            slots[*slot as usize] = value;
                            at = *then;
                        }
                        Err(failure) => break Err(failure),
                    },
                    Node::If {
                        test,
                        then,
                        otherwise,
                    } => match self.value(*test, slots) {
                        Ok(test) => at = if test.holds() { *then } else { *otherwise },
                        Err(failure) => break Err(failure),
                    },
                    _ => {
                        let found = self.plain(at, slots);
                        self.holds_kind(at, &found);
                        break found;
                    }
                }
            };
            // Back out: each node that is open takes what its left part gave, or the
            // value goes on with its right part.
            at = loop {
                let Some(outer) = open.pop() else {
                    return found;
                };
                match &form.nodes[outer as usize] {
                    Node::Index { key, .. } => {
                        if let Ok(base) = &found {
                            found = match self.value(*key, slots) {
                                Ok(name) => {
                                    let written =
                                        matches!(self.form.nodes[*key as usize], Node::Constant(_));
                                    ops::index(base, &name, self.zone, self.work).map_err(
                                        |failure| {
                                            ops::part_not_there(failure, base, &name, written)
                                        },
                                    )
                                }
                                Err(failure) => Err(failure),
                            };
                        }
                    }
                    Node::Arithmetic {
                        operator, right, ..
                    } => {
                        if let Ok(left) = &found {
                            found = match self.value(*right, slots) {
                                Ok(right) => match operator {
                                    Operator::Add => ops::add(left, &right, self.work),
                                    Operator::Subtract => ops::subtract(left, &right),
                                    Operator::Multiply => ops::multiply(left, &right),
                                    Operator::Divide => ops::divide(left, &right),
                                    Operator::Remainder => ops::remainder(left, &right),
                                },
                                Err(failure) => Err(failure),
                            };
                            self.holds_kind(outer, &found);
                        }
                    }
                    Node::Default { second, all, .. } => match &found {
                        Ok(Value::None) => break *second,
                        Ok(_) => {}
                        // No `??` takes a limit.
                        Err(failure) if failure.code == FailureCode::Limit => {}
                        // A `??` takes what the data has not got. Any other failure is
                        // the value's, and goes on to what stands around the `??`.
                        Err(failure) if *all || failure.code.is_absence() => break *second,
                        Err(_) => {}
                    },
                    Node::And { second, .. } if found.as_ref().is_ok_and(Value::holds) => {
                        break *second;
                    }
                    Node::Or { second, .. } if found.as_ref().is_ok_and(|first| !first.holds()) => {
                        break *second;
                    }
                    _ => {}
                }
            };
        }
    }

    /// Where a build checks itself, a value that a node gave is of the kind that was
    /// worked out for that node before anything ran.
    #[inline]
    fn holds_kind(&self, at: At, found: &Fallible<Value>) {
        if CHECKS && let (Ok(value), Some(known)) = (found, self.form.kinds.get(at as usize)) {
            assert!(
                known.admits(value),
                "the node {at} was worked out as {known:?}, and gave {value:?}"
            );
            let ahead = self.form.ahead[at as usize];
            assert!(
                ahead.has(value.kind()),
                "the node {at} was said to give {ahead:?}, and gave {value:?}"
            );
        }
    }

    /// Computes a value that is no chain: its node is counted already.
    fn plain(&mut self, at: At, slots: &mut [Value]) -> Fallible<Value> {
        let form = self.form;
        match &form.nodes[at as usize] {
            // A chain is gone along where a value is computed.
            Node::Index { .. }
            | Node::Arithmetic { .. }
            | Node::Default { .. }
            | Node::And { .. }
            | Node::Or { .. }
            | Node::Let { .. }
            | Node::If { .. } => self.value(at, slots),
            Node::Constant(value) => Ok(value.clone()),
            Node::Slot(slot) => Ok(slots[*slot as usize].clone()),
            Node::FileLet { form: of, number } => {
                let forms = self.forms;
                let row = &forms[*of as usize].lets[*number as usize].1;
                self.in_form(*of, |reference| reference.row(row))
            }
            Node::Kept { keep, begins } => {
                // What the host keeps under the name, or the value of its `keep`.
                let name = &form.keeps[*keep as usize].name;
                match self.facts.kept(&form.name, name) {
                    Some(kept) => {
                        kept.hand_over();
                        Ok(kept)
                    }
                    None => self.value(*begins, slots),
                }
            }
            Node::Fact {
                fact,
                of_file,
                args,
            } => {
                let args = self.values(args, slots)?;
                let name = &form.facts[*fact as usize];
                fits::reach(form.reaching.as_deref(), (*fact, name), &args, self.work)?;
                value::hand_out(args.iter(), self.work)?;
                let given = if *of_file {
                    self.facts.fact_of_file(&form.name, name)?
                } else {
                    self.facts.fact(name, &args)?
                };
                // A fact that is read counts as a function that made what it gives.
                given.hand_over();
                given.count_made(self.work)?;
                Ok(given)
            }
            Node::Not { value, times } => {
                // Each `not` is an operation of its own.
                self.work.count(u64::from(times.saturating_sub(1)))?;
                let holds = self.value(*value, slots)?.holds();
                Ok(Value::bool(holds != (times % 2 == 1)))
            }
            Node::Equal {
                left,
                right,
                negated,
            } => {
                let (left, right) = (self.value(*left, slots)?, self.value(*right, slots)?);
                Ok(Value::bool(
                    ops::equal(&left, &right, self.work)? != *negated,
                ))
            }
            Node::Order { left, right, order } => {
                let (left, right) = (self.value(*left, slots)?, self.value(*right, slots)?);
                let found = ops::order(&left, &right, self.work)?;
                Ok(Value::bool(match order {
                    Order::Less => found.is_lt(),
                    Order::LessEqual => found.is_le(),
                    Order::Greater => found.is_gt(),
                    Order::GreaterEqual => found.is_ge(),
                }))
            }
            Node::In {
                left,
                right,
                negated,
            } => {
                let (left, right) = (self.value(*left, slots)?, self.value(*right, slots)?);
                Ok(Value::bool(
                    ops::within(&left, &right, self.work)? != *negated,
                ))
            }
            Node::Starts {
                left,
                right,
                at_end,
            } => {
                let (left, right) = (self.value(*left, slots)?, self.value(*right, slots)?);
                Ok(Value::bool(ops::starts(&left, &right, *at_end, self.work)?))
            }
            Node::Stars { left, stars } => {
                let left = self.value(*left, slots)?;
                Ok(Value::bool(ops::matches_stars(
                    &left,
                    &form.stars[*stars as usize],
                    self.work,
                )?))
            }
            Node::StarsOf { left, right } => {
                let (left, right) = (self.value(*left, slots)?, self.value(*right, slots)?);
                let Value::Text(stars) = &right else {
                    return Err(wrong_kind(
                        &[&right],
                        format!(
                            "`matches` takes a text with stars or a pattern on its right, and this is {}",
                            right.kind().with_article()
                        ),
                    ));
                };
                self.work.through_text(stars.len())?;
                Ok(Value::bool(ops::matches_stars(
                    &left,
                    &Stars::new(stars.as_str()),
                    self.work,
                )?))
            }
            Node::Matches { left, pattern } => {
                let left = self.value(*left, slots)?;
                Ok(Value::bool(patterns::matches(
                    &left,
                    &form.patterns[*pattern as usize],
                    self.work,
                )?))
            }
            Node::Negative(value) => ops::negative(&self.value(*value, slots)?),
            Node::List(elements) => {
                self.work.make_list(elements.len())?;
                Ok(Value::list(self.values(elements, slots)?))
            }
            Node::Record(fields) => {
                self.work.make_list(fields.len())?;
                let mut record = Record::default();
                for (key, value) in fields {
                    let key = match key {
                        FieldKey::Name(name) => name.clone(),
                        FieldKey::Computed(key) => key_of(self.value(*key, slots)?)?,
                    };
                    record.set(key, self.value(*value, slots)?);
                }
                Ok(Value::Record(record))
            }
            Node::TextWith(parts) => {
                let mut text = String::new();
                for part in parts {
                    match part {
                        Part::Text(written) => text.push_str(written.as_str()),
                        Part::Value(value) => {
                            ops::show(&self.value(*value, slots)?, self.zone, &mut text)?;
                        }
                        Part::Aligned(aligned) => {
                            let ((value, white), begins) = (&**aligned, text.len());
                            ops::show(&self.value(*value, slots)?, self.zone, &mut text)?;
                            ops::align(&mut text, begins, white.as_str(), self.work)?;
                        }
                    }
                    self.work.text_fits(text.len())?;
                }
                self.work.through_text(text.len())?;
                Ok(Value::text(text))
            }
            Node::Search {
                quantity,
                slot,
                list,
                filter,
            } => {
                let list = self.value(*list, slots)?;
                let mut count = 0;
                for element in ops::elements(&list, "a search")? {
                    self.work.count(1)?;
                    slots[*slot as usize] = element.clone();
                    let holds = match filter {
                        Some(filter) => self.value(*filter, slots)?.holds(),
                        None => true,
                    };
                    match quantity {
                        Quantity::Any if holds => return Ok(Value::bool(true)),
                        Quantity::All if !holds => return Ok(Value::bool(false)),
                        Quantity::First if holds => return Ok(element.clone()),
                        _ => count += i64::from(holds),
                    }
                }
                match quantity {
                    Quantity::Any => Ok(Value::bool(false)),
                    Quantity::All => Ok(Value::bool(true)),
                    Quantity::Count => Ok(Value::Int(count)),
                    Quantity::First => Err(Failure::by_language(
                        FailureCode::NotThere,
                        "`first` found no such element in the list",
                    )),
                }
            }
            Node::Build {
                key,
                value,
                slot,
                list,
                filter,
                take,
            } => {
                // The list and the number of `take` are computed once, before any element.
                let list = self.value(*list, slots)?;
                let take = match take {
                    None => None,
                    Some(take) => match self.value(*take, slots)? {
                        Value::Int(take) => Some(take),
                        other => {
                            return Err(wrong_kind(
                                &[&other],
                                format!(
                                    "`take` takes an int, and this is {}",
                                    other.kind().with_article()
                                ),
                            ));
                        }
                    },
                };
                let (mut built, mut record, mut taken) = (Vec::new(), Record::default(), 0);
                let what = match key {
                    Some(_) => "a record that is built",
                    None => "a list that is built",
                };
                for element in ops::elements(&list, what)? {
                    // The elements after the last that is taken are not looked at.
                    if take.is_some_and(|take| taken >= take) {
                        break;
                    }
                    self.work.count(1)?;
                    slots[*slot as usize] = element.clone();
                    let holds = match filter {
                        Some(filter) => self.value(*filter, slots)?.holds(),
                        None => true,
                    };
                    if !holds {
                        continue;
                    }
                    taken += 1;
                    if let Some(key) = key {
                        let key = key_of(self.value(*key, slots)?)?;
                        record.set(key, self.value(*value, slots)?);
                    } else {
                        self.work.list_fits(built.len() + 1)?;
                        built.push(self.value(*value, slots)?);
                    }
                }
                Ok(match key {
                    Some(_) => Value::Record(record),
                    None => Value::list(built),
                })
            }
            Node::Call { function, args, by } => {
                let function = &FUNCTIONS[*function as usize];
                let args = self.values(args, slots)?;
                // A function that was written for `by` gives a key for each element.
                let keys = match (by, args.first()) {
                    (Some(by), Some(Value::List(list))) => {
                        let mut keys = Vec::with_capacity(list.len());
                        for element in list {
                            self.work.count(1)?;
                            slots[by.slot as usize] = element.clone();
                            keys.push(self.value(by.value, slots)?);
                        }
                        Some(List::new(keys))
                    }
                    _ => None,
                };
                function.call(&args, keys.as_ref(), self.zone, self.work)
            }
            Node::CallFile {
                form: of,
                function,
                args,
            } => {
                let forms = self.forms;
                let function = &forms[*of as usize].functions[*function as usize];
                // What the function is given lies in its first names, and nowhere else.
                let mut inside = self.given(&function.name, &function.params, args, slots, *of)?;
                inside.resize(function.slots as usize, Value::None);
                // What the function does is computed in the file that has it.
                self.in_form(*of, |reference| match function.body {
                    Body::Value(body) => {
                        reference.inside(|reference| reference.value(body, &mut inside))
                    }
                    // Its steps are done to their end: a function does not wait.
                    Body::Steps(block) => reference.inside(|reference| {
                        let machine = steps::Machine::new(*of, block, inside, reference.depth);
                        machine.finish(reference)
                    }),
                })
            }
            Node::Pattern {
                which,
                text,
                pattern,
                new,
                exactly,
                each,
            } => {
                let text = self.value(*text, slots)?;
                let pattern = &form.patterns[*pattern as usize];
                match (which, new, each) {
                    (PatternUse::Find, ..) => patterns::find(&text, pattern, self.work),
                    (PatternUse::All, ..) => patterns::all(&text, pattern, self.work),
                    (PatternUse::Places, ..) => {
                        patterns::all_with_places(&text, pattern, self.work)
                    }
                    (PatternUse::Replace, Some(new), _) => {
                        let new = self.value(*new, slots)?;
                        let exactly = self.given_or_none(*exactly, slots)?;
                        patterns::replace(&text, pattern, &new, &exactly, self.work)
                    }
                    (PatternUse::Replace, None, Some(each)) => {
                        // The function is given each match, and what it gives replaces
                        // it: the text is gone through once for both.
                        let exactly = self.given_or_none(*exactly, slots)?;
                        let matches =
                            patterns::Matches::to_replace(&text, pattern, &exactly, self.work)?;
                        let found = matches.values(&text, pattern, self.work)?;
                        let mut new = Vec::new();
                        for found in ops::elements(&found, "`re.replace`")? {
                            self.work.count(1)?;
                            slots[each.slot as usize] = found.clone();
                            new.push(self.value(each.value, slots)?);
                        }
                        patterns::replace_each(
                            &text,
                            &matches,
                            &List::new(new),
                            self.zone,
                            self.work,
                        )
                    }
                    (PatternUse::Replace, None, None) => Err(wrong_kind(
                        &[],
                        "`re.replace` takes a text or a function as `new`".to_owned(),
                    )),
                }
            }
            Node::Read { record, value } => {
                let value = self.value(*value, slots)?;
                let read = form.records[*record as usize].call(&value, self.work)?;
                Ok(read.unwrap_or(value))
            }
            Node::Unbuilt(what) => Err(crate::form::not_built(what)),
        }
    }
}
