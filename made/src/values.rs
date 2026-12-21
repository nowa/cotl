//! Files of values: a few functions, with a value or with steps, and a few `let`s
//! that use them. They need no pack.

use crate::{Choices, Numbers};

struct Maker<'a> {
    choices: &'a mut dyn Choices,
    /// The number of the next name.
    next: usize,
    /// How many functions of the file are written so far: a value uses those alone,
    /// so none reaches itself.
    functions: usize,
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
        let choice = self.choices.below(if room == 0 { 9 } else { 34 });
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
                let written = ["true", "false", "none", "\"t\"", "\"a b c\"", "\"b\""];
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
            17 => format!("(not {})", inner(self)),
            18 => format!("(-{})", inner(self)),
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
                format!("({quantity} {name} in range(3) where {filter})")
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
            _ => match self.choices.below(3) {
                0 => format!("kind({})", inner(self)),
                1 => format!("len(split(f\"{{{}}} b\", \" \"))", hole(self)),
                _ => format!("join([{}, {}], \",\")", inner(self), inner(self)),
            },
        }
    }

    /// Steps of a shape that the engine has an instruction of its own for: a field
    /// counted up, an element put at the end of a list, a text added to, and a part
    /// of a text or a field of a record compared where it lies. Each gives a name.
    fn shape(&mut self, out: &mut String, names: &mut Vec<String>, lets: &[String]) {
        let number = self.fresh();
        let changed = lets[self.choices.below(lets.len())].clone();
        match self.choices.below(6) {
            0 => {
                let key = ["\"c\"", "\"a\"", "1"][self.choices.below(3)];
                let default = ["0", "0", "0.5", "\"x\"", "none"][self.choices.below(5)];
                let more = ["1", "1", "n", "0.5"][self.choices.below(4)];
                out.push_str(&format!("  let c{number} = {{}}\n"));
                out.push_str(&format!(
                    "  for w in [\"a\", \"b\", \"a\", {key}] {{ set c{number}[w] = (c{number}[w] ?? {default}) + {more} }}\n"
                ));
                names.push(format!("c{number}"));
            }
            1 => {
                let last = ["3", "\"a\"", "n", "[n]"][self.choices.below(4)];
                out.push_str(&format!("  let o{number} = []\n"));
                out.push_str(&format!(
                    "  for x in [1, 2, {last}] {{ set o{number} += [x] }}\n"
                ));
                names.push(format!("o{number}"));
            }
            2 => {
                let last = ["\"c\"", "\"c\"", "1"][self.choices.below(3)];
                out.push_str(&format!("  let s{number} = \"\"\n"));
                out.push_str(&format!(
                    "  for w in [\"a\", \"b\", {last}] {{ set s{number} += w }}\n"
                ));
                names.push(format!("s{number}"));
            }
            3 => {
                let whole = ["\"a b c\"", "f\"{n} b c\""][self.choices.below(2)];
                let at = self.choices.below(6) as i64 - 2;
                let same = ["==", "!="][self.choices.below(2)];
                let word = ["\"b\"", "\"c\"", "2", "none"][self.choices.below(4)];
                out.push_str(&format!("  let p{number} = split({whole}, \" \")\n"));
                out.push_str(&format!(
                    "  if p{number}[{at}] {same} {word} {{ set {changed} = 1 }}\n"
                ));
                names.push(format!("p{number}"));
            }
            4 => {
                let kind = ["\"k\"", "n", "none"][self.choices.below(3)];
                let field = [".name", ".kind", ".missing", "[\"kind\"]"][self.choices.below(4)];
                let same = ["==", "!="][self.choices.below(2)];
                out.push_str(&format!(
                    "  let d{number} = {{name: \"x\", kind: {kind}}}\n"
                ));
                out.push_str(&format!(
                    "  if d{number}{field} {same} \"k\" {{ set {changed} = 2 }}\n"
                ));
                names.push(format!("d{number}"));
            }
            _ => {}
        }
    }

    /// A function with steps: names that are set to values of any kind, in loops and
    /// behind tests.
    fn steps(&mut self, out: &mut String) {
        let mut names = vec!["n".to_owned()];
        let mut lets = Vec::new();
        for _ in 0..1 + self.choices.below(3) {
            let name = format!("v{}", self.fresh());
            out.push_str(&format!("  let {name} = {}\n", self.value(&names, 1)));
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
            let line = match self.choices.below(5) {
                0 => format!("  for i in range({}) {{ {set} }}\n", self.choices.below(4)),
                1 => format!("  if {} {{ {set} }}\n", self.value(&names, 1)),
                2 => format!(
                    "  if {} {{ return {} }}\n",
                    self.value(&names, 1),
                    self.value(&names, 1)
                ),
                3 => format!("  for x in [1, 2.5, 3] {{ {set} }}\n"),
                _ => format!("  {set}\n"),
            };
            out.push_str(&line);
        }
        if self.choices.below(4) > 0 {
            out.push_str(&format!("  return {}\n", self.value(&names, 1)));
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
        keeps,
    };
    let mut out = String::new();
    if keeps {
        out.push_str(&format!(
            "keep k0 = {}\nkeep k1 = [1, 2]\n",
            maker.choices.below(6)
        ));
    }
    for function in 0..1 + maker.choices.below(4) {
        if maker.choices.below(2) == 0 {
            out.push_str(&format!("fn f{function}(n: int) {{\n"));
            maker.steps(&mut out);
            out.push_str("}\n");
        } else {
            let names = ["n".to_owned(), "x".to_owned(), "m".to_owned()];
            let default = maker.value(&[], 0);
            // A parameter with a type, whose value after `=` is computed, and is
            // of that type or of another: it is held to the type where it is used.
            let typed = match maker.choices.below(3) {
                0 => format!("(0 + {})", maker.value(&[], 1)),
                _ => format!("(1 + {})", maker.choices.below(4)),
            };
            let value = maker.value(&names, 3);
            out.push_str(&format!(
                "fn f{function}(n: int, x = {default}, m: int = {typed}) = {value}\n"
            ));
        }
        maker.functions += 1;
    }
    let mut names = Vec::new();
    for at in 0..2 + maker.choices.below(4) {
        let value = maker.value(&names, 3);
        out.push_str(&format!("let r{at} = {value}\n"));
        names.push(format!("r{at}"));
    }
    out
}

/// The file that a number names.
pub fn file_of(number: u64) -> String {
    let mut numbers = Numbers(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678);
    file(&mut numbers)
}
