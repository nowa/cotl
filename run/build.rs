//! Reads the four packs of this crate and the place `run`, and writes the Rust that
//! makes them, so that a program holds them ready and reads no JSON for them at a
//! start: `cotl_core::ready` says how, and `packs()` and `host()` of this crate use
//! what is written here.

fn main() {
    cotl_core::ready::write(
        &[
            ("packs/files.json", "FILES"),
            ("packs/proc.json", "PROC"),
            ("packs/out.json", "OUT"),
            ("packs/script.json", "SCRIPT"),
        ],
        Some("place.json"),
    );
}
