//! Packs and places that a program holds ready.
//!
//! A host whose packs are part of its program need not read their JSON at every start.
//! Its build script reads them once, with [`Pack::from_json`] and [`Place::from_json`],
//! and writes the Rust that makes the same values: [`write()`] is what the build script
//! calls, and the functions after it are what the written code calls, one for each
//! thing that a pack or a place is made of, with an argument for each field.
//!
//! Each of those functions is inlined wherever it is called, so that the written code
//! is what it would be with the fields written out: left to the compiler, the tool was
//! 46 KB larger and a start ran 14,000 instructions more (experiment "Packs made at
//! build time").
//!
//! [`write()`] is the part for a host. The functions after it are called by the written
//! code alone: they check nothing, since what a pack and a place hold is checked where
//! they are read, and they may change with any version, as the code that calls them is
//! written anew in each build. So the documentation does not show them. The crate has to
//! be of one version in `[dependencies]` and in `[build-dependencies]`, and a host has a
//! test that holds what was made against what is read.

use std::borrow::Cow;
use std::fmt::Write as _;

#[doc(hidden)]
pub use crate::json::Json;
#[doc(hidden)]
pub use crate::pack::{Action, Answer, Combine, Fact};
use crate::pack::{Effects, Event, Kinds, Limits, Pack, Place, Range, Schema, Words, Written};

