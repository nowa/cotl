//! The hosts that a place lets a file reach, and the addresses that are held to them (RFC
//! 0017, "Places").
//!
//! An address is read in one way alone. What two programs could read as two hosts, as a
//! `\` or a `user@` before the host, is no address here, so the host that is held to the
//! list is the one that is asked.

use std::net::Ipv6Addr;
use std::sync::Arc;

use crate::names::listed;

/// What an address is made of. [`Place::reaches`](crate::Place::reaches) gives it, so that the
/// host that is held to the `hosts` of a place is the one that is then asked: who does a request
/// takes the parts from here and reads the text no second time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Address<'a> {
    /// Its host as it is written, an IPv6 address with its brackets.
    pub host: &'a str,
    /// Its port, or the default one of its scheme.
    pub port: u16,
    /// Whether it begins with `https://`.
    pub is_secure: bool,
    /// What stands behind the host and the port, up to a `#`: nothing, or the path and what is
    /// behind a `?`.
    pub behind: &'a str,
}

impl Address<'_> {
    /// Whether its port is the one that its scheme has without one.
    #[must_use]
    pub fn has_default_port(&self) -> bool {
        self.port == default_port(self.is_secure)
    }
}

const fn default_port(is_secure: bool) -> u16 {
    if is_secure { 443 } else { 80 }
}

/// Why a text is no address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wrong {
    Scheme,
    Character,
    User,
    Nobody,
    Name,
    Six,
    Port,
}

impl Wrong {
    /// It in a sentence that goes on behind "an address …, and this one". It has nothing of the
    /// text: a key may stand there.
    pub(crate) const fn said(self) -> &'static str {
        match self {
            Self::Scheme => "does not begin with `http://` or `https://`",
            Self::Character => {
                "has a `\\`, white space, a control character or a character outside ASCII"
            }
            Self::User => "has a `user@` before its host",
            Self::Nobody => "has no host",
            Self::Name => {
                "has a host with another character than letters, digits, `-`, `.` and `_`, or with a `.` at its end"
            }
            Self::Six => "has no IPv6 address in its square brackets",
            Self::Port => "has a port that is no number from 1 to 65535",
        }
    }

    /// What helps.
    pub(crate) const fn hint(self) -> &'static str {
        match self {
            Self::Scheme => "write the whole address, as `https://example.com/a`",
            Self::Character => {
                "`url.encode` writes such a character as an address has it: `%20` is a space"
            }
            Self::User => {
                "a name and a password for the host stand in a header, and never in the address"
            }
            Self::Nobody => "the host stands behind the `//`, as in `https://example.com/a`",
            Self::Name => {
                "a name with other letters is written in ASCII, as `xn--bcher-kva.example` for `bücher.example`"
            }
            Self::Six => {
                "an IPv6 address stands there without a `%` and a zone, as in `http://[::1]:8080/`"
            }
            Self::Port => "without a port, `http` goes to 80 and `https` to 443",
        }
    }
}

/// What is known of an address, of which the beginning is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Known<'a> {
    Address(Address<'a>),
    Wrong(Wrong),
    /// What comes behind decides.
    Open,
}

const SCHEMES: [(&str, bool); 2] = [("http://", false), ("https://", true)];

