//! A place and what it mounts, told as lines of JSON and to a person (RFC 0018, "The
//! tool": `cotl describe place`).
//!
//! The lines of JSON are the host's own data again: the place as a place is written,
//! and each entry as its pack writes it, with `kind` before it. So what is printed can
//! be read back as a place and as the entries of a pack, and no field of a pack is
//! lost on the way, also one that this reader passes over.

use crate::failure::Work;
use crate::host::{Host, Mounted};
use crate::json::Json;
use crate::listed::Listed;
use crate::names::listed;
use crate::pack::{Action, Event, Fact, Kinds, Limits, Pack, Schema};
use crate::value::{Record, Value};
use std::fmt::Write as _;

/// Which list of a pack an entry stands in, and the `kind` of its line.
#[derive(Clone, Copy)]
enum Of {
    Fact,
    Action,
    Event,
}

impl Of {
    const fn kind(self) -> &'static str {
        match self {
            Self::Fact => "fact",
            Self::Action => "action",
            Self::Event => "event",
        }
    }

    const fn list(self) -> &'static str {
        match self {
            Self::Fact => "facts",
            Self::Action => "actions",
            Self::Event => "events",
        }
    }
}

impl Host {
    /// The packs that the place mounts, in the order in which it names them.
    fn in_order(&self) -> impl Iterator<Item = &Pack> {
        let names = &self.place().packs;
        names
            .iter()
            .filter_map(|name| self.packs().iter().find(|pack| pack.name == name))
    }

    /// The place and what it mounts, as lines of JSON: an object of kind `place`, and
    /// then one of kind `fact`, `action` or `event` for each entry that is mounted, pack
    /// after pack in the order of the place.
    ///
    /// The object of the place has the fields of a place as it is written, with the
    /// limits that hold there, and `versions`, the version of each pack by its name. An
    /// entry has `pack`, the name of its pack, and then its own fields as the pack
    /// writes them.
    pub fn described_json(&self) -> Vec<String> {
        let mut lines = vec![written(&self.place_as_json())];
        lines.extend(self.entries_json(&[Of::Fact, Of::Action, Of::Event], None));
        lines
    }

    /// The entries of one kind that the place mounts, or the one of a name, as
    /// [`Host::described_json`] writes them.
    pub(crate) fn told_json(&self, entry: Entry, name: Option<&str>) -> Vec<String> {
        let name = match name {
            Some(name) => match self.written_as(entry, name) {
                Some(name) => Some(name),
                None => return Vec::new(),
            },
            None => None,
        };
        self.entries_json(&[entry.of()], name)
    }

    /// The name under which the pack writes an entry that the place mounts: that of a
    /// family for a name of the family.
    fn written_as<'a>(&'a self, entry: Entry, name: &'a str) -> Option<&'a str> {
        match entry {
            Entry::Fact => match self.fact(name) {
                Mounted::Here(fact) => Some(fact.name.as_str()),
                _ => None,
            },
            Entry::Action => matches!(self.action(name), Mounted::Here(_)).then_some(name),
            Entry::Event => matches!(self.event(name), Mounted::Here(_)).then_some(name),
        }
    }

    fn entries_json(&self, kinds: &[Of], only: Option<&str>) -> Vec<String> {
        let mut lines = Vec::new();
        for pack in self.in_order() {
            let source = pack.source.json();
            for &of in kinds {
                let Some(Json::List(entries)) = source.get(of.list()) else {
                    continue;
                };
                for entry in entries {
                    let Json::Object(fields) = entry else {
                        continue;
                    };
                    let mounted = matches!(entry.get("name"), Some(Json::Text(name)) if match of {
                        Of::Fact => self.place().mounts_fact(&pack.name, name, is_stream(entry)),
                        Of::Event => self.place().mounts_event(&pack.name, name),
                        Of::Action => self.place().mounts(name),
                    } && only.is_none_or(|only| only == name));
                    if !mounted {
                        continue;
                    }
                    let mut line = vec![
                        ("kind".to_owned(), Json::Text(of.kind().to_owned())),
                        ("pack".to_owned(), Json::Text(pack.name.clone())),
                    ];
                    line.extend(fields.iter().cloned());
                    // A use waits for the program or the source, whatever the pack says.
                    if self.place().asks_for(&pack.name) {
                        line.retain(|(name, _)| name != "waits");
                    }
                    // The host starts a program for the action: what that adds to the
                    // entry is no word of the pack's.
                    if !matches!(of, Of::Event) && self.place().has_program(&pack.name) {
                        let is_it = |one: &str| matches!(entry.get("name"), Some(Json::Text(name)) if name == one);
                        let effect = match of {
                            Of::Fact => {
                                let fact = pack.facts.iter().find(|fact| is_it(&fact.name));
                                fact.map(|fact| &fact.effect)
                            }
                            _ => {
                                let mut actions = pack.actions.iter();
                                let action = actions.find(|action| is_it(&action.name));
                                action.map(|action| &action.effect)
                            }
                        };
                        let effect = effect.map_or(&[][..], |effect| &effect.every);
                        let effect = effect.iter().map(|word| Json::Text(word.clone()));
                        line.retain(|(name, _)| name != "effect" && name != "of_run");
                        line.push(("effect".to_owned(), Json::List(effect.collect())));
                        line.push(("of_run".to_owned(), Json::Bool(true)));
                    }
                    lines.push(written(&Json::Object(line)));
                }
            }
        }
        lines
    }

