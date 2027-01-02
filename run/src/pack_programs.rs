//! The programs that do the actions of packs for a run of a script (RFC 0018, "Packs
//! from a program").
//!
//! The file of such a pack names its program. The first use of one of its actions
//! starts it, once in a run at most, and the host speaks with it as a host of rules
//! speaks with its source ([`crate::protocol`]): the program says `hello`, each use is
//! a `call` with a number, and the program says what became of it, in any order. A `for`
//! over a stream of the pack asks it for one element after the other. It
//! ends after the last deferred step, which may still use it.
//!
//! What goes wrong with the program fails the step that uses it. It is not started
//! again: what it held, as an open transaction, would be gone without a word. So
//! every later use fails in the same way.
//!
//! Nothing here waits, but [`end_all`] at the end of the run: the loop of the host
//! waits for the files that are named here with everything else that it waits for.

use std::io;
use std::os::fd::BorrowedFd;
use std::path::{Path, PathBuf};
use std::time::Instant;

use cotl_core::tools;
use cotl_core::{Failure, FailureCode, Fallible, Limits, Pack, Record, Reply, Value};

use crate::asked_streams::{self, AskedStreams, Heard};
use crate::messages::{Message, Messages, Next};
use crate::programs::{Errors, GRACE, How, Input, To};
use crate::protocol::{self, About, HELLO, Judged, Number, Said, Says};
use crate::script::tell;
use crate::started::Started;
use crate::step_files::{Opened, StepFiles};
use crate::sys::{self, Signals};
use crate::tables::HashMap;
use crate::told::{Seldom, one_line};

/// The most bytes that wait for a program which does not read what it is told, while
/// its events are answered: past them an event has no answer. A program that says
/// events without end and reads nothing would fill the memory of the host.
const ANSWERS: usize = 1 << 20;

/// The folder of a file: where a link leads to the file, that of the file itself, as
/// a file that is used has it.
pub(crate) fn folder_of(file: &Path) -> PathBuf {
    let whole = std::fs::canonicalize(file).or_else(|_| std::path::absolute(file));
    let whole = whole.unwrap_or_else(|_| file.to_owned());
    whole.parent().unwrap_or(Path::new("/")).to_owned()
}

/// The command of a pack, with each path in it that begins with `./` or `../` taken
/// from the folder of the pack's file and made whole.
fn command_of(pack: &Pack, folder: &Path) -> Vec<String> {
    let whole = |word: &String| {
        if !word.starts_with("./") && !word.starts_with("../") {
            return word.clone();
        }
        let path = folder.join(word);
        let path = std::path::absolute(&path).unwrap_or(path);
        path.to_string_lossy().into_owned()
    };
    pack.program().into_iter().flatten().map(whole).collect()
}

/// A use of an action that the program was asked for.
#[derive(Clone, Debug)]
struct Called {
    /// The number of what the run asked.
    ask: u32,
    /// The name of the action, by which the pack says what it gives.
    action: Box<str>,
    /// Where the line of the call ends in what the program was told. Until the
    /// `hello` came, the line is held back and ends nowhere.
    upto: u64,
}

/// What the program is to be told once its `hello` has come: whether the bytes in it go as
/// they are is known then.
#[derive(Debug)]
enum Held {
    /// A call, with its arguments.
    Call(i64, Record),
    /// A stream that is opened, with its arguments.
    Open(i64, Vec<Value>),
    /// The next element of one.
    Next(i64),
    /// One that is not needed any more.
    Close(i64),
}

