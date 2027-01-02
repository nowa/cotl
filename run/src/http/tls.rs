//! TLS of a connection, by rustls with ring.
//!
//! The crate is built without it where its feature `tls` is off: a request by `https` fails
//! then, and everything else is the same.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, PoisonError};

use rustls::client::{ClientConfig, ClientConnection};
use rustls::crypto::ring::{cipher_suite, kx_group};
use rustls::crypto::{
    CryptoProvider, GetRandomFailed, KeyProvider, SecureRandom, WebPkiSupportedAlgorithms,
};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::sign::SigningKey;
use rustls::{CertificateError, Error, RootCertStore, SignatureScheme};
use webpki::ring as by;

use super::roots;

/// The end of a connection that speaks TLS.
#[derive(Debug)]
pub(super) struct Session(Box<ClientConnection>);

/// What the connections of this process have in common: the roots, and what a host gave so
/// that the next handshake with it is shorter.
static COMMON: Mutex<Option<Arc<ClientConfig>>> = Mutex::new(None);

impl Session {
    /// Begins with a host, whose certificate has to be one of this name. Why it cannot is a
    /// sentence.
    pub(super) fn begin(host: &str) -> Result<Self, String> {
        let inside = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'));
        let name = ServerName::try_from(inside.unwrap_or(host).to_owned())
            .map_err(|_| format!("no certificate can be of the name {host}"))?;
        let session = ClientConnection::new(common()?, name);
        let session = session.map_err(|error| format!("{host}: {error}"))?;
        Ok(Self(Box::new(session)))
    }

    /// Takes some of the bytes, and sends what the connection takes now.
    pub(super) fn write(&mut self, socket: &TcpStream, bytes: &[u8]) -> io::Result<usize> {
        let taken = self.0.writer().write(bytes)?;
        self.flush(socket)?;
        match taken {
            // What is held back is as much as may be.
            0 if !bytes.is_empty() => Err(io::ErrorKind::WouldBlock.into()),
            taken => Ok(taken),
        }
    }

    /// Sends of what is held back as much as the connection takes now.
    pub(super) fn flush(&mut self, mut socket: &TcpStream) -> io::Result<()> {
        while self.0.wants_write() {
            match self.0.write_tls(&mut socket) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    pub(super) fn holds_back(&self) -> bool {
        self.0.wants_write()
    }

    /// Reads what the host said, as from a socket that does not wait. Nothing is the end, as
    /// the host said it. An end that it did not say is an error.
    pub(super) fn read(&mut self, mut socket: &TcpStream, room: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.0.reader().read(room) {
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                read => return read,
            }
            match self.0.read_tls(&mut socket) {
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
            let went = self.0.process_new_packets();
            // The handshake goes on, or the host is told why it does not.
            let sent = self.flush(socket);
            went.map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            sent?;
        }
    }
}

/// Why TLS did not come about, where that is what an error of a connection says, in words that
/// go on behind the name of the host.
pub(super) fn why(error: &io::Error) -> Option<String> {
    let error = error.get_ref()?.downcast_ref::<Error>()?;
    let Error::InvalidCertificate(why) = error else {
        return Some(format!("TLS did not come about: {error}"));
    };
    let why = match why {
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => {
            "it has expired".to_owned()
        }
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            "it is not valid yet".to_owned()
        }
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "it is of another host".to_owned()
        }
        CertificateError::UnknownIssuer => "no root that is trusted here has signed it".to_owned(),
        CertificateError::Revoked => "it was taken back".to_owned(),
        other => other.to_string(),
    };
    Some(format!("its certificate is not accepted: {why}"))
}