    fn place_as_json(&self) -> Json {
        let place = self.place();
        let text = |text: &str| Json::Text(text.to_owned());
        let texts = |texts: &Listed| Json::List(texts.iter().map(text).collect());
        let count = |count: u64| Json::Int(i64::try_from(count).unwrap_or(i64::MAX));
        let mut fields = vec![
            ("kind".to_owned(), text("place")),
            ("place".to_owned(), text(&place.name)),
            ("level".to_owned(), Json::Int(i64::from(place.level))),
            ("packs".to_owned(), texts(&place.packs)),
            (
                "versions".to_owned(),
                Json::Object(
                    self.in_order()
                        .map(|pack| (pack.name.clone(), Json::Int(pack.version)))
                        .collect(),
                ),
            ),
        ];
        if let Some(only) = &place.only {
            fields.push(("only".to_owned(), texts(only)));
        }
        fields.push(("keeps".to_owned(), Json::Bool(place.keeps)));
        if !place.waits {
            fields.push(("waits".to_owned(), Json::Bool(false)));
        }
        if let Some(units) = place.units {
            fields.push(("units".to_owned(), count(units)));
        }
        if let Some(calls) = place.calls {
            fields.push(("calls".to_owned(), count(calls)));
        }
        fields.push(("parallel".to_owned(), count(u64::from(place.parallel))));
        if let Some(hosts) = place.hosts() {
            let hosts = hosts.written().iter().map(|host| text(host));
            fields.push(("hosts".to_owned(), Json::List(hosts.collect())));
        }
        let limits = place.limits;
        let mut held = vec![
            ("text".to_owned(), count(limits.text)),
            ("file".to_owned(), count(limits.file)),
            ("list".to_owned(), count(limits.list)),
            ("depth".to_owned(), count(u64::from(limits.depth))),
        ];
        if place.keeps {
            held.push(("kept".to_owned(), count(limits.kept)));
        }
        fields.push(("limits".to_owned(), Json::Object(held)));
        Json::Object(fields)
    }

    /// The place and what it mounts, for a person: the place, and then each entry
    /// with how it is used, what it gives, what it does, and what each of its
    /// parameters takes. A blank line stands between two of them.
    pub fn described(&self) -> Vec<String> {
        let place = self.place();
        let mut lines = vec![format!("place {}", place.name)];
        let mut say = |name: &str, value: String| lines.push(format!("    {name}: {value}"));
        say("level", place.level.to_string());
        let packs: Vec<String> = self
            .in_order()
            .map(|pack| format!("{} {}", pack.name, pack.version))
            .collect();
        say("packs", packs.join(", "));
        if let Some(only) = &place.only {
            say("only", only.as_slice().join(", "));
        }
        let limit =
            |limit: Option<u64>| limit.map_or("no limit".to_owned(), |most| most.to_string());
        say("units", limit(place.units));
        say("calls", limit(place.calls));
        say("parallel", place.parallel.to_string());
        if let Some(hosts) = place.hosts() {
            let none = || "none".to_owned();
            let all = Some(hosts.written().join(", ")).filter(|all| !all.is_empty());
            say("hosts", all.unwrap_or_else(none));
        }
        say("keeps", if place.keeps { "yes" } else { "no" }.to_owned());
        if !place.waits {
            say("waits", "no".to_owned());
        }
        let limits = place.limits;
        let mut held = format!(
            "a text of {} bytes, a file of {} bytes, a list of {} elements, {} deep",
            limits.text, limits.file, limits.list, limits.depth
        );
        if place.keeps {
            let _ = write!(held, ", {} bytes kept for a file", limits.kept);
        }
        say("limits", held);
        for pack in self.in_order() {
            let facts = pack.facts.iter();
            for fact in facts.filter(|fact| place.mounts_fact(&pack.name, &fact.name, fact.stream))
            {
                lines.push(String::new());
                lines.extend(fact_told(fact));
            }
            let actions = pack.actions.iter();
            for action in actions.filter(|action| place.mounts(&action.name)) {
                lines.push(String::new());
                lines.extend(action_told(action));
            }
            let events = pack.events.iter();
            for event in events.filter(|event| place.mounts_event(&pack.name, &event.name)) {
                lines.push(String::new());
                lines.extend(event_told(event));
            }
        }
        lines
    }
}

