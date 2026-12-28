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
use crate::tables::HashSet;

impl Look<'_, '_, '_> {
    /// Warns of each rule with `held` whose `when` can only stay as it is.
    pub(super) fn held(&mut self) {
        let form = self.form;
        for rule in form.rules.iter().filter(|rule| rule.held) {
            let (Some(when), Some(span)) = (rule.when, rule.condition) else {
                continue;
            };
            if self.may_change(form.actions[when as usize].block) {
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

    /// Whether the values of a block read a fact or a kept value, themselves or in a
    /// function or a `let` that they use, of the file or of one that it uses.
    fn may_change(&self, block: BlockAt) -> bool {
        let own = self.forms.len();
        let of = |number: usize| {
            if number == own {
                self.form
            } else {
                &self.forms[number]
            }
        };
        let mut open: Vec<(usize, At)> = Vec::new();
        let mut inside = Vec::new();
        let body = |form: &Form, body: &Body, inside: &mut Vec<At>| match body {
            Body::Value(value) => inside.push(*value),
            Body::Steps(block) => form.values_in(*block, inside),
        };
        self.form.values_in(block, &mut inside);
        open.extend(inside.drain(..).map(|at| (own, at)));
        let mut met: HashSet<(usize, At)> = open.iter().copied().collect();
        while let Some((number, at)) = open.pop() {
            let form = of(number);
            let mut other = number;
            match &form.nodes[at as usize] {
                Node::Fact { .. } | Node::Kept { .. } => return true,
                Node::FileLet { form, number } => {
                    other = *form as usize;
                    inside.push(of(other).lets[*number as usize].1.value);
                }
                Node::CallFile {
                    form,
                    function,
                    args,
                } => {
                    for at in args.iter().flatten() {
                        if met.insert((number, *at)) {
                            open.push((number, *at));
                        }
                    }
                    other = *form as usize;
                    let function = &of(other).functions[*function as usize];
                    let left = function.params.iter().zip(args);
                    let left = left.filter(|(_, arg)| arg.is_none());
                    inside
                        .extend(left.filter_map(|(param, _)| Some(param.default.as_ref()?.value)));
                    body(of(other), &function.body, &mut inside);
                }
                node => parts(node, &mut inside),
            }
            for at in inside.drain(..) {
                if met.insert((other, at)) {
                    open.push((other, at));
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use crate::{Files, Host, Pack, Place, UseError, Used, check_file};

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
        ] {
            assert!(
                !is_told(&format!("held 10m when {condition}")),
                "{condition}"
            );
        }
    }
}
