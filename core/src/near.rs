//! The names that are nearest to one that was not found, for a host that tells its own.

use crate::host::nearest_within;
use crate::names::NEAR_WORK;

/// Finds the names that are nearest to one that was not found, with the judgment that the
/// checker has for the names of a file.
///
/// It has a bound: holding a name against many others is work, and a text that somebody
/// sends may have many names that are nothing. One of these does as much as the checker
/// does for one file. Past that it finds none, and what is told is told without them. So a
/// host that reads many texts at once has one for all of them, which [`crate::load_with`]
/// takes too.
///
/// ```
/// let mut nearest = cotl_core::Nearest::new();
/// assert_eq!(nearest.to("colour", ["color", "size"]), ["color"]);
/// ```
#[derive(Clone, Debug)]
pub struct Nearest {
    left: u64,
}

impl Default for Nearest {
    fn default() -> Self {
        Self::new()
    }
}

impl Nearest {
    /// One that has all of its work before it.
    #[must_use]
    pub const fn new() -> Self {
        Self { left: NEAR_WORK }
    }

    /// The names that are nearest to this one, the nearest first: three at most, and none
    /// that is far from it. A name that ends with `.*`, as `var.*`, is a family of facts,
    /// and stands for each name that begins so.
    pub fn to<'n>(
        &mut self,
        wanted: &str,
        names: impl IntoIterator<Item = &'n str>,
    ) -> Vec<String> {
        nearest_within(wanted, names.into_iter(), &mut self.left)
    }

    /// The work that is left, for a reader that spends of it.
    pub(crate) const fn left(&mut self) -> &mut u64 {
        &mut self.left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_work_of_one_is_bounded_whatever_it_is_asked() {
        let names: Vec<String> = (0..4_000).map(|at| format!("name_{at:04}")).collect();
        let mut nearest = Nearest::new();
        let mut asked = 0;
        while !nearest
            .to("nmae_0001", names.iter().map(String::as_str))
            .is_empty()
        {
            asked += 1;
            assert!(asked < 10_000, "it has no bound");
        }
        assert!(asked > 10, "{asked}");
        assert_eq!(*nearest.left(), 0);
        assert!(nearest.to("colour", ["color"]).is_empty());
        assert_eq!(Nearest::new().to("colour", ["color"]), ["color"]);
        assert_eq!(Nearest::default().to("vars.file", ["var.*"]), ["var.file"]);
    }
}
