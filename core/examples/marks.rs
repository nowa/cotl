//! Says of each file whether it is of the grammar, and what each of its marks is: what
//! the grammars for editors are held to (`editors/check.py`).
//!
//! ```text
//! cargo run -p cotl-core --example marks -- FILE…
//! ```
//!
//! With no file after it, the names of the files are read from its input, one on a
//! line. For each file it prints a line, `FILE: of the grammar` where the reader finds
//! no error in the text by the grammar alone and `FILE: not of the grammar` otherwise,
//! and under it a line for each mark: the bytes at which it begins and ends, and what
//! it is.
//!
//! A file is read at a place that mounts nothing, so a name that a host would give is
//! nothing here and has no mark. The words of the language, the types, the texts, the
//! numbers and the comments are the same at every place.

use std::io::{BufRead, BufWriter, Write};
use std::process::ExitCode;

use cotl_core::tools::marks;
use cotl_core::{Host, Place, read_text};

fn main() -> ExitCode {
    let place = r#"{"place": "run", "level": 3, "packs": []}"#;
    let host =
        Host::new(Place::from_json(place).expect("the place"), Vec::new()).expect("the host");
    let mut files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        files = std::io::stdin()
            .lock()
            .lines()
            .map_while(Result::ok)
            .collect();
    }
    let mut out = BufWriter::new(std::io::stdout().lock());
    let mut said = || -> std::io::Result<bool> {
        let mut all = true;
        for file in &files {
            let Ok(source) = std::fs::read_to_string(file) else {
                writeln!(out, "{file}: not read")?;
                all = false;
                continue;
            };
            let of_grammar = read_text(&source).iter().all(|found| !found.is_error());
            let not = if of_grammar { "" } else { "not " };
            writeln!(out, "{file}: {not}of the grammar")?;
            for mark in marks(&source, &host).marks {
                writeln!(out, "  {} {} {:?}", mark.bytes.0, mark.bytes.1, mark.what)?;
            }
        }
        out.flush()?;
        Ok(all)
    };
    match said() {
        Ok(true) => ExitCode::SUCCESS,
        // A file that is no text of UTF-8, or an output that was closed.
        Ok(false) | Err(_) => ExitCode::FAILURE,
    }
}