/// The program of a pack, for one run.
#[derive(Debug)]
pub(crate) struct PackProgram {
    pack: Pack,
    command: Vec<String>,
    /// The program, once the first use has started it.
    program: Option<Started>,
    /// What the host says to it, for as long as it can be told.
    says: Option<Says>,
    /// Until when its `hello` may come, while it has not.
    hello_by: Option<Instant>,
    /// What is said once the `hello` has come, in its order.
    held: Vec<Held>,
    /// What the program writes, as messages.
    messages: Messages,
    /// Whether both said that bytes go behind a line as they are.
    bytes: bool,
    /// The calls that the run waits for, by the numbers that the program was told.
    calls: HashMap<i64, Called>,
    /// How many calls there were.
    called: i64,
    /// The streams that the run goes through. Who waits for an element of one is the number
    /// of what the run asked.
    streams: AskedStreams<u32>,
    /// Why the program does nothing more in this run.
    over: Option<Box<Failure>>,
    /// What was said of its lines that were passed over.
    said: Seldom,
    /// At the end of the run: when TERM is sent to what still runs, and when it was.
    term_at: Option<Instant>,
    sent: Option<Instant>,
}

impl PackProgram {
    /// The program of a pack whose file is at a path. Nothing is started.
    pub(crate) fn new(pack: &Pack, file: &Path) -> Self {
        Self {
            command: command_of(pack, &folder_of(file)),
            pack: pack.clone(),
            program: None,
            says: None,
            hello_by: None,
            held: Vec::new(),
            messages: Messages::default(),
            bytes: false,
            calls: HashMap::default(),
            called: 0,
            streams: AskedStreams::default(),
            over: None,
            said: Seldom::default(),
            term_at: None,
            sent: None,
        }
    }

    /// The name of its pack.
    pub(crate) fn pack(&self) -> &str {
        self.pack.name()
    }

    /// Asks the program for a use of an action, which the run knows by a number, and
    /// starts the program where this is the first use. What the program says of it
    /// comes with [`Self::turn`]. A failure is the use's: the program was not asked.
    pub(crate) fn ask(
        &mut self,
        id: u32,
        action: &str,
        args: &Record,
        limits: Limits,
        folder: &Path,
    ) -> Fallible<()> {
        self.is_there(limits, folder)?;
        self.called += 1;
        let mut call = Called {
            ask: id,
            action: action.into(),
            upto: u64::MAX,
        };
        if self.hello_by.is_some() {
            self.held.push(Held::Call(self.called, args.clone()));
        } else {
            let line = self.line_of(self.called, action, args, limits)?;
            if !self.tell(&line) {
                return Err(self.reads_no_more());
            }
            call.upto = self.says.as_ref().map_or(0, Says::said);
        }
        self.calls.insert(self.called, call);
        Ok(())
    }

    /// Starts the program where this is the first use of it. A failure is why it does nothing
    /// more in this run.
    fn is_there(&mut self, limits: Limits, folder: &Path) -> Fallible<()> {
        if self.program.is_none()
            && self.over.is_none()
            && let Err(failure) = self.start(limits, folder)
        {
            self.over = Some(failure);
        }
        self.over.clone().map_or(Ok(()), Err)
    }

    /// Opens a stream of the pack, and starts the program where this is the first use of it.
    /// What is given is the number by which the program knows the stream.
    pub(crate) fn open(
        &mut self,
        fact: &str,
        args: &[Value],
        limits: Limits,
        folder: &Path,
    ) -> Fallible<i64> {
        self.is_there(limits, folder)?;
        let stream = self.streams.opens(fact);
        if self.hello_by.is_some() {
            self.held.push(Held::Open(stream, args.to_vec()));
            return Ok(stream);
        }
        let line = self.open_line(stream, fact, args, limits);
        let told = line.and_then(|line| match self.tell(&line) {
            true => Ok(stream),
            false => Err(self.reads_no_more()),
        });
        if told.is_err() {
            self.streams.closes(stream);
        }
        told
    }

    /// The line that opens a stream, and the bytes behind it.
    fn open_line(
        &self,
        stream: i64,
        fact: &str,
        args: &[Value],
        limits: Limits,
    ) -> Fallible<Vec<u8>> {
        let of = (
            fact,
            tools::fact_of(&self.pack, fact).and_then(|(params, _)| params),
        );
        protocol::open(stream, of, args, None, self.bytes, limits)
    }

