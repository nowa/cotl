//! The rows of steps: those of a function of a file, and those of an action that are
//! done as a whole.
//!
//! A step is done as a whole where neither it nor a step inside it waits: a `let`, a
//! `set`, an `if`, a `for` over a list, a `while`, a `return`, a `break`, a `stop` and a
//! `fail`, and a use of an action of a file whose steps are all so. A function has no other
//! steps. The steps of an action that wait, as a use of an action of a pack and a `wait` do,
//! are not made into instructions: what does the steps of a run does them one at a time, and
//! asks for the row of each value that they compute.
//!
//! A `for` or a `while` in which nothing waits but plain uses of the host's actions has both:
//! a row that stops at each such use, and the rows of what its steps compute. The second are
//! for a run that was written down in the middle of the loop, and for uses that go on beside
//! one another.

use std::cell::Cell;

use super::super::code::{
    ASKED, Ask, ENDS_B, ENDS_C, Flow, HeadAt, Ins, Mark, NOTHING, Op, Pass, Passing, Place, STOPS,
    Stops,
};
use super::{Cur, Into, Loop, Maker, Making, StepAt, Through, Turn, Val, WHAT_FOR, is_plain};
use crate::form::{Action, At, BlockAt, Body, Call, Callee, Else, Form, Node, Step, Tries};
use crate::kinds::Known;
use crate::tree::Operator;
use crate::value::Value;

/// Whether a step is done as a whole: neither it nor a step inside it waits or is put
/// off.
pub(crate) fn is_whole(form: &crate::form::Form, step: &Step) -> bool {
    let block = |block: &BlockAt| {
        form.blocks[*block as usize]
            .steps
            .iter()
            .all(|step| is_whole(form, step))
    };
    match step {
        Step::Let { .. }
        | Step::Set { .. }
        | Step::Return(_)
        | Step::Stop
        | Step::Break
        | Step::Continue
        | Step::Fail(_)
        | Step::Free(_)
        | Step::Unbuilt(_) => true,
        Step::Call(call) => call.is_whole,
        Step::If { arms, otherwise } => {
            arms.iter().all(|(_, of)| block(of)) && otherwise.as_ref().is_none_or(block)
        }
        Step::For { block: of, .. } | Step::While { block: of, .. } => block(of),
        // A `set` of a kept value hands the host what it keeps: the steps of the run
        // do it, as they do every step that needs the host.
        Step::Keep { .. }
        | Step::ForStream { .. }
        | Step::Wait(_)
        | Step::Every(_)
        | Step::WaitUntil { .. }
        | Step::Defer(_) => false,
    }
}

/// Whether a loop is done in a row that stops for its host: some step in it is a plain use
/// of an action of a pack, with no `each`, `retry` or `else`, and every other is done as a
/// whole.
pub(crate) fn stops(form: &Form, step: &Step) -> bool {
    matches!(step, Step::For { .. } | Step::While { .. })
        && !is_whole(form, step)
        && asks(form, step)
}

/// Whether neither a step nor one inside it waits for anything but the answer to a plain use
/// of an action of a pack.
fn asks(form: &Form, step: &Step) -> bool {
    let block = |block: &BlockAt| {
        let steps = &form.blocks[*block as usize].steps;
        steps.iter().all(|step| asks(form, step))
    };
    match step {
        Step::Call(call) if !call.is_whole => {
            matches!(call.action, Callee::OfPack { .. })
                && call.each.is_none()
                && call.retry.is_none()
                && call.otherwise.is_none()
        }
        Step::If { arms, otherwise } => {
            arms.iter().all(|(_, of)| block(of)) && otherwise.as_ref().is_none_or(block)
        }
        Step::For { block: of, .. } | Step::While { block: of, .. } => block(of),
        _ => is_whole(form, step),
    }
}

/// What is computed before a loop whose steps are done one at a time: its list, or what the
/// `range` that is written there is given, whose numbers are counted.
fn gone_through(form: &Form, list: At) -> Vec<At> {
    match form.range(list) {
        Some((_, args)) => args.to_vec(),
        None => vec![list],
    }
}

