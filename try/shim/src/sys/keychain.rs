//! The certificates that macOS trusts as roots, from its keychains: those of the system, and
//! those that the person or an administrator has added. What their settings mean is in
//! [`trust`](crate::http::trust), and read here.

use std::collections::BTreeMap;
use std::ffi::{CStr, c_char, c_void};
use std::ptr;

use crate::http::trust::{Known, Says, Setting};

type Ref = *const c_void;

/// `kSecTrustSettingsDomain…`.
const PERSON: u32 = 0;
const ADMIN: u32 = 1;
const SYSTEM: u32 = 2;
/// `errSecNoTrustSettings`: a list has no certificate.
const NO_LIST: i32 = -25263;
/// `errSecItemNotFound`: a certificate is not in a list.
const NOT_THERE: i32 = -25300;
/// `kCFStringEncodingUTF8`.
const UTF8: u32 = 0x0800_0100;
/// `kCFNumberSInt64Type`.
const INT64: isize = 4;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(of: Ref);
    fn CFGetTypeID(of: Ref) -> usize;
    fn CFArrayGetCount(of: Ref) -> isize;
    fn CFArrayGetValueAtIndex(of: Ref, at: isize) -> Ref;
    fn CFDataGetLength(of: Ref) -> isize;
    fn CFDataGetBytePtr(of: Ref) -> *const u8;
    fn CFDictionaryGetCount(of: Ref) -> isize;
    fn CFDictionaryGetValue(of: Ref, key: Ref) -> Ref;
    fn CFEqual(one: Ref, other: Ref) -> u8;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(of: Ref, kind: isize, to: *mut c_void) -> u8;
    fn CFStringCreateWithCString(by: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFStringGetTypeID() -> usize;
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecCertificateCopyData(of: Ref) -> Ref;
    fn SecCertificateCopyNormalizedIssuerSequence(of: Ref) -> Ref;
    fn SecCertificateCopyNormalizedSubjectSequence(of: Ref) -> Ref;
    fn SecPolicyCopyProperties(of: Ref) -> Ref;
    fn SecPolicyGetTypeID() -> usize;
    fn SecTrustSettingsCopyCertificates(domain: u32, to: *mut Ref) -> i32;
    fn SecTrustSettingsCopyTrustSettings(of: Ref, domain: u32, to: *mut Ref) -> i32;
}

/// Something of the system that is let go with this.
struct Own(Ref);

impl Own {
    fn of(given: Ref) -> Option<Self> {
        // Nothing may not be let go, so none is made of it.
        if given.is_null() {
            return None;
        }
        Some(Self(given))
    }

    /// What a function of the system gives through a pointer, or its status where it fails.
    fn given(by: impl FnOnce(*mut Ref) -> i32) -> Result<Self, i32> {
        let mut given: Ref = ptr::null();
        let status = by(&raw mut given);
        // Where it failed it gave nothing. One that gives nothing and does not say so has
        // failed as well.
        match Self::of(given) {
            Some(given) if status == 0 => Ok(given),
            _ => Err(status),
        }
    }

    /// The elements of an array, which live for as long as it does.
    fn elements(&self) -> impl Iterator<Item = Ref> + '_ {
        // SAFETY: this is an array wherever it is asked for its elements.
        let count = unsafe { CFArrayGetCount(self.0) };
        // SAFETY: each number is below the count.
        (0..count).map(|at| unsafe { CFArrayGetValueAtIndex(self.0, at) })
    }

    fn is(&self, other: Ref) -> bool {
        // SAFETY: both are there: this one is held, and the other is of one that is.
        unsafe { CFEqual(self.0, other) != 0 }
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        // SAFETY: it was given to be let go once, and this does it.
        unsafe { CFRelease(self.0) };
    }
}

