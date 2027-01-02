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
//! [`write()`] makes the packs whole, for a host that takes them so. [`write_host`] is for one
//! that has its place in the program as well, as `cotl run` has: what is written there makes a
//! fact, an action or an event when a file names it, so that a start does not pay for what the
//! packs hold beside.
//!
//! [`write()`] is the part for a host. The functions after it are called by the written
//! code alone: they check nothing, since what a pack and a place hold is checked where
//! they are read, and they may change with any version, as the code that calls them is
//! written anew in each build. So the documentation does not show them. The crate has to
//! be of one version in `[dependencies]` and in `[build-dependencies]`, and a host has a
//! test that holds what was made against what is read.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::host::Host;
use crate::host::names::{Entries, Entry, by_length};
use crate::listed::Listed;
use crate::one_of::OneOf;

#[doc(hidden)]
pub use crate::json::Json;
#[doc(hidden)]
pub use crate::pack::{Action, Answer, Combine, Event, Fact};
use crate::pack::{Effects, Kinds, Limits, Pack, Place, Range, Schema, Seldom, Words, Written};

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
    written(&code);
}

/// Writes the file `ready.rs` of the folder that cargo gives a build script.
fn written(code: &str) {
    let out = std::env::var("OUT_DIR").expect("cargo names the folder of what a build makes");
    std::fs::write(format!("{out}/ready.rs"), code).expect("the file is written");
}

/// Reads the JSON of packs and of a place, each pack with the constant that holds its JSON,
/// and writes into the file `ready.rs` what a host of all of them is built from: `BUILT`, for
/// [`host`], and the function `place_ready`.
///
/// What [`Host::new`] looks at is looked at here, so a start does not. The names stand in one
/// text and the tables hold numbers alone: a table of texts would hold a pointer for each, and
/// the system writes every pointer of a program anew at each start. For the same reason a fact,
/// an action or an event is made by a function, and only where it is asked for.
///
/// # Panics
///
/// Where a text is not read as what it is, or the packs do not go with the place.
#[doc(hidden)]
pub fn write_host(packs: &[(&str, &str)], place: &str) {
    let place = Place::from_json(place).unwrap_or_else(|error| panic!("the place: {error}"));
    let read = |(text, constant): &(&str, &str)| {
        Pack::from_json(text).unwrap_or_else(|error| panic!("{constant}: {error}"))
    };
    let read: Vec<Pack> = packs.iter().map(read).collect();
    let host = Host::new(place.clone(), read.clone()).unwrap_or_else(|error| panic!("{error}"));
    let mut code = String::new();
    let mut whole = String::new();
    let mut numbers = [0; 3];
    for (pack, (_, constant)) in read.iter().zip(packs) {
        let kinds: [(&str, Vec<String>); 3] = [
            ("Fact", pack.facts.iter().map(fact_code).collect()),
            ("Action", pack.actions.iter().map(action_code).collect()),
            ("Event", pack.events.iter().map(event_code).collect()),
        ];
        let mut lists = Vec::new();
        for ((kind, made), number) in kinds.into_iter().zip(&mut numbers) {
            let small = kind.to_lowercase();
            let mut calls = Vec::new();
            for one in made {
                calls.push(format!("{small}_{number}()"));
                writeln!(
                    code,
                    "fn {small}_{number}() -> {HERE}::{kind} {{\n    {one}\n}}\n"
                )
                .expect("a text takes a line");
                *number += 1;
            }
            lists.push(list_code(&calls, String::clone));
        }
        let pack = format!(
            "{HERE}::pack({}, {}i64, {}, {}, {constant})",
            text_code(&pack.name),
            pack.version,
            lists.join(", "),
            texts_code(&pack.program),
        );
        writeln!(whole, "            {pack},").expect("a text takes a line");
    }
    for (kind, many) in ["Fact", "Action", "Event"].into_iter().zip(numbers) {
        let small = kind.to_lowercase();
        let arms: String = (0..many)
            .map(|number| format!("        {number} => {small}_{number}(),\n"))
            .collect();
        writeln!(
            code,
            "fn {small}_ready(at: usize) -> &'static {HERE}::{kind} {{\n    \
             static MADE: [{HERE}::Slot<{HERE}::{kind}>; {many}] = [const {{ {HERE}::Slot::new() }}; {many}];\n    \
             {HERE}::once(&MADE, at, |at| match at {{\n{arms}        \
             _ => unreachable!(\"the tables have no such number\"),\n    }})\n}}\n"
        )
        .expect("a text takes a line");
    }
    write!(
        code,
        "/// The packs of this crate, as its build script made them from their JSON.\n\
         fn packs_ready() -> Vec<cotl_core::Pack> {{\n    vec![\n{whole}    ]\n}}\n\n\
         /// The same, held for what goes through all of them.\n\
         fn packs_held() -> &'static [cotl_core::Pack] {{\n    \
         static MADE: std::sync::OnceLock<Vec<cotl_core::Pack>> = std::sync::OnceLock::new();\n    \
         {HERE}::whole(&MADE, packs_ready)\n}}\n\n\
         /// The place of this crate, as its build script made it from its JSON.\n\
         fn place_ready() -> cotl_core::Place {{\n    {}\n}}\n\n{}",
        place_code(&place),
        tables_code(&Tables::of(&host, &read)),
    )
    .expect("a text takes a line");
    written(&code);
}

