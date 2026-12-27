//! What `cotl-rules` and `cotl-std` take of `cotl_core::tools`, as they take it: the two ask
//! for a compatible version of `cotl-core`, so these stay as they are while versions begin
//! with 0.1. A name that one of the two takes anew is added here.

use cotl_core::Value;
use cotl_core::tools::{kept_size, sha256};

#[test]
fn what_the_other_crates_take_is_as_they_take_it() {
    let size: fn(&Value, u64) -> Option<u64> = kept_size;
    assert_eq!(size(&Value::text("four"), 100), Some(6));
    let sum: fn(&[u8]) -> String = sha256;
    assert!(sum(b"").starts_with("e3b0c442"));
}