/// The texts that are looked for in an entry.
struct Names {
    /// The use that an entry is about, and how that is called.
    policy: Own,
    policy_name: Own,
    result: Own,
    /// An error that the system lets pass, as an end that is over. Nothing is let pass here,
    /// and whether the certificate is a root is said beside it.
    allowed_error: Own,
    /// Of a policy, what it is.
    oid: Own,
    /// The policy of TLS, and its name for the side that serves.
    of_tls: Own,
    of_servers: Own,
}

impl Names {
    fn new() -> Option<Self> {
        let text = |text: &CStr| {
            // SAFETY: no allocator means the usual one, and each text ends with a zero.
            Own::of(unsafe { CFStringCreateWithCString(ptr::null(), text.as_ptr(), UTF8) })
        };
        Some(Self {
            policy: text(c"kSecTrustSettingsPolicy")?,
            policy_name: text(c"kSecTrustSettingsPolicyName")?,
            result: text(c"kSecTrustSettingsResult")?,
            allowed_error: text(c"kSecTrustSettingsAllowedError")?,
            oid: text(c"SecPolicyOid")?,
            of_tls: text(c"1.2.840.113635.100.1.3")?,
            of_servers: text(c"sslServer")?,
        })
    }
}

/// The certificates, each as its bytes in DER.
///
/// # Errors
///
/// A list cannot be read. A refusal could stand in it, so none of the others is taken.
pub(crate) fn trusted() -> Result<Vec<Vec<u8>>, String> {
    let lacks = || "the system gives no memory for a text".to_owned();
    let names = Names::new().ok_or_else(lacks)?;
    let mut all: BTreeMap<Vec<u8>, Known> = BTreeMap::new();
    for domain in [PERSON, ADMIN, SYSTEM] {
        // SAFETY: the pointer is to room for what is given.
        let found = Own::given(|to| unsafe { SecTrustSettingsCopyCertificates(domain, to) });
        let found = match found {
            Ok(found) => found,
            Err(NO_LIST) => continue,
            Err(status) => {
                return Err(format!(
                    "the trust settings of the keychains cannot be read: the system says {status}"
                ));
            }
        };
        for certificate in found.elements() {
            // SAFETY: the array that holds the certificate is still there.
            let Some(der) = Own::of(unsafe { SecCertificateCopyData(certificate) }) else {
                continue;
            };
            let known = all.entry(bytes_of(&der)).or_default();
            match domain {
                SYSTEM => known.is_of_system = true,
                ADMIN => known.by_admin = settings(certificate, domain, &names),
                _ => known.by_person = settings(certificate, domain, &names),
            }
            known.has_signed_itself = has_signed_itself(certificate);
        }
    }
    let roots = all.into_iter().filter(|(_, known)| known.is_root());
    Ok(roots.map(|(der, _)| der).collect())
}

fn bytes_of(data: &Own) -> Vec<u8> {
    // SAFETY: the data is there, and its pointer is to so many bytes.
    unsafe {
        let length = usize::try_from(CFDataGetLength(data.0)).unwrap_or(0);
        if length == 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(CFDataGetBytePtr(data.0), length).to_vec()
    }
}

/// Whether a certificate names itself as the one that has signed it.
fn has_signed_itself(certificate: Ref) -> bool {
    // SAFETY: the array that holds the certificate is still there.
    let (subject, issuer) = unsafe {
        (
            Own::of(SecCertificateCopyNormalizedSubjectSequence(certificate)),
            Own::of(SecCertificateCopyNormalizedIssuerSequence(certificate)),
        )
    };
    matches!((subject, issuer), (Some(subject), Some(issuer)) if subject.is(issuer.0))
}

/// What a list says of a certificate, where the certificate stands in it.
fn settings(certificate: Ref, domain: u32, names: &Names) -> Option<Vec<Setting>> {
    // SAFETY: the certificate is still there, and the pointer is to room for what is given.
    let settings =
        Own::given(|to| unsafe { SecTrustSettingsCopyTrustSettings(certificate, domain, to) });
    match settings {
        Ok(settings) => Some(settings.elements().map(|of| setting(of, names)).collect()),
        Err(NOT_THERE) => None,
        // What cannot be read may be a refusal.
        Err(_) => Some(vec![Setting {
            is_of_servers: true,
            is_bounded: false,
            says: Says::Never,
        }]),
    }
}

