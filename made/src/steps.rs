//! Files of steps: a few actions, each of which may use those above it, and `main`.
//! They are written against the pack [`DESK`](crate::DESK).

use crate::{Choices, Numbers};
use std::fmt::Write as _;

/// What a file may hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Holds {
    /// Steps that never fail, never end the run and read nothing that changes: what
    /// such a file gives, its units and its calls are the same in every order of the
    /// answers.
    Sure,
    /// Steps that may fail or end the run as well: how the run ends is the same in
    /// every order, and what the uses beside the one that failed had done by then is
    /// not.
    Failing,
    /// Whatever the grammar has: an action that fails some of the times, and a fact
    /// that changes as time passes.
    Any,
}

/// The names that the steps of a block may read and set.
#[derive(Clone, Default)]
struct Names {
    /// Names that hold an int.
    ints: Vec<String>,
    /// Those of them that a `let` gave, which a `set` may change.
    lets: Vec<String>,
    in_loop: bool,
    /// How many actions of the file stand above this one, which it may use.
    above: usize,
    /// Whether the steps may read and set the kept values of the file: those of
    /// `main` do, which no call uses apart from the run.
    keeps: bool,
}

struct Maker<'a> {
    choices: &'a mut dyn Choices,
    holds: Holds,
    /// The number of the next name.
    next: usize,
    /// Whether the actions that the steps use stand in another file, which the file
    /// names `lib`.
    apart: bool,
    /// Of each action that stands above, whether its steps wait for nothing, ask nothing of
    /// the host and end no run: a step may use it as a function is used.
    whole: Vec<bool>,
    out: String,
}

impl<'a> Maker<'a> {
    fn new(choices: &'a mut dyn Choices, holds: Holds) -> Self {
        Self {
            choices,
            holds,
            next: 0,
            apart: false,
            whole: Vec::new(),
            out: String::new(),
        }
    }

    /// An action with so many above it: `main`, or one that `main` may use.
    fn one(&mut self, above: usize, main: bool, keeps: bool) {
        let mut names = Names {
            above,
            keeps: main && keeps,
            ..Names::default()
        };
        let head = if main {
            "action main() {".to_owned()
        } else {
            names.ints.push("n".to_owned());
            format!("action a{above}(n: int, w: words = [\"a\", \"b\"]) {{")
        };
        self.line(0, &head);
        let whole = !main && self.choices.chance(40);
        if whole {
            self.whole_steps(&mut names);
        } else {
            self.block(1, 2, &names);
        }
        if !main {
            self.whole.push(whole);
        }
        self.line(0, "}");
    }

    /// The steps of an action that waits for nothing: loops with names that they set, uses of
    /// such actions above it and of itself, what it gives early or at its end, and what may
    /// fail in it where the file holds such steps.
    fn whole_steps(&mut self, names: &mut Names) {
        let itself = names.above;
        let number = self.fresh();
        let sum = format!("v{number}");
        let int = self.int(names);
        self.line(1, &format!("let {sum} = {int}"));
        names.ints.push(sum.clone());
        let mut inside = names.clone();
        inside.ints.push(format!("x{number}"));
        let list = self.list(&format!("x{number}"), false);
        self.line(1, &format!("for x{number} in {list} {{"));
        for _ in 0..=self.choices.below(2) {
            let int = self.int(&inside);
            match self.choices.below(7) {
                0 => {
                    let test = self.test(&inside);
                    self.line(2, &format!("if {test} {{ return {int} }}"));
                }
                1 => {
                    let test = self.test(&inside);
                    self.line(
                        2,
                        &format!("if {test} {{ break }} else {{ set {sum} += 1 }}"),
                    );
                }
                2 if self.holds != Holds::Sure => {
                    let test = self.test(&inside);
                    let step = match self.choices.below(3) {
                        0 => format!("fail \"w{number}\""),
                        1 => format!("set {sum} += len(w[{int}])"),
                        _ => format!("let y{number} = w[{int} - 1]"),
                    };
                    self.line(2, &format!("if {test} {{ {step} }}"));
                }
                3 | 4 if self.whole.contains(&true) => {
                    let used = self.fresh();
                    let action = self.whole_action(&int);
                    self.line(2, &format!("{action} as r{used}"));
                    self.line(2, &format!("set {sum} += r{used} ?? 1"));
                }
                _ => self.line(2, &format!("set {sum} += {int}")),
            }
        }
        self.line(1, "}");
        if self.choices.chance(40) {
            // It uses itself, a few times at most, and lets go of what that gives.
            let named = if self.choices.chance(60) {
                format!(" as r{number}; set {sum} += r{number} ?? 2")
            } else {
                String::new()
            };
            let words = if self.choices.chance(50) { " w=w" } else { "" };
            let step = format!("a{itself} n - 1{words}{named}");
            self.line(1, &format!("if n > 0 and n < 4 {{ {step} }}"));
        }
        if self.choices.chance(70) {
            self.line(1, &format!("return {sum} + len(w)"));
        }
    }

