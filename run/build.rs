//! Reads the packs of the place `run` and the place itself, and writes the Rust that a
//! program makes its host from, so that a start reads no JSON and makes nothing of a pack
//! but what the file uses: `cotl_core::ready` says how, and `packs()` and `host()` of this
//! crate use what is written here.

fn main() {
    let read = |path: &str| {
        println!("cargo::rerun-if-changed={path}");
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    cotl_core::ready::write_host(
        &[
            (cotl_std::CLOCK, "cotl_std::CLOCK"),
            (cotl_std::ENV, "cotl_std::ENV"),
            (cotl_std::FILE, "cotl_std::FILE"),
            (&read("packs/files.json"), "FILES"),
            (&read("packs/proc.json"), "PROC"),
            (&read("packs/out.json"), "OUT"),
            (&read("packs/script.json"), "SCRIPT"),
            (&read("packs/ask.json"), "ASK"),
            (&read("packs/http.json"), "HTTP"),
        ],
        &read("place.json"),
    );
}
