//! Writes files that are made from the grammar into a folder: what the grammars for
//! editors are given to read (`cotl/editors/check.py`).
//!
//! ```text
//! cargo run -p cotl-made --example files -- COUNT FOLDER
//! ```
//!
//! For each number below COUNT it writes four files: one of values, and three of
//! steps, of each kind that a file of steps may hold. The same number gives the same
//! files every time.

use std::path::Path;
use std::process::ExitCode;

use cotl_made::{steps, values};

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [count, folder] = words.as_slice() else {
        eprintln!("usage: files COUNT FOLDER");
        return ExitCode::from(2);
    };
    let Ok(count) = count.parse::<u64>() else {
        eprintln!("files: `{count}` is no count");
        return ExitCode::from(2);
    };
    let folder = Path::new(folder);
    for number in 0..count {
        let made = [
            ("values", values::file_of(number)),
            ("sure", steps::file_of(number, steps::Holds::Sure)),
            ("failing", steps::file_of(number, steps::Holds::Failing)),
            ("any", steps::file_of(number, steps::Holds::Any)),
        ];
        for (kind, text) in made {
            let path = folder.join(format!("{kind}-{number}.cotl"));
            if let Err(error) = std::fs::write(&path, text) {
                eprintln!("files: {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}
