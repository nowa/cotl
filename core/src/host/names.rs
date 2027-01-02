//! Where the names of a host are: those of packs that it was given, for which it makes
//! tables when it is made, and those of packs that its program was built with, for which
//! the build script made the tables (`crate::ready`).
//!
//! A host of the second kind makes a fact, an action or an event when it is asked for, and
//! all of its packs only where something goes through them. So what the packs hold costs a
//! start nothing but what the file uses of it.

use super::mounted_names;
use crate::pack::{Action, Event, Fact, Pack, Place};
use crate::ready::Built;
use crate::tables::{HashMap, HashSet};

/// Where a name is among the packs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// The number of its pack.
    pub(crate) pack: usize,
    /// Its place in the list of that pack; of packs that the program was built with, its
    /// number among those of all.
    pub(crate) at: usize,
    pub(crate) mounted: bool,
}

/// The packs of a host, and where each name is among them, so that a file is read in time
/// in proportion to its text whatever the host has.
#[derive(Clone, Debug)]
pub(super) enum Names {
    Given(Box<Given>),
    Built(&'static Built),
}

/// Packs that a host was given.
#[derive(Clone, Debug)]
pub(super) struct Given {
    packs: Vec<Pack>,
    facts: HashMap<String, Entry>,
    /// The families of facts, each under the words before its `*`.
    families: HashMap<String, Entry>,
    actions: HashMap<String, Entry>,
    events: ByLength,
    /// The first words of the names that the place mounts.
    heads: HashSet<String>,
    /// The most words that the name of a fact has.
    longest_fact: usize,
}

/// The entries of names that are few and asked for often, as those of the events, of which each
/// rule names one: in the order of their lengths, and of their texts where these are the same.
#[derive(Clone, Debug)]
struct ByLength(Vec<(String, Entry)>);

/// The order of names in a table that is looked through by halves: by their lengths, and by
/// their texts where these are the same.
pub(crate) fn by_length(one: &str, other: &str) -> std::cmp::Ordering {
    let lengths = one.len().cmp(&other.len());
    lengths.then_with(|| one.as_bytes().cmp(other.as_bytes()))
}

impl ByLength {
    fn of(entries: HashMap<String, Entry>) -> Self {
        let mut entries: Vec<_> = entries.into_iter().collect();
        entries.sort_unstable_by(|(one, _), (other, _)| by_length(one, other));
        Self(entries)
    }

    fn get(&self, name: &str) -> Option<Entry> {
        let at = self.0.binary_search_by(|(of, _)| by_length(of, name));
        Some(self.0[at.ok()?].1)
    }
}

/// The entries of all names, for the build script that writes them down.
pub(crate) struct Entries {
    pub(crate) facts: Vec<(String, Entry)>,
    pub(crate) families: Vec<(String, Entry)>,
    pub(crate) actions: Vec<(String, Entry)>,
    pub(crate) events: Vec<(String, Entry)>,
    pub(crate) heads: Vec<String>,
}

impl Given {
    /// The packs, of which it was looked at that they go with the place.
    pub(super) fn of(place: &Place, packs: Vec<Pack>) -> Self {
        let of_place = packs.iter().filter(|pack| place.packs.has(&pack.name));
        let heads = of_place
            .flat_map(|pack| mounted_names(place, pack))
            .filter_map(|name| name.split('.').next())
            .map(str::to_owned)
            .collect();
        let index = |entries: &dyn Fn(&Pack) -> Vec<&str>,
                     mounts: &dyn Fn(&Pack, usize) -> bool| {
            let named: Vec<Vec<&str>> = packs.iter().map(entries).collect();
            let mut found: HashMap<String, Entry> = HashMap::default();
            found.reserve(named.iter().map(Vec::len).sum());
            for ((pack_at, pack), names) in packs.iter().enumerate().zip(named) {
                let of_place = place.packs.has(&pack.name);
                for (at, name) in names.into_iter().enumerate() {
                    let entry = Entry {
                        pack: pack_at,
                        at,
                        mounted: of_place && mounts(pack, at),
                    };
                    // Where several packs have a name, the one that is mounted is it.
                    if entry.mounted || !found.contains_key(name) {
                        found.insert(name.to_owned(), entry);
                    }
                }
            }
            found
        };
        let facts = index(
            &|pack| pack.facts.iter().map(|fact| fact.name.as_str()).collect(),
            &|pack, at| {
                let fact = &pack.facts[at];
                place.mounts_fact(&pack.name, &fact.name, fact.stream)
            },
        );
        let actions = index(
            &|pack| {
                pack.actions
                    .iter()
                    .map(|action| action.name.as_str())
                    .collect()
            },
            &|pack, at| place.mounts(&pack.actions[at].name),
        );
        let events = index(
            &|pack| {
                pack.events
                    .iter()
                    .map(|event| event.name.as_str())
                    .collect()
            },
            &|pack, at| place.mounts_event(&pack.name, &pack.events[at].name),
        );
        let longest_fact = facts
            .keys()
            .map(|name| name.split('.').count())
            .max()
            .unwrap_or(0);
        let families = facts
            .iter()
            .filter_map(|(name, entry)| Some((name.strip_suffix(".*")?.to_owned(), *entry)))
            .collect();
        Self {
            packs,
            facts,
            families,
            actions,
            events: ByLength::of(events),
            heads,
            longest_fact,
        }
    }
}

impl Names {
    /// The entries of all names.
    pub(super) fn entries(&self) -> Entries {
        let given = match self {
            Self::Given(given) => given,
            Self::Built(built) => return built.entries(),
        };
        let of = |names: &HashMap<String, Entry>| {
            let names = names.iter();
            names.map(|(name, entry)| (name.clone(), *entry)).collect()
        };
        Entries {
            facts: of(&given.facts),
            families: of(&given.families),
            actions: of(&given.actions),
            events: given.events.0.clone(),
            heads: given.heads.iter().cloned().collect(),
        }
    }

