//! Which things are the same, where what they come from has a part in it.
//!
//! An answer in a list is the answer of a use, and that use has sources of its own,
//! which may be answers again, and in a loop even its own (RFC 0017, "A list that was
//! approved"). So the uses are put into classes: at first by what is written of each,
//! and then a class is split as long as two in it come from things of different
//! classes. What is left together at the end is told apart by nothing.
//!
//! The work grows with the count of the steps times its logarithm, whatever way they
//! lead: once a class has been split by another, only the smaller parts of that other
//! are looked at again.

use crate::tables::HashMap;

/// A thing that is put into a class, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Thing(pub(crate) u32);

/// A class of things, by its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Class(pub(crate) u32);

/// By which way a thing comes from another one: two ways are the same where their numbers
/// are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct By(pub(crate) u32);

impl Thing {
    pub(crate) const fn at(self) -> usize {
        self.0 as usize
    }
}

impl Class {
    const fn at(self) -> usize {
        self.0 as usize
    }
}

/// The things with a way from one to another.
pub(crate) struct Classes {
    /// The class of each thing.
    pub(crate) of: Vec<Class>,
    /// The things of each class, in no order.
    members: Vec<Vec<Thing>>,
    /// Where each thing stands among those of its class.
    place: Vec<u32>,
}

/// The things that have a way into a class, by their own class and by the ways.
struct Met {
    class: Class,
    /// The part of the ways that are of this thing.
    ways: std::ops::Range<usize>,
    thing: Thing,
}

/// The classes by which the others are still to be split, each of them once.
struct Left {
    all: Vec<Class>,
    /// Of each class whether it is among them.
    has: Vec<bool>,
}

impl Left {
    fn put(&mut self, class: Class) {
        if !std::mem::replace(&mut self.has[class.at()], true) {
            self.all.push(class);
        }
    }

    fn take(&mut self) -> Option<Class> {
        let class = self.all.pop()?;
        self.has[class.at()] = false;
        Some(class)
    }
}

impl Classes {
    /// The classes of the things that `first` puts into classes, from 0 and with none
    /// left out, by what is said of each alone. `into` has for each thing those that come
    /// from it, each with the number of the way. Two things of one class of `first` come
    /// from as many things by each way.
    pub(crate) fn new(first: Vec<Class>, into: &[Vec<(By, Thing)>]) -> Self {
        debug_assert!(come_alike(&first, into));
        let count = first.iter().max().map_or(0, |most| most.at() + 1);
        let mut classes = Self {
            members: vec![Vec::new(); count],
            place: vec![0; first.len()],
            of: first,
        };
        for thing in 0..classes.of.len() {
            let class = &mut classes.members[classes.of[thing].at()];
            classes.place[thing] = class.len() as u32;
            class.push(Thing(thing as u32));
        }
        let mut left = Left {
            all: (0..count as u32).map(Class).collect(),
            has: vec![true; count],
        };
        while let Some(by) = left.take() {
            let mut ways: Vec<(Thing, By)> = classes.members[by.at()]
                .iter()
                .flat_map(|thing| into[thing.at()].iter().map(|(way, from)| (*from, *way)))
                .collect();
            ways.sort_unstable();
            classes.split(&ways, &mut left);
        }
        classes
    }

    /// Splits each class by the ways of its things into one class: `ways` has them in the
    /// order of the things.
    fn split(&mut self, ways: &[(Thing, By)], left: &mut Left) {
        let mut met: Vec<Met> = Vec::new();
        for (at, (thing, _)) in ways.iter().enumerate() {
            match met.last_mut() {
                Some(last) if last.thing == *thing => last.ways.end = at + 1,
                _ => met.push(Met {
                    class: self.of[thing.at()],
                    ways: at..at + 1,
                    thing: *thing,
                }),
            }
        }
        let numbers = |of: &Met| ways[of.ways.clone()].iter().map(|(_, way)| *way);
        met.sort_unstable_by(|a, b| {
            (a.class.cmp(&b.class)).then_with(|| numbers(a).cmp(numbers(b)))
        });
        for of_class in met.chunk_by(|a, b| a.class == b.class) {
            let class = of_class[0].class;
            let parts: Vec<&[Met]> = of_class
                .chunk_by(|a, b| numbers(a).eq(numbers(b)))
                .collect();
            // The things without a way stay, and where there is none, the first part.
            let rest = self.members[class.at()].len() - of_class.len();
            let moved = usize::from(rest == 0);
            let mut sizes = vec![(if rest == 0 { parts[0].len() } else { rest }, class)];
            for part in &parts[moved..] {
                let new = Class(self.members.len() as u32);
                self.members.push(Vec::with_capacity(part.len()));
                left.has.push(false);
                for one in *part {
                    self.move_to(one.thing, new);
                }
                sizes.push((part.len(), new));
            }
            // Where the class was looked at, the largest part says nothing that the class
            // and the other parts do not. Where it still will be, every part is.
            if !left.has[class.at()] {
                let largest = (0..sizes.len()).max_by_key(|at| sizes[*at].0);
                sizes.remove(largest.unwrap_or(0));
            }
            for (_, part) in sizes {
                left.put(part);
            }
        }
    }

