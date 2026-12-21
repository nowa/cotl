//! Reads the three packs of this crate and writes the Rust that makes them, so that a
//! program holds them ready and reads no JSON for them at a start: `cotl_core::ready`
//! says how, and `packs()` of this crate is what is written here.

fn main() {
    cotl_core::ready::write(
        &[
            ("packs/clock.json", "CLOCK"),
            ("packs/env.json", "ENV"),
            ("packs/file.json", "FILE"),
        ],
        None,
    );
}
