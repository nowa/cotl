//! The command line.

use std::ffi::OsString;
use std::net::SocketAddr;
use std::time::Duration;

/// What `--help` prints.
pub(crate) const HELP: &str = "\
Usage: cotl serve RULES… -- cotl-http-server [OPTION …] ADDRESS:PORT
       cotl-http-server --pack

Takes requests of HTTP/1.1 at the address, as 127.0.0.1:8080 or [::1]:8080, and hands each
to the rules of `cotl serve`, which answer it. With the port 0 the system picks one. It
speaks no TLS: what is open to others stands behind a reverse proxy.

  --pack                   Prints the pack, which the rules name in their first line:
                           place serve pack \"http_server.json\"
  --max-head SIZE          The first line and the headers of a request (32KiB)
  --max-body SIZE          The body of a request (8MiB)
  --max-held SIZE          All bodies and answers that are held at a time (256MiB)
  --max-connections N      Connections that are open at a time (1000)
  --head-within TIME       For the head of a request to come (10s)
  --body-within TIME       For its body to come (60s)
  --answer-within TIME     For the rules to answer (30s)
  --write-within TIME      For the client to take some of the answer (60s)
  --idle TIME              Between two requests on a connection (75s)
  --share-port             Several of these programs share the port (Linux and FreeBSD)
  --help, --version

A SIZE is a number of bytes, or ends in KiB or MiB. A TIME is as in a file of cotl: 30s.
";

/// What the command line asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Serve(Options),
    Pack,
    Help,
    Version,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Options {
    pub(crate) address: SocketAddr,
    pub(crate) shares_port: bool,
    pub(crate) max_head: usize,
    pub(crate) max_body: usize,
    pub(crate) max_held: usize,
    pub(crate) max_connections: usize,
    pub(crate) head_within: Duration,
    pub(crate) body_within: Duration,
    pub(crate) answer_within: Duration,
    pub(crate) write_within: Duration,
    pub(crate) idle: Duration,
}

impl Options {
    fn new(address: SocketAddr) -> Self {
        Self {
            address,
            shares_port: false,
            max_head: 32 << 10,
            max_body: 8 << 20,
            max_held: 256 << 20,
            max_connections: 1000,
            head_within: Duration::from_secs(10),
            body_within: Duration::from_secs(60),
            answer_within: Duration::from_secs(30),
            write_within: Duration::from_secs(60),
            idle: Duration::from_secs(75),
        }
    }
}

/// Reads the arguments behind the name of the program.
///
/// The error is a sentence for whoever wrote them.
pub(crate) fn read(args: impl Iterator<Item = OsString>) -> Result<Asked, String> {
    let mut options = Options::new(SocketAddr::from(([0; 4], 0)));
    let mut address = None;
    let mut args = args.map(|arg| {
        arg.into_string()
            .map_err(|arg| format!("{arg:?} is not UTF-8"))
    });
    while let Some(arg) = args.next().transpose()? {
        let Some(option) = arg.strip_prefix("--") else {
            if arg.starts_with('-') {
                return Err(format!("there is no option {arg:?}"));
            }
            let read: SocketAddr = arg.parse().map_err(|_| {
                format!("{arg:?} is no address: it is an IP address and a port, as 127.0.0.1:8080 or [::1]:8080")
            })?;
            if address.replace(read).is_some() {
                return Err("it takes one address".to_owned());
            }
            continue;
        };
        let (name, mut value) = match option.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (option, None),
        };
        match (name, &value) {
            ("help", None) => return Ok(Asked::Help),
            ("version", None) => return Ok(Asked::Version),
            ("pack", None) => return Ok(Asked::Pack),
            ("share-port", None) => {
                options.shares_port = true;
                continue;
            }
            _ => {}
        }
        let mut value = |what: &str| {
            let value = match value.take() {
                Some(value) => Some(value),
                None => args.next().transpose()?,
            };
            value.ok_or_else(|| format!("--{name} takes {what}"))
        };
        let size = match name {
            "max-head" => Some(&mut options.max_head),
            "max-body" => Some(&mut options.max_body),
            "max-held" => Some(&mut options.max_held),
            _ => None,
        };
        if let Some(size) = size {
            let given = value("a size, as 64KiB")?;
            *size = read_size(&given)
                .ok_or_else(|| format!("--{name} takes a size, as 64KiB, and not {given:?}"))?;
            continue;
        }
        let time = match name {
            "head-within" => Some(&mut options.head_within),
            "body-within" => Some(&mut options.body_within),
            "answer-within" => Some(&mut options.answer_within),
            "write-within" => Some(&mut options.write_within),
            "idle" => Some(&mut options.idle),
            _ => None,
        };
        if let Some(time) = time {
            let given = value("a time, as 30s")?;
            *time = read_time(&given)
                .ok_or_else(|| format!("--{name} takes a time, as 30s, and not {given:?}"))?;
            continue;
        }
        if name != "max-connections" {
            return Err(format!("there is no option --{name}"));
        }
        let given = value("a number, as 1000")?;
        options.max_connections = match read_number(&given) {
            Some(number) if number > 0 => number,
            _ => {
                return Err(format!(
                    "--{name} takes a number from 1 on, and not {given:?}"
                ));
            }
        };
    }
    options.address =
        address.ok_or("it takes an address and a port, as 127.0.0.1:8080: see --help")?;
    Ok(Asked::Serve(options))
}

fn read_number(written: &str) -> Option<usize> {
    let has_digits = !written.is_empty() && written.bytes().all(|byte| byte.is_ascii_digit());
    has_digits.then(|| written.parse().ok()).flatten()
}