    /// A plain use of an action that waits for nothing, one of those that stand above.
    fn whole_action(&mut self, int: &str) -> String {
        let whole = (0..self.whole.len()).filter(|at| self.whole[*at]);
        let whole: Vec<usize> = whole.collect();
        let action = whole[self.choices.below(whole.len())];
        let words = match self.choices.below(4) {
            0 => " w=[]",
            1 => " w=[\"c\"]",
            _ => "",
        };
        format!("{} {int}{words}", self.action(action))
    }

    fn fresh(&mut self) -> usize {
        self.next += 1;
        self.next
    }

    /// An action that stands above, as the steps name it.
    fn action(&self, number: usize) -> String {
        let of = if self.apart { "lib." } else { "" };
        format!("{of}a{number}")
    }

    fn line(&mut self, depth: usize, text: &str) {
        self.out.push_str(&"  ".repeat(depth));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn int(&mut self, names: &Names) -> String {
        let literal = self.choices.below(5).to_string();
        if names.ints.is_empty() || self.choices.chance(30) {
            return literal;
        }
        let name = names.ints[self.choices.below(names.ints.len())].clone();
        match self.choices.below(4) {
            0 => format!("{name} + {literal}"),
            1 => format!("{name} % 3"),
            _ => name,
        }
    }

    fn test(&mut self, names: &Names) -> String {
        if self.holds == Holds::Any && self.choices.chance(20) {
            return "ticks % 2 == 0".to_owned();
        }
        let int = self.int(names);
        match self.choices.below(5) {
            0 => "true".to_owned(),
            1 => "false".to_owned(),
            2 => format!("({int}) % 2 == 0"),
            _ => format!("{int} < {}", self.choices.below(4)),
        }
    }

    /// What may stand after a call: nothing, or an `else`.
    fn otherwise(&mut self) -> String {
        match self.choices.below(4) {
            0 => " else pass".to_owned(),
            1 => format!(" else {{ say \"else {}\" }}", self.fresh()),
            _ => String::new(),
        }
    }

    /// A list of ints that is written out, with what may follow it in a call for each
    /// element or in a `for`.
    fn list(&mut self, element: &str, beside: bool) -> String {
        let count = self.choices.below(5);
        let ints: Vec<String> = (0..count)
            .map(|_| self.choices.below(6).to_string())
            .collect();
        // The numbers of a `range` are counted where a list is gone through.
        let mut text = match self.choices.below(6) {
            0 => format!("range({count})"),
            1 => format!("range({count}, 0 - {count}, -2)"),
            2 => format!("range({}, {count}, 1)", self.choices.below(3)),
            _ => format!("[{}]", ints.join(", ")),
        };
        if self.choices.chance(25) {
            let _ = write!(text, " where {element} % 2 == 1");
        }
        if self.choices.chance(25) {
            let _ = write!(text, " take {}", self.choices.below(3));
        }
        if beside && self.choices.chance(70) {
            // The uses take turns, or are apart from the run.
            let word = ["concurrent", "parallel"][self.choices.below(2)];
            let _ = write!(text, " {word} {}", 1 + self.choices.below(3));
        }
        text
    }

    fn block(&mut self, depth: usize, room: usize, names: &Names) {
        let mut names = names.clone();
        let steps = 1 + self.choices.below(4);
        for _ in 0..steps {
            self.step(depth, room, &mut names);
        }
        // What ends a block before its end stands last in it.
        if self.choices.chance(12) {
            let int = self.int(&names);
            let ends = match self.choices.below(6) {
                0 => format!("return {int}"),
                1 if self.holds != Holds::Sure => "stop".to_owned(),
                2 if names.in_loop => "break".to_owned(),
                3 if self.holds != Holds::Sure => format!("fail \"f{}\"", self.fresh()),
                // A `while` of these files counts up at the head of its turn, so the
                // loop ends whatever its turns leave out.
                4 if names.in_loop => "continue".to_owned(),
                _ => return,
            };
            self.line(depth, &ends);
        }
    }

    /// A block in brackets, after its head.
    fn inner(&mut self, depth: usize, room: usize, head: &str, names: &Names) {
        self.line(depth, &format!("{head} {{"));
        self.block(depth + 1, room.saturating_sub(1), names);
        self.line(depth, "}");
    }

    /// A step that reads or sets a kept value: `k0` is an int, and `k1` a list.
    fn kept_step(&mut self, depth: usize, number: usize, names: &mut Names) {
        let int = self.int(names);
        match self.choices.below(6) {
            0 => self.line(depth, &format!("set k0 += {int}")),
            1 => self.line(depth, &format!("set k0 = {int}")),
            2 => self.line(depth, &format!("set k1 += [{int}]")),
            3 => {
                self.line(depth, &format!("echo k0 as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            4 => self.line(depth, "if len(k1) > 2 { set k1 = [] }"),
            _ => {
                self.line(depth, &format!("echo k0 + len(k1) as e{number}"));
                names.ints.push(format!("e{number}"));
            }
        }
    }

    /// A loop in which nothing waits but plain uses of the host's actions, with others of its
    /// kind in it: it is done in one row, which stops at each such use. `gathers` is a list of
    /// the steps around it that its steps add to.
    fn plain_loop(&mut self, depth: usize, room: usize, gathers: &str, names: &mut Names) {
        let number = self.fresh();
        let name = format!("x{number}");
        names.in_loop = true;
        if self.choices.chance(25) {
            let turns = self.choices.below(4);
            self.line(depth, &format!("let {name} = 0"));
            self.line(depth, &format!("while {name} < {turns} {{"));
            self.line(depth + 1, &format!("set {name} += 1"));
        } else {
            let list = match self.choices.below(4) {
                // Its elements are of no kind that is known for certain.
                0 => format!("{gathers} take 3"),
                _ => self.list(&name, false),
            };
            self.line(depth, &format!("for {name} in {list} {{"));
        }
        names.ints.push(name);
        self.plain_steps(depth + 1, room, gathers, names);
        self.line(depth, "}");
    }

    /// The steps of such a loop, and of the blocks in it.
    fn plain_steps(&mut self, depth: usize, room: usize, gathers: &str, names: &mut Names) {
        for _ in 0..=self.choices.below(4) {
            let number = self.fresh();
            let int = self.int(names);
            match self.choices.below(if room == 0 { 9 } else { 14 }) {
                0 | 1 => self.line(depth, &format!("say f\"l{number} {{{int}}}\"")),
                2 => {
                    self.line(depth, &format!("echo {int} as e{number}"));
                    // What the host gives is of no kind that is known.
                    self.line(depth, &format!("let v{number} = int(e{number})"));
                    names.ints.push(format!("v{number}"));
                    names.lets.push(format!("v{number}"));
                }
                3 => {
                    self.line(depth, &format!("let v{number} = {int}"));
                    names.ints.push(format!("v{number}"));
                    names.lets.push(format!("v{number}"));
                }
                4 if !names.lets.is_empty() => {
                    let name = names.lets[self.choices.below(names.lets.len())].clone();
                    self.line(depth, &format!("set {name} += {int}"));
                }
                // The host has the list while the loop adds to it.
                5 | 6 => {
                    self.line(depth, &format!("set {gathers} += [{int}]"));
                    self.line(depth, &format!("echo {gathers} as h{number}"));
                    self.line(depth, &format!("set h{number} += [{number}]"));
                    self.line(depth, &format!("say f\"h {{len(h{number})}}\""));
                }
                7 if self.holds != Holds::Sure => {
                    let test = self.test(names);
                    self.line(depth, &format!("if {test} {{ boom \"p{number}\" }}"));
                }
                8 => {
                    let test = self.test(names);
                    let leaves = match self.choices.below(4) {
                        0 => "break".to_owned(),
                        1 => "continue".to_owned(),
                        2 if self.holds != Holds::Sure => "stop".to_owned(),
                        _ => format!("return {int}"),
                    };
                    self.line(depth, &format!("if {test} {{ {leaves} }}"));
                }
                9 | 10 => {
                    let test = self.test(names);
                    self.line(depth, &format!("if {test} {{"));
                    self.plain_steps(depth + 1, room - 1, gathers, &mut names.clone());
                    self.line(depth, "} else {");
                    self.plain_steps(depth + 1, room - 1, gathers, &mut names.clone());
                    self.line(depth, "}");
                }
                11 | 12 => self.plain_loop(depth, room - 1, gathers, &mut names.clone()),
                _ => self.line(depth, &format!("say \"plain {number}\"")),
            }
        }
    }

    fn step(&mut self, depth: usize, room: usize, names: &mut Names) {
        let number = self.fresh();
        if names.keeps && self.choices.chance(15) {
            return self.kept_step(depth, number, names);
        }
        let choice = self.choices.below(if room == 0 { 8 } else { 24 });
        match choice {
            0 => {
                let int = self.int(names);
                self.line(depth, &format!("say f\"s{number} {{{int}}}\""));
            }
            1 => {
                let int = self.int(names);
                self.line(depth, &format!("echo {int} as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            2 => {
                let int = self.int(names);
                self.line(depth, &format!("let v{number} = {int}"));
                names.ints.push(format!("v{number}"));
                names.lets.push(format!("v{number}"));
            }
            3 if !names.lets.is_empty() => {
                let name = names.lets[self.choices.below(names.lets.len())].clone();
                let int = self.int(names);
                let how = if self.choices.chance(50) { "+=" } else { "=" };
                self.line(depth, &format!("set {name} {how} {int}"));
            }
            4 => {
                // What it reads may be set behind it, also where the run has reached a limit.
                let int = self.int(names);
                self.line(
                    depth,
                    &format!("defer {{ say f\"tidy {number} {{{int}}}\" }}"),
                );
                self.line(depth, &format!("say \"begin {number}\""));
            }
            5 => {
                let time = if self.choices.chance(30) { "0s" } else { "1s" };
                self.line(depth, &format!("wait {time}"));
            }
            6 if self.holds != Holds::Sure => {
                let otherwise = self.otherwise();
                self.line(depth, &format!("boom \"e{number}\"{otherwise}"));
            }
            7 if self.holds == Holds::Any => {
                let times = self.choices.below(3);
                let wait = if self.choices.chance(40) {
                    " wait 1s"
                } else {
                    ""
                };
                let otherwise = self.otherwise();
                self.line(
                    depth,
                    &format!("flaky \"k{number}\" times={times} retry 1{wait}{otherwise}"),
                );
            }
            8 => {
                let test = self.test(names);
                self.inner(depth, room, &format!("if {test}"), names);
                if self.choices.chance(40) {
                    // The `else` of an `if` stands on the line of the bracket before it.
                    self.out.truncate(self.out.trim_end().len());
                    self.out.push_str(" else {\n");
                    self.block(depth + 1, room - 1, names);
                    self.line(depth, "}");
                }
            }
            9 => {
                let element = format!("x{number}");
                let list = self.list(&element, false);
                let mut inside = names.clone();
                inside.ints.push(element.clone());
                inside.in_loop = true;
                self.inner(depth, room, &format!("for {element} in {list}"), &inside);
            }
            10 => {
                let element = format!("x{number}");
                let most = self.choices.below(4);
                let mut inside = names.clone();
                inside.ints.push(element.clone());
                inside.in_loop = true;
                let head = format!("for {element} in numbers({most})");
                self.inner(depth, room, &head, &inside);
            }
            11 => {
                let turns = self.choices.below(4);
                self.line(depth, &format!("let i{number} = 0"));
                self.line(depth, &format!("while i{number} < {turns} {{"));
                self.line(depth + 1, &format!("set i{number} += 1"));
                let mut inside = names.clone();
                inside.ints.push(format!("i{number}"));
                inside.in_loop = true;
                self.block(depth + 1, room - 1, &inside);
                self.line(depth, "}");
            }
            12 if self.holds != Holds::Sure => {
                let test = self.test(names);
                let otherwise = if self.choices.chance(60) {
                    " else pass"
                } else {
                    ""
                };
                self.line(depth, &format!("wait until {test} up to 5s{otherwise}"));
            }
            13 if names.above > 0 => {
                let action = self.choices.below(names.above);
                let int = self.int(names);
                // How often it is tried again is a number that is written, or a value.
                let retry = match self.choices.below(10) {
                    0 => " retry 1",
                    1 => " retry (2 - 1)",
                    _ => "",
                };
                let named = if self.choices.chance(50) {
                    format!(" as r{number}")
                } else {
                    String::new()
                };
                let texts = if self.choices.chance(50) {
                    let may_fail = self.holds == Holds::Failing;
                    format!(" w={}", crate::texts(self.choices, may_fail))
                } else {
                    String::new()
                };
                let otherwise = self.otherwise();
                let action = self.action(action);
                self.line(
                    depth,
                    &format!("{action} {int}{texts}{retry}{named}{otherwise}"),
                );
            }
            14 if names.above > 0 => {
                let action = self.choices.below(names.above);
                let element = format!("x{number}");
                let list = self.list(&element, true);
                let otherwise = self.otherwise();
                // What a use of another file's action is given is computed in this one,
                // between the steps of the uses that go on in the other.
                let given = match self.apart.then(|| self.choices.below(3)) {
                    Some(0) => format!("{element} + {}", self.int(names)),
                    Some(1) => format!("max([{element}, {}])", self.int(names)),
                    _ => element.clone(),
                };
                let action = self.action(action);
                self.line(
                    depth,
                    &format!("{action} {given} each {element} in {list} as r{number}{otherwise}"),
                );
            }
            // Steps that wait for nothing, of the shapes that the engine has an
            // instruction of its own for: a field counted up, an element put at the
            // end of a list, and a part of a text compared where it lies. Their names
            // lie with the steps between two rows.
            16 => {
                let int = self.int(names);
                self.line(depth, &format!("let c{number} = {{}}"));
                self.line(
                    depth,
                    &format!(
                        "for w{number} in [\"a\", \"b\", \"a\"] {{ set c{number}[w{number}] = (c{number}[w{number}] ?? 0) + {int} }}"
                    ),
                );
                // What the fields were counted up to is asked of the host, so that it
                // is seen.
                self.line(depth, &format!("echo c{number}[\"a\"] as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            17 => {
                let int = self.int(names);
                self.line(depth, &format!("let o{number} = []"));
                self.line(
                    depth,
                    &format!(
                        "for y{number} in [1, 2, 3] {{ set o{number} += [y{number} + {int}] }}"
                    ),
                );
                self.line(depth, &format!("echo o{number}[1] as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            18 => {
                // A part that the text does not have fails the step, which a file
                // that holds only what is sure does not do.
                let at = match self.holds {
                    Holds::Sure => self.choices.below(3) as i64,
                    _ => self.choices.below(6) as i64 - 2,
                };
                let same = if self.choices.chance(50) { "==" } else { "!=" };
                self.line(depth, &format!("let p{number} = split(\"a b c\", \" \")"));
                // The `if` waits for nothing, so it is done as a whole, and what it
                // found is asked of the host, so that it is seen.
                self.line(depth, &format!("let q{number} = 0"));
                self.line(
                    depth,
                    &format!("if p{number}[{at}] {same} \"b\" {{ set q{number} += 1 }}"),
                );
                self.line(depth, &format!("echo q{number} as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            // Several blocks of which one is done, and a value that they may set.
            19 => {
                let int = self.int(names);
                self.line(depth, &format!("let m{number} = {int}"));
                names.ints.push(format!("m{number}"));
                names.lets.push(format!("m{number}"));
                self.line(depth, &format!("match m{number} {{"));
                self.inner(depth + 1, room, "0 | 3", names);
                self.inner(depth + 1, room, "1", names);
                if self.choices.chance(50) {
                    self.inner(depth + 1, room, "else", names);
                } else {
                    self.line(depth + 1, "else pass");
                }
                self.line(depth, "}");
            }
            // An action that waits for nothing, alone and in a loop, which is done as a whole
            // with it. What it gives is asked of the host, so that it is seen.
            20 if self.whole.contains(&true) => {
                let int = self.int(names);
                if self.choices.chance(50) {
                    let used = self.whole_action(&int);
                    self.line(depth, &format!("{used} as r{number}"));
                    self.line(depth, &format!("echo r{number} ?? 0 as e{number}"));
                } else {
                    let used = self.whole_action(&format!("x{number} + {int}"));
                    self.line(depth, &format!("let t{number} = 0"));
                    self.line(
                        depth,
                        &format!(
                            "for x{number} in range(3) {{ {used} as r{number}; set t{number} += r{number} ?? 1 }}"
                        ),
                    );
                    self.line(depth, &format!("echo t{number} as e{number}"));
                }
                names.ints.push(format!("e{number}"));
            }
            21..=23 => {
                // What the loop gathers is given to the host while it goes on, and once more
                // after it.
                self.line(depth, &format!("let g{number} = [{number}]"));
                let mut inside = names.clone();
                self.plain_loop(depth, 2, &format!("g{number}"), &mut inside);
                self.line(depth, &format!("echo len(g{number}) as e{number}"));
                names.ints.push(format!("e{number}"));
            }
            _ => {
                let element = format!("x{number}");
                let list = self.list(&element, true);
                self.line(
                    depth,
                    &format!("echo {element} * 2 each {element} in {list} as r{number}"),
                );
            }
        }
    }
}

/// A file of a few actions, each of which may use those above it, and `main`.
pub fn file(choices: &mut dyn Choices, holds: Holds) -> String {
    made(choices, holds, false)
}

/// Such a file in two: one of the actions, and one of `main`, which uses them out of
/// `lib.cotl`, the first.
pub fn files(choices: &mut dyn Choices, holds: Holds) -> [String; 2] {
    let mut maker = Maker::new(choices, holds);
    let actions = 1 + maker.choices.below(3);
    for action in 0..actions {
        maker.one(action, false, false);
    }
    let lib = std::mem::take(&mut maker.out);
    maker.apart = true;
    maker.line(0, "use \"lib.cotl\" as lib");
    maker.one(actions, true, false);
    [lib, maker.out]
}

/// Such a file with two kept values, `k0` and `k1`, which the steps of `main` read
/// and set: a place that keeps takes it.
pub fn file_keeping(choices: &mut dyn Choices, holds: Holds) -> String {
    made(choices, holds, true)
}

fn made(choices: &mut dyn Choices, holds: Holds, keeps: bool) -> String {
    let mut maker = Maker::new(choices, holds);
    if keeps {
        let begins = maker.choices.below(6);
        maker.line(0, &format!("keep k0 = {begins}"));
        maker.line(0, "keep k1 = []");
    }
    let actions = maker.choices.below(4);
    for action in 0..=actions {
        maker.one(action, action == actions, keeps);
    }
    maker.out
}

/// The file that a number names.
pub fn file_of(number: u64, holds: Holds) -> String {
    let mut numbers = Numbers(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66);
    file(&mut numbers, holds)
}

/// The two files that a number names: the actions, and `main`.
pub fn files_of(number: u64, holds: Holds) -> [String; 2] {
    let mut numbers = Numbers(number.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66);
    files(&mut numbers, holds)
}
