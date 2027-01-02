//! Browser WebAssembly analysis engine for `cotl.dev`.
//!
//! Built directly on [`cotl_core`] with zero external dependencies and zero `unsafe`
//! blocks. The crate root denies `unsafe_code`; only [`ffi`] permits `unsafe_code`
//! for Rust 2024's `#[unsafe(no_mangle)]` export attributes over reusable linear-memory
//! byte buffers.

#![deny(unsafe_code)]

use std::path::Path;
use std::rc::Rc;
use std::sync::LazyLock;

use cotl_core::tools::{Assumed, LIST_WRITTEN, ops};
use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, ListedUse, Loaded, Pack,
    Place, Record, SaidPlace, Time, Tried, UseError, Used, Value, action_heads, laid_out, load,
    said,
};
use cotl_lsp::{Server, Tool};

const PACK_CLOCK: &str = include_str!("../../std/packs/clock.json");
const PACK_ENV: &str = include_str!("../../std/packs/env.json");
const PACK_FILE: &str = include_str!("../../std/packs/file.json");
const PACK_FILES: &str = include_str!("../../run/packs/files.json");
const PACK_PROC: &str = include_str!("../../run/packs/proc.json");
const PACK_OUT: &str = include_str!("../../run/packs/out.json");
const PACK_SCRIPT: &str = include_str!("../../run/packs/script.json");
const PACK_ASK: &str = include_str!("../../run/packs/ask.json");
const PACK_HTTP: &str = include_str!("../../run/packs/http.json");
const PLACE_RUN: &str = include_str!("../../run/place.json");

const PACK_COTTY: &str = r#"{
  "pack": "cotty",
  "version": 0,
  "facts": [
    {"name": "cwd", "description": "Working folder of the focused session.", "type": {"type": "string"}},
    {"name": "session", "description": "Identifier of the focused session.", "type": {"type": "string"}},
    {"name": "state", "description": "Observed terminal state (prompt, running, input, password).", "type": {"type": "string"}},
    {"name": "program", "description": "Foreground program name.", "type": {"type": "string"}},
    {"name": "job", "description": "Process names in the foreground job.", "type": {"type": "array", "items": {"type": "string"}}},
    {"name": "panes", "description": "Number of panes in the active tab.", "type": {"type": "integer"}},
    {"name": "zoomed", "description": "Whether the active pane is zoomed.", "type": {"type": "boolean"}},
    {"name": "alt_screen", "description": "Whether the alternate screen is active.", "type": {"type": "boolean"}},
    {"name": "pane.left", "description": "Whether a pane stands to the left.", "type": {"type": "boolean"}},
    {"name": "pane.right", "description": "Whether a pane stands to the right.", "type": {"type": "boolean"}},
    {"name": "agent.app", "description": "Agent application name (claude, codex).", "type": {"type": "string"}},
    {"name": "agent.state", "description": "Agent turn state (idle, working, blocked, done).", "type": {"type": "string"}},
    {"name": "var.*", "description": "Session user variables set via OSC 1337.", "type": {"type": "string"}}
  ],
  "actions": [
    {"name": "ask.text", "description": "Prompts the user for a line of text.", "effect": ["asks"],
     "params": {"type": "object", "properties": {"title": {"type": "string"}, "initial": {"type": "string"}}, "required": ["title"]},
     "returns": {"type": "string"}},
    {"name": "ask.pick", "description": "Opens a keyboard modal picker.", "effect": ["asks", "starts"],
     "params": {"type": "object", "properties": {"title": {"type": "string"}, "options": {"type": "array"}, "command": {"type": "array", "items": {"type": "string"}}}, "required": ["title"]},
     "returns": {"type": "string"}},
    {"name": "tab.new", "description": "Opens a new tab.", "effect": ["starts"], "params": {"type": "object", "properties": {"folder": {"type": "string"}, "name": {"type": "string"}, "on": {"type": "string"}, "command": {"type": "array", "items": {"type": "string"}}}}},
    {"name": "tab.rename", "description": "Renames the current tab.", "effect": [], "params": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]}},
    {"name": "pane.focus", "description": "Moves focus to an adjacent pane.", "effect": [], "params": {"type": "object", "properties": {"to": {"type": "string"}, "wrap": {"type": "boolean"}}, "required": ["to"]}},
    {"name": "pane.split", "description": "Splits the current pane.", "effect": ["starts"], "params": {"type": "object", "properties": {"direction": {"type": "string"}, "on": {"type": "string"}, "command": {"type": "array", "items": {"type": "string"}}}}},
    {"name": "popup.open", "description": "Opens a transient floating pane.", "effect": ["starts"], "params": {"type": "object", "properties": {"command": {"type": "array", "items": {"type": "string"}}, "width": {"type": "string"}, "height": {"type": "string"}}, "required": ["command"]}},
    {"name": "notice.show", "description": "Displays a non-blocking notice.", "effect": [], "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "text.send", "description": "Types literal bytes into the session.", "effect": ["types"], "main": "text", "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
    {"name": "inbox.open", "description": "Opens the cross-device inbox.", "effect": []}
  ],
  "events": [
    {"name": "agent", "description": "An agent session changed state.", "fields": {"type": "object"}},
    {"name": "command", "description": "A shell command finished.", "fields": {"type": "object"}},
    {"name": "request", "description": "An agent opened a permission request.", "fields": {"type": "object"},
     "combine": ["deny", "allow"],
     "answers": [
       {"name": "deny", "main": "text", "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ]}
  ]
}"#;

const PACK_HOOKS: &str = r#"{
  "pack": "hooks",
  "version": 0,
  "events": [
    {"name": "http.get", "description": "An HTTP GET request arrived.", "asked_for": {"type": "string"}, "fields": {"type": "object"},
     "combine": "first",
     "answers": [{"name": "respond", "main": "status", "params": {"type": "object", "properties": {"status": {"type": "integer"}, "text": {"type": "string"}}, "required": ["status"]}}]},
    {"name": "http.post", "description": "An HTTP POST request arrived.", "asked_for": {"type": "string"}, "fields": {"type": "object"},
     "combine": "first",
     "answers": [{"name": "respond", "main": "status", "params": {"type": "object", "properties": {"status": {"type": "integer"}, "text": {"type": "string"}}, "required": ["status"]}}]}
  ]
}"#;

const WRITTEN_LIMIT: usize = 65_536;
const FIX_ROUNDS: usize = 4;

static BASE_PACKS: LazyLock<Vec<Pack>> = LazyLock::new(|| {
    [
        PACK_CLOCK,
        PACK_ENV,
        PACK_FILE,
        PACK_FILES,
        PACK_PROC,
        PACK_OUT,
        PACK_SCRIPT,
        PACK_ASK,
    ]
    .into_iter()
    .map(|raw| Pack::from_json(raw).expect("valid built-in pack"))
    .collect()
});

static COTTY_PACK: LazyLock<Pack> =
    LazyLock::new(|| Pack::from_json(PACK_COTTY).expect("valid cotty pack"));

static HOOKS_PACK: LazyLock<Pack> =
    LazyLock::new(|| Pack::from_json(PACK_HOOKS).expect("valid hooks pack"));

static HOST_LEVEL1: LazyLock<Host> = LazyLock::new(|| {
    let place_json = r#"{
      "place": "key",
      "level": 1,
      "packs": ["clock", "env", "file", "cotty"],
      "only": ["clock.now", "env", "file.exists", "cwd", "session", "state", "program", "job", "panes", "zoomed", "alt_screen", "pane.*", "agent.*", "var.*"],
      "keeps": false,
      "units": 10000
    }"#;
    let packs = vec![
        BASE_PACKS[0].clone(),
        BASE_PACKS[1].clone(),
        BASE_PACKS[2].clone(),
        COTTY_PACK.clone(),
    ];
    Host::new(Place::from_json(place_json).expect("level1 place"), packs)
        .expect("level1 host")
        .worked_out()
});