/// Whether an entry of the facts of a pack is a stream.
fn is_stream(entry: &Json) -> bool {
    matches!(entry.get("stream"), Some(Json::Bool(true)))
}

/// What a place mounts under a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Entry {
    /// A fact.
    Fact,
    /// An action.
    Action,
    /// An event.
    Event,
}

impl Entry {
    const fn of(self) -> Of {
        match self {
            Self::Fact => Of::Fact,
            Self::Action => Of::Action,
            Self::Event => Of::Event,
        }
    }

    /// The word for it: `fact`, `action` or `event`.
    pub const fn as_str(self) -> &'static str {
        self.of().kind()
    }
}

impl Host {
    /// What [`Host::described`] tells of one entry that the place mounts.
    pub fn told(&self, entry: Entry, name: &str) -> Option<Vec<String>> {
        match entry {
            Entry::Fact => match self.fact(name) {
                Mounted::Here(fact) => Some(fact_told(fact)),
                _ => None,
            },
            Entry::Action => match self.action(name) {
                Mounted::Here(action) => Some(action_told(action)),
                _ => None,
            },
            Entry::Event => match self.event(name) {
                Mounted::Here(event) => Some(event_told(event)),
                _ => None,
            },
        }
    }

    /// An entry that the place mounts, as its pack writes it: a record of its fields,
    /// those that this reader passes over among them. A host that writes more of an
    /// entry into its pack than the language reads, as who may use an action, reads
    /// it here, and keeps no second list.
    ///
    /// The record is made at each call. Of a pack that a program holds ready, the
    /// text is read for it each time.
    pub fn written_entry(&self, entry: Entry, name: &str) -> Option<Record> {
        let (of, name) = (entry.of(), self.written_as(entry, name)?);
        // A pack that the place does not mount may have the name as well.
        self.in_order().find_map(|pack| {
            let source = pack.source.json();
            let Some(Json::List(entries)) = source.get(of.list()) else {
                return None;
            };
            let found = entries.iter().find(
                |entry| matches!(entry.get("name"), Some(Json::Text(text)) if text == name),
            )?;
            // No work is counted for what a host wrote itself, and an entry past the
            // sizes that a place has by default is not given.
            let mut free = Work::new(None, Limits::default());
            match Value::of_json(found, &mut free) {
                Ok(Value::Record(fields)) => Some(fields),
                _ => None,
            }
        })
    }

    /// Every entry of a kind that the place mounts, each as [`Host::written_entry`]
    /// gives it, in the order of [`Host::names`]. A pack is gone through once here,
    /// where asking name by name goes through it for each name: a host whose packs
    /// have thousands of entries asks for all of them. An entry past the sizes that
    /// a place has by default is not among them.
    pub fn written_entries(&self, entry: Entry) -> Vec<Record> {
        let of = entry.of();
        let place = self.place();
        let mut all = Vec::new();
        for pack in self.in_order() {
            let source = pack.source.json();
            let Some(Json::List(entries)) = source.get(of.list()) else {
                continue;
            };
            for found in entries {
                let Some(Json::Text(name)) = found.get("name") else {
                    continue;
                };
                let mounted = match entry {
                    Entry::Fact => place.mounts_fact(&pack.name, name, is_stream(found)),
                    Entry::Action => place.mounts(name),
                    Entry::Event => place.mounts_event(&pack.name, name),
                };
                if !mounted {
                    continue;
                }
                let mut free = Work::new(None, Limits::default());
                if let Ok(Value::Record(fields)) = Value::of_json(found, &mut free) {
                    all.push(fields);
                }
            }
        }
        all
    }

