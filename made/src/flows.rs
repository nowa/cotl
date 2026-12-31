//! Programs whose calls are computed from what the run is given, in every way that the
//! language has: through names, functions, actions, a file that they use, kept values and
//! the values after the `=` of parameters, under conditions, in loops and behind
//! failures.
//!
//! They hold the lists of `cotl effects` against runs. Each use of the host has a number
//! of its own as its argument `id`, so that a test answers it by that number, changes the
//! answer of one, and asks which calls are no longer what they were.

use std::fmt::Write as _;

use crate::Choices;

/// The pack whose names the programs use. `near` and `calm` have no effect, and `rec` is
/// where the name `rec.a` begins.
pub const PACK: &str = r#"{"pack": "p",
  "facts": [
    {"name": "look", "effect": ["reads"], "type": {"type": "string"},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "rec.a", "effect": ["reads"], "type": {"type": "string"},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "nums", "effect": ["reads"], "type": {"type": "integer"},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "many", "effect": ["reads"], "type": {"type": "array", "items": {"type": "string"}},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "rec", "effect": ["reads"], "type": {"type": "object"},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "flow", "effect": ["reads"], "stream": true,
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}},
    {"name": "near", "type": {"type": "string"},
     "params": {"type": "object", "properties": {"id": {"type": "integer"}, "x": {}}, "required": ["id"]}}],
  "actions": [
    {"name": "act", "main": "value", "effect": ["writes"],
     "params": {"type": "object", "properties": {"value": {}, "id": {"type": "integer"}, "more": {}}, "required": ["id"]}},
    {"name": "calm", "effect": [], "main": "value",
     "params": {"type": "object", "properties": {"value": {}, "id": {"type": "integer"}}, "required": ["id"]}}],
  "events": [{"name": "tick"}, {"name": "tock"}]}"#;

/// The place where they stand.
pub const PLACE: &str =
    r#"{"place": "run", "level": 3, "packs": ["p"], "keeps": true, "units": 200000}"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Int,
    List,
    Bool,
    Record,
    /// A record whose names the text does not say.
    Names,
}

const VALUES: [Kind; 5] = [Kind::Text, Kind::Text, Kind::Int, Kind::List, Kind::Record];

struct Name {
    kind: Kind,
    name: String,
    /// Whether a `set` may stand for it here.
    sets: bool,
}

#[derive(Clone)]
struct Given {
    name: String,
    params: Vec<Kind>,
    /// How many of them have a value after the `=`: the last ones.
    defaults: usize,
    gives: Kind,
}

struct Maker<C> {
    choices: C,
    out: String,
    names: Vec<Name>,
    functions: Vec<Given>,
    actions: Vec<Given>,
    keeps: Vec<(Kind, String)>,
    next: usize,
    /// The number of the next use, by which the host answers it.
    id: usize,
    /// How many of the uses stand here: a program has a few dozen at the most.
    loops: usize,
    deferred: bool,
    /// Whether an `else` and a `??` may take a failure.
    takes: bool,
    /// What a `return` gives here, and `None` where no action or function stands around.
    returns: Option<Kind>,
    /// Whether only values stand here: the body of a function with steps uses no action.
    pure: bool,
    /// The name that the steps set and use most often, where the program has one: a value
    /// goes a long way only where few names carry it.
    focus: Option<String>,
}

/// What two parts of a `match` on a text or an int fit.
const fn cases(of: Kind) -> [&'static str; 2] {
    match of {
        Kind::Int => ["1 | 2", "0"],
        _ => ["\"a\" | \"b\"", "\"\""],
    }
}

impl<C: Choices> Maker<C> {
    fn below(&mut self, count: usize) -> usize {
        self.choices.below(count)
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.choices.chance(percent)
    }

    fn fresh(&mut self, letter: char) -> String {
        self.next += 1;
        format!("{letter}{}", self.next)
    }

    fn id(&mut self) -> usize {
        self.id += 1;
        self.id
    }

    fn name(&mut self, kind: Kind) -> Option<String> {
        if kind == Kind::Text && self.focus.is_some() && self.chance(35) {
            return self.focus.clone();
        }
        let all: Vec<&str> = (self.names.iter())
            .filter(|name| name.kind == kind)
            .map(|name| &*name.name)
            .chain(
                (self.keeps.iter())
                    .filter(|(of, _)| *of == kind)
                    .map(|(_, name)| &**name),
            )
            .collect();
        if all.is_empty() {
            return None;
        }
        let all: Vec<String> = all.into_iter().map(str::to_owned).collect();
        // The later ones are more often what the steps before were about.
        let count = all.len();
        let at = self.below(count).max(self.below(count));
        Some(all[at].clone())
    }

