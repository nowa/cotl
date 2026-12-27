//! Says which compiler builds the program: what is counted is of its machine code.

use std::process::Command;

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let rustc = std::env::var("RUSTC").expect("cargo names the compiler");
    let said = Command::new(rustc).arg("--version").output();
    let said = String::from_utf8(said.expect("the compiler runs").stdout).expect("a text");
    let version = said.split(' ').nth(1).expect("`rustc 1.100.1 (…)`");
    println!("cargo::rustc-env=RUSTC_VERSION={version}");
}