/// Reads an address, of which `text` is the whole, or only the beginning.
pub(crate) fn read(text: &str, whole: bool) -> Known<'_> {
    if text
        .bytes()
        .any(|byte| !(b'!'..=b'~').contains(&byte) || byte == b'\\')
    {
        return Known::Wrong(Wrong::Character);
    }
    let begins = |scheme: &str| {
        let of = text.as_bytes().get(..scheme.len());
        of.is_some_and(|of| of.eq_ignore_ascii_case(scheme.as_bytes()))
    };
    let Some((scheme, is_secure)) = SCHEMES.into_iter().find(|(scheme, _)| begins(scheme)) else {
        let may_be = |(scheme, _): &(&str, bool)| {
            let of = scheme.as_bytes().get(..text.len());
            of.is_some_and(|of| of.eq_ignore_ascii_case(text.as_bytes()))
        };
        return match !whole && SCHEMES.iter().any(may_be) {
            true => Known::Open,
            false => Known::Wrong(Wrong::Scheme),
        };
    };
    let behind = &text[scheme.len()..];
    let end = behind.find(['/', '?', '#']);
    let of_host = &behind[..end.unwrap_or(behind.len())];
    if of_host.contains('@') {
        return Known::Wrong(Wrong::User);
    }
    if end.is_none() && !whole {
        return Known::Open;
    }
    match host_and_port(of_host) {
        Ok((host, port)) => Known::Address(Address {
            host,
            port: port.unwrap_or(default_port(is_secure)),
            is_secure,
            behind: behind[of_host.len()..].split('#').next().unwrap_or(""),
        }),
        Err(wrong) => Known::Wrong(wrong),
    }
}

/// The host, and the port where one is written.
fn host_and_port(text: &str) -> Result<(&str, Option<u16>), Wrong> {
    let (host, behind) = match text.find(']') {
        Some(end) if text.starts_with('[') => text.split_at(end + 1),
        _ if text.starts_with('[') => return Err(Wrong::Six),
        _ => text.split_at(text.find(':').unwrap_or(text.len())),
    };
    if host.is_empty() {
        return Err(Wrong::Nobody);
    }
    match host.strip_prefix('[') {
        Some(six) if six[..six.len() - 1].parse::<Ipv6Addr>().is_err() => return Err(Wrong::Six),
        Some(_) => {}
        None if !is_name(host) => return Err(Wrong::Name),
        None => {}
    }
    match behind.strip_prefix(':') {
        Some(port) => Ok((host, Some(port_of(port).ok_or(Wrong::Port)?))),
        None if behind.is_empty() => Ok((host, None)),
        // Something else behind the `]`.
        None => Err(Wrong::Six),
    }
}

fn is_name(host: &str) -> bool {
    let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_');
    host.bytes().all(fits) && !host.ends_with('.')
}

fn port_of(text: &str) -> Option<u16> {
    let port = text.parse().ok()?;
    (port > 0 && text.bytes().all(|byte| byte.is_ascii_digit())).then_some(port)
}

/// The hosts that a place names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hosts(Arc<Inside>);

#[derive(Debug, PartialEq, Eq)]
struct Inside {
    /// The name of the place, for what is said where a host is none of them.
    place: String,
    /// The entries as the place writes them.
    written: Vec<String>,
    entries: Vec<Entry>,
}

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    /// The host, or behind a `*` the end of every name that is meant, with its `.` first. In
    /// small letters.
    name: String,
    below: bool,
    port: Port,
}

#[derive(Debug, PartialEq, Eq)]
enum Port {
    Default,
    Any,
    One(u16),
}

impl Entry {
    fn read(text: &str) -> Option<Self> {
        let (host, any) = match text.strip_suffix(":*") {
            Some(host) => (host, true),
            None => (text, false),
        };
        let name = host.strip_prefix('*');
        // Behind the `*` stands a name with a dot before it.
        if name.is_some_and(|name| !name.starts_with('.') || name[1..].starts_with(['.', ':', '[']))
        {
            return None;
        }
        let (host, port) = host_and_port(name.unwrap_or(host)).ok()?;
        Some(Self {
            name: host.to_ascii_lowercase(),
            below: name.is_some(),
            port: match (port, any) {
                (Some(_), true) => return None,
                (None, true) => Port::Any,
                (Some(port), false) => Port::One(port),
                (None, false) => Port::Default,
            },
        })
    }

    fn takes(&self, address: &Address<'_>) -> bool {
        let host = address.host.as_bytes();
        let name = self.name.as_bytes();
        let is_host = match host.len().checked_sub(name.len()) {
            Some(0) if !self.below => host.eq_ignore_ascii_case(name),
            Some(before @ 1..) if self.below => host[before..].eq_ignore_ascii_case(name),
            _ => false,
        };
        is_host
            && match self.port {
                Port::Any => true,
                Port::One(port) => address.port == port,
                Port::Default => address.has_default_port(),
            }
    }
}