    /// The name of each entry that the place mounts, with what it is, in the order in
    /// which [`Host::described`] tells of them.
    pub fn names(&self) -> Vec<(Entry, &str)> {
        let place = self.place();
        let mut names = Vec::new();
        for pack in self.in_order() {
            let facts = pack.facts.iter();
            let facts = facts.filter(|fact| place.mounts_fact(&pack.name, &fact.name, fact.stream));
            names.extend(facts.map(|fact| (Entry::Fact, fact.name.as_str())));
            let actions = pack.actions.iter();
            let actions = actions.filter(|action| place.mounts(&action.name));
            names.extend(actions.map(|action| (Entry::Action, action.name.as_str())));
            let events = pack.events.iter();
            let events = events.filter(|event| place.mounts_event(&pack.name, &event.name));
            names.extend(events.map(|event| (Entry::Event, event.name.as_str())));
        }
        names
    }
}

fn written(json: &Json) -> String {
    let mut out = String::new();
    json.write(&mut out);
    out
}

/// What fits a schema, in the words of the language: `a text or none`, `a list of
/// texts`, `"show" or "drop"`.
fn takes(schema: &Schema) -> String {
    if let Some(values) = &schema.one_of {
        let values: Vec<String> = values.iter().map(written).collect();
        return listed(&values, "or");
    }
    if schema.kinds == Kinds::ANY {
        return "any value".to_owned();
    }
    if schema.kinds == Kinds::NONE {
        return "nothing".to_owned();
    }
    let kinds = schema.kinds;
    let mut words: Vec<String> = Vec::new();
    if kinds.has(Kinds::STRING) {
        let is_time = schema.format() == Some("date-time");
        words.push(if is_time { "a time" } else { "a text" }.to_owned());
    }
    if kinds.has(Kinds::BYTES) {
        words.push("bytes".to_owned());
    }
    let number = if kinds.has(Kinds::NUMBER) {
        Some("a number")
    } else if kinds.has(Kinds::INTEGER) {
        Some("an int")
    } else if kinds.meets(Kinds::FRACTION) {
        Some("a num")
    } else {
        None
    };
    words.extend(number.map(|number| in_range(number, schema)));
    if kinds.has(Kinds::BOOLEAN) {
        words.push("a bool".to_owned());
    }
    if kinds.has(Kinds::ARRAY) {
        words.push(list("a list", schema));
    }
    // The fields of a record are a list of their own: what follows them stands after
    // a comma.
    let mut with_fields = false;
    if kinds.has(Kinds::OBJECT) {
        let names: Vec<String> = schema.properties().map(str::to_owned).collect();
        with_fields = names.len() > 1;
        words.push(if names.is_empty() {
            "a record".to_owned()
        } else {
            format!("a record with {}", listed(&names, "and"))
        });
    }
    if kinds.has(Kinds::NULL) {
        words.push("none".to_owned());
    }
    match words.as_slice() {
        [most @ .., last] if with_fields && !most.is_empty() => {
            format!("{}, or {last}", most.join(", "))
        }
        _ => listed(&words, "or"),
    }
}

/// A number with the range that its schema has for it: `an int from 1 to 255`, `a
/// number of 0 or more`, `ints of at most 5`.
fn in_range(number: &str, schema: &Schema) -> String {
    match &schema.numbers {
        None => number.to_owned(),
        Some(range) => {
            let taken = range.words();
            let of = if taken.starts_with("from ") {
                ""
            } else {
                "of "
            };
            format!("{number} {of}{taken}")
        }
    }
}

/// A list, or lists, with what the elements are and how many: `a list of texts`,
/// `a list of 1 or more texts`, `lists of 2 to 4 values`.
fn list(word: &str, schema: &Schema) -> String {
    let elements = match (&schema.items, &schema.elements) {
        (None, None) => return word.to_owned(),
        (Some(items), _) => several(items),
        (None, Some(_)) => "elements".to_owned(),
    };
    let count = schema.elements.as_ref().map(|range| range.words());
    match count.as_deref() {
        None => format!("{word} of {elements}"),
        Some(count) => {
            let count = count.strip_prefix("from ").unwrap_or(count);
            format!("{word} of {count} {elements}")
        }
    }
}

