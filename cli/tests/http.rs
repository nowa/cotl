//! The pack `http` (RFC 0018, "The pack http") as a script uses it, against a server of these
//! tests: what goes over the connection, and what the script is given.

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let at = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("cotl-http-{}-{at}-{name}", std::process::id());
        let folder = common::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        fs::write(&path, text).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    /// The names of what lies in it.
    fn names(&self) -> Vec<String> {
        let all = fs::read_dir(&self.0).expect("the folder");
        let name = |one: std::io::Result<fs::DirEntry>| {
            one.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        };
        let mut names: Vec<String> = all.map(name).collect();
        names.sort();
        names
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What the server does on a connection, one after the other. At the end it reads until the
/// other side closes.
#[derive(Clone)]
enum Act {
    /// Takes a request, and answers with these bytes.
    Say(Vec<u8>),
    /// Takes the head of a request, and answers with these bytes before its body is read.
    SayEarly(Vec<u8>),
    /// Takes a request, and closes the connection.
    Drop,
    /// Closes the connection.
    Close,
    /// Reads nothing for so long.
    Rest(Duration),
    /// Closes TLS as it has to be, and the connection.
    #[cfg(feature = "tls")]
    EndTls,
    /// Says to TLS what no answer is: from here on the keys are new.
    #[cfg(feature = "tls")]
    Renew,
    /// TLS begins, with this certificate.
    #[cfg(feature = "tls")]
    Tls(&'static str),
}

fn say(text: &str) -> Act {
    Act::Say(text.as_bytes().to_vec())
}

/// An answer with a body of its length.
fn ok(body: &str) -> Act {
    say(&format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    ))
}

fn redirect(status: u16, to: &str) -> Act {
    say(&format!(
        "HTTP/1.1 {status} There\r\nLocation: {to}\r\nContent-Length: 4\r\n\r\ngone"
    ))
}

trait Wire: Read + Write + Send {
    fn socket(&self) -> &TcpStream;
    #[cfg(feature = "tls")]
    fn end(&mut self) {}
    #[cfg(feature = "tls")]
    fn renew(&mut self) {}
}

impl Wire for TcpStream {
    fn socket(&self) -> &TcpStream {
        self
    }
}

#[cfg(feature = "tls")]
impl Wire for rustls::StreamOwned<rustls::ServerConnection, TcpStream> {
    fn socket(&self) -> &TcpStream {
        &self.sock
    }

    fn end(&mut self) {
        self.conn.send_close_notify();
        let _ = self.flush();
    }

    fn renew(&mut self) {
        self.conn.refresh_traffic_keys().expect("new keys");
        self.flush().expect("they are sent");
    }
}

#[derive(Default)]
struct Told {
    /// Each request, with the number of its connection.
    requests: Vec<(usize, String)>,
    connections: usize,
}

/// A server at a port of this machine.
struct Server {
    port: u16,
    told: Arc<Mutex<Told>>,
}

impl Server {
    /// Each connection has its own acts. One past the last is closed at once, and counted.
    fn new(connections: Vec<Vec<Act>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let told = Arc::new(Mutex::new(Told::default()));
        let of_thread = told.clone();
        // It ends with the process of the tests.
        std::thread::spawn(move || {
            for (at, socket) in listener.incoming().enumerate() {
                let Ok(socket) = socket else {
                    return;
                };
                of_thread.lock().expect("what was told").connections += 1;
                let acts = connections.get(at).cloned().unwrap_or(vec![Act::Close]);
                let told = of_thread.clone();
                std::thread::spawn(move || serves(at, Box::new(socket), acts, &told));
            }
        });
        Self { port, told }
    }

    fn requests(&self) -> Vec<(usize, String)> {
        self.told.lock().expect("what was told").requests.clone()
    }

    /// The requests, each as its first line and its body.
    fn asked(&self) -> Vec<String> {
        let in_short = |(at, request): (usize, String)| {
            let (head, body) = request.split_once("\r\n\r\n").expect("a head");
            let line = head
                .lines()
                .next()
                .expect("a line")
                .trim_end_matches(" HTTP/1.1");
            format!("{at} {line} {body}").trim_end().to_owned()
        };
        self.requests().into_iter().map(in_short).collect()
    }

    fn connections(&self) -> usize {
        self.told.lock().expect("what was told").connections
    }
}

fn serves(at: usize, mut wire: Box<dyn Wire>, acts: Vec<Act>, told: &Mutex<Told>) {
    let within = Some(Duration::from_secs(100));
    wire.socket().set_read_timeout(within).expect("a time");
    let note = |request: Vec<u8>| {
        let request = String::from_utf8_lossy(&request).into_owned();
        told.lock()
            .expect("what was told")
            .requests
            .push((at, request));
    };
    for act in acts {
        match act {
            Act::Say(answer) => {
                let Some(request) = request(&mut *wire, true) else {
                    return;
                };
                note(request);
                // The other side may have closed.
                let _ = wire.write_all(&answer).and_then(|()| wire.flush());
            }
            Act::SayEarly(answer) => {
                let Some(request) = request(&mut *wire, false) else {
                    return;
                };
                note(request);
                let _ = wire.write_all(&answer).and_then(|()| wire.flush());
            }
            Act::Drop => {
                if let Some(request) = request(&mut *wire, true) {
                    note(request);
                }
                return;
            }
            Act::Close => return,
            Act::Rest(time) => std::thread::sleep(time),
            #[cfg(feature = "tls")]
            Act::EndTls => {
                wire.end();
                return;
            }
            #[cfg(feature = "tls")]
            Act::Renew => wire.renew(),
            #[cfg(feature = "tls")]
            Act::Tls(certificate) => {
                let socket = wire.socket().try_clone().expect("the socket");
                let session = rustls::ServerConnection::new(tls::server(certificate));
                let session = session.expect("a session");
                wire = Box::new(rustls::StreamOwned::new(session, socket));
            }
        }
    }
    let _ = std::io::copy(&mut wire, &mut std::io::sink());
}

/// A request, with its body where `whole`, or nothing where the other side has closed.
fn request(wire: &mut dyn Wire, whole: bool) -> Option<Vec<u8>> {
    let mut request = Vec::new();
    let mut byte = [0];
    while !request.ends_with(b"\r\n\r\n") {
        match wire.read(&mut byte) {
            Ok(1) => request.push(byte[0]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
    let head = String::from_utf8_lossy(&request).to_ascii_lowercase();
    let length = head.split_once("content-length: ").and_then(|(_, length)| {
        let length = length.split("\r\n").next()?;
        length.parse::<usize>().ok()
    });
    if let Some(length) = length.filter(|_| whole) {
        let mut body = vec![0; length];
        wire.read_exact(&mut body).ok()?;
        request.extend(body);
    }
    Some(request)
}

/// Sends TERM to a program of a test.
fn ends(pid: u32) {
    let pid = libc::pid_t::try_from(pid).expect("a number of a process");
    // SAFETY: `kill` takes no pointer, and the program is one that the test started and has not
    // waited for yet.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
}

fn cotl() -> Command {
    let mut command = common::command(env!("CARGO_BIN_EXE_cotl"));
    for name in [
        "http_proxy",
        "https_proxy",
        "HTTPS_PROXY",
        "no_proxy",
        "NO_PROXY",
        "SSL_CERT_FILE",
    ] {
        command.env_remove(name);
    }
    command
}

/// What a script prints, and its errors: `steps` are those of its `main`. `PORT` stands for
/// that of the server.
fn run_with(server: &Server, name: &str, steps: &str, with: impl FnOnce(&mut Command)) -> Output {
    let scratch = Scratch::new(name);
    let steps = steps.replace("PORT", &server.port.to_string());
    let script = scratch.file("script.cotl", &format!("action main() {{\n  {steps}\n}}\n"));
    let mut command = cotl();
    command.arg("run").arg(&script).stdin(Stdio::null());
    with(&mut command);
    command.ended()
}

fn run(server: &Server, name: &str, steps: &str) -> Output {
    run_with(server, name, steps, |_| {})
}

fn out(output: &Output) -> String {
    assert!(output.status.success(), "{}", err(output));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Steps that print the code and the message of the failure of a step.
fn failing(step: &str) -> String {
    format!(
        "{step} else {{\n    out.print f\"{{failed.code}}: {{failed.message}}\"\n    return 0\n  }}\n  fail \"it did not fail\""
    )
}

#[test]
fn a_get_sends_a_request_and_gives_the_answer() {
    let answer = "HTTP/1.1 201 Made\r\nX-One: a\r\nContent-Type: text/plain\r\nx-ONE: b\r\nSet-Cookie: a=1, 2\r\nset-cookie: b=2\r\nContent-Length: 5\r\n\r\nh\u{e9}y\n";
    let server = Server::new(vec![vec![say(answer)]]);
    let steps = "http.get \"http://127.0.0.1:PORT/a%20b?c=d#e\" headers={accept: \"text/*\", \"X-Note\": \"n\", none_such: none} as got
  out.print json.text(got)
  out.print len(lines(got.headers[\"set-cookie\"] ?? \"\"))";
    let port = server.port;
    assert_eq!(
        out(&run(&server, "get", steps)),
        format!(
            "{{\"status\": 201, \"url\": \"http://127.0.0.1:{port}/a%20b?c=d#e\", \"headers\": {{\"x-one\": \"a, b\", \"content-type\": \"text/plain\", \"set-cookie\": \"a=1, 2\\nb=2\", \"content-length\": \"5\"}}, \"body\": \"h\u{e9}y\\n\"}}\n2\n"
        )
    );
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        server.requests(),
        [(
            0,
            format!(
                "GET /a%20b?c=d HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\naccept: text/*\r\nx-note: n\r\nuser-agent: cotl/{version}\r\n\r\n"
            )
        )]
    );
}

#[test]
fn a_body_is_sent_as_what_it_is() {
    let server = Server::new(vec![vec![ok("1"); 7]]);
    let steps = "let at = \"http://127.0.0.1:PORT\"
  http.send at body=\"t\u{e9}xt\"
  http.send at body=x\"00ff\" headers={\"Content-Type\": \"image/x\"}
  http.send at json={a: [1, none]} method=\"PUT\" headers={\"user-agent\": \"me\"}
  http.send at method=\"DELETE\"
  http.send at
  http.send at body=\"\" method=\"PATCH\"
  http.bytes at as got
  out.print hex.encode(got.body)";
    assert_eq!(out(&run(&server, "send", steps)), "31\n");
    let all: Vec<String> = server
        .requests()
        .into_iter()
        .map(|(_, request)| request)
        .collect();
    let has = |at: usize, part: &str| assert!(all[at].contains(part), "{part}: {:?}", all[at]);
    // What the file says stands in place of what the host would.
    for (at, name) in [(1, "content-type: "), (2, "user-agent: ")] {
        assert_eq!(all[at].matches(name).count(), 1, "{:?}", all[at]);
    }
    has(0, "POST / HTTP/1.1\r\n");
    has(0, "content-type: text/plain; charset=utf-8\r\n");
    has(0, "content-length: 5\r\n\r\nt\u{e9}xt");
    has(1, "content-type: image/x\r\n");
    has(1, "content-length: 2\r\n\r\n\0");
    has(2, "PUT / HTTP/1.1\r\n");
    has(2, "content-length: 16\r\n\r\n{\"a\": [1, null]}");
    has(2, "user-agent: me\r\n");
    has(2, "content-type: application/json\r\n");
    has(3, "DELETE / HTTP/1.1\r\n");
    assert!(
        !all[3].contains("content-") && !all[6].contains("content-"),
        "{all:?}"
    );
    has(4, "content-length: 0\r\n\r\n");
    assert!(!all[4].contains("content-type"), "{}", all[4]);
    has(5, "PATCH / HTTP/1.1\r\n");
    has(5, "content-type: text/plain; charset=utf-8\r\n");
    has(5, "content-length: 0\r\n\r\n");
    has(6, "GET / HTTP/1.1\r\n");
}

/// A body of any length comes whole, in chunks and up to the end of the connection as well.
#[test]
fn a_long_body_comes_whole() {
    let long = "0123456789abcdef".repeat(1 << 16);
    let chunks: String = (0..16)
        .map(|at| {
            let part = &long[at * (long.len() / 16)..(at + 1) * (long.len() / 16)];
            format!("{:x}\r\n{part}\r\n", part.len())
        })
        .collect();
    let server = Server::new(vec![
        vec![
            ok(&long),
            say(&format!(
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{chunks}0\r\n\r\n"
            )),
            Act::Close,
        ],
        vec![say(&format!("HTTP/1.1 200 OK\r\n\r\n{long}")), Act::Close],
    ]);
    let steps = "for n in range(0, 3) {
    http.get \"http://127.0.0.1:PORT\" as got
    out.write utf8.encode(got.body)
  }";
    let printed = out(&run(&server, "long", steps));
    assert!(printed == long.repeat(3), "{} bytes", printed.len());
}

#[test]
fn what_is_no_text_fails_or_is_replaced() {
    let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\na\xffb".to_vec();
    let server = Server::new(vec![vec![Act::Say(answer); 3]]);
    let steps = format!(
        "http.get \"http://127.0.0.1:PORT\" invalid=\"replace\" as got
  http.bytes \"http://127.0.0.1:PORT\" as raw
  out.print f\"{{got.body}} {{hex.encode(raw.body)}}\"
  {}",
        failing("http.get \"http://127.0.0.1:PORT\" retry 1 wait 1ms")
    );
    assert_eq!(
        out(&run(&server, "no-text", &steps)),
        "a\u{fffd}b 61ff62\nnot_text: what 127.0.0.1 sent is not UTF-8\n"
    );
    // The same would come again, so nobody is asked again.
    assert_eq!(server.requests().len(), 3);
}

#[test]
fn a_status_that_is_not_taken_is_a_failure_with_its_answer() {
    let long = "x".repeat(70_000);
    let server = Server::new(vec![
        vec![
            say("HTTP/1.1 404 No\r\nA: b\r\nContent-Length: 4\r\n\r\ngone"),
            say("HTTP/1.1 404 No\r\nContent-Length: 4\r\n\r\ngone"),
            say(&format!(
                "HTTP/1.1 500 No\r\nContent-Length: 70000\r\n\r\n{long}"
            )),
        ],
        // The rest of the long one was not read, so its connection is not used again.
        vec![say("HTTP/1.1 302 No\r\nContent-Length: 0\r\n\r\n")],
    ]);
    let steps = "http.get \"http://127.0.0.1:PORT/k?key=secret\" else {
    out.print f\"{failed.code}: {failed.message}\"
    out.print json.text(failed.result)
  }
  http.get \"http://127.0.0.1:PORT\" ok=[404] as got
  out.print f\"{got.status} {got.body}\"
  http.bytes \"http://127.0.0.1:PORT\" most=1 else { out.print f\"{failed.code} {len(failed.result.body)}\" }
  http.get \"http://127.0.0.1:PORT\" else { out.print failed.message }";
    let port = server.port;
    assert_eq!(
        out(&run(&server, "status", steps)),
        format!(
            "http_status: 127.0.0.1 answered 404\n{{\"status\": 404, \"url\": \"http://127.0.0.1:{port}/k?key=secret\", \"headers\": {{\"a\": \"b\", \"content-length\": \"4\"}}, \"body\": \"gone\"}}\n404 gone\nhttp_status 65536\n127.0.0.1 answered 302\n"
        )
    );
    assert_eq!(server.connections(), 2);
}

#[test]
fn a_redirect_is_followed_and_what_is_secret_stays_behind() {
    let other = Server::new(vec![vec![redirect(307, "/c"), ok("there")]]);
    let server = Server::new(vec![vec![
        redirect(301, "../b?c"),
        redirect(302, &format!("http://127.0.0.1:{}/b", other.port)),
    ]]);
    let steps = "http.get \"http://127.0.0.1:PORT/a/a\" headers={authorization: \"k\", \"x-api-key\": \"k\", accept: \"text/*\", \"user-agent\": \"me\"} as got
  out.print f\"{got.url} {got.body}\"";
    assert_eq!(
        out(&run(&server, "redirect", steps)),
        format!("http://127.0.0.1:{}/c there\n", other.port)
    );
    assert_eq!(server.asked(), ["0 GET /a/a", "0 GET /b?c"]);
    assert_eq!(other.asked(), ["0 GET /b", "0 GET /c"]);
    for (_, request) in server.requests() {
        assert!(
            request.contains("authorization: k\r\nx-api-key: k\r\n"),
            "{request}"
        );
    }
    for (_, request) in other.requests() {
        assert!(!request.contains('k'), "{request}");
        assert!(
            request.contains("accept: text/*\r\nuser-agent: me\r\n"),
            "{request}"
        );
    }
}

/// A redirect back to the first host does not bring a key back to it: it is the other host
/// that says where the request goes then.
#[test]
fn a_redirect_back_brings_no_key_back() {
    let other = TcpListener::bind("127.0.0.1:0").expect("a port");
    let other_port = other.local_addr().expect("its address").port();
    let server = Server::new(vec![vec![
        redirect(302, &format!("http://127.0.0.1:{other_port}/")),
        ok("back"),
    ]]);
    let back = redirect(302, &format!("http://127.0.0.1:{}/back", server.port));
    std::thread::spawn(move || {
        let (socket, _) = other.accept().expect("a connection");
        serves(0, Box::new(socket), vec![back], &Mutex::default());
    });
    let steps = "http.get \"http://127.0.0.1:PORT/\" headers={authorization: \"k\"} as got
  out.print got.body";
    assert_eq!(out(&run(&server, "back", steps)), "back\n");
    let requests = server.requests();
    assert!(requests[0].1.contains("authorization: k"), "{requests:?}");
    assert!(!requests[1].1.contains("authorization"), "{requests:?}");
}

#[test]
fn a_redirect_has_an_end_and_is_followed_by_a_get_alone() {
    let mut acts = vec![redirect(302, "/again"); 11];
    acts.extend([
        redirect(303, "/b"),
        redirect(301, "/b"),
        redirect(308, "ftp://x/?key=k"),
        redirect(302, "/b c"),
    ]);
    let server = Server::new(vec![acts]);
    let steps = format!(
        "http.get \"http://127.0.0.1:PORT\" else {{ out.print f\"{{failed.code}}: {{failed.message}} {{failed.result.status}}\" }}
  http.send \"http://127.0.0.1:PORT\" else {{ out.print failed.message }}
  http.get \"http://127.0.0.1:PORT\" ok=[301] as got
  out.print got.headers.location
  http.get \"http://127.0.0.1:PORT\" else {{ out.print f\"{{failed.code}}: {{failed.message}}\" }}
  {}",
        failing("http.get \"http://127.0.0.1:PORT\"")
    );
    let of_end = "redirects elsewhere: `url` is an address, and this one";
    assert_eq!(
        out(&run(&server, "many", &steps)),
        format!(
            "http_status: 127.0.0.1 redirected once more after 10 redirects 302\n127.0.0.1 answered 303\n/b\nrefused: 127.0.0.1 {of_end} does not begin with `http://` or `https://`\nrefused: 127.0.0.1 {of_end} has a `\\`, white space, a control character or a character outside ASCII\n"
        )
    );
}

/// The hosts of a place are held to each address that a request comes to.
#[test]
fn a_redirect_does_not_leave_the_hosts_of_the_place() {
    let other = Server::new(Vec::new());
    let server = Server::new(vec![vec![redirect(
        302,
        &format!("http://127.0.0.1:{}/?key=k", other.port),
    )]]);
    let scratch = Scratch::new("hosts");
    let (port, elsewhere) = (server.port, other.port);
    let place = scratch.file(
        "place.json",
        &format!(r#"{{"place": "desk", "level": 3, "packs": ["http", "out"], "hosts": ["127.0.0.1:{port}"]}}"#),
    );
    let steps = failing(&format!("http.get \"http://127.0.0.1:{port}\""));
    let script = scratch.file("script.cotl", &format!("action main() {{\n  {steps}\n}}\n"));
    let refused = format!("the place `desk` does not reach `127.0.0.1:{elsewhere}`");
    let output = cotl().args(["run", "--place", &place, &script]).ended();
    assert_eq!(out(&output), format!("refused: {refused}\n"));
    assert_eq!(other.connections(), 0);
}

#[test]
fn a_connection_is_taken_again() {
    let get = "http.get \"http://127.0.0.1:PORT\"";
    let send = "http.send \"http://127.0.0.1:PORT\" body=\"b\"";
    for (name, connections, steps, asked) in [
        (
            "kept",
            vec![vec![ok("1"); 3]],
            vec![get, send, get],
            vec!["0 GET /", "0 POST / b", "0 GET /"],
        ),
        // The server closes behind an answer, and says so or does not.
        (
            "said",
            vec![
                vec![say(
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
                )],
                vec![ok("1")],
            ],
            vec![get, send],
            vec!["0 GET /", "1 POST / b"],
        ),
        (
            "closed",
            vec![vec![ok("1"), Act::Close], vec![ok("1")]],
            vec![get, "wait 200ms", send],
            vec!["0 GET /", "1 POST / b"],
        ),
        // What comes behind an answer is nobody's.
        (
            "more",
            vec![
                vec![say(
                    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\nHTTP/1.1 200 OK\r\n",
                )],
                vec![ok("1")],
            ],
            vec![get, send],
            vec!["0 GET /", "1 POST / b"],
        ),
        // It breaks as the next request comes: a GET is asked again, once.
        (
            "again",
            vec![vec![ok("1"), Act::Drop], vec![ok("1")]],
            vec![get, get],
            vec!["0 GET /", "0 GET /", "1 GET /"],
        ),
    ] {
        let server = Server::new(connections);
        let output = run(&server, name, &steps.join("\n  "));
        assert!(output.status.success(), "{name}: {}", err(&output));
        assert_eq!(server.asked(), asked, "{name}");
    }
}

/// What may have been done is not asked for again.
#[test]
fn a_request_is_sent_again_only_where_no_harm_can_come_of_it() {
    let get = "http.get \"http://127.0.0.1:PORT\"";
    let cut = "127.0.0.1: the connection ended before the answer did";
    for (name, connections, step, asked) in [
        // On a new connection.
        ("new", vec![vec![Act::Drop]], get, 1),
        // A request with a body, or that is no GET.
        (
            "body",
            vec![vec![ok("1"), Act::Drop]],
            "http.send \"http://127.0.0.1:PORT\" body=\"b\"",
            2,
        ),
        (
            "delete",
            vec![vec![ok("1"), Act::Drop]],
            "http.send \"http://127.0.0.1:PORT\" method=\"DELETE\"",
            2,
        ),
        // A part of an answer has come.
        (
            "part",
            vec![vec![ok("1"), say("HTTP/1.1 2"), Act::Close]],
            get,
            2,
        ),
        // The second time it breaks as well.
        (
            "twice",
            vec![vec![ok("1"), Act::Drop], vec![Act::Drop]],
            get,
            3,
        ),
    ] {
        let first = if asked > 1 {
            format!("{get}\n  ")
        } else {
            String::new()
        };
        // One more connection would have an answer, so a request too many does not fail.
        let server = Server::new([connections, vec![vec![ok("again")]]].concat());
        let output = run(&server, name, &format!("{first}{}", failing(step)));
        let printed = out(&output);
        // A connection that is reset says so.
        assert!(
            printed == format!("unreachable: {cut}\n")
                || printed.starts_with("unreachable: 127.0.0.1: the connection broke: "),
            "{name}: {printed}"
        );
        assert_eq!(server.requests().len(), asked, "{name}");
    }
}

#[test]
fn an_answer_that_is_none_is_unreachable() {
    for (name, answer, why) in [
        ("ssh", "SSH-2.0-x\r\n", "the answer is not HTTP/1.1"),
        (
            "cut",
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nx",
            "the connection ended before the answer did",
        ),
        (
            "two",
            "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            "the answer does not say its length, or in two ways",
        ),
    ] {
        let server = Server::new(vec![vec![say(answer), Act::Close]]);
        let steps = failing("http.get \"http://127.0.0.1:PORT/?key=secret\"");
        assert_eq!(
            out(&run(&server, name, &steps)),
            format!("unreachable: 127.0.0.1: {why}\n"),
            "{name}"
        );
    }
    let long = format!("HTTP/1.1 200 OK\r\na: {}\r\n\r\n", "x".repeat(256 << 10));
    let server = Server::new(vec![vec![say(&long)]]);
    let printed = out(&run(
        &server,
        "heads",
        &failing("http.get \"http://127.0.0.1:PORT\""),
    ));
    assert_eq!(
        printed,
        "unreachable: 127.0.0.1: the headers of the answer have more than 256 KiB\n"
    );
}

#[test]
fn a_host_that_is_not_there_is_unreachable() {
    let gone = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = gone.local_addr().expect("its address").port();
    drop(gone);
    let server = Server::new(Vec::new());
    for (name, address, why) in [
        (
            "closed",
            format!("http://127.0.0.1:{port}"),
            "127.0.0.1 is not reached: Connection refused",
        ),
        (
            "local",
            format!("http://localhost:{port}"),
            "localhost is not reached: Connection refused",
        ),
        // A name that the system refuses without asking anybody.
        (
            "unknown",
            format!("http://{}.test", "a".repeat(70)),
            "aaaaa",
        ),
    ] {
        let steps = failing(&format!("http.get \"{address}\" within=20s"));
        let printed = out(&run(&server, name, &steps));
        assert!(
            printed.starts_with(&format!("unreachable: {why}")),
            "{name}: {printed}"
        );
        if name == "unknown" {
            assert!(printed.ends_with(".test was not found\n"), "{printed}");
        }
    }
}

#[test]
fn a_step_ends_at_its_time_wherever_it_is() {
    let half = "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nx";
    for (name, connections) in [
        ("silent", vec![vec![]]),
        ("half", vec![vec![say(half)]]),
        ("redirected", vec![vec![redirect(302, "/b"), say(half)]]),
    ] {
        let server = Server::new(connections);
        let steps = failing("http.get \"http://127.0.0.1:PORT/?key=k\" within=300ms");
        let began = Instant::now();
        let printed = out(&run(&server, name, &steps));
        assert_eq!(
            printed, "late: 127.0.0.1 took longer than the step waits\n",
            "{name}"
        );
        let took = began.elapsed();
        assert!(took >= Duration::from_millis(300), "{name}");
        assert!(took < Duration::from_secs(60), "{name}: {took:?}");
    }
}

#[test]
fn a_body_has_a_bound() {
    let server = Server::new(vec![vec![ok("12345"), ok("12345")]]);
    let scratch = Scratch::new("bound");
    let place = scratch.file(
        "place.json",
        r#"{"place": "small", "level": 3, "packs": ["http", "out"], "limits": {"text": 1024}}"#,
    );
    let steps = format!(
        "http.get \"http://127.0.0.1:PORT\" most=5 as got
  out.print got.body
  {}",
        failing("http.get \"http://127.0.0.1:PORT\" most=4")
    );
    assert_eq!(
        out(&run(&server, "most", &steps)),
        "12345\nout_of_range: 127.0.0.1 sent more than the 4 bytes of `most`\n"
    );
    // The limit of a text at the place ends the run.
    let long = "x".repeat(1025);
    for (length, fits) in [(1024, true), (1025, false)] {
        let server = Server::new(vec![vec![ok(&long[..length])]]);
        let text = format!(
            "action main() {{\n  http.get \"http://127.0.0.1:{}\" as got\n  out.print len(got.body)\n}}\n",
            server.port
        );
        let script = scratch.file("script.cotl", &text);
        let output = cotl().args(["run", "--place", &place, &script]).ended();
        assert_eq!(output.status.success(), fits, "{}", err(&output));
        if !fits {
            let said = err(&output);
            assert!(
                said.contains("127.0.0.1 sent more than a text may hold here, 1024 bytes"),
                "{said}"
            );
        }
    }
}

const OF_HEY: &str = "fa690b82061edfd2852629aeba8a8977b57e40fcb77d1a7a28b26cba62591204";

#[test]
fn a_file_is_saved_whole_or_not_at_all() {
    let save =
        |more: &str| format!("http.save \"http://127.0.0.1:PORT/f\" to=script.dir + \"/it\"{more}");
    let wrong = OF_HEY.replace('f', "0");
    for (name, act, step, printed, kept) in [
        (
            "fits",
            ok("hey"),
            save(&format!(" sha256=\"{}\"", OF_HEY.to_uppercase())),
            Ok("{\"status\": 200, \"size\": 3}\n"),
            "hey",
        ),
        (
            "wrong",
            ok("hey"),
            save(&format!(" sha256=\"{wrong}\"")),
            Err("bad_input: what 127.0.0.1 sent has the SHA-256 "),
            "old",
        ),
        (
            "cut",
            say("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhey"),
            save(""),
            Err("unreachable: "),
            "old",
        ),
        (
            "status",
            say("HTTP/1.1 404 No\r\nContent-Length: 3\r\n\r\nhey"),
            save(""),
            Err("http_status: "),
            "old",
        ),
        (
            "most",
            ok("hey"),
            save(" most=2"),
            Err("out_of_range: "),
            "old",
        ),
        (
            "late",
            say("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhey"),
            save(" within=300ms"),
            Err("late: "),
            "old",
        ),
    ] {
        let scratch = Scratch::new(name);
        scratch.file("it", "old");
        fs::set_permissions(scratch.0.join("it"), fs::Permissions::from_mode(0o640))
            .expect("a mode");
        let acts = if name == "late" {
            vec![act]
        } else {
            vec![act, Act::Close]
        };
        let server = Server::new(vec![acts]);
        let step = step.replace("PORT", &server.port.to_string());
        let steps = match printed {
            Ok(_) => format!(
                "{step} as got\n  out.print json.text({{status: got.status, size: got.size}})"
            ),
            Err(_) => failing(&step),
        };
        let script = scratch.file("script.cotl", &format!("action main() {{\n  {steps}\n}}\n"));
        let told = out(&cotl().args(["run", &script]).ended());
        match printed {
            Ok(printed) => assert_eq!(told, printed, "{name}"),
            Err(begins) => assert!(told.starts_with(begins), "{name}: {told}"),
        }
        assert_eq!(
            fs::read_to_string(scratch.0.join("it")).expect("the file"),
            kept,
            "{name}"
        );
        // Nothing is left of what was not whole, and the file keeps its mode.
        assert_eq!(scratch.names(), ["it", "script.cotl"], "{name}");
        let mode = fs::metadata(scratch.0.join("it"))
            .expect("the file")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o640, "{name}");
    }
}

/// `http.save` without a body is a GET, and with one it is what its method says.
#[test]
fn a_save_can_send_as_well_and_sets_the_mode() {
    let server = Server::new(vec![vec![
        redirect(302, "/b"),
        ok("hey"),
        ok("hey"),
        ok("hey"),
    ]]);
    let steps = "let to = script.dir + \"/it\"
  http.save \"http://127.0.0.1:PORT/a\" to=to mode=\"600\" as got
  out.print f\"{got.size} {(file.stat(to) ?? {}).mode}\"
  http.save \"http://127.0.0.1:PORT/c\" to=to json=[1]
  http.save \"http://127.0.0.1:PORT/d\" to=to body=\"x\" method=\"PUT\"";
    assert_eq!(out(&run(&server, "save-sends", steps)), "3 600\n");
    assert_eq!(
        server.asked(),
        ["0 GET /a", "0 GET /b", "0 POST /c [1]", "0 PUT /d x"]
    );
}

/// A signal ends a request, and nothing of the file is left.
#[test]
fn a_signal_ends_a_request() {
    let server = Server::new(vec![vec![say(
        "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhey",
    )]]);
    let scratch = Scratch::new("signal");
    let steps = format!(
        "http.save \"http://127.0.0.1:{}\" to=script.dir + \"/it\"",
        server.port
    );
    let script = scratch.file("script.cotl", &format!("action main() {{\n  {steps}\n}}\n"));
    let mut running = cotl().args(["run", &script]).started();
    let until = Instant::now() + Duration::from_secs(60);
    // The file beside its place is there once the head has come.
    while scratch.names().len() < 2 {
        assert!(Instant::now() < until, "no file is begun");
        std::thread::sleep(Duration::from_millis(5));
    }
    ends(running.id());
    assert!(!running.status().success());
    assert_eq!(scratch.names(), ["script.cotl"]);
}

/// What does not fit is said before anything is asked.
#[test]
fn what_does_not_fit_is_told_before_a_request_goes_out() {
    let server = Server::new(Vec::new());
    for (name, step, why) in [
        (
            "scheme",
            "http.get \"ftp\" + \"://x\"",
            "`url` is an address, and this one does not begin with",
        ),
        (
            "user",
            "http.get f\"http://me@127.0.0.1:{PORT}\"",
            "`url` is an address, and this one has a `user@` before its host",
        ),
        (
            "host",
            "http.get AT headers={Host: \"x\"}",
            "the header `host` is the host's, and http.get takes none",
        ),
        (
            "te",
            "http.send AT headers={\"Transfer-Encoding\": \"chunked\"}",
            "the header `transfer-encoding` is the host's",
        ),
        (
            "twice",
            "http.get AT headers={a: \"1\", A: \"2\"}",
            "http.get has the header `a` twice",
        ),
        (
            "name",
            "http.get AT headers={\"a b\": \"1\"}",
            "http.get has a header whose name is none: \"a b\"",
        ),
        (
            "value",
            "http.get AT headers={a: \"secret\\r\\nb: c\"}",
            "the header `a` of http.get has a control character",
        ),
        (
            "both",
            "http.send AT body=\"a\" json=1",
            "http.send takes a `body` or a `json`, and not both",
        ),
        (
            "hash",
            "http.save AT to=\"x\" sha256=\"12\"",
            "`sha256` is 64 hexadecimal digits",
        ),
        (
            "mode",
            "http.save AT to=\"x\" mode=\"9\"",
            "`mode` is octal digits",
        ),
    ] {
        let step = step
            .replace("AT", "f\"http://127.0.0.1:{PORT}\"")
            .replace("{PORT}", &format!("{{{}}}", server.port));
        let printed = out(&run(&server, name, &failing(&step)));
        assert!(
            printed.starts_with(&format!("bad_arguments: {why}")),
            "{name}: {printed}"
        );
        assert!(!printed.contains("secret"), "{printed}");
    }
    assert_eq!(server.connections(), 0);
}

/// The server answers before it has read the body, and closes: its answer is the one of the
/// step, and not that the rest could not be sent.
#[test]
fn an_answer_that_comes_before_all_is_sent_is_the_answer() {
    let refuses = b"HTTP/1.1 413 No\r\nConnection: close\r\nContent-Length: 4\r\n\r\nlong".to_vec();
    let server = Server::new(vec![vec![Act::SayEarly(refuses)]]);
    let steps = "http.send \"http://127.0.0.1:PORT\" body=pad(\"\", 30000000) else { out.print f\"{failed.message} {failed.result.body}\" }";
    assert_eq!(
        out(&run(&server, "early", steps)),
        "127.0.0.1 answered 413 long\n"
    );
}

/// A server that closes with a part of the body unread breaks the connection. What it said
/// before is there to be read at Linux, where other systems may lose it.
#[cfg(target_os = "linux")]
#[test]
fn an_answer_is_read_where_the_body_could_not_be_sent() {
    let refuses = b"HTTP/1.1 413 No\r\nContent-Length: 4\r\n\r\nlong".to_vec();
    let server = Server::new(vec![vec![Act::SayEarly(refuses), Act::Close]]);
    let steps = "http.send \"http://127.0.0.1:PORT\" body=pad(\"\", 30000000) within=20s else { out.print f\"{failed.message}\" }";
    assert_eq!(
        out(&run(&server, "broken", steps)),
        "127.0.0.1 answered 413\n"
    );
}

/// The rest of a body would be taken for the next request, so the connection is not used
/// again where the answer came before all of it was sent.
#[test]
fn a_connection_with_a_part_of_a_request_is_not_taken_again() {
    let early = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\n1".to_vec();
    let rests = Act::Rest(Duration::from_secs(100));
    let server = Server::new(vec![vec![Act::SayEarly(early), rests], vec![ok("2")]]);
    let steps = "http.send \"http://127.0.0.1:PORT\" body=pad(\"\", 30000000)
  http.get \"http://127.0.0.1:PORT\" within=20s as got
  out.print got.body";
    let output = run(&server, "rest", steps);
    assert_eq!(out(&output), "2\n", "{}", err(&output));
}

/// A body that the connection does not take at once goes on once it takes more.
#[test]
fn a_body_waits_for_a_server_that_reads_late() {
    let server = Server::new(vec![vec![Act::Rest(Duration::from_millis(300)), ok("1")]]);
    let steps = "http.send \"http://127.0.0.1:PORT\" body=pad(\"\", 30000000) within=20s as got
  out.print got.body";
    let output = run(&server, "slow", steps);
    assert_eq!(out(&output), "1\n", "{}", err(&output));
    let length = server.requests()[0].1.len();
    assert!(length > 30_000_000, "{length}");
}

/// The uses of a call side by side have a connection each, and none waits for another.
#[test]
fn requests_go_on_side_by_side() {
    // No connection is answered before all four are there.
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let port = listener.local_addr().expect("its address").port();
    std::thread::spawn(move || {
        for _ in 0..2 {
            let sockets: Vec<TcpStream> = (0..4)
                .map(|_| listener.accept().expect("a connection").0)
                .collect();
            for socket in sockets {
                std::thread::spawn(move || {
                    serves(0, Box::new(socket), vec![ok("1")], &Mutex::default());
                });
            }
        }
    });
    for how in ["concurrent", "parallel"] {
        let scratch = Scratch::new(how);
        let text = format!(
            "action _one(n: int) {{\n  http.get \"http://127.0.0.1:{port}\" within=60s as got\n  return got.body\n}}\n\naction main() {{\n  _one n each n in range(0, 4) {how} 4 as got\n  out.print json.text(got)\n}}\n"
        );
        let script = scratch.file("script.cotl", &text);
        let printed = out(&cotl().args(["run", &script]).ended());
        assert_eq!(printed, "[\"1\", \"1\", \"1\", \"1\"]\n");
    }
}

#[test]
fn a_request_goes_by_the_proxy_of_the_environment() {
    let version = env!("CARGO_PKG_VERSION");
    let proxy = Server::new(vec![vec![ok("by proxy")], vec![ok("again")]]);
    let server = Server::new(vec![vec![ok("direct")]]);
    let steps = "http.get \"http://host.test/a?b\" as one
  http.get \"http://host.test:81\" as two
  http.get \"http://127.0.0.1:PORT\" as three
  out.print json.text([one.body, two.body, three.body])";
    let printed = out(&run_with(&server, "proxy", steps, |command| {
        command.env(
            "http_proxy",
            format!("http://me:pw@127.0.0.1:{}/", proxy.port),
        );
    }));
    assert_eq!(printed, "[\"by proxy\", \"again\", \"direct\"]\n");
    let login = "proxy-authorization: Basic bWU6cHc=";
    let requests = proxy.requests();
    assert_eq!(
        requests[0].1,
        format!(
            "GET http://host.test/a?b HTTP/1.1\r\nhost: host.test\r\nuser-agent: cotl/{version}\r\n{login}\r\n\r\n"
        )
    );
    // The two go to one proxy and to two ports of a host, so they have a connection each.
    assert_eq!(proxy.connections(), 2);
    assert!(
        !server.requests()[0].1.contains("proxy"),
        "{:?}",
        server.requests()
    );
}

#[test]
fn a_variable_that_names_no_proxy_is_told_without_what_it_holds() {
    let server = Server::new(Vec::new());
    for address in ["me:pw@127.0.0.1:1", "socks5://me:pw@127.0.0.1:1"] {
        let steps = failing("http.get \"http://host.test\"");
        let output = run_with(&server, "no-proxy", &steps, |command| {
            command.env("http_proxy", address);
        });
        assert_eq!(
            out(&output),
            "unreachable: `http_proxy` names no proxy as `http://HOST:PORT`\n"
        );
    }
}

/// A run that is recorded is played again without a network, and a dry run asks nobody.
#[test]
fn a_recording_has_the_answers() {
    let server = Server::new(vec![vec![ok("there")]]);
    let scratch = Scratch::new("recorded");
    let text = format!(
        "action main() {{\n  http.bytes \"http://127.0.0.1:{}\" as got\n  out.print f\"{{got.status}} {{hex.encode(got.body)}}\"\n}}\n",
        server.port
    );
    let script = scratch.file("script.cotl", &text);
    let record = scratch.0.join("record.json");
    let record = record.to_str().expect("a path");
    let first = out(&cotl().args(["run", "--record", record, &script]).ended());
    assert_eq!(first, "200 7468657265\n");
    let again = out(&cotl().args(["run", "--replay", record, &script]).ended());
    assert!(again.contains(first.trim_end()), "{again}");
    let assume = "http.bytes={status: 200, body: x\"61\"}";
    let dry = ["run", "--dry-run", "--assume", assume, &script];
    let dry = out(&cotl().args(dry).ended());
    assert!(
        dry.contains("http.bytes") && dry.contains("200 61"),
        "{dry}"
    );
    assert_eq!(server.requests().len(), 1);
}

#[test]
fn a_rule_asks_over_the_network_as_a_script_does() {
    let server = Server::new(vec![vec![ok("there")]]);
    let scratch = Scratch::new("rule");
    let text = format!(
        "on clock.tick 50ms {{\n  http.get \"http://127.0.0.1:{}\" as got\n  file.write script.dir + \"/it\" text=got.body\n  wait 1h\n}}\n",
        server.port
    );
    let rules = scratch.file("rules.cotl", &text);
    let mut running = cotl().args(["serve", &rules]).started();
    let until = Instant::now() + Duration::from_secs(60);
    let it = scratch.0.join("it");
    while fs::read_to_string(&it).unwrap_or_default() != "there" {
        assert!(Instant::now() < until, "the rule wrote no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
    ends(running.id());
    running.status();
}

#[cfg(feature = "tls")]
mod tls {
    use super::*;
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};

    fn at(name: &str) -> String {
        format!("{}/tests/http/{name}.pem", env!("CARGO_MANIFEST_DIR"))
    }

    pub(super) fn server(certificate: &str) -> Arc<rustls::ServerConfig> {
        #[expect(deprecated, reason = "the tests take the whole of it")]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let chain = CertificateDer::pem_file_iter(at(certificate)).expect("the certificate");
        let chain = chain
            .collect::<Result<Vec<_>, _>>()
            .expect("the certificate");
        let key = format!("{}/tests/http/host.key", env!("CARGO_MANIFEST_DIR"));
        let key = PrivateKeyDer::from_pem_file(key).expect("the key");
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .expect("the versions")
            .with_no_client_auth()
            .with_single_cert(chain, key);
        Arc::new(config.expect("a server"))
    }

    fn trusting(command: &mut Command) {
        command.env("SSL_CERT_FILE", at("root"));
    }

    #[test]
    fn https_is_spoken_with_a_host_whose_certificate_is_its_own() {
        let server = Server::new(vec![
            vec![Act::Tls("host"), ok("1"), ok("2"), Act::EndTls],
            vec![Act::Tls("host"), ok("3")],
        ]);
        let steps = "http.get \"https://127.0.0.1:PORT/a\" as one
  http.send \"https://127.0.0.1:PORT/b\" body=\"b\" as two
  wait 200ms
  http.send \"https://127.0.0.1:PORT/c\" as three
  http.get \"https://localhost:PORT/d\" within=100ms else { out.print failed.code }
  out.print json.text([one.body, two.body, three.body])";
        let printed = out(&run_with(&server, "https", steps, trusting));
        assert!(printed.ends_with("[\"1\", \"2\", \"3\"]\n"), "{printed}");
        assert_eq!(
            server.asked()[..3],
            ["0 GET /a", "0 POST /b b", "1 POST /c"]
        );
    }

    /// TLS may say something while nobody asks, and the connection is as good as before.
    #[test]
    fn a_connection_is_taken_again_where_tls_has_spoken() {
        // It is said behind the answer, and not together with it.
        let rest = Act::Rest(Duration::from_millis(50));
        let acts = vec![Act::Tls("host"), ok("1"), rest, Act::Renew, ok("2")];
        let server = Server::new(vec![acts]);
        let get = "http.get \"https://127.0.0.1:PORT\" within=20s as got
  out.print got.body";
        let steps = format!("{get}\n  wait 400ms\n  {get}");
        let output = run_with(&server, "renew", &steps, trusting);
        assert_eq!(out(&output), "1\n2\n", "{}", err(&output));
        assert_eq!(server.connections(), 1);
    }

    #[test]
    fn a_certificate_is_held_to_account() {
        for (name, certificate, root, why) in [
            (
                "issuer",
                "host",
                None,
                "no root that is trusted here has signed it",
            ),
            ("other", "other", Some("root"), "it is of another host"),
            ("expired", "expired", Some("root"), "it has expired"),
        ] {
            let server = Server::new(vec![vec![Act::Tls(certificate), ok("1")]]);
            let steps = failing("http.get \"https://127.0.0.1:PORT/?key=k\"");
            let printed = out(&run_with(&server, name, &steps, |command| {
                // Where it names none, a root of somebody else is the only one.
                command.env("SSL_CERT_FILE", at(root.unwrap_or("other")));
            }));
            assert_eq!(
                printed,
                format!("unreachable: 127.0.0.1: its certificate is not accepted: {why}\n"),
                "{name}"
            );
            assert!(
                server.requests().is_empty(),
                "{name}: nothing is asked of such a host"
            );
        }
    }

    #[test]
    fn without_a_root_the_file_that_may_name_some_is_told() {
        let server = Server::new(vec![vec![Act::Tls("host")]; 2]);
        let scratch = Scratch::new("roots");
        let empty = scratch.file("empty.pem", "nothing\n");
        for (file, why) in [
            (
                empty.as_str(),
                "no root certificate was found: `SSL_CERT_FILE` names a PEM file that has some",
            ),
            (
                "/nonexistent/x.pem",
                "the certificates of `SSL_CERT_FILE`, /nonexistent/x.pem, cannot be read: ",
            ),
        ] {
            let steps = failing("http.get \"https://127.0.0.1:PORT\"");
            let printed = out(&run_with(&server, "no-roots", &steps, |command| {
                command.env("SSL_CERT_FILE", file);
            }));
            assert!(
                printed.starts_with(&format!("unreachable: {why}")),
                "{printed}"
            );
        }
    }

    /// An end that the host did not say may have cut the answer.
    #[test]
    fn an_answer_up_to_the_end_of_tls_needs_that_end() {
        for (name, end, printed) in [
            ("told", Act::EndTls, "whole\n"),
            (
                "cut",
                Act::Close,
                "unreachable: 127.0.0.1: the connection ended before the answer did\n",
            ),
        ] {
            let server = Server::new(vec![vec![
                Act::Tls("host"),
                say("HTTP/1.1 200 OK\r\n\r\nwhole"),
                end,
            ]]);
            let steps = "http.get \"https://127.0.0.1:PORT\" as got else {
    out.print f\"{failed.code}: {failed.message}\"
    return 0
  }
  out.print got.body";
            assert_eq!(
                out(&run_with(&server, name, steps, trusting)),
                printed,
                "{name}"
            );
        }
    }

    #[test]
    fn https_goes_through_a_proxy_that_does_not_see_it() {
        let version = env!("CARGO_PKG_VERSION");
        let yes = say("HTTP/1.1 200 Yes\r\n\r\n");
        let proxy = Server::new(vec![
            vec![yes, Act::Tls("host"), ok("1"), ok("2")],
            vec![say("HTTP/1.1 407 No\r\nContent-Length: 0\r\n\r\n")],
        ]);
        let steps = format!(
            "http.get \"https://host.test/a\" as one
  http.get \"https://host.test/b\" as two
  out.print json.text([one.body, two.body])
  {}",
            failing("http.get \"https://other.test/?key=k\"")
        );
        let printed = out(&run_with(&proxy, "connect", &steps, |command| {
            trusting(command);
            command.env(
                "HTTPS_PROXY",
                format!("http://me:pw@127.0.0.1:{}", proxy.port),
            );
        }));
        assert_eq!(
            printed,
            "[\"1\", \"2\"]\nunreachable: the proxy does not pass on to other.test: it answered 407\n"
        );
        let requests: Vec<String> = proxy
            .requests()
            .into_iter()
            .map(|(_, request)| request)
            .collect();
        assert_eq!(
            requests[0],
            format!(
                "CONNECT host.test:443 HTTP/1.1\r\nhost: host.test:443\r\nuser-agent: cotl/{version}\r\nproxy-authorization: Basic bWU6cHc=\r\n\r\n"
            )
        );
        assert_eq!(
            requests[1],
            format!("GET /a HTTP/1.1\r\nhost: host.test\r\nuser-agent: cotl/{version}\r\n\r\n")
        );
    }

    /// A long body goes both ways through TLS, with more of it held back than one write takes.
    #[test]
    fn a_long_body_goes_both_ways_through_tls() {
        let long = "x".repeat(3_000_000);
        let server = Server::new(vec![vec![Act::Tls("host"), ok(&long)]]);
        let steps = "http.send \"https://127.0.0.1:PORT\" body=pad(\"\", 3000000) as got
  out.print len(got.body)";
        assert_eq!(
            out(&run_with(&server, "long-tls", steps, trusting)),
            "3000000\n"
        );
        let requests = server.requests();
        let (_, body) = requests[0].1.split_once("\r\n\r\n").expect("a head");
        assert_eq!(body.len(), 3_000_000);
    }
}
