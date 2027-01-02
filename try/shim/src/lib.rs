//! The keychains alone.
pub mod http { pub(crate) mod trust; }
pub mod sys { pub(crate) mod keychain; }
pub fn all() -> Result<Vec<Vec<u8>>, String> { sys::keychain::trusted() }
