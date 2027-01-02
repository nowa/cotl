//! The loop that serves the connections, on one thread: it waits for the clients and for the
//! host at once, and takes a step with each of which something is there.

use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::net::TcpListener;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cotl_core::{Record, Value};
use cotl_http::server::{Body, Head, Part};

use crate::connection::{Asked, Came, Connection, Request, State};
use crate::host::{Host, Message, TooLong};
use crate::options::Options;
use crate::reply::Answer;
use crate::routes::{Chosen, Routes, Unasked};
use crate::sys::{self, Waits};
use crate::target::Target;

/// The version of the pack. It is raised where something that the pack has means another
/// thing.
const PACK: i64 = 1;
const REQUEST: &str = "http_server.request";
const BYTES: &str = "http_server.bytes";

/// How long the answers that are there may take once the program is to end.
const LAST: Duration = Duration::from_secs(3);
/// How long no connection is taken after the system could not give one.
const RESTS: Duration = Duration::from_millis(100);
/// How many connections are taken before the others have their turn, and how many pieces are
/// read of one.
const TAKEN: usize = 64;
const PIECES: usize = 16;

/// Tells the person, where somebody reads it.
pub(crate) fn tell(text: &str) {
    let _ = writeln!(io::stderr(), "cotl-http-server: {text}");
}

/// Serves until the host ends, or a signal says so, and gives the status of the program.
///
/// The error is why it does not begin, in a sentence.
pub(crate) fn serve(options: Options) -> Result<ExitCode, String> {
    if options.shares_port && !sys::MAY_SHARE {
        return Err("--share-port is for Linux and FreeBSD: this system does not divide the connections of a port between programs".to_owned());
    }
    if io::stdin().is_terminal() {
        return Err(
            "`cotl serve` starts it: cotl serve RULES… -- cotl-http-server ADDRESS:PORT".to_owned(),
        );
    }
    let of_system = |error: io::Error| error.to_string();
    let signals = sys::signals().map_err(of_system)?;
    let mut host = Host::new().map_err(of_system)?;
    let Some(routes) = begins(&mut host, &signals)? else {
        return Ok(ExitCode::SUCCESS);
    };
    // Files for what is no connection: those of the host, of the signals and the listener.
    sys::may_open(options.max_connections as u64 + 16);
    let listener = sys::listen(options.address, options.shares_port);
    let listener = listener
        .map_err(|error| format!("it cannot take connections at {}: {error}", options.address))?;
    // With the port 0 the system has picked one.
    let address = listener.local_addr().map_err(of_system)?;
    tell(&format!("listening on {address}"));
    let serving = Serving {
        options,
        routes,
        host,
        signals,
        listener: Some(listener),
        connections: Vec::new(),
        free: Vec::new(),
        asked: BTreeMap::new(),
        events: 0,
        held: 0,
        rests_until: None,
        has_told: false,
        ends_at: None,
    };
    Ok(match serving.run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tell(&format!("it cannot go on: {error}"));
            ExitCode::FAILURE
        }
    })
}

/// Says who it is to the host, and takes what the rules ask for. Nothing is there where the
/// program is to end before.
fn begins(host: &mut Host, signals: &UnixStream) -> Result<Option<Routes>, String> {
    let of_host = |error: io::Error| format!("the host cannot be heard: {error}");
    let hello = fields([
        ("kind", Value::text("hello")),
        ("protocol", Value::Int(0)),
        ("pack", Value::text("http_server")),
        ("version", Value::Int(PACK)),
        ("bytes", Value::bool(true)),
    ]);
    host.say(&hello, None)
        .map_err(|TooLong| "the host cannot be told who it is")?;
    let mut has_ended = false;
    loop {
        host.send().map_err(of_host)?;
        // Nothing comes behind this line before an event has gone out.
        if let Some(Message { said, .. }) = host.messages().map_err(of_host)?.into_iter().next() {
            return routes(host, &said).map(Some);
        }
        if has_ended {
            return Err("the host has ended before it said what the rules ask for".to_owned());
        }
        let writes = host.waits() > 0;
        let mut files = [
            sys::entry(
                signals.as_raw_fd(),
                Waits {
                    reads: true,
                    ..Waits::default()
                },
            ),
            sys::entry(
                host.reads(),
                Waits {
                    reads: true,
                    ..Waits::default()
                },
            ),
            sys::entry(
                host.writes(),
                Waits {
                    writes,
                    ..Waits::default()
                },
            ),
        ];
        sys::wait(&mut files, None).map_err(of_host)?;
        if files[0].revents != 0 {
            return Ok(None);
        }
        if files[1].revents != 0 {
            has_ended = host.receive().map_err(of_host)?;
        }
    }
}