    fn with(&mut self, kind: Kind, value: impl FnOnce(&mut Self, &str) -> String) -> String {
        let name = self.fresh('x');
        self.names.push(Name {
            kind,
            name: name.clone(),
            sets: false,
        });
        let made = value(self, &name);
        self.names.pop();
        made
    }

    fn fact(&mut self, name: &str, room: usize) -> String {
        let id = self.id();
        if name == "near" || (room > 0 && self.chance(25)) {
            let kind = VALUES[self.below(VALUES.len())];
            let x = self.value(kind, room.saturating_sub(1));
            return format!("{name}({id}, {x})");
        }
        format!("{name}({id})")
    }

    fn default(&mut self, first: String, kind: Kind, room: usize) -> String {
        if !self.takes {
            return first;
        }
        let second = self.value(kind, room.saturating_sub(1));
        format!("({first} ?? {second})")
    }

    fn used(&mut self, kind: Kind, room: usize) -> Option<String> {
        let all: Vec<Given> = (self.functions.iter())
            .filter(|of| of.gives == kind)
            .cloned()
            .collect();
        if all.is_empty() {
            return None;
        }
        let of = all[self.below(all.len())].clone();
        let out = self.below(of.defaults + 1);
        let args: Vec<String> = (of.params[..of.params.len() - out].iter())
            .map(|kind| self.value(*kind, room.saturating_sub(1)))
            .collect();
        Some(format!("{}({})", of.name, args.join(", ")))
    }

    fn value(&mut self, kind: Kind, room: usize) -> String {
        if self.chance(if room == 0 { 75 } else { 35 })
            && let Some(name) = self.name(kind)
        {
            return name;
        }
        if room > 0
            && self.chance(12)
            && let Some(used) = self.used(kind, room)
        {
            return used;
        }
        if room > 0 && self.chance(12) {
            let test = self.value(Kind::Bool, room - 1);
            let (a, b) = (self.value(kind, room - 1), self.value(kind, room - 1));
            return format!("(if {test} then {a} else {b})");
        }
        if room > 0 && self.chance(6) {
            let of = [Kind::Text, Kind::Int][self.below(2)];
            let value = self.value(of, room - 1);
            return self.with(of, |maker, name| {
                let [a, b, c] = [(); 3].map(|()| maker.value(kind, room - 1));
                let [one, two] = cases(of);
                format!(
                    "(let {name} = {value}; match {name} {{ {one} => {a}; {two} => {b}; else => {c} }})"
                )
            });
        }
        if room > 0 && self.chance(5) {
            let of = VALUES[self.below(VALUES.len())];
            let value = self.value(of, room - 1);
            return self.with(of, |maker, name| {
                let then = maker.value(kind, room - 1);
                format!("(let {name} = {value}; {then})")
            });
        }
        let r = room.saturating_sub(1);
        match kind {
            Kind::Text => self.text(room, r),
            Kind::Int => self.int(room, r),
            Kind::List => self.list(room, r),
            Kind::Bool => self.test(room, r),
            Kind::Record => match self.below(if room == 0 { 1 } else { 3 }) {
                0 => self.fact("rec", room),
                _ => {
                    let a = self.value(Kind::Text, r);
                    let b = self.value(Kind::Int, r);
                    let c = self.value(Kind::List, r);
                    format!("{{a: {a}, b: {b}, c: {c}}}")
                }
            },
            Kind::Names => {
                let key = self.value(Kind::Text, r);
                match self.below(3) {
                    0 => {
                        let value = self.value(Kind::Text, r);
                        format!("{{({key}): {value}, k: \"k\"}}")
                    }
                    1 => format!("{{({key}): {key}}}"),
                    _ => {
                        let list = self.value(Kind::List, r);
                        self.with(Kind::Text, |maker, x| {
                            let value = maker.value(Kind::Text, r);
                            format!("{{({x}): {value} for {x} in {list}}}")
                        })
                    }
                }
            }
        }
    }