    /// Asks the program for the next element of a stream, which the run knows by a number. It
    /// comes with [`Self::turn`], unless it is known here how the stream ended.
    pub(crate) fn next(&mut self, id: u32, stream: i64, limits: Limits) -> Option<Reply> {
        if let Some(ended) = self.streams.has_ended(stream) {
            return Some(ended);
        }
        if let Some(over) = &self.over {
            return Some(Reply::Failed(over.clone()));
        }
        if self.hello_by.is_some() {
            self.streams.waits(stream, id, u64::MAX);
            self.held.push(Held::Next(stream));
            return None;
        }
        let failure = match protocol::next(stream, limits) {
            Ok(line) if self.tell(&line) => {
                let upto = self.says.as_ref().map_or(0, Says::said);
                self.streams.waits(stream, id, upto);
                return None;
            }
            Ok(_) => self.reads_no_more(),
            Err(failure) => failure,
        };
        self.streams.closes(stream);
        Some(Reply::Failed(failure))
    }

    /// The run goes through a stream no further, and the program is told so, unless the
    /// stream has ended.
    pub(crate) fn close(&mut self, stream: i64, limits: Limits) {
        if !self.streams.closes(stream) || self.over.is_some() {
            return;
        }
        if self.hello_by.is_some() {
            self.held.push(Held::Close(stream));
        } else if let Ok(line) = protocol::close(stream, limits) {
            self.tell(&line);
        }
    }

    /// The line that asks the program for a use, and the bytes behind it.
    fn line_of(
        &self,
        number: i64,
        action: &str,
        args: &Record,
        limits: Limits,
    ) -> Fallible<Vec<u8>> {
        let of = (action, self.pack.params(action));
        protocol::call(number, of, args, None, self.bytes, limits)
    }

    /// Starts the program, as `proc.start` starts one, with a pipe to its input and
    /// one from its output.
    fn start(&mut self, limits: Limits, folder: &Path) -> Fallible<()> {
        let (reader, says) = io::pipe()
            .and_then(|(reader, writer)| Ok((reader, Says::new(writer, u64::MAX)?)))
            .map_err(|error| self.refused(&format!("a pipe to it cannot be made: {error}")))?;
        let how = How {
            commands: vec![self.command.clone()],
            folder: folder.to_owned(),
            env: Vec::new(),
            inherit_env: true,
            input: Input::From(reader),
            output: To::Take,
            replaces: false,
            errors: Errors::Show,
            files: StepFiles::default(),
            mask: None,
        };
        let started = Started::start(&how, Opened::default(), false, limits.text);
        let started = started.map_err(|mut failure| {
            failure.message = format!("the pack `{}`: {}", self.pack(), failure.message);
            failure
        })?;
        self.program = Some(started);
        self.says = Some(says);
        self.hello_by = Some(Instant::now() + HELLO);
        Ok(())
    }

    fn refused(&self, why: &str) -> Box<Failure> {
        let message = format!("the program of the pack `{}`: {why}", self.pack());
        Failure::new(FailureCode::Refused, message)
    }

    fn reads_no_more(&self) -> Box<Failure> {
        self.refused("it has closed its input, and can be told no call")
    }

    /// Says a line to the program. Whether it was taken: not where the program has
    /// closed its input.
    fn tell(&mut self, line: &[u8]) -> bool {
        self.says.as_mut().is_some_and(|says| says.say(line))
    }