fn routes(host: &mut Host, said: &Record) -> Result<Routes, String> {
    let watches = match (said.get_str("kind"), said.get_str("watches")) {
        (Some(Value::Text(kind)), Some(Value::List(watches))) if kind.as_str() == "watches" => {
            watches
        }
        _ => return Err("the host does not say what the rules ask for".to_owned()),
    };
    if !said.get_str("bytes").is_some_and(Value::holds) {
        return Err(
            "it needs a `cotl serve` of 0.2.6 or later, which takes bytes as they are".to_owned(),
        );
    }
    host.is_bounded_by(said);
    let watches = watches.iter().filter_map(|watch| {
        let Value::Record(watch) = watch else {
            return None;
        };
        let Some(Value::Int(number)) = watch.get_str("watch") else {
            return None;
        };
        let asked = match watch.get_str("asked") {
            Some(Value::Text(asked)) => Some(asked.as_str()),
            _ => None,
        };
        let is_bytes =
            matches!(watch.get_str("name"), Some(Value::Text(name)) if name.as_str() == BYTES);
        Some((*number, is_bytes, asked))
    });
    Routes::new(watches)
}

/// When a time is over that begins now. It is asked for where the time begins, and not once for a
/// round: to read a long answer of the host may take longer than a client has.
pub(crate) fn from_now(time: Duration) -> Instant {
    Instant::now() + time
}

fn fields<const N: usize>(of: [(&str, Value); N]) -> Record {
    let mut record = Record::default();
    for (name, value) in of {
        record.set(name.into(), value);
    }
    record
}

#[derive(Debug)]
struct Serving {
    options: Options,
    routes: Routes,
    host: Host,
    signals: UnixStream,
    /// Nothing once the program is to end.
    listener: Option<TcpListener>,
    connections: Vec<Option<Connection>>,
    /// The places among them that are free.
    free: Vec<usize>,
    /// Which connection waits for the answer to an event.
    asked: BTreeMap<u64, usize>,
    /// How many events there were.
    events: u64,
    /// How many bytes are held of bodies and answers.
    held: usize,
    /// Until when no connection is taken, since the system could not give one.
    rests_until: Option<Instant>,
    /// Whether the person was told of that.
    has_told: bool,
    /// When the program ends at the latest, once it is to end.
    ends_at: Option<Instant>,
}

