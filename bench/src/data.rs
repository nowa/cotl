//! What the measures work on. It is the same in each run and on each machine: nothing here
//! is asked of the clock or drawn by chance.

use std::fmt::Write as _;

use cotl_core::{Ahead, Limits, Record, Value};

pub(crate) const ITEMS: u32 = 10_000;
pub(crate) const LINES: u32 = 2_000;
pub(crate) const FILES: u32 = 1_000;
pub(crate) const COMMANDS: u32 = 200;

/// Each number is the one before times 48271, modulo 2^31 - 1.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, most: u64) -> u64 {
        self.0 = self.0 * 48271 % 2_147_483_647;
        self.0 % most
    }
}

fn record(fields: &[(&str, Value)]) -> Value {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set((*name).into(), value.clone());
    }
    Value::Record(record)
}

/// The facts of the programs: words of which many are equal, the log of a web server, the
/// files of a folder with their JSON, command lines, and times.
pub(crate) fn facts() -> Vec<(&'static str, Value)> {
    let mut numbers = Numbers(1);
    let names: Vec<Value> = (0..500).map(|i| Value::text(format!("w{i}"))).collect();
    let items = (0..ITEMS).map(|_| names[numbers.below(500) as usize].clone());
    let items = Value::list(items.collect());
    let log = (0..LINES).map(|i| {
        let status = if numbers.below(20) == 0 { 500 } else { 200 };
        Value::text(format!(
            "10.0.{}.{} - - [30/Nov/2026:10:{:02}:{:02}] \"GET /p/{} HTTP/1.1\" {status} {}",
            numbers.below(256),
            numbers.below(256),
            i / 60 % 60,
            i % 60,
            numbers.below(1000),
            numbers.below(5000),
        ))
    });
    let log = Value::list(log.collect());
    let files: Vec<(String, u64, &str)> = (0..FILES)
        .map(|i| {
            let kind = ["file", "folder", "link"][numbers.below(3) as usize];
            (format!("part-{i}.txt"), numbers.below(100_000), kind)
        })
        .collect();
    let written = files.iter().map(|(name, size, kind)| {
        format!(r#"{{"name": "{name}", "size": {size}, "kind": "{kind}"}}"#)
    });
    let written = format!("[{}]", written.collect::<Vec<_>>().join(", "));
    let files = files.iter().map(|(name, size, kind)| {
        record(&[
            ("name", Value::text(name.as_str())),
            ("size", Value::Int(*size as i64)),
            ("kind", Value::text(*kind)),
        ])
    });
    let commands: Vec<Value> = (0..COMMANDS)
        .map(|i| {
            Value::text(match numbers.below(4) {
                0 => format!("cd /srv/app-{i} && git push --force origin main"),
                1 => format!("for f in a b; do echo \"$f\" > out-{i}.txt; done"),
                2 => format!("git commit -m 'part {i}' && git push"),
                _ => format!("cargo test --workspace -- part_{i} 2>&1 | tail -20"),
            })
        })
        .collect();
    let dates = (0..FILES).map(|_| {
        let (hour, minute) = (numbers.below(24), numbers.below(60));
        Value::text(format!(
            "2026-05-{:02}T{hour:02}:{minute:02}:00Z",
            numbers.below(28) + 1
        ))
    });
    vec![
        ("items", items),
        ("log", log),
        ("files", Value::list(files.collect())),
        ("written", Value::text(written)),
        ("commands", Value::list(commands)),
        ("dates", Value::list(dates.collect())),
        ("folder", Value::text("/srv/app/api")),
        (
            "job",
            Value::list(vec![Value::text("zsh"), Value::text("cargo")]),
        ),
        ("mode", Value::text("normal")),
    ]
}

/// The kibibytes of [`stream`].
pub(crate) const STREAM: u32 = 512;

/// The frames of [`stream`]: four in each kibibyte.
pub(crate) const FRAMES: u32 = 4 * STREAM;

/// Bytes as a program sends them: frames of 1 to 503 bytes, before each its length in four.
pub(crate) fn stream() -> Vec<u8> {
    let mut numbers = Numbers(1);
    let mut stream = Vec::with_capacity(STREAM as usize * 1024);
    for _ in 0..FRAMES / 2 {
        // Two frames have 512 bytes together.
        let first = numbers.below(503) as u32 + 1;
        for length in [first, 504 - first] {
            stream.extend(length.to_be_bytes());
            stream.extend((0..length).map(|_| numbers.below(256) as u8));
        }
    }
    stream
}

/// The kibibytes of text in [`PAGE_GZIP`] and in [`PAGE_ZSTD`].
pub(crate) const PAGE: u32 = 64;

/// A page of English text, the head of an RFC of cotl, as zlib writes it at level 6.
pub(crate) const PAGE_GZIP: &[u8] = include_bytes!("page.gz");

/// The same page as zstd writes it at level 3.
pub(crate) const PAGE_ZSTD: &[u8] = include_bytes!("page.zst");

/// The facts as one record of JSON, for the programs in other languages. The stream and the
/// page are texts in base64.
pub(crate) fn as_json() -> String {
    let mut facts = facts();
    for (name, bytes) in [("stream", &*stream()), ("page_gzip", PAGE_GZIP)] {
        let mut written = String::new();
        cotl_core::tools::write_base64(bytes, &mut written);
        facts.push((name, Value::text(written)));
    }
    json(&record(&facts))
}

/// A value of texts and numbers as JSON.
pub(crate) fn json(value: &Value) -> String {
    let written = value.to_json(&Ahead(0), Limits::default());
    written.expect("a value that JSON holds")
}

/// A file as one that a person writes: blocks of a function with its example and an action
/// with a comment, parameters and ten steps.
pub(crate) fn grown(blocks: u32) -> String {
    let mut text = "# Builds targets: each action is a command of this file.\n".to_owned();
    for n in 0..blocks {
        let _ = write!(
            text,
            "\nfn kind_{n}(release) = if release then \"release\" else \"debug\"\n\
             example kind_{n}(true) gives \"release\"\n\n\
             # Builds target {n}.\n\
             action build_{n}(target: text, jobs: int = 1, release: bool = false) {{\n  \
             let kind = kind_{n}(release)\n"
        );
        for step in 0..10 {
            let _ = writeln!(
                text,
                "  proc.run [\"step\", \"{step}\", target, kind, text(jobs)]"
            );
        }
        text.push_str("}\n");
    }
    text
}

/// Rules that keep a table of so many records, and change one of them.
pub(crate) fn table(records: u32) -> String {
    format!(
        r#"keep table = {{}}

on came when event.kind == "fill" {{
  set table = {{(f"session-{{n}}"): {{state: "waits", since: n * 1000, turns: n % 97, title: f"the title of session {{n}}"}} for n in range({records})}}
}}

on came when event.kind == "turn" {{
  set table[event.name].turns += 1
}}
"#
    )
}

/// So many rules on one event, of which one holds for each `kind`.
pub(crate) fn rules(count: u32) -> String {
    let rule = |n| {
        format!("on came when event.kind == \"k{n}\" {{\n  note f\"{{event.name}} came\"\n}}\n")
    };
    (0..count).map(rule).collect::<Vec<_>>().join("\n")
}
