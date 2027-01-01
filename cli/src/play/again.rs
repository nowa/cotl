//! The play of a recording to the rules with which it was made (RFC 0019, "Recording").
//!
//! The rules are told what they were told, in the order of the lines, and nothing by the
//! play itself: no time comes but that of a line. Whatever they ask for then has to be what
//! the next line has. What was read while they worked something through stands before the
//! line of that; what stands behind a call and has its moment was read after it.

use std::collections::BTreeMap;
use std::rc::Rc;

use cotl_core::Origin;
use cotl_core::tools::sha256;
use cotl_rules::{End, Output, State};

use super::row::{Made as MadeThen, Numbered, OfFile, Recording, Step, What};
use super::{Calling, Play, Streaming, Written, text};
use cotl_core::{Record, Value};

/// How a recording goes that is played as it was.
#[derive(Default)]
pub(super) struct Again {
    /// Why it does not go as it was: the line, and what is another.
    differs: Option<(u32, String)>,
    /// Whether nothing more is known: the recording ended before the host did.
    is_over: bool,
    /// Whether the host was asked to end while its rules had more to say. A signal that
    /// comes while they compute ends them at a place that no line has.
    is_cut_short: bool,
    /// Before which line every one is of this moment or tells the rules nothing.
    later: usize,
}

/// A use of an action that the rules ask for.
pub(super) struct Made {
    pub(super) number: u64,
    pub(super) run: u64,
    pub(super) action: std::sync::Arc<str>,
    pub(super) args: Record,
    pub(super) at: Origin,
    pub(super) deferred: bool,
}

/// Whether a call is the one of a line.
fn is_it(then: &MadeThen, action: &str, args: &Record) -> bool {
    let value = |args: &Record| Value::Record(args.clone());
    then.action == action && cotl_run::alike(&value(&then.args), &value(args))
}

impl<'a> Play<'a> {
    /// Plays a recording as it was, to its end. Whether it went as it was.
    pub(super) fn plays_again(&mut self) -> Written<bool> {
        // The first line says what the recording is.
        self.next = 1;
        self.knows()?;
        self.works_again()?;
        while !self.stops() {
            if self.next >= self.row.steps.len() {
                break;
            }
            self.is_told()?;
        }
        if self.is_unread() {
            return Ok(true);
        }
        let differs = self.again.as_mut().and_then(|again| again.differs.take());
        if let Some((line, why)) = differs {
            if self.json {
                let said = [("events_line", line.to_string()), ("message", text(&why))];
                self.object("replay_differs", &said);
            } else {
                self.line(&format!("line {line}: replay_differs: {why}"));
            }
            return Ok(false);
        }
        self.closes()?;
        Ok(true)
    }

    fn stops(&self) -> bool {
        let again = self.again.as_ref();
        self.is_unread() || again.is_none_or(|again| again.is_over || again.differs.is_some())
    }

    /// The rules do something else than the next line has.
    fn differs(&mut self, why: String) {
        let line = self.row.steps.get(self.next).map_or(0, |step| step.line);
        if let Some(again) = &mut self.again {
            if again.is_cut_short {
                again.is_over = true;
            } else {
                again.differs.get_or_insert((line, why));
            }
        }
    }

    /// What the next line says, where it is of this moment.
    fn next_of_now(&self) -> Option<&What> {
        let step = self.row.steps.get(self.next)?;
        (step.at <= self.now).then_some(&step.what)
    }

    /// What the next line says, for a person.
    fn next_said(&self) -> String {
        let row = self.row;
        let Some(step) = row.steps.get(self.next) else {
            return "nothing".to_owned();
        };
        match &step.what {
            What::Numbered(Numbered::Call(of)) => {
                let then = &row.calls[*of];
                let call = self
                    .host
                    .written_most(&then.action, &then.args, cotl_run::WRITTEN);
                format!("the call {}", call.unwrap_or_else(|| then.action.clone()))
            }
            What::Numbered(Numbered::Stream(of)) => {
                format!("a stream of {}", row.streams[*of].fact)
            }
            What::Numbered(Numbered::GivenUp(of)) => {
                format!("the end of the wait for {}", row.calls[*of].action)
            }
            _ => "something that the host was told later".to_owned(),
        }
    }

