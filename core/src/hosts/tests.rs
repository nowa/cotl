use super::*;

/// The host, the port, and what stands behind them.
fn host_of(text: &str) -> Result<String, Wrong> {
    match read(text, true) {
        Known::Address(Address {
            host, port, behind, ..
        }) => Ok(format!("{host} {port}{behind}")),
        Known::Wrong(wrong) => Err(wrong),
        Known::Open => panic!("{text} is whole"),
    }
}

#[test]
fn an_address_is_read_in_one_way() {
    for (text, host) in [
        ("http://example.com", "example.com 80"),
        ("HTTPS://Example.Com/A?b#c", "Example.Com 443/A?b"),
        ("https://example.com?a=b@c", "example.com 443?a=b@c"),
        ("https://example.com#a", "example.com 443"),
        ("http://127.0.0.1:11434/api", "127.0.0.1 11434/api"),
        ("http://a_b-c.d:080/", "a_b-c.d 80/"),
        ("http://[::1]/", "[::1] 80/"),
        ("http://[2001:DB8::1]:8080", "[2001:DB8::1] 8080"),
        (
            "http://[::ffff:127.0.0.1]:65535",
            "[::ffff:127.0.0.1] 65535",
        ),
        ("https://example.com/a@b:c", "example.com 443/a@b:c"),
    ] {
        assert_eq!(host_of(text).as_deref(), Ok(host), "{text}");
    }
    for (text, wrong) in [
        ("", Wrong::Scheme),
        ("example.com", Wrong::Scheme),
        ("//example.com", Wrong::Scheme),
        ("http:/example.com", Wrong::Scheme),
        ("http:example.com", Wrong::Scheme),
        ("ftp://example.com", Wrong::Scheme),
        ("httpss://example.com", Wrong::Scheme),
        ("https://example.com/a b", Wrong::Character),
        (" https://example.com", Wrong::Character),
        ("https://example.com/\n", Wrong::Character),
        ("https://example.com\\@evil.example", Wrong::Character),
        ("https://example.com/\u{7f}", Wrong::Character),
        ("https://b\u{fc}cher.example", Wrong::Character),
        ("https://user@example.com", Wrong::User),
        ("https://user:word@example.com/", Wrong::User),
        ("https://@example.com/", Wrong::User),
        ("https://", Wrong::Nobody),
        ("https:///a", Wrong::Nobody),
        ("https://:80/a", Wrong::Nobody),
        ("https://example.com.", Wrong::Name),
        ("https://exa%6dple.com/", Wrong::Name),
        ("https://exa*mple.com/", Wrong::Name),
        ("https://example.com:", Wrong::Port),
        ("https://example.com:/", Wrong::Port),
        ("https://example.com:0/", Wrong::Port),
        ("https://example.com:65536/", Wrong::Port),
        ("https://example.com:+80/", Wrong::Port),
        ("https://example.com:80:81/", Wrong::Port),
        ("https://example.com:8a/", Wrong::Port),
        ("http://[::1", Wrong::Six),
        ("http://[]/", Wrong::Six),
        ("http://[::1%25eth0]/", Wrong::Six),
        ("http://[127.0.0.1]/", Wrong::Six),
        ("http://[::1]a/", Wrong::Six),
        ("http://[::1]]/", Wrong::Six),
        ("http://::1/", Wrong::Nobody),
    ] {
        assert_eq!(host_of(text), Err(wrong), "{text}");
    }
}

/// Of an address whose end is computed the host is known once what ends it stands there.
#[test]
fn the_beginning_of_an_address_says_its_host_or_leaves_it_open() {
    for text in [
        "",
        "h",
        "HTT",
        "https:/",
        "http://",
        "https://api.example.com",
        "https://api.example.com:80",
        "https://[::1]",
        "https://exa*mple",
    ] {
        assert_eq!(read(text, false), Known::Open, "{text}");
    }
    for (text, host) in [
        ("https://api.example.com/", "api.example.com"),
        ("https://api.example.com?a=", "api.example.com"),
        ("http://127.0.0.1:80/api/", "127.0.0.1"),
    ] {
        let Known::Address(address) = read(text, false) else {
            panic!("{text}")
        };
        assert_eq!(address.host, host);
    }
    for (text, wrong) in [
        ("example.com/", Wrong::Scheme),
        ("s3://", Wrong::Scheme),
        ("http:/a", Wrong::Scheme),
        ("https://user@", Wrong::User),
        ("https://a b", Wrong::Character),
        ("https:///", Wrong::Nobody),
        ("https://a:0/", Wrong::Port),
    ] {
        assert_eq!(read(text, false), Known::Wrong(wrong), "{text}");
    }
}

fn hosts(all: &[&str]) -> Hosts {
    let all = all.iter().map(|one| (*one).to_owned()).collect();
    Hosts::read("desk", all).expect("the hosts")
}

fn takes(entry: &str, text: &str) -> bool {
    let Known::Address(address) = read(text, true) else {
        panic!("{text} is no address")
    };
    hosts(&[entry]).takes(&address)
}