/// An entry of a list.
fn setting(entry: Ref, names: &Names) -> Setting {
    let mut known = 0;
    let mut value = |key: &Own| {
        // SAFETY: each entry is a dictionary, and the key is a text that is there.
        let value = unsafe { CFDictionaryGetValue(entry, key.0) };
        known += isize::from(!value.is_null());
        (!value.is_null()).then_some(value)
    };
    let (policy, name) = (value(&names.policy), value(&names.policy_name));
    let says = value(&names.result);
    value(&names.allowed_error);
    // SAFETY: the entry is a dictionary.
    let has_more = unsafe { CFDictionaryGetCount(entry) } > known;
    let policy = policy.map(|policy| is_of_tls(policy, names));
    Setting {
        is_of_servers: policy != Some(Some(false))
            && name.is_none_or(|name| names.of_servers.is(name)),
        // A use that cannot be told is one as well.
        is_bounded: has_more || policy == Some(None),
        says: Says::of(says.map(number)),
    }
}

/// Whether a policy is that of TLS. It says nothing where that cannot be told.
fn is_of_tls(policy: Ref, names: &Names) -> Option<bool> {
    // SAFETY: the value is there, and the two calls say what it is.
    let (kind, text, of_policy) = unsafe {
        (
            CFGetTypeID(policy),
            CFStringGetTypeID(),
            SecPolicyGetTypeID(),
        )
    };
    if kind == text {
        return Some(names.of_tls.is(policy));
    }
    if kind != of_policy {
        return None;
    }
    // SAFETY: the value is a policy, as its kind says.
    let fields = Own::of(unsafe { SecPolicyCopyProperties(policy) })?;
    // SAFETY: the fields are a dictionary, and the key is a text that is there.
    let oid = unsafe { CFDictionaryGetValue(fields.0, names.oid.0) };
    (!oid.is_null()).then(|| names.of_tls.is(oid))
}

