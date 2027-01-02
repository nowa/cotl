//! The head of a request.

use std::fmt;

/// A request without its body, which the program sends behind the head.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The method, as `GET`.
    pub method: &'a str,
    /// What is asked for: the path and what is behind a `?`, the whole address where the
    /// request goes to a proxy, or `HOST:PORT` with `CONNECT`.
    pub target: &'a str,
    /// The host, with its port where that is not the default one of the scheme.
    pub host: &'a str,
    /// The other headers, in their order. The host and the length of the body are written
    /// without them.
    pub headers: &'a [(&'a str, &'a str)],
    /// How many bytes the body has. A request without one says nothing of a length.
    pub body: Option<u64>,
}

/// Why the head of a request is not written. With it another program could read another
/// request than the one that is meant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unfit {
    /// The method is no word.
    Method,
    /// The target is empty, or has white space, a control character or a character outside
    /// ASCII.
    Target,
    /// The host is empty or has such a character.
    Host,
    /// The name of the header with this number is none.
    Name(usize),
    /// The value of the header with this number has a control character other than a tab.
    Value(usize),
}

impl fmt::Display for Unfit {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        to.write_str(match self {
            Self::Method => "the method is no word",
            Self::Target => "the target has a character that may not stand there",
            Self::Host => "the host has a character that may not stand there",
            Self::Name(_) => "a name of a header has a character that may not stand there",
            Self::Value(_) => "a value of a header has a control character",
        })
    }
}

impl std::error::Error for Unfit {}

/// Whether a text may be the name of a header, and a method: it is not empty, and has only
/// letters, digits and ``!#$%&'*+-.^_`|~``.
#[must_use]
pub fn is_name(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(is_of_name)
}

pub(crate) const fn is_of_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(
            byte,
            b'!' | b'#'
                | b'$'
                | b'%'
                | b'&'
                | b'\''
                | b'*'
                | b'+'
                | b'-'
                | b'.'
                | b'^'
                | b'_'
                | b'`'
                | b'|'
                | b'~'
        )
}

/// Whether a text may be the value of a header: it has no control character but a tab.
#[must_use]
pub fn is_value(text: &str) -> bool {
    text.bytes()
        .all(|byte| byte == b'\t' || !byte.is_ascii_control())
}

impl Request<'_> {
    /// The head as it is sent, with the empty line at its end.
    ///
    /// # Errors
    ///
    /// What of the request may not stand in a head.
    pub fn head(&self) -> Result<Vec<u8>, Unfit> {
        let is_visible =
            |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_graphic());
        if !is_name(self.method) {
            return Err(Unfit::Method);
        }
        if !is_visible(self.target) {
            return Err(Unfit::Target);
        }
        if !is_visible(self.host) {
            return Err(Unfit::Host);
        }
        let mut head = format!(
            "{} {} HTTP/1.1\r\nhost: {}\r\n",
            self.method, self.target, self.host
        );
        for (at, (name, value)) in self.headers.iter().enumerate() {
            if !is_name(name) {
                return Err(Unfit::Name(at));
            }
            if !is_value(value) {
                return Err(Unfit::Value(at));
            }
            for part in [name, ": ", value, "\r\n"] {
                head.push_str(part);
            }
        }
        if let Some(length) = self.body {
            head.push_str(&format!("content-length: {length}\r\n"));
        }
        head.push_str("\r\n");
        Ok(head.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GET: Request<'_> = Request {
        method: "GET",
        target: "/a?b",
        host: "example.com:8080",
        headers: &[("Accept", "*/*"), ("x-note", "a\tb ü")],
        body: None,
    };

    fn head(request: Request<'_>) -> Result<String, Unfit> {
        request
            .head()
            .map(|head| String::from_utf8(head).expect("a text"))
    }

    #[test]
    fn a_head_has_the_host_first_and_the_length_last() {
        let written =
            "GET /a?b HTTP/1.1\r\nhost: example.com:8080\r\nAccept: */*\r\nx-note: a\tb ü\r\n";
        assert_eq!(head(GET), Ok(format!("{written}\r\n")));
        let sent = Request {
            body: Some(0),
            ..GET
        };
        assert_eq!(
            head(sent),
            Ok(format!("{written}content-length: 0\r\n\r\n"))
        );
    }

    /// Nothing that is given can put in another header or another request.
    #[test]
    fn what_could_be_read_as_another_request_is_not_written() {
        for bad in ["", "/a b", "/a\r\nx: y", "/a\n", "/a\0", "/ä"] {
            assert_eq!(
                head(Request { target: bad, ..GET }),
                Err(Unfit::Target),
                "{bad:?}"
            );
            assert_eq!(
                head(Request { host: bad, ..GET }),
                Err(Unfit::Host),
                "{bad:?}"
            );
        }
        for bad in ["", "GE T", "GET\r\n", "a:b", "ä", "a(b)"] {
            assert_eq!(
                head(Request { method: bad, ..GET }),
                Err(Unfit::Method),
                "{bad:?}"
            );
            let headers = [("a", "b"), (bad, "c")];
            assert_eq!(
                head(Request {
                    headers: &headers,
                    ..GET
                }),
                Err(Unfit::Name(1)),
                "{bad:?}"
            );
        }
        for bad in ["a\r\nb: c", "a\nb", "a\r", "\0", "\u{1b}[2J", "\u{7f}"] {
            let headers = [("a", bad)];
            assert_eq!(
                head(Request {
                    headers: &headers,
                    ..GET
                }),
                Err(Unfit::Value(0)),
                "{bad:?}"
            );
        }
    }
}