    fn text(&mut self, room: usize, r: usize) -> String {
        match self.below(if room == 0 { 4 } else { 19 }) {
            0 => {
                let words = ["\"\"", "\"a\"", "\"stop\"", "\"b,a\""];
                words[self.below(4)].to_owned()
            }
            1 | 2 => self.fact("look", room),
            3 => self.fact("rec.a", room),
            4 => self.fact("near", room),
            5 | 6 => {
                let (a, b) = (self.value(Kind::Text, r), self.value(Kind::Int, r));
                format!("f\"{{{a}}}-{{{b}}}\"")
            }
            7 => format!(
                "({} + {})",
                self.value(Kind::Text, r),
                self.value(Kind::Text, r)
            ),
            8 => {
                let of = self.value(Kind::Text, r);
                let way = ["lower", "trim", "shell.quote"][self.below(3)];
                format!("{way}({of})")
            }
            9 | 10 => format!("{}.a", self.value(Kind::Record, r)),
            11 => {
                let list = self.value(Kind::List, r);
                let found = self.with(Kind::Text, |maker, x| {
                    let test = maker.value(Kind::Bool, r);
                    format!("(first {x} in {list} where {test})")
                });
                self.default(found, Kind::Text, room)
            }
            12 => format!("join({}, \",\")", self.value(Kind::List, r)),
            13 => {
                let (a, b) = (self.value(Kind::Text, r), self.value(Kind::Text, r));
                format!("replace({a}, \"a\", {b})")
            }
            14 => {
                let list = self.value(Kind::List, r);
                let at = self.below(2);
                self.default(format!("{list}[{at}]"), Kind::Text, room)
            }
            15 => {
                let (of, key) = (self.value(Kind::Names, r), self.value(Kind::Text, r));
                self.default(format!("{of}[{key}]"), Kind::Text, room)
            }
            16 => {
                let of = self.value(Kind::Text, r);
                let new = self.with(Kind::Text, |maker, x| {
                    maker.names.pop();
                    let new = maker.value(Kind::Text, r);
                    maker.names.push(Name {
                        kind: Kind::Text,
                        name: x.to_owned(),
                        sets: false,
                    });
                    if maker.chance(50) {
                        format!("{x} => {x}.text + {new}")
                    } else {
                        format!("{x} => {new}")
                    }
                });
                format!("re.replace({of}, re\"[ab]\", {new})")
            }
            17 => format!("json.text({})", self.value(Kind::Record, r)),
            _ => {
                let list = self.value(Kind::List, r);
                let by = self.by(r);
                let way = ["min", "max"][self.below(2)];
                format!("{way}([\"a\"] + {list}{by})")
            }
        }
    }

    /// An argument `by` of a function that takes the elements of a list of texts.
    fn by(&mut self, room: usize) -> String {
        if self.chance(40) {
            return String::new();
        }
        let kind = [Kind::Text, Kind::Int][self.below(2)];
        self.with(Kind::Text, |maker, x| {
            format!(", by={x} => {}", maker.value(kind, room))
        })
    }

    fn int(&mut self, room: usize, r: usize) -> String {
        match self.below(if room == 0 { 4 } else { 12 }) {
            0 | 1 => self.below(4).to_string(),
            2 | 3 => self.fact("nums", room),
            4 => format!("len({})", self.value(Kind::Text, r)),
            5 => format!("len({})", self.value(Kind::List, r)),
            6 => format!(
                "({} + {})",
                self.value(Kind::Int, r),
                self.value(Kind::Int, r)
            ),
            7 => format!("({} % 3)", self.value(Kind::Int, r)),
            8 => format!("{}.b", self.value(Kind::Record, r)),
            // By 0 it fails, and no `??` takes that.
            9 => {
                let (a, b) = (self.value(Kind::Int, r), self.value(Kind::Int, r));
                self.default(format!("({a} % {b})"), Kind::Int, room)
            }
            _ => {
                let list = self.value(Kind::List, r);
                self.with(Kind::Text, |maker, x| {
                    let test = maker.value(Kind::Bool, r);
                    format!("(count {x} in {list} where {test})")
                })
            }
        }
    }