fn read_size(written: &str) -> Option<usize> {
    for (unit, size) in [("KiB", 1 << 10), ("MiB", 1 << 20)] {
        if let Some(number) = written.strip_suffix(unit) {
            return read_number(number)?.checked_mul(size);
        }
    }
    read_number(written)
}

/// A duration as the language writes one, which is more than nothing and at most a year.
fn read_time(written: &str) -> Option<Duration> {
    let split = written.find(|letter: char| letter.is_ascii_alphabetic())?;
    let (number, unit) = written.split_at(split);
    let seconds = match unit {
        "ms" => 0.001,
        "s" => 1.0,
        "m" => 60.0,
        "h" => 3600.0,
        "d" => 86_400.0,
        _ => return None,
    };
    let (whole, part) = number.split_once('.').unwrap_or((number, "0"));
    let has_digits =
        |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if !has_digits(whole) || !has_digits(part) {
        return None;
    }
    let seconds = number.parse::<f64>().ok()? * seconds;
    (0.001..=366.0 * 86_400.0)
        .contains(&seconds)
        .then(|| Duration::from_secs_f64(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(args: &[&str]) -> Result<Asked, String> {
        read(args.iter().map(OsString::from))
    }

    fn options(args: &[&str]) -> Options {
        match asked(args) {
            Ok(Asked::Serve(options)) => options,
            other => panic!("{args:?}: {other:?}"),
        }
    }

    #[test]
    fn each_bound_has_its_option() {
        let usual = options(&["127.0.0.1:8080"]);
        assert_eq!(usual, Options::new(([127, 0, 0, 1], 8080).into()));
        let all = options(&[
            "--share-port",
            "--max-head",
            "64KiB",
            "--max-body=1MiB",
            "[::1]:0",
            "--max-held",
            "5",
            "--max-connections",
            "7",
            "--head-within",
            "1s",
            "--body-within",
            "1.5m",
            "--answer-within=250ms",
            "--write-within",
            "1h",
            "--idle",
            "1d",
        ]);
        let wanted = Options {
            address: "[::1]:0".parse().expect("an address"),
            shares_port: true,
            max_head: 65_536,
            max_body: 1_048_576,
            max_held: 5,
            max_connections: 7,
            head_within: Duration::from_secs(1),
            body_within: Duration::from_secs(90),
            answer_within: Duration::from_millis(250),
            write_within: Duration::from_secs(3600),
            idle: Duration::from_secs(86_400),
        };
        assert_eq!(all, wanted);
        for (arg, wanted) in [
            ("--help", Asked::Help),
            ("--version", Asked::Version),
            ("--pack", Asked::Pack),
        ] {
            assert_eq!(asked(&[arg]), Ok(wanted));
        }
    }

    #[test]
    fn the_help_says_each_bound_that_holds_without_an_option() {
        let usual = Options::new(([127, 0, 0, 1], 1).into());
        for (name, wanted) in [
            ("max-head", usual.max_head),
            ("max-body", usual.max_body),
            ("max-held", usual.max_held),
            ("max-connections", usual.max_connections),
        ] {
            assert_eq!(read_size(said(name)), Some(wanted), "{name}");
        }
        for (name, wanted) in [
            ("head-within", usual.head_within),
            ("body-within", usual.body_within),
            ("answer-within", usual.answer_within),
            ("write-within", usual.write_within),
            ("idle", usual.idle),
        ] {
            assert_eq!(read_time(said(name)), Some(wanted), "{name}");
        }
    }

    /// What the line of an option has between its last brackets.
    fn said(option: &str) -> &'static str {
        let begins = format!("  --{option} ");
        let line = HELP.lines().find(|line| line.starts_with(&begins));
        let (_, said) = line.expect("its line").rsplit_once('(').expect("a bracket");
        said.strip_suffix(')').expect("its end")
    }

    #[test]
    fn what_is_no_command_line_is_told() {
        for (args, said) in [
            (&[][..], "it takes an address and a port"),
            (&["8080"], "\"8080\" is no address"),
            (&["localhost:8080"], "\"localhost:8080\" is no address"),
            (&["127.0.0.1"], "is no address"),
            (&["127.0.0.1:1", "127.0.0.1:2"], "it takes one address"),
            (&["-p"], "there is no option \"-p\""),
            (&["--port", "1"], "there is no option --port"),
            (&["--share-port=1"], "there is no option --share-port"),
            (&["--max-body"], "--max-body takes a size"),
            (&["--max-body", "8MB"], "and not \"8MB\""),
            (&["--max-body", "-1"], "and not \"-1\""),
            (
                &["--max-body", "99999999999999999999"],
                "--max-body takes a size",
            ),
            (
                &["--max-body", "99999999999999MiB"],
                "--max-body takes a size",
            ),
            (&["--max-connections", "0"], "a number from 1 on"),
            (
                &["--idle", "75"],
                "--idle takes a time, as 30s, and not \"75\"",
            ),
            (&["--idle", "0s"], "--idle takes a time"),
            (&["--idle", "-1s"], "--idle takes a time"),
            (&["--idle", "1e3s"], "--idle takes a time"),
            (&["--idle", ".5s"], "--idle takes a time"),
            (&["--idle", "1."], "--idle takes a time"),
            (&["--idle", "1w"], "--idle takes a time"),
            (&["--idle", "1000d"], "--idle takes a time"),
        ] {
            let error = asked(args).expect_err("no command line");
            assert!(error.contains(said), "{args:?}: {error}");
        }
    }
}
