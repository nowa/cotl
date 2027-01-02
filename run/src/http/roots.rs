//! The certificates that are trusted from the start: those of the system, or those of the
//! file that `SSL_CERT_FILE` names.

use std::fs;

/// Some of them, as they lie there.
pub(super) enum Found {
    /// A file with any number of them.
    Pem(Vec<u8>),
    /// One of a keychain.
    #[cfg(target_os = "macos")]
    Der(Vec<u8>),
}

/// The variable that names a file of them in place of the system's.
const VARIABLE: &str = "SSL_CERT_FILE";

/// Where the systems have theirs. The first file that is there is the one.
#[cfg(not(target_os = "macos"))]
const FILES: [&str; 4] = [
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
];

/// All of them, or why they cannot be read.
pub(super) fn found() -> Result<Vec<Found>, String> {
    if let Some(file) = std::env::var_os(VARIABLE).filter(|file| !file.is_empty()) {
        let read = fs::read(&file).map(|pem| vec![Found::Pem(pem)]);
        return read.map_err(|error| {
            let file = file.to_string_lossy();
            format!("the certificates of `{VARIABLE}`, {file}, cannot be read: {error}")
        });
    }
    of_system()
}

#[cfg(not(target_os = "macos"))]
fn of_system() -> Result<Vec<Found>, String> {
    let read = FILES.iter().find_map(|file| fs::read(file).ok());
    Ok(read.map(Found::Pem).into_iter().collect())
}

#[cfg(target_os = "macos")]
fn of_system() -> Result<Vec<Found>, String> {
    let trusted = crate::sys::keychain::trusted()?;
    Ok(trusted.into_iter().map(Found::Der).collect())
}

/// What is said where there is none.
pub(super) fn none() -> String {
    format!("no root certificate was found: `{VARIABLE}` names a PEM file that has some")
}