impl Hosts {
    /// The hosts of a place by this name. Of one that cannot be read, its number.
    pub(crate) fn read(place: &str, written: Vec<String>) -> Result<Self, usize> {
        let read = |(at, text): (usize, &String)| Entry::read(text).ok_or(at);
        let entries = written
            .iter()
            .enumerate()
            .map(read)
            .collect::<Result<_, _>>()?;
        Ok(Self(Arc::new(Inside {
            place: place.to_owned(),
            written,
            entries,
        })))
    }

    /// The entries, as the place writes them.
    pub(crate) fn written(&self) -> &[String] {
        &self.0.written
    }

    /// They as what helps one who named another.
    pub(crate) fn shown(&self) -> String {
        /// More of them than these would not be read.
        const SHOWN: usize = 20;
        let all = self.written();
        let mut shown: Vec<String> = all
            .iter()
            .take(SHOWN)
            .map(|one| format!("`{one}`"))
            .collect();
        if all.is_empty() {
            return "its `hosts` names none".to_owned();
        }
        if all.len() > SHOWN {
            shown.push(format!("{} more", all.len() - SHOWN));
        }
        format!("its `hosts` names {}", listed(&shown, "and"))
    }

    pub(crate) fn takes(&self, address: &Address<'_>) -> bool {
        self.0.entries.iter().any(|entry| entry.takes(address))
    }

    /// Why the place does not take an address. Nothing of it is said but its host.
    pub(crate) fn refusal(&self, address: &Address<'_>) -> String {
        let host = address.host;
        // A list that has the host at another port says so by the port.
        let port = match address.has_default_port() {
            true => String::new(),
            false => format!(":{}", address.port),
        };
        format!("the place `{}` does not reach `{host}{port}`", self.0.place)
    }
}

/// What is wrong with an address at a place without `hosts`, and what helps. The text is the
/// whole, or only the beginning. An address of another scheme is the matter of its pack.
pub(crate) fn mistaken(text: &str, whole: bool) -> Option<(&'static str, String)> {
    let end = text.find([':', '/', '?', '#']);
    let scheme = &text[..end.unwrap_or(text.len())];
    let is_scheme = |text: &str| {
        text.starts_with(|first: char| first.is_ascii_alphabetic())
            && (text.bytes())
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    };
    let behind = end.and_then(|end| text[end..].strip_prefix(':'));
    let Some(behind) = behind.filter(|_| is_scheme(scheme)) else {
        // More of a scheme may come.
        if !whole && end.is_none() && (text.is_empty() || is_scheme(scheme)) {
            return None;
        }
        let hint = Wrong::Scheme.hint().to_owned();
        return Some(("has no `https://` or another scheme before it", hint));
    };
    if ["http", "https"]
        .iter()
        .any(|one| scheme.eq_ignore_ascii_case(one))
    {
        // Without the `//` it is an address of a form that nothing here reads.
        return match read(text, whole) {
            Known::Wrong(wrong) if wrong != Wrong::Scheme => {
                Some((wrong.said(), wrong.hint().to_owned()))
            }
            _ => None,
        };
    }
    let digits = behind.len()
        - behind
            .trim_start_matches(|digit: char| digit.is_ascii_digit())
            .len();
    let ends = match behind[digits..].chars().next() {
        Some(next) => matches!(next, '/' | '?' | '#'),
        None => whole,
    };
    (ends && port_of(&behind[..digits]).is_some()).then(|| {
        let hint = format!(
            "write `http://{scheme}:{}` or `https://…`",
            &behind[..digits]
        );
        (
            "has a host and a port, and no `http://` or `https://` before them",
            hint,
        )
    })
}

#[cfg(test)]
mod tests;
