//! A run: it goes on until it ends or needs the host, and the host answers.

use std::ffi::{c_char, c_int, c_void};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cotl_core::tools::{self, write_sent};
use cotl_core::{Duration, Failure, FailureCode, Needs, Record, Reply, Run, Sent, Value, Waiting};

use crate::entry::{
    Gives, Misuse, Owned, at, entry, fails, hand, is, lent, looked_up, nested, nothing_lent, place,
    text,
};
use crate::file::{Held, cotl_file};
use crate::host::{Program, all_lent, in_order};
use crate::stop::{cotl_stop, word};
use crate::value::{cotl_value, failure, read};

/// What the run needs now.
#[derive(Debug)]
struct Need {
    /// The number of `cotl.h`, or [`is::NOTHING`].
    is: c_int,
    id: u32,
    name: Option<Arc<str>>,
    /// The arguments by their places, and lent as the host sees them.
    args: Vec<Value>,
    lent: Vec<cotl_value>,
    named: Record,
    stream: u32,
    time: i64,
}

impl Need {
    fn nothing() -> Self {
        Self::of(is::NOTHING, 0)
    }

    fn of(is: c_int, id: u32) -> Self {
        Self {
            is,
            id,
            name: None,
            args: Vec::new(),
            lent: Vec::new(),
            named: Record::default(),
            stream: 0,
            time: 0,
        }
    }

    fn with(mut self, name: Arc<str>, args: Vec<Value>) -> Self {
        // The values stay where they are when the row that holds them is moved.
        self.lent = all_lent(&args);
        (self.name, self.args) = (Some(name), args);
        self
    }
}

#[derive(Debug)]
struct Running {
    run: Run,
    stop: Option<Arc<AtomicBool>>,
    need: Need,
    /// What was asked and is not answered.
    asked: Vec<Asked>,
    has_begun: bool,
    has_ended: bool,
    // The steps of the run lie in the file, so the file goes last.
    held: Rc<Held>,
}

/// Something that a run asked of its host.
#[derive(Clone, Copy, Debug)]
struct Asked {
    id: u32,
    is: c_int,
    /// Whether it is a call of a deferred step, which the run awaits still when it is ended.
    deferred: bool,
}

/// `cotl_run`.
#[derive(Debug)]
pub struct cotl_run(Owned<Running>);

impl Running {
    fn new(run: Run, held: Rc<Held>) -> Self {
        Self {
            run,
            stop: None,
            need: Need::nothing(),
            asked: Vec::new(),
            has_begun: false,
            has_ended: false,
            held,
        }
    }

