//! The list of a file against the same worked out in another way: from what is used to
//! what uses it, with a list for each. That is what the list says, put down as it is
//! said, and it holds the text times its uses.

use super::*;
use crate::{Files, Loaded, Pack, Place, UseError, Used, load};

struct Alone;

impl Files for Alone {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        unreachable!("no file is used")
    }
}

fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": ["p"], "keeps": true}"#;
    let pack = r#"{"pack": "p", "facts": [{"name": "probe", "effect": ["reads"]}],
        "actions": [{"name": "act", "main": "value", "effect": ["writes"],
            "params": {"type": "object", "properties": {"value": {}}}}],
        "events": [{"name": "tick"}]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

fn loaded(source: &str, host: &Host) -> Loaded {
    load("a.cotl", source, host, &mut Alone).unwrap_or_else(|found| panic!("{source}\n{found:#?}"))
}

/// The uses that something reaches, each once: one that is reached again, in a `defer`
/// or outside one as before, has its times added to.
#[derive(Clone, Default)]
struct Reached {
    entries: Vec<Entry>,
    place: HashMap<(u32, bool), usize>,
}

impl Reached {
    /// `one` is what makes a use the same as another.
    fn add(&mut self, one: u32, entry: Entry) {
        if let Some(&at) = self.place.get(&(one, entry.deferred)) {
            let known = &mut self.entries[at];
            known.times = more(known.times, entry.times);
        } else {
            self.place.insert((one, entry.deferred), self.entries.len());
            self.entries.push(entry);
        }
    }
}

/// For each root the line of each use, the times and whether in a `defer`.
type Lists = Vec<Vec<(u32, Option<u64>, bool)>>;

fn by_sets(reach: &Reach<'_>) -> Lists {
    let mut reached: HashMap<Unit, Reached> = HashMap::default();
    for group in &reach.groups {
        let mut all = Reached::default();
        let known = |times: Option<u64>| times.filter(|_| group.is_alone);
        let mut put_off = false;
        for item in group.units.iter().flat_map(|unit| &reach.items[unit]) {
            match item {
                Item::Use(entry) => all.add(
                    entry.at,
                    Entry {
                        times: known(entry.times),
                        ..*entry
                    },
                ),
                Item::Unit(used, around) if group.units.contains(used) => {
                    put_off |= around.deferred;
                }
                Item::Unit(used, around) => {
                    for entry in &reached[used].entries {
                        all.add(
                            entry.at,
                            Entry {
                                at: entry.at,
                                times: known(around.times(entry.times).times),
                                deferred: entry.deferred || around.deferred,
                            },
                        );
                    }
                }
            }
        }
        if put_off {
            for entry in all.entries.clone() {
                all.add(
                    entry.at,
                    Entry {
                        deferred: true,
                        ..entry
                    },
                );
            }
        }
        for unit in &group.units {
            reached.insert(*unit, all.clone());
        }
    }
    let of = |root: &Root<'_>| {
        let mut once = Reached::default();
        for unit in &root.units {
            for entry in &reached[unit].entries {
                let place = reach.found[entry.at as usize].place;
                once.add(place.1, *entry);
            }
        }
        let line = |entry: &Entry| {
            let effect = &reach.found[entry.at as usize];
            (effect.line, entry.times, entry.deferred)
        };
        once.entries.iter().map(line).collect()
    };
    reach.roots.iter().map(of).collect()
}

fn listed(form: &Form, reach: &Reach<'_>, few: usize) -> Lists {
    let all = gathered(form, reach, few).expect("a short list");
    let line = |effect: &Effect| (effect.line, effect.times, effect.deferred);
    all.iter()
        .map(|uses| uses.iter().map(line).collect())
        .collect()
}

