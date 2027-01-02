//! The pack `http`: requests by HTTP/1.1 (RFC 0018, "The pack http").
//!
//! A step of it is an [`Exchange`], which the loop of the host asks for its answer as often as
//! something of it is ready. Nothing of it waits: the name of a host is looked up by a thread,
//! and every read and every write gives what there is.

mod connection;
mod lookup;
#[cfg(not(feature = "tls"))]
mod no_tls;
mod proxy;
#[cfg(feature = "tls")]
mod roots;
#[cfg(feature = "tls")]
mod tls;
#[cfg(all(feature = "tls", any(target_os = "macos", test)))]
pub(crate) mod trust;

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::os::fd::BorrowedFd;
use std::time::{Duration, Instant};

use cotl_core::tools::{Sha256, Work, function_named};
use cotl_core::{
    Address, Failure, FailureCode, Fallible, Limits, Place, Record, Reply, Value, Zone,
};
use cotl_http::{Answer, Asked, Part, Reader, Request, is_name, is_value, joined};
use cotl_std::replaced;

use self::connection::{Connection, Way, keep, kept};
use self::lookup::{Connecting, Lookup, itself};
#[cfg(not(feature = "tls"))]
use self::no_tls::{Session, why};
use self::proxy::{Proxy, proxy_of};
#[cfg(feature = "tls")]
use self::tls::{Session, why};
use crate::files::{self, Whole};
use crate::programs;
use crate::tables::HashMap;

/// The most redirects that one step follows.
const REDIRECTS: u32 = 10;
/// How much of the body of an answer that is a failure is kept, and how much of one that is
/// followed is read so that its connection can be kept.
const OF_FAILURE: usize = 64 << 10;
/// What one turn reads at most, in pieces of [`PIECE`]: the host hears its signals in between.
const PIECES: usize = 32;
const PIECE: usize = 32 << 10;
/// What is sent without a `user-agent` of the file.
const AGENT: &str = concat!("cotl/", env!("CARGO_PKG_VERSION"));
/// The headers that are the host's, in small letters.
const OF_HOST: [&str; 11] = [
    "host",
    "connection",
    "content-length",
    "expect",
    "keep-alive",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];
/// The headers that go on to another host.
const GO_ON: [&str; 4] = ["accept", "accept-encoding", "accept-language", "user-agent"];

/// The actions of the pack.
pub(crate) const ACTIONS: [&str; 4] = ["http.get", "http.bytes", "http.send", "http.save"];

/// What a step asks for, without the address.
#[derive(Debug)]
struct Wanted {
    action: &'static str,
    method: &'static str,
    /// The headers of the file, and what goes with the body.
    headers: Vec<(String, String)>,
    /// A text or bytes, or nothing.
    body: Value,
    ok: Vec<i64>,
    most: Option<u64>,
    /// The most bytes of a text at this place.
    limit: u64,
    /// Whether what is no UTF-8 is replaced.
    replaces: bool,
    save: Option<Save>,
}

/// Where `http.save` writes to.
#[derive(Debug)]
struct Save {
    to: String,
    mode: Option<String>,
    /// In small letters.
    sha256: Option<String>,
}

/// An address that is asked, of which all that is sent and all that is held to it comes.
#[derive(Clone, Debug)]
struct Goal {
    text: String,
    way: Way,
    /// The host as it stands in a request, with its port where that is not the default one.
    shown: String,
    /// The path, and what is behind a `?`.
    path: String,
}

/// A step of the pack that goes on.
#[derive(Debug)]
pub(crate) struct Exchange {
    wanted: Wanted,
    goal: Goal,
    late_at: Instant,
    redirects: u32,
    /// Whether a redirect has led to another host: what the file wrote for the first one is not
    /// sent any more.
    is_elsewhere: bool,
    at: At,
}

#[derive(Debug)]
enum At {
    Looks(Lookup),
    Connects(Connecting),
    Talks(Box<Talk>),
    /// The step has its answer, or is between two of those above.
    Over,
}