static HOST_COTTY: LazyLock<Host> = LazyLock::new(|| {
    let place_json = r#"{
      "place": "cotty",
      "level": 2,
      "packs": ["clock", "env", "file", "cotty"],
      "keeps": true,
      "units": 1000000,
      "calls": 1000
    }"#;
    let packs = vec![
        BASE_PACKS[0].clone(),
        BASE_PACKS[1].clone(),
        BASE_PACKS[2].clone(),
        COTTY_PACK.clone(),
    ];
    Host::new(Place::from_json(place_json).expect("cotty place"), packs)
        .expect("cotty host")
        .worked_out()
});

static HOST_RUN: LazyLock<Host> = LazyLock::new(|| {
    // The rules of the playground answer requests, and the events of that pack have names
    // of this one, which is then not there at `cotl serve` either.
    let mut packs = BASE_PACKS.clone();
    packs.push(Pack::from_json(PACK_HTTP).expect("valid built-in pack"));
    Host::new(Place::from_json(PLACE_RUN).expect("run place"), packs)
        .expect("run host")
        .worked_out()
});

/// Minimal RFC 8259 JSON writer for deterministic, allocation-frugal output.
#[derive(Debug, Default)]
struct Json {
    buf: String,
}

impl Json {
    fn with_capacity(cap: usize) -> Self {
        Self {
            buf: String::with_capacity(cap),
        }
    }

    fn finish(self) -> String {
        self.buf
    }

    fn str(&mut self, value: &str) {
        write_escaped(&mut self.buf, value);
    }

    fn bool(&mut self, value: bool) {
        self.buf.push_str(if value { "true" } else { "false" });
    }

    fn num(&mut self, value: impl std::fmt::Display) {
        use std::fmt::Write as _;
        let _ = write!(self.buf, "{value}");
    }

    fn null(&mut self) {
        self.buf.push_str("null");
    }

    fn raw(&mut self, json_fragment: &str) {
        self.buf.push_str(json_fragment);
    }

    fn object(&mut self, build: impl FnOnce(&mut JsonObject<'_>)) {
        self.buf.push('{');
        let mut obj = JsonObject {
            json: self,
            first: true,
        };
        build(&mut obj);
        self.buf.push('}');
    }

    fn array(&mut self, build: impl FnOnce(&mut JsonArray<'_>)) {
        self.buf.push('[');
        let mut arr = JsonArray {
            json: self,
            first: true,
        };
        build(&mut arr);
        self.buf.push(']');
    }
}

#[derive(Debug)]
struct JsonObject<'a> {
    json: &'a mut Json,
    first: bool,
}

impl JsonObject<'_> {
    fn key(&mut self, name: &str) -> &mut Json {
        if !self.first {
            self.json.buf.push_str(", ");
        }
        self.first = false;
        self.json.str(name);
        self.json.buf.push_str(": ");
        self.json
    }
}

#[derive(Debug)]
struct JsonArray<'a> {
    json: &'a mut Json,
    first: bool,
}

