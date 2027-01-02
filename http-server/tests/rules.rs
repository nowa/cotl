//! The program under the host of `cotl serve`, with the rules that the specification shows.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The specification, and the variable that makes this program the host of a file of rules.
const RFC_0019: &str = include_str!("../../docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md");
const RULES: &str = "COTL_TEST_RULES";

/// A folder of one test, which is gone when the test is over.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let name = format!("cotl-http-server-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir(&folder).expect("a folder of its own");
        Self(folder)
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("the file is written");
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// This is no test: with the variable, the program is `cotl serve RULES -- cotl-http-server`.
#[test]
fn the_host() {
    let Ok(rules) = std::env::var(RULES) else {
        return;
    };
    let source = [env!("CARGO_BIN_EXE_cotl-http-server"), "127.0.0.1:0"];
    let source = source.map(str::to_owned);
    let status = cotl_run::serve(&cotl_run::Serve::default(), &[rules], &source);
    std::process::exit(status.into());
}

struct Served {
    host: Child,
    port: u16,
}

impl Served {
    fn new(rules: &Path, with: impl FnOnce(&mut Command)) -> Self {
        let mut host = Command::new(std::env::current_exe().expect("this program"));
        host.args(["--exact", "the_host", "--nocapture"])
            .env(RULES, rules)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        with(&mut host);
        let mut host = host.spawn().expect("the host");
        let mut told = BufReader::new(host.stderr.take().expect("its errors"));
        let mut line = String::new();
        told.read_line(&mut line).expect("a line");
        // What else the host says is for whoever reads the test that failed.
        std::thread::spawn(move || {
            for line in told.lines().map_while(Result::ok) {
                eprintln!("{line}");
            }
        });
        let port = line.trim_end().rsplit_once("listening on 127.0.0.1:");
        let (_, port) = port.unwrap_or_else(|| panic!("{line}"));
        let port = port.parse().expect("a port");
        Self { host, port }
    }

    /// Sends a request on a connection of its own, and gives the status and the body.
    fn asks(&self, line: &str, header: &str, body: &[u8]) -> String {
        let mut client = TcpStream::connect(("127.0.0.1", self.port)).expect("a connection");
        let within = Some(Duration::from_secs(60));
        client.set_read_timeout(within).expect("a time");
        let length = body.len();
        let head = format!(
            "{line} HTTP/1.1\r\nHost: a\r\nConnection: close\r\n{header}\r\nContent-Length: {length}\r\n\r\n"
        );
        client.write_all(head.as_bytes()).expect("it is taken");
        client.write_all(body).expect("it is taken");
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).expect("an answer");
        let answer = answer.escape_ascii().to_string();
        let (head, body) = answer.split_once("\\r\\n\\r\\n").expect("a head");
        format!("{} {body}", head.split(' ').nth(1).expect("a status"))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.host.kill();
        let _ = self.host.wait();
    }
}

/// The first block of cotl in the section of the source for HTTP.
fn example() -> &'static str {
    let (_, section) = RFC_0019
        .split_once("\n#### The source for HTTP\n")
        .expect("the section");
    let (_, block) = section.split_once("```text\n").expect("a block");
    block.split_once("\n```").expect("its end").0
}

#[test]
fn the_rules_of_the_specification_answer_requests() {
    let scratch = Scratch::new("example");
    scratch.file("http_server.json", include_str!("../pack.json"));
    let rules = scratch.file("hooks.cotl", &format!("{}\n", example()));
    // What the rule starts is no program of the system here.
    let started = scratch.0.join("started");
    let text = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", started.display());
    let program = scratch.file("systemctl", &text);
    std::fs::set_permissions(program, PermissionsExt::from_mode(0o755)).expect("it can be run");
    let path = format!(
        "{}:{}",
        scratch.0.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let served = Served::new(&rules, |host| {
        host.env("PATH", path).env("HOOK_KEY", "key");
    });
    let signed = |body: &str| {
        let value = format!(
            "hex.encode(hash.hmac_sha256(utf8.encode({body:?}), key=utf8.encode(\"key\")))"
        );
        match cotl_core::read_value(&value) {
            Ok(cotl_core::Value::Text(hex)) => format!("x-signature: sha256={hex}"),
            other => panic!("{other:?}"),
        }
    };
    let asks = |line: &str, header: &str, body: &str| served.asks(line, header, body.as_bytes());
    assert_eq!(asks("GET /health", "a: b", ""), "200 ok");
    assert_eq!(asks("POST /deploy/site", "a: b", "{}"), "401 ");
    assert_eq!(
        asks("POST /deploy/site", "x-signature: sha256=zz", "{}"),
        "401 "
    );
    assert_eq!(asks("POST /deploy/site", &signed("other"), "{}"), "401 ");
    assert!(!started.exists());
    assert_eq!(
        asks("POST /deploy/site", &signed("{}"), "{}"),
        "200 {\\\"restarted\\\": \\\"site\\\"}"
    );
    assert_eq!(asks("POST /deploy/other", &signed("{}"), "{}"), "404 ");
    let started = std::fs::read_to_string(started).expect("what was started");
    assert_eq!(started, "--user restart -- site\n");
}

/// A body goes through a rule and back as it is, in the tool as it is built, with what a
/// rule does before it answers.
#[test]
fn a_rule_takes_bytes_and_gives_bytes() {
    let scratch = Scratch::new("bytes");
    scratch.file("http_server.json", include_str!("../pack.json"));
    let rules = scratch.file(
        "files.cotl",
        "place serve pack \"http_server.json\"\n
on http_server.bytes \"PUT /files/{name}\" {
  file.write path.join(script.dir, event.params.name) text=event.body
  return respond(201)
}
on http_server.request \"GET /files/{name}\" {
  let at = path.join(script.dir, event.params.name)
  if not file.exists(at) { return respond(404) }
  return respond(200, bytes=file.bytes(at))
}
on http_server.request \"GET /fails\" => respond(200, text=event.headers[\"x-none\"])
on http_server.request \"GET /sees\" { out.print \"seen\" }
",
    );
    let served = Served::new(&rules, |_| {});
    let body: Vec<u8> = (0..=255).cycle().take(300_000).collect();
    assert_eq!(served.asks("PUT /files/a%20b", "a: b", &body), "201 ");
    assert_eq!(
        std::fs::read(scratch.0.join("a b")).expect("the file"),
        body
    );
    let wanted = format!("200 {}", body.escape_ascii());
    assert!(served.asks("GET /files/a%20b", "a: b", b"") == wanted);
    for (line, wanted) in [
        ("GET /files/none", "404 "),
        ("GET /files/", "404 Not Found"),
        ("PUT /files/%2e%2e", "400 Bad Request"),
        ("GET /fails", "500 Internal Server Error"),
        ("GET /sees", "404 Not Found"),
        ("PUT /sees", "405 Method Not Allowed"),
    ] {
        assert_eq!(served.asks(line, "a: b", b""), wanted, "{line}");
    }
}