/// A connection on which a request goes out and an answer comes.
#[derive(Debug)]
struct Talk {
    connection: Connection,
    head: Vec<u8>,
    /// How much of the head and of the body is sent.
    sent: usize,
    /// Why no more of it can be sent. What the other side says to that may have come.
    unsent: Option<io::Error>,
    reader: Reader,
    /// Whether the proxy is asked first to pass on what follows.
    is_tunnel: bool,
    /// Whether an earlier request has used the connection.
    was_kept: bool,
    /// Whether a byte of an answer has come.
    is_answered: bool,
    answer: Option<Taken>,
    /// Whether the turn ended before all was read that is there. TLS may hold a part of it,
    /// of which the socket says nothing.
    has_more: bool,
}

/// An answer, as far as it has come.
#[derive(Debug)]
struct Taken {
    status: u16,
    headers: Record,
    does: Does,
    body: Vec<u8>,
}

/// What is done with the body of an answer.
#[derive(Debug)]
enum Does {
    /// It is the result.
    Gives,
    Saves(Saving),
    /// The status is none that is taken.
    Fails,
    /// The next address is asked once it is over.
    Follows(String),
}

#[derive(Debug)]
struct Saving {
    file: Whole,
    hash: Option<Sha256>,
    count: u64,
}

/// What a turn on a connection came to.
enum Came {
    /// More has to come.
    Nothing,
    /// The proxy passes on what follows.
    Tunnel,
    /// The answer is whole, or no more of it is wanted.
    Answer(Taken),
    /// The connection broke, by this error where there was one.
    Broke(Option<io::Error>),
    Failed(Box<Failure>),
}

fn bad(message: String) -> Box<Failure> {
    Failure::new(FailureCode::BadArguments, message)
}

/// The failure of a request to which no whole answer came. It says nothing of the address but
/// the host.
fn unreachable(message: String) -> Box<Failure> {
    Failure::new(FailureCode::Other("unreachable".into()), message)
}

