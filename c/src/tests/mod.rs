//! The interface as a program uses it: each test calls the functions of `cotl.h`.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut};

use cotl_core::{Record, Value};

use crate::entry::is;
use crate::file::{cotl_file, cotl_file_free, cotl_file_load, cotl_open_fn};
use crate::host::{
    cotl_call, cotl_fn, cotl_host, cotl_host_fn, cotl_host_free, cotl_host_new, cotl_host_pack,
    cotl_host_ready,
};
use crate::run::{cotl_run, cotl_run_free, cotl_run_go, cotl_run_start};
use crate::value::{cotl_value, taken};

mod beside;
mod entry;
mod header;
mod hosts;
mod inside;
mod rules;
mod runs;
mod values;

/// What a function gave: its number, and what it wrote.
fn of(function: impl FnOnce(*mut cotl_value) -> c_int) -> (c_int, Value) {
    let mut out = cotl_value::NONE;
    let number = function(&raw mut out);
    // SAFETY: what was written belongs to the test.
    (number, unsafe { taken(&out) }.expect("an own value"))
}

#[track_caller]
fn done(gave: (c_int, Value)) -> Value {
    assert_eq!(gave.0, is::DONE, "{}", shown(&gave.1));
    gave.1
}

/// What is wrong with a use, as `cotl.h` says it.
#[track_caller]
fn misuse(gave: (c_int, Value)) -> String {
    assert_eq!(gave.0, is::MISUSE, "{}", shown(&gave.1));
    let Value::Record(said) = gave.1 else {
        panic!("no record")
    };
    assert_eq!(
        said.get_str("code").map(shown).as_deref(),
        Some("\"misuse\"")
    );
    match said.get_str("message") {
        Some(Value::Text(message)) => message.as_str().to_owned(),
        _ => panic!("no message"),
    }
}

fn shown(value: &Value) -> String {
    value.written()
}

/// A text as C gives it.
fn c(text: &str) -> (*const c_char, usize) {
    (text.as_ptr().cast(), text.len())
}

const PACK: &str = r#"{"pack": "game", "version": 1,
  "facts": [
    {"name": "hp", "type": {"type": "integer"}},
    {"name": "card", "type": {"type": "object"}, "params": {"type": "object",
      "properties": {"at": {"type": "integer"}, "of": {"type": "string"}}, "required": ["at"]}},
    {"name": "var.*", "type": {"type": "string"}},
    {"name": "own", "of_file": true, "type": {"type": "string"}},
    {"name": "draws", "stream": true}
  ],
  "actions": [
    {"name": "hp.add", "main": "n", "params": {"type": "object", "additionalProperties": false,
      "properties": {"n": {"type": "integer"}, "why": {"type": ["string", "null"]},
        "loud": {"type": "boolean", "default": true}}, "required": ["n"]},
      "gives": {"type": "integer"}},
    {"name": "show", "main": "text", "effect": ["screen"], "params": {"type": "object",
      "properties": {"text": {}}, "additionalProperties": true}},
    {"name": "slow", "main": "n", "params": {"type": "object",
      "properties": {"n": {"type": "integer"}}}}
  ]}"#;

const PLACE: &str = r#"{"place": "run", "level": 3, "packs": ["game"], "parallel": 4}"#;

/// What stands behind the functions of a test.
#[derive(Debug, Default)]
struct Game {
    hp: i64,
    said: Vec<String>,
    /// A run that a function uses in the middle of it.
    run: Option<*mut cotl_run>,
}

/// The game that a function of the host works on.
unsafe fn game<'a>(call: *const cotl_call) -> &'a mut Game {
    // SAFETY: each test gives its game as `user`, which is the first field.
    unsafe { &mut *(*call.cast::<*mut Game>()) }
}

/// The values that a function got.
unsafe fn given(args: *const cotl_value, count: usize) -> Vec<Value> {
    // SAFETY: the library gives `count` values.
    (0..count)
        .map(|at| unsafe { crate::value::read(args.add(at)) }.expect("a value"))
        .collect()
}

unsafe extern "C" fn hp(
    call: *const cotl_call,
    _: *const cotl_value,
    count: usize,
    out: *mut cotl_value,
) -> c_int {
    assert_eq!(count, 0);
    // SAFETY: as above.
    unsafe { crate::value::write(out, Value::Int(game(call).hp)) };
    is::DONE
}

unsafe extern "C" fn hp_add(
    call: *const cotl_call,
    args: *const cotl_value,
    count: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: as above.
    unsafe {
        let (game, all) = (game(call), given(args, count));
        assert_eq!(count, 3);
        let Value::Int(n) = all[0] else {
            panic!("no int")
        };
        if n > 100 {
            let ((code, code_len), (message, len)) = (c("too_much"), c("at most 100 at a time"));
            return crate::value::cotl_failure(code, code_len, message, len, 1, out);
        }
        game.hp += n;
        let why = crate::host::cotl_call_given(call, 1);
        game.said
            .push(format!("hp.add {n}, why {} {why}", shown(&all[1])));
        crate::value::write(out, Value::Int(game.hp));
    }
    is::DONE
}