    /// Does what can be done without a wait: writes what the program takes now, and
    /// reads the lines that came. What is given is the answer to each use of which the
    /// program said what became of it, and to each that it can say nothing of any more.
    pub(crate) fn turn(&mut self, now: Instant, limits: Limits) -> Vec<(u32, Reply)> {
        let mut answers = Vec::new();
        if self.program.is_none() || self.over.is_some() {
            return answers;
        }
        if let Some(says) = &mut self.says {
            says.write();
        }
        if let Some(program) = &mut self.program {
            program.ends_with_its_program();
        }
        while self.over.is_none() {
            let messages = &mut self.messages;
            let next = self.program.as_mut();
            let Some(next) = next.and_then(|program| program.message(messages, limits)) else {
                break;
            };
            match next {
                Next::Message(message) if self.hello_by.is_some() => {
                    match protocol::greeting(message, &self.pack, limits) {
                        Ok(bytes) => self.greeted(bytes, limits, &mut answers),
                        Err(why) => self.gone(&why, &mut answers),
                    }
                }
                Next::Message(message) => self.heard(message, now, limits, &mut answers),
                Next::Lost { failure, .. } if self.hello_by.is_some() => {
                    let why = format!("its first line is no `hello`: {}", failure.message);
                    self.gone(&why, &mut answers);
                }
                // A line that is longer than a text may be, or that is no text: what
                // became of the call that its beginning names. Where that names none,
                // it may be about any of the calls.
                Next::Lost { head, failure } => {
                    let about = protocol::about(&head, limits);
                    let lost: Vec<u32> = match about {
                        About::Number(Number::Call(call)) => {
                            let call = self.calls.remove(&call);
                            call.into_iter().map(|call| call.ask).collect()
                        }
                        About::Number(Number::Stream(stream)) => match self.streams.heard(stream) {
                            Heard::For(ask, _) => {
                                self.close(stream, limits);
                                vec![ask]
                            }
                            _ => Vec::new(),
                        },
                        About::Any => {
                            let calls = self.calls.drain().map(|(_, call)| call.ask);
                            let mut lost: Vec<u32> = calls.collect();
                            lost.extend(self.loses_streams(|_| true, limits));
                            lost
                        }
                        About::Nothing => Vec::new(),
                    };
                    if lost.is_empty() {
                        self.passes_over("line", &failure.message, now);
                        continue;
                    }
                    let of = format!("the program of the pack `{}`", self.pack());
                    let failure = protocol::lost(&of, &failure);
                    let failed = |ask| (ask, Reply::Failed(failure.clone()));
                    answers.extend(lost.into_iter().map(failed));
                }
                // What stands behind that line would be taken for what the program says.
                Next::Astray(why) => {
                    self.gone(&format!("{}: {why}", protocol::ASTRAY), &mut answers);
                }
                Next::Ended { .. } if self.hello_by.is_some() => {
                    self.gone("its output ended before its `hello`", &mut answers);
                }
                Next::Ended { .. } => self.gone(
                    "its output has ended, and it can say no more of a call or of a stream",
                    &mut answers,
                ),
            }
        }
        if self.hello_by.is_some_and(|by| by <= now) {
            let why = format!("no `hello` came within {} s", HELLO.as_secs());
            self.gone(&why, &mut answers);
        }
        self.fail_what_was_not_told(&mut answers);
        answers
    }

    /// The `hello` came: the program is told that no rule watches for its events, as
    /// one that was made for `cotl serve` waits for that line, and then the calls that
    /// were held back. With `bytes` both can have bytes behind a line from here on.
    fn greeted(&mut self, bytes: bool, limits: Limits, answers: &mut Vec<(u32, Reply)>) {
        self.hello_by = None;
        self.bytes = bytes;
        if bytes && let Some(program) = &mut self.program {
            program.agree(&mut self.messages);
        }
        if let Ok(line) = protocol::watches(std::iter::empty(), bytes, limits) {
            self.tell(&line);
        }
        for held in std::mem::take(&mut self.held) {
            let (number, args) = match held {
                Held::Call(number, args) => (number, args),
                of_stream => {
                    self.says_of_a_stream(of_stream, limits, answers);
                    continue;
                }
            };
            let Some(call) = self.calls.get(&number) else {
                continue;
            };
            let line = match self.line_of(number, &call.action, &args, limits) {
                Ok(line) => line,
                Err(failure) => {
                    answers.push((call.ask, Reply::Failed(failure)));
                    self.calls.remove(&number);
                    continue;
                }
            };
            // One that cannot be told fails with the others that were not.
            self.tell(&line);
            let upto = self.says.as_ref().map_or(0, Says::said);
            if let Some(call) = self.calls.get_mut(&number) {
                call.upto = upto;
            }
        }
    }

