//! Puts the elements of a list in order, for the parts of the language that read and
//! check a file.
//!
//! The sort of the standard library is made anew for each kind of element, at 2 to
//! 6 KB each, and a module for the web fetches them all. Here one sort puts the numbers
//! of the elements in order, for every kind of element, and the elements are then moved
//! once. It is stable: elements that are equal stay in the order in which they stood.
//! The sorts that a program asks for (`sort`, `unique`) are not among them.

use std::cmp::Ordering;

/// Where each element of the ordered list stands now. The numbers are merged run by run,
/// from the bottom up, so the work is that of a merge sort in the worst case too.
#[inline(never)]
fn places(count: usize, compare: &mut dyn FnMut(usize, usize) -> Ordering) -> Vec<usize> {
    let mut all: Vec<usize> = (0..count).collect();
    let mut merged = all.clone();
    let mut width = 1;
    while width < count {
        for from in (0..count).step_by(2 * width) {
            let half = (from + width).min(count);
            let end = (half + width).min(count);
            let (mut left, mut right) = (from, half);
            for place in &mut merged[from..end] {
                // Of two that are equal the left one is first.
                let is_left = right == end
                    || (left < half && compare(all[left], all[right]) != Ordering::Greater);
                let next = if is_left { &mut left } else { &mut right };
                *place = all[*next];
                *next += 1;
            }
        }
        std::mem::swap(&mut all, &mut merged);
        width *= 2;
    }
    all
}

/// Orders a list by a comparison of two elements. One that is in order already, as most
/// are, takes a comparison an element and no memory.
pub fn by<T>(items: &mut [T], mut compare: impl FnMut(&T, &T) -> Ordering) {
    if (1..items.len()).all(|at| compare(&items[at - 1], &items[at]) != Ordering::Greater) {
        return;
    }
    let mut places = places(items.len(), &mut |a, b| compare(&items[a], &items[b]));
    // Each element goes to its place along the circle that it is in, and so is moved
    // once: a place that is done says itself.
    for start in 0..places.len() {
        let mut at = start;
        loop {
            let from = std::mem::replace(&mut places[at], at);
            if from == start {
                break;
            }
            items.swap(at, from);
            at = from;
        }
    }
}

/// Orders a list by a key of each element.
pub fn by_key<T, K: Ord>(items: &mut [T], mut key: impl FnMut(&T) -> K) {
    by(items, |a, b| key(a).cmp(&key(b)));
}

/// Orders a list by its elements.
pub fn all<T: Ord>(items: &mut [T]) {
    by(items, T::cmp);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lists of every length to 70 with few different keys are ordered as the standard
    /// library orders them, and those with the same key stay as they stood.
    #[test]
    fn a_list_is_ordered_as_the_standard_library_orders_it() {
        let mut state = 1u64;
        let mut next = |below: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 33) % below
        };
        for length in 0..70 {
            for keys in [1, 2, 5, 1000] {
                let list: Vec<(u64, usize)> = (0..length).map(|at| (next(keys), at)).collect();
                let (mut ours, mut theirs) = (list.clone(), list.clone());
                by_key(&mut ours, |(key, _)| *key);
                theirs.sort_by_key(|(key, _)| *key);
                assert_eq!(ours, theirs, "{list:?}");
                by(&mut ours, |(a, _), (b, _)| b.cmp(a));
                theirs.sort_by(|(a, _), (b, _)| b.cmp(a));
                assert_eq!(ours, theirs, "{list:?}, the other way round");
                all(&mut ours);
                theirs.sort();
                assert_eq!(ours, theirs, "{list:?}, by both");
            }
        }
    }

    /// No list needs more comparisons than a merge sort makes, and one that is in order
    /// needs one an element.
    #[test]
    fn the_work_is_bounded_for_every_list() {
        let count = 1 << 12;
        let shapes: [&dyn Fn(usize) -> usize; 6] = [
            &|at| at,
            &|at| count - at,
            &|at| (at + 1) % count,
            &|at| (at + count - 1) % count,
            &|at| at % 2 * count + at,
            &|at| (at * 2654435761) % count,
        ];
        for (number, shape) in shapes.iter().enumerate() {
            let mut list: Vec<usize> = (0..count).map(shape).collect();
            let mut compared = 0;
            by(&mut list, |a, b| {
                compared += 1;
                a.cmp(b)
            });
            assert!(list.is_sorted(), "shape {number}");
            let most = if number == 0 { count } else { count * 13 };
            assert!(compared <= most, "shape {number}: {compared}");
        }
    }
}
