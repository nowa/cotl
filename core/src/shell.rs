//! A command that hands a shell its code (RFC 0018, "A text for a shell with a value
//! inside it").
//!
//! The checker asks this of a `command` that a file of cotl writes. A host asks it
//! of a command that a file of its own writes with values inside, as cotty does for
//! the placeholders of its settings file, so that both are judged by one rule.

/// The programs that read the text after `-c` as code.
const SHELLS: [&str; 5] = ["sh", "bash", "zsh", "dash", "fish"];

/// A command for a shell with code after `-c`, by its elements as they are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellCode<'a> {
    /// The program as it is written, with whatever folders stand before its name.
    pub program: &'a str,
    /// Its name: `sh`, `bash`, `zsh`, `dash` or `fish`.
    pub shell: &'a str,
    /// The option that `c` stands in: `-c`, or several letters as `-ec`.
    pub option: &'a str,
    /// Which element is the code: the first after that option that is no option.
    pub code: usize,
}

/// Whether a command hands a shell its code, and which element the code is. Each
/// element is given as its text where it is written as a plain text, and as nothing
/// where it is anything else: a text with values inside, a name, a number.
///
/// What the code is, plain or with values, is the asker's to look at.
pub fn shell_code<'a>(written: &[Option<&'a str>]) -> Option<ShellCode<'a>> {
    let program = (*written.first()?)?;
    // The program by its name, with whatever folders stand before it.
    let shell = program.rsplit('/').next().unwrap_or(program);
    if !SHELLS.contains(&shell) {
        return None;
    }
    // `-c`, alone or among the letters of one option, as in `-ec`: the code is the
    // first element after it that is no option.
    let is_c = |element: &Option<&str>| {
        element.is_some_and(|text| {
            let letters = text.strip_prefix('-').unwrap_or("");
            !letters.starts_with('-') && letters.contains('c')
        })
    };
    let at = written.iter().position(is_c)?;
    let option = written[at]?;
    let is_option = |element: &Option<&str>| element.is_some_and(|text| text.starts_with('-'));
    let after = written[at + 1..]
        .iter()
        .position(|element| !is_option(element))?;
    Some(ShellCode {
        program,
        shell,
        option,
        code: at + 1 + after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_of_a_shell_is_the_first_element_after_its_option() {
        let code = |written: &[Option<&str>]| shell_code(written).map(|found| found.code);
        assert_eq!(code(&[Some("sh"), Some("-c"), None]), Some(2));
        assert_eq!(
            code(&[Some("/bin/bash"), Some("-ec"), Some("-x"), None]),
            Some(3)
        );
        assert_eq!(code(&[Some("sh"), Some("-c"), Some("echo"), None]), Some(2));
        let found = shell_code(&[Some("/usr/bin/zsh"), Some("-lc"), None]).unwrap();
        assert_eq!(
            (found.program, found.shell, found.option),
            ("/usr/bin/zsh", "zsh", "-lc")
        );
        // No shell, no `-c`, an option of two dashes, nothing after the option, a
        // program that is no plain text.
        assert_eq!(code(&[Some("env"), Some("sh"), Some("-c"), None]), None);
        assert_eq!(code(&[Some("sh"), None]), None);
        assert_eq!(code(&[Some("sh"), Some("--color"), None]), None);
        assert_eq!(code(&[Some("sh"), Some("-c")]), None);
        assert_eq!(code(&[None, Some("-c"), None]), None);
        assert_eq!(code(&[]), None);
    }
}