/// The elements of a list by their schema, as `texts`.
fn several(schema: &Schema) -> String {
    let one = |kinds: Kinds| schema.kinds == kinds;
    if schema.one_of.is_some() {
        format!("values that are each {}", takes(schema))
    } else if one(Kinds::STRING) && schema.format() == Some("date-time") {
        "times".to_owned()
    } else if one(Kinds::STRING) {
        "texts".to_owned()
    } else if one(Kinds::BYTES) {
        // `a list of bytes` would be read as one of numbers.
        "values that are each bytes".to_owned()
    } else if one(Kinds::INTEGER) {
        in_range("ints", schema)
    } else if one(Kinds::NUMBER) {
        in_range("numbers", schema)
    } else if one(Kinds::BOOLEAN) {
        "bools".to_owned()
    } else if one(Kinds::OBJECT) {
        "records".to_owned()
    } else if schema.kinds != Kinds::ANY
        && schema.kinds != Kinds::NULL
        && schema.kinds.has(Kinds::NULL)
    {
        let held = Schema {
            kinds: schema.kinds.without(Kinds::NULL),
            ..schema.clone()
        };
        format!("{} or none", several(&held))
    } else if one(Kinds::ARRAY) {
        list("lists", schema)
    } else {
        "values".to_owned()
    }
}

/// The lines for the members of an object: each with what it takes, with the effect that
/// only a use with it has, by its place, and with what its schema says of it. A `?`
/// after the name marks one that may be left out.
fn members<'e>(schema: &Schema, effect: impl Fn(usize) -> &'e [String], lines: &mut Vec<String>) {
    for (at, (name, member)) in schema.properties.iter().enumerate() {
        let optional = if schema.required.iter().any(|of| *of == **name) {
            ""
        } else {
            "?"
        };
        let mut line = format!("    {name}{optional}: {}", takes(member));
        if let words @ [_, ..] = effect(at) {
            let _ = write!(line, ", with the effect {}", words.join(", "));
        }
        if let Some(description) = &member.description {
            let _ = write!(line, ". {description}");
        }
        lines.push(line);
    }
}

fn effect(words: &[String], lines: &mut Vec<String>) {
    if !words.is_empty() {
        lines.push(format!("    effect: {}", words.join(", ")));
    }
}

fn fact_told(fact: &Fact) -> Vec<String> {
    let params = fact.params.as_ref();
    let names: Vec<&str> = params.map_or(Vec::new(), |params| {
        params.properties.iter().map(|(name, _)| &**name).collect()
    });
    let used = if params.is_some() {
        format!("{}({})", fact.name, names.join(", "))
    } else {
        fact.name.clone()
    };
    let gives = if fact.stream {
        format!("a stream of {}", several(&fact.kind))
    } else {
        takes(&fact.kind)
    };
    let mut lines = vec![format!("fact {used} gives {gives}")];
    if !fact.description.is_empty() {
        lines.push(format!("    {}", fact.description));
    }
    if let Some(family) = fact.family() {
        lines.push(format!(
            "    A family: a fact for each word in place of `*`, as `{family}.name`."
        ));
    }
    effect(&fact.effect.every, &mut lines);
    if fact.of_run {
        lines.push(OF_RUN.to_owned());
    }
    if fact.of_file {
        lines.push(OF_FILE.to_owned());
    }
    if let Some(params) = params {
        members(params, |at| fact.effect.of_parameter(at), &mut lines);
    }
    lines
}

/// What is told of a fact that is of a file.
const OF_FILE: &str = "    of the file that the use is written in";

/// What is told of a fact or an action that is of the run.
const OF_RUN: &str =
    "    of the run: no action of the file that a call with `parallel` uses reaches it";

/// How an action is used in a step: its main argument without its name, and after it
/// the others by their names, in brackets where one may be left out.
fn used(name: &str, params: &Schema, main: Option<&str>) -> String {
    let mut words = vec![name.to_owned()];
    let needed = |name: &str| params.required.iter().any(|required| required == name);
    if let Some(main) = main {
        words.push(if needed(main) {
            main.to_owned()
        } else {
            format!("[{main}]")
        });
    }
    for (name, _) in &params.properties {
        if Some(&**name) == main {
            continue;
        }
        words.push(if needed(name) {
            format!("{name}=")
        } else {
            format!("[{name}=]")
        });
    }
    words.join(" ")
}