impl JsonArray<'_> {
    fn item(&mut self) -> &mut Json {
        if !self.first {
            self.json.buf.push_str(", ");
        }
        self.first = false;
        self.json
    }
}

fn write_escaped(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[derive(Debug)]
struct VirtualFiles;

impl Files for VirtualFiles {
    fn used(&mut self, _from: &str, path: &str) -> Result<Used, UseError> {
        match path {
            "lib/pictures.cotl" => Ok(Used {
                name: "lib/pictures.cotl".to_owned(),
                text: "fn small(p) = f\"{path.parent(p)}/{path.stem(p)}.small.{path.ext(p)}\"\n\
                       example small(\"img/cat.jpg\") gives \"img/cat.small.jpg\"\n"
                    .to_owned(),
            }),
            "lib/ver.cotl" => Ok(Used {
                name: "lib/ver.cotl".to_owned(),
                text: "fn clean(tag) = if tag starts \"v\" then slice(tag, 1, len(tag)) else tag\n\
                       example clean(\"v1.4.0\") gives \"1.4.0\"\n"
                    .to_owned(),
            }),
            other => Err(format!(
                "browser playground mounts `lib/pictures.cotl` and `lib/ver.cotl`; `{other}` is not mounted"
            )
            .into()),
        }
    }
}

#[derive(Debug)]
struct PlaygroundFacts<'a> {
    given: &'a Record,
    of_calls: &'a Assumed,
}

impl Facts for PlaygroundFacts<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        if let Some(given) = self.of_calls.of_fact(name, args) {
            return given.clone();
        }
        if let Some(val) = self.given.get_str(name) {
            return Ok(val.clone());
        }
        if let Some(missed) = self.of_calls.missed_fact(name, args) {
            return Err(Failure::new(FailureCode::NotThere, missed));
        }
        Ok(match name {
            "cwd" => Value::text("/srv/cotty"),
            "session" => Value::text("work/s1"),
            "state" => Value::text("prompt"),
            "program" => Value::text("zsh"),
            "job" => Value::list(vec![Value::text("zsh"), Value::text("cargo")]),
            "panes" => Value::Int(2),
            "zoomed" | "alt_screen" => Value::bool(false),
            "pane.left" | "pane.right" => Value::bool(true),
            "agent.app" => Value::text("claude"),
            "agent.state" => Value::text("blocked"),
            "clock.now" => Time::at(1_797_800_000_000_000).map_or(Value::None, Value::Time),
            "file.exists" | "file.is_dir" => Value::bool(false),
            "env" => Value::None,
            other if other.starts_with("var.") => Value::text("main.rs"),
            _ => {
                return Err(Failure::new(
                    FailureCode::NotThere,
                    format!("fact `{name}` has no assumed value"),
                ));
            }
        })
    }
}

fn build_serve_host(line_event: &str) -> Host {
    let mut escaped = String::new();
    write_escaped(&mut escaped, line_event);
    let lines_pack_json = format!(
        "{{\"pack\": \"lines\", \"version\": 0, \"events\": \
          [{{\"name\": {escaped}, \"description\": \"A line from the event source.\", \"fields\": {{\"type\": \"object\"}}}}]}}"
    );
    let place_json = format!(
        "{{\"place\": \"serve\", \"level\": 2, \
          \"packs\": [\"clock\", \"env\", \"file\", \"files\", \"proc\", \"out\", \"script\", \"cotty\", \"hooks\", \"lines\"], \
          \"only\": [\"clock.*\", \"env\", \"file.*\", \"proc.*\", \"out.*\", \
                     \"script.path\", \"script.dir\", \"script.here\", \"script.cwd\", \"script.os\", \"script.arch\", \
                     \"cwd\", \"session\", \"state\", \"program\", \"job\", \"panes\", \"zoomed\", \"alt_screen\", \
                     \"pane.*\", \"agent.*\", \"var.*\", \"ask.*\", \"tab.*\", \"popup.*\", \"notice.*\", \
                     \"text.send\", \"inbox.open\", \"agent\", \"command\", \"request\", \"http.*\", {escaped}], \
          \"keeps\": true, \"units\": 10000000, \"calls\": 10000, \"parallel\": 64}}"
    );
    let mut packs = BASE_PACKS.clone();
    packs.push(COTTY_PACK.clone());
    packs.push(HOOKS_PACK.clone());
    packs.push(Pack::from_json(&lines_pack_json).expect("valid lines pack"));
    Host::new(Place::from_json(&place_json).expect("serve place"), packs)
        .expect("serve host")
        .worked_out()
}

#[derive(Debug)]
struct SelectedHost {
    host: Host,
    label: &'static str,
    level: u8,
    keeps: bool,
}

fn resolve_host(mode: &str, source: &str) -> SelectedHost {
    let declared = said(source);
    let line_event = declared
        .as_ref()
        .and_then(|s| s.lines.as_ref().map(|p| p.text.as_str()))
        .filter(|name| !name.is_empty())
        .unwrap_or("journal");

    let effective = if mode == "auto" {
        match declared.as_ref().map(|s| &s.place) {
            Some(SaidPlace::Name(p)) if p.text == "key" || p.text == "level1" => "level1",
            Some(SaidPlace::Name(p)) if p.text == "cotty" => "cotty",
            Some(SaidPlace::Name(p)) if p.text == "serve" => "level2",
            _ => "level3",
        }
    } else {
        mode
    };

    match effective {
        "level1" => SelectedHost {
            host: HOST_LEVEL1.clone(),
            label: "key · Level 1",
            level: 1,
            keeps: false,
        },
        "cotty" => SelectedHost {
            host: HOST_COTTY.clone(),
            label: "cotty · Level 2 + keeps",
            level: 2,
            keeps: true,
        },
        "level2" => SelectedHost {
            host: build_serve_host(line_event),
            label: "serve · Level 2 + keeps",
            level: 2,
            keeps: true,
        },
        _ => SelectedHost {
            host: HOST_RUN.clone(),
            label: "run · Level 3",
            level: 3,
            keeps: false,
        },
    }
}