fn text<'r>(args: &'r Record, name: &str) -> Option<&'r str> {
    match args.get_str(name) {
        Some(Value::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

impl Goal {
    fn of(text: &str, address: &Address<'_>) -> Result<Self, &'static str> {
        let host = address.host.to_ascii_lowercase();
        let variable = |name: &str| std::env::var(name).ok();
        let proxy = proxy_of(address.is_secure, &host, variable)?;
        let shown = match address.has_default_port() {
            true => host.clone(),
            false => format!("{host}:{}", address.port),
        };
        let path = match address.behind.starts_with('/') {
            true => address.behind.to_owned(),
            false => format!("/{}", address.behind),
        };
        Ok(Self {
            text: text.to_owned(),
            way: Way {
                is_secure: address.is_secure,
                host,
                port: address.port,
                proxy,
            },
            shown,
            path,
        })
    }

    /// The host and the port to which the connection goes.
    fn end(&self) -> (&str, u16) {
        match &self.way.proxy {
            Some(proxy) => (&proxy.host, proxy.port),
            None => (&self.way.host, self.way.port),
        }
    }
}

/// The failure where a variable of the environment names no proxy.
fn no_proxy(variable: &str) -> Box<Failure> {
    unreachable(format!("`{variable}` names no proxy as `http://HOST:PORT`"))
}

impl Exchange {
    /// Begins a step. Everything that it was given is held to its form before anything goes
    /// out.
    pub(crate) fn begin(
        action: &str,
        args: &Record,
        place: &Place,
        limits: Limits,
        zone: &dyn Zone,
        now: Instant,
    ) -> Fallible<Self> {
        let wanted = Wanted::read(action, args, limits, zone)?;
        let url = text(args, "url").unwrap_or_default();
        let address = place.reaches(url)?;
        let goal = Goal::of(url, &address).map_err(no_proxy)?;
        let within = crate::script::duration(args.get_str("within"), "within")?;
        let usual = match wanted.save {
            Some(_) => Duration::from_secs(600),
            None => Duration::from_secs(60),
        };
        let mut exchange = Self {
            wanted,
            goal,
            late_at: now + within.unwrap_or(usual),
            redirects: 0,
            is_elsewhere: false,
            at: At::Over,
        };
        exchange.goes(true, now)?;
        Ok(exchange)
    }

    /// Goes to the address: by a connection that was kept, where one may be taken, and by a new
    /// one otherwise.
    fn goes(&mut self, may_be_kept: bool, now: Instant) -> Fallible<()> {
        if may_be_kept && let Some(connection) = kept(&self.goal.way) {
            self.at = At::Talks(Box::new(self.talk(connection, true)?));
            return Ok(());
        }
        let (host, port) = self.goal.end();
        self.at = match itself(host) {
            Some(address) => {
                At::Connects(Connecting::begin(vec![SocketAddr::new(address, port)], now))
            }
            None => At::Looks(
                Lookup::begin(host, port)
                    .map_err(|error| unreachable(format!("{host} was not looked up: {error}")))?,
            ),
        };
        Ok(())
    }

    /// The connection is there: TLS begins on it, or the proxy is asked to pass it on.
    fn connected(&self, socket: TcpStream) -> Fallible<Talk> {
        let mut connection = Connection::of(socket);
        let way = &self.goal.way;
        match &way.proxy {
            Some(proxy) if way.is_secure => self.tunnel(connection, proxy),
            _ => {
                if way.is_secure {
                    connection.secure(&way.host).map_err(unreachable)?;
                }
                self.talk(connection, false)
            }
        }
    }

    /// Asks the proxy to pass on what follows.
    fn tunnel(&self, connection: Connection, proxy: &Proxy) -> Fallible<Talk> {
        let to = format!("{}:{}", self.goal.way.host, self.goal.way.port);
        let mut headers = vec![("user-agent", AGENT)];
        headers.extend(
            proxy
                .login
                .as_deref()
                .map(|login| ("proxy-authorization", login)),
        );
        let request = Request {
            method: "CONNECT",
            target: &to,
            host: &to,
            headers: &headers,
            body: None,
        };
        let head = request.head().map_err(|error| bad(error.to_string()))?;
        Ok(Talk::new(connection, head, Asked::Connect, false))
    }

    /// Sends the request on a connection.
    fn talk(&self, connection: Connection, was_kept: bool) -> Fallible<Talk> {
        let wanted = &self.wanted;
        let Goal { way, .. } = &self.goal;
        let goes_on = |name: &str| !self.is_elsewhere || GO_ON.contains(&name);
        let given = wanted.headers.iter().filter(|(name, _)| goes_on(name));
        let mut headers: Vec<(&str, &str)> = given
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        if !headers.iter().any(|(name, _)| *name == "user-agent") {
            headers.push(("user-agent", AGENT));
        }
        // A proxy is given the whole address, and the host itself what is behind it.
        let by_proxy = way.proxy.as_ref().filter(|_| !way.is_secure);
        let whole = by_proxy.map(|_| format!("http://{}{}", self.goal.shown, self.goal.path));
        headers.extend(by_proxy.and_then(|proxy| {
            let login = proxy.login.as_deref()?;
            Some(("proxy-authorization", login))
        }));
        let request = Request {
            method: wanted.method,
            target: whole.as_deref().unwrap_or(&self.goal.path),
            host: &self.goal.shown,
            headers: &headers,
            body: wanted.length(),
        };
        let head = request.head().map_err(|error| bad(error.to_string()))?;
        Ok(Talk::new(connection, head, Asked::Get, was_kept))
    }

    /// The answer of the step, once there is one.
    pub(crate) fn turn(&mut self, place: &Place, now: Instant) -> Option<Reply> {
        let went = match self.goes_on(place, now) {
            Ok(went) => went,
            Err(failure) => Some(Reply::Failed(failure)),
        };
        let late = || (now >= self.late_at).then(|| Reply::Failed(self.late()));
        let reply = went.or_else(late)?;
        // What is open is closed, and a file that is not whole is gone.
        self.at = At::Over;
        Some(reply)
    }

    fn late(&self) -> Box<Failure> {
        programs::late(&self.goal.way.host)
    }

    fn goes_on(&mut self, place: &Place, now: Instant) -> Fallible<Option<Reply>> {
        loop {
            match &mut self.at {
                At::Over => return Ok(None),
                At::Looks(lookup) => {
                    let Some(found) = lookup.taken() else {
                        return Ok(None);
                    };
                    // The words of the system for this are of many kinds and say no more.
                    let addresses = found.unwrap_or_default();
                    if addresses.is_empty() {
                        return Err(self.not_reached("was not found".to_owned()));
                    }
                    self.at = At::Connects(Connecting::begin(addresses, now));
                }
                At::Connects(connecting) => {
                    let Some(connected) = connecting.turn(now) else {
                        return Ok(None);
                    };
                    let socket = connected
                        .map_err(|error| self.not_reached(format!("is not reached: {error}")))?;
                    self.at = At::Talks(Box::new(self.connected(socket)?));
                }
                At::Talks(talk) => match talk.turn(&self.wanted, &self.goal) {
                    Came::Nothing => return Ok(None),
                    Came::Failed(failure) => return Err(failure),
                    Came::Tunnel => self.passes_on()?,
                    Came::Broke(error) => {
                        let may_ask_again = talk.was_kept
                            && !talk.is_answered
                            && self.wanted.method == "GET"
                            && self.wanted.length().is_none();
                        if !may_ask_again {
                            return Err(self.broke(error));
                        }
                        self.goes(false, now)?;
                    }
                    Came::Answer(taken) => {
                        let At::Talks(talk) = std::mem::replace(&mut self.at, At::Over) else {
                            return Ok(None);
                        };
                        talk.ends(&self.goal.way, self.wanted.sends());
                        match taken.does {
                            Does::Follows(to) => {
                                let answer = (taken.status, taken.headers, taken.body);
                                self.follows(&to, answer, place, now)?;
                            }
                            _ => return self.wanted.result(&self.goal, taken).map(Some),
                        }
                    }
                },
            }
        }
    }

    /// The proxy passes on what follows: TLS begins with the host itself.
    fn passes_on(&mut self) -> Fallible<()> {
        if let At::Talks(talk) = std::mem::replace(&mut self.at, At::Over) {
            let mut connection = talk.connection;
            connection
                .secure(&self.goal.way.host)
                .map_err(unreachable)?;
            self.at = At::Talks(Box::new(self.talk(connection, false)?));
        }
        Ok(())
    }

    /// Goes on to where an answer leads.
    fn follows(
        &mut self,
        to: &str,
        (status, headers, body): (u16, Record, Vec<u8>),
        place: &Place,
        now: Instant,
    ) -> Fallible<()> {
        let host = self.goal.way.host.clone();
        self.redirects += 1;
        if self.redirects > REDIRECTS {
            let message = format!("{host} redirected once more after {REDIRECTS} redirects");
            return Err(of_status(message, &self.goal, status, headers, &body));
        }
        let to = joined(&self.goal.text, to);
        let address = place.reaches(&to).map_err(|mut failure| {
            if failure.code != FailureCode::Refused {
                failure.message = format!("{host} redirects elsewhere: {}", failure.message);
                failure.code = FailureCode::Refused;
            }
            failure
        })?;
        let goal = Goal::of(&to, &address).map_err(no_proxy)?;
        let origin = |way: &Way| (way.is_secure, way.host.clone(), way.port);
        self.is_elsewhere |= origin(&goal.way) != origin(&self.goal.way);
        self.goal = goal;
        self.goes(true, now)
    }

    /// The failure of a connection that did not come about.
    fn not_reached(&self, why: String) -> Box<Failure> {
        unreachable(match &self.goal.way.proxy {
            Some(proxy) => format!("the proxy {} {why}", proxy.host),
            None => format!("{} {why}", self.goal.way.host),
        })
    }

    /// The failure of a connection that broke.
    fn broke(&self, error: Option<io::Error>) -> Box<Failure> {
        let host = &self.goal.way.host;
        if let Some(why) = error.as_ref().and_then(why) {
            return unreachable(format!("{host}: {why}"));
        }
        unreachable(match error {
            // The words of TLS for an end that was not told name its library.
            Some(error) if error.kind() != io::ErrorKind::UnexpectedEof => {
                format!("{host}: the connection broke: {error}")
            }
            _ => format!("{host}: {}", cotl_http::Wrong::Cut),
        })
    }

    /// The file to wait on until it can be read.
    pub(crate) fn reads(&self) -> Option<BorrowedFd<'_>> {
        match &self.at {
            At::Looks(lookup) => Some(lookup.file()),
            At::Talks(talk) => Some(talk.connection.file()),
            At::Connects(_) | At::Over => None,
        }
    }

    /// The files to wait on until they can be written.
    pub(crate) fn writes(&self) -> Vec<BorrowedFd<'_>> {
        match &self.at {
            At::Connects(connecting) => connecting.files().collect(),
            At::Talks(talk) if talk.has_to_send(&self.wanted) => vec![talk.connection.file()],
            _ => Vec::new(),
        }
    }

    /// When it is asked again at the latest.
    pub(crate) fn due(&self, now: Instant) -> Instant {
        let sooner = match &self.at {
            At::Connects(connecting) => connecting.due(),
            At::Talks(talk) => talk.has_more.then_some(now),
            At::Looks(_) | At::Over => None,
        };
        sooner.map_or(self.late_at, |sooner| sooner.min(self.late_at))
    }
}

impl Talk {
    fn new(connection: Connection, head: Vec<u8>, asked: Asked, was_kept: bool) -> Self {
        Self {
            connection,
            head,
            sent: 0,
            unsent: None,
            reader: Reader::new(asked),
            is_tunnel: asked == Asked::Connect,
            was_kept,
            is_answered: false,
            answer: None,
            has_more: false,
        }
    }

    /// The body that goes with the head of this talk.
    fn body<'w>(&self, wanted: &'w Wanted) -> &'w [u8] {
        if self.is_tunnel { &[] } else { wanted.sends() }
    }

    fn has_to_send(&self, wanted: &Wanted) -> bool {
        let left = self.head.len() + self.body(wanted).len() - self.sent;
        self.unsent.is_none() && (left > 0 || self.connection.holds_back())
    }

    fn turn(&mut self, wanted: &Wanted, goal: &Goal) -> Came {
        self.has_more = false;
        self.send(wanted);
        self.read(wanted, goal)
    }

    /// Sends what the connection takes now. Where it takes no more, the other side may have
    /// said why before it closed: what it said is read first.
    fn send(&mut self, wanted: &Wanted) {
        while self.has_to_send(wanted) {
            let body = self.body(wanted);
            let next = match self.head.get(self.sent..).filter(|left| !left.is_empty()) {
                Some(head) => head,
                None => &body[self.sent - self.head.len()..],
            };
            if next.is_empty() {
                // TLS holds something back, and what the connection takes of it goes now.
                self.unsent = self.connection.flush().err();
                return;
            }
            match self.connection.write(next) {
                Ok(count) => self.sent += count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
                Err(error) => self.unsent = Some(error),
            }
        }
    }

    /// Reads what there is of the answer.
    #[inline(never)]
    fn read(&mut self, wanted: &Wanted, goal: &Goal) -> Came {
        let mut room = [0_u8; PIECE];
        for _ in 0..PIECES {
            let count = match self.connection.read(&mut room) {
                Ok(count) => count,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    // What cannot be sent waits for an answer, and the connection that is
                    // closed at its other end gives one soon.
                    return Came::Nothing;
                }
                Err(error) => return Came::Broke(Some(self.unsent.take().unwrap_or(error))),
            };
            if count == 0 {
                return match (self.reader.closed(), self.answer.take()) {
                    (Ok(()), Some(taken)) => Came::Answer(taken),
                    _ => Came::Broke(self.unsent.take()),
                };
            }
            self.is_answered = true;
            match self.take(&room[..count], wanted, goal) {
                Came::Nothing => {}
                came => return came,
            }
        }
        self.has_more = true;
        Came::Nothing
    }

    /// Takes bytes of the answer.
    fn take(&mut self, mut bytes: &[u8], wanted: &Wanted, goal: &Goal) -> Came {
        loop {
            let (read, part) = match self.reader.read(bytes) {
                Ok(found) => found,
                Err(wrong) => {
                    return Came::Failed(unreachable(format!("{}: {wrong}", goal.way.host)));
                }
            };
            bytes = &bytes[read..];
            match part {
                Part::More => return Came::Nothing,
                Part::Head(answer) if self.is_tunnel => {
                    if !(200..300).contains(&answer.status) {
                        let (host, status) = (&goal.way.host, answer.status);
                        return Came::Failed(unreachable(format!(
                            "the proxy does not pass on to {host}: it answered {status}"
                        )));
                    }
                }
                Part::Head(answer) => match wanted.takes(answer) {
                    Ok(taken) => self.answer = Some(taken),
                    Err(failure) => return Came::Failed(failure),
                },
                Part::Body(more) => {
                    let Some(answer) = &mut self.answer else {
                        continue;
                    };
                    match answer.take(more, wanted, goal) {
                        Ok(true) => {}
                        // No more of it is wanted.
                        Ok(false) => return self.answer.take().map_or(Came::Nothing, Came::Answer),
                        Err(failure) => return Came::Failed(failure),
                    }
                }
                Part::End => {
                    // What comes behind an answer was not asked for.
                    if !bytes.is_empty() {
                        self.was_overrun();
                    }
                    if self.is_tunnel {
                        return match bytes.is_empty() {
                            true => Came::Tunnel,
                            false => Came::Broke(None),
                        };
                    }
                    return self.answer.take().map_or(Came::Nothing, Came::Answer);
                }
            }
        }
    }

    /// The connection is not used again.
    fn was_overrun(&mut self) {
        let _ = self.reader.closed();
    }

    /// The answer has been taken: the connection is kept where another request may use it.
    fn ends(self, way: &Way, body: &[u8]) {
        let is_sent = self.sent == self.head.len() + body.len() && !self.connection.holds_back();
        if is_sent && self.unsent.is_none() && self.reader.stays_open() {
            keep(way.clone(), self.connection);
        }
    }
}