impl Maker<'_> {
    /// A function of a file: its value, or its steps.
    pub(super) fn function(&mut self, unit: u32, body: Body, kinds: &[Known]) {
        self.begin(unit, Making::Unit, kinds);
        self.program.units[unit as usize].entry = self.program.code.len() as u32;
        match body {
            Body::Value(value) => self.tail(value),
            Body::Steps(block) => {
                self.block(block);
                self.ends_without_return();
            }
        }
        self.end(unit);
    }

    /// The steps of a function came to their end: it gives `none`. One that is known
    /// to give a plain number always returns before.
    fn ends_without_return(&mut self) {
        if is_plain(self.gives) {
            self.unbuilt("the end of a function that always returns");
        } else {
            let none = self.constant(&Value::None);
            let mut ins = Ins::new(Op::ReturnVal);
            ins.b = none.at;
            self.emit(ins);
        }
    }

    /// An action of a file that a step uses as a whole: its steps, as those of a function.
    pub(super) fn whole_action(&mut self, unit: u32, action: &Action) {
        self.begin(unit, Making::Unit, &action.kinds);
        self.program.units[unit as usize].entry = self.program.code.len() as u32;
        self.block(action.block);
        self.ends_without_return();
        self.end(unit);
    }

    /// A use of an action of a file that is done as a whole. What it gives has the name after
    /// `as`, and is let go of where the step has none.
    fn whole_use(&mut self, call: &Call) {
        let (true, Callee::OfFile { form, action, args }) = (call.is_whole, &call.action) else {
            return self.unbuilt("a use that waits, where a step is done as a whole");
        };
        let forms = self.forms;
        let head = &forms[*form as usize].actions[*action as usize];
        let unit = self.program.of[*form as usize].whole_actions[*action as usize];
        let named = call
            .result
            .and_then(|slot| self.places.get(slot as usize).copied());
        let (v, i) = match named {
            Some(Place::Val(place)) => (place, NOTHING),
            Some(Place::Int(place)) => (NOTHING, place),
            None => (NOTHING, NOTHING),
        };
        let mut into = Into { v, i };
        let gave = self.call(unit, head.params.len(), &mut into, |maker, ints, vals| {
            let head = (HeadAt::Action(*action), &head.params[..]);
            maker.given(*form, unit, head, args, ints, vals);
        });
        match (named, gave) {
            (None, Cur::Val(val)) => self.free(val.at, val.at + 1),
            // A name of which less is known than of what the action gives, or more.
            (Some(Place::Val(place)), gave @ Cur::Plain(..)) => self.val_of(gave, place),
            (Some(Place::Int(place)), Cur::Val(val)) => {
                self.op(Op::ToPlain, place, false, [Some(val), None, None], 0);
            }
            _ => {}
        }
    }

    /// An action of a file: a row for each of its steps that is done as a whole, and
    /// for each value that its other steps compute.
    pub(super) fn action(&mut self, unit: u32, action: &Action) {
        self.begin(unit, Making::Action, &action.kinds);
        self.rows_of(action.block, false);
        self.end(unit);
    }

    /// The rows of a block whose steps are done one at a time. With `is_inside` the block
    /// stands in a loop that has a row: no loop inside it has one of its own, so no step is
    /// made more than twice.
    fn rows_of(&mut self, block: BlockAt, is_inside: bool) {
        let form = self.form;
        let at = self.form_at as usize;
        self.program.of[at].block_units[block as usize] = self.unit;
        for (number, step) in form.blocks[block as usize].steps.iter().enumerate() {
            let is_whole = is_whole(form, step);
            let stops = !is_whole && !is_inside && stops(form, step);
            if is_whole || stops {
                self.begin_row();
                let entry = self.program.code.len() as u32;
                self.program.of[at].steps[block as usize][number] =
                    entry | if stops { STOPS } else { 0 };
                (self.stops, self.at) = (stops, (block, number as u32));
                self.step(step);
                self.stops = false;
                let mut ins = Ins::new(Op::EndStep);
                ins.d = Flow::Next as u32;
                self.emit(ins);
            }
            if is_whole {
                continue;
            }
            let mut values: Vec<At> = Vec::new();
            let mut blocks: Vec<BlockAt> = Vec::new();
            let otherwise = |otherwise: &Option<Else>, blocks: &mut Vec<BlockAt>| {
                if let Some(Else::Steps { block, .. }) = otherwise {
                    blocks.push(*block);
                }
            };
            match step {
                Step::If { arms, otherwise } => {
                    for (test, block) in arms {
                        values.push(*test);
                        blocks.push(*block);
                    }
                    blocks.extend(otherwise);
                }
                Step::For {
                    list,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    values.extend(gone_through(form, *list));
                    values.extend(filter);
                    values.extend(take);
                    blocks.push(*block);
                }
                Step::ForStream {
                    args,
                    filter,
                    take,
                    block,
                    ..
                } => {
                    values.extend(args);
                    values.extend(filter);
                    values.extend(take);
                    blocks.push(*block);
                }
                Step::While { test, block } => {
                    values.push(*test);
                    blocks.push(*block);
                }
                Step::Wait(time) | Step::Every(time) => values.push(*time),
                Step::WaitUntil {
                    test,
                    limit,
                    otherwise: after,
                } => {
                    values.extend([*test, *limit]);
                    otherwise(after, &mut blocks);
                }
                Step::Defer(block) => {
                    self.is_read_later(*block);
                    blocks.push(*block);
                }
                Step::Call(call) => {
                    match &call.action {
                        Callee::OfPack { args, .. } => {
                            values.extend(args.iter().map(|(_, value)| *value));
                        }
                        Callee::OfFile { args, .. } => values.extend(args.iter().flatten()),
                    }
                    if let Some(retry) = &call.retry {
                        if let Tries::Value(times) = retry.times {
                            values.push(times);
                        }
                        values.extend(retry.wait);
                    }
                    if let Some(each) = &call.each {
                        values.extend(gone_through(form, each.list));
                        values.extend(each.filter);
                        values.extend(each.take);
                        values.extend(each.most);
                    }
                    otherwise(&call.otherwise, &mut blocks);
                }
                // The value of the `keep` itself is a unit: every action shares it.
                Step::Keep { places, value, .. } => {
                    values.extend(places);
                    values.push(*value);
                }
                // The steps that are done as a whole.
                Step::Let { .. }
                | Step::Set { .. }
                | Step::Return(_)
                | Step::Stop
                | Step::Break
                | Step::Continue
                | Step::Fail(_)
                | Step::Free(_)
                | Step::Unbuilt(_) => {}
            }
            for value in values {
                if self.program.of[at].values[value as usize] != NOTHING {
                    continue;
                }
                self.begin_row();
                self.program.of[at].values[value as usize] = self.program.code.len() as u32;
                self.program.of[at].value_units[value as usize] = self.unit;
                let mark = self.mark();
                let held = self.operand(value);
                let mut ins = Ins::new(Op::EndVal);
                ins.b = held.at;
                ins.ends = u8::from(held.temp) * ENDS_B;
                self.emit(ins);
                self.release(mark);
            }
            for block in blocks {
                self.rows_of(block, is_inside || stops);
            }
        }
    }

    /// A row of an action begins: nothing is owed, and no loop is open.
    fn begin_row(&mut self) {
        (self.owe, self.running) = (0, 0);
        self.loops.clear();
    }

    /// The steps of a block, all of which are done as a whole.
    fn block(&mut self, block: BlockAt) {
        let form = self.form;
        for (number, step) in form.blocks[block as usize].steps.iter().enumerate() {
            let start = self.program.code.len() as u32;
            self.at = (block, number as u32);
            self.step(step);
            self.program.marks.push(Mark {
                start,
                end: self.program.code.len() as u32,
                form: self.form_at,
                block,
                step: number as u32,
            });
        }
    }

    /// One step that is done as a whole.
    fn step(&mut self, step: &Step) {
        let mark = self.mark();
        self.owe += u32::from(!matches!(step, Step::Free(_)));
        match step {
            Step::Let { slot, value } => self.let_value(*slot, *value),
            Step::Free(slot) => {
                // A plain number has no holders.
                if let Some(Place::Val(place)) = self.places.get(*slot as usize).copied() {
                    self.free(place, place + 1);
                }
            }
            Step::Set {
                slot,
                places,
                add,
                value,
            } => self.set(*slot, places, *add, *value),
            Step::If { arms, otherwise } => {
                let end = self.label();
                for (number, (test, block)) in arms.iter().enumerate() {
                    let next = self.label();
                    self.cond(*test, next, false, 0);
                    self.block(*block);
                    if number + 1 < arms.len() || otherwise.is_some() {
                        self.jump(Ins::new(Op::Jump), end);
                    }
                    self.here(next);
                }
                if let Some(block) = otherwise {
                    self.block(*block);
                }
                self.here(end);
            }
            Step::For {
                slot,
                list,
                filter,
                take,
                block,
            } => {
                // In a loop that the row may stop in the middle of, what says how far it has
                // come is kept: the first of the numbers and how many there are, and for how
                // many elements its steps were done.
                let at = self.at;
                let stops = self.stops && !is_whole(self.form, step);
                let through = self.loop_through(*list, *slot);
                if let (true, Through::Numbers(numbers, _)) = (stops, through) {
                    let kept = self.ints_temp(2);
                    debug_assert_eq!(kept, numbers + 3);
                    for (to, from) in [(kept, numbers), (kept + 1, numbers + 2)] {
                        let mut ins = Ins::new(Op::IntMove);
                        (ins.a, ins.b) = (to, from);
                        self.emit(ins);
                    }
                }
                // The number of `take` is computed before the list is looked at, and
                // looked at after it.
                let take = take.map(|take| self.operand(take));
                let through = self.checked(through, WHAT_FOR);
                let take = take.map(|take| {
                    let take = self.take_int(take);
                    let done = self.int_temp();
                    self.plain_constant(done, 0);
                    (take, done)
                });
                // Without a `take` that is counted where a filter leaves elements out.
                let counted = match (stops, take, filter) {
                    (true, None, Some(_)) => {
                        let done = self.int_temp();
                        self.plain_constant(done, 0);
                        done
                    }
                    _ => NOTHING,
                };
                let outer = stops.then(|| self.passes(at, through, take, counted));
                let (head, end) = (self.label(), self.label());
                self.here(head);
                // The steps were done for as many elements as the `for` takes.
                if let Some((take, done)) = take {
                    let mut ins = Ins::new(Op::IfIntLessEq);
                    (ins.b, ins.c) = (take, done);
                    self.jump(ins, end);
                }
                let straight = take.is_none();
                let turn = if straight { Turn::First } else { Turn::Each };
                self.next(through, *slot, turn, end);
                let (body, next) = (self.label(), self.label());
                if straight {
                    self.here(body);
                }
                if let Some(filter) = filter {
                    self.cond(*filter, if straight { next } else { head }, false, 0);
                }
                let done = take.map_or(counted, |(_, done)| done);
                if done != NOTHING {
                    let mut ins = Ins::new(Op::IntAddI);
                    (ins.a, ins.b, ins.c) = (done, done, 1);
                    self.emit(ins);
                }
                // With no `take`, the next element is asked for at the end of the steps,
                // which goes back to them where there is one.
                self.loops.push(Loop { end, next });
                self.block(*block);
                self.loops.pop();
                self.here_if_met(next);
                if straight {
                    self.next(through, *slot, Turn::Again, body);
                } else {
                    self.jump(Ins::new(Op::Jump), head);
                }
                self.here(end);
                self.gone_through(through);
                self.within = outer.unwrap_or(self.within);
            }
            Step::While { test, block } => {
                // The test stands twice: before the first turn, and after each, where
                // it ends the straight run of the steps. Each turn counts one.
                let (body, end) = (self.label(), self.label());
                self.owe += 1;
                self.cond(*test, end, false, 0);
                self.here(body);
                let next = self.label();
                self.loops.push(Loop { end, next });
                self.block(*block);
                self.loops.pop();
                self.here_if_met(next);
                self.owe += 1;
                self.cond(*test, body, true, 0);
                self.here(end);
            }
            Step::Return(value) => match self.making {
                Making::Unit => self.give(*value),
                Making::Action => {
                    let held = self.operand(*value);
                    let mut ins = Ins::new(Op::EndStep);
                    (ins.b, ins.d) = (held.at, Flow::Return as u32);
                    self.emit(ins);
                }
            },
            Step::Break => match (self.loops.last(), self.making) {
                (Some(open), _) => {
                    let end = open.end;
                    self.jump(Ins::new(Op::Jump), end);
                }
                // The loop is one that is done a step at a time.
                (None, Making::Action) => self.leave(Flow::Break),
                // The reader lets no `break` stand outside a loop.
                (None, Making::Unit) => self.ends_without_return(),
            },
            Step::Continue => match (self.loops.last(), self.making) {
                (Some(open), _) => {
                    let next = open.next;
                    self.jump(Ins::new(Op::Jump), next);
                }
                // The loop is one that is done a step at a time.
                (None, Making::Action) => self.leave(Flow::Continue),
                // The reader lets no `continue` stand outside a loop.
                (None, Making::Unit) => self.ends_without_return(),
            },
            Step::Stop => match self.making {
                Making::Action => self.leave(Flow::Stop),
                // The reader lets no function end a run.
                Making::Unit => self.ends_without_return(),
            },
            Step::Fail(value) => {
                let held = self.operand(*value);
                let mut ins = Ins::new(Op::FailWith);
                ins.b = held.at;
                self.emit(ins);
            }
            Step::Unbuilt(what) => self.unbuilt(what),
            Step::Call(call) if self.stops && !call.is_whole => self.asks(call),
            Step::Call(call) => self.whole_use(call),
            // A step that waits is not made into instructions.
            Step::Keep { .. }
            | Step::ForStream { .. }
            | Step::Wait(_)
            | Step::Every(_)
            | Step::WaitUntil { .. }
            | Step::Defer(_) => self.unbuilt("a step that waits, where a step is done as a whole"),
        }
        self.release(mark);
    }

    /// A plain use of an action of a pack, in a row that stops for its host: the arguments
    /// lie in places of their own, and the row goes on with the instruction after it. The
    /// answer is put into the place of the name after `as` by what gives it to the row.
    fn asks(&mut self, call: &Call) {
        let Callee::OfPack {
            action,
            args,
            names,
            ..
        } = &call.action
        else {
            return self.unbuilt("a use that waits, where a step is done as a whole");
        };
        let gives = match call.result.map(|slot| self.places.get(slot as usize)) {
            None => NOTHING,
            Some(Some(Place::Val(place))) => *place,
            // Nothing is known of what the action of a pack gives.
            Some(_) => return self.unbuilt("a name of an answer among the plain numbers"),
        };
        let args: Vec<At> = args.iter().map(|(_, value)| *value).collect();
        let first = self.arguments(&args);
        let number = self.halts().asks.len() as u32;
        let mut ins = Ins::new(Op::Kept);
        (ins.a, ins.c) = (number, ASKED);
        let next = self.emit(ins) as u32 + 1;
        let ((block, step), within) = (self.at, self.within);
        let form = self.form_at;
        let action = self.form.pack_actions[*action as usize].name.clone();
        let (names, count) = (names.clone(), args.len() as u32);
        self.halts().asks.push(Ask {
            action,
            names,
            args: first,
            count,
            fits: Cell::new(false),
            form,
            block,
            step,
            gives,
            next,
            within,
        });
    }

    fn halts(&mut self) -> &mut Stops {
        self.program.stops.get_or_insert_default()
    }

    /// Writes down where the places of a `for` lie that a row may stop in the middle of, and
    /// that it is the innermost now. The one around it is given.
    fn passes(&mut self, at: StepAt, through: Through, take: Option<(u32, u32)>, done: u32) -> u32 {
        let within = self.within;
        self.within = self.halts().passes.len() as u32;
        self.halts().passes.push(Pass {
            block: at.0,
            step: at.1,
            within,
            through: match through {
                Through::List(list, next) => Passing::List { list, next },
                Through::Numbers(numbers, _) => Passing::Numbers(numbers),
            },
            done: take.map_or(done, |(_, done)| done),
            take: take.map_or(NOTHING, |(take, _)| take),
        });
        within
    }

    /// The row of a step ends, and the steps of the action leave as `flow` says.
    fn leave(&mut self, flow: Flow) {
        let mut ins = Ins::new(Op::EndStep);
        ins.d = flow as u32;
        self.emit(ins);
    }

    /// A value that a `set` reads. One that lies in the name which is set is copied,
    /// since the name lets go of its value while that is changed; and so is one that
    /// lies in any name where a function of a file is used before the `set` is done.
    fn set_operand(&mut self, at: At, target: u32, calls: bool) -> Val {
        let held = self.operand(at);
        if !held.temp && (held.at == target || calls && held.at & super::K == 0) {
            return self.copied(held);
        }
        held
    }

    /// `set NAME = VALUE`, with the places after the name, and `+=`.
    fn set(&mut self, slot: u32, places: &[At], add: bool, value: At) {
        let form = self.form;
        let calls = self.calls(value) || places.iter().any(|place| self.calls(*place));
        let place = match self.places.get(slot as usize).copied() {
            Some(place) => place,
            None => return,
        };
        // A name that is read once a limit was reached has the value then that it had where
        // the text reaches it. What an instruction owes is counted with one behind it, so all
        // that stands before such a `set` is counted first. An operation on a value counts
        // before it changes anything.
        let is_read_later = self.read_later.get(slot as usize) == Some(&true);
        match (place, places.is_empty(), add) {
            (Place::Int(place), true, false) if is_read_later => {
                let value = self.plain_operand(value);
                self.settle();
                self.int_of(Cur::Plain(value, Known::Int), place);
            }
            (Place::Val(place), true, false) if is_read_later => {
                let held = self.val_temp();
                self.value_into(value, held);
                self.settle();
                self.val_of(
                    Cur::Val(Val {
                        at: held,
                        temp: true,
                    }),
                    place,
                );
            }
            (Place::Int(place), true, false) => self.plain_into(value, place),
            (Place::Int(place), true, true)
                if self.slot_kinds.get(slot as usize) == Some(&Known::Int)
                    && self.known(value) == Known::Int =>
            {
                // The int is computed before the `+=` is counted, as the text has it.
                let mut ins = match self.written_int(value) {
                    Some(written) => {
                        let mut ins = Ins::new(Op::IntAddI);
                        ins.c = written as u32;
                        ins
                    }
                    None => {
                        let mut ins = Ins::new(Op::IntAdd);
                        ins.c = self.plain_operand(value);
                        ins
                    }
                };
                self.owe += 1;
                if is_read_later {
                    self.settle();
                }
                (ins.a, ins.b) = (place, place);
                self.emit(ins);
            }
            // A plain number that is set as a value is: it fails where the text does,
            // or is a plain number again.
            (Place::Int(place), ..) => {
                let known = self
                    .slot_kinds
                    .get(slot as usize)
                    .copied()
                    .unwrap_or(Known::Int);
                let held = self.val_temp();
                self.val_of(Cur::Plain(place, known), held);
                self.put(held, places, add, value, calls);
                let held = Val {
                    at: held,
                    temp: true,
                };
                self.op(Op::ToPlain, place, false, [Some(held), None, None], 0);
            }
            (Place::Val(place), true, false) => self.value_into(value, place),
            (Place::Val(place), ..) => {
                // `set NAME += [VALUE]` puts the element at the end of the list, and
                // makes no list of one.
                if let (true, true, Node::List(elements)) =
                    (places.is_empty(), add, &form.nodes[value as usize])
                    && let [element] = elements[..]
                    && let Some(element) = self.lies(element)
                    && element.at != place
                {
                    self.owe += 1;
                    let mut ins = Ins::new(Op::Push);
                    (ins.a, ins.b) = (place, element.at);
                    self.emit(ins);
                    return;
                }
                self.put(place, places, add, value, calls);
            }
        }
    }

    /// The names that the steps of a `defer` read are read later than any step behind it.
    fn is_read_later(&mut self, block: BlockAt) {
        let form = self.form;
        let mut open = Vec::new();
        form.values_in(block, &mut open);
        self.read_later.resize(self.places.len(), false);
        while let Some(at) = open.pop() {
            let node = &form.nodes[at as usize];
            if let Node::Slot(slot) = node {
                self.read_later[*slot as usize] = true;
            }
            crate::flow::parts(node, &mut open);
        }
        form.each_step(block, |step, _| {
            // What it changes it reads, if only to put it back.
            if let Step::Set {
                slot, places, add, ..
            } = step
                && (*add || !places.is_empty())
            {
                self.read_later[*slot as usize] = true;
            }
        });
    }

    /// Where a `set` is written as `set NAME[KEY] = (NAME[KEY] ?? DEFAULT) + VALUE`,
    /// with the same name and the same key on both sides and a key, a default and a
    /// value that lie ready: the instruction that does it at once, before those that
    /// do it a step at a time. Where it stands is given.
    fn bump(&mut self, target: u32, key: At, value: At) -> Option<usize> {
        let form = self.form;
        let Node::Arithmetic {
            operator: Operator::Add,
            left,
            right,
        } = &form.nodes[value as usize]
        else {
            return None;
        };
        let Node::Default {
            first,
            second,
            all: false,
        } = &form.nodes[*left as usize]
        else {
            return None;
        };
        let Node::Index { base, key: read } = &form.nodes[*first as usize] else {
            return None;
        };
        let (base, read, key) = (self.lies(*base)?, self.lies(*read)?, self.lies(key)?);
        if base.at != target || read.at != key.at || key.at == target {
            return None;
        }
        let (default, more) = (self.lies(*second)?, self.lies(*right)?);
        let mut ins = Ins::new(Op::Bump);
        (ins.a, ins.b, ins.c, ins.d) = (target, key.at, default.at, more.at);
        Some(self.emit(ins))
    }

    /// Holds the instruction that does a `set` at once against the three that were
    /// made after it: it passes over three, so they must be the three that do what it
    /// does, with the same places. Where they are not, it is made to do nothing.
    fn bump_held(&mut self, bump: usize, put: usize) {
        let code = &mut self.program.code;
        let held = put == bump + 3 && {
            let (at, first, second, third) =
                (code[bump], code[bump + 1], code[bump + 2], code[put]);
            first.op == Op::IndexOr
                && (first.b, first.c, first.d) == (at.a, at.b, at.c)
                && second.op == Op::Add
                && (second.b, second.c) == (first.a, at.d)
                && third.op == Op::Put1
                && (third.a, third.b, third.c, third.d) == (at.a, at.b, second.a, 0)
        };
        if !held {
            // Places that are emptied, none of them: an instruction that does nothing.
            code[bump] = Ins::new(Op::Free);
        }
    }

    /// A `set` of a place of the file of values, through `put` of the operations.
    fn put(&mut self, target: u32, places: &[At], add: bool, value: At, calls: bool) {
        match places {
            [] => {
                let value = self.set_operand(value, target, calls);
                let mut ins = Ins::new(Op::AddTo);
                (ins.a, ins.b) = (target, value.at);
                ins.ends = u8::from(value.temp) * ENDS_B;
                self.emit(ins);
            }
            [key] => {
                let bump = if add {
                    None
                } else {
                    self.bump(target, *key, value)
                };
                let key = self.set_operand(*key, target, calls);
                let value = self.set_operand(value, target, calls);
                let mut ins = Ins::new(Op::Put1);
                (ins.a, ins.b, ins.c, ins.d) = (target, key.at, value.at, u32::from(add));
                ins.ends = (u8::from(key.temp) * ENDS_B) | (u8::from(value.temp) * ENDS_C);
                let put = self.emit(ins);
                if let Some(bump) = bump {
                    self.bump_held(bump, put);
                }
            }
            keys => {
                let first = self.arguments(keys);
                let value = self.set_operand(value, target, calls);
                let mut ins = Ins::new(Op::PutN);
                (ins.a, ins.b, ins.c) = (target, first, value.at);
                ins.d = (keys.len() as u32) << 1 | u32::from(add);
                ins.ends = u8::from(value.temp) * ENDS_C;
                self.emit(ins);
            }
        }
    }
}