/// The tables of the names of a host, before they are written down.
struct Tables {
    names: String,
    facts: Vec<Named>,
    families: Vec<Named>,
    actions: Vec<Named>,
    events: Vec<Named>,
    heads: Vec<Named>,
    pack_names: Vec<Named>,
    longest_fact: usize,
}

impl Tables {
    /// Those of a host that was given these packs.
    fn of(host: &Host, packs: &[Pack]) -> Self {
        let mut names = String::new();
        let mut add = |name: &str, number: usize, pack: usize, mounted: bool| {
            // A name that stands in another is there already.
            let from = names.find(name).unwrap_or_else(|| {
                names.push_str(name);
                names.len() - name.len()
            });
            let small = |of: usize| u16::try_from(of).expect("a table holds small numbers");
            let of_pack = u8::try_from(pack).expect("a host is built with few packs");
            named(
                small(from),
                small(name.len()),
                small(number),
                of_pack,
                mounted,
            )
        };
        let entries = host.entries();
        // The number that the first of a pack has among those of all.
        let firsts = |count: &dyn Fn(&Pack) -> usize| -> Vec<usize> {
            let before = |at: usize| packs[..at].iter().map(count).sum();
            (0..packs.len()).map(before).collect()
        };
        let mut table = |mut of: Vec<(String, Entry)>, firsts: &[usize]| -> Vec<Named> {
            of.sort_by(|(one, _), (other, _)| by_length(one, other));
            let row = |(name, entry): &(String, Entry)| {
                let number = firsts[entry.pack] + entry.at;
                add(name, number, entry.pack, entry.mounted)
            };
            of.iter().map(row).collect()
        };
        let facts = firsts(&|pack| pack.facts.len());
        let families = table(entries.families, &facts);
        let facts = table(entries.facts, &facts);
        let actions = table(entries.actions, &firsts(&|pack| pack.actions.len()));
        let events = table(entries.events, &firsts(&|pack| pack.events.len()));
        let mut heads = entries.heads;
        heads.sort_by(|one, other| by_length(one, other));
        let heads = heads.iter().map(|name| add(name, 0, 0, true)).collect();
        let pack_names = packs.iter().enumerate();
        let pack_names = pack_names
            .map(|(at, pack)| add(&pack.name, 0, at, true))
            .collect();
        Self {
            facts,
            families,
            actions,
            events,
            heads,
            pack_names,
            longest_fact: host.longest_fact(),
            names,
        }
    }
}

/// The tables as Rust, beside the functions that make what they name.
fn tables_code(tables: &Tables) -> String {
    let rows = |rows: &[Named]| {
        let row = |of: &Named| {
            format!(
                "{HERE}::named({}, {}, {}, {}, {})",
                of.from, of.bytes, of.number, of.pack, of.mounted
            )
        };
        let rows: Vec<String> = rows.iter().map(row).collect();
        format!("&[{}]", rows.join(", "))
    };
    format!(
        "/// The packs of this crate and its place, as its build script found them.\n\
         static BUILT: {HERE}::Built = {HERE}::Built {{\n    names: {:?},\n    \
         facts: {},\n    families: {},\n    actions: {},\n    events: {},\n    \
         heads: {},\n    pack_names: {},\n    longest_fact: {},\n    \
         fact: fact_ready,\n    action: action_ready,\n    event: event_ready,\n    \
         packs: packs_held,\n    place: place_ready,\n}};\n",
        tables.names,
        rows(&tables.facts),
        rows(&tables.families),
        rows(&tables.actions),
        rows(&tables.events),
        rows(&tables.heads),
        rows(&tables.pack_names),
        tables.longest_fact,
    )
}