impl Wanted {
    /// What the arguments of a step say, each held to its form.
    fn read(action: &str, args: &Record, limits: Limits, zone: &dyn Zone) -> Fallible<Self> {
        let action = ACTIONS.into_iter().find(|one| *one == action);
        let action = action.unwrap_or(ACTIONS[0]);
        let given = |name: &str| {
            args.get_str(name)
                .filter(|value| !matches!(value, Value::None))
        };
        let (body, kind) = match (given("body"), given("json")) {
            (Some(_), Some(_)) => {
                return Err(bad(format!(
                    "{action} takes a `body` or a `json`, and not both"
                )));
            }
            (Some(body @ Value::Bytes(_)), None) => (body.clone(), "application/octet-stream"),
            (Some(body), None) => (body.clone(), "text/plain; charset=utf-8"),
            (None, Some(json)) => (json_of(json, limits, zone)?, "application/json"),
            (None, None) => (Value::None, ""),
        };
        let usual = match (action, &body) {
            ("http.send", _) => "POST",
            ("http.save", Value::Text(_) | Value::Bytes(_)) => "POST",
            _ => "GET",
        };
        // The pack lets no other word through.
        let of_method = text(args, "method").and_then(|method| {
            let known = ["POST", "PUT", "PATCH", "DELETE"];
            known.into_iter().find(|one| *one == method)
        });
        let mut headers = headers_of(action, args)?;
        if !matches!(body, Value::None) && !headers.iter().any(|(name, _)| name == "content-type") {
            headers.push(("content-type".to_owned(), kind.to_owned()));
        }
        let ok = match args.get_str("ok") {
            Some(Value::List(list)) => {
                let number = |value: &Value| match value {
                    Value::Int(number) => Some(*number),
                    _ => None,
                };
                list.iter().filter_map(number).collect()
            }
            _ => Vec::new(),
        };
        let most = match given("most") {
            Some(Value::Int(most)) => Some(u64::try_from(*most).unwrap_or(0)),
            _ => None,
        };
        let save = match action {
            "http.save" => Some(Save::read(args)?),
            _ => None,
        };
        Ok(Self {
            action,
            method: of_method.unwrap_or(usual),
            headers,
            body,
            ok,
            most,
            limit: limits.text,
            replaces: given("invalid").is_some(),
            save,
        })
    }