fn value_display(value: &Value) -> String {
    let mut out = String::new();
    if ops::write_most(value, &mut out, WRITTEN_LIMIT) {
        out
    } else {
        "<value exceeds display limit>".to_owned()
    }
}

fn parse_assumes(assumes_text: &str) -> (Record, Vec<String>) {
    let mut record = Record::default();
    let mut errors = Vec::new();
    for (idx, raw_line) in assumes_text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, expr)) = cotl_core::tools::name_and_value(line) else {
            errors.push(format!("line {}: expected `name = value`", idx + 1));
            continue;
        };
        let key = name.trim();
        let expr = expr.trim();
        if key.is_empty() {
            errors.push(format!("line {}: missing name before `=`", idx + 1));
            continue;
        }
        match cotl_core::tools::read_given(key, expr) {
            Ok((key, val)) => record.set(key.as_str().into(), val),
            Err(why) => {
                errors.push(format!("`{key}`: {why}"));
            }
        }
    }
    (record, errors)
}

fn count_examples(source: &str) -> usize {
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            trimmed.starts_with("example ") || trimmed.starts_with("example\t")
        })
        .count()
}

fn write_tried(json: &mut Json, tried: &Tried, host: &Host) {
    json.object(|obj| {
        obj.key("head").str(&tried.action);
        if let Some(set_off) = &tried.set_off {
            obj.key("kind").str("rule");
            match set_off {
                Ok(holds) => obj.key("set_off").bool(*holds),
                Err(failure) => {
                    obj.key("set_off").bool(false);
                    obj.key("condition_error").str(&format!(
                        "{}: {}",
                        failure.code.as_str(),
                        failure.message
                    ));
                }
            }
        } else {
            obj.key("kind").str("action");
        }

        if let Some(cond) = &tried.condition {
            obj.key("when").str(&cond.said);
            obj.key("reads").array(|arr| {
                for (name, val) in &cond.read {
                    arr.item().object(|entry| {
                        entry.key("name").str(name);
                        entry.key("value").str(&value_display(val));
                    });
                }
            });
        }

        obj.key("calls").array(|arr| {
            for call in &tried.calls {
                let written = host
                    .written_most(&call.action, &call.args, WRITTEN_LIMIT)
                    .unwrap_or_else(|| call.action.to_string());
                arr.item().object(|entry| {
                    entry.key("line").num(call.at.line);
                    entry.key("written").str(&written);
                    entry.key("deferred").bool(call.deferred);
                });
            }
        });

        obj.key("kept").array(|arr| {
            for (name, val) in &tried.kept {
                arr.item().object(|entry| {
                    entry.key("name").str(name);
                    entry.key("value").str(&value_display(val));
                });
            }
        });

        // A trial that came to a use for which nothing is assumed ended there.
        let missed = tried.missed.clone().map_or(Ok(()), Err);
        match missed.and_then(|()| tried.ended.clone()) {
            Ok(val) => {
                obj.key("ok").bool(true);
                obj.key("gives").str(&value_display(&val));
            }
            Err(failure) => {
                let line = failure.at.as_ref().map_or(0, |at| at.line);
                obj.key("ok").bool(false);
                obj.key("error_line").num(line);
                obj.key("error_code").str(failure.code.as_str());
                obj.key("error_message").str(&failure.message);
            }
        }
    });
}

/// A use of the list with its words, as the panel shows them.
struct ShownUse {
    listed: ListedUse,
    said: String,
    lines: Vec<String>,
}

/// The list of the file as the panel shows it, whole, or what the file has in its place.
fn list_shown(loaded: &Loaded, host: &Host) -> Result<Vec<ShownUse>, Box<Finding>> {
    let mut left = LIST_WRITTEN;
    let mut all = Vec::new();
    for mut action in loaded.listed(host, "playground.cotl")? {
        for listed in std::mem::take(&mut action.uses) {
            let said = host.use_of(&listed.effect);
            let lines: Vec<String> = listed.lines().collect();
            let long =
                said.len() + action.within.len() + lines.iter().map(String::len).sum::<usize>();
            left = left.checked_sub(long).ok_or_else(|| action.passes())?;
            all.push(ShownUse {
                listed,
                said,
                lines,
            });
        }
    }
    Ok(all)
}

