//! Files of values: a few functions, with a value or with steps, and a few `let`s
//! that use them. Some name no type in their heads and use one another. They need no pack.

use crate::{Choices, Numbers};
use std::fmt::Write as _;

struct Maker<'a> {
    choices: &'a mut dyn Choices,
    /// The number of the next name.
    next: usize,
    /// How many functions of the file are written so far: a value uses those alone,
    /// so none reaches itself.
    functions: usize,
    /// How many functions the file has whose heads name no type but that of `k`. They use
    /// one another and themselves: each use gives a smaller `k`, and at 0 there is none.
    open: usize,
    /// What a use of one gives it as its `k`, where it stands: a number, `k - 1` in one of
    /// them, and nothing where no use may stand.
    turns: Option<&'static str>,
    /// Whether the file has the kept values `k0`, which begins as an int, and `k1`,
    /// which begins as a list.
    keeps: bool,
}

impl Maker<'_> {
    fn fresh(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    /// A value over some names, with so much room for values inside it.
    fn value(&mut self, names: &[String], room: usize) -> String {
        if self.keeps && self.choices.chance(8) {
            let kept = ["k0", "len(k1)", "(k0 + 1)", "k1"];
            return kept[self.choices.below(kept.len())].to_owned();
        }
        let choice = self.choices.below(if room == 0 { 9 } else { 42 });
        let inner = |maker: &mut Self| maker.value(names, room.saturating_sub(1));
        // What stands in a hole of a text: a name, or a number where there is none.
        let hole = |maker: &mut Self| match names.len() {
            0 => maker.choices.below(6).to_string(),
            count => names[maker.choices.below(count)].clone(),
        };
        match choice {
            0..=2 => self.choices.below(6).to_string(),
            3 => ["0.5", "2.0", "1.5"][self.choices.below(3)].to_owned(),
            4 => {
                let written = [
                    "true",
                    "false",
                    "none",
                    "\"t\"",
                    "\"a b c\"",
                    "\"b\"",
                    "x\"62\"",
                    "x\"\"",
                ];
                written[self.choices.below(written.len())].to_owned()
            }
            5..=8 if !names.is_empty() => names[self.choices.below(names.len())].clone(),
            5..=8 => "1".to_owned(),
            9..=13 => {
                let operator = ["+", "-", "*", "/", "%"][self.choices.below(5)];
                format!("({} {operator} {})", inner(self), inner(self))
            }
            14 | 15 => {
                let operator = ["<", "<=", "==", "!=", ">"][self.choices.below(5)];
                format!("({} {operator} {})", inner(self), inner(self))
            }
            16 => {
                let operator = ["and", "or", "??"][self.choices.below(3)];
                format!("({} {operator} {})", inner(self), inner(self))
            }
            17 if self.choices.chance(3) => match self.choices.below(2) {
                0 => format!("math.exp(0 + {})", inner(self)),
                _ => format!("pow(0 + {}, 0 + {})", inner(self), inner(self)),
            },
            17 => format!("(not {})", inner(self)),
            18 => format!("(-{})", inner(self)),
            // The first part that a value fits, whatever its kind is.
            40 | 41 => {
                let number = self.fresh();
                let value = inner(self);
                let mut names = names.to_vec();
                names.push(format!("m{number}"));
                let [one, two] = [
                    ["1", "\"t\" | 2"],
                    ["none", "1 | 2.5"],
                    ["x\"62\" | true", "\"b\""],
                    ["0 | 1 | 2", "-1 | 1s"],
                ][self.choices.below(4)];
                let [a, b, c] = [(); 3].map(|()| self.value(&names, room - 1));
                format!(
                    "(let m{number} = {value}; match m{number} {{ {one} => {a}; {two} => {b}; else => {c} }})"
                )
            }
            19 | 20 => format!(
                "(if {} then {} else {})",
                inner(self),
                inner(self),
                inner(self)
            ),
            21 => format!("len([{}, {}])", inner(self), inner(self)),
            22 => format!(
                "[{}, {}][{}]",
                inner(self),
                inner(self),
                self.choices.below(3)
            ),
            23 => {
                let name = format!("t{}", self.fresh());
                let first = inner(self);
                let mut with: Vec<String> = names.to_vec();
                with.push(name.clone());
                let then = self.value(&with, room.saturating_sub(1));
                format!("(let {name} = {first}; {then})")
            }
            24 => {
                let name = format!("q{}", self.fresh());
                let quantity = ["count", "any", "all", "first"][self.choices.below(4)];
                let mut with: Vec<String> = names.to_vec();
                with.push(name.clone());
                let filter = self.value(&with, room.saturating_sub(1));
                let numbers = self.range();
                format!("({quantity} {name} in {numbers} where {filter})")
            }
            25 if self.open > 0 && self.turns.is_some() && self.choices.chance(2) => {
                self.use_of_open(names, room)
            }
            25 if self.functions > 0 => {
                let function = self.choices.below(self.functions);
                // A value that is computed is checked where it is used, and not where
                // it is read.
                format!("f{function}(0 + {})", inner(self))
            }
            25 => "2".to_owned(),
            // Texts: one with holes, one that begins with another, a value among
            // others, and the parts of one, read and compared.
            26 if self.choices.chance(3) => {
                // As a text block, with a value of several lines where nothing stands before
                // it on its line and where something does.
                let quotes = ["\"\"\"", "'''"][self.choices.below(2)];
                let lines = format!("join([f\"{{{}}}\", \"\", 2], \"\\n\")", hole(self));
                let before = ["", "  ", "\t ", "b "][self.choices.below(4)];
                let more = ["", "\n", "\n  c", "{1}"][self.choices.below(4)];
                format!("f{quotes}\n  {before}{{{lines}}}{more}\n  {quotes}")
            }
            26 => format!("f\"{{{}}} b {{{}}}\"", hole(self), hole(self)),
            27 => {
                let begins = ["\"a\"", "\"t\"", "\"\""][self.choices.below(3)];
                format!("({} starts {begins})", inner(self))
            }
            28 => format!("({} in [{}, {}])", inner(self), inner(self), inner(self)),
            29 => {
                let at = self.choices.below(5) as i64 - 1;
                format!("split(f\"{{{}}} b c\", \" \")[{at}]", hole(self))
            }
            30 => {
                let at = self.choices.below(5) as i64 - 1;
                let word = ["\"b\"", "\"c\"", "1"][self.choices.below(3)];
                format!("(split(\"a b c\", \" \")[{at}] == {word})")
            }
            // A record that is written, and one of its fields, or one that it has not.
            31 => {
                let name = format!("r{}", self.fresh());
                let (first, second) = (inner(self), inner(self));
                let read = [".a", ".b", ".c", "[\"a\"]", "[0]"][self.choices.below(5)];
                format!("(let {name} = {{a: {first}, b: {second}}}; {name}{read})")
            }
            // Functions of the language, with one argument and with two.
            32 => {
                let function = ["len", "upper", "lower", "trim", "lines"][self.choices.below(5)];
                format!("{function}(f\"{{{}}} \")", hole(self))
            }
            // A list and a record that are built, as the text of them, which holds the
            // names in their order.
            33 | 34 => {
                let name = format!("e{}", self.fresh());
                let numbers = self.range();
                let list = [&numbers, "[2, \"a\", 2]", "split(\"a b a\", \" \")"];
                let list = list[self.choices.below(list.len())];
                let mut with: Vec<String> = names.to_vec();
                with.push(name.clone());
                let value = self.value(&with, room.saturating_sub(1));
                let filter = match self.choices.below(3) {
                    0 => format!(" where {}", self.value(&with, room.saturating_sub(1))),
                    _ => String::new(),
                };
                let take = match self.choices.below(3) {
                    0 => format!(" take {}", self.choices.below(4)),
                    _ => String::new(),
                };
                let key = [
                    format!("text({name})"),
                    "\"k\"".to_owned(),
                    name.clone(),
                    format!("f\"{{{}}}\"", hole(self)),
                ];
                match self.choices.below(key.len() + 1) {
                    0 => format!("json.text([{value} for {name} in {list}{filter}{take}])"),
                    at => format!(
                        "json.text({{({}): {value} for {name} in {list}{filter}{take}}})",
                        key[at - 1]
                    ),
                }
            }
            35..=37 => self.of_bytes(names, room - 1),
            _ => match self.choices.below(5) {
                0 => format!("kind({})", inner(self)),
                3 => {
                    let left = ["", ", left=true", ", left=1 < 2"][self.choices.below(3)];
                    format!(
                        "pad(f\"{{{}}}\", {}{left})",
                        hole(self),
                        self.choices.below(9)
                    )
                }
                4 => {
                    let (digits, whole) = (self.choices.below(5) as i64 - 1, self.choices.below(5));
                    let more = match self.choices.below(4) {
                        0 => format!("digits={digits}"),
                        1 => format!("whole={whole}"),
                        2 => format!("2, whole={whole}"),
                        _ => format!("whole={whole}, digits={digits}"),
                    };
                    format!("text({}, {more})", hole(self))
                }
                1 => format!("len(split(f\"{{{}}} b\", \" \"))", hole(self)),
                _ => format!("join([{}, {}], \",\")", inner(self), inner(self)),
            },
        }
    }

    /// A use of a function whose head names no type: the same one is given values of one kind
    /// here and of another there, and what it is given may decide what is known in it.
    fn use_of_open(&mut self, names: &[String], room: usize) -> String {
        let function = self.choices.below(self.open);
        let turns = match self.turns {
            Some("k - 1") => "k - 1".to_owned(),
            _ => self.choices.below(4).to_string(),
        };
        let plain = |maker: &mut Self| match maker.choices.below(7) {
            0 | 1 => maker.choices.below(6).to_string(),
            2 => format!("({} < 3)", maker.choices.below(6)),
            3 => "0.5".to_owned(),
            _ => maker.value(names, room.saturating_sub(1)),
        };
        let first = plain(self);
        match self.choices.below(4) {
            0 => format!("g{function}({turns}, {first})"),
            // A number that is computed: another value that is written is refused ahead.
            1 => format!("g{function}({turns}, {first}, c=0 + {})", plain(self)),
            _ => format!("g{function}({turns}, {first}, {})", plain(self)),
        }
    }

    /// The functions whose heads name no type.
    fn open_functions(&mut self, out: &mut String) {
        if self.open == 0 {
            return;
        }
        // One that uses no other, and a value of the file that it gives, which they read.
        let value = self.value(&["n".to_owned()], 1);
        let given = ["1", "true", "0.5", "\"t\""][self.choices.below(4)];
        let _ = writeln!(out, "fn h(n) = {value}\nlet z = h({given})");
        for function in 0..self.open {
            let default = ["0", "1", "true", "0.5", "\"t\"", "none", "(1 + 1)", "z"];
            let default = default[self.choices.below(default.len())];
            let last = ["c", "c: num", "c: any"][self.choices.below(3)];
            let head = format!("fn g{function}(k: int, n, b = {default}, {last} = 1)");
            let names = ["k", "n", "b", "c", "z"].map(str::to_owned);
            self.turns = None;
            let end = match self.choices.below(3) {
                0 => names[1 + self.choices.below(3)].clone(),
                _ => self.value(&names, 1),
            };
            self.turns = Some("k - 1");
            if self.choices.below(3) == 0 {
                let _ = writeln!(out, "{head} {{\n  if k <= 0 {{ return {end} }}");
                self.steps(out, &names);
                out.push_str("}\n");
            } else {
                let then = match self.choices.below(3) {
                    0 => self.value(&names, 3),
                    1 => self.use_of_open(&names, 2),
                    _ => {
                        let operator = ["+", "-", "*", "==", "<", "??"][self.choices.below(6)];
                        let left = self.value(&names, 1);
                        format!("({left} {operator} {})", self.use_of_open(&names, 1))
                    }
                };
                let _ = writeln!(out, "{head} = if k <= 0 then {end} else {then}");
            }
        }
        self.turns = Some("");
    }

    /// A value that is bytes, as a rule: with a value of another kind inside it fails, and
    /// a name may stand for any. Some are longer than what a part of them copies.
    fn bytes(&mut self, names: &[String], room: usize) -> String {
        if room == 0 || self.choices.chance(6) {
            let written = [
                "x\"\"",
                "x\"61\"",
                "x\"62 20 63\"",
                "x\"00 ff 80 41 42 43 44 45 46\"",
                "utf8.encode(\"a b \u{e9} \u{4e16}\")",
                "utf8.encode(pad(\"a b\", 90))",
                "bytes.of([97, 32, 255])",
            ];
            return written[self.choices.below(written.len())].to_owned();
        }
        let inner = |maker: &mut Self| maker.bytes(names, room - 1);
        match self.choices.below(12) {
            0 | 1 => {
                let from = self.choices.below(9) as i64 - 3;
                match self.choices.below(4) {
                    0 => format!("slice({}, {from})", inner(self)),
                    1 => format!("slice({}, {from}, {})", inner(self), self.choices.below(90)),
                    // Of a few bytes it mostly fails, and may be below zero.
                    2 => format!(
                        "bytes.part({}, 0 + {from}, {} - 1)",
                        inner(self),
                        self.choices.below(9)
                    ),
                    _ => format!("slice({}, 1, -{})", inner(self), self.choices.below(4)),
                }
            }
            2 | 3 => format!("({} + {})", inner(self), inner(self)),
            4 => format!("join([{}, {}], {})", inner(self), inner(self), inner(self)),
            5 => format!("split({}, {})[0]", inner(self), inner(self)),
            6 => format!("hash.sha256({})", inner(self)),
            7 => format!("hash.hmac_sha256({}, {})", inner(self), inner(self)),
            8 => format!("hex.decode(hex.encode({}))", inner(self)),
            9 => {
                let url = ["", ", url=true"][self.choices.below(2)];
                format!("base64.decode(base64.encode({}{url}){url})", inner(self))
            }
            10 => format!(
                "bytes.of_int(0 + {}, 0 + {}, \"{}\", signed={})",
                self.value(names, 0),
                self.choices.below(10),
                ["big", "little"][self.choices.below(2)],
                ["true", "false"][self.choices.below(2)]
            ),
            // What is written is held to the kind of an argument where the file is read, and
            // what is computed where it is used.
            _ => format!("(if 1 < 2 then {} else x\"\")", self.value(names, room - 1)),
        }
    }

    /// A value that is made of bytes.
    fn of_bytes(&mut self, names: &[String], room: usize) -> String {
        let inner = |maker: &mut Self| maker.bytes(names, room);
        match self.choices.below(12) {
            0 | 1 => inner(self),
            2 => format!("len({})", inner(self)),
            3 => format!("{}[{}]", inner(self), self.choices.below(5) as i64 - 2),
            4 | 5 => {
                let how = ["==", "!=", "<", ">=", "in", "starts", "ends"];
                let how = how[self.choices.below(how.len())];
                format!("({} {how} {})", inner(self), inner(self))
            }
            6 => {
                let most = ["", ", max=2", ", max=3"][self.choices.below(3)];
                format!(
                    "[bytes.list(b) for b in split({}, {}{most})]",
                    inner(self),
                    inner(self)
                )
            }
            7 => {
                let invalid = ["", ", invalid=\"replace\""][self.choices.below(2)];
                format!("utf8.decode({}{invalid})", inner(self))
            }
            8 => format!("hex.encode({})", inner(self)),
            9 => format!("hash.same({}, {})", inner(self), inner(self)),
            10 => format!(
                "bytes.int({}, \"{}\", signed={})",
                inner(self),
                ["big", "little"][self.choices.below(2)],
                ["true", "false"][self.choices.below(2)]
            ),
            _ => format!("(let b = {}; [b, slice(b, 1), len(b)])", inner(self)),
        }
    }

    /// Steps of a shape that the engine has an instruction of its own for: a field
    /// counted up, an element put at the end of a list, a text added to, and a part
    /// of a text or a field of a record compared where it lies. Each gives a name.
    fn shape(&mut self, out: &mut String, names: &mut Vec<String>, lets: &[String]) {
        let number = self.fresh();
        let changed = lets[self.choices.below(lets.len())].clone();
        match self.choices.below(7) {
            0 => {
                let key = ["\"c\"", "\"a\"", "1"][self.choices.below(3)];
                let default = ["0", "0", "0.5", "\"x\"", "none"][self.choices.below(5)];
                let more = ["1", "1", "n", "0.5"][self.choices.below(4)];
                let _ = writeln!(out, "  let c{number} = {{}}");
                let _ = writeln!(
                    out,
                    "  for w in [\"a\", \"b\", \"a\", {key}] {{ set c{number}[w] = (c{number}[w] ?? {default}) + {more} }}"
                );
                names.push(format!("c{number}"));
            }
            1 => {
                let last = ["3", "\"a\"", "n", "[n]"][self.choices.below(4)];
                let _ = writeln!(out, "  let o{number} = []");
                let _ = writeln!(out, "  for x in [1, 2, {last}] {{ set o{number} += [x] }}");
                names.push(format!("o{number}"));
            }
            2 => {
                let last = ["\"c\"", "\"c\"", "1"][self.choices.below(3)];
                let _ = writeln!(out, "  let s{number} = \"\"");
                let _ = writeln!(
                    out,
                    "  for w in [\"a\", \"b\", {last}] {{ set s{number} += w }}"
                );
                names.push(format!("s{number}"));
            }
            3 => {
                let whole = ["\"a b c\"", "f\"{n} b c\""][self.choices.below(2)];
                let at = self.choices.below(6) as i64 - 2;
                let same = ["==", "!="][self.choices.below(2)];
                let word = ["\"b\"", "\"c\"", "2", "none"][self.choices.below(4)];
                let _ = writeln!(out, "  let p{number} = split({whole}, \" \")");
                let _ = writeln!(
                    out,
                    "  if p{number}[{at}] {same} {word} {{ set {changed} = 1 }}"
                );
                names.push(format!("p{number}"));
            }
            5 => {
                let last = ["x\"63\"", "slice(whole, 2)", "\"c\""][self.choices.below(3)];
                let _ = writeln!(out, "  let b{number} = x\"\"");
                let _ = writeln!(
                    out,
                    "  for w in [x\"61\", utf8.encode(pad(\"b\", 70)), {}] {{ set b{number} += w }}",
                    last.replace("whole", "utf8.encode(pad(\"c\", 80))")
                );
                let _ = writeln!(out, "  let h{number} = slice(b{number}, 3)");
                names.push(format!("b{number}"));
                names.push(format!("h{number}"));
            }
            4 => {
                let kind = ["\"k\"", "n", "none"][self.choices.below(3)];
                let field = [".name", ".kind", ".missing", "[\"kind\"]"][self.choices.below(4)];
                let same = ["==", "!="][self.choices.below(2)];
                let _ = writeln!(out, "  let d{number} = {{name: \"x\", kind: {kind}}}");
                let _ = writeln!(
                    out,
                    "  if d{number}{field} {same} \"k\" {{ set {changed} = 2 }}"
                );
                names.push(format!("d{number}"));
            }
            _ => {}
        }
    }

    /// A few whole numbers, which a loop counts where they stand: up and down, none, and at
    /// the ends of what an `int` holds.
    fn range(&mut self) -> String {
        let most = self.choices.below(4);
        match self.choices.below(10) {
            0..5 => format!("range({most})"),
            5 => format!("range({}, {most})", self.choices.below(4) as i64 - 2),
            6 => format!("range({most}, -2, {})", -1 - self.choices.below(3) as i64),
            7 => format!("range(0, {most}, {})", self.choices.below(3)),
            8 => format!("range({most}, 9223372036854775807, 4611686018427387904)"),
            _ => format!("range(9223372036854775804, 9223372036854775807, 1 + {most})"),
        }
    }

    /// A function with steps: names that are set to values of any kind, in loops and
    /// behind tests.
    fn steps(&mut self, out: &mut String, given: &[String]) {
        let mut names = given.to_vec();
        let mut lets = Vec::new();
        for _ in 0..1 + self.choices.below(3) {
            let name = format!("v{}", self.fresh());
            let _ = writeln!(out, "  let {name} = {}", self.value(&names, 1));
            names.push(name.clone());
            lets.push(name);
        }
        for _ in 0..self.choices.below(3) {
            self.shape(out, &mut names, &lets);
        }
        for _ in 0..1 + self.choices.below(4) {
            let name = lets[self.choices.below(lets.len())].clone();
            let how = ["=", "+="][self.choices.below(2)];
            let set = format!("set {name} {how} {}", self.value(&names, 1));
            let line = match self.choices.below(6) {
                0 => format!("  for i in {} {{ {set} }}\n", self.range()),
                1 => format!("  if {} {{ {set} }}\n", self.value(&names, 1)),
                2 => format!(
                    "  if {} {{ return {} }}\n",
                    self.value(&names, 1),
                    self.value(&names, 1)
                ),
                3 => format!("  for x in [1, 2.5, 3] {{ {set} }}\n"),
                4 => {
                    let of = lets[self.choices.below(lets.len())].clone();
                    let value = self.value(&names, 1);
                    format!(
                        "  match {of} {{ 1 | \"t\" {{ {set} }}; none {{ return {value} }}; else pass }}\n"
                    )
                }
                _ => format!("  {set}\n"),
            };
            out.push_str(&line);
        }
        if self.choices.below(4) > 0 {
            let _ = writeln!(out, "  return {}", self.value(&names, 1));
        }
    }
}