impl Serving {
    fn run(mut self) -> io::Result<()> {
        // The files of each wait, and which connection each of them is from the fifth on.
        let (mut files, mut whose) = (Vec::new(), Vec::new());
        loop {
            let now = Instant::now();
            if self
                .ends_at
                .is_some_and(|end| end <= now || self.is_empty())
            {
                return Ok(());
            }
            self.rests_until = self.rests_until.filter(|end| *end > now);
            self.files(&mut files, &mut whose);
            sys::wait(&mut files, self.time(now))?;
            let now = Instant::now();
            self.held = self.holds();
            let is_there = |at: usize| files[at].revents != 0;
            if is_there(0) {
                self.ends();
            }
            if is_there(1) {
                self.hears()?;
            }
            // Where the host takes nothing more, it has ended.
            if is_there(2) && self.host.send().is_err() {
                self.ends();
            }
            for (file, at) in files[4..].iter().zip(&whose) {
                // A client that goes away while it waits for its answer is told of here alone,
                // where nothing more of it is read for now.
                let gone = libc::POLLERR | libc::POLLHUP | sys::END;
                let is_gone = file.revents & gone != 0;
                if file.revents != 0 {
                    self.turn(*at, |_, connection| {
                        !(is_gone && matches!(connection.state, State::Asks(..)))
                    });
                }
            }
            self.looks_at_the_time(now);
            if is_there(3) {
                self.takes();
            }
            // What was said to the host in this round goes out now.
            if self.ends_at.is_none() && self.host.send().is_err() {
                self.ends();
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.free.len() == self.connections.len()
    }

    fn holds(&self) -> usize {
        let connections = self.connections.iter().flatten();
        self.host.waits() + connections.map(Connection::holds).sum::<usize>()
    }

    /// What is waited for: the signals, the host at both ends, the listener, and each
    /// connection.
    fn files(&self, files: &mut Vec<libc::pollfd>, whose: &mut Vec<usize>) {
        files.clear();
        whose.clear();
        let reads = Waits {
            reads: true,
            ..Waits::default()
        };
        let is_open = self.ends_at.is_none();
        // A file of -1 is passed over.
        let host = |file: i32, asks: bool| if is_open && asks { file } else { -1 };
        files.push(sys::entry(self.signals.as_raw_fd(), reads));
        files.push(sys::entry(host(self.host.reads(), true), reads));
        let writes = Waits {
            writes: true,
            ..Waits::default()
        };
        files.push(sys::entry(
            host(self.host.writes(), self.host.waits() > 0),
            writes,
        ));
        let listener = match &self.listener {
            Some(listener) if self.has_room() && self.rests_until.is_none() => listener.as_raw_fd(),
            _ => -1,
        };
        files.push(sys::entry(listener, reads));
        for (at, connection) in self.connections.iter().enumerate() {
            if let Some(connection) = connection {
                files.push(sys::entry(connection.file(), connection.waits()));
                whose.push(at);
            }
        }
    }

    fn has_room(&self) -> bool {
        self.connections.len() - self.free.len() < self.options.max_connections
    }

    /// How long nothing has to be done.
    fn time(&self, now: Instant) -> Option<Duration> {
        let of_connections = self.connections.iter().flatten().map(|one| one.late_at);
        let others = [self.ends_at, self.rests_until].into_iter().flatten();
        let first = of_connections.chain(others).min()?;
        Some(first.saturating_duration_since(now))
    }

    /// Takes the connections that wait.
    fn takes(&mut self) {
        for _ in 0..TAKEN {
            let Some(listener) = self.listener.as_ref().filter(|_| self.has_room()) else {
                return;
            };
            let (socket, from) = match listener.accept() {
                Ok(taken) => taken,
                Err(error) => match error.kind() {
                    io::ErrorKind::WouldBlock => return,
                    // The client did not wait.
                    io::ErrorKind::Interrupted | io::ErrorKind::ConnectionAborted => continue,
                    _ => {
                        self.rests_until = Some(from_now(RESTS));
                        if !self.has_told {
                            tell(&format!("no connection can be taken for now: {error}"));
                            self.has_told = true;
                        }
                        return;
                    }
                },
            };
            let late_at = from_now(self.options.head_within);
            let connection = Connection::new(socket, from, self.options.max_head, late_at);
            let Ok(connection) = connection else {
                continue;
            };
            match self.free.pop() {
                Some(at) => self.connections[at] = Some(connection),
                None => self.connections.push(Some(connection)),
            }
        }
    }

    /// Does something with a connection, and then all that can be done without a wait. What
    /// is done says whether the connection goes on.
    fn turn(&mut self, at: usize, first: impl FnOnce(&mut Self, &mut Connection) -> bool) {
        let Some(mut connection) = self.connections[at].take() else {
            return;
        };
        if first(self, &mut connection) && self.goes_on(at, &mut connection) {
            self.connections[at] = Some(connection);
            return;
        }
        if let State::Asks(event, _) = connection.state {
            self.cancels(event);
        }
        self.free.push(at);
    }

    /// Takes the steps of a connection that need no wait. It gives whether it goes on.
    fn goes_on(&mut self, at: usize, connection: &mut Connection) -> bool {
        let mut pieces = 0..PIECES;
        loop {
            match connection.send() {
                Ok(0) => {}
                // The client takes something, so it has its time again.
                Ok(_) if matches!(connection.state, State::Answers { .. }) => {
                    connection.late_at = from_now(self.options.write_within);
                }
                Ok(_) => {}
                Err(_) => return false,
            }
            let has_to_send = connection.has_to_send();
            match &mut connection.state {
                State::Answers { .. } if has_to_send => return true,
                State::Answers { closes } => {
                    if *closes || self.ends_at.is_some() {
                        if connection.drains().is_err() {
                            return false;
                        }
                        continue;
                    }
                    connection.state = State::Heads;
                    connection.late_at = from_now(self.options.idle);
                }
                State::Heads | State::Body(_) => {
                    match self.reads(at, connection) {
                        Step::Goes => continue,
                        Step::Lacks => {}
                    }
                    // A turn reads so much, and the others have theirs. What is left in the
                    // system is told of again.
                    if pieces.next().is_none() {
                        return true;
                    }
                    match connection.receive() {
                        Came::Some => {}
                        Came::Nothing => return true,
                        // Nobody is there to be answered, or the request has no end.
                        Came::End | Came::Broke => return false,
                    }
                }
                State::Asks(..) => {
                    if !connection.waits().reads {
                        return true;
                    }
                    match connection.receive() {
                        Came::Some => {}
                        Came::Nothing => return true,
                        // The client does not wait for the answer.
                        Came::End | Came::Broke => return false,
                    }
                }
                State::Drains { left } => {
                    let left = *left;
                    if pieces.next().is_none() {
                        return true;
                    }
                    match connection.receive() {
                        Came::Some if connection.ahead().len() < left => {
                            let count = connection.ahead().len();
                            connection.takes(count);
                            connection.state = State::Drains { left: left - count };
                        }
                        Came::Nothing => return true,
                        _ => return false,
                    }
                }
            }
        }
    }

    /// Reads on in what has come of a request.
    fn reads(&mut self, at: usize, connection: &mut Connection) -> Step {
        let was_within = connection.is_within();
        let (most, max_held) = (self.most(), self.options.max_held);
        let held = &mut self.held;
        let next = connection.read(|found, state| match (found, state) {
            (Err(wrong), _) => Next::Refuse(wrong.status()),
            (Ok(Part::More), _) => Next::Lacks,
            (Ok(Part::Head(head)), _) => Next::Head(head),
            (Ok(Part::Body(more)), State::Body(request)) => {
                *held += more.len();
                if request.body.len() + more.len() > most {
                    Next::Refuse(413)
                } else if *held > max_held {
                    Next::Refuse(503)
                } else {
                    request.body.extend_from_slice(more);
                    Next::Goes
                }
            }
            (Ok(Part::End), state @ State::Body(_)) => {
                match std::mem::replace(state, State::Heads) {
                    State::Body(request) => Next::Asks(request),
                    _ => Next::Goes,
                }
            }
            // The end of a request without a body, which was taken with its head.
            (Ok(Part::Body(_) | Part::End), _) => Next::Goes,
        });
        match next {
            Next::Goes => {}
            Next::Lacks => {
                // The time of a head runs from its first byte.
                if !was_within && connection.is_within() {
                    connection.late_at = from_now(self.options.head_within);
                }
                return Step::Lacks;
            }
            Next::Head(head) => self.begins(at, connection, head),
            Next::Asks(request) => self.asks(at, connection, *request),
            Next::Refuse(status) => {
                let is_head = matches!(&connection.state, State::Body(request) if request.head.method == "HEAD");
                self.answers(connection, &Answer::of(status), is_head, true);
            }
        }
        Step::Goes
    }

    /// The most bytes of a body.
    fn most(&self) -> usize {
        let of_host = usize::try_from(self.host.most()).unwrap_or(usize::MAX);
        self.options.max_body.min(of_host)
    }

    /// The head of a request is there: a rule asks for it, or it is answered here.
    fn begins(&mut self, at: usize, connection: &mut Connection, head: Head) {
        let is_head = head.method == "HEAD";
        // Where a body would come, it is not waited for, and nothing is read behind it.
        let closes = !head.stays_open || head.body != Body::None;
        let host = head.headers.iter().find(|header| header.name == "host");
        let host = host.map_or("".into(), |host| String::from_utf8_lossy(&host.value));
        let Some(target) = Target::read(&head.target, &host) else {
            return self.answers(connection, &Answer::of(400), is_head, closes);
        };
        let chosen = self.routes.choose(&head.method, &target);
        let (is_bytes, watches, params) = match chosen {
            Ok(Chosen {
                is_bytes,
                watches,
                params,
            }) => {
                let params = params
                    .into_iter()
                    .map(|(name, text)| (name.to_owned(), text));
                (is_bytes, watches.to_vec(), params.collect())
            }
            Err(why) => {
                let answer = match why {
                    Unasked::Path => Answer::of(404),
                    Unasked::Root => Answer::of(400),
                    Unasked::Method(methods) => {
                        let mut answer = Answer::of(405);
                        answer.headers.push(("allow".to_owned(), methods));
                        answer
                    }
                };
                return self.answers(connection, &answer, is_head, closes);
            }
        };
        let length = match head.body {
            Body::Bytes(length) => usize::try_from(length).unwrap_or(usize::MAX),
            Body::None | Body::Chunks => 0,
        };
        let status = if length > self.most() {
            413
        } else if self.held.saturating_add(length) > self.options.max_held {
            503
        } else {
            0
        };
        if status != 0 {
            return self.answers(connection, &Answer::of(status), is_head, closes);
        }
        if head.waits {
            connection.say(b"HTTP/1.1 100 Continue\r\n\r\n");
        }
        let has_body = head.body != Body::None;
        let request = Request {
            head,
            target,
            is_bytes,
            watches,
            params,
            body: Vec::new(),
        };
        if has_body {
            connection.state = State::Body(Box::new(request));
            connection.late_at = from_now(self.options.body_within);
            return;
        }
        self.asks(at, connection, request);
    }

    /// The request is there as a whole: the host has it as an event.
    fn asks(&mut self, at: usize, connection: &mut Connection, request: Request) {
        let (is_head, closes) = (request.head.method == "HEAD", !request.head.stays_open);
        let said = format!("{} {}", request.head.method, request.head.target);
        self.events += 1;
        let Some((event, piece)) = event(self.events, request, &connection.from) else {
            return self.answers(connection, &Answer::of(400), is_head, closes);
        };
        if self.host.say(&event, piece.as_deref()).is_err() {
            return self.answers(connection, &Answer::of(413), is_head, true);
        }
        self.asked.insert(self.events, at);
        let asked = Asked {
            is_head,
            closes,
            said: said.chars().take(200).collect(),
        };
        connection.state = State::Asks(self.events, asked);
        connection.late_at = from_now(self.options.answer_within);
    }

    fn answers(&self, connection: &mut Connection, answer: &Answer, is_head: bool, closes: bool) {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH);
        let seconds = seconds.map_or(0, |since| since.as_secs());
        let closes = closes || self.ends_at.is_some();
        connection.answer(answer, is_head, closes, seconds);
        connection.late_at = from_now(self.options.write_within);
    }

    /// Says to the host that nobody waits for the answer to an event.
    fn cancels(&mut self, event: u64) {
        self.asked.remove(&event);
        let cancel = fields([
            ("kind", Value::text("cancel")),
            ("event", Value::Int(event.cast_signed())),
        ]);
        // The line is short.
        let _ = self.host.say(&cancel, None);
    }

    /// Takes what the host has said.
    fn hears(&mut self) -> io::Result<()> {
        let has_ended = self.host.receive()?;
        for Message { said, pieces } in self.host.messages()? {
            let (Some(Value::Text(kind)), Some(Value::Int(event))) =
                (said.get_str("kind"), said.get_str("event"))
            else {
                continue;
            };
            // Nobody waits for the answer to an event that was taken back.
            let at = self.asked.remove(&event.cast_unsigned());
            let Some(at) = at.filter(|_| kind.as_str() == "answer") else {
                continue;
            };
            self.turn(at, |serving, connection| {
                let State::Asks(_, asked) = &connection.state else {
                    return true;
                };
                let asked = asked.clone();
                let answer = Answer::read(&said, &pieces).unwrap_or_else(|why| {
                    tell(&format!(
                        "{}: the answer of the rule is not sent: {why}",
                        asked.said
                    ));
                    Answer::of(500)
                });
                serving.answers(connection, &answer, asked.is_head, asked.closes);
                true
            });
        }
        if has_ended {
            self.ends();
        }
        Ok(())
    }

    /// Ends the states whose time has passed.
    fn looks_at_the_time(&mut self, now: Instant) {
        for at in 0..self.connections.len() {
            if self.connections[at]
                .as_ref()
                .is_none_or(|one| one.late_at > now)
            {
                continue;
            }
            self.turn(at, |serving, connection| {
                match &connection.state {
                    State::Heads | State::Answers { .. } | State::Drains { .. } => return false,
                    State::Body(request) => {
                        let is_head = request.head.method == "HEAD";
                        serving.answers(connection, &Answer::of(408), is_head, true);
                    }
                    State::Asks(event, asked) => {
                        let (event, asked) = (*event, asked.clone());
                        serving.cancels(event);
                        let answer = Answer::of(504);
                        serving.answers(connection, &answer, asked.is_head, asked.closes);
                    }
                }
                true
            });
        }
    }

    /// From here on no connection is taken, and the program ends with the last answer.
    fn ends(&mut self) {
        if self.ends_at.is_some() {
            return;
        }
        self.ends_at = Some(from_now(LAST));
        self.listener = None;
        self.asked.clear();
        for at in 0..self.connections.len() {
            self.turn(at, |serving, connection| {
                let is_head = match &connection.state {
                    State::Heads => return false,
                    State::Answers { .. } | State::Drains { .. } => return true,
                    State::Body(request) => request.head.method == "HEAD",
                    State::Asks(_, asked) => asked.is_head,
                };
                serving.answers(connection, &Answer::of(503), is_head, true);
                true
            });
        }
    }
}

/// What a step in reading gave.
enum Step {
    /// The state is another one, or more is to be read of what has come.
    Goes,
    /// More must come.
    Lacks,
}

/// What follows from a part of a request.
enum Next {
    Lacks,
    Goes,
    Head(Head),
    /// The request has ended.
    Asks(Box<Request>),
    /// It is answered with this status, and the connection is closed.
    Refuse(u16),
}

/// The event that a request is, and its body where that goes behind the line. Nothing is there
/// where a text of it is none.
fn event(number: u64, request: Request, from: &str) -> Option<(Record, Option<Vec<u8>>)> {
    let texts = |pairs: Vec<(String, String)>| {
        let mut record = Record::default();
        for (name, text) in pairs {
            record.set(name.as_str().into(), Value::text(text));
        }
        Value::Record(record)
    };
    let mut query = Record::default();
    let path = request.target.path();
    for (name, all) in request.target.query {
        let all = all.into_iter().map(Value::text).collect();
        query.set(name.as_str().into(), Value::list(all));
    }
    let (body, piece) = match request.is_bytes {
        false => (Value::text(String::from_utf8(request.body).ok()?), None),
        // A text in base64 of no bytes, for which no piece is needed.
        true if request.body.is_empty() => (Value::text(""), None),
        true => {
            let at = fields([("$at", Value::Int(0))]);
            (Value::Record(at), Some(request.body))
        }
    };
    let of_event = fields([
        ("method", Value::text(request.head.method)),
        ("path", Value::text(path)),
        ("params", texts(request.params)),
        ("query", Value::Record(query)),
        ("headers", texts(joined(request.head.headers)?)),
        ("body", body),
        ("from", Value::text(from)),
    ]);
    let name = if request.is_bytes { BYTES } else { REQUEST };
    let watches = request.watches.into_iter().map(Value::Int).collect();
    let mut event = fields([
        ("kind", Value::text("event")),
        ("event", Value::Int(number.cast_signed())),
        ("name", Value::text(name)),
        ("watches", Value::list(watches)),
        ("fields", Value::Record(of_event)),
    ]);
    if let Some(piece) = &piece {
        let length = Value::Int(piece.len() as i64);
        event.set("bytes".into(), Value::list(vec![length]));
    }
    Some((event, piece))
}

/// The headers, each name once. Nothing is there where a value is no text.
fn joined(headers: Vec<cotl_http::Header>) -> Option<Vec<(String, String)>> {
    let mut all: Vec<(String, String)> = Vec::new();
    // Where each name is, since a request may have thousands.
    let mut places: BTreeMap<String, usize> = BTreeMap::new();
    for header in headers {
        let (name, value) = (header.name, String::from_utf8(header.value).ok()?);
        match places.get(&name) {
            Some(at) => {
                let before = &mut all[*at].1;
                before.push_str(if name == "cookie" { "; " } else { ", " });
                before.push_str(&value);
            }
            None => {
                places.insert(name.clone(), all.len());
                all.push((name, value));
            }
        }
    }
    Some(all)
}