/// What a host is built from: the names of its packs in tables, and the functions that make
/// what they name.
#[doc(hidden)]
#[derive(Debug)]
pub struct Built {
    /// All the names, one behind the other.
    pub names: &'static str,
    /// The tables that a name is looked for in are in the order of [`by_length`].
    pub facts: &'static [Named],
    /// Each by the words before its `*`.
    pub families: &'static [Named],
    pub actions: &'static [Named],
    pub events: &'static [Named],
    /// The first words of the names that the place mounts.
    pub heads: &'static [Named],
    /// In the order of the packs.
    pub pack_names: &'static [Named],
    pub longest_fact: usize,
    pub fact: fn(usize) -> &'static Fact,
    pub action: fn(usize) -> &'static Action,
    pub event: fn(usize) -> &'static Event,
    pub packs: fn() -> &'static [Pack],
    pub place: fn() -> Place,
}

/// A name of a table: where it stands among all the names, its number among the facts, the
/// actions or the events of all the packs, its pack, and whether the place mounts it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct Named {
    from: u16,
    bytes: u16,
    number: u16,
    pack: u8,
    pub(crate) mounted: bool,
}

#[doc(hidden)]
pub const fn named(from: u16, bytes: u16, number: u16, pack: u8, mounted: bool) -> Named {
    Named {
        from,
        bytes,
        number,
        pack,
        mounted,
    }
}

impl Built {
    pub(crate) fn name(&self, named: Named) -> &'static str {
        let from = usize::from(named.from);
        &self.names[from..from + usize::from(named.bytes)]
    }

    pub(crate) fn pack_name(&self, pack: usize) -> &'static str {
        self.name(self.pack_names[pack])
    }

    /// Where a name is, by a table that has it.
    pub(crate) fn entry(&self, table: &[Named], name: &str) -> Option<Entry> {
        let at = table.binary_search_by(|named| by_length(self.name(*named), name));
        let named = table[at.ok()?];
        Some(named.entry())
    }

    /// The entries of all names.
    pub(crate) fn entries(&self) -> Entries {
        let name = |named: &Named| self.name(*named).to_owned();
        let of = |table: &[Named]| {
            let table = table.iter();
            table.map(|named| (name(named), named.entry())).collect()
        };
        Entries {
            facts: of(self.facts),
            families: of(self.families),
            actions: of(self.actions),
            events: of(self.events),
            heads: self.heads.iter().map(name).collect(),
        }
    }
}

impl Named {
    fn entry(self) -> Entry {
        Entry {
            pack: self.pack.into(),
            at: self.number.into(),
            mounted: self.mounted,
        }
    }
}

/// Where a fact, an action or an event stands once it was asked for.
#[doc(hidden)]
pub type Slot<T> = OnceLock<Box<T>>;

/// How many facts, actions and events this process made for hosts that it was built with. A
/// test holds a start to it.
static MADE: AtomicUsize = AtomicUsize::new(0);

#[doc(hidden)]
pub fn made() -> usize {
    MADE.load(Ordering::Relaxed)
}