    /// The body that is sent.
    fn sends(&self) -> &[u8] {
        match &self.body {
            Value::Text(text) => text.as_str().as_bytes(),
            Value::Bytes(bytes) => bytes.as_slice(),
            _ => &[],
        }
    }

    /// The length that the request says: none for one that has no body and whose method means
    /// none.
    fn length(&self) -> Option<u64> {
        let has_none = matches!(self.body, Value::None) && matches!(self.method, "GET" | "DELETE");
        (!has_none).then(|| self.sends().len() as u64)
    }

    /// What is done with an answer, of which the head has come.
    fn takes(&self, answer: Answer) -> Fallible<Taken> {
        let status = answer.status;
        let is_named = self.ok.contains(&i64::from(status));
        let leads = match status {
            301 | 302 | 303 | 307 | 308
                if !is_named && self.method == "GET" && self.length().is_none() =>
            {
                let mut all = answer
                    .headers
                    .iter()
                    .filter(|header| header.name == "location");
                all.next()
                    .map(|header| String::from_utf8_lossy(&header.value).into_owned())
            }
            _ => None,
        };
        let does = match (leads, &self.save) {
            (Some(to), _) => Does::Follows(to),
            _ if !is_named && !(200..300).contains(&status) => Does::Fails,
            (None, Some(save)) => Does::Saves(Saving {
                file: Whole::begin(&save.to, save.mode.as_deref())?,
                hash: save.sha256.is_some().then(Sha256::new),
                count: 0,
            }),
            (None, None) => Does::Gives,
        };
        Ok(Taken {
            status,
            headers: as_record(answer),
            does,
            body: Vec::new(),
        })
    }

