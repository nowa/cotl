# cotl-http

HTTP/1.1 as bytes: this crate writes the head of a request, and reads the answer as it comes, with a length, in chunks or to the end of the connection. It opens no connection, reads no clock and starts no thread. It has no dependencies and no `unsafe`.

It is the part of [cotl](https://cotl.dev) that the tool `cotl` asks over the network with, and its interface may change with each release of `0.x`.

```rust
use cotl_http::{Asked, Part, Reader, Request};

let request = Request {
    method: "GET",
    target: "/a?b=1",
    host: "example.com",
    headers: &[("accept", "application/json")],
    body: None,
};
let head = request.head().expect("a head that may be sent");

// Hand `head` to a connection, and what comes back to a reader, in pieces of any length.
let mut reader = Reader::new(Asked::Get);
let bytes = b"HTTP/1.1 204 No Content\r\n\r\n";
let (read, part) = reader.read(bytes).expect("an answer");
assert!(matches!(part, Part::Head(answer) if answer.status == 204));
assert!(matches!(reader.read(&bytes[read..]), Ok((0, Part::End))));
assert!(reader.stays_open());
```

What two programs could read in two ways is refused, and so is a head of more than 256 KiB. `joined` completes the `location` of a redirect as RFC 3986 says.