    /// The run goes on, or is ended, with the program as its host.
    fn goes(
        &mut self,
        user: *mut c_void,
        go: impl FnOnce(&mut Run, &mut Program<'_>) -> Needs,
    ) -> Result<Result<Gives, Misuse>, Misuse> {
        let (held, stop) = (self.held.clone(), self.stop.clone());
        let mut facts = Program::new(&held.host, &held.sites, user).keeping(&held.keeps)?;
        facts.stop = stop.as_deref();
        let needs = match nested(|| go(&mut self.run, &mut facts)) {
            Ok(needs) => needs,
            // Nothing of the run was done.
            Err(too_deep) => return Ok(Ok(fails(&too_deep))),
        };
        self.has_begun = true;
        Ok(facts.held(needs).map(|needs| self.needs(needs)))
    }

    /// Keeps what the run needs, and says it.
    fn needs(&mut self, needs: Needs) -> Gives {
        let deferred = matches!(needs, Needs::Call { deferred: true, .. });
        let need = match needs {
            Needs::Done(value) => return self.ended((is::DONE, value)),
            Needs::Failed(failure) => return self.ended(fails(&failure)),
            Needs::Stopped => return self.ended((is::STOPPED, Value::None)),
            Needs::Answers => Need::of(is::NEEDS_ANSWERS, 0),
            Needs::Call {
                id, action, args, ..
            } => Need {
                named: args.clone(),
                ..Need::of(is::NEEDS_CALL, id)
            }
            .with(action.clone(), in_order(&self.held.host, &action, &args)),
            Needs::Wait { id, time, .. } => Need {
                time: time.0,
                ..Need::of(is::NEEDS_WAIT, id)
            },
            Needs::Until { id, limit, .. } => Need {
                time: limit.0,
                ..Need::of(is::NEEDS_UNTIL, id)
            },
            Needs::Next {
                id, stream, opens, ..
            } => {
                let need = Need {
                    stream,
                    ..Need::of(is::NEEDS_NEXT, id)
                };
                match opens {
                    Some((fact, mut args)) => {
                        let params = tools::params_of_fact(&self.held.host.host, &fact);
                        let count = params.map_or(0, |params| params.len());
                        args.resize(count.max(args.len()), Value::None);
                        need.with(fact.into(), args)
                    }
                    None => need,
                }
            }
            Needs::Close { id, stream, .. } => Need {
                stream,
                ..Need::of(is::NEEDS_CLOSE, id)
            },
            // It is asked of a host that said it does such uses apart, and this one does not.
            Needs::Use { .. } => unreachable!("no use is done apart"),
        };
        let is = need.is;
        if is != is::NEEDS_ANSWERS {
            let id = need.id;
            self.asked.push(Asked { id, is, deferred });
        }
        self.need = need;
        (is, Value::None)
    }

    fn ended(&mut self, gives: Gives) -> Gives {
        self.has_ended = true;
        self.asked.clear();
        self.need = Need::nothing();
        gives
    }

    /// The answer that the host gives, held to what was asked. It is taken from the list only
    /// once nothing is wrong with it.
    fn answer(
        &mut self,
        id: u32,
        reply: c_int,
        value: Option<Value>,
    ) -> Result<Option<(u32, Reply)>, Misuse> {
        if self.has_ended {
            return Err("the run has ended".into());
        }
        if reply == is::NOTHING {
            // A run that waits for one answer asks nothing more before it has it.
            return match self.has_begun && !self.run.side_by_side() {
                true => Err(format!("the run waits for an answer to {}", self.need.id).into()),
                false => Ok(None),
            };
        }
        let Some(place) = self.asked.iter().position(|asked| asked.id == id) else {
            return Err(format!("the run did not ask {id}, or has its answer").into());
        };
        let asked = self.asked[place].is;
        let given = match (asked, reply) {
            (is::NEEDS_CALL | is::NEEDS_NEXT, is::GAVE) => Reply::Gave(value.unwrap_or_default()),
            (is::NEEDS_NEXT, is::ENDED) => Reply::Ended,
            (is::NEEDS_WAIT | is::NEEDS_UNTIL | is::NEEDS_CLOSE, is::GO) => Reply::Go,
            (is::NEEDS_UNTIL, is::AT_LIMIT) => Reply::AtLimit,
            (is::NEEDS_CALL | is::NEEDS_WAIT | is::NEEDS_UNTIL | is::NEEDS_NEXT, is::FAILED) => {
                Reply::Failed(failure(&value.unwrap_or_default())?)
            }
            _ => return Err(format!("{reply} is no answer to what was asked as {id}").into()),
        };
        self.asked.swap_remove(place);
        Ok(Some((id, given)))
    }

    /// Why the run cannot be put away now.
    fn stays(&self) -> &'static str {
        match self.need.is {
            _ if self.has_ended => "the run has ended",
            _ if !self.has_begun => "the run has not begun",
            is::NEEDS_NEXT | is::NEEDS_CLOSE => "the run reads a stream",
            _ if self.run.side_by_side() => "the run has several calls that go on side by side",
            is::NEEDS_CALL => {
                "the call that the run waits for is one of a deferred step, or the run reads a stream"
            }
            _ => "the run reads a stream, or is being ended",
        }
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_start(
    file: *const cotl_file,
    action: *const c_char,
    len: usize,
    args: *const cotl_value,
    run: *mut *mut cotl_run,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a file, a name, a value or NULL, and places.
    unsafe {
        entry(out, || {
            place(run, "the run")?;
            let held = at(file, "the file")?.held()?;
            let action = text(action, len, "the name of the action")?;
            let args = match args.is_null() {
                true => Record::default(),
                false => match read(args)? {
                    Value::Record(args) => args,
                    Value::None => Record::default(),
                    _ => return Err("the arguments of an action are a record".into()),
                },
            };
            let of = held.loaded.start(action, args);
            let of = of.ok_or_else(|| Misuse(format!("the file has no action `{action}`")))?;
            hand(
                run,
                cotl_run(Owned::new("the run", Running::new(of, held.clone()))),
            );
            Ok((is::DONE, Value::None))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_go(
    run: *mut cotl_run,
    user: *mut c_void,
    id: u32,
    reply: c_int,
    value: *const cotl_value,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a run, a value or NULL, and a place.
    unsafe {
        entry(out, || {
            let value = match value.is_null() {
                true => None,
                false => Some(read(value)?),
            };
            at(run, "the run")?.0.work(|running| {
                // Where the thread is too deep, nothing is done, and the answer is still to give.
                if let Err(too_deep) = nested(|| ()) {
                    return Ok(Ok(fails(&too_deep)));
                }
                let answer = running.answer(id, reply, value)?;
                let zone = running.held.host.zone;
                running.goes(user, |run, facts| run.go(answer, facts, &zone))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_end(
    run: *mut cotl_run,
    user: *mut c_void,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a run and a place.
    unsafe {
        entry(out, || {
            at(run, "the run")?.0.work(|running| {
                if running.has_ended {
                    return Err("the run has ended".into());
                }
                // Where the thread is too deep, nothing is done, and the run is still to be ended.
                if let Err(too_deep) = nested(|| ()) {
                    return Ok(Ok(fails(&too_deep)));
                }
                // The run gives up everything else that it asked, and takes no answer to it.
                running.asked.retain(|asked| asked.deferred);
                let zone = running.held.host.zone;
                running.goes(user, |run, facts| run.end(facts, &zone))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_stop_at(run: *mut cotl_run, stop: *const cotl_stop) -> c_int {
    // SAFETY: C gives a run and a word.
    unsafe {
        entry(std::ptr::null_mut(), || {
            let word = word(stop).ok_or("the word is NULL")?;
            at(run, "the run")?.0.with(|running| {
                running.run.stop_at(word.clone());
                running.stop = Some(word);
                Ok((is::DONE, Value::None))
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_free(run: *mut cotl_run) -> c_int {
    // SAFETY: C gives a run that it did not free, or NULL.
    unsafe {
        entry(std::ptr::null_mut(), || {
            if let Some(of) = run.as_ref() {
                of.0.may_go()?;
                drop(Box::from_raw(run));
            }
            Ok((is::DONE, Value::None))
        })
    }
}

/// Looks at what a run needs.
///
/// # Safety
///
/// `run` is NULL or a run that was not freed.
unsafe fn needed<T>(run: *const cotl_run, otherwise: T, look: impl FnOnce(&Running) -> T) -> T {
    // SAFETY: the caller says so.
    looked_up(otherwise, || unsafe { at(run, "the run") }?.0.look(look))
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_id(run: *const cotl_run) -> u32 {
    // SAFETY: C gives a run.
    unsafe { needed(run, 0, |running| running.need.id) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_name(run: *const cotl_run, len: *mut usize) -> *const c_char {
    // SAFETY: C gives a run and a place. The name stands until the run goes on.
    unsafe {
        let name = needed(run, None, |running| {
            running.need.name.as_deref().map(std::ptr::from_ref)
        });
        name.map_or_else(|| nothing_lent(len), |name| lent(&*name, len))
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_args(
    run: *const cotl_run,
    count: *mut usize,
) -> *const cotl_value {
    // SAFETY: C gives a run and a place. The values stand until the run goes on.
    unsafe {
        let (args, all) = needed(run, (std::ptr::null(), 0), |running| {
            let lent = &running.need.lent;
            (lent.as_ptr(), lent.len())
        });
        if !count.is_null() {
            count.write(all);
        }
        args
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_named(run: *const cotl_run, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a run and a place.
    unsafe {
        entry(out, || {
            let named = at(run, "the run")?.0.look(|running| {
                let need = &running.need;
                (need.is == is::NEEDS_CALL).then(|| need.named.clone())
            })?;
            let named = named.ok_or("the run does not wait for a call")?;
            Ok((is::DONE, Value::Record(named)))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_stream(run: *const cotl_run) -> u32 {
    // SAFETY: C gives a run.
    unsafe { needed(run, 0, |running| running.need.stream) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_need_time(run: *const cotl_run) -> i64 {
    // SAFETY: C gives a run.
    unsafe { needed(run, 0, |running| running.need.time) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_units(run: *const cotl_run) -> u64 {
    // SAFETY: C gives a run.
    unsafe { needed(run, 0, |running| running.run.units()) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_calls(run: *const cotl_run) -> u64 {
    // SAFETY: C gives a run.
    unsafe { needed(run, 0, |running| running.run.calls()) }
}

/// What a run that was put away begins with. A later version that writes another form has
/// another number here, and reads this one still.
const MARK: &str = "cotl run 1 ";

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_save(run: *const cotl_run, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a run and a place.
    unsafe {
        entry(out, || {
            let saved = at(run, "the run")?.0.look(|running| {
                let Some(written) = running.run.written() else {
                    return Err(running.stays());
                };
                let mut said = Record::default();
                said.set("run".into(), Value::Record(written));
                // What is left of a time is for the host to know. How long the whole was is
                // said again after the run was made anew.
                said.set("time".into(), Value::Duration(Duration(running.need.time)));
                let mut bytes = Vec::new();
                write_sent(&Value::Record(said), &mut bytes);
                let mut saved = format!("{MARK}{} ", running.held.hash);
                tools::write_base64(&bytes, &mut saved);
                Ok(saved)
            })?;
            Ok(match saved {
                Ok(saved) => (is::DONE, Value::text(saved)),
                Err(why) => {
                    let message = format!("the run cannot be put away: {why}");
                    fails(&Failure::new(FailureCode::Refused, message))
                }
            })
        })
    }
}

/// The run from a text that [`cotl_run_save`] gave.
fn resumed(held: &Rc<Held>, saved: &str) -> Result<Running, Box<Failure>> {
    let no_run = || Failure::new(FailureCode::BadInput, "this is no run that was put away");
    let rest = saved.strip_prefix(MARK).ok_or_else(no_run)?;
    let (hash, rest) = rest.split_once(' ').ok_or_else(no_run)?;
    if hash != held.hash {
        let message =
            "the file, or one that it uses, is another one than when the run was put away";
        return Err(Failure::new(FailureCode::Refused, message));
    }
    let bytes = tools::read_base64(rest).ok_or_else(no_run)?;
    let mut rest = &*bytes;
    let said = match Sent::read(&mut rest).map(Sent::into_value) {
        Some(Value::Record(said)) if rest.is_empty() => said,
        _ => return Err(no_run()),
    };
    let (Some(Value::Record(written)), Some(Value::Duration(time))) =
        (said.get_str("run"), said.get_str("time"))
    else {
        return Err(no_run());
    };
    let run = held.loaded.resume(written);
    let run = run.map_err(|why| Failure::new(FailureCode::Refused, why.message()))?;
    let need = match run.waits() {
        Some(Waiting::Call {
            id, action, args, ..
        }) => Need {
            named: args.clone(),
            ..Need::of(is::NEEDS_CALL, id)
        }
        .with(action.clone(), in_order(&held.host, &action, &args)),
        Some(Waiting::Time { id, .. }) => Need {
            time: time.0,
            ..Need::of(is::NEEDS_WAIT, id)
        },
        Some(Waiting::Until { id, limit, .. }) => Need {
            time: limit.0,
            ..Need::of(is::NEEDS_UNTIL, id)
        },
        None => return Err(no_run()),
    };
    let mut running = Running::new(run, held.clone());
    // A run that waits for a call of a deferred step is not put away.
    running.asked.push(Asked {
        id: need.id,
        is: need.is,
        deferred: false,
    });
    (running.need, running.has_begun) = (need, true);
    Ok(running)
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_run_resume(
    file: *const cotl_file,
    saved: *const c_char,
    len: usize,
    run: *mut *mut cotl_run,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a file, a text and places.
    unsafe {
        entry(out, || {
            place(run, "the run")?;
            let held = at(file, "the file")?.held()?;
            Ok(match resumed(held, text(saved, len, "the run")?) {
                Ok(running) => {
                    let is = running.need.is;
                    hand(run, cotl_run(Owned::new("the run", running)));
                    (is, Value::None)
                }
                Err(failure) => fails(&failure),
            })
        })
    }
}
