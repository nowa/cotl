# What `security add-trusted-cert` writes, and what the system says then of a server behind that root.
set -u
K=/Library/Keychains/System.keychain
cat > ca.cnf <<'E'
[req]
distinguished_name = dn
prompt = no
[dn]
CN = cotl trust root
[ca]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign
subjectKeyIdentifier = hash
[leaf]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = DNS:trust.example
E
openssl version
openssl req -x509 -newkey rsa:2048 -nodes -sha256 -days 30 -keyout root.key -out root.pem -config ca.cnf -extensions ca
openssl req -new -newkey rsa:2048 -nodes -keyout inter.key -out inter.csr -subj "/CN=cotl trust inter"
openssl x509 -req -sha256 -days 30 -in inter.csr -CA root.pem -CAkey root.key -set_serial 2 -extfile ca.cnf -extensions ca -out inter.pem
openssl req -new -newkey rsa:2048 -nodes -keyout leaf.key -out leaf.csr -subj "/CN=trust.example"
openssl x509 -req -sha256 -days 30 -in leaf.csr -CA root.pem -CAkey root.key -set_serial 3 -extfile ca.cnf -extensions leaf -out leaf.pem
openssl req -new -newkey rsa:2048 -nodes -keyout low.key -out low.csr -subj "/CN=trust.example"
openssl x509 -req -sha256 -days 30 -in low.csr -CA inter.pem -CAkey inter.key -set_serial 4 -extfile ca.cnf -extensions leaf -out low.pem
ls -l ./*.pem
sudo security authorizationdb write com.apple.trust-settings.admin allow
way() {
  name=$1; cert=$2; leaf=$3; shift 3
  echo "== $name: $*"
  sudo security add-trusted-cert -d "$@" -k $K $cert.pem; echo "added $?"
  ./trust show "cotl trust $cert"
  security verify-cert -c $leaf.pem -p ssl -n trust.example -L; echo "system says $?"
  sudo security remove-trusted-cert -d $cert.pem; sudo security delete-certificate -c "cotl trust $cert" $K
}
echo "== nothing"; security verify-cert -c leaf.pem -p ssl -n trust.example -L; echo "system says $?"
way "all uses" root leaf -r trustRoot
way "ssl" root leaf -r trustRoot -p ssl
way "code" root leaf -r trustRoot -p codeSign
way "mail" root leaf -r trustRoot -p smime
way "deny" root leaf -r deny -p ssl
way "deny code" root leaf -r deny -p codeSign
way "unspecified" root leaf -r unspecified
way "allowed error" root leaf -r trustRoot -p ssl -e hostnameMismatch
way "one host" root leaf -r trustRoot -p ssl -s trust.example
way "another host" root leaf -r trustRoot -p ssl -s other.example
way "root as root" root leaf -r trustAsRoot
way "inter as root" inter low -r trustAsRoot
way "inter root" inter low -r trustRoot
echo "== the whole"; ./trust
