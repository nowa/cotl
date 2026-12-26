//! Scripts that are drawn at random, for the tests of a replay: they start programs, some
//! at a time, read and write files, put steps off, wait, and wait until something holds.

use std::fmt::Write as _;

/// Numbers that look drawn, and are the same for the same seed.
pub(crate) struct Draws(u64);

impl Draws {
    pub(crate) fn of(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// A number below `below`.
    pub(crate) fn below(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) % below
    }

    /// Whether what happens so many times in a hundred happens now.
    pub(crate) fn chance(&mut self, of_a_hundred: u64) -> bool {
        self.below(100) < of_a_hundred
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len() as u64) as usize]
    }
}

/// What writes one script.
struct Writes<'d> {
    draws: &'d mut Draws,
    /// The names that have a text where the next step stands.
    names: Vec<String>,
    given: u32,
    /// Whether the steps are those of the action that is used several times at once.
    /// What another use does then decides what these would see, so they start nothing
    /// that goes on, and use nothing again.
    used: bool,
    text: String,
}

impl Writes<'_> {
    fn line(&mut self, deep: usize, line: &str) {
        let _ = writeln!(self.text, "{:1$}{line}", "", deep * 2);
    }

    fn value(&mut self) -> String {
        match self.draws.below(20) {
            0..=6 => format!("\"{}\"", self.draws.one(&["a", "b", "x y", ""])),
            7..=11 => self.names[self.draws.below(self.names.len() as u64) as usize].clone(),
            12 | 13 => format!("(env(\"{}\") ?? \"no\")", self.draws.one(&["WHO", "NONE"])),
            14 | 15 => format!(
                "text(file.exists(\"{}\"))",
                self.draws.one(&["a", "b", "c"])
            ),
            16 => "text(clock.now.year > 2000)".to_owned(),
            17 | 18 => format!(
                "(file.read(\"{}\") ?? \"none\")",
                self.draws.one(&["a", "b", "c"])
            ),
            _ => "script.cwd".to_owned(),
        }
    }

    /// A call, and whether it gives a text.
    fn call(&mut self) -> (String, bool) {
        let value = self.value();
        let file = self.draws.one(&["a", "b", "c"]);
        let status = self.draws.one(&["0", "0", "0", "1", "3"]);
        let short = self.draws.below(4);
        match self.draws.below(16) {
            0..=4 => (format!("proc.read [\"echo\", {value}]"), true),
            5 | 6 => (
                format!("proc.run [\"sh\", \"-c\", \"exit {status}\"]"),
                false,
            ),
            7 | 8 => (format!("file.write \"{file}\" text={value}"), false),
            9 | 10 => (format!("proc.run [\"sleep\", \"0.0{short}\"]"), false),
            11 | 12 => (format!("file.remove \"{file}\""), false),
            13 => ("proc.run [\"sleep\", \"5\"] within=20ms".to_owned(), false),
            _ => (format!("proc.read [\"cat\"] input={value}"), true),
        }
    }

    fn step(&mut self, deep: usize, may_nest: usize) {
        let kind = self.draws.below(if may_nest == 0 { 52 } else { 100 });
        match kind {
            0..=15 => {
                let value = self.value();
                self.line(deep, &format!("out.print {value}"));
            }
            16..=43 => {
                let (call, gives) = self.call();
                let taken = [
                    "",
                    " else pass",
                    " else pass",
                    " retry 2 wait 1ms else pass",
                ];
                let taken = self.draws.one(&taken);
                if gives && taken.is_empty() && self.draws.chance(70) {
                    self.given += 1;
                    let name = format!("v{}", self.given);
                    self.line(deep, &format!("{call} as {name}"));
                    self.names.push(name);
                } else {
                    self.line(deep, &format!("{call}{taken}"));
                }
            }
            44..=51 => {
                let time = self.draws.one(&["1ms", "10ms", "15ms"]);
                self.line(deep, &format!("wait {time}"));
            }
            52..=59 => {
                let long: Vec<String> = (0..=self.draws.below(5))
                    .map(|_| self.draws.below(5).to_string())
                    .collect();
                let fails = self.draws.one(&["2", "9", "9"]);
                let way = self.draws.one(&["parallel", "concurrent"]);
                let most = 1 + self.draws.below(3);
                self.line(
                    deep,
                    &format!(
                        "proc.run [\"sh\", \"-c\", \"sleep 0.0$1; exit $2\", \"sh\", text(n), \
                         text(n % {fails})] each n in [{}] {way} {most} else pass",
                        long.join(", ")
                    ),
                );
            }
            60..=66 if !self.used => {
                self.given += 1;
                let (name, file) = (self.given, self.draws.one(&["a", "b", "c"]));
                let most = self.draws.one(&["1s", "10ms"]);
                self.line(
                    deep,
                    &format!(
                        "proc.start [\"sh\", \"-c\", \"sleep 0.02; touch {file}\"] as p{name}"
                    ),
                );
                self.line(
                    deep,
                    &format!("wait until file.exists(\"{file}\") up to {most} else pass"),
                );
                self.line(deep, &format!("proc.wait p{name} else pass"));
            }
            67..=74 => {
                let file = self.draws.one(&["a", "b", "c"]);
                self.line(deep, &format!("for line in file.lines(\"{file}\") {{"));
                self.block(deep + 1, may_nest - 1, Some("line"));
                if self.draws.chance(30) {
                    self.line(deep + 1, "break");
                }
                self.line(deep, "}");
            }
            75..=81 => {
                let file = self.draws.one(&["a", "b", "c"]);
                self.line(deep, &format!("if file.exists(\"{file}\") {{"));
                self.block(deep + 1, may_nest - 1, None);
                self.line(deep, "} else {");
                self.block(deep + 1, may_nest - 1, None);
                self.line(deep, "}");
            }
            82..=89 => {
                self.line(deep, "defer {");
                for _ in 0..=self.draws.below(2) {
                    let (call, _) = self.call();
                    self.line(deep + 1, &format!("{call} else pass"));
                }
                self.line(deep, "}");
            }
            _ if self.used => self.block(deep, may_nest - 1, None),
            _ => {
                let way = self
                    .draws
                    .one(&["parallel 2", "parallel 3", "concurrent 2"]);
                self.line(
                    deep,
                    &format!("_use text(n) each n in [1, 2, 3] {way} else pass"),
                );
            }
        }
    }

    fn block(&mut self, deep: usize, may_nest: usize, name: Option<&str>) {
        let names = self.names.len();
        self.names.extend(name.map(str::to_owned));
        for _ in 0..=self.draws.below(3) {
            self.step(deep, may_nest);
        }
        self.names.truncate(names);
    }
}