    /// Whether the recording has no line for what the rules ask for: it ended there.
    fn is_past_the_end(&mut self) -> bool {
        let next = self.row.steps.get(self.next).map(|step| &step.what);
        let is_past = matches!(next, None | Some(What::Over(_)));
        if is_past && let Some(again) = &mut self.again {
            again.is_over = true;
        }
        is_past
    }

    /// Takes the lines that say what the rules read from here on, or read before the next
    /// line, without telling them anything.
    fn knows(&mut self) -> Written {
        let row = self.row;
        while let Some(step) = row.steps.get(self.next) {
            if !step.is_known() || step.at > self.now {
                break;
            }
            self.next += 1;
            self.counts(step)?;
        }
        Ok(())
    }

    /// The first line of a later moment that tells the rules something. The time only goes
    /// on, so what was passed over for one line is passed over for all that follow it.
    fn next_of_later(&mut self) -> Option<&'a Step> {
        let row = self.row;
        let again = self.again.as_mut()?;
        again.later = again.later.max(self.next);
        while let Some(step) = row.steps.get(again.later) {
            if step.at > self.now && !step.is_known() {
                return Some(step);
            }
            again.later += 1;
        }
        None
    }

    /// Does what the rules say until they say nothing more, or as much as the host took from
    /// them before it told them the next thing.
    fn works_again(&mut self) -> Written {
        let next = self.next_of_later();
        let most = next.and_then(|step| step.after);
        let ends = next.is_some_and(|step| matches!(step.what, What::End(_)));
        let mut heard = 0;
        while !self.stops() && most.is_none_or(|most| heard < most) {
            let Some(output) = self.rules.next_output(&mut self.world) else {
                break;
            };
            // The host did not ask for this one.
            heard += usize::from(!matches!(output, Output::NotSetOff { .. }));
            self.does(output)?;
            self.tells_what_was_missed()?;
        }
        self.tells_what_was_missed()?;
        if ends
            && most.is_some_and(|most| heard >= most)
            && let Some(again) = &mut self.again
        {
            again.is_cut_short = true;
        }
        Ok(())
    }

    /// Tells the rules what the next line says, with what was read by them before it.
    fn is_told(&mut self) -> Written {
        let row = self.row;
        let Some(step) = row.steps.get(self.next) else {
            return Ok(());
        };
        self.is_at(step.at);
        self.knows()?;
        let Some(step) = row.steps.get(self.next).filter(|of| of.at == step.at) else {
            // What was read, and the host was ended before it wrote for what.
            return Ok(());
        };
        match &step.what {
            What::Over(_) => {
                if let Some(again) = &mut self.again {
                    again.is_over = true;
                }
                return Ok(());
            }
            What::Numbered(Numbered::Ended { call, holds }) => {
                let at = self.calls.iter().position(|of| of.of == Some(*call));
                let Some(at) = at else {
                    self.differs(format!(
                        "it ends a call of {} that the rules do not wait for",
                        row.calls[*call].action
                    ));
                    return Ok(());
                };
                let Calling { number, run, .. } = self.calls.remove(at);
                self.next += 1;
                self.ends_again(number, run, *call, *holds);
            }
            What::Numbered(Numbered::Came { stream, at }) => {
                let of = self.streams.iter_mut().find(|of| of.of == Some(*stream));
                let Some(number) = of.and_then(|of| of.awaited.take()) else {
                    self.differs(format!(
                        "it has an element of {} that the rules do not wait for",
                        row.streams[*stream].fact
                    ));
                    return Ok(());
                };
                self.next += 1;
                let next = row.streams[*stream].came[*at].1.clone();
                self.rules.next_element(number, next, self.time());
            }
            What::Numbered(_) => {
                self.differs(format!(
                    "it has {}, and the rules do not ask for that",
                    self.next_said()
                ));
                return Ok(());
            }
            _ => {
                self.next += 1;
                self.counts(step)?;
            }
        }
        self.is_set = false;
        if let What::End(End::AtOnce) = step.what {
            // The host did not look any more at what became of its runs.
            if let Some(again) = &mut self.again {
                again.is_over = true;
            }
            while let Some(output) = self.rules.next_output(&mut self.world) {
                self.does(output)?;
            }
            return Ok(());
        }
        self.works_again()
    }

    /// A call ended with what the line says of it.
    fn ends_again(&mut self, number: u64, run: u64, call: usize, holds: bool) {
        let how = match &self.row.calls[call].became {
            super::Became::Ended(outcome) => outcome.how.clone(),
            _ => Ok(Value::None),
        };
        self.rules.holds(run, holds);
        self.rules.call_ended(number, how, self.time());
    }

    /// The rules use an action, which the next line has to have. What was there at once
    /// stands in the line behind it, of the same moment.
    pub(super) fn calls_again(&mut self, made: Made) -> Written {
        let row = self.row;
        if self.is_past_the_end() {
            return self.tells_of_a_call(&made, Some(self.now), false);
        }
        let of = match self.next_of_now() {
            Some(What::Numbered(Numbered::Call(of)))
                if is_it(&row.calls[*of], &made.action, &made.args) =>
            {
                *of
            }
            _ => {
                let call = self
                    .host
                    .written_most(&made.action, &made.args, cotl_run::WRITTEN);
                let call = call.unwrap_or_else(|| made.action.to_string());
                self.differs(format!(
                    "the rules make the call {call} here, and the recording has {}",
                    self.next_said()
                ));
                return Ok(());
            }
        };
        self.next += 1;
        self.tells_of_a_call(&made, Some(self.now), false)?;
        let Made {
            number,
            run,
            action,
            args,
            at,
            ..
        } = made;
        if let Some(What::Numbered(Numbered::Ended { call, holds })) = self.next_of_now()
            && *call == of
        {
            let holds = *holds;
            self.next += 1;
            self.knows()?;
            self.ends_again(number, run, of, holds);
            return Ok(());
        }
        self.calls.push(Calling {
            number,
            run,
            action,
            args,
            at,
            ends: None,
            how: Ok(Value::None),
            waits_for_a_line: false,
            of: Some(of),
        });
        self.knows()
    }

    /// A run waits for a call no longer, which the next line has to have.
    pub(super) fn is_given_up_again(&mut self, call: usize) {
        if self.is_past_the_end() {
            return;
        }
        match self.next_of_now() {
            Some(What::Numbered(Numbered::GivenUp(of))) if *of == call => self.next += 1,
            _ => self.differs(format!(
                "the rules wait for {} no longer, and the recording has {}",
                self.row.calls[call].action,
                self.next_said()
            )),
        }
    }

    /// The rules open a stream, which the next line has to have.
    pub(super) fn opens_again(
        &mut self,
        number: u64,
        fact: String,
        args: Vec<Value>,
    ) -> Written<Streaming> {
        let mut of = None;
        if !self.is_past_the_end() {
            let list = |args: &[Value]| Value::list(args.to_vec());
            match self.next_of_now() {
                Some(What::Numbered(Numbered::Stream(stream)))
                    if self.row.streams[*stream].fact == fact
                        && cotl_run::alike(
                            &list(&self.row.streams[*stream].args),
                            &list(&args),
                        ) =>
                {
                    of = Some(*stream);
                    self.next += 1;
                    self.knows()?;
                }
                _ => self.differs(format!(
                    "the rules open a stream of {fact} here, and the recording has {}",
                    self.next_said()
                )),
            }
        }
        Ok(Streaming {
            number,
            fact,
            args,
            ready: Default::default(),
            later: Default::default(),
            awaited: None,
            by_lines: false,
            of,
        })
    }

    /// The rules ask for the next element of a stream: one that was there at once stands in
    /// the next line, of the same moment.
    pub(super) fn asks_again(&mut self, number: u64, stream: u64) -> Written {
        let Some(at) = self.streams.iter().position(|of| of.number == stream) else {
            return Ok(());
        };
        let of = self.streams[at].of;
        if let Some(What::Numbered(Numbered::Came { stream, at })) = self.next_of_now()
            && Some(*stream) == of
        {
            let next = self.row.streams[*stream].came[*at].1.clone();
            self.next += 1;
            self.knows()?;
            self.rules.next_element(number, next, self.time());
        } else {
            self.streams[at].awaited = Some(number);
        }
        Ok(())
    }
}