/// Reads the JSON of packs, and of a place where one is named, and writes into the
/// file `ready.rs` of the folder that cargo gives a build script the functions
/// `packs_ready` and `place_ready`, which make them.
///
/// A pack is named by the path of its JSON, from the folder of the crate, and by the
/// constant of the crate that holds the same JSON as a text: a pack that is made keeps
/// that text, for what `cotl describe` prints of it. cargo is told to run the script
/// again when one of the files changes.
///
/// # Panics
///
/// Where a file is not read as what it is, or cannot be written: a build script ends
/// with what is wrong.
pub fn write(packs: &[(&str, &str)], place: Option<&str>) {
    let read = |path: &str| {
        println!("cargo::rerun-if-changed={path}");
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let mut code = String::from(
        "/// The packs of this crate, as its build script made them from their JSON.\n\
         fn packs_ready() -> Vec<cotl_core::Pack> {\n    vec![\n",
    );
    for (path, constant) in packs {
        let pack = Pack::from_json(&read(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        writeln!(code, "        {},", pack_code(&pack, constant)).expect("a text takes a line");
    }
    code.push_str("    ]\n}\n");
    if let Some(path) = place {
        let place = Place::from_json(&read(path)).unwrap_or_else(|error| panic!("{path}: {error}"));
        write!(
            code,
            "\n/// The place of this crate, as its build script made it from its JSON.\n\
             fn place_ready() -> cotl_core::Place {{\n    {}\n}}\n",
            place_code(&place)
        )
        .expect("a text takes a line");
    }
    let out = std::env::var("OUT_DIR").expect("cargo names the folder of what a build makes");
    std::fs::write(format!("{out}/ready.rs"), code).expect("the file is written");
}

/// The path of this module, as the written code names it.
const HERE: &str = "cotl_core::ready";

/// A text, as an expression that gives a `String`.
fn text_code(text: &str) -> String {
    format!("{text:?}.to_owned()")
}

/// A description or the name of a member, as an expression that gives a `&'static str`: it
/// stays where the program has it.
fn words_code(text: &str) -> String {
    format!("{text:?}")
}

/// A list, as an expression that gives a `Vec`.
fn list_code<T>(items: &[T], one: impl Fn(&T) -> String) -> String {
    if items.is_empty() {
        return "Vec::new()".to_owned();
    }
    let items: Vec<String> = items.iter().map(one).collect();
    format!("vec![{}]", items.join(", "))
}

/// Something that may be absent, as an expression that gives an `Option`.
fn option_code<T: ?Sized>(value: Option<&T>, one: impl Fn(&T) -> String) -> String {
    value.map_or_else(
        || "None".to_owned(),
        |value| format!("Some({})", one(value)),
    )
}

fn texts_code(items: &[String]) -> String {
    list_code(items, |item| text_code(item))
}

fn json_code(value: &Json) -> String {
    match value {
        Json::Null => format!("{HERE}::Json::Null"),
        Json::Bool(value) => format!("{HERE}::Json::Bool({value})"),
        Json::Int(value) => format!("{HERE}::Json::Int({value}i64)"),
        Json::Num(value) => format!("{HERE}::Json::Num({value:?}f64)"),
        Json::Text(value) => format!("{HERE}::Json::Text({})", text_code(value)),
        Json::List(items) => format!("{HERE}::Json::List({})", list_code(items, json_code)),
        Json::Object(fields) => format!(
            "{HERE}::Json::Object({})",
            list_code(fields, |(name, value)| format!(
                "({}, {})",
                text_code(name),
                json_code(value)
            ))
        ),
    }
}

fn range_code(of: Option<&Range>) -> String {
    let ends = of.map_or([None, None], Range::ends);
    let [least, greatest] = ends.map(|end| option_code(end, json_code));
    format!("[{least}, {greatest}]")
}

fn schema_code(of: &Schema) -> String {
    format!(
        "{HERE}::schema({}u16, {}, {}, {}, {}, {}, {}, {}, {}, {})",
        of.kinds.bits(),
        list_code(&of.properties, |(name, of)| format!(
            "{HERE}::member({}, {})",
            words_code(name),
            schema_code(of)
        )),
        texts_code(&of.required),
        of.closed,
        option_code(of.items.as_deref(), schema_code),
        option_code(of.one_of.as_ref(), |values| list_code(values, json_code)),
        range_code(of.numbers.as_deref()),
        range_code(of.elements.as_deref()),
        option_code(of.description.as_deref(), words_code),
        option_code(of.format.as_deref(), |format| format!("{format:?}")),
    )
}

fn effects_code(of: &Effects) -> String {
    format!(
        "{HERE}::effects({}, {}, {})",
        texts_code(&of.every),
        list_code(&of.with, |(at, words)| format!(
            "({at}u32, {})",
            texts_code(words)
        )),
        of.is_said,
    )
}

fn fact_code(of: &Fact) -> String {
    format!(
        "{HERE}::fact({}, {}, {}, {}, {}, {}, {})",
        text_code(&of.name),
        words_code(&of.description),
        schema_code(&of.kind),
        option_code(of.params.as_ref(), schema_code),
        effects_code(&of.effect),
        of.stream,
        of.of_run,
    )
}

fn action_code(of: &Action) -> String {
    let action = format!(
        "{HERE}::action({}, {}, {}, {}, {}, {}, {})",
        text_code(&of.name),
        words_code(&of.description),
        schema_code(&of.params),
        option_code(of.main.as_deref(), text_code),
        schema_code(&of.gives),
        effects_code(&of.effect),
        of.of_run,
    );
    if of.waits {
        action
    } else {
        format!("{HERE}::at_once({action})")
    }
}

fn answer_code(of: &Answer) -> String {
    format!(
        "{HERE}::answer({}, {}, {})",
        text_code(&of.name),
        schema_code(&of.params),
        option_code(of.main.as_deref(), text_code),
    )
}

fn event_code(of: &Event) -> String {
    let combine = match &of.combine {
        Combine::First => "cotl_core::ready::Combine::First".to_owned(),
        Combine::Order(order) => format!("cotl_core::ready::Combine::Order({})", texts_code(order)),
    };
    format!(
        "{HERE}::event({}, {}, {}, {}, {}, {}, {})",
        text_code(&of.name),
        words_code(&of.description),
        schema_code(&of.fields),
        option_code(of.asked_for.as_ref(), schema_code),
        list_code(&of.answers, answer_code),
        combine,
        option_code(of.within.as_ref(), |within| format!("{within:?}f64")),
    )
}

/// The expression that builds a pack. `constant` names the constant that holds the
/// JSON that it was read from.
fn pack_code(of: &Pack, constant: &str) -> String {
    format!(
        "{HERE}::pack({}, {}i64, {}, {}, {}, {}, {constant})",
        text_code(&of.name),
        of.version,
        list_code(&of.facts, fact_code),
        list_code(&of.actions, action_code),
        list_code(&of.events, event_code),
        texts_code(&of.program),
    )
}

/// The expression that builds a place.
fn place_code(of: &Place) -> String {
    let limits = of.limits;
    format!(
        "{HERE}::place({}, {}u8, {}, {}, {}, {}, {}, {}u32, {HERE}::limits({}u64, {}u64, \
         {}u64, {}u32, {}u64), {})",
        text_code(&of.name),
        of.level,
        texts_code(&of.packs),
        option_code(of.only.as_ref(), |only| texts_code(only)),
        of.keeps,
        option_code(of.units.as_ref(), |units| format!("{units}u64")),
        option_code(of.calls.as_ref(), |calls| format!("{calls}u64")),
        of.parallel,
        limits.text,
        limits.file,
        limits.list,
        limits.depth,
        limits.kept,
        texts_code(&of.sources),
    )
}

/// A pack, with the JSON that it was read from as its text.
#[doc(hidden)]
#[inline(always)]
pub fn pack(
    name: String,
    version: i64,
    facts: Vec<Fact>,
    actions: Vec<Action>,
    events: Vec<Event>,
    program: Vec<String>,
    json: &'static str,
) -> Pack {
    Pack {
        name,
        version,
        facts,
        actions,
        events,
        program,
        source: Written::Kept(json),
    }
}

/// What a use of a fact or of an action does: what every use does, and what one with an
/// argument does, by the place of its parameter.
#[doc(hidden)]
#[inline(always)]
pub fn effects(every: Vec<String>, with: Vec<(u32, Vec<String>)>, is_said: bool) -> Effects {
    Effects {
        every,
        with,
        is_said,
    }
}

/// A fact.
#[doc(hidden)]
#[inline(always)]
pub fn fact(
    name: String,
    description: &'static str,
    kind: Schema,
    params: Option<Schema>,
    effect: Effects,
    stream: bool,
    of_run: bool,
) -> Fact {
    Fact {
        name,
        description: description.into(),
        kind,
        params,
        effect,
        stream,
        of_run,
    }
}

/// An action.
#[doc(hidden)]
#[inline(always)]
pub fn action(
    name: String,
    description: &'static str,
    params: Schema,
    main: Option<String>,
    gives: Schema,
    effect: Effects,
    of_run: bool,
) -> Action {
    Action {
        name,
        description: description.into(),
        params,
        main,
        gives,
        effect,
        of_run,
        waits: true,
    }
}

/// An action for which no run waits.
#[doc(hidden)]
#[inline(always)]
pub fn at_once(action: Action) -> Action {
    Action {
        waits: false,
        ..action
    }
}

/// An event.
#[doc(hidden)]
#[inline(always)]
pub fn event(
    name: String,
    description: &'static str,
    fields: Schema,
    asked_for: Option<Schema>,
    answers: Vec<Answer>,
    combine: Combine,
    within: Option<f64>,
) -> Event {
    Event {
        name,
        description: description.into(),
        fields,
        asked_for,
        answers,
        combine,
        within,
    }
}

/// An answer of an event.
#[doc(hidden)]
#[inline(always)]
pub fn answer(name: String, params: Schema, main: Option<String>) -> Answer {
    Answer { name, params, main }
}

/// A member that a schema names. The name stays where the program has it.
#[doc(hidden)]
#[inline(always)]
pub fn member(name: &'static str, of: Schema) -> (Cow<'static, str>, Schema) {
    (Cow::Borrowed(name), of)
}

/// A schema. `kinds` is the set of its types as the reader holds it.
#[doc(hidden)]
#[expect(
    clippy::too_many_arguments,
    reason = "an argument for each field of a schema, in the order of the fields: the calls are written by `schema_code`"
)]
#[inline(always)]
pub fn schema(
    kinds: u16,
    properties: Vec<(Cow<'static, str>, Schema)>,
    required: Vec<String>,
    closed: bool,
    items: Option<Schema>,
    one_of: Option<Vec<Json>>,
    numbers: [Option<Json>; 2],
    elements: [Option<Json>; 2],
    description: Option<&'static str>,
    format: Option<&str>,
) -> Schema {
    let schema = Schema {
        kinds: Kinds::of_bits(kinds),
        required,
        closed,
        items: items.map(Box::new),
        one_of,
        numbers: Range::between(numbers),
        elements: Range::between(elements),
        description: description.map(Words::Borrowed),
        format: format.map(Box::from),
        ..Schema::any()
    };
    schema.with_properties(properties)
}

/// The limits of a place.
#[doc(hidden)]
#[inline(always)]
pub fn limits(text: u64, file: u64, list: u64, depth: u32, kept: u64) -> Limits {
    Limits {
        text,
        file,
        list,
        depth,
        kept,
    }
}

/// A place.
#[doc(hidden)]
#[expect(
    clippy::too_many_arguments,
    reason = "an argument for each field of a place, in the order of the fields: the call is written by `place_code`"
)]
#[inline(always)]
pub fn place(
    name: String,
    level: u8,
    packs: Vec<String>,
    only: Option<Vec<String>>,
    keeps: bool,
    units: Option<u64>,
    calls: Option<u64>,
    parallel: u32,
    limits: Limits,
    sources: Vec<String>,
) -> Place {
    Place {
        name,
        level,
        packs,
        only,
        keeps,
        units,
        calls,
        parallel,
        limits,
        sources,
        taken_for_source: None,
        programs: Vec::new(),
    }
}
