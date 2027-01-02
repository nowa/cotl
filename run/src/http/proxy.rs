//! The proxy by which a request goes, as the variables of the environment name it.

use std::net::IpAddr;

use cotl_core::tools::write_base64;

use super::lookup::itself;

/// A proxy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Proxy {
    pub(super) host: String,
    pub(super) port: u16,
    /// The value of `proxy-authorization`, where a name and a password are given.
    pub(super) login: Option<String>,
}

/// The proxy of a request to this host, or the variable whose address is none. `variable`
/// gives one of the environment.
pub(super) fn proxy_of(
    is_secure: bool,
    host: &str,
    variable: impl Fn(&str) -> Option<String>,
) -> Result<Option<Proxy>, &'static str> {
    // One that is empty is as one that is not set.
    let given = |name: &'static str| {
        let value = variable(name).filter(|value| !value.is_empty())?;
        Some((name, value))
    };
    let named = match is_secure {
        // `HTTP_PROXY` of a program that a web server starts is what the other side wrote.
        false => given("http_proxy"),
        true => given("https_proxy").or_else(|| given("HTTPS_PROXY")),
    };
    let Some((name, address)) = named else {
        return Ok(None);
    };
    let without = given("no_proxy").or_else(|| given("NO_PROXY"));
    if is_this_machine(host) || without.is_some_and(|(_, list)| is_listed(host, &list)) {
        return Ok(None);
    }
    read(&address).map(Some).ok_or(name)
}

fn is_this_machine(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || match itself(host) {
            Some(IpAddr::V4(four)) => four.is_loopback(),
            Some(IpAddr::V6(six)) => six.is_loopback(),
            None => false,
        }
}

/// Whether `no_proxy` names the host.
fn is_listed(host: &str, list: &str) -> bool {
    let address = itself(host);
    list.split(',').map(str::trim).any(|entry| {
        if entry == "*" {
            return true;
        }
        if let Some(address) = address {
            return itself(entry) == Some(address) || is_in_range(address, entry);
        }
        let name = entry.strip_prefix('.').unwrap_or(entry).as_bytes();
        let host = host.as_bytes();
        // The name itself, or one below it.
        !name.is_empty()
            && host.len().checked_sub(name.len()).is_some_and(|before| {
                host[before..].eq_ignore_ascii_case(name)
                    && (before == 0 || host[before - 1] == b'.')
            })
    })
}

/// Whether an address is in a range as `10.0.0.0/8`.
fn is_in_range(address: IpAddr, range: &str) -> bool {
    let Some((first, bits)) = range.split_once('/') else {
        return false;
    };
    let (Some(first), Ok(bits)) = (itself(first), bits.parse::<u32>()) else {
        return false;
    };
    let same = |one: u128, other: u128, width: u32| {
        // The bits behind the range do not count.
        bits <= width && (bits == 0 || (one ^ other) >> (width - bits) == 0)
    };
    match (address, first) {
        (IpAddr::V4(one), IpAddr::V4(other)) => {
            same(one.to_bits().into(), other.to_bits().into(), 32)
        }
        (IpAddr::V6(one), IpAddr::V6(other)) => same(one.to_bits(), other.to_bits(), 128),
        _ => false,
    }
}

/// `http://[USER:PASSWORD@]HOST[:PORT]`, and a `/` at its end, which changes nothing.
fn read(address: &str) -> Option<Proxy> {
    let scheme = address.get(..7)?;
    let behind = &address[7..];
    if !scheme.eq_ignore_ascii_case("http://") {
        return None;
    }
    let behind = behind.strip_suffix('/').unwrap_or(behind);
    // A password may hold an `@`, and a host never does.
    let (login, host) = match behind.rsplit_once('@') {
        Some((login, host)) => (Some(login), host),
        None => (None, behind),
    };
    let (host, port) = match host.rfind(':') {
        Some(colon) if !host[colon..].contains(']') => {
            let port = &host[colon + 1..];
            let is_number = port.bytes().all(|digit| digit.is_ascii_digit());
            (
                &host[..colon],
                port.parse().ok().filter(|port| is_number && *port > 0)?,
            )
        }
        _ => (host, 80),
    };
    let is_name = |host: &str| {
        let fits = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_');
        !host.is_empty() && host.bytes().all(fits)
    };
    if !is_name(host) && itself(host).is_none() {
        return None;
    }
    let login = match login {
        Some(login) => {
            let mut written = "Basic ".to_owned();
            write_base64(&decoded(login)?, &mut written);
            Some(written)
        }
        None => None,
    };
    Some(Proxy {
        host: host.to_ascii_lowercase(),
        port,
        login,
    })
}