fn action_told(action: &Action) -> Vec<String> {
    let mut lines = vec![format!(
        "action {}",
        used(&action.name, &action.params, action.main.as_deref())
    )];
    if !action.description.is_empty() {
        lines.push(format!("    {}", action.description));
    }
    lines.push(if action.gives.fits_nothing() {
        "    gives: nothing, since it always fails".to_owned()
    } else {
        format!("    gives: {}", takes(&action.gives))
    });
    if action.effect.is_said {
        effect(&action.effect.every, &mut lines);
    } else {
        lines.push("    effect: unknown, since the pack does not say it".to_owned());
    }
    if action.of_run {
        lines.push(OF_RUN.to_owned());
    }
    if !action.waits {
        lines.push("    waits: no, it is done at once".to_owned());
    }
    members(
        &action.params,
        |at| action.effect.of_parameter(at),
        &mut lines,
    );
    lines
}

fn event_told(event: &Event) -> Vec<String> {
    let mut lines = vec![format!("event {}", event.name)];
    if !event.description.is_empty() {
        lines.push(format!("    {}", event.description));
    }
    if let Some(asked) = &event.asked_for {
        let mut line = format!("    asked for: {}", takes(asked));
        if let Some(description) = &asked.description {
            let _ = write!(line, ". {description}");
        }
        lines.push(line);
    }
    members(&event.fields, |_| &[], &mut lines);
    for answer in &event.answers {
        lines.push(format!(
            "    answer: {}",
            used(&answer.name, &answer.params, answer.main.as_deref())
        ));
    }
    if let Some(within) = event.within {
        lines.push(format!("    within: {within} s"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use crate::fits::Taker;
    use crate::pack::Place;

    use super::*;

    const PACK: &str = r#"{"pack": "guard", "version": 3,
        "facts": [
            {"name": "branch", "type": {"type": ["string", "null"]}, "description": "The branch.", "future": [1, 2]},
            {"name": "log.lines", "type": {"type": "string"}, "stream": true, "effect": ["reads"],
             "params": {"type": "object", "properties": {"path": {"type": "string", "description": "Where."}}, "required": ["path"]}},
            {"name": "log.var.*", "type": {"type": "string"}, "description": "A variable of the log.", "since": 2},
            {"name": "hidden", "type": {"type": "string", "format": "date-time"}}
        ],
        "actions": [
            {"name": "log.add", "description": "Adds a line.", "main": "text", "effect": ["writes"],
             "params": {"type": "object", "properties": {"text": {"type": "string"}, "to": {"enum": ["log", "screen"], "effect": ["shows", "reads"], "description": "Where to."},
                        "tags": {"type": "array", "items": {"type": "string"}}}, "required": ["text"]},
             "gives": {"type": "object", "properties": {"line": {"type": "integer"}}}},
            {"name": "log.end", "effect": [], "gives": false}
        ],
        "events": [
            {"name": "tool.use", "description": "A tool is used.", "within": 0.05,
             "asked_for": {"type": "string", "description": "The tool."},
             "fields": {"type": "object", "properties": {"at": {"type": "string", "format": "date-time"}}},
             "answers": [{"name": "deny", "main": "text",
                          "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
                         {"name": "allow"}],
             "combine": ["deny", "allow"]}
        ]}"#;

    fn host() -> Host {
        let place = Place::from_json(
            r#"{"place": "guard", "level": 2, "packs": ["guard"], "only": ["branch", "log.*", "tool.use"],
                "units": 10000, "calls": 100, "limits": {"text": 4096}}"#,
        )
        .unwrap();
        Host::new(place, vec![Pack::from_json(PACK).unwrap()]).unwrap()
    }

    /// Of the facts of a source, and of those of the program of a pack, the streams alone.
    #[test]
    fn of_the_facts_that_are_asked_for_the_streams_are_told() {
        let pack = || Pack::from_json(PACK).unwrap();
        let own = r#"{"place": "own", "level": 3, "packs": []}"#;
        let place = || Place::from_json(own).unwrap();
        for place in [place().with_source(&pack()), place().with_program(&pack())] {
            let host = Host::new(place, vec![pack()]).unwrap();
            let lines = host.described_json();
            let facts = lines
                .iter()
                .filter(|line| line.contains(r#""kind": "fact""#));
            let facts: Vec<&String> = facts.collect();
            assert!(
                matches!(facts[..], [fact] if fact.contains(r#""log.lines""#)),
                "{facts:?}"
            );
            assert_eq!(host.told_json(Entry::Fact, None).len(), 1);
            let told = host.written_entries(Entry::Fact);
            let names = told.iter().map(|fact| fact.get(&"name".into()));
            let names: Vec<String> = names.map(|name| name.unwrap().written()).collect();
            assert_eq!(names, [r#""log.lines""#]);
            let mut names = host.names();
            names.retain(|(of, _)| *of == Entry::Fact);
            assert_eq!(names, [(Entry::Fact, "log.lines")]);
        }
    }

    #[test]
    fn a_host_reads_an_entry_as_its_pack_writes_it_and_what_an_action_takes() {
        let host = host();
        // A field that the reader passes over is among the fields of the entry.
        let branch = host.written_entry(Entry::Fact, "branch").unwrap();
        let names: Vec<&str> = branch.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["name", "type", "description", "future"]);
        let future = Value::list(vec![Value::Int(1), Value::Int(2)]);
        assert!(
            branch
                .get_str("future")
                .is_some_and(|value| value.equals(&future))
        );
        assert!(host.written_entry(Entry::Action, "log.add").is_some());
        assert!(host.written_entry(Entry::Event, "tool.use").is_some());
        // A name of a family has the entry of the family, by that name and by the
        // family's own.
        for name in ["log.var.level", "log.var.*"] {
            let entry = host.written_entry(Entry::Fact, name).unwrap();
            assert!(
                entry
                    .get_str("name")
                    .unwrap()
                    .equals(&Value::text("log.var.*"))
            );
            assert!(entry.get_str("since").unwrap().equals(&Value::Int(2)));
            assert_eq!(
                host.told(Entry::Fact, name).unwrap()[0],
                "fact log.var.* gives a text"
            );
        }
        assert!(host.written_entry(Entry::Fact, "log.var").is_none());
        assert!(host.written_entry(Entry::Action, "log.var.level").is_none());
        // An entry is asked for as what it is, and one that the place does not mount
        // is not given, nor is one that no pack has.
        assert!(host.written_entry(Entry::Action, "branch").is_none());
        assert!(host.written_entry(Entry::Fact, "hidden").is_none());
        assert!(host.written_entry(Entry::Fact, "nothing").is_none());
        // Every entry of a kind, in one pass: each is the entry that its name
        // gives, in the order of the names, and no other is among them.
        for entry in [Entry::Fact, Entry::Action, Entry::Event] {
            let names = host.names().into_iter();
            let names: Vec<&str> = names
                .filter_map(|(kind, name)| (kind == entry).then_some(name))
                .collect();
            let all = host.written_entries(entry);
            assert_eq!(all.len(), names.len(), "{entry:?}");
            assert!(!names.is_empty(), "{entry:?}");
            for (written, name) in all.into_iter().zip(names) {
                let alone = host.written_entry(entry, name).unwrap();
                assert!(written.get_str("name").unwrap().equals(&Value::text(name)));
                assert!(
                    Value::Record(written).equals(&Value::Record(alone)),
                    "{name}"
                );
            }
        }
        // What an action takes, as the reader holds a use in a file to it.
        let params = host.params("log.add").unwrap();
        assert_eq!(
            params.properties().collect::<Vec<_>>(),
            ["text", "to", "tags"]
        );
        assert_eq!(params.required(), ["text"]);
        assert!(params.is_closed());
        assert_eq!(params.kinds(), Kinds::OBJECT);
        let to = params.property("to").unwrap();
        assert_eq!(to.kinds(), Kinds::STRING);
        assert_eq!(to.refuses(&Value::text("log"), Taker::Named("to")), None);
        // The sentence and its parts are those of a use in a file.
        let taker = Taker::Parameter {
            name: "to",
            of: "log.add",
        };
        let misfit = to.refuses(&Value::text("paper"), taker).unwrap();
        assert_eq!(
            misfit.message,
            "`to` of `log.add` is one of the values that its schema names, and this is none of them"
        );
        let about = &misfit.about;
        assert_eq!(about.why(), Some(crate::Why::OneOf));
        assert_eq!(
            (about.name(), about.within()),
            (Some("to"), Some("log.add"))
        );
        assert_eq!(
            params
                .property("tags")
                .unwrap()
                .refuses(&Value::list(vec![Value::Int(1)]), Taker::Named("tags"))
                .unwrap()
                .message,
            "an element of `tags` takes a text, and this is an int"
        );
        assert!(params.property("nothing").is_none());
        assert!(host.params("log.nothing").is_none() && host.params("branch").is_none());
        assert!(
            host.params("log.end")
                .is_some_and(|params| params.properties().len() == 0)
        );
        // A host tells a name of its own that was not found as the reader does.
        let names = || host.names().into_iter().map(|(_, name)| name);
        assert_eq!(
            crate::host::nearest("log.ad", names()),
            ["log.add", "log.end"]
        );
        assert_eq!(crate::host::nearest("add", names()), ["log.add"]);
        assert!(crate::host::nearest("something", names()).is_empty());
    }

    #[test]
    fn the_lines_of_json_are_the_data_again() {
        let lines = host().described_json();
        assert_eq!(
            lines[0],
            r#"{"kind": "place", "place": "guard", "level": 2, "packs": ["guard"], "versions": {"guard": 3}, "only": ["branch", "log.*", "tool.use"], "keeps": false, "units": 10000, "calls": 100, "parallel": 1, "limits": {"text": 4096, "file": 1048576, "list": 100000, "depth": 64}}"#
        );
        // A field that the reader passes over is printed as it was written.
        assert_eq!(
            lines[1],
            r#"{"kind": "fact", "pack": "guard", "name": "branch", "type": {"type": ["string", "null"]}, "description": "The branch.", "future": [1, 2]}"#
        );
        let kinds: Vec<&str> = lines
            .iter()
            .map(|line| line.split('"').nth(3).unwrap())
            .collect();
        // What the place does not mount is not there.
        assert_eq!(
            kinds,
            ["place", "fact", "fact", "fact", "action", "action", "event"]
        );
        // The line of the place is read as a place, and says the same again.
        let place = Place::from_json(&lines[0]).unwrap();
        let again = Host::new(place, vec![Pack::from_json(PACK).unwrap()]).unwrap();
        assert_eq!(again.described_json(), lines);
        // The lines of the entries, put in a pack, are read as that pack's entries.
        let of = |kind: &str| {
            let found: Vec<&str> = lines
                .iter()
                .filter(|line| line.starts_with(&format!("{{\"kind\": \"{kind}\"")))
                .map(String::as_str)
                .collect();
            found.join(", ")
        };
        let pack = format!(
            "{{\"pack\": \"guard\", \"version\": 3, \"facts\": [{}], \"actions\": [{}], \"events\": [{}]}}",
            of("fact"),
            of("action"),
            of("event")
        );
        let pack = Pack::from_json(&pack).unwrap();
        assert_eq!(pack.facts.len(), 3);
        assert_eq!(pack.actions, Pack::from_json(PACK).unwrap().actions);
        assert_eq!(pack.events, Pack::from_json(PACK).unwrap().events);
    }

    #[test]
    fn a_place_whose_runs_do_not_wait_says_so() {
        let told = |waits: &str| {
            let of = format!(r#"{{"place": "p", "level": 1, "units": 1, "packs": []{waits}}}"#);
            let host = Host::new(Place::from_json(&of).unwrap(), Vec::new()).unwrap();
            (
                host.described_json().swap_remove(0),
                host.described().join("\n"),
            )
        };
        let (json, lines) = told(r#", "waits": false"#);
        assert!(
            json.contains(r#""keeps": false, "waits": false, "units": 1"#),
            "{json}"
        );
        assert!(
            lines.contains("keeps: no\n    waits: no\n    limits"),
            "{lines}"
        );
        for waits in ["", r#", "waits": true"#] {
            let (json, lines) = told(waits);
            assert!(!json.contains("waits") && !lines.contains("waits"));
        }
    }

    #[test]
    fn a_place_is_told_to_a_person() {
        let lines = host().described().join("\n");
        assert_eq!(
            lines,
            "place guard
    level: 2
    packs: guard 3
    only: branch, log.*, tool.use
    units: 10000
    calls: 100
    parallel: 1
    keeps: no
    limits: a text of 4096 bytes, a file of 1048576 bytes, a list of 100000 elements, 64 deep

fact branch gives a text or none
    The branch.

fact log.lines(path) gives a stream of texts
    effect: reads
    path: a text. Where.

fact log.var.* gives a text
    A variable of the log.
    A family: a fact for each word in place of `*`, as `log.var.name`.

action log.add text [to=] [tags=]
    Adds a line.
    gives: a record with line
    effect: writes
    text: a text
    to?: \"log\" or \"screen\", with the effect shows, reads. Where to.
    tags?: a list of texts

action log.end
    gives: nothing, since it always fails

event tool.use
    A tool is used.
    asked for: a text. The tool.
    at?: a time
    answer: deny text
    answer: allow
    within: 0.05 s"
        );
    }
}