fn common() -> Result<Arc<ClientConfig>, String> {
    let mut common = COMMON.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(common) = &*common {
        return Ok(common.clone());
    }
    let mut roots = RootCertStore::empty();
    for found in roots::found()? {
        match found {
            roots::Found::Pem(pem) => {
                let all = CertificateDer::pem_slice_iter(&pem).filter_map(Result::ok);
                roots.add_parsable_certificates(all);
            }
            #[cfg(target_os = "macos")]
            roots::Found::Der(der) => {
                roots.add_parsable_certificates([CertificateDer::from(der)]);
            }
        }
    }
    if roots.is_empty() {
        return Err(roots::none());
    }
    let config = ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .map_err(|error| error.to_string())?;
    let mut config = config.with_root_certificates(roots).with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let config = Arc::new(config);
    *common = Some(config.clone());
    Ok(config)
}

/// What TLS is made of here. What names the whole of rustls's own provider for ring brings its
/// signing into the program, which no request needs.
fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: vec![
            cipher_suite::TLS13_AES_128_GCM_SHA256,
            cipher_suite::TLS13_AES_256_GCM_SHA384,
            cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
            cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
            cipher_suite::TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
            cipher_suite::TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
            cipher_suite::TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
            cipher_suite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
            cipher_suite::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
        ],
        kx_groups: vec![kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1],
        signature_verification_algorithms: SIGNED,
        secure_random: &Random,
        key_provider: &NoKey,
    }
}

/// The signatures that are read, those of rustls's own provider for ring.
static SIGNED: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[
        by::ECDSA_P256_SHA256,
        by::ECDSA_P256_SHA384,
        by::ECDSA_P384_SHA256,
        by::ECDSA_P384_SHA384,
        by::ED25519,
        by::RSA_PSS_2048_8192_SHA256_LEGACY_KEY,
        by::RSA_PSS_2048_8192_SHA384_LEGACY_KEY,
        by::RSA_PSS_2048_8192_SHA512_LEGACY_KEY,
        by::RSA_PKCS1_2048_8192_SHA256,
        by::RSA_PKCS1_2048_8192_SHA384,
        by::RSA_PKCS1_2048_8192_SHA512,
        by::RSA_PKCS1_2048_8192_SHA256_ABSENT_PARAMS,
        by::RSA_PKCS1_2048_8192_SHA384_ABSENT_PARAMS,
        by::RSA_PKCS1_2048_8192_SHA512_ABSENT_PARAMS,
    ],
    mapping: &[
        // TLS 1.2 leaves the curve open, and 1.3 has it in the name.
        (
            SignatureScheme::ECDSA_NISTP384_SHA384,
            &[by::ECDSA_P384_SHA384, by::ECDSA_P256_SHA384],
        ),
        (
            SignatureScheme::ECDSA_NISTP256_SHA256,
            &[by::ECDSA_P256_SHA256, by::ECDSA_P384_SHA256],
        ),
        (SignatureScheme::ED25519, &[by::ED25519]),
        (
            SignatureScheme::RSA_PSS_SHA512,
            &[by::RSA_PSS_2048_8192_SHA512_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PSS_SHA384,
            &[by::RSA_PSS_2048_8192_SHA384_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PSS_SHA256,
            &[by::RSA_PSS_2048_8192_SHA256_LEGACY_KEY],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA512,
            &[by::RSA_PKCS1_2048_8192_SHA512],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA384,
            &[by::RSA_PKCS1_2048_8192_SHA384],
        ),
        (
            SignatureScheme::RSA_PKCS1_SHA256,
            &[by::RSA_PKCS1_2048_8192_SHA256],
        ),
    ],
};

/// The random bytes of a handshake: the system's, through ring.
#[derive(Debug)]
struct Random;

impl SecureRandom for Random {
    fn fill(&self, bytes: &mut [u8]) -> Result<(), GetRandomFailed> {
        let system = ring::rand::SystemRandom::new();
        ring::rand::SecureRandom::fill(&system, bytes).map_err(|_| GetRandomFailed)
    }
}

/// A request has no certificate of its own, so no key is ever read.
#[derive(Debug)]
struct NoKey;

impl KeyProvider for NoKey {
    fn load_private_key(&self, _: PrivateKeyDer<'static>) -> Result<Arc<dyn SigningKey>, Error> {
        Err(Error::General("no key is read here".to_owned()))
    }
}