unsafe extern "C" fn show(
    call: *const cotl_call,
    args: *const cotl_value,
    count: usize,
    _: *mut cotl_value,
) -> c_int {
    // SAFETY: as above.
    unsafe {
        let all = given(args, count);
        game(call).said.push(format!("show {}", shown(&all[0])));
    }
    is::DONE
}

unsafe extern "C" fn later(
    _: *const cotl_call,
    _: *const cotl_value,
    _: usize,
    _: *mut cotl_value,
) -> c_int {
    is::LATER
}

/// A fact that gives its name and its arguments.
unsafe extern "C" fn told(
    call: *const cotl_call,
    args: *const cotl_value,
    count: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: as above.
    unsafe {
        let mut len = 0;
        let name = crate::host::cotl_call_name(call, &raw mut len);
        let name = crate::entry::text(name, len, "the name").expect("a text");
        let file = crate::host::cotl_call_file(call, &raw mut len);
        let file = crate::entry::text(file, len, "the file").expect("a text");
        let args = Value::list(given(args, count));
        let text = Value::text(format!("{name} {} {file}", shown(&args)));
        let value = match name {
            "card" => {
                let mut card = Record::default();
                card.set("is".into(), text);
                Value::Record(card)
            }
            _ => text,
        };
        crate::value::write(out, value);
    }
    is::DONE
}

/// A host and a file, which are freed with this.
struct Loaded {
    host: *mut cotl_host,
    file: *mut cotl_file,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        // SAFETY: both were made by the functions below, and nothing uses them any more.
        unsafe {
            cotl_file_free(self.file);
            assert_eq!(cotl_host_free(self.host), is::DONE);
        }
    }
}

const FUNCTIONS: [(&str, cotl_fn); 7] = [
    ("hp", hp),
    ("card", told),
    ("var.*", told),
    ("own", told),
    ("hp.add", hp_add),
    ("show", show),
    ("slow", later),
];

/// A host at a place with these functions, which is ready.
fn host_at(place: &str, packs: &[&str], functions: &[(&str, cotl_fn)]) -> *mut cotl_host {
    let mut host = null_mut();
    // SAFETY: what is given stands for as long as the calls go on.
    unsafe {
        let (json, len) = c(place);
        done(of(|out| cotl_host_new(json, len, &raw mut host, out)));
        for pack in packs {
            let (json, len) = c(pack);
            done(of(|out| cotl_host_pack(host, json, len, out)));
        }
        for (name, function) in functions {
            let (name, len) = c(name);
            done(of(|out| {
                cotl_host_fn(host, name, len, Some(*function), null_mut(), out)
            }));
        }
        done(of(|out| cotl_host_ready(host, out)));
    }
    host
}

/// Loads a file: the number, what was written, and the file.
fn load(
    host: *const cotl_host,
    source: &str,
    open: Option<cotl_open_fn>,
) -> ((c_int, Value), *mut cotl_file) {
    let mut file = null_mut();
    let ((name, name_len), (text, len)) = (c("main.cotl"), c(source));
    let gave = of(|out| {
        // SAFETY: as above.
        unsafe {
            cotl_file_load(
                host,
                name,
                name_len,
                text,
                len,
                open,
                null_mut(),
                &raw mut file,
                out,
            )
        }
    });
    (gave, file)
}

#[track_caller]
fn loaded(source: &str) -> Loaded {
    loaded_at(PLACE, source)
}

#[track_caller]
fn loaded_at(place: &str, source: &str) -> Loaded {
    let host = host_at(place, &[PACK], &FUNCTIONS);
    let (gave, file) = load(host, source, None);
    done(gave);
    Loaded { host, file }
}

/// A run, which is freed with this.
struct Going(*mut cotl_run);

impl Drop for Going {
    fn drop(&mut self) {
        // SAFETY: it was made by `cotl_run_start`.
        unsafe { cotl_run_free(self.0) };
    }
}

fn start(loaded: &Loaded, action: &str) -> Going {
    let mut run = null_mut();
    let (action, len) = c(action);
    // SAFETY: as above.
    done(of(|out| unsafe {
        cotl_run_start(loaded.file, action, len, null(), &raw mut run, out)
    }));
    Going(run)
}

impl Going {
    fn go(&self, game: &mut Game) -> (c_int, Value) {
        self.answer(game, 0, is::NOTHING, None)
    }

    fn answer(
        &self,
        game: &mut Game,
        id: u32,
        reply: c_int,
        value: Option<Value>,
    ) -> (c_int, Value) {
        let mut value = value.map(crate::value::owned);
        let at = value.as_mut().map_or(null_mut(), std::ptr::from_mut);
        let user: *mut c_void = std::ptr::from_mut(game).cast();
        // SAFETY: as above, and the value is given back behind the call.
        unsafe {
            let gave = of(|out| cotl_run_go(self.0, user, id, reply, at, out));
            crate::value::cotl_drop(at);
            gave
        }
    }
}