    fn list(&mut self, room: usize, r: usize) -> String {
        match self.below(if room == 0 { 3 } else { 15 }) {
            0 => {
                let count = self.below(3);
                let all: Vec<String> = (0..count).map(|_| self.value(Kind::Text, r)).collect();
                format!("[{}]", all.join(", "))
            }
            1 | 2 => self.fact("many", room),
            3 | 4 => {
                let list = self.value(Kind::List, r);
                self.with(Kind::Text, |maker, x| {
                    let value = maker.value(Kind::Text, r);
                    let tail = maker.tail(r);
                    format!("[{value} for {x} in {list}{tail}]")
                })
            }
            5 | 6 => format!(
                "({} + {})",
                self.value(Kind::List, r),
                self.value(Kind::List, r)
            ),
            7 => format!("split({}, \",\")", self.value(Kind::Text, r)),
            8 | 9 => {
                let list = self.value(Kind::List, r);
                let by = self.by(r);
                let way = ["sort", "unique"][self.below(2)];
                format!("{way}({list}{by})")
            }
            10 => {
                let (list, at) = (self.value(Kind::List, r), self.value(Kind::Int, r));
                format!("slice({list}, 0, {at})")
            }
            11 => format!("reverse({})", self.value(Kind::List, r)),
            12 => {
                let list = self.value(Kind::List, r);
                let by = self.with(Kind::Text, |maker, x| {
                    format!("{x} => {}", maker.value(Kind::Text, r))
                });
                format!("[g.key + join(g.items, \"+\") for g in group({list}, {by})]")
            }
            13 => {
                let list = self.value(Kind::List, r);
                let way = ["sort", "unique"][self.below(2)];
                self.with(Kind::Text, |maker, x| {
                    let other = maker.value(Kind::Text, r);
                    let key = match maker.below(3) {
                        0 => other,
                        1 => format!("(if {x} == {other} then \"b\" else \"a\")"),
                        _ => format!("(if {x} > {other} then \"b\" else \"a\")"),
                    };
                    let all = format!("[{{k: {{v: {key}}}, n: {x}}} for {x} in {list}]");
                    format!("[e.n for e in {way}({all}, by=\"k.v\")]")
                })
            }
            _ => format!("{}.c", self.value(Kind::Record, r)),
        }
    }

    /// A `where` and a `take`, or neither.
    fn tail(&mut self, room: usize) -> String {
        let mut tail = String::new();
        if self.chance(40) {
            let _ = write!(tail, " where {}", self.value(Kind::Bool, room));
        }
        if self.chance(25) {
            // No name of the element stands in a `take`.
            let last = self.names.pop();
            let _ = write!(tail, " take {}", self.value(Kind::Int, room));
            self.names.extend(last);
        }
        tail
    }

    fn test(&mut self, room: usize, r: usize) -> String {
        match self.below(if room == 0 { 3 } else { 13 }) {
            0 => format!("({} == \"stop\")", self.value(Kind::Text, r)),
            1 => format!("({} > {})", self.value(Kind::Int, r), self.below(3)),
            2 => format!(
                "({} == {})",
                self.value(Kind::Text, r),
                self.value(Kind::Text, r)
            ),
            3 => format!(
                "({} in {})",
                self.value(Kind::Text, r),
                self.value(Kind::List, r)
            ),
            4 | 5 => {
                let list = self.value(Kind::List, r);
                let way = ["any", "all"][self.below(2)];
                self.with(Kind::Text, |maker, x| {
                    let test = maker.value(Kind::Bool, r);
                    format!("({way} {x} in {list} where {test})")
                })
            }
            6 => format!("(not {})", self.value(Kind::Bool, r)),
            7 | 8 => {
                let way = ["and", "or"][self.below(2)];
                let (a, b) = (self.value(Kind::Bool, r), self.value(Kind::Bool, r));
                format!("({a} {way} {b})")
            }
            9 => format!("({} matches re\"a|m\")", self.value(Kind::Text, r)),
            10 => {
                let does = ["starts", "ends", "matches", "!=", "not in"][self.below(5)];
                let (a, b) = (self.value(Kind::Text, r), self.value(Kind::Text, r));
                format!("({a} {does} {b})")
            }
            11 => {
                let (a, b) = (self.value(Kind::List, r), self.value(Kind::List, r));
                let does = ["starts", "ends", "=="][self.below(3)];
                format!("({a} {does} {b})")
            }
            _ => {
                let does = ["<", "<=", ">=", "!="][self.below(4)];
                let (a, b) = (self.value(Kind::Int, r), self.value(Kind::Int, r));
                format!("(-{a} {does} {b} - 3)")
            }
        }
    }