    /// The result of the step, or its failure, from an answer that is over.
    fn result(&self, goal: &Goal, taken: Taken) -> Fallible<Reply> {
        let host = &goal.way.host;
        let Taken {
            status,
            headers,
            does,
            body,
        } = taken;
        let (field, value) = match does {
            Does::Fails | Does::Follows(_) => {
                let message = format!("{host} answered {status}");
                return Err(of_status(message, goal, status, headers, &body));
            }
            Does::Saves(Saving { file, hash, count }) => {
                let wanted = self.save.as_ref().and_then(|save| save.sha256.as_deref());
                if let (Some(hash), Some(wanted)) = (hash, wanted) {
                    let found: String = hash
                        .end()
                        .iter()
                        .map(|byte| format!("{byte:02x}"))
                        .collect();
                    if found != wanted {
                        return Err(Failure::new(
                            FailureCode::BadInput,
                            format!(
                                "what {host} sent has the SHA-256 {found}, and not the one of `sha256`"
                            ),
                        ));
                    }
                }
                file.place()?;
                ("size", Value::Int(i64::try_from(count).unwrap_or(i64::MAX)))
            }
            Does::Gives if self.action == "http.bytes" => ("body", Value::bytes(body)),
            Does::Gives => {
                let text = match String::from_utf8(body) {
                    Ok(text) => text,
                    Err(wrong) if self.replaces => {
                        let text = replaced(wrong.as_bytes(), self.limit);
                        text.ok_or_else(|| self.too_long(goal))?
                    }
                    Err(_) => {
                        let mut failure = Failure::new(
                            FailureCode::Other("not_text".into()),
                            format!("what {host} sent is not UTF-8"),
                        );
                        failure.is_final = true;
                        return Err(failure);
                    }
                };
                ("body", Value::text(text))
            }
        };
        let mut result = of_answer(goal, status, headers);
        result.set(field.into(), value);
        Ok(Reply::Gave(Value::Record(result)))
    }

