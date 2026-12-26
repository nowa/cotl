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

/// The things with a way from one to another, each known by its number.
pub(crate) struct Classes {
    /// The class of each thing.
    pub(crate) of: Vec<u32>,
    /// The things of each class, in no order.
    members: Vec<Vec<u32>>,
    /// Where each thing stands among those of its class.
    place: Vec<u32>,
}

/// The things that have a way into a class, by their own class and by the ways.
struct Met {
    class: u32,
    /// The part of the ways that are of this thing.
    ways: std::ops::Range<usize>,
    thing: u32,
}

impl Classes {
    /// The classes of the things that `first` puts into classes, from 0 and with none
    /// left out, by what is said of each alone. `into` has for each thing those that come
    /// from it, each with the number of the way. Two things of one class of `first` come
    /// from as many things by each way.
    pub(crate) fn new(first: Vec<u32>, into: &[Vec<(u32, u32)>]) -> Self {
        let count = first.iter().max().map_or(0, |most| *most as usize + 1);
        let mut classes = Self {
            members: vec![Vec::new(); count],
            place: vec![0; first.len()],
            of: first,
        };
        for thing in 0..classes.of.len() {
            let class = &mut classes.members[classes.of[thing] as usize];
            classes.place[thing] = class.len() as u32;
            class.push(thing as u32);
        }
        // The classes by which the others are still to be split.
        let mut left: Vec<u32> = (0..count as u32).collect();
        let mut is_left = vec![true; count];
        while let Some(by) = left.pop() {
            is_left[by as usize] = false;
            let mut ways: Vec<(u32, u32)> = classes.members[by as usize]
                .iter()
                .flat_map(|thing| {
                    into[*thing as usize]
                        .iter()
                        .map(|(way, from)| (*from, *way))
                })
                .collect();
            ways.sort_unstable();
            classes.split(&ways, &mut left, &mut is_left);
        }
        classes
    }

    /// Splits each class by the ways of its things into one class: `ways` has them in the
    /// order of the things.
    fn split(&mut self, ways: &[(u32, u32)], left: &mut Vec<u32>, is_left: &mut Vec<bool>) {
        let mut met: Vec<Met> = Vec::new();
        for (at, (thing, _)) in ways.iter().enumerate() {
            match met.last_mut() {
                Some(last) if last.thing == *thing => last.ways.end = at + 1,
                _ => met.push(Met {
                    class: self.of[*thing as usize],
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
            let rest = self.members[class as usize].len() - of_class.len();
            let moved = usize::from(rest == 0);
            let mut sizes = vec![(if rest == 0 { parts[0].len() } else { rest }, class)];
            for part in &parts[moved..] {
                let new = self.members.len() as u32;
                self.members.push(Vec::with_capacity(part.len()));
                is_left.push(false);
                for one in *part {
                    self.move_to(one.thing, new);
                }
                sizes.push((part.len(), new));
            }
            // Where the class was looked at, the largest part says nothing that the class
            // and the other parts do not. Where it still will be, every part is.
            if !is_left[class as usize] {
                let largest = (0..sizes.len()).max_by_key(|at| sizes[*at].0);
                sizes.remove(largest.unwrap_or(0));
            }
            for (_, part) in sizes {
                if !std::mem::replace(&mut is_left[part as usize], true) {
                    left.push(part);
                }
            }
        }
    }

    fn move_to(&mut self, thing: u32, new: u32) {
        let class = &mut self.members[self.of[thing as usize] as usize];
        let at = self.place[thing as usize] as usize;
        class.swap_remove(at);
        if let Some(other) = class.get(at) {
            self.place[*other as usize] = at as u32;
        }
        let new_members = &mut self.members[new as usize];
        self.place[thing as usize] = new_members.len() as u32;
        self.of[thing as usize] = new;
        new_members.push(thing);
    }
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
                into[*to as usize].push((*way, thing as u32));
            }
        }
        let classes = Classes::new(first.clone(), &into);
        for (thing, class) in classes.of.iter().enumerate() {
            let at = classes.place[thing] as usize;
            assert_eq!(classes.members[*class as usize][at], thing as u32);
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
        let into: Vec<Vec<(u32, u32)>> = (0..count)
            .map(|thing| (thing > 0).then(|| (0, thing - 1)).into_iter().collect())
            .collect();
        let mut first = vec![0; count as usize];
        first[count as usize - 1] = 1;
        let classes = Classes::new(first, &into);
        assert_eq!(classes.members.len(), count as usize);
    }
}