/// The files with which a recording is played: the role of each, the way to it from the
/// folder of the first file of rules, its whole name, and the hash of its text.
pub(super) struct Had(Vec<OfFile>);

impl Had {
    /// The files of the rules, those that they use, and those of the place and the packs:
    /// each by its whole name, with its text.
    pub(super) fn of(
        rules: &[(&str, &str)],
        used: &[(String, String)],
        host: &[(&'static str, String, Rc<str>)],
    ) -> Self {
        let first = rules.first().map_or("", |(known, _)| known);
        let of = |role: &str, known: &str, text: &str| OfFile {
            role: role.to_owned(),
            path: cotl_run::path_from(first, known),
            sha256: sha256(text.as_bytes()),
            absolute: known.to_owned(),
        };
        let rules = rules.iter().map(|(known, text)| of("named", known, text));
        let used = used.iter().map(|(known, text)| of("used", known, text));
        let host = host.iter().map(|(role, known, text)| of(role, known, text));
        Self(rules.chain(used).chain(host).collect())
    }

    /// The file that one of the recording is now: the one at the same place from the first,
    /// or else the one with the same text.
    fn now(&self, then: &OfFile) -> Option<&OfFile> {
        let mut own = self.0.iter().filter(|of| of.role == then.role);
        let same = own.clone().find(|of| of.path == then.path);
        same.or_else(|| own.find(|of| of.sha256 == then.sha256))
    }

    /// Whether the recording was made by this version of the tool with these files.
    pub(super) fn is_as_it_was(&self, recording: &Recording) -> bool {
        let Some(then) = &recording.files else {
            return false;
        };
        let texts = |files: &[OfFile], of_rules: bool| -> Vec<(String, String)> {
            let files = files.iter().filter(|of| (of.role == "named") == of_rules);
            files
                .map(|of| (of.role.clone(), of.sha256.clone()))
                .collect()
        };
        let sorted = |mut all: Vec<(String, String)>| {
            all.sort();
            all.dedup();
            all
        };
        recording.cotl == env!("CARGO_PKG_VERSION")
            && texts(then, true) == texts(&self.0, true)
            && sorted(texts(then, false)) == sorted(texts(&self.0, false))
    }

    /// The whole name that a file of the rules had when the recording was made, for a file
    /// that is known by this one now.
    pub(super) fn name_then(&self, recording: &Recording, known: &str) -> String {
        let then = recording.files.iter().flatten();
        let mut then = then.filter(|then| self.now(then).is_some_and(|now| now.absolute == known));
        then.next()
            .map_or(known, |then| then.absolute.as_str())
            .to_owned()
    }

    /// The whole name that each file had when the recording was made, by the one that it has
    /// now.
    pub(super) fn names_then(&self, recording: &Recording) -> BTreeMap<String, String> {
        let known = self.0.iter().map(|of| of.absolute.clone());
        known
            .map(|known| (known.clone(), self.name_then(recording, &known)))
            .collect()
    }

    /// What the host kept at the beginning, by the name that each file has now, and with
    /// those names in it.
    pub(super) fn kept(&self, recording: &Recording) -> Vec<(String, State)> {
        let then = recording.files.as_deref().unwrap_or_default();
        let name = |known: &str| {
            let then = then.iter().find(|then| then.absolute == known)?;
            Some(self.now(then)?.absolute.clone())
        };
        let kept = recording.kept.iter().flatten().filter_map(|(file, state)| {
            // Without the files of the recording, what was kept is of the rules in their order.
            let of = match then.get(*file) {
                Some(then) => self.now(then)?,
                None => self.0.get(*file)?,
            };
            Some((of.absolute.clone(), state.clone().renamed(name)))
        });
        kept.collect()
    }
}