/// Runs the complete `cotl` analysis pipeline (`check`, `check --fix`, `examples`,
/// `effects`, `compute`, `try`, `fmt`, and 20-byte bytecode `rows`) and returns RFC 8259 JSON.
#[must_use]
pub fn analyze(source: &str, mode: &str, assumes_text: &str) -> String {
    let SelectedHost {
        host,
        label,
        level,
        keeps,
    } = resolve_host(mode, source);
    let (given, mut assume_errors) = parse_assumes(assumes_text);
    let of_calls = Assumed::read(&given, &host).unwrap_or_else(|why| {
        assume_errors.push(why);
        Assumed::default()
    });

    let (fmt_ok, fmt_changed, fmt_text) = match laid_out(source) {
        Ok(formatted) => {
            let changed = formatted != source;
            (true, changed, formatted)
        }
        Err(_) => (false, false, String::new()),
    };

    let mut working = source.to_owned();
    let mut fix_count = 0usize;
    for _ in 0..FIX_ROUNDS {
        let Err(findings) = load("playground.cotl", &working, &host, &mut VirtualFiles) else {
            break;
        };
        let errs: Vec<&Finding> = findings.iter().filter(|f| f.is_error()).collect();
        let (next, applied) = cotl_core::tools::fixed_all(&working, &errs);
        if applied.is_empty() {
            break;
        }
        fix_count += applied.len();
        working = next;
    }

    let examples_total = count_examples(source);
    let loaded_result = load("playground.cotl", source, &host, &mut VirtualFiles);

    let mut findings: Vec<Finding> = Vec::new();
    let mut bad_examples = 0usize;
    let mut loaded_opt: Option<Loaded> = None;

    match loaded_result {
        Ok(loaded) => {
            findings.extend_from_slice(loaded.warnings());
            let ex_findings = loaded.examples(source, &host, &Ahead(0));
            bad_examples = ex_findings.len();
            findings.extend(ex_findings);
            loaded_opt = Some(loaded);
        }
        Err(errs) => findings = errs,
    }

    let errors_count = findings.iter().filter(|f| f.is_error()).count();
    let warnings_count = findings.len() - errors_count;
    let ok = loaded_opt.is_some() && errors_count == 0;
    let examples_passed = examples_total.saturating_sub(bad_examples);

    // A list that would pass a bound is none, which is not the list of a file that uses
    // nothing: the panel says so.
    let list = loaded_opt.as_ref().map(|loaded| list_shown(loaded, &host));
    let (effects, no_list) = match list {
        Some(Ok(effects)) => (effects, None),
        Some(Err(finding)) => (Vec::new(), Some(finding)),
        None => (Vec::new(), None),
    };
    let actions_count = loaded_opt.as_ref().map_or(0, |l| l.heads().count());
    let rules = loaded_opt.as_ref().map(Loaded::rules).unwrap_or_default();
    let rules_count = rules.len();
    let rows_text = loaded_opt.as_ref().map(Loaded::rows).unwrap_or_default();

    let mut json = Json::with_capacity(2048);
    json.object(|root| {
        root.key("ok").bool(ok);

        root.key("place").object(|place| {
            place.key("label").str(label);
            place.key("level").num(level);
            place.key("keeps").bool(keeps);
        });

        root.key("stats").object(|stats| {
            stats.key("errors").num(errors_count);
            stats.key("warnings").num(warnings_count);
            stats.key("fixable").num(fix_count);
            stats.key("examples_total").num(examples_total);
            stats.key("examples_passed").num(examples_passed);
            stats.key("effects").num(effects.len());
            stats.key("actions").num(actions_count);
            stats.key("rules").num(rules_count);
        });

        root.key("findings").array(|arr| {
            for finding in &findings {
                arr.item().raw(&finding.to_json("playground.cotl"));
            }
        });

        root.key("single_fixes").array(|arr| {
            for finding in &findings {
                match finding.fixed(source) {
                    Some(patched) => arr.item().str(&patched),
                    None => arr.item().null(),
                }
            }
        });

        if fix_count > 0 {
            root.key("fixed").str(&working);
        } else {
            root.key("fixed").null();
        }

        root.key("fmt").object(|fmt| {
            fmt.key("ok").bool(fmt_ok);
            fmt.key("changed").bool(fmt_changed);
            fmt.key("text").str(&fmt_text);
        });

        match &no_list {
            Some(finding) => root.key("no_list").raw(&finding.to_json("playground.cotl")),
            None => root.key("no_list").null(),
        }

        root.key("effects").array(|arr| {
            for shown in &effects {
                let eff = &shown.listed.effect;
                let kinds = eff.effect.as_ref().map(|words| words.join(", "));
                let kinds = kinds.unwrap_or_else(|| "effect unknown".to_owned());
                arr.item().object(|entry| {
                    entry.key("line").num(eff.line);
                    entry.key("within").str(&eff.within);
                    entry.key("kinds").str(&kinds);
                    entry.key("use").str(&shown.said);
                    match eff.times {
                        Some(times) => entry.key("times").num(times),
                        None => entry.key("times").null(),
                    }
                    entry.key("deferred").bool(eff.deferred);
                    entry.key("sources").array(|lines| {
                        for line in &shown.lines {
                            lines.item().str(line);
                        }
                    });
                });
            }
        });

        root.key("lets").array(|arr| {
            if let Some(loaded) = &loaded_opt {
                for name in loaded.lets() {
                    let mut facts = PlaygroundFacts {
                        given: &given,
                        of_calls: &of_calls,
                    };
                    if let Some(comp) = loaded.compute(name, &mut facts, &Ahead(0)) {
                        arr.item().object(|entry| {
                            entry.key("name").str(name);
                            entry.key("units").num(comp.units);
                            match comp.value {
                                Ok(val) => {
                                    entry.key("ok").bool(true);
                                    entry.key("value").str(&value_display(&val));
                                }
                                Err(fail) => {
                                    entry.key("ok").bool(false);
                                    entry.key("error").str(&format!(
                                        "{}: {}",
                                        fail.code.as_str(),
                                        fail.message
                                    ));
                                }
                            }
                        });
                    }
                }
            }
        });

        root.key("tried").array(|arr| {
            if let Some(loaded) = &loaded_opt {
                let mut lines_to_try: Vec<u32> = Vec::new();
                if let Ok(heads) = action_heads(source, &host) {
                    for (_, line) in heads {
                        lines_to_try.push(line);
                    }
                }
                for rule in &rules {
                    lines_to_try.push(rule.line);
                }
                lines_to_try.sort();
                lines_to_try.dedup();

                for line in lines_to_try {
                    if let Some(tried) =
                        cotl_core::tools::try_action(loaded, line, &given, source, &host, &Ahead(0))
                    {
                        write_tried(arr.item(), &tried, &host);
                    }
                }
            }
        });

        root.key("assume_errors").array(|arr| {
            for msg in &assume_errors {
                arr.item().str(msg);
            }
        });

        root.key("rows").str(&rows_text);
    });

    json.finish()
}

