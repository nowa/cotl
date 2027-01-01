//! zstd's format (RFC 8878): every frame that the reference writes at its levels 1 to 19
//! without a dictionary, and skippable frames. A frame that names a dictionary is refused, and
//! so are the older formats of the reference and a window above 8 MiB.

mod bits;
mod decode;
mod fse;
mod huffman;
mod xxhash;

pub(super) use decode::frames;

/// The largest window that is read: what RFC 9659 asks every decoder to have, and the largest
/// that the reference's levels 1 to 19 write.
const WINDOW_MAX: u64 = 8 << 20;
