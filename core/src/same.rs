//! Whether the files of a run that was put away are still the same ([`crate::Run::save`]).
//!
//! Each file has a hash from when it is loaded, so the hash has to cost next to nothing. SHA-256
//! would add some hundredths to the loading. This one tells files apart that were changed, by
//! whatever happened to them. It is no defence against somebody who looks for two texts with
//! one hash, and needs to be none: who may change the file says what the run does by the file
//! itself.

use crate::form::Form;
use std::fmt::Write as _;

/// Two lanes of 64 bits. Each takes every word of the text, and no step of a lane gives one
/// result for two words, so two texts that differ in one word have two hashes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hash([u64; 2]);

impl Default for Hash {
    fn default() -> Self {
        Self([0x243f_6a88_85a3_08d3, 0x1319_8a2e_0370_7344])
    }
}

/// Odd numbers, so that no multiplication by them loses anything.
const BY: [u64; 2] = [0x9e37_79b9_7f4a_7c15, 0xc2b2_ae3d_27d4_eb4f];

impl Hash {
    /// The hash of a file by its name and its text.
    pub(crate) fn of(name: &str, text: &str) -> Self {
        let mut hash = Self::default();
        hash.text(name);
        hash.text(text);
        hash
    }

    /// The hash of a file with all that it uses, each after the files that it uses itself.
    pub(crate) fn of_all(forms: &[Form]) -> Self {
        let mut all = Self::default();
        for form in forms {
            let Self([one, other]) = form.hash;
            all.word(one);
            all.word(other);
        }
        all
    }

    fn word(&mut self, word: u64) {
        let [one, other] = &mut self.0;
        *one = (*one ^ word).wrapping_mul(BY[0]);
        *one ^= *one >> 32;
        *other = (*other ^ word).wrapping_mul(BY[1]);
        *other ^= *other >> 29;
    }

    /// Takes a text with its length behind it, so that a name and a text cannot be cut
    /// elsewhere and give the same.
    fn text(&mut self, text: &str) {
        let (words, rest) = text.as_bytes().as_chunks::<8>();
        for word in words {
            self.word(u64::from_le_bytes(*word));
        }
        let mut last = [0; 8];
        last[..rest.len()].copy_from_slice(rest);
        self.word(u64::from_le_bytes(last));
        self.word(text.len() as u64);
    }

    /// Writes it in 32 hexadecimal digits.
    pub(crate) fn write(self, out: &mut String) {
        let Self([one, other]) = self;
        let _ = write!(out, "{one:016x}{other:016x}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::HashSet;

    fn said(name: &str, text: &str) -> String {
        let mut out = String::new();
        Hash::of(name, text).write(&mut out);
        out
    }

    #[test]
    fn a_hash_is_the_same_for_ever() {
        // What a version of cotl put away, each later one has to know again.
        assert_eq!(said("", ""), "ea8ba8cddc62392fa1733c5b9e978377");
        assert_eq!(
            said("a.cotl", "action main() { wait 1s }\n"),
            "c75733e76436e790ba8a9e382da21998"
        );
    }

    #[test]
    fn two_texts_have_two_hashes() {
        let text = "action main() {\n  let all = [1, 2, 3]\n  wait 10m\n  out.print all\n}\n";
        let mut seen = HashSet::default();
        let mut add = |name: &str, text: &str| {
            let hash = Hash::of(name, text);
            // Each lane tells them apart by itself.
            assert!(
                seen.insert((0, hash.0[0])) && seen.insert((1, hash.0[1])),
                "{name} {text}"
            );
        };
        add("a.cotl", text);
        // Another name, a part that went from the text to the name, and ends that are cut.
        add("b.cotl", text);
        add("a.cotla", &text[1..]);
        for end in 0..text.len() {
            add("a.cotl", &text[..end]);
        }
        // Another character at each place, one more, and a pair that changed places.
        for at in 0..text.len() {
            let (before, after) = text.split_at(at);
            add("a.cotl", &format!("{before}x{after}"));
            if !after.starts_with('0') {
                add("a.cotl", &format!("{before}0{}", &after[1..]));
            }
            let mut turned = after.as_bytes().to_vec();
            if turned.len() > 1 && turned[0] != turned[1] {
                turned.swap(0, 1);
                add(
                    "a.cotl",
                    &format!("{before}{}", String::from_utf8(turned).unwrap()),
                );
            }
        }
        // Ends of zeros are told by the length alone.
        for count in 0..40 {
            add("zero", &"\0".repeat(count));
        }
    }
}