    /// Says what was held back of a stream.
    fn says_of_a_stream(&mut self, held: Held, limits: Limits, answers: &mut Vec<(u32, Reply)>) {
        let (stream, line) = match held {
            Held::Open(stream, args) => {
                let Some(fact) = self.streams.fact(stream) else {
                    return;
                };
                (stream, self.open_line(stream, fact, &args, limits))
            }
            Held::Next(stream) => (stream, protocol::next(stream, limits)),
            Held::Close(stream) => (stream, protocol::close(stream, limits)),
            Held::Call(..) => return,
        };
        match line {
            // One that cannot be told fails with the others that were not.
            Ok(line) => {
                self.tell(&line);
                let upto = self.says.as_ref().map_or(0, Says::said);
                self.streams.was_told(stream, upto);
            }
            Err(failure) => {
                if let Heard::For(ask, _) = self.streams.heard(stream) {
                    answers.push((ask, Reply::Failed(failure)));
                }
                self.streams.closes(stream);
            }
        }
    }

    /// Gives up the streams of which an element is waited for and this holds, by where the
    /// line ends that asked for it, and says so to the program. What is given is who waited.
    fn loses_streams(&mut self, is_lost: impl Fn(u64) -> bool, limits: Limits) -> Vec<u32> {
        let lost = self.streams.lost(is_lost);
        let mut waited = Vec::with_capacity(lost.len());
        for (stream, ask) in lost {
            if let Ok(line) = protocol::close(stream, limits) {
                self.tell(&line);
            }
            waited.push(ask);
        }
        waited
    }

    /// The program does nothing more in this run: each use that waits fails, and each
    /// that comes. It is ended with the run, and reads the end of its input from here
    /// on. What it still writes is let go.
    fn gone(&mut self, why: &str, answers: &mut Vec<(u32, Reply)>) {
        let failure = self.refused(&one_line(why));
        let waited = std::mem::take(&mut self.calls);
        let failed = |call: Called| (call.ask, Reply::Failed(failure.clone()));
        answers.extend(waited.into_values().map(failed));
        let waited = self.streams.lost(|_| true).into_iter();
        answers.extend(waited.map(|(_, ask)| (ask, Reply::Failed(failure.clone()))));
        self.over = Some(failure);
        self.hello_by = None;
        self.held.clear();
        self.says = None;
        self.term_at = Some(Instant::now() + GRACE);
        if let Some(program) = &mut self.program {
            program.drop_written();
        }
    }

    /// The program closed its input: a call whose line it had not taken as a whole
    /// never came to it, and fails, and so does a stream that it was not asked for. One that
    /// it took is waited for.
    fn fail_what_was_not_told(&mut self, answers: &mut Vec<(u32, Reply)>) {
        let Some(says) = &self.says else {
            return;
        };
        if says.is_open() || self.calls.is_empty() && !self.streams.is_waited_for() {
            return;
        }
        let taken = says.taken();
        for (_, ask) in self.streams.lost(|upto| upto > taken) {
            answers.push((ask, Reply::Failed(self.reads_no_more())));
        }
        let lost: Vec<i64> = self
            .calls
            .iter()
            .filter(|(_, call)| call.upto > taken)
            .map(|(number, _)| *number)
            .collect();
        for number in lost {
            if let Some(call) = self.calls.remove(&number) {
                answers.push((call.ask, Reply::Failed(self.reads_no_more())));
            }
        }
    }