/// What has a number, which is made at the first use of it in a program.
#[doc(hidden)]
pub fn once<T>(slots: &'static [Slot<T>], at: usize, make: fn(usize) -> T) -> &'static T {
    slots[at].get_or_init(|| {
        MADE.fetch_add(1, Ordering::Relaxed);
        Box::new(make(at))
    })
}

/// All the packs, which are made at the first use that goes through them.
#[doc(hidden)]
pub fn whole(held: &'static OnceLock<Vec<Pack>>, make: fn() -> Vec<Pack>) -> &'static [Pack] {
    held.get_or_init(|| {
        let packs = make();
        let of = |pack: &Pack| pack.facts.len() + pack.actions.len() + pack.events.len();
        MADE.fetch_add(packs.iter().map(of).sum(), Ordering::Relaxed);
        packs
    })
}

/// The host that a program was built with.
#[doc(hidden)]
pub fn host(of: &'static Built) -> Host {
    Host::built(of)
}

/// What a host that a program was built with has otherwise than one that was given the same
/// packs and the same place, for the tests of a host: a name, or nothing.
#[doc(hidden)]
pub fn differs(built: &Host, given: &Host) -> Option<String> {
    built.differs(given)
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

/// The names that a place lists, in one text.
fn listed_code(names: &Listed) -> String {
    let names: Vec<&str> = names.iter().collect();
    let is_a_name = |name: &&str| !name.is_empty() && !name.contains(char::is_whitespace);
    assert!(
        names.iter().all(is_a_name),
        "no name has a space: {names:?}"
    );
    format!("{:?}", names.join(" "))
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
        "{HERE}::schema({}u16, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})",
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
        option_code(of.format(), |format| format!("{format:?}")),
        option_code(of.default(), json_code),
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
    let fact = format!(
        "{HERE}::fact({}, {}, {}, {}, {}, {}, {})",
        text_code(&of.name),
        words_code(&of.description),
        schema_code(&of.kind),
        option_code(of.params.as_ref(), schema_code),
        effects_code(&of.effect),
        of.stream,
        of.of_run,
    );
    if of.of_file {
        format!("{HERE}::of_file({fact})")
    } else {
        fact
    }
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
    let event = format!(
        "{HERE}::event({}, {}, {}, {}, {}, {}, {})",
        text_code(&of.name),
        words_code(&of.description),
        schema_code(&of.fields),
        option_code(of.asked_for.as_ref(), schema_code),
        list_code(&of.answers, answer_code),
        combine,
        option_code(of.within.as_ref(), |within| format!("{within:?}f64")),
    );
    match &of.gathers {
        Some(field) => format!("{HERE}::gathering({event}, {})", text_code(field)),
        None => event,
    }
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
        "{HERE}::place({}, {}u8, {}, {}, {}, {}, {}, {}, {}u32, {HERE}::limits({}u64, {}u64, \
         {}u64, {}u32, {}u64), {})",
        text_code(&of.name),
        of.level,
        listed_code(&of.packs),
        option_code(of.only.as_ref(), listed_code),
        of.keeps,
        of.waits,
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
        of_file: false,
        is_asked_for: false,
    }
}

/// A fact whose value depends on the file that the use is written in.
#[doc(hidden)]
#[inline(always)]
pub fn of_file(fact: Fact) -> Fact {
    Fact {
        of_file: true,
        ..fact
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
        is_asked_for: false,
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
        gathers: None,
    }
}

/// The event, which gathers in this field.
#[doc(hidden)]
#[inline(always)]
pub fn gathering(event: Event, field: String) -> Event {
    Event {
        gathers: Some(field),
        ..event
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
    default: Option<Json>,
) -> Schema {
    let schema = Schema {
        kinds: Kinds::of_bits(kinds),
        required,
        closed,
        items: items.map(Box::new),
        one_of: one_of.map(|values| Box::new(OneOf::new(values))),
        numbers: Range::between(numbers),
        elements: Range::between(elements),
        description: description.map(Words::Borrowed),
        seldom: Seldom::of(format.map(Box::from), default),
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
    packs: &'static str,
    only: Option<&'static str>,
    keeps: bool,
    waits: bool,
    units: Option<u64>,
    calls: Option<u64>,
    parallel: u32,
    limits: Limits,
    sources: Vec<String>,
) -> Place {
    Place {
        name,
        level,
        packs: Listed::built(packs),
        only: only.map(Listed::built),
        keeps,
        waits,
        units,
        calls,
        parallel,
        limits,
        sources,
        taken_for_source: None,
        gave_way: Vec::new(),
        programs: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: &str = r#"{"place": "p", "level": 3, "packs": ["a", "b", "timer"], "only": ["env.*", "pane.*", "a.b.c", "left", "came", "both"]}"#;
    const PACKS: [&str; 4] = [
        // Nobody mounts this one, and it has a name of the next.
        r#"{"pack": "other", "facts": [{"name": "both"}, {"name": "pane"}], "actions": [{"name": "pane.zoom", "description": "of the other"}]}"#,
        r#"{"pack": "a", "facts": [{"name": "env.*", "type": {"type": "string"}}, {"name": "both", "type": {"type": "number"}}, {"name": "a.b.c"}], "actions": [{"name": "pane.zoom"}, {"name": "zoom"}]}"#,
        r#"{"pack": "b", "facts": [{"name": "job.*"}], "actions": [{"name": "pane.wide"}], "program": ["b"]}"#,
        r#"{"pack": "timer", "events": [{"name": "left"}, {"name": "came"}, {"name": "gone"}, {"name": "at"}]}"#,
    ];

    fn read() -> Vec<Pack> {
        let read = |text| Pack::from_json(text).expect("a pack");
        PACKS.into_iter().map(read).collect()
    }

    fn given(place: &str) -> Host {
        Host::new(Place::from_json(place).expect("a place"), read()).expect("they go together")
    }

    fn held() -> &'static [Pack] {
        static HELD: OnceLock<Vec<Pack>> = OnceLock::new();
        whole(&HELD, read)
    }

    /// The host of the tables, as a program has it that was built with them.
    fn built() -> Host {
        let tables = Tables::of(&given(PLACE), &read());
        fn kept(rows: Vec<Named>) -> &'static [Named] {
            Vec::leak(rows)
        }
        host(Box::leak(Box::new(Built {
            names: String::leak(tables.names),
            facts: kept(tables.facts),
            families: kept(tables.families),
            actions: kept(tables.actions),
            events: kept(tables.events),
            heads: kept(tables.heads),
            pack_names: kept(tables.pack_names),
            longest_fact: tables.longest_fact,
            fact: |at| held().iter().flat_map(|pack| &pack.facts).nth(at).unwrap(),
            action: |at| {
                held()
                    .iter()
                    .flat_map(|pack| &pack.actions)
                    .nth(at)
                    .unwrap()
            },
            event: |at| held().iter().flat_map(|pack| &pack.events).nth(at).unwrap(),
            packs: held,
            place: || Place::from_json(PLACE).expect("a place"),
        })))
    }

    #[test]
    fn a_host_that_was_built_is_the_one_that_was_given_the_same() {
        let (built, given) = (built(), given(PLACE));
        assert_eq!(differs(&built, &given), None);
        assert_eq!(differs(&given, &built), None);
        assert_eq!(built.described_json(), given.described_json());
        assert_eq!(built.names(), given.names());
        // Neither mounts what the other does not.
        assert_eq!(built.more_than(&given), Vec::<String>::new());
        assert_eq!(given.more_than(&built), Vec::<String>::new());
        // What each is asked for a file: of a family, of a name that two packs have, and
        // of names that are not there.
        for name in [
            "env.HOME",
            "env",
            "both",
            "pane",
            "pane.zoom",
            "pane.wide",
            "a.b.c",
            "a.b",
            "job.x",
            "left",
            "gone",
            "went",
            "at",
            "",
            "é",
        ] {
            assert_eq!(built.has(name), given.has(name), "{name}");
            assert_eq!(built.fact_type(name), given.fact_type(name), "{name}");
            assert_eq!(built.params(name), given.params(name), "{name}");
            assert_eq!(built.event_named(name), given.event_named(name), "{name}");
            assert_eq!(
                built.begins_a_name(name),
                given.begins_a_name(name),
                "{name}"
            );
        }
        for source in [
            "on left => 1",
            "on gone => 1",
            "on lefd => 1",
            "action main() {\n  pane.zoom\n  pane.zoon\n}\n",
            "let x = env.HOME ++ both ++ jobs.x ++ job.x\n",
        ] {
            let told = |host| format!("{:?}", crate::check(source, host));
            assert_eq!(told(&built), told(&given), "{source}");
        }
    }

    /// The comparison itself sees another place, and a name that is mounted otherwise.
    #[test]
    fn what_a_place_says_of_its_runs_is_in_its_code() {
        let code = |more: &str| {
            let of = format!(r#"{{"place": "p", "level": 3, "packs": []{more}}}"#);
            place_code(&Place::from_json(&of).expect("a place"))
        };
        let plain = code("");
        assert!(plain.contains("None, false, true, None"), "{plain}");
        assert!(code(r#", "waits": false"#).contains("None, false, false, None"));
        assert!(code(r#", "keeps": true"#).contains("None, true, true, None"));
    }

    #[test]
    fn a_host_of_another_place_differs() {
        let other = PLACE.replace(r#", "both""#, "");
        assert!(differs(&built(), &given(&other)).is_some());
    }
}