    fn too_long(&self, goal: &Goal) -> Box<Failure> {
        let (host, limit) = (&goal.way.host, self.limit);
        Failure::new(
            FailureCode::Limit,
            format!("{host} sent more than a text may hold here, {limit} bytes"),
        )
    }
}

impl Save {
    fn read(args: &Record) -> Fallible<Self> {
        let mode = text(args, "mode").map(str::to_owned);
        if let Some(mode) = &mode {
            files::mode_of(mode)?;
        }
        let sha256 = text(args, "sha256").map(str::to_ascii_lowercase);
        let is_hash =
            |text: &String| text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
        if sha256.as_ref().is_some_and(|text| !is_hash(text)) {
            return Err(bad("`sha256` is 64 hexadecimal digits".to_owned()));
        }
        Ok(Self {
            to: text(args, "to").unwrap_or_default().to_owned(),
            mode,
            sha256,
        })
    }
}

/// The text that `json.text` gives of a value.
fn json_of(value: &Value, limits: Limits, zone: &dyn Zone) -> Fallible<Value> {
    let text = function_named("json.text").expect("a function of the language");
    let mut work = Work::new(None, limits);
    text.call(&[value.clone(), Value::None], None, zone, &mut work)
}

/// The headers that the file wrote, with names in small letters, each held to its form.
fn headers_of(action: &str, args: &Record) -> Fallible<Vec<(String, String)>> {
    let Some(Value::Record(given)) = args.get_str("headers") else {
        return Ok(Vec::new());
    };
    let mut headers: Vec<(String, String)> = Vec::new();
    for (name, value) in given.iter() {
        let written = name.as_str();
        let name = written.to_ascii_lowercase();
        let Value::Text(value) = value else {
            // The pack lets a text and `none` through.
            continue;
        };
        if !is_name(written) {
            return Err(bad(format!(
                "{action} has a header whose name is none: \"{}\"",
                written.escape_debug()
            )));
        }
        if OF_HOST.contains(&name.as_str()) {
            return Err(bad(format!(
                "the header `{name}` is the host's, and {action} takes none"
            )));
        }
        if headers.iter().any(|(before, _)| *before == name) {
            return Err(bad(format!("{action} has the header `{name}` twice")));
        }
        if !is_value(value.as_str()) {
            return Err(bad(format!(
                "the header `{name}` of {action} has a control character"
            )));
        }
        headers.push((name, value.as_str().to_owned()));
    }
    Ok(headers)
}