    /// A message of the program after its `hello`.
    fn heard(
        &mut self,
        message: Message,
        now: Instant,
        limits: Limits,
        answers: &mut Vec<(u32, Reply)>,
    ) {
        match protocol::said(message, limits) {
            Ok(Said::Done {
                call,
                gives,
                pieces,
            }) => {
                // A time and bytes come as their text, and are that by what the pack says.
                let called = self.calls.get(&call);
                let schema = called.and_then(|called| self.pack.gives(&called.action));
                let gives = protocol::came(schema, gives, pieces.as_deref());
                let reply = gives.map_or_else(Reply::Failed, Reply::Gave);
                self.call_is_over(call, reply, now, answers);
            }
            Ok(Said::Failed { call, failure }) => {
                self.call_is_over(call, Reply::Failed(failure), now, answers);
            }
            Ok(Said::Element {
                stream,
                gives,
                pieces,
            }) => match self.streams.heard(stream) {
                Heard::For(ask, fact) => {
                    let of = tools::fact_of(&self.pack, &fact).map(|(_, gives)| gives);
                    let element = protocol::element(&fact, of, gives, pieces.as_deref());
                    if element.is_err() {
                        self.close(stream, limits);
                    }
                    answers.push((ask, element.map_or_else(Reply::Failed, Reply::Gave)));
                }
                heard => self.is_for_nobody(&heard, now),
            },
            Ok(Said::NoMore { stream, failure }) => {
                match self.streams.ends(stream, asked_streams::end(failure)) {
                    (Heard::For(ask, _), Some(how)) => answers.push((ask, how)),
                    (Heard::Unasked, _) => {}
                    (heard, _) => self.is_for_nobody(&heard, now),
                }
            }
            Ok(Said::Event(event)) => {
                self.passes_over("event", "a script takes no events", now);
                self.answer_nothing(event.id.as_ref(), limits);
            }
            // Each event had its answer at once.
            Ok(Said::Cancel { .. }) => {}
            Ok(Said::Hello { .. }) => {
                self.passes_over("hello", "a `hello` is its first line alone", now);
            }
            Err(passed) => {
                if let Some(number) = passed.of_number {
                    // What became of the call, or the element, is more than a value may be
                    // here.
                    let failure = Failure::new(
                        FailureCode::Limit,
                        format!("the program of the pack `{}`: {}", self.pack(), passed.why),
                    );
                    match number {
                        Number::Call(call) => {
                            self.call_is_over(call, Reply::Failed(failure), now, answers);
                        }
                        Number::Stream(stream) => match self.streams.heard(stream) {
                            Heard::For(ask, _) => {
                                self.close(stream, limits);
                                answers.push((ask, Reply::Failed(failure)));
                            }
                            heard => self.is_for_nobody(&heard, now),
                        },
                    }
                    return;
                }
                self.passes_over(passed.of, &passed.why, now);
                self.answer_nothing(passed.event.as_ref().map(|(id, _)| id), limits);
            }
        }
    }

    /// The program said something of a stream for which nobody waits. The end of a stream and
    /// what the program says of it may cross on their way, so nothing is told of that.
    fn is_for_nobody(&mut self, heard: &Heard<u32>, now: Instant) {
        if let Some(why) = heard.why_it_is_passed_over() {
            self.passes_over("stream", why, now);
        }
    }

    /// The program said what became of a call. One that no use waits for is passed
    /// over: its step was given up, or the program said it before.
    fn call_is_over(
        &mut self,
        call: i64,
        reply: Reply,
        now: Instant,
        answers: &mut Vec<(u32, Reply)>,
    ) {
        match self.calls.remove(&call) {
            Some(waited) => answers.push((waited.ask, reply)),
            None if (1..=self.called).contains(&call) => {}
            None => {
                let why = "it says what became of a call that the host did not make";
                self.passes_over("call", why, now);
            }
        }
    }

    /// Answers an event with nothing, where the program calls it something: a program
    /// that waits for an answer goes on.
    fn answer_nothing(&mut self, event: Option<&Value>, limits: Limits) {
        let Some(id) = event else {
            return;
        };
        let waits = self.says.as_ref().map_or(0, Says::waits);
        if waits < ANSWERS
            && let Ok(line) = protocol::answer(id, None, Judged::Refused, &[], limits)
        {
            self.tell(&line);
        }
    }

