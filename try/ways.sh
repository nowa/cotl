# What `security` writes for each of its ways, and what the system says then of a server behind that root.
# Each way has certificates of its own: to take one away again asks a person.
set -u
K=/Library/Keychains/System.keychain
soon() { perl -e 'alarm shift; exec @ARGV' 20 "$@"; }
cat > ca.cnf <<'E'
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
key() { openssl ecparam -genkey -name prime256v1 -noout -out "$1.key" 2>/dev/null; openssl req -new -key "$1.key" -subj "/CN=$2" -out "$1.csr"; }
certs() {
  key "$1-root" "$1 root"; openssl x509 -req -sha256 -days 30 -in "$1-root.csr" -signkey "$1-root.key" -extfile ca.cnf -extensions ca -out "$1-root.pem" 2>/dev/null
  key "$1-inter" "$1 inter"; openssl x509 -req -sha256 -days 30 -in "$1-inter.csr" -CA "$1-root.pem" -CAkey "$1-root.key" -set_serial 2 -extfile ca.cnf -extensions ca -out "$1-inter.pem" 2>/dev/null
  by=$2; key "$1-leaf" trust.example; openssl x509 -req -sha256 -days 30 -in "$1-leaf.csr" -CA "$1-$by.pem" -CAkey "$1-$by.key" -set_serial 3 -extfile ca.cnf -extensions leaf -out "$1-leaf.pem" 2>/dev/null
}
said() {
  ./trust show "$1 $2"
  soon security verify-cert -c "$1-leaf.pem" -p ssl -n trust.example -L -q; echo "system says $?"
}
way() {
  name=$1; by=$2; shift 2
  echo "== $name: $by $*"; certs "$name" "$by"
  soon sudo security add-trusted-cert -d "$@" -k $K "$name-$by.pem"; echo "added $?"
  said "$name" "$by"
}
way all root -r trustRoot
way ssl root -r trustRoot -p ssl
way code root -r trustRoot -p codeSign
way mail root -r trustRoot -p smime
way basic root -r trustRoot -p basic
way deny root -r deny -p ssl
way denyall root -r deny
way denycode root -r deny -p codeSign
way unspecified root -r unspecified
way error root -r trustRoot -p ssl -e hostnameMismatch
way erroronly root -r unspecified -p ssl -e hostnameMismatch
way host root -r trustRoot -p ssl -s trust.example
way otherhost root -r trustRoot -p ssl -s other.example
way asroot root -r trustAsRoot
way interasroot inter -r trustAsRoot
way interroot inter -r trustRoot
way usage root -r trustRoot -p ssl -u 8
echo "== both lists"
certs both root
soon sudo security add-trusted-cert -d -r trustRoot -p codeSign -k $K both-root.pem; echo "added $?"
soon security add-trusted-cert -r trustRoot -p ssl -k $K both-root.pem; echo "added for the person $?"
said both root
echo "== written by hand"
soon sudo security trust-settings-export -d all.plist; echo "exported $?"
plutil -p all.plist 2>/dev/null | head -40
sha=$(openssl x509 -in code-root.pem -outform DER | shasum | cut -d' ' -f1 | tr a-f A-F)
hand() {
  echo "-- $1"; sudo cp all.plist hand.plist; sudo chmod 666 hand.plist
  plutil -replace "trustList.$sha.trustSettings" -xml "$2" hand.plist; echo "written $?"
  soon sudo security trust-settings-import -d hand.plist; echo "imported $?"
  said code root
}
SSL='<key>kSecTrustSettingsPolicy</key><data>KoZIhvdjZAED</data>'
hand "a name alone" '<array><dict><key>kSecTrustSettingsPolicyName</key><string>sslServer</string><key>kSecTrustSettingsResult</key><integer>1</integer></dict></array>'
hand "for clients" "<array><dict>$SSL<key>kSecTrustSettingsPolicyName</key><string>sslClient</string><key>kSecTrustSettingsResult</key><integer>1</integer></dict></array>"
hand "nothing, then root" "<array><dict>$SSL<key>kSecTrustSettingsAllowedError</key><integer>-2147408896</integer><key>kSecTrustSettingsResult</key><integer>4</integer></dict><dict>$SSL<key>kSecTrustSettingsResult</key><integer>1</integer></dict></array>"
hand "root, then never" "<array><dict>$SSL<key>kSecTrustSettingsResult</key><integer>1</integer></dict><dict>$SSL<key>kSecTrustSettingsResult</key><integer>3</integer></dict></array>"
hand "no result" "<array><dict>$SSL</dict></array>"
hand "a result of 0" "<array><dict>$SSL<key>kSecTrustSettingsResult</key><integer>0</integer></dict></array>"
echo "== the whole"; ./trust
