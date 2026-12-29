//! The hash tables of this crate.
//!
//! A table of the standard library draws the keys of its hashes at random, so that no one
//! can write names that all fall in one place of it. The builds of the fuzzer
//! and of the performance counts (`bench/`) fix them, both with `--cfg fuzzing`: the same
//! input then goes the same way through each table, reaches the same code and takes the
//! same number of instructions each time. So the crate names its tables by these two, and
//! `clippy.toml` beside `Cargo.toml` refuses the names of the standard library.

/// The keys that the hashes of a table are made with.
#[cfg(not(fuzzing))]
pub(crate) type Keys = std::hash::RandomState;
#[cfg(fuzzing)]
pub(crate) type Keys = std::hash::BuildHasherDefault<std::collections::hash_map::DefaultHasher>;

/// A table from keys to values.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that names the table of the standard library, with the keys of the build"
)]
pub(crate) type HashMap<K, V> = std::collections::HashMap<K, V, Keys>;

/// A set of values.
#[expect(
    clippy::disallowed_types,
    reason = "this is the one place that names the set of the standard library, with the keys of the build"
)]
pub(crate) type HashSet<T> = std::collections::HashSet<T, Keys>;

/// A table by hashes that were made with the keys of the build already, and are not hashed
/// once more.
#[expect(
    clippy::disallowed_types,
    reason = "its hasher gives back a hash that was made with the keys of the build, so the fuzzer's build fixes this table too"
)]
pub(crate) type Hashed<V> =
    std::collections::HashMap<u64, V, std::hash::BuildHasherDefault<crate::value::Kept>>;
