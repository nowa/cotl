//! The program from both sides: a client that writes bytes, and a host that the test is
//! itself, in the lines of RFC 0019. The last tests have the host of `cotl serve`.

use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use cotl_core::{Limits, Record, Value};

/// More than anything here takes.
const LONG: Duration = Duration::from_secs(60);
/// More bytes than the systems hold of a connection, and fewer than a line may have. Linux
/// holds up to 36 MiB.
const LONGER: usize = 60_000_000;

fn program() -> Command {
    let mut program = Command::new(env!("CARGO_BIN_EXE_cotl-http-server"));
    program
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    program
}

/// The program, with the test as its host.
struct Served {
    child: Child,
    says: Option<ChildStdin>,
    /// The lines of the program, each with the bytes behind it. They are read by a thread, so
    /// that the program never waits for the test.
    lines: mpsc::Receiver<(String, Vec<u8>)>,
    errors: mpsc::Receiver<String>,
    port: u16,
}

/// What the host says first, where the rules ask for these requests. One that begins with
/// `bytes ` asks for the body as bytes.
fn watches(asked: &[&str], limits: &str) -> String {
    let watch = |(asked, number): (&&str, i32)| {
        let (name, asked) = match asked.strip_prefix("bytes ") {
            Some(asked) => ("http_server.bytes", asked),
            None => ("http_server.request", *asked),
        };
        format!(r#"{{"watch": {number}, "name": "{name}", "asked": "{asked}"}}"#)
    };
    let all: Vec<String> = asked.iter().zip(1..).map(watch).collect();
    format!(
        "{{\"kind\": \"watches\", \"watches\": [{}], \"bytes\": true{limits}}}\n",
        all.join(", ")
    )
}

fn lengths(line: &str) -> usize {
    // As `cotl serve` takes it.
    let mut limits = Limits::default();
    (limits.text, limits.list) = (64 << 20, 1_000_000);
    let said = Record::from_json(line, limits).expect("JSON");
    match said.get_str("bytes") {
        Some(Value::List(lengths)) => lengths
            .iter()
            .map(|length| match length {
                Value::Int(length) => *length as usize,
                _ => 0,
            })
            .sum(),
        _ => 0,
    }
}

fn read_lines(from: ChildStdout, to: &mpsc::Sender<(String, Vec<u8>)>) {
    let mut from = BufReader::new(from);
    loop {
        let mut line = String::new();
        if from.read_line(&mut line).is_ok_and(|count| count > 0) {
            let mut bytes = vec![0; lengths(&line)];
            from.read_exact(&mut bytes).expect("the bytes of a line");
            if to.send((line.trim_end().to_owned(), bytes)).is_ok() {
                continue;
            }
        }
        return;
    }
}

impl Served {
    fn new(options: &[&str], asked: &[&str]) -> Self {
        Self::with(options, &watches(asked, ""))
    }

    fn with(options: &[&str], first: &str) -> Self {
        let mut child = program()
            .args(options)
            .arg("127.0.0.1:0")
            .spawn()
            .expect("it starts");
        let mut says = child.stdin.take().expect("its input");
        says.write_all(first.as_bytes()).expect("it listens");
        let (to, lines) = mpsc::channel();
        let from = child.stdout.take().expect("its output");
        std::thread::spawn(move || read_lines(from, &to));
        let (to, errors) = mpsc::channel();
        let from = BufReader::new(child.stderr.take().expect("its errors"));
        std::thread::spawn(move || {
            for line in from.lines().map_while(Result::ok) {
                if to.send(line).is_err() {
                    return;
                }
            }
        });
        let mut served = Self {
            child,
            says: Some(says),
            lines,
            errors,
            port: 0,
        };
        let said = served.error();
        let port = said.strip_prefix("cotl-http-server: listening on 127.0.0.1:");
        served.port = port
            .unwrap_or_else(|| panic!("{said}"))
            .parse()
            .expect("a port");
        let hello = r#"{"kind": "hello", "protocol": 0, "pack": "http_server", "version": 1, "bytes": true}"#;
        assert_eq!(served.line(), hello);
        served
    }

    fn error(&self) -> String {
        self.errors
            .recv_timeout(LONG)
            .expect("a line for the person")
    }

    /// The next line that the program says to the host.
    fn line(&self) -> String {
        let (line, bytes) = self.lines.recv_timeout(LONG).expect("a line");
        assert!(bytes.is_empty(), "{line}");
        line
    }

    /// The next event: its number, and the line behind that.
    fn event(&self) -> (u64, String) {
        let (line, _) = self.lines.recv_timeout(LONG).expect("an event");
        let behind = line.strip_prefix(r#"{"kind": "event", "event": "#);
        let (number, rest) = behind
            .and_then(|behind| behind.split_once(", "))
            .unwrap_or_else(|| panic!("{line}"));
        (number.parse().expect("a number"), rest.to_owned())
    }

    fn is_silent(&self) -> bool {
        self.lines.recv_timeout(Duration::from_millis(200)).is_err()
    }

    fn say(&mut self, line: &str) {
        let says = self.says.as_mut().expect("its input");
        says.write_all(format!("{line}\n").as_bytes())
            .expect("it listens");
    }

    fn answer(&mut self, event: u64, with: &str) {
        self.say(&format!(
            r#"{{"kind": "answer", "event": {event}, "answer": "respond", "with": {{{with}}}}}"#
        ));
    }

    fn client(&self) -> Client {
        let socket = TcpStream::connect(("127.0.0.1", self.port)).expect("a connection");
        socket.set_read_timeout(Some(LONG)).expect("a time");
        Client(BufReader::new(socket))
    }

    /// The input of the program ends, as where the host does. It gives its status.
    fn ends(&mut self) -> Option<i32> {
        drop(self.says.take());
        self.child.wait().expect("it ends").code()
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Client(BufReader<TcpStream>);

impl Client {
    fn say(&mut self, text: &str) {
        self.0
            .get_mut()
            .write_all(text.as_bytes())
            .expect("it is taken");
    }

    /// The head of an answer, its lines with ` | ` between them and without the date, and
    /// the body.
    fn read_with(&mut self, has_body: bool) -> String {
        let (mut head, mut length) = (Vec::new(), 0);
        loop {
            let mut line = String::new();
            self.0.read_line(&mut line).expect("an answer");
            assert!(line.ends_with("\r\n"), "{head:?} {line:?}");
            let line = line.trim_end().to_owned();
            if line.is_empty() {
                break;
            }
            if let Some(said) = line.strip_prefix("content-length: ") {
                length = said.parse().expect("a length");
            }
            if let Some(date) = line.strip_prefix("date: ") {
                assert!(date.len() == 29 && date.ends_with(" GMT"), "{date}");
            } else {
                head.push(line);
            }
        }
        let mut body = vec![0; if has_body { length } else { 0 }];
        self.0.read_exact(&mut body).expect("the body");
        // A quote stands as it is.
        let body = body.escape_ascii().to_string().replace("\\\"", "\"");
        format!("{} | {body}", head.join(" | "))
    }

    fn read(&mut self) -> String {
        self.read_with(true)
    }

    /// Whether the other side has closed as it has to: nothing more comes, and no error.
    fn is_closed(&mut self) -> bool {
        let mut rest = Vec::new();
        self.0.read_to_end(&mut rest).expect("an end") == 0
    }
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: a\r\n\r\n")
}

/// The answer that has a status with its words alone.
fn plain(status: &str, more: &str) -> String {
    let (_, words) = status.split_once(' ').expect("words");
    format!(
        "HTTP/1.1 {status} | content-type: text/plain; charset=utf-8{more} | content-length: {} | {words}",
        words.len()
    )
}

/// The same where the connection is closed behind it.
fn last(status: &str, more: &str) -> String {
    let plain = plain(status, more);
    let (head, body) = plain.rsplit_once(" | ").expect("a body");
    format!("{head} | connection: close | {body}")
}

fn kill(pid: u32, signal: i32) {
    let pid = i32::try_from(pid).expect("a number of a process");
    // SAFETY: the call takes two numbers, and the process is a child that is not waited for.
    assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
}

#[test]
fn a_request_is_an_event_and_its_answer_goes_back() {
    let mut served = Served::new(
        &[],
        &["GET /health", "POST /deploy/{service}", "GET /health"],
    );
    let mut client = served.client();
    client.say(&get("/health"));
    let (event, rest) = served.event();
    assert_eq!(
        rest,
        r#""name": "http_server.request", "watches": [1, 3], "fields": {"method": "GET", "path": "/health", "params": {}, "query": {}, "headers": {"host": "a"}, "body": "", "from": "127.0.0.1"}}"#
    );
    served.answer(event, r#""status": 200, "text": "ok""#);
    assert_eq!(
        client.read(),
        "HTTP/1.1 200 OK | content-type: text/plain; charset=utf-8 | content-length: 2 | ok"
    );
    // The same connection has the next one.
    client.say("POST /deploy/a%20b?x=1&x=2&y HTTP/1.1\r\nHost: a\r\nX-Note: 1\r\nCookie: a=1\r\nx-note: 2\r\ncookie: b=2\r\nContent-Length: 4\r\n\r\n\"\u{e9}\"");
    let (event, rest) = served.event();
    assert_eq!(
        rest,
        r#""name": "http_server.request", "watches": [2], "fields": {"method": "POST", "path": "/deploy/a b", "params": {"service": "a b"}, "query": {"x": ["1", "2"], "y": [""]}, "headers": {"host": "a", "x-note": "1, 2", "cookie": "a=1; b=2", "content-length": "4"}, "body": "\"é\"", "from": "127.0.0.1"}}"#
    );
    served.answer(
        event,
        r#""status": 303, "json": {"a": 1}, "headers": {"location": "/b", "set-cookie": ["a=1", "b=2"]}"#,
    );
    assert_eq!(
        client.read(),
        "HTTP/1.1 303 See Other | location: /b | set-cookie: a=1 | set-cookie: b=2 | content-type: application/json | content-length: 8 | {\"a\": 1}"
    );
}

#[test]
fn bytes_go_both_ways_as_they_are() {
    let mut served = Served::new(&[], &["bytes PUT /a", "PUT /b"]);
    let mut client = served.client();
    let head = "PUT /a HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n";
    client.say(head);
    client
        .0
        .get_mut()
        .write_all(b"3\r\n\xff\n\0\r\n1\r\n\n\r\n0\r\n\r\n")
        .expect("a body");
    let (line, bytes) = served.lines.recv_timeout(LONG).expect("an event");
    assert_eq!(bytes, b"\xff\n\0\n");
    assert!(
        line.contains(r#""name": "http_server.bytes", "watches": [1]"#),
        "{line}"
    );
    assert!(line.contains(r#""body": {"$at": 0}"#), "{line}");
    assert!(line.ends_with(r#""bytes": [4]}"#), "{line}");
    let answer = b"{\"kind\": \"answer\", \"event\": 1, \"answer\": \"respond\", \"with\": {\"status\": 200, \"bytes\": {\"$at\": 0}}, \"bytes\": [3]}\n\n\xfe\0";
    // The line and its bytes come in pieces.
    let (line, last) = answer.split_at(answer.len() - 2);
    for piece in line.chunks(50).chain([last]) {
        let says = served.says.as_mut().expect("its input");
        says.write_all(piece).expect("it listens");
        says.flush().expect("it listens");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        client.read(),
        "HTTP/1.1 200 OK | content-type: application/octet-stream | content-length: 3 | \\n\\xfe\\x00"
    );
    // One without a body has no piece.
    client.say("PUT /a HTTP/1.1\r\nHost: a\r\n\r\n");
    let (event, rest) = served.event();
    assert!(
        rest.contains(r#""body": """#) && !rest.contains("bytes\": ["),
        "{rest}"
    );
    served.answer(event, r#""status": 204"#);
    assert_eq!(client.read(), "HTTP/1.1 204 No Content | ");
    // A text that is none is no event.
    client.say("PUT /b HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\n\r\n");
    client.0.get_mut().write_all(b"\xff").expect("a body");
    assert_eq!(client.read(), plain("400 Bad Request", ""));
    client.say(&get("/c"));
    assert_eq!(client.read(), plain("404 Not Found", ""));
    assert!(served.is_silent());
}

#[test]
fn requests_that_come_together_are_answered_one_behind_another() {
    let mut served = Served::new(&[], &["/{n}"]);
    let mut client = served.client();
    client.say(&[get("/1"), get("/none/x"), get("/2"), get("/3")].concat());
    for n in 1..=3 {
        let (event, rest) = served.event();
        assert!(rest.contains(&format!("\"path\": \"/{n}\"")), "{rest}");
        // The next one waits for the answer to this one.
        assert!(n > 1 || served.is_silent());
        served.answer(event, &format!(r#""status": 200, "text": "{n}""#));
        assert!(client.read().ends_with(&format!("| {n}")));
        if n == 1 {
            assert_eq!(client.read(), plain("404 Not Found", ""));
        }
    }
}

#[test]
fn a_connection_is_kept_where_the_client_wants_it() {
    let mut served = Served::new(&[], &["GET /"]);
    for request in [
        "GET / HTTP/1.0\r\n\r\n",
        "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
        "GET / HTTP/1.1\r\nHost: a\r\nConnection: close\r\n\r\n",
    ] {
        let mut client = served.client();
        client.say(request);
        let (event, _) = served.event();
        served.answer(event, r#""status": 200"#);
        assert_eq!(
            client.read(),
            "HTTP/1.1 200 OK | content-length: 0 | connection: close | "
        );
        assert!(client.is_closed(), "{request:?}");
    }
}

#[test]
fn a_head_request_has_the_head_of_the_answer_alone() {
    let mut served = Served::new(&[], &["GET /"]);
    let mut client = served.client();
    for (path, more) in [("/", ""), ("/a", "")] {
        client.say(&format!("HEAD {path} HTTP/1.1\r\nHost: a\r\n\r\n"));
        if path == "/" {
            let (event, rest) = served.event();
            assert!(rest.contains(r#""method": "HEAD""#), "{rest}");
            served.answer(event, r#""status": 200, "text": "long""#);
            assert_eq!(
                client.read_with(false),
                "HTTP/1.1 200 OK | content-type: text/plain; charset=utf-8 | content-length: 4 | "
            );
        } else {
            let head = plain("404 Not Found", more);
            assert!(
                head.starts_with(client.read_with(false).trim_end_matches(' ')),
                "{head}"
            );
        }
    }
    // What comes behind is the next answer.
    client.say(&get("/b"));
    assert_eq!(client.read(), plain("404 Not Found", ""));
}

#[test]
fn what_no_rule_gives_has_a_status() {
    let served = Served::new(
        &["--max-head", "200", "--max-body", "5"],
        &["GET /a", "POST /a", "/files/{path...}"],
    );
    let long = format!("GET /a HTTP/1.1\r\nHost: a\r\nx: {}", "y".repeat(200));
    for (request, wanted, closes) in [
        (get("/b"), plain("404 Not Found", ""), false),
        (
            "PUT /a HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            plain("405 Method Not Allowed", " | allow: GET, HEAD, POST"),
            false,
        ),
        (get("/files/../a"), plain("400 Bad Request", ""), false),
        (get("/files/%2e%2E/a"), plain("400 Bad Request", ""), false),
        (get("/files/a%2Fb"), plain("400 Bad Request", ""), false),
        (get("/files//etc"), plain("400 Bad Request", ""), false),
        (get("/a?b=%zz"), plain("400 Bad Request", ""), false),
        (
            "OPTIONS * HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            plain("400 Bad Request", ""),
            false,
        ),
        (
            "GET /a HTTP/1.1\r\nHost: a\r\nx: \u{7f}\r\n\r\n".to_owned(),
            last("400 Bad Request", ""),
            true,
        ),
        // Where the next request would begin is not known, or not waited for.
        ("GET /a HTTP/1.1\r\n\r\n".to_owned(), last("400 Bad Request", ""), true),
        (
            "POST /a HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n"
                .to_owned(),
            last("400 Bad Request", ""),
            true,
        ),
        (long, last("431 Request Header Fields Too Large", ""), true),
        (
            "GET /a HTTP/2.0\r\n".to_owned(),
            last("505 HTTP Version Not Supported", ""),
            true,
        ),
        (
            "POST /b HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\n\r\n".to_owned(),
            last("404 Not Found", ""),
            true,
        ),
        (
            "POST /a HTTP/1.1\r\nHost: a\r\nContent-Length: 6\r\n\r\n".to_owned(),
            last("413 Content Too Large", ""),
            true,
        ),
        (
            "POST /a HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n4\r\nabcd\r\n2\r\nef"
                .to_owned(),
            last("413 Content Too Large", ""),
            true,
        ),
    ] {
        let mut client = served.client();
        client.say(&request);
        assert_eq!(client.read(), wanted, "{request:?}");
        if closes {
            assert!(client.is_closed(), "{request:?}");
        } else {
            client.say(&get("/b"));
            assert_eq!(client.read(), plain("404 Not Found", ""), "{request:?}");
        }
    }
    assert!(served.is_silent());
}

/// A value of a header that is no text is none for the rules either.
#[test]
fn a_header_that_is_no_text_is_refused() {
    let served = Served::new(&[], &["GET /"]);
    let mut client = served.client();
    let request = b"GET / HTTP/1.1\r\nHost: a\r\nx: \xe9\r\n\r\n";
    client.0.get_mut().write_all(request).expect("it is taken");
    assert_eq!(client.read(), plain("400 Bad Request", ""));
    assert!(served.is_silent());
}

/// What the host would take for the end of the source is never said to it: the line with what
/// its JSON adds, and the bytes behind it.
#[test]
fn an_event_is_never_longer_than_the_host_takes() {
    let limits = r#", "limits": {"text": 1000}"#;
    let mut served = Served::with(&[], &watches(&["POST /", "bytes PUT /"], limits));
    let send = |served: &Served, method: &str, body: &str| {
        let mut client = served.client();
        let length = body.len();
        client.say(&format!(
            "{method} / HTTP/1.1\r\nHost: a\r\nContent-Length: {length}\r\n\r\n{body}"
        ));
        client
    };
    for (method, body) in [
        ("POST", "a".repeat(1000)),
        ("POST", "a".repeat(1001)),
        // Six bytes each in JSON.
        ("POST", "\u{1}".repeat(200)),
        ("PUT", "a".repeat(1001)),
    ] {
        let mut client = send(&served, method, &body);
        assert_eq!(client.read(), last("413 Content Too Large", ""), "{method}");
        assert!(client.is_closed());
    }
    assert!(served.is_silent());
    // The longest that the host takes.
    let mut client = send(&served, "PUT", &"a".repeat(1000));
    let (line, bytes) = served.lines.recv_timeout(LONG).expect("an event");
    assert!(bytes.len() == 1000 && line.len() < 1000, "{line}");
    let event = line
        .split([' ', ','])
        .nth(4)
        .and_then(|event| event.parse().ok());
    served.answer(event.expect("a number"), r#""status": 200"#);
    assert_eq!(client.read(), "HTTP/1.1 200 OK | content-length: 0 | ");
    let _client = send(&served, "POST", "a");
    let less = served.event().1.len() + r#"{"kind": "event", "event": N, "#.len();
    let _client = send(&served, "POST", &"a".repeat(1000 - less + 1 - 2));
    let (line, _) = served.lines.recv_timeout(LONG).expect("an event");
    assert!(line.len() > 990 && line.len() <= 1000, "{}", line.len());
}

/// The client still sends its body when it is answered, and has the answer all the same: the
/// connection is not broken, as it would be by a close with bytes that nobody read.
#[test]
fn a_client_that_sends_too_much_has_its_answer() {
    let served = Served::new(&[], &["POST /"]);
    for head in ["Content-Length: 20000000", "Transfer-Encoding: chunked"] {
        let mut client = served.client();
        client.say(&format!("POST / HTTP/1.1\r\nHost: a\r\n{head}\r\n\r\n"));
        if head.starts_with('T') {
            client.say("1312d00\r\n");
        }
        client.say(&"a".repeat(20_000_000));
        assert_eq!(client.read(), last("413 Content Too Large", ""), "{head}");
        assert!(client.is_closed(), "{head}");
    }
    assert!(served.is_silent());
}

#[test]
fn a_client_that_asks_for_leave_has_it_before_the_body_comes() {
    let mut served = Served::new(&["--max-body", "5"], &["POST /"]);
    let mut client = served.client();
    let head = |length: u32| {
        format!(
            "POST / HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\nContent-Length: {length}\r\n\r\n"
        )
    };
    client.say(&head(5));
    assert_eq!(client.read(), "HTTP/1.1 100 Continue | ");
    client.say("hello");
    let (event, rest) = served.event();
    assert!(rest.contains(r#""body": "hello""#), "{rest}");
    served.answer(event, r#""status": 200"#);
    assert_eq!(client.read(), "HTTP/1.1 200 OK | content-length: 0 | ");
    // One that is not taken is told so at once.
    client.say(&head(6));
    assert_eq!(client.read(), last("413 Content Too Large", ""));
    assert!(client.is_closed());
}

#[test]
fn each_state_of_a_connection_ends_at_its_time() {
    let options = [
        "--head-within=300ms",
        "--body-within=300ms",
        "--answer-within=300ms",
        "--idle=300ms",
    ];
    let mut served = Served::new(&options, &["POST /"]);
    let after = |began: Instant| {
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(290), "{took:?}");
        assert!(took < Duration::from_secs(50), "{took:?}");
    };
    // Nothing comes, and half a head.
    for said in ["", "POST / HTTP/1.1\r\nHost:"] {
        let began = Instant::now();
        let mut client = served.client();
        client.say(said);
        assert!(client.is_closed(), "{said:?}");
        after(began);
    }
    let mut client = served.client();
    let began = Instant::now();
    client.say("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\na");
    assert_eq!(client.read(), last("408 Request Timeout", ""));
    after(began);
    assert!(client.is_closed());
    // The rules do not answer, and hear that nobody waits for them. What they say later is
    // for nobody, and the connection is as good as before.
    let mut client = served.client();
    let began = Instant::now();
    client.say("POST / HTTP/1.1\r\nHost: a\r\n\r\n");
    let (event, _) = served.event();
    assert_eq!(client.read(), plain("504 Gateway Timeout", ""));
    after(began);
    assert_eq!(
        served.line(),
        format!(r#"{{"kind": "cancel", "event": {event}}}"#)
    );
    client.say("POST / HTTP/1.1\r\nHost: a\r\n\r\n");
    let (next, _) = served.event();
    let began = Instant::now();
    served.answer(event, r#""status": 200"#);
    served.answer(next, r#""status": 201"#);
    assert_eq!(client.read(), "HTTP/1.1 201 Created | content-length: 0 | ");
    assert!(client.is_closed());
    after(began);
}

/// A body has a time of its own, and not what its head has left.
#[test]
fn a_body_may_come_for_longer_than_a_head() {
    let options = ["--head-within=300ms", "--body-within=10m"];
    let served = Served::new(&options, &["POST /"]);
    let mut client = served.client();
    client.say("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\na");
    std::thread::sleep(Duration::from_millis(700));
    client.say("b");
    assert!(served.event().1.contains(r#""body": "ab""#));
}

/// The bytes of a head one by one do not hold a connection for longer than the whole head may
/// take.
#[test]
fn a_head_that_comes_slowly_has_no_more_time() {
    let served = Served::new(&["--head-within=500ms", "--idle=50s"], &["GET /"]);
    let mut client = served.client();
    client.say(&get("/a"));
    assert_eq!(client.read(), plain("404 Not Found", ""));
    let began = Instant::now();
    let mut count = 0;
    while client.0.get_mut().write_all(b"a").is_ok() && began.elapsed() < LONG {
        count += 1;
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        count > 2 && began.elapsed() < Duration::from_secs(30),
        "{count}"
    );
}

#[test]
fn a_client_that_goes_away_takes_its_request_back() {
    // The time of an answer is longer than the test waits for a line.
    let mut served = Served::new(&["--answer-within=10m"], &["GET /"]);
    for half in [false, true] {
        let mut client = served.client();
        client.say(&get("/"));
        let (event, _) = served.event();
        if half {
            client
                .0
                .get_mut()
                .shutdown(Shutdown::Write)
                .expect("it is closed");
        } else {
            drop(client);
        }
        assert_eq!(
            served.line(),
            format!(r#"{{"kind": "cancel", "event": {event}}}"#)
        );
        // The answer comes too late, and is for nobody.
        served.answer(event, r#""status": 200"#);
    }
    // One that has said more than is read ahead. macOS tells of its end only once all of that
    // is read, so there the request stays until its time is over.
    if cfg!(target_os = "macos") {
        return;
    }
    let mut client = served.client();
    client.say(&get("/"));
    let (event, _) = served.event();
    client.say(&"GET /x HTTP/1.1\r\nHost: a\r\n\r\n".repeat(3200));
    std::thread::sleep(Duration::from_millis(100));
    drop(client);
    assert_eq!(
        served.line(),
        format!(r#"{{"kind": "cancel", "event": {event}}}"#)
    );
}

/// What comes of the next requests while one is answered is not taken without an end.
#[test]
fn a_client_cannot_fill_the_memory_while_it_waits() {
    let served = Served::new(&["--answer-within=10m"], &["GET /"]);
    let mut client = served.client();
    client.say(&get("/"));
    served.event();
    let socket = client.0.get_mut();
    let short = Some(Duration::from_millis(500));
    socket.set_write_timeout(short).expect("a time");
    let next = get("/").repeat(1 << 15);
    let said = (0..100).position(|_| socket.write_all(next.as_bytes()).is_err());
    assert!(said.is_some(), "all of it is taken");
}

#[test]
fn only_so_many_connections_are_open() {
    let served = Served::new(&["--max-connections=2"], &["GET /"]);
    let (mut one, mut two, mut three) = (served.client(), served.client(), served.client());
    for client in [&mut one, &mut two] {
        client.say(&get("/a"));
        assert_eq!(client.read(), plain("404 Not Found", ""));
    }
    three.say(&get("/a"));
    let short = Some(Duration::from_millis(300));
    three.0.get_ref().set_read_timeout(short).expect("a time");
    let waits = three.0.fill_buf().expect_err("nobody answers");
    assert!(
        matches!(waits.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut),
        "{waits}"
    );
    three
        .0
        .get_ref()
        .set_read_timeout(Some(LONG))
        .expect("a time");
    drop(one);
    assert_eq!(three.read(), plain("404 Not Found", ""));
}

#[test]
fn what_is_held_together_has_a_bound() {
    let mut served = Served::new(&["--max-held=1000"], &["POST /{n}"]);
    let head = |length: &str| format!("POST /a HTTP/1.1\r\nHost: a\r\n{length}\r\n\r\n");
    // One says that it is more, and the other is.
    let mut client = served.client();
    client.say(&head("Content-Length: 1001"));
    assert_eq!(client.read(), last("503 Service Unavailable", ""));
    let mut client = served.client();
    client.say(&head("Transfer-Encoding: chunked"));
    client.say(&format!(
        "1f4\r\n{}\r\n1f5\r\n{}",
        "a".repeat(500),
        "a".repeat(501)
    ));
    assert_eq!(client.read(), last("503 Service Unavailable", ""));
    // Half of it for one leaves less for another, until the first has gone out.
    let mut one = served.client();
    one.say(&head("Content-Length: 601"));
    one.say(&"a".repeat(600));
    std::thread::sleep(Duration::from_millis(200));
    let mut two = served.client();
    two.say(&head("Content-Length: 500"));
    assert_eq!(two.read(), last("503 Service Unavailable", ""));
    one.say("a");
    let (event, _) = served.event();
    served.answer(event, r#""status": 200"#);
    assert_eq!(one.read(), "HTTP/1.1 200 OK | content-length: 0 | ");
    one.say(&head("Content-Length: 500"));
    one.say(&"a".repeat(500));
    served.event();
}

/// A client that reads slowly has the whole of a long answer. Its time does not run while the
/// program is still at reading what the host said, which takes longer here than the time.
#[test]
fn a_long_answer_waits_for_its_client() {
    let mut served = Served::new(&["--write-within=150ms"], &["GET /"]);
    let long = "a".repeat(LONGER);
    let mut client = served.client();
    for pause in [0, 10] {
        client.say(&get("/"));
        let (event, _) = served.event();
        served.answer(event, &format!(r#""status": 200, "text": "{long}""#));
        // The head is there.
        client.0.fill_buf().expect("an answer");
        std::thread::sleep(Duration::from_millis(pause));
        assert!(client.read().ends_with(&format!(" | {long}")), "{pause}");
    }
}

/// One that takes some of it again and again has as long as that takes.
#[test]
fn a_long_answer_may_take_longer_than_the_time_for_some_of_it() {
    let mut served = Served::new(&["--write-within=1s"], &["GET /"]);
    let long = "a".repeat(LONGER);
    let mut client = served.client();
    client.say(&get("/"));
    let (event, _) = served.event();
    served.answer(event, &format!(r#""status": 200, "text": "{long}""#));
    assert!(client.read_with(false).contains("200 OK"));
    let mut some = vec![0; LONGER / 30];
    for count in 0..30 {
        std::thread::sleep(Duration::from_millis(60));
        let all = client.0.read_exact(&mut some);
        all.unwrap_or_else(|error| panic!("{count}: {error}"));
    }
}

/// One that reads nothing is not waited for.
#[test]
fn an_answer_that_nobody_reads_ends_at_its_time() {
    let mut served = Served::new(&["--write-within=500ms"], &["GET /"]);
    let long = "a".repeat(LONGER);
    let mut client = served.client();
    client.say(&get("/"));
    let (event, _) = served.event();
    served.answer(event, &format!(r#""status": 200, "text": "{long}""#));
    client.0.fill_buf().expect("an answer");
    std::thread::sleep(Duration::from_secs(2));
    let mut rest = Vec::new();
    // The connection is broken, or has an end before that of the answer.
    let _ = client.0.read_to_end(&mut rest);
    assert!(rest.len() < long.len(), "{}", rest.len());
}

/// A client that asks on and on and reads none of the answers is not waited for.
#[test]
fn a_client_that_only_asks_is_closed_at_its_time() {
    let options = ["--write-within=500ms", "--idle=10m", "--head-within=10m"];
    let served = Served::new(&options, &["GET /"]);
    let mut client = served.client();
    let socket = client.0.get_mut();
    let short = Some(Duration::from_millis(100));
    socket.set_write_timeout(short).expect("a time");
    let asks = get("/a").repeat(1000);
    let (began, mut at) = (Instant::now(), 0);
    loop {
        match socket.write(&asks.as_bytes()[at..]) {
            Ok(count) => at = (at + count) % asks.len(),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => break,
        }
        assert!(began.elapsed() < LONG, "it is still open");
    }
}

#[test]
fn an_answer_that_is_none_is_told_to_the_person() {
    let mut served = Served::new(&[], &["GET /{a}"]);
    let mut client = served.client();
    for (said, wanted, told) in [
        (r#""failed": 1"#, "500 Internal Server Error", ""),
        (r#""late": 1, "busy": 1"#, "504 Gateway Timeout", ""),
        (r#""busy": 1"#, "503 Service Unavailable", ""),
        (r#""refused": true"#, "503 Service Unavailable", ""),
        (r#""x": 1"#, "404 Not Found", ""),
        (
            r#""answer": "respond", "with": {"status": 200, "headers": {"a": "b\r\nc: d"}}"#,
            "500 Internal Server Error",
            "cotl-http-server: GET /%0a: the answer of the rule is not sent: the header `a` has a control character",
        ),
    ] {
        client.say(&get("/%0a"));
        let (event, _) = served.event();
        served.say(&format!(
            r#"{{"kind": "answer", "event": {event}, {said}}}"#
        ));
        assert_eq!(client.read(), plain(wanted, ""), "{said}");
        if !told.is_empty() {
            assert_eq!(served.error(), told);
        }
    }
}

/// A client that waits is told, an answer that is there goes out, and one that says nothing
/// holds nobody up.
#[test]
fn the_program_ends_with_its_host_and_at_a_signal() {
    std::thread::scope(|scope| {
        for signal in [None, Some(libc::SIGTERM), Some(libc::SIGINT)] {
            scope.spawn(move || ends_at(signal));
        }
    });
}

fn ends_at(signal: Option<i32>) {
    let mut served = Served::new(&[], &["POST /"]);
    let (_silent, mut waits, mut sends) = (served.client(), served.client(), served.client());
    waits.say("POST / HTTP/1.1\r\nHost: a\r\n\r\n");
    served.event();
    sends.say("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\na");
    std::thread::sleep(Duration::from_millis(100));
    let began = Instant::now();
    let status = match signal {
        Some(signal) => {
            kill(served.child.id(), signal);
            assert_eq!(waits.read(), last("503 Service Unavailable", ""));
            // The port is free while the last answers are on their way.
            let refused = TcpStream::connect(("127.0.0.1", served.port)).map(drop);
            assert!(refused.is_err(), "no connection is taken any more");
            served.child.wait().expect("it ends").code()
        }
        None => served.ends(),
    };
    assert_eq!(status, Some(0), "{signal:?}");
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
    if signal.is_none() {
        assert_eq!(waits.read(), last("503 Service Unavailable", ""));
    }
    assert_eq!(sends.read(), last("503 Service Unavailable", ""));
    let refused = TcpStream::connect(("127.0.0.1", served.port)).map(drop);
    assert!(refused.is_err(), "the port is free");
}

/// An answer that is being sent goes on for its time, and the program does not wait for
/// longer.
#[test]
fn an_answer_is_sent_to_its_end_before_the_program_ends() {
    let mut served = Served::new(&[], &["GET /"]);
    let long = "a".repeat(LONGER);
    let (mut reads, mut stays) = (served.client(), served.client());
    for client in [&mut reads, &mut stays] {
        client.say(&get("/"));
        let (event, _) = served.event();
        served.answer(event, &format!(r#""status": 200, "text": "{long}""#));
        // The head is there.
        client.0.fill_buf().expect("an answer");
    }
    drop(served.says.take());
    assert!(reads.read().ends_with(&format!(" | {long}")));
    let began = Instant::now();
    assert_eq!(served.child.wait().expect("it ends").code(), Some(0));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
}

/// Runs the program to its end, with what the host says first.
fn ended(args: &[&str], first: &str) -> Output {
    let mut child = program().args(args).spawn().expect("it starts");
    let mut says = child.stdin.take().expect("its input");
    // It may have ended.
    let _ = says.write_all(first.as_bytes());
    drop(says);
    child.wait_with_output().expect("it ends")
}

#[test]
fn what_keeps_it_from_its_work_is_told() {
    let taken = TcpListener::bind("127.0.0.1:0").expect("a port");
    let taken = taken.local_addr().expect("its address").to_string();
    let any = "127.0.0.1:0";
    let good = watches(&["GET /"], "");
    for (args, first, said) in [
        (&[][..], good.clone(), "it takes an address and a port"),
        (&["8080"], good.clone(), "\"8080\" is no address"),
        (
            &[taken.as_str()],
            good.clone(),
            "it cannot take connections at 127.0.0.1:",
        ),
        (
            &["192.0.2.1:1"],
            good.clone(),
            "it cannot take connections at 192.0.2.1:1",
        ),
        (&[any], String::new(), "the host has ended before it said"),
        (&[any], "no JSON\n".to_owned(), "none of the protocol"),
        (
            &[any],
            "{\"kind\": \"answer\"}\n".to_owned(),
            "does not say what the rules ask for",
        ),
        (
            &[any],
            good.replace(", \"bytes\": true", ""),
            "it needs a `cotl serve` of 0.2.6 or later",
        ),
        (
            &[any],
            watches(&["GET /a/{b}", "GET /{c}/d"], ""),
            "\"GET /a/{b}\" and \"GET /{c}/d\" both fit a request as \"GET /a/d\"",
        ),
        (
            &[any],
            watches(&["get /a"], ""),
            "\"get /a\": the method \"get\"",
        ),
        (
            &[any],
            good.replace(", \"asked\": \"GET /\"", ""),
            "a rule does not say which requests it asks for",
        ),
    ] {
        let output = ended(args, &first);
        let told = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {told}");
        assert!(
            told.starts_with("cotl-http-server: ") && told.contains(said),
            "{said}: {told}"
        );
        assert_eq!(told.lines().count(), 1, "{told}");
    }
}

#[test]
fn it_prints_its_pack_its_version_and_its_help() {
    let of = |arg: &str| {
        let output = ended(&[arg], "");
        assert!(output.status.success() && output.stderr.is_empty());
        String::from_utf8(output.stdout).expect("a text")
    };
    assert_eq!(of("--pack"), include_str!("../pack.json"));
    assert_eq!(
        of("--version"),
        format!("cotl-http-server {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(of("--help").starts_with("Usage: cotl serve RULES"));
}

/// Two programs have one port, and each takes its part of the connections. Without the
/// option the port is for one alone.
#[cfg(target_os = "linux")]
#[test]
fn programs_may_share_a_port() {
    let mut first = Served::new(&["--share-port"], &["GET /"]);
    let address = format!("127.0.0.1:{}", first.port);
    let alone = ended(&[&address], &watches(&["GET /"], ""));
    assert_eq!(alone.status.code(), Some(2));
    let mut second = program()
        .args(["--share-port", &address])
        .spawn()
        .expect("it starts");
    let mut says = second.stdin.take().expect("its input");
    says.write_all(watches(&["GET /other"], "").as_bytes())
        .expect("it listens");
    let mut told = BufReader::new(second.stderr.take().expect("its errors"));
    let mut line = String::new();
    told.read_line(&mut line).expect("a line");
    assert!(line.contains("listening on"), "{line}");
    let mut by_second = 0;
    for _ in 0..200 {
        let mut client = first.client();
        client.say("PUT / HTTP/1.1\r\nHost: a\r\n\r\n");
        // The second has no rule for the path.
        by_second += i32::from(client.read().contains("404"));
    }
    drop(says);
    second.wait().expect("it ends");
    assert!((1..200).contains(&by_second), "{by_second}");
    assert_eq!(first.ends(), Some(0));
}

/// As many headers and names of a query as fit: each has its place without a look at all the
/// others.
#[test]
fn many_names_take_no_long_time() {
    let mut served = Served::new(&["--max-head=4MiB"], &["GET /"]);
    let mut query = String::new();
    let mut headers = String::new();
    for n in 0..100_000 {
        query += &format!("a{n}&");
        headers += &format!("a{n}:\r\n");
    }
    let mut client = served.client();
    let began = Instant::now();
    client.say(&format!(
        "GET /?{query} HTTP/1.1\r\nHost: a\r\n{headers}\r\n"
    ));
    let (event, _) = served.event();
    served.answer(event, r#""status": 200"#);
    assert_eq!(client.read(), "HTTP/1.1 200 OK | content-length: 0 | ");
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "{:?}",
        began.elapsed()
    );
}