#[derive(Debug)]
struct WasmLspTool {
    mode: String,
}

impl Files for WasmLspTool {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let trimmed = path.trim_start_matches('/');
        VirtualFiles.used(from, trimmed)
    }
}

impl Tool for WasmLspTool {
    fn host(&mut self, _path: Option<&Path>, source: &str) -> (Rc<Host>, Option<Box<Finding>>) {
        let selected = resolve_host(&self.mode, source);
        (Rc::new(selected.host), None)
    }

    fn known_as(&self, path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }

    fn entries(&mut self, folder: &Path, most: usize) -> Vec<(String, bool)> {
        let dir = folder.to_string_lossy();
        let items: &[(&str, bool)] = match dir.as_ref() {
            "/" => &[("playground.cotl", false), ("lib", true)],
            "/lib" => &[("pictures.cotl", false), ("ver.cotl", false)],
            _ => &[],
        };
        items
            .iter()
            .take(most)
            .map(|(name, is_dir)| ((*name).to_owned(), *is_dir))
            .collect()
    }

    fn text(&mut self, path: &Path, most: u64) -> Option<String> {
        let rel = path.to_string_lossy();
        let trimmed = rel.trim_start_matches('/');
        let used = VirtualFiles.used("", trimmed).ok()?;
        (used.text.len() as u64 <= most).then_some(used.text)
    }
}

/// Runs `cotl-lsp` (`textDocument/hover` and optional `textDocument/completion`)
/// at 0-based `(line, character)` on the active Playground buffer.
#[must_use]
pub fn lsp_inspect(
    source: &str,
    mode: &str,
    line0: u32,
    col0: u32,
    want_completion: bool,
) -> String {
    let tool = WasmLspTool {
        mode: if mode.is_empty() {
            "auto".to_owned()
        } else {
            mode.to_owned()
        },
    };
    let mut server = Server::new(tool);
    let _ = server
        .take(br#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"rootUri":"file:///"}}"#);
    let _ = server.take(br#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);

    let mut escaped_src = String::with_capacity(source.len() + 16);
    write_escaped(&mut escaped_src, source);
    let open_msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"method\":\"textDocument/didOpen\",\"params\":\
         {{\"textDocument\":{{\"uri\":\"file:///playground.cotl\",\"languageId\":\"cotl\",\
         \"version\":1,\"text\":{escaped_src}}}}}}}"
    );
    let _ = server.take(open_msg.as_bytes());

    let hover_req = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"textDocument/hover\",\"params\":\
         {{\"textDocument\":{{\"uri\":\"file:///playground.cotl\"}},\"position\":\
         {{\"line\":{line0},\"character\":{col0}}}}}}}"
    );
    let hover_resp = server.take(hover_req.as_bytes());

    let comp_resp = if want_completion {
        let comp_req = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"textDocument/completion\",\"params\":\
             {{\"textDocument\":{{\"uri\":\"file:///playground.cotl\"}},\"position\":\
             {{\"line\":{line0},\"character\":{col0}}}}}}}"
        );
        server.take(comp_req.as_bytes())
    } else {
        Vec::new()
    };

    let mut json = Json::with_capacity(1024);
    json.object(|root| {
        match hover_resp.iter().rfind(|m| m.contains("\"id\":")) {
            Some(raw) => root.key("hover").raw(raw),
            None => root.key("hover").null(),
        }
        match comp_resp.iter().rfind(|m| m.contains("\"id\":")) {
            Some(raw) => root.key("completion").raw(raw),
            None => root.key("completion").null(),
        }
    });
    json.finish()
}

/// Safe, pointer-width-agnostic WebAssembly linear-memory ABI.
///
/// Reuses thread-local input and output buffers so callers never reconstruct raw
/// allocations, leak heap blocks, or truncate 64-bit pointers on native test targets.
pub mod ffi {
    #![allow(unsafe_code)]

    use std::cell::RefCell;