/// A file of functions and `let`s.
pub fn file(choices: &mut dyn Choices) -> String {
    made(choices, false)
}

/// Such a file with two kept values, `k0` and `k1`, which its values read: a place
/// that keeps takes it.
pub fn file_keeping(choices: &mut dyn Choices) -> String {
    made(choices, true)
}

fn made(choices: &mut dyn Choices, keeps: bool) -> String {
    let mut maker = Maker {
        choices,
        next: 0,
        functions: 0,
        open: 0,
        turns: None,
        keeps,
    };
    let mut out = String::new();
    if keeps {
        let _ = write!(
            out,
            "keep k0 = {}\nkeep k1 = [1, 2]\n",
            maker.choices.below(6)
        );
    }
    maker.open = maker.choices.below(3);
    maker.open_functions(&mut out);
    for function in 0..1 + maker.choices.below(4) {
        if maker.choices.below(2) == 0 {
            let _ = writeln!(out, "fn f{function}(n: int) {{");
            maker.steps(&mut out, &["n".to_owned()]);
            out.push_str("}\n");
        } else {
            let names = ["n", "x", "m", "w"].map(str::to_owned);
            let default = maker.value(&[], 0);
            // A parameter with a type, whose value after `=` is computed, and is
            // of that type or of another: it is held to the type where it is used.
            let typed = match maker.choices.below(3) {
                0 => format!("(0 + {})", maker.value(&[], 1)),
                _ => format!("(1 + {})", maker.choices.below(4)),
            };
            let texts = crate::texts(maker.choices, true);
            let value = maker.value(&names, 3);
            let _ = writeln!(
                out,
                "fn f{function}(n: int, x = {default}, m: int = {typed}, w: words = {texts}) = {value}"
            );
        }
        maker.functions += 1;
    }
    let mut names = Vec::new();
    for at in 0..2 + maker.choices.below(4) {
        let value = maker.value(&names, 3);
        let _ = writeln!(out, "let r{at} = {value}");
        names.push(format!("r{at}"));
    }
    out
}

/// The file that a number names.
pub fn file_of(number: u64) -> String {
    let mut numbers = Numbers(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678);
    file(&mut numbers)
}
