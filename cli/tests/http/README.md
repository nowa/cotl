# Certificates of the tests of `https`

`tests/http.rs` has a server of its own, and these are its certificates. Nothing else trusts `root.pem`, and its key was not kept, so `host.key` is no secret. They are valid up to 2126, but for `expired.pem`.

They were made so, with OpenSSL 3, in an empty folder:

```sh
new="-newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes"
openssl req -x509 $new -keyout root.key -out root.pem -days 36500 -subj "/CN=cotl tests" \
  -addext "basicConstraints=critical,CA:TRUE" -addext "keyUsage=critical,keyCertSign"
openssl req $new -keyout host.key -out host.csr -subj "/CN=host.test"
leaf() { # NAME, and what follows is for `openssl x509`
  openssl x509 -req -in host.csr -CA root.pem -CAkey root.key -extfile "$1.ext" -out "$1.pem" "${@:2}"
}
echo "subjectAltName=DNS:host.test,DNS:localhost,IP:127.0.0.1" > host.ext
echo "subjectAltName=DNS:other.test" > other.ext
cp host.ext expired.ext
leaf host -days 36500
leaf other -days 36500
leaf expired -not_before 20200101000000Z -not_after 20200201000000Z
```