    thread_local! {
        static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
        static OUTPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    /// Resizes the reusable input buffer to `total_len` zero-initialized bytes and
    /// returns its linear-memory address so the host can copy `[source][mode][assumes]`.
    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_input_ptr(total_len: usize) -> *mut u8 {
        INPUT.with(|cell| {
            let mut buf = cell.borrow_mut();
            buf.resize(total_len, 0);
            buf.as_mut_ptr()
        })
    }

    /// Runs [`super::analyze`] over `[0..src_len]`, `[src_len..src_len+mode_len]`, and
    /// `[src_len+mode_len..src_len+mode_len+assume_len]` of the input buffer, stores the
    /// UTF-8 JSON result in the reusable output buffer, and returns its byte length.
    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_analyze_buffered(
        src_len: usize,
        mode_len: usize,
        assume_len: usize,
    ) -> usize {
        let json = INPUT.with(|cell| {
            let buf = cell.borrow();
            let end_mode = src_len.saturating_add(mode_len);
            let end_assume = end_mode.saturating_add(assume_len);
            let src = buf
                .get(..src_len)
                .and_then(|s| std::str::from_utf8(s).ok())
                .unwrap_or("");
            let mode = buf
                .get(src_len..end_mode)
                .and_then(|s| std::str::from_utf8(s).ok())
                .filter(|s| !s.is_empty())
                .unwrap_or("auto");
            let assumes = buf
                .get(end_mode..end_assume)
                .and_then(|s| std::str::from_utf8(s).ok())
                .unwrap_or("");
            super::analyze(src, mode, assumes)
        });

        OUTPUT.with(|cell| {
            let mut out = cell.borrow_mut();
            out.clear();
            out.extend_from_slice(json.as_bytes());
            out.len()
        })
    }

    /// Runs [`super::lsp_inspect`] over `[0..src_len]` and `[src_len..src_len+mode_len]`
    /// of the input buffer at 0-based `(line0, col0)` and stores the UTF-8 JSON result
    /// in the reusable output buffer, returning its byte length.
    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_lsp_buffered(
        src_len: usize,
        mode_len: usize,
        line0: u32,
        col0: u32,
        want_completion: u32,
    ) -> usize {
        let json = INPUT.with(|cell| {
            let buf = cell.borrow();
            let end_mode = src_len.saturating_add(mode_len);
            let src = buf
                .get(..src_len)
                .and_then(|s| std::str::from_utf8(s).ok())
                .unwrap_or("");
            let mode = buf
                .get(src_len..end_mode)
                .and_then(|s| std::str::from_utf8(s).ok())
                .filter(|s| !s.is_empty())
                .unwrap_or("auto");
            super::lsp_inspect(src, mode, line0, col0, want_completion != 0)
        });

        OUTPUT.with(|cell| {
            let mut out = cell.borrow_mut();
            out.clear();
            out.extend_from_slice(json.as_bytes());
            out.len()
        })
    }

    /// Returns the linear-memory pointer to the latest UTF-8 JSON output produced by
    /// [`wasm_analyze_buffered`].
    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_output_ptr() -> *const u8 {
        OUTPUT.with(|cell| cell.borrow().as_ptr())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn buffered_ffi_roundtrip_is_safe_across_pointer_widths() {
            let _ = wasm_input_ptr(0);
            let empty_len = wasm_analyze_buffered(0, 0, 0);
            assert!(empty_len > 0);

            let code = b"example 1 + 2 gives 3\n";
            let mode = b"level1";
            let assumes = b"cwd = \"/srv/app\"";
            let total = code.len() + mode.len() + assumes.len();

            let _ = wasm_input_ptr(total);
            INPUT.with(|cell| {
                let mut buf = cell.borrow_mut();
                buf[..code.len()].copy_from_slice(code);
                buf[code.len()..code.len() + mode.len()].copy_from_slice(mode);
                buf[code.len() + mode.len()..].copy_from_slice(assumes);
            });

            let out_len = wasm_analyze_buffered(code.len(), mode.len(), assumes.len());
            let ptr = wasm_output_ptr();
            assert!(!ptr.is_null());

            OUTPUT.with(|cell| {
                let out = cell.borrow();
                assert_eq!(out.len(), out_len);
                let json = std::str::from_utf8(&out).expect("valid utf-8");
                let _ = crate::tests::parse_json(json);
                assert!(json.contains("\"examples_passed\": 1"));
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::Limits;

    pub(crate) fn parse_json(raw: &str) -> Value {
        Value::from_json(raw, Limits::default()).unwrap_or_else(|err| {
            panic!(
                "invalid JSON output: {}: {}\n{raw}",
                err.code.as_str(),
                err.message
            )
        })
    }

    /// A list that would pass its bound is none, and is not shown as the list of a file
    /// that uses nothing.
    /// What is not said of an action stands in the list of a file as `effect unknown`.
    #[test]
    fn each_pack_of_the_playground_says_what_its_actions_do() {
        let own = [&*COTTY_PACK, &*HOOKS_PACK];
        for pack in BASE_PACKS.iter().chain(own) {
            assert!(
                pack.without_effect().is_empty(),
                "{:?}",
                pack.without_effect()
            );
        }
    }

    /// A line of what is assumed may name a call with its arguments, which is then for the uses
    /// that fit it. A use that fits none is said, and what is wrong in a line is too.
    #[test]
    fn a_line_of_what_is_assumed_may_name_a_call() {
        let source = "let here = env(\"A\")\naction main() {\n  out.print f\"{env(\"A\")} {env(\"B\")}\"\n}\n";
        let both = analyze(source, "run", "env(\"A\") = \"a\"\nenv(\"B\")=\"b=\"");
        parse_json(&both);
        assert!(both.contains("a b="), "{both}");
        let one = analyze(source, "run", "env(\"A\") = \"a\"");
        parse_json(&one);
        assert!(one.contains("nothing is given for"), "{one}");
        // What a file has at its head is worked out with the same.
        let head = analyze(source, "run", "env(\"B\") = \"b\"");
        let Value::Record(head) = parse_json(&head) else {
            panic!("no record: {head}");
        };
        let lets = head.get_str("lets").map(|lets| format!("{lets:?}"));
        assert!(
            lets.is_some_and(|lets| lets.contains("nothing is given for")),
            "{head:?}"
        );
        let wrong = analyze(source, "run", "env(1) = \"a\"");
        parse_json(&wrong);
        assert!(wrong.contains("`name` of `env`"), "{wrong}");
    }

    #[test]
    fn a_list_that_is_too_long_is_not_shown_as_an_empty_one() {
        let given = |many: u32| (0..many).map(|at| format!("action a{at}() {{ _all }}\n"));
        let all = "proc.run [\"true\"]\n".repeat(300);
        let source =
            |many| given(many).collect::<String>() + &format!("action _all() {{\n{all}}}\n");
        let of = |many| match parse_json(&analyze(&source(many), "level3", "")) {
            Value::Record(report) => report,
            other => panic!("no record: {other:?}"),
        };
        let long = of(300);
        assert!(long.get_str("ok").is_some_and(Value::holds));
        let Some(Value::Record(finding)) = long.get_str("no_list") else {
            panic!("nothing stands in the place of the list");
        };
        assert!(
            matches!(finding.get_str("code"), Some(Value::Text(code)) if code.as_str() == "limit")
        );
        assert!(matches!(finding.get_str("line"), Some(Value::Int(219))));
        assert!(matches!(of(1).get_str("no_list"), Some(Value::None)));
    }

    #[test]
    fn analyzes_level3_script_and_validates_json_output() {
        let src = r#"# Releases the static site.
action main(to: text = "/srv/site", force: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" and not force {
    script.fail "uncommitted changes"
  }
  proc.run ["make", "build"]
  out.print f"deployed to {to}"
}

fn stem_url(p) = if path.stem(p) == "index" then "index.html" else path.stem(p)
example stem_url("public/about.html") gives "about"
"#;
        let out_clean = analyze(src, "auto", "proc.read = \"\"");
        let parsed = parse_json(&out_clean);
        let Value::Record(rec) = parsed else {
            panic!("expected JSON object");
        };
        assert!(rec.get_str("ok").is_some_and(Value::holds));
        assert!(out_clean.contains("deployed to /srv/site"), "{out_clean}");

        let out_dirty = analyze(src, "auto", "proc.read = \" M a.md\"");
        let _ = parse_json(&out_dirty);
        assert!(out_dirty.contains("uncommitted changes"), "{out_dirty}");
    }

    #[test]
    fn enforces_level_hierarchy_and_mechanical_fixes() {
        let loop_src = "action spin() {\n  let n = 0\n  while n < 3 {\n    set n = n + 1\n  }\n}\n";
        let at_l3 = analyze(loop_src, "level3", "");
        let _ = parse_json(&at_l3);
        assert!(at_l3.contains("\"ok\": true"), "{at_l3}");

        let at_l2 = analyze(loop_src, "level2", "");
        let _ = parse_json(&at_l2);
        assert!(at_l2.contains("\"ok\": false"), "{at_l2}");
        assert!(at_l2.contains("not_here"), "{at_l2}");

        let pure_src = "let in_prod = cwd starts \"/srv/\" and \"vim\" not in job\n";
        let at_l1 = analyze(pure_src, "level1", "cwd = \"/srv/api\"");
        let _ = parse_json(&at_l1);
        assert!(at_l1.contains("\"ok\": true"), "{at_l1}");
        assert!(at_l1.contains("\"value\": \"true\""), "{at_l1}");

        // Foreign operator `&&` produces a mechanical fix to `and`.
        let typo_src = "let ok = true && false\n";
        let typo_out = analyze(typo_src, "level1", "");
        let _ = parse_json(&typo_out);
        assert!(typo_out.contains("\"fixable\": 1"), "{typo_out}");
        assert!(typo_out.contains("let ok = true and false"), "{typo_out}");
    }

    #[test]
    fn analyzes_serve_and_cotty_rules() {
        let serve_src = r#"place serve lines journal

on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}
"#;
        let out = analyze(
            serve_src,
            "auto",
            "event = {PRIORITY: \"2\", SYSLOG_IDENTIFIER: \"sshd\", MESSAGE: \"timeout\"}",
        );
        let _ = parse_json(&out);
        assert!(out.contains("\"ok\": true"), "{out}");
        assert!(out.contains("\"set_off\": true"), "{out}");

        let cotty_src = r#"place cotty

action name_tab() {
  ask.text title="Tab name" initial=path.name(cwd) as chosen else { stop }
  tab.rename name=chosen
}
"#;
        let out_cotty = analyze(
            cotty_src,
            "auto",
            "cwd = \"/srv/cotl\"\nask.text = \"release\"",
        );
        let _ = parse_json(&out_cotty);
        assert!(out_cotty.contains("\"ok\": true"), "{out_cotty}");
        assert!(out_cotty.contains("tab.rename"), "{out_cotty}");
    }

    #[test]
    fn lsp_inspect_serves_hover_and_dot_completions() {
        let src = "action main() {\n  file.\n}\nfn stem(p) = path.stem(p)\n";
        let comp = lsp_inspect(src, "level3", 1, 7, true);
        let _ = parse_json(&comp);
        assert!(
            comp.contains("file.copy") || comp.contains("copy"),
            "{comp}"
        );

        let hov = lsp_inspect(src, "level3", 3, 21, false);
        let _ = parse_json(&hov);
        assert!(hov.contains("path.stem"), "{hov}");
    }
}