    pub(super) fn packs(&self) -> &[Pack] {
        match self {
            Self::Given(given) => &given.packs,
            Self::Built(built) => (built.packs)(),
        }
    }

    pub(super) fn pack_name(&self, entry: Entry) -> &str {
        match self {
            Self::Given(given) => &given.packs[entry.pack].name,
            Self::Built(built) => built.pack_name(entry.pack),
        }
    }

    /// Where a fact is, by its whole name.
    pub(super) fn fact(&self, name: &str) -> Option<Entry> {
        match self {
            Self::Given(given) => given.facts.get(name).copied(),
            Self::Built(built) => built.entry(built.facts, name),
        }
    }

    /// Where a family of facts is, by the words before its `*`.
    pub(super) fn family(&self, beginning: &str) -> Option<Entry> {
        match self {
            Self::Given(given) => given.families.get(beginning).copied(),
            Self::Built(built) => built.entry(built.families, beginning),
        }
    }

    pub(super) fn has_families(&self) -> bool {
        match self {
            Self::Given(given) => !given.families.is_empty(),
            Self::Built(built) => !built.families.is_empty(),
        }
    }

    pub(super) fn action(&self, name: &str) -> Option<Entry> {
        match self {
            Self::Given(given) => given.actions.get(name).copied(),
            Self::Built(built) => built.entry(built.actions, name),
        }
    }

    pub(super) fn event(&self, name: &str) -> Option<Entry> {
        match self {
            Self::Given(given) => given.events.get(name),
            Self::Built(built) => built.entry(built.events, name),
        }
    }

    pub(super) fn fact_at(&self, entry: Entry) -> &Fact {
        match self {
            Self::Given(given) => &given.packs[entry.pack].facts[entry.at],
            Self::Built(built) => (built.fact)(entry.at),
        }
    }

    pub(super) fn action_at(&self, entry: Entry) -> &Action {
        match self {
            Self::Given(given) => &given.packs[entry.pack].actions[entry.at],
            Self::Built(built) => (built.action)(entry.at),
        }
    }

    pub(super) fn event_at(&self, entry: Entry) -> &Event {
        match self {
            Self::Given(given) => &given.packs[entry.pack].events[entry.at],
            Self::Built(built) => (built.event)(entry.at),
        }
    }

    /// Whether a word begins a name that the place mounts.
    pub(super) fn begins(&self, word: &str) -> bool {
        match self {
            Self::Given(given) => given.heads.contains(word),
            Self::Built(built) => built.entry(built.heads, word).is_some(),
        }
    }

    pub(super) fn longest_fact(&self) -> usize {
        match self {
            Self::Given(given) => given.longest_fact,
            Self::Built(built) => built.longest_fact,
        }
    }

    /// Whether the place mounts an event.
    pub(super) fn hears(&self) -> bool {
        match self {
            Self::Given(given) => given.events.0.iter().any(|(_, entry)| entry.mounted),
            Self::Built(built) => built.events.iter().any(|named| named.mounted),
        }
    }

    /// The names of the facts, of the actions and of the events that the place mounts.
    pub(super) fn mounted(&self) -> [Vec<&str>; 3] {
        match self {
            Self::Given(given) => {
                fn of(names: &HashMap<String, Entry>) -> Vec<&str> {
                    let names = names.iter().filter(|(_, entry)| entry.mounted);
                    names.map(|(name, _)| name.as_str()).collect()
                }
                let events = given.events.0.iter().filter(|(_, entry)| entry.mounted);
                [
                    of(&given.facts),
                    of(&given.actions),
                    events.map(|(name, _)| name.as_str()).collect(),
                ]
            }
            Self::Built(built) => [built.facts, built.actions, built.events].map(|table| {
                let names = table.iter().filter(|named| named.mounted);
                names.map(|named| built.name(*named)).collect()
            }),
        }
    }
}