#[test]
fn a_host_is_one_of_those_that_the_place_names() {
    for (entry, address) in [
        ("api.example.com", "https://api.example.com/a"),
        ("api.example.com", "http://API.Example.COM:80"),
        ("API.example.com", "https://api.example.com:443/"),
        ("api.example.com:8443", "https://api.example.com:8443"),
        ("api.example.com:80", "http://api.example.com"),
        ("api.example.com:443", "http://api.example.com:443"),
        ("127.0.0.1:*", "http://127.0.0.1:11434/"),
        ("127.0.0.1:*", "http://127.0.0.1/"),
        ("[::1]:8080", "http://[::1]:8080/"),
        ("[2001:db8::A]", "http://[2001:DB8::a]/"),
        ("*.example.com", "https://a.example.com"),
        ("*.example.com", "https://a.b.Example.com"),
        ("*.example.com:*", "https://a.example.com:1"),
        ("*.example.com:81", "https://a.example.com:81"),
    ] {
        assert!(takes(entry, address), "{entry} {address}");
    }
    for (entry, address) in [
        ("api.example.com", "https://api.example.com.example.net"),
        ("api.example.com", "https://xapi.example.com"),
        ("api.example.com", "https://example.com"),
        ("api.example.com", "https://api.example.com:80"),
        ("api.example.com", "http://api.example.com:443"),
        ("api.example.com:8443", "https://api.example.com"),
        ("127.0.0.1", "http://127.1"),
        ("127.0.0.1", "http://127.0.0.1:11434"),
        ("[::1]", "http://[0:0:0:0:0:0:0:1]/"),
        ("*.example.com", "https://example.com"),
        ("*.example.com", "https://.example.com"),
        ("*.example.com", "https://a.example.com:8443"),
        ("*.example.com", "https://aexample.com"),
        ("*.example.com", "https://a.example.com.example.net"),
    ] {
        let is_taken = takes(entry, address);
        // Of the name `.example.com` nothing stands before the dot.
        assert!(!is_taken, "{entry} {address}");
    }
}

#[test]
fn an_entry_of_another_form_is_none() {
    for entry in [
        "",
        "*",
        "*:80",
        "*.",
        "*..a",
        "*example.com",
        "a.*.com",
        "a.*",
        "a:0",
        "a:",
        "a:80:*",
        "a:*:80",
        "a:**",
        "a b",
        "a.",
        "a/b",
        "https://a",
        "user@a",
        "::1",
        "[::1",
        "*.[::1]",
        "[::1%eth0]",
        "b\u{fc}cher.example",
    ] {
        let read = Hosts::read("desk", vec!["a".to_owned(), entry.to_owned()]);
        assert_eq!(read, Err(1), "{entry}");
    }
}

#[test]
fn what_is_refused_is_told_by_its_host_alone() {
    let hosts = hosts(&["a"]);
    for (text, said) in [
        (
            "https://b.example/key?token=1",
            "the place `desk` does not reach `b.example`",
        ),
        ("https://a:81/key", "the place `desk` does not reach `a:81`"),
    ] {
        let Known::Address(address) = read(text, true) else {
            panic!("{text}")
        };
        assert_eq!(hosts.refusal(&address), said);
    }
}

/// Without the hosts of a place, what can be no address at all is told, and another scheme is
/// the matter of the pack.
#[test]
fn what_is_surely_no_address_is_told() {
    for text in [
        "https://example.com",
        "http://[::1]:80/a",
        "s3://bucket/key",
        "postgres://user:word@host/db",
        "urn:isbn:0451450523",
        "mailto:a@example.com",
        "http:a",
        "localhost:99999",
        "localhost:80a",
        "git+ssh://a",
    ] {
        assert_eq!(mistaken(text, true), None, "{text}");
    }
    for (text, part) in [
        ("", "no `https://`"),
        ("api.example.com", "no `https://`"),
        ("api.example.com/a:b", "no `https://`"),
        ("//example.com/a", "no `https://`"),
        ("/a", "no `https://`"),
        ("127.0.0.1:80", "no `https://`"),
        ("localhost:8080", "a host and a port"),
        ("localhost:8080/a", "a host and a port"),
        ("localhost:8080?a", "a host and a port"),
        ("https://a b", "white space"),
        ("https://user@a", "`user@`"),
        ("http://", "no host"),
        ("http://a:x", "a port"),
    ] {
        let (said, _) = mistaken(text, true).unwrap_or_else(|| panic!("{text}"));
        assert!(said.contains(part), "{text}: {said}");
    }
    let (_, hint) = mistaken("localhost:8080/a", true).expect("a mistake");
    assert_eq!(hint, "write `http://localhost:8080` or `https://…`");
    // Of a beginning only what no end could mend.
    for text in [
        "",
        "api",
        "localhost:80",
        "localhost:",
        "https://a",
        "s3://a",
    ] {
        assert_eq!(mistaken(text, false), None, "{text}");
    }
    for text in [
        "api.example.com/",
        "/",
        "localhost:8080/",
        "https://user@",
        "a b",
    ] {
        assert!(mistaken(text, false).is_some(), "{text}");
    }
}
