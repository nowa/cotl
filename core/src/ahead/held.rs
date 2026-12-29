//! A `held` that nothing can end (RFC 0017, "The language: rules").
//!
//! `held 10m` does its steps when the `when` of the rule has held for that time, so it is
//! worked out again when something that it reads changes. A fact and a kept value change.
//! The event does not: it stays what it was. So a `when` that reads the event alone holds
//! to the end, and the rule only waits.

use super::Look;
use crate::finding::{Code, Found};
use crate::flow::parts;
use crate::form::{At, BlockAt, Body, Form, Node};
use crate::tables::{HashMap, HashSet};

impl Look<'_, '_, '_> {
    /// Warns of each rule with `held` whose `when` can only stay as it is.
    pub(super) fn held(&mut self) {
        let form = self.form;
        let mut pieces = Pieces {
            forms: self.forms,
            own: form,
            numbers: HashMap::default(),
            pieces: Vec::new(),
        };
        let mut whens = Vec::new();
        for rule in form.rules.iter().filter(|rule| rule.held) {
            if let (Some(when), Some(span)) = (rule.when, rule.condition) {
                let block = form.actions[when as usize].block;
                whens.push((pieces.number(Piece::When(block)), span));
            }
        }
        let change = pieces.that_change();
        for (when, span) in whens {
            if change[when] {
                continue;
            }
            self.found.keep(
                Found::warning(
                    Code::HeldFixed,
                    span,
                    "nothing ends this `held`: its `when` reads no fact and no kept value, and the event stays what it was",
                )
                .hint("read what says how it is now, a fact or a kept value that another rule sets; where a delay is meant, write `wait DURATION` at the head of the steps and no `held`"),
            );
        }
    }
}

/// A piece of a file that is read by itself, whoever uses it. The first number is that of
/// the file among those that were loaded together.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
enum Piece {
    /// The `when` of a rule of the file itself.
    When(BlockAt),
    /// The value of a `let` of a file.
    Let(u32, u32),
    /// The body of a function.
    Function(u32, u32),
    /// The value after the `=` of a parameter of a function.
    Default(u32, u32, usize),
}

/// The pieces that the `when`s of a file use, each of them once: rules share functions,
/// and functions use one another, in a ring too. Each is read once, for whether it reads a
/// fact or a kept value itself and for the pieces that it uses. What changes is then
/// carried back from each to those that use it. So all of it takes the time of reading the
/// files once, however many rules there are.
struct Pieces<'l> {
    forms: &'l [Form],
    own: &'l Form,
    numbers: HashMap<Piece, usize>,
    /// The pieces by their number, each with those that use it.
    pieces: Vec<(Piece, Vec<usize>)>,
}

impl<'l> Pieces<'l> {
    /// The number of a piece, which is a new one where it was not met.
    fn number(&mut self, piece: Piece) -> usize {
        let next = self.pieces.len();
        let number = *self.numbers.entry(piece).or_insert(next);
        if number == next {
            self.pieces.push((piece, Vec::new()));
        }
        number
    }

    fn uses(&mut self, user: usize, piece: Piece) {
        let number = self.number(piece);
        self.pieces[number].1.push(user);
    }

    /// Whether each piece reads a fact or a kept value, itself or in one that it uses.
    fn that_change(mut self) -> Vec<bool> {
        let mut change = Vec::new();
        // The list grows by the pieces that each one uses.
        while let Some((piece, _)) = self.pieces.get(change.len()) {
            let piece = *piece;
            change.push(self.reads(change.len(), piece));
        }
        let mut open: Vec<usize> = (0..change.len()).filter(|&at| change[at]).collect();
        while let Some(number) = open.pop() {
            for &user in &self.pieces[number].1 {
                if !std::mem::replace(&mut change[user], true) {
                    open.push(user);
                }
            }
        }
        change
    }

    /// Whether a piece reads a fact or a kept value itself. The pieces that it uses are put
    /// down on the way.
    fn reads(&mut self, user: usize, piece: Piece) -> bool {
        // The file itself has the number after those of the files that it uses.
        let (forms, own) = (self.forms, self.own);
        let of = |number: u32| forms.get(number as usize).unwrap_or(own);
        let mut open: Vec<At> = Vec::new();
        let form = match piece {
            Piece::When(block) => {
                own.values_in(block, &mut open);
                own
            }
            Piece::Let(form, number) => {
                open.push(of(form).lets[number as usize].1.value);
                of(form)
            }
            Piece::Function(form, number) => {
                match &of(form).functions[number as usize].body {
                    Body::Value(value) => open.push(*value),
                    Body::Steps(block) => of(form).values_in(*block, &mut open),
                }
                of(form)
            }
            Piece::Default(form, function, param) => {
                let param = &of(form).functions[function as usize].params[param];
                open.extend(param.default.as_ref().map(|row| row.value));
                of(form)
            }
        };
        let mut met: HashSet<At> = HashSet::default();
        while let Some(at) = open.pop() {
            if !met.insert(at) {
                continue;
            }
            #[cfg(test)]
            tests::READ.set(tests::READ.get() + 1);
            let node = &form.nodes[at as usize];
            match node {
                Node::Fact { .. } | Node::Kept { .. } => return true,
                Node::FileLet { form, number } => self.uses(user, Piece::Let(*form, *number)),
                Node::CallFile {
                    form,
                    function,
                    args,
                } => {
                    self.uses(user, Piece::Function(*form, *function));
                    for param in (0..args.len()).filter(|&at| args[at].is_none()) {
                        self.uses(user, Piece::Default(*form, *function, param));
                    }
                }
                _ => {}
            }
            parts(node, &mut open);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use crate::{Files, Host, Pack, Place, UseError, Used, check_file};

    thread_local! {
        /// How many values this thread has read to see what a `when` depends on.
        pub(super) static READ: Cell<usize> = const { Cell::new(0) };
    }

    const PACK: &str = r#"{"pack": "p", "actions": [], "events": [{"name": "came"}],
      "facts": [{"name": "door.open", "type": {"type": "boolean"}}]}"#;

    /// A file that is used: what reads a fact or a kept value, and what does not.
    const LIB: &str = "keep last = 0
let state = door.open
let ten = 10
fn is_late(n, than = state) = n == than
fn is_high(n, than = ten) = n > than
fn deep(n) = is_late(n)
fn steps(n) {
  for x in [n] { if x > 3 { return _kept() } }
  return n
}
fn _kept() = last
fn odd(n) = if n == 0 then false else even(n - 1)
fn even(n) = if n == 0 then door.open else odd(n - 1)
fn down(n) = if n < 1 then 0 else up(n)
fn up(n) = down(n - 1)
";

    struct Library;

    impl Files for Library {
        fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
            Ok(Used {
                name: path.to_owned(),
                text: LIB.to_owned(),
            })
        }
    }