    fn line(&mut self, text: &str) {
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn block(&mut self, depth: usize) {
        let outside = self.names.len();
        for _ in 0..1 + self.below(4) {
            self.step(depth);
        }
        self.names.truncate(outside);
    }

    fn kind(&mut self) -> Kind {
        [
            Kind::Text,
            Kind::Text,
            Kind::Int,
            Kind::List,
            Kind::Bool,
            Kind::Record,
            Kind::Names,
        ][self.below(7)]
    }

    fn name_it(&mut self, kind: Kind, value: &str) {
        let name = self.fresh('n');
        self.line(&format!("let {name} = {value}"));
        self.names.push(Name {
            kind,
            name,
            sets: true,
        });
    }

    fn step(&mut self, depth: usize) {
        if self.loops > 0 && self.focus.is_some() && self.chance(35) {
            // What is set in a loop, and where its steps are left, has the most ways to go.
            return match self.chance(50) {
                true => self.leave(depth),
                false => self.set(),
            };
        }
        match self.below(30) {
            0..=3 => {
                let kind = self.kind();
                let value = self.value(kind, 2);
                self.name_it(kind, &value);
            }
            4..=8 => self.set(),
            9..=14 if !self.pure => self.call(depth),
            15 | 16 if !self.pure => self.used_action(depth),
            17..=19 if depth > 0 => {
                let test = self.value(Kind::Bool, 2);
                self.line(&format!("if {test} {{"));
                self.block(depth - 1);
                if self.chance(25) {
                    let test = self.value(Kind::Bool, 2);
                    self.line(&format!("}} else if {test} {{"));
                    self.block(depth - 1);
                }
                if self.chance(40) {
                    self.line("} else {");
                    self.block(depth - 1);
                }
                self.line("}");
            }
            28 | 29 if depth > 0 => {
                let of = [Kind::Text, Kind::Int][self.below(2)];
                let value = self.value(of, 2);
                self.name_it(of, &value);
                let name = self
                    .names
                    .last()
                    .map_or_else(String::new, |last| last.name.clone());
                self.line(&format!("match {name} {{"));
                for case in cases(of) {
                    self.line(&format!("{case} {{"));
                    self.block(depth - 1);
                    self.line("}");
                }
                if self.chance(50) {
                    self.line("else {");
                    self.block(depth - 1);
                    self.line("}");
                } else {
                    self.line("else pass");
                }
                self.line("}");
            }
            20 | 21 if depth > 0 => {
                let list = self.value(Kind::List, 2);
                let name = self.fresh('e');
                self.names.push(Name {
                    kind: Kind::Text,
                    name: name.clone(),
                    sets: false,
                });
                let tail = self.tail(1);
                self.line(&format!("for {name} in {list}{tail} {{"));
                self.loops += 1;
                self.block(depth - 1);
                self.loops -= 1;
                self.names.pop();
                self.line("}");
            }
            22 if depth > 0 => {
                let turns = self.fresh('t');
                self.line(&format!("let {turns} = 0"));
                let test = self.value(Kind::Bool, 1);
                let most = 1 + self.below(3);
                self.line(&format!("while {turns} < {most} and {test} {{"));
                self.line(&format!("set {turns} += 1"));
                self.loops += 1;
                self.block(depth - 1);
                self.loops -= 1;
                self.line("}");
                self.names.push(Name {
                    kind: Kind::Int,
                    name: turns,
                    sets: false,
                });
            }
            23 if depth > 0 && !self.deferred && !self.pure => {
                self.line("defer {");
                let loops = std::mem::take(&mut self.loops);
                self.deferred = true;
                self.block(depth - 1);
                self.deferred = false;
                self.loops = loops;
                self.line("}");
                // A `defer` that is the last step would be done at once.
                self.set();
            }
            24 if !self.deferred && !self.pure => {
                let time = self.value(Kind::Int, 1);
                if self.chance(70) {
                    self.line(&format!("wait ({time} * 1s)"));
                } else {
                    let test = self.value(Kind::Bool, 1);
                    let limit = match self.chance(70) {
                        true => "2s".to_owned(),
                        false => format!("({} * 1s)", self.value(Kind::Int, 1)),
                    };
                    if self.takes && depth > 0 && self.chance(50) {
                        self.line(&format!("wait until {test} up to {limit} else {{"));
                        self.failed(depth - 1);
                        return;
                    }
                    let after = if self.takes { " else pass" } else { "" };
                    self.line(&format!("wait until {test} up to {limit}{after}"));
                }
            }
            25 if depth > 0 && !self.deferred && !self.pure => {
                let id = self.id();
                let x = self.value(Kind::Text, 1);
                let name = self.fresh('e');
                self.names.push(Name {
                    kind: Kind::Text,
                    name: name.clone(),
                    sets: false,
                });
                let tail = self.tail(1);
                self.line(&format!("for {name} in flow({id}, {x}){tail} {{"));
                self.loops += 1;
                self.block(depth - 1);
                self.loops -= 1;
                self.names.pop();
                self.line("}");
            }
            _ => self.leave(depth),
        }
    }

    /// A step that leaves the steps early, most often under a condition.
    fn leave(&mut self, depth: usize) {
        let of = match self.loops > 0 && self.chance(40) {
            true => 0,
            false => self.below(6),
        };
        let step = match of {
            0 | 1 if self.loops > 0 => ["break", "continue"][self.below(2)].to_owned(),
            0..=2 if !self.deferred => match self.returns {
                Some(kind) => format!("return {}", self.value(kind, 1)),
                None => "stop".to_owned(),
            },
            3 if !self.deferred && !self.pure => "stop".to_owned(),
            4 => format!("fail {}", self.value(Kind::Text, 1)),
            _ => return self.set(),
        };
        let test = self.value(Kind::Bool, 2);
        self.line(&format!("if {test} {{"));
        // What is done before the steps are left stands, and what is behind it is not.
        let outside = self.names.len();
        for _ in 0..self.below(4) / 2 {
            match depth {
                0 => self.set(),
                _ => self.step(depth - 1),
            }
        }
        self.names.truncate(outside);
        self.line(&step);
        self.line("}");
    }

    fn set(&mut self) {
        if let Some(name) = self.focus.clone()
            && self.chance(60)
        {
            let value = match self.below(4) {
                0 => "\"b\"".to_owned(),
                1 | 2 => self.fact("look", 0),
                _ => self.value(Kind::Text, 1),
            };
            let does = if self.chance(15) { "+=" } else { "=" };
            return self.line(&format!("set {name} {does} {value}"));
        }
        let kinds = [Kind::Text, Kind::Int, Kind::List, Kind::Record, Kind::Names];
        let kind = kinds[self.below(kinds.len())];
        let mut all: Vec<String> = (self.names.iter())
            .filter(|name| name.kind == kind && name.sets)
            .map(|name| name.name.clone())
            .collect();
        if !self.pure {
            let keeps = self.keeps.iter().filter(|(of, _)| *of == kind);
            all.extend(keeps.map(|(_, name)| name.clone()));
        }
        if all.is_empty() {
            let value = self.value(kind, 1);
            return self.name_it(kind, &value);
        }
        let name = all[self.below(all.len())].clone();
        let step = match (kind, self.below(3)) {
            (Kind::Text | Kind::Int | Kind::List, 0) => {
                format!("set {name} += {}", self.value(kind, 2))
            }
            (Kind::Record, 0) => format!("set {name}.a = {}", self.value(Kind::Text, 2)),
            (Kind::Record, 1) => format!("set {name}.c += {}", self.value(Kind::List, 1)),
            (Kind::Names, 0 | 1) => {
                let key = self.value(Kind::Text, 1);
                format!("set {name}[{key}] = {}", self.value(Kind::Text, 1))
            }
            _ => format!("set {name} = {}", self.value(kind, 2)),
        };
        self.line(&step);
    }

    /// The end of a call: its `each`, its `as` and its `else`.
    fn end_of_call(&mut self, depth: usize, call: impl FnOnce(&mut Self) -> String, gives: Kind) {
        let each = self.chance(25);
        let mut tail = String::new();
        let step = if each {
            let list = self.value(Kind::List, 1);
            self.with(Kind::Text, |maker, x| {
                let step = call(maker);
                let more = maker.tail(1);
                tail = format!(" each {x} in {list}{more}");
                if maker.chance(20) {
                    tail.push_str(" concurrent 2");
                }
                step
            })
        } else {
            call(self)
        };
        let named = self.chance(55);
        let name = self.fresh('r');
        let mut step = step + &tail;
        if named {
            let _ = write!(step, " as {name}");
        }
        let way = if self.takes { self.below(4) } else { 9 };
        match way {
            0 => self.line(&format!("{step} else pass")),
            1 if depth > 0 => {
                self.line(&format!("{step} else {{"));
                self.failed(depth - 1);
            }
            _ => self.line(&step),
        }
        if !named {
            return;
        }
        let empty = match gives {
            Kind::Record => "{a: \"a\", b: 0, c: []}",
            Kind::Int => "0",
            Kind::List => "[]",
            _ => "\"\"",
        };
        if each {
            let of = match gives {
                Kind::Record => "e.a",
                Kind::Text => "e",
                _ => "json.text(e)",
            };
            self.name_it(Kind::List, &format!("[{of} for e in {name} ?? []]"));
        } else if way < 2 {
            self.name_it(gives, &format!("{name} ?? {empty}"));
        } else {
            self.names.push(Name {
                kind: gives,
                name,
                sets: true,
            });
        }
    }

    /// The steps behind an `else {`, which know the failure.
    fn failed(&mut self, depth: usize) {
        for name in ["failed.message", "failed.code"] {
            self.names.push(Name {
                kind: Kind::Text,
                name: name.to_owned(),
                sets: false,
            });
        }
        self.block(depth);
        self.names.pop();
        self.names.pop();
        self.line("}");
    }

    fn call(&mut self, depth: usize) {
        let call = |maker: &mut Self| {
            let kind = maker.kind();
            let value = maker.value(kind, 2);
            let id = maker.id();
            let calm = maker.chance(20);
            let name = if calm { "calm" } else { "act" };
            let mut step = format!("{name} {value} id={id}");
            if !calm && maker.chance(25) {
                let kind = maker.kind();
                let _ = write!(step, " more={}", maker.value(kind, 1));
            }
            step + &maker.retried()
        };
        self.end_of_call(depth, call, Kind::Record);
    }

    /// Whether a use that fails is made again, how often and after which time.
    fn retried(&mut self) -> String {
        if self.deferred || !self.chance(10) {
            return String::new();
        }
        let times = match self.chance(50) {
            true => "2".to_owned(),
            false => format!("({} % 3)", self.value(Kind::Int, 1)),
        };
        match self.chance(60) {
            true => format!(" retry {times} wait ({} * 1s)", self.value(Kind::Int, 1)),
            false => format!(" retry {times}"),
        }
    }

    fn used_action(&mut self, depth: usize) {
        // A `defer` uses no action that waits, and which do is not known here.
        if self.actions.is_empty() || self.deferred {
            return self.call(depth);
        }
        let at = self.below(self.actions.len());
        let of = self.actions[at].clone();
        let call = |maker: &mut Self| {
            let mut step = of.name.clone();
            for (at, kind) in of.params.iter().enumerate() {
                if at >= of.params.len() - of.defaults && maker.chance(50) {
                    continue;
                }
                let _ = write!(step, " p{at}={}", maker.value(*kind, 2));
            }
            step + &maker.retried()
        };
        self.end_of_call(depth, call, of.gives);
    }

    fn param(kind: Kind) -> &'static str {
        match kind {
            Kind::Text => "text",
            Kind::Int => "int",
            Kind::List => "list",
            Kind::Bool => "bool",
            Kind::Record | Kind::Names => "record",
        }
    }