    /// Says that a line of the program is passed over, and why: once in a while.
    fn passes_over(&mut self, of: &str, why: &str, now: Instant) {
        if self.said.is_new(of.to_owned(), now) {
            tell(&format!(
                "cotl run: a line of the program of the pack `{}` is passed over: {}",
                self.pack(),
                one_line(why)
            ));
        }
    }

    /// When the loop looks at it again at the latest: when its `hello` is late.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.hello_by
    }

    /// The output of the program, where there may be more of it.
    pub(crate) fn reads(&self) -> Option<BorrowedFd<'_>> {
        self.program.as_ref()?.reads()
    }

    /// Takes what the program has written, once its output can be read.
    pub(crate) fn read(&mut self) {
        if let Some(program) = &mut self.program {
            program.read();
        }
    }

    /// The input of the program, where it has not taken yet all that it was told.
    pub(crate) fn writes(&self) -> Option<BorrowedFd<'_>> {
        self.says.as_ref()?.waiting()
    }

    /// The run has ended: the program has a while from here to end by the end of its
    /// input, unless it has it already. What it writes on its way out is let go, so
    /// that it is not held by a pipe that nothing reads.
    fn begins_to_end(&mut self) {
        self.term_at.get_or_insert_with(|| Instant::now() + GRACE);
        self.hello_by = None;
        self.calls.clear();
        self.streams.clear();
        self.held.clear();
        if let Some(program) = &mut self.program {
            program.drop_written();
        }
    }

    /// Whether nothing of the program is left by now. What it has not taken yet of
    /// what it was told is written while it reads, and then its input is closed: when
    /// TERM is sent at the latest. What still runs a while after TERM is sent KILL,
    /// and at once with `hurry`.
    fn has_gone(&mut self, now: Instant, hurry: bool) -> bool {
        let Some(program) = &mut self.program else {
            return true;
        };
        program.look();
        let is_time = hurry || self.term_at.is_none_or(|at| now >= at) || program.has_ended();
        if let Some(says) = &mut self.says {
            says.write();
            if says.waiting().is_none() || is_time {
                self.says = None;
            }
        }
        if self.sent.is_none() && is_time {
            self.sent = Some(now);
            if program.leave() {
                return true;
            }
        }
        self.sent
            .is_some_and(|since| program.has_left(hurry || now >= since + GRACE))
    }
}

/// Lets the programs know that the run has ended, before anything else is ended: the
/// while that each has runs from here.
pub(crate) fn begin_to_end(programs: &mut [PackProgram]) {
    for program in programs {
        program.begins_to_end();
    }
}

/// Ends the programs, side by side, and waits until nothing is left of them. With
/// `hurry`, and once a signal comes that would end a run, KILL is sent at once.
pub(crate) fn end_all(programs: &mut Vec<PackProgram>, signals: &Signals, mut hurry: bool) {
    loop {
        let now = Instant::now();
        programs.retain_mut(|program| !program.has_gone(now, hurry));
        if programs.is_empty() {
            return;
        }
        // The end of a program wakes the wait through the signals. The end of something
        // else in its group does not, so it is looked at again after a short while.
        let millis = Started::LOOK.as_micros().div_ceil(1000) as u64;
        let mut waited = vec![signals.fd()];
        let mut readers = Vec::new();
        for (at, program) in programs.iter().enumerate() {
            if let Some(file) = program.reads() {
                waited.push(file);
                readers.push(at);
            }
        }
        let writes: Vec<BorrowedFd<'_>> = programs.iter().filter_map(PackProgram::writes).collect();
        let ready = sys::wait_for(&waited, &writes, Some(millis));
        for (reader, ready) in readers.into_iter().zip(&ready[1..]) {
            if *ready {
                programs[reader].read();
            }
        }
        hurry |= signals.came().iter().any(|taken| taken.ends);
    }
}