/// A program of a number: actions that use one another, with uses in a loop, in a
/// `defer` and in both, and a rule. Those of an even number use what stands below them
/// alone, so that the times are known, and those of an odd one themselves as well.
fn made(number: u64) -> String {
    let mut state = number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut pick = move |of: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 20) % of
    };
    let actions = 2 + pick(6);
    let mut source = String::from("fn seen() = probe\n");
    for at in 0..actions {
        let hidden = if pick(3) == 0 { "" } else { "_" };
        // The names say the number alone, so that the head is found again below.
        source += &format!("action {hidden}a{at}() {{\n");
        let first = if number.is_multiple_of(2) { at + 1 } else { 0 };
        for _ in 0..pick(5) {
            // The last of a program without a circle uses no other.
            let kind = if first == actions {
                5 * pick(2)
            } else {
                pick(9)
            };
            let call = first + pick((actions - first).max(1));
            source += &match kind {
                0 => "act 1\n".to_owned(),
                1 => "act seen()\n".to_owned(),
                2 => format!("defer {{\nCALL{call}\n}}\n"),
                3 => format!("for x in [1, 2, 3] {{\nCALL{call}\n}}\n"),
                4 if number % 6 == 1 => format!("while probe {{\nCALL{call}\n}}\n"),
                5 => "defer {\nact 2\n}\n".to_owned(),
                6 => format!("if seen() {{\nCALL{call}\n}}\n"),
                _ => format!("CALL{call}\n"),
            };
        }
        source += "}\n";
    }
    if pick(2) == 0 {
        source += &format!(
            "on tick held 2s when seen() {{\nCALL{}\n}}\n",
            pick(actions)
        );
    }
    for at in 0..actions {
        let hidden = source.contains(&format!("action _a{at}()"));
        let name = if hidden { "_a" } else { "a" };
        source = source.replace(&format!("CALL{at}\n"), &format!("{name}{at}\n"));
    }
    source
}

#[test]
fn a_list_is_the_one_that_is_put_together_from_below() {
    let host = host();
    let (mut uses, mut unknown, mut deferred, mut several) = (0, 0, 0, 0);
    for number in 1..=4_000 {
        let source = made(number);
        let loaded = loaded(&source, &host);
        let forms = loaded.files();
        let reach = reach(forms, &host, &Names::new(forms));
        let lists = by_sets(&reach);
        // With no list of a group put together ahead, with the short ones and with each.
        for few in [0, 3, FEW] {
            let listed = listed(&forms[0], &reach, few);
            assert_eq!(listed, lists, "{number}, {few}\n{source}");
        }
        for (_, times, put_off) in lists.iter().flatten() {
            uses += 1;
            unknown += usize::from(times.is_none());
            deferred += usize::from(*put_off);
            several += usize::from(times.is_some_and(|times| times > 1));
        }
    }
    // The programs have what may go wrong.
    let all = [uses, unknown, deferred, several];
    assert!(all.iter().all(|&count| count > 1_000), "{all:?}");
}

/// The list as long as it may be, and one use longer.
#[test]
fn a_list_ends_at_its_bound_and_is_not_cut() {
    let host = host();
    let acts = "act 1\n".repeat(256);
    let source = |more: &str| {
        let given: String = (0..256)
            .map(|at| format!("action a{at}() {{ _all }}\n"))
            .collect();
        format!("{given}action last() {{{more}}}\naction _all() {{\n{acts}}}\n")
    };
    let long = loaded(&source(""), &host);
    assert_eq!(long.effects(&host).expect("a list").len(), LISTED);
    let past = loaded(&source(" act 2 "), &host);
    let found = past.effects(&host).expect_err("no list");
    assert_eq!((found.start.line, found.start.column), (257, 8));
    assert_eq!((found.end.line, found.end.column), (257, 12));
    assert_eq!(found.code, crate::Code::Limit);
}

/// Actions that are not listed may reach far more than the file may do. What each of
/// them does is not put together: here that would be 200,000,000 uses, and then
/// 100,000,000.
#[test]
fn what_is_not_listed_is_not_put_together() {
    let host = host();
    let of = 20_000;
    let mut chain = String::from("action go() { _a0 }\n");
    for at in 0..of {
        let next = if at + 1 < of {
            format!("_a{}\n", at + 1)
        } else {
            String::new()
        };
        chain += &format!("action _a{at}() {{\nact 1\n{next}}}\n");
    }
    let chain = loaded(&chain, &host);
    assert_eq!(chain.effects(&host).expect("a list").len(), of);
    let mut fan = String::from("action go() {\n");
    for at in 0..10_000 {
        fan += &format!("_b{at}\n");
    }
    fan += &format!("}}\naction _all() {{\n{}}}\n", "act 1\n".repeat(10_000));
    for at in 0..10_000 {
        fan += &format!("action _b{at}() {{ _all }}\n");
    }
    let fan = loaded(&fan, &host);
    let list = fan.effects(&host).expect("a list");
    assert_eq!(list.len(), 10_000);
    assert!(list.iter().all(|effect| effect.times == Some(10_000)));
}