    fn params(&mut self) -> Vec<Kind> {
        (0..self.below(4))
            .map(|_| VALUES[self.below(VALUES.len())])
            .collect()
    }

    /// The head of a function or of an action, and how many of its parameters have a
    /// value after the `=`, which knows the `let`s of the file.
    fn head(&mut self, params: &[Kind], lets: &[(Kind, String)]) -> (String, usize) {
        let mut head = Vec::new();
        let defaults = self.below(params.len() + 1);
        self.names = Vec::new();
        self.globals(lets);
        for (at, kind) in params.iter().enumerate() {
            let mut param = format!("p{at}: {}", Self::param(*kind));
            if at >= params.len() - defaults {
                let _ = write!(param, " = {}", self.value(*kind, 1));
            }
            head.push(param);
        }
        self.names = Vec::new();
        for (at, kind) in params.iter().enumerate() {
            self.names.push(Name {
                kind: *kind,
                name: format!("p{at}"),
                sets: false,
            });
        }
        (head.join(", "), defaults)
    }

    fn globals(&mut self, lets: &[(Kind, String)]) {
        for (kind, name) in lets {
            self.names.push(Name {
                kind: *kind,
                name: name.clone(),
                sets: false,
            });
        }
    }

    /// The kept values of a file: another has those of the same names.
    fn kept(&mut self) {
        let all = [
            (Kind::Text, "kt", "\"\""),
            (Kind::Int, "ki", "0"),
            (Kind::List, "kl", "[]"),
        ];
        for (kind, name, value) in all {
            if self.chance(60) {
                self.line(&format!("keep {name} = {value}"));
                self.keeps.push((kind, name.to_owned()));
            }
        }
    }

