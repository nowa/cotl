//! The program `cotl`. The tool is in the library beside it, so that a program of another
//! repository can be the tool as well.

#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    cotl::main()
}