/// A script that `cotl check` finds right.
pub(crate) fn script(draws: &mut Draws) -> String {
    let mut writes = Writes {
        draws,
        names: vec!["who".to_owned()],
        given: 0,
        used: false,
        text: "action main(who: text = \"me\") {\n".to_owned(),
    };
    for _ in 0..2 + writes.draws.below(5) {
        writes.step(1, 2);
    }
    writes.line(0, "}\n\naction _use(it: text) {");
    writes.names = vec!["it".to_owned()];
    writes.used = true;
    for _ in 0..=writes.draws.below(3) {
        writes.step(1, 1);
    }
    writes.line(0, "}");
    writes.text
}

/// The same script with lines that print put in anywhere.
pub(crate) fn with_prints(draws: &mut Draws, script: &str) -> String {
    let mut text = String::new();
    for line in script.lines() {
        let _ = writeln!(text, "{line}");
        let leaves = line.ends_with("break") || line.is_empty() || line == "}";
        if !leaves && draws.chance(40) {
            let opens = if line.ends_with('{') { 2 } else { 0 };
            let deep = line.len() - line.trim_start().len() + opens;
            let _ = writeln!(text, "{:deep$}out.print \"{PUT_IN}\"", "");
        }
    }
    text
}

/// What such a line prints.
pub(crate) const PUT_IN: &str = "+ put in";
