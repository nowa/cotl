//! The functions of `random`: what a seed draws (RFC 0017, "The language: functions").
//!
//! The way it is drawn is part of the language. A program that keeps a seed gets the same
//! again from every version, so nothing here may come to give anything else.

use super::given::Given;
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::Value;

/// The draws of a seed, one after another: those of SplitMix64.
struct Draws(u64);

impl Draws {
    fn new(seed: i64) -> Self {
        Self(seed as u64)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number below another one, which is 1 or more. Each has the same chance: the
    /// lowest draws are passed over, as many as 2^64 has beside whole rows of the numbers.
    fn below(&mut self, bound: u64) -> u64 {
        // 2^64 less `bound` has the same rest as 2^64, and 64 bits hold it.
        let passed_over = bound.wrapping_neg() % bound;
        loop {
            let draw = self.next();
            if draw >= passed_over {
                return draw % bound;
            }
        }
    }
}

pub(super) fn numbers(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (count, bound, seed) = (given.int(0)?, given.int(1)?, given.int(2)?);
    if count < 0 {
        return Err(given.fail(FailureCode::OutOfRange, "a `count` is not below 0"));
    }
    if bound < 1 {
        return Err(given.fail(
            FailureCode::OutOfRange,
            "no number from 0 is below a `bound` of less than 1",
        ));
    }
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    work.make_list(count)?;
    let mut draws = Draws::new(seed);
    // What is below an `int` is one.
    let numbers = (0..count).map(|_| Value::Int(draws.below(bound as u64) as i64));
    Ok(Value::list(numbers.collect()))
}

pub(super) fn order(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let (list, seed) = (given.list(0)?, given.int(1)?);
    work.make_list(list.len())?;
    let mut list: Vec<Value> = list.iter().cloned().collect();
    let mut draws = Draws::new(seed);
    for at in (1..list.len()).rev() {
        let other = draws.below(at as u64 + 1);
        list.swap(at, other as usize);
    }
    Ok(Value::list(list))
}