    /// A few `let`s, functions and actions of a file.
    fn items(&mut self, file: &str) {
        let mut lets = Vec::new();
        for _ in 0..self.below(3) {
            let kind = VALUES[self.below(VALUES.len())];
            self.names = Vec::new();
            self.globals(&lets);
            let value = self.value(kind, 2);
            let name = self.fresh('l');
            self.line(&format!("let {name} = {value}"));
            lets.push((kind, name));
        }
        for _ in 0..self.below(3) {
            let params = self.params();
            let gives = VALUES[self.below(VALUES.len())];
            let (head, defaults) = self.head(&params, &lets);
            self.globals(&lets);
            let name = self.fresh('f');
            if self.chance(50) {
                let value = self.value(gives, 2);
                self.line(&format!("fn {name}({head}) = {value}"));
            } else {
                self.line(&format!("fn {name}({head}) {{"));
                self.pure = true;
                self.returns = Some(gives);
                for _ in 0..1 + self.below(4) {
                    self.step(2);
                }
                let value = self.value(gives, 1);
                self.line(&format!("return {value}\n}}"));
                self.returns = None;
                self.pure = false;
            }
            self.functions.push(Given {
                name,
                params,
                defaults,
                gives,
            });
        }
        for _ in 0..self.below(3) {
            let params = self.params();
            let gives = VALUES[self.below(VALUES.len())];
            let (head, defaults) = self.head(&params, &lets);
            self.globals(&lets);
            let name = format!("{file}{}", self.fresh('a'));
            self.line(&format!("action {name}({head}) {{"));
            self.returns = Some(gives);
            for _ in 0..1 + self.below(5) {
                self.step(2);
            }
            let value = self.value(gives, 1);
            self.line(&format!("return {value}\n}}"));
            self.returns = None;
            self.actions.push(Given {
                name,
                params,
                defaults,
                gives,
            });
        }
        self.names = Vec::new();
        self.globals(&lets);
    }
}