/// The headers of an answer as a record. Those of one name are one text.
fn as_record(answer: Answer) -> Record {
    let mut of_name: HashMap<String, usize> = HashMap::default();
    let mut all: Vec<(String, String)> = Vec::new();
    for header in answer.headers {
        let value = String::from_utf8_lossy(&header.value);
        match of_name.get(&header.name) {
            Some(at) => {
                // A cookie may have a comma in it.
                let between = if header.name == "set-cookie" {
                    "\n"
                } else {
                    ", "
                };
                all[*at].1 += between;
                all[*at].1 += &value;
            }
            None => {
                let value = value.into_owned();
                of_name.insert(header.name.clone(), all.len());
                all.push((header.name, value));
            }
        }
    }
    let mut record = Record::default();
    for (name, value) in all {
        record.set(name.as_str().into(), Value::text(value));
    }
    record
}

/// What a result and the result of a failure have in common.
fn of_answer(goal: &Goal, status: u16, headers: Record) -> Record {
    let mut record = Record::default();
    record.set("status".into(), Value::Int(i64::from(status)));
    record.set("url".into(), Value::text(goal.text.as_str()));
    record.set("headers".into(), Value::Record(headers));
    record
}

/// The failure of a step whose answer is none that is taken.
fn of_status(
    message: String,
    goal: &Goal,
    status: u16,
    headers: Record,
    body: &[u8],
) -> Box<Failure> {
    let mut failure = Failure::new(FailureCode::Other("http_status".into()), message);
    let mut result = of_answer(goal, status, headers);
    result.set("body".into(), Value::text(String::from_utf8_lossy(body)));
    failure.result = Value::Record(result);
    failure
}

impl Taken {
    /// Takes more of the body, and says whether what comes behind it is wanted.
    fn take(&mut self, more: &[u8], wanted: &Wanted, goal: &Goal) -> Fallible<bool> {
        let before = match &self.does {
            Does::Saves(saving) => saving.count,
            _ => self.body.len() as u64,
        };
        let count = before + more.len() as u64;
        let is_result = matches!(self.does, Does::Gives | Does::Saves(_));
        if is_result && let Some(most) = wanted.most.filter(|most| count > *most) {
            let host = &goal.way.host;
            return Err(Failure::new(
                FailureCode::OutOfRange,
                format!("{host} sent more than the {most} bytes of `most`"),
            ));
        }
        match &mut self.does {
            Does::Saves(saving) => {
                saving.file.write(more)?;
                if let Some(hash) = &mut saving.hash {
                    hash.take(more);
                }
                saving.count = count;
            }
            Does::Gives if count > wanted.limit => return Err(wanted.too_long(goal)),
            Does::Gives => self.body.extend_from_slice(more),
            Does::Fails | Does::Follows(_) => {
                let room = OF_FAILURE - self.body.len();
                self.body.extend_from_slice(&more[..room.min(more.len())]);
                return Ok(more.len() <= room);
            }
        }
        Ok(true)
    }
}