    fn move_to(&mut self, thing: Thing, new: Class) {
        let class = &mut self.members[self.of[thing.at()].at()];
        let at = self.place[thing.at()] as usize;
        class.swap_remove(at);
        if let Some(other) = class.get(at) {
            self.place[other.at()] = at as u32;
        }
        let new_members = &mut self.members[new.at()];
        self.place[thing.at()] = new_members.len() as u32;
        self.of[thing.at()] = new;
        new_members.push(thing);
    }
}

/// Whether the things of each class come from as many things by each way.
fn come_alike(of: &[Class], into: &[Vec<(By, Thing)>]) -> bool {
    let mut ways: Vec<Vec<By>> = vec![Vec::new(); of.len()];
    for (way, thing) in into.iter().flatten() {
        ways[thing.at()].push(*way);
    }
    for ways in &mut ways {
        ways.sort_unstable();
    }
    let mut of_class: HashMap<Class, &[By]> = HashMap::default();
    let mut all = of.iter().zip(&ways);
    all.all(|(class, ways)| *of_class.entry(*class).or_insert(ways) == ways.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// The numbers of the things, from 0, in the order in which each is met first.
    fn numbered<T: Ord>(things: impl Iterator<Item = T>) -> Vec<u32> {
        let mut known = BTreeMap::new();
        things
            .map(|thing| {
                let next = known.len() as u32;
                *known.entry(thing).or_insert(next)
            })
            .collect()
    }

    /// The same by looking at every thing again until nothing is split any more.
    fn plain(first: &[u32], from: &[Vec<(u32, u32)>]) -> Vec<u32> {
        let mut of = first.to_vec();
        loop {
            let next = numbered((0..of.len()).map(|thing| {
                let mut ways: Vec<(u32, u32)> = from[thing]
                    .iter()
                    .map(|(way, to)| (*way, of[*to as usize]))
                    .collect();
                ways.sort_unstable();
                (of[thing], ways)
            }));
            if next.iter().max() == of.iter().max() {
                return next;
            }
            of = next;
        }
    }

    fn check(kinds: &[u32], from: &[Vec<(u32, u32)>]) {
        let first = numbered((0..kinds.len()).map(|thing| {
            let mut ways: Vec<u32> = from[thing].iter().map(|(way, _)| *way).collect();
            ways.sort_unstable();
            (kinds[thing], ways)
        }));
        let mut into = vec![Vec::new(); kinds.len()];
        for (thing, ways) in from.iter().enumerate() {
            for (way, to) in ways {
                into[*to as usize].push((By(*way), Thing(thing as u32)));
            }
        }
        let classes = Classes::new(first.iter().copied().map(Class).collect(), &into);
        for (thing, class) in classes.of.iter().enumerate() {
            let at = classes.place[thing] as usize;
            assert_eq!(classes.members[class.at()][at], Thing(thing as u32));
        }
        let of = numbered(classes.of.iter());
        assert_eq!(
            of,
            numbered(plain(&first, from).iter()),
            "{kinds:?} {from:?}"
        );
    }

    #[test]
    fn what_comes_from_other_things_is_another() {
        // Two chains of three, whose ends differ.
        check(
            &[0, 0, 1, 0, 0, 2],
            &[
                vec![(0, 1)],
                vec![(0, 2)],
                vec![],
                vec![(0, 4)],
                vec![(0, 5)],
                vec![],
            ],
        );
        // Two loops, of two and of three, which nothing tells apart.
        let loops = [
            vec![(0, 1)],
            vec![(0, 0)],
            vec![(0, 3)],
            vec![(0, 4)],
            vec![(0, 2)],
        ];
        check(&[0; 5], &loops);
        // The same thing twice is not two things.
        check(
            &[0, 0, 1, 1, 2, 3],
            &[
                vec![(0, 2), (0, 2)],
                vec![(0, 2), (0, 3)],
                vec![(1, 4)],
                vec![(1, 5)],
                vec![],
                vec![],
            ],
        );
        check(&[], &[]);
    }

    #[test]
    fn the_classes_are_those_of_a_plain_search() {
        // A generator of its own, so that a case is the same each time.
        let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
        let mut draw = |most: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 20) % most
        };
        for case in 0..4_000 {
            let things = 1 + draw(if case % 50 == 0 { 60 } else { 9 });
            let (kinds_most, ways_most) = (1 + draw(3), 1 + draw(2));
            let kinds: Vec<u32> = (0..things).map(|_| draw(kinds_most) as u32).collect();
            // As many ways for all, so that the first classes are large.
            let ways = draw(4);
            let from: Vec<Vec<(u32, u32)>> = (0..things)
                .map(|_| {
                    let count = if draw(3) == 0 { draw(4) } else { ways };
                    (0..count)
                        .map(|_| (draw(ways_most) as u32, draw(things) as u32))
                        .collect()
                })
                .collect();
            check(&kinds, &from);
        }
    }

    #[test]
    fn a_long_chain_takes_no_long_time() {
        // Of a chain each step tells one thing from the rest.
        let count = 200_000_u32;
        let into: Vec<Vec<(By, Thing)>> = (0..count)
            .map(|thing| {
                let before = (thing > 0).then(|| (By(0), Thing(thing - 1)));
                before.into_iter().collect()
            })
            .collect();
        let mut first = vec![Class(0); count as usize];
        first[count as usize - 1] = Class(1);
        let classes = Classes::new(first, &into);
        assert_eq!(classes.members.len(), count as usize);
    }
}
