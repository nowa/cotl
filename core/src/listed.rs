//! The names that a place lists. Those of a place that a build script wrote down stand in one
//! text, and a start of `cotl run` makes nothing of them that it does not need.

use std::sync::OnceLock;

/// Names in an order: of packs, or of what a place mounts of them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Listed {
    /// The names with a space between each two, where a build script wrote them down.
    built: &'static str,
    /// The names one by one: given so, or taken out of the text where somebody asks for them.
    names: OnceLock<Vec<String>>,
}

impl Listed {
    /// The names that a build script wrote down, with a space between each two.
    pub(crate) const fn built(built: &'static str) -> Self {
        Self {
            built,
            names: OnceLock::new(),
        }
    }

    /// The names one after another.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &str> {
        let (built, names) = match self.names.get() {
            Some(names) => ("", names.as_slice()),
            None => (self.built, &[][..]),
        };
        let names = names.iter().map(String::as_str);
        built.split_ascii_whitespace().chain(names)
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.iter().any(|one| one == name)
    }

    /// The names as a list that stays.
    pub(crate) fn as_slice(&self) -> &[String] {
        self.names.get_or_init(|| {
            let names = self.built.split_ascii_whitespace();
            names.map(str::to_owned).collect()
        })
    }

    /// The names, to be changed.
    pub(crate) fn names(&mut self) -> &mut Vec<String> {
        self.as_slice();
        self.names.get_mut().expect("they were made just now")
    }
}

impl From<Vec<String>> for Listed {
    fn from(names: Vec<String>) -> Self {
        Self {
            built: "",
            names: OnceLock::from(names),
        }
    }
}

/// Two are equal where they have the same names in the same order, however they are held.
impl PartialEq for Listed {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Eq for Listed {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_were_written_down_are_those_that_were_given() {
        let names = ["clock", "env", "file"].map(str::to_owned).to_vec();
        let (mut built, given) = (Listed::built("clock env file"), Listed::from(names.clone()));
        assert_eq!(built, given);
        assert!(built.has("env") && !built.has("en") && !given.has("en"));
        // To look at them takes no memory.
        assert!(built.names.get().is_none());
        assert_eq!(built.as_slice(), names);
        assert_eq!(built, given);
        built.names().push("out".to_owned());
        built.names().retain(|name| name != "env");
        assert_eq!(built.iter().collect::<Vec<_>>(), ["clock", "file", "out"]);
        assert_ne!(built, given);
        assert_eq!(Listed::built(""), Listed::from(Vec::new()));
        assert_ne!(Listed::built("clock"), Listed::built("clock env"));
    }
}