/// A program.
#[derive(Clone, Debug, Default)]
pub struct Program {
    /// The text of its file.
    pub source: String,
    /// The text of the file that it uses, `lib.cotl`: empty where it uses none.
    pub lib: String,
    /// Whether its last item is a rule on `tick` and `tock`, and not the action `main`
    /// with the parameters `p`, `q`, `r` and `s`.
    pub is_rule: bool,
    /// How many uses of the host stand in it: their numbers begin at 1.
    pub uses: usize,
}

/// Makes a program.
pub fn program<C: Choices>(choices: C) -> Program {
    let mut maker = Maker {
        choices,
        out: String::new(),
        names: Vec::new(),
        functions: Vec::new(),
        actions: Vec::new(),
        keeps: Vec::new(),
        next: 0,
        id: 0,
        loops: 0,
        deferred: false,
        takes: false,
        returns: None,
        pure: false,
        focus: None,
    };
    maker.takes = maker.chance(60);
    let rule = maker.chance(40);
    let uses = maker.chance(35);
    if uses {
        maker.kept();
        maker.items("");
        for of in maker.functions.iter_mut().chain(&mut maker.actions) {
            of.name = format!("lib.{}", of.name);
        }
    }
    let lib = std::mem::take(&mut maker.out);
    maker.keeps.clear();
    if uses {
        maker.line("use \"lib.cotl\" as lib");
    }
    if rule || maker.chance(20) {
        maker.kept();
    }
    maker.items("_");
    if rule {
        let fields = [
            (Kind::Text, "event.a"),
            (Kind::Int, "event.b"),
            (Kind::List, "event.c"),
            (Kind::Text, "event_name"),
        ];
        for (kind, name) in fields {
            maker.names.push(Name {
                kind,
                name: name.to_owned(),
                sets: false,
            });
        }
        let when = if maker.chance(60) {
            format!(" when {}", maker.value(Kind::Bool, 2))
        } else {
            String::new()
        };
        maker.line(&format!("on tick, tock{when} {{"));
    } else {
        let params = [
            (Kind::Text, "p"),
            (Kind::Int, "q"),
            (Kind::List, "r"),
            (Kind::Record, "s"),
        ];
        let defaults = params.map(|(kind, _)| match maker.chance(30) {
            true => format!(" = {}", maker.value(kind, 1)),
            false => String::new(),
        });
        let mut head = Vec::new();
        for ((kind, name), default) in params.into_iter().zip(defaults) {
            head.push(format!("{name}: {}{default}", Maker::<C>::param(kind)));
            maker.names.push(Name {
                kind,
                name: name.to_owned(),
                sets: false,
            });
        }
        maker.line(&format!("action main({}) {{", head.join(", ")));
    }
    if maker.chance(50) {
        maker.name_it(Kind::Text, "\"\"");
        maker.focus = maker.names.last().map(|name| name.name.clone());
    }
    for _ in 0..2 + maker.below(6) {
        maker.step(3);
    }
    maker.call(1);
    if let Some(name) = maker.focus.take() {
        let id = maker.id();
        maker.line(&format!("act {name} id={id}"));
    }
    maker.line("}");
    Program {
        source: maker.out,
        lib,
        is_rule: rule,
        uses: maker.id,
    }
}