    /// Whether a rule with this head is warned of, and of nothing else.
    fn is_told(head: &str) -> bool {
        let place = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true}"#;
        let packs = vec![Pack::from_json(PACK).unwrap()];
        let host = Host::new(Place::from_json(place).unwrap(), packs).unwrap();
        let source = format!(
            "use \"lib.cotl\" as lib\nkeep here = 0\nlet five = 5\nfn own(e) = e.n > five\nfn both(e) = own(e) or here > 1\non came {head} {{ let x = 1 }}\n"
        );
        let found = check_file("main.cotl", &source, &host, &mut Library);
        let codes: Vec<&str> = found.iter().map(|found| found.code.as_str()).collect();
        match codes.as_slice() {
            [] => false,
            ["held_fixed"] => {
                let condition = head.split_once("when ").expect("a condition").1;
                assert_eq!(found[0].start.line, 6);
                let from = found[0].bytes.0 as usize;
                assert!(source[from..].starts_with(condition), "{found:?}");
                true
            }
            _ => panic!("{head}: {found:?}"),
        }
    }

    #[test]
    fn a_held_that_reads_the_event_alone_is_told() {
        for condition in [
            "event.to == \"on\"",
            "true",
            "own(event) and event.to != \"\"",
            "lib.is_high(event.n)",
            "lib.ten > event.n",
            "any x in event.all where x > five",
            "lib.down(event.n) == 0",
        ] {
            assert!(
                is_told(&format!("held 10m when {condition}")),
                "{condition}"
            );
            assert!(is_told(&format!("held 10m every 1m when {condition}")));
            // Without `held` it is the usual condition of a rule.
            assert!(!is_told(&format!("when {condition}")), "{condition}");
            assert!(!is_told(&format!("every 1m when {condition}")));
        }
    }

    #[test]
    fn a_held_that_reads_what_changes_is_not_told() {
        for condition in [
            "door.open",
            "here > 1",
            "event.n > here",
            "both(event)",
            "event.to == \"on\" and door.open",
            "any x in event.all where x == here",
            "[x for x in event.all where door.open] != []",
            "f\"{door.open}\" == event.to",
            "lib.state",
            "lib.is_late(event.n)",
            "lib.is_high(event.n, than=here)",
            "lib.deep(event.n)",
            "lib.steps(event.n) == 1",
            "len(sort(event.all, by=x => x == here)) > 1",
            // Functions that use one another, of which one reads a fact.
            "lib.odd(event.n)",
            "lib.even(event.n)",
        ] {
            assert!(
                !is_told(&format!("held 10m when {condition}")),
                "{condition}"
            );
        }
    }

    /// Many rules that use one long function read it once. With each rule reading all of it,
    /// these would read some fifty million values.
    #[test]
    fn many_rules_with_held_share_what_they_use() {
        use std::fmt::Write as _;
        let place = r#"{"place": "p", "level": 3, "packs": ["p"], "keeps": true}"#;
        let packs = vec![Pack::from_json(PACK).unwrap()];
        let host = Host::new(Place::from_json(place).unwrap(), packs).unwrap();
        // What the function reads in its last line changes, or nothing that it reads does.
        for (last, told) in [("n", true), ("if door.open then n else 0", false)] {
            let mut source = "fn long(n) {\n".to_owned();
            for at in 0..4000 {
                writeln!(source, "  let a{at} = n + {at}").unwrap();
            }
            writeln!(source, "  return {last}\n}}").unwrap();
            for at in 0..4000 {
                writeln!(
                    source,
                    "on came held 1m when long({at}) > 1 {{ let x = 1 }}"
                )
                .unwrap();
            }
            READ.set(0);
            let found = check_file("main.cotl", &source, &host, &mut Library);
            let read = READ.get();
            assert!(
                (8_000..50_000).contains(&read),
                "{last}: {read} values for 8,000 lines"
            );
            let fixed = found.iter().filter(|one| one.code.as_str() == "held_fixed");
            assert_eq!(fixed.count() > 0, told, "{last}: {:?}", found.first());
        }
    }
}