/// A text with each `%` and its two digits as the byte that they mean.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut left = text.as_bytes();
    while let Some((byte, behind)) = left.split_first() {
        left = behind;
        if *byte != b'%' {
            bytes.push(*byte);
            continue;
        }
        let (digits, behind) = behind.split_at_checked(2)?;
        left = behind;
        let digit = |at: usize| char::from(digits[at]).to_digit(16);
        bytes.push(u8::try_from(digit(0)? * 16 + digit(1)?).ok()?);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The proxy as `HOST PORT LOGIN`, or `-` for none.
    fn of(address: &str, variables: &[(&str, &str)]) -> Result<String, &'static str> {
        let (is_secure, host) = match address.strip_prefix("https://") {
            Some(host) => (true, host),
            None => (false, address.strip_prefix("http://").expect("an address")),
        };
        let variable = |name: &str| {
            let found = variables.iter().find(|(given, _)| *given == name);
            found.map(|(_, value)| (*value).to_owned())
        };
        Ok(match proxy_of(is_secure, host, variable)? {
            Some(Proxy { host, port, login }) => match login {
                Some(login) => format!("{host} {port} {login}"),
                None => format!("{host} {port}"),
            },
            None => "-".to_owned(),
        })
    }

    #[test]
    fn a_proxy_is_named_by_the_variable_of_the_scheme() {
        let p = "http://P.example:3128";
        for (address, variables, proxy) in [
            ("http://a", [].as_slice(), "-"),
            ("http://a", &[("http_proxy", p)], "p.example 3128"),
            ("https://a", &[("http_proxy", p)], "-"),
            ("https://a", &[("https_proxy", p)], "p.example 3128"),
            ("https://a", &[("HTTPS_PROXY", p)], "p.example 3128"),
            ("http://a", &[("https_proxy", p)], "-"),
            // A web server hands a header `Proxy` of the other side on under this name.
            ("http://a", &[("HTTP_PROXY", p)], "-"),
            (
                "https://a",
                &[("https_proxy", "http://q"), ("HTTPS_PROXY", p)],
                "q 80",
            ),
            // An empty one is as one that is not set.
            (
                "https://a",
                &[("https_proxy", ""), ("HTTPS_PROXY", p)],
                "p.example 3128",
            ),
            ("http://a", &[("http_proxy", "")], "-"),
            (
                "http://a",
                &[("http_proxy", p), ("no_proxy", ""), ("NO_PROXY", "a")],
                "-",
            ),
        ] {
            assert_eq!(
                of(address, variables).as_deref(),
                Ok(proxy),
                "{address} {variables:?}"
            );
        }
    }

    #[test]
    fn a_proxy_has_an_address_of_one_form() {
        for (address, proxy) in [
            ("http://p", Ok("p 80")),
            ("HTTP://127.0.0.1:7890/", Ok("127.0.0.1 7890")),
            ("http://[::1]:8080", Ok("[::1] 8080")),
            ("http://[::1]", Ok("[::1] 80")),
            ("http://me:pa%40ss@p:1", Ok("p 1 Basic bWU6cGFAc3M=")),
            ("http://me:p@ss@p:1", Ok("p 1 Basic bWU6cEBzcw==")),
            ("p:3128", Err("http_proxy")),
            ("socks5://p:1080", Err("http_proxy")),
            ("https://p:1080", Err("http_proxy")),
            ("quic://p:1080", Err("http_proxy")),
            ("http://", Err("http_proxy")),
            ("http://p:0", Err("http_proxy")),
            ("http://p:+1", Err("http_proxy")),
            ("http://p:", Err("http_proxy")),
            ("http://p/path", Err("http_proxy")),
            ("http://a%4@p", Err("http_proxy")),
            ("http://p x", Err("http_proxy")),
            ("ä", Err("http_proxy")),
        ] {
            let read = of("http://a", &[("http_proxy", address)]);
            assert_eq!(read.as_deref().map_err(|name| *name), proxy, "{address}");
        }
    }

    #[test]
    fn some_hosts_are_reached_without_the_proxy() {
        let by_proxy = |host: &str, without: &str| {
            let address = format!("http://{host}");
            let proxy = of(
                &address,
                &[("http_proxy", "http://p"), ("no_proxy", without)],
            );
            proxy.expect("a proxy") != "-"
        };
        // This machine never goes by a proxy, whatever the list says.
        for host in ["localhost", "LocalHost", "127.0.0.1", "127.9.9.9", "[::1]"] {
            assert!(!by_proxy(host, "x"), "{host}");
        }
        for (host, without, is) in [
            ("example.com", "example.com", false),
            ("a.b.Example.com", "x, example.COM ,y", false),
            ("a.example.com", ".example.com", false),
            ("example.com", ".example.com", false),
            ("badexample.com", "example.com", true),
            ("example.com", "a.example.com", true),
            ("example.com", "", true),
            ("example.com", ",", true),
            ("example.com", "*", false),
            ("10.1.2.3", "10.1.2.3", false),
            ("10.1.2.3", "10.0.0.0/8", false),
            ("11.1.2.3", "10.0.0.0/8", true),
            ("11.1.2.3", "0.0.0.0/0", false),
            ("10.1.2.3", "10.1.2.3/32", false),
            ("10.1.2.3", "10.1.2.2/32", true),
            ("10.1.2.3", "10.0.0.0/33", true),
            ("10.1.2.3", "2.3", true),
            ("[fd00::1]", "fd00::/8", false),
            ("[fd00::1]", "[fd00::1]", false),
            ("[fe00::1]", "fd00::/8", true),
            ("[fd00::1]", "0.0.0.0/0", true),
            // A range is of addresses: a name is not looked up for it.
            ("ten.example", "10.0.0.0/8", true),
        ] {
            assert_eq!(by_proxy(host, without), is, "{host} {without}");
        }
    }
}