fn number(value: Ref) -> Result<i64, ()> {
    let mut number = 0_i64;
    // SAFETY: the value is there. It is read as a number where its kind says that it is one,
    // and the pointer is to room for one of this kind.
    let is_read = unsafe {
        CFGetTypeID(value) == CFNumberGetTypeID()
            && CFNumberGetValue(value, INT64, (&raw mut number).cast()) != 0
    };
    is_read.then_some(number).ok_or(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    #[test]
    fn a_system_has_roots() {
        let roots = super::trusted().expect("the lists of the system");
        assert!(roots.len() > 20, "{}", roots.len());
        // Each is a sequence of DER.
        assert!(roots.iter().all(|der| der.first() == Some(&0x30)));
    }

    /// The keychain of the machine.
    const KEYCHAIN: &str = "/Library/Keychains/System.keychain";
    const KINDS: &str = "
[ca]
basicConstraints = critical,CA:TRUE
keyUsage = critical,keyCertSign
subjectKeyIdentifier = hash
[leaf]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature
extendedKeyUsage = serverAuth
subjectAltName = DNS:trust.example
";

    /// A folder for certificates, and the programs of the system that are run in it.
    struct Folder(PathBuf);

    impl Folder {
        /// Whether a program does its work. One that asks a person for leave is ended.
        fn does(&self, line: &str) -> bool {
            let words = line.split(' ');
            let run = Command::new("perl")
                .args(["-e", "alarm shift; exec @ARGV", "30"])
                .args(words)
                .current_dir(&self.0)
                .output();
            let run = run.expect("perl starts");
            if !run.status.success() && !line.contains("verify-cert") {
                println!("{line}: {}", String::from_utf8_lossy(&run.stderr));
            }
            run.status.success()
        }

        fn must(&self, line: &str) {
            assert!(self.does(line), "{line}");
        }

        /// A certificate that `by` has signed, or the certificate itself.
        fn certificate(&self, name: &str, kind: &str, by: &str) {
            self.must(&format!(
                "openssl ecparam -genkey -name prime256v1 -noout -out {name}.key"
            ));
            self.must(&format!(
                "openssl req -new -key {name}.key -subj /CN={name} -out {name}.csr"
            ));
            let signs = match by == name {
                true => format!("-signkey {name}.key"),
                false => format!("-CA {by}.pem -CAkey {by}.key -set_serial 2"),
            };
            self.must(&format!(
                "openssl x509 -req -sha256 -days 30 -in {name}.csr {signs} -extfile kinds -extensions {kind} -out {name}.pem"
            ));
            self.der(name);
        }

        fn der(&self, name: &str) -> Vec<u8> {
            self.must(&format!(
                "openssl x509 -in {name}.pem -outform DER -out {name}.der"
            ));
            fs::read(self.0.join(format!("{name}.der"))).expect("a certificate")
        }

        /// Adds a certificate to a list: to that of the administrator with `-d`.
        fn trusts(&self, name: &str, how: &str) {
            self.must(&format!(
                "security add-trusted-cert {how} -k {KEYCHAIN} {name}.pem"
            ));
        }

        /// Writes the entries of a certificate in the list `all.plist`.
        fn writes(&self, name: &str, entries: &str) {
            let sum = Command::new("shasum")
                .arg(self.0.join(format!("{name}.der")))
                .output();
            let sum = String::from_utf8(sum.expect("shasum starts").stdout).expect("a text");
            let place = format!("trustList.{}.trustSettings", sum[..40].to_uppercase());
            let run = Command::new("plutil")
                .args([
                    "-replace",
                    &place,
                    "-xml",
                    &format!("<array>{entries}</array>"),
                ])
                .arg(self.0.join("all.plist"))
                .status();
            assert!(run.expect("plutil starts").success(), "{name}");
        }
    }

    /// An entry as it lies in a list.
    fn entry(policy: bool, name: &str, result: i32) -> String {
        let policy = if policy {
            "<key>kSecTrustSettingsPolicy</key><data>KoZIhvdjZAED</data>"
        } else {
            ""
        };
        let name = match name {
            "" => String::new(),
            name => format!("<key>kSecTrustSettingsPolicyName</key><string>{name}</string>"),
        };
        format!(
            "<dict>{policy}{name}<key>kSecTrustSettingsResult</key><integer>{result}</integer></dict>"
        )
    }

    /// Each certificate is trusted in a way of its own. What is said of it here is held
    /// against what the system says of a server behind it.
    #[test]
    #[ignore = "it changes what the machine trusts: for one that is thrown away, and as root"]
    fn the_system_says_the_same() {
        let folder = Folder(std::env::temp_dir().join(format!("keychain-{}", std::process::id())));
        fs::create_dir(&folder.0).expect("a folder");
        fs::write(folder.0.join("kinds"), KINDS).expect("a file");
        let of_system = super::trusted().expect("the lists of the system");

        // What a list says, whether the system takes it, and whether it is a root here.
        let by_command = [
            ("all", "-d -r trustRoot", true, true),
            ("servers", "-d -r trustRoot -p ssl", true, true),
            ("code", "-d -r trustRoot -p codeSign", false, false),
            ("mail", "-d -r trustRoot -p smime", false, false),
            ("never", "-d -r deny", false, false),
            ("never-servers", "-d -r deny -p ssl", false, false),
            ("nothing", "-d -r unspecified", false, false),
            // The system lets the error pass, and it is a root all the same.
            (
                "error",
                "-d -r trustRoot -p ssl -e hostnameMismatch",
                true,
                true,
            ),
            (
                "error-alone",
                "-d -r unspecified -p ssl -e hostnameMismatch",
                false,
                false,
            ),
            (
                "other-host",
                "-d -r trustRoot -p ssl -s other.example",
                false,
                false,
            ),
            // Less is taken here than by the system.
            (
                "one-host",
                "-d -r trustRoot -p ssl -s trust.example",
                true,
                false,
            ),
            ("one-use", "-d -r trustRoot -p ssl -u 8", true, false),
            ("person", "-r trustRoot -p ssl", true, true),
        ];
        let mut all: Vec<(&str, bool, bool)> = Vec::new();
        for (name, how, system, here) in by_command {
            folder.certificate(name, "ca", name);
            folder.certificate(&format!("{name}-leaf"), "leaf", name);
            folder.trusts(name, how);
            all.push((name, system, here));
        }
        // One that another has signed is a root by a word of its own alone.
        folder.certificate("top", "ca", "top");
        for (name, how, is_root) in [
            ("as-root", "trustAsRoot", true),
            ("as-if", "trustRoot", false),
        ] {
            folder.certificate(name, "ca", "top");
            folder.certificate(&format!("{name}-leaf"), "leaf", name);
            folder.trusts(name, &format!("-d -r {how}"));
            all.push((name, is_root, is_root));
        }
        // What the two lists say together.
        for (name, admin, person, system, here) in [
            (
                "admin-first",
                "-p codeSign",
                "-r trustRoot -p ssl",
                false,
                false,
            ),
            ("one-refuses", "-p ssl", "-r deny -p ssl", true, false),
        ] {
            folder.certificate(name, "ca", name);
            folder.certificate(&format!("{name}-leaf"), "leaf", name);
            folder.trusts(name, &format!("-d -r trustRoot {admin}"));
            folder.trusts(name, person);
            all.push((name, system, here));
        }
        // What no command writes.
        let (root, never, nothing) = (entry(true, "", 1), entry(true, "", 3), entry(true, "", 4));
        let by_hand = [
            ("name-alone", entry(false, "sslServer", 1), true, true),
            ("clients", entry(true, "sslClient", 1), false, false),
            ("nothing-first", format!("{nothing}{root}"), false, false),
            ("then-never", format!("{root}{never}"), true, false),
            ("invalid", entry(true, "", 0), false, false),
        ];
        for (name, _, system, here) in &by_hand {
            folder.certificate(name, "ca", name);
            folder.certificate(&format!("{name}-leaf"), "leaf", name);
            folder.trusts(name, "-d -r trustRoot");
            all.push((name, *system, *here));
        }
        folder.must("security trust-settings-export -d all.plist");
        for (name, entries, _, _) in &by_hand {
            folder.writes(name, entries);
        }
        folder.must("security trust-settings-import -d all.plist");
        // Two of the system's own: one is refused, and of the other something else is said.
        for (name, der, how) in [
            ("own-never", &of_system[0], "-d -r deny -p ssl"),
            ("own-code", &of_system[1], "-d -r trustRoot -p codeSign"),
        ] {
            fs::write(folder.0.join(format!("{name}.der")), der).expect("a file");
            folder.must(&format!(
                "openssl x509 -inform DER -in {name}.der -out {name}.pem"
            ));
            folder.trusts(name, how);
        }

        let roots = super::trusted().expect("the lists of the system");
        let mut wrong = Vec::new();
        for (name, system, here) in all {
            let said = folder.does(&format!(
                "security verify-cert -c {name}-leaf.pem -p ssl -n trust.example -L -q"
            ));
            let is_root = roots.contains(&folder.der(name));
            println!("{name}: the system {said}, here {is_root}");
            if (said, is_root) != (system, here) {
                wrong.push(name);
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(!roots.contains(&of_system[0]), "it is refused");
        assert!(
            roots.contains(&of_system[1]),
            "it is still one of the system"
        );
        assert!(Path::new(KEYCHAIN).exists());
    }
}
