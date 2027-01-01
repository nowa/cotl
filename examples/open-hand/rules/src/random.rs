//! The numbers of a game. They come from its seed and from nothing else.

/// A generator of numbers (SplitMix64). Its whole state is one number, which a saved game holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Random(pub u64);

impl Random {
    fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = self.0;
        let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number below `bound`, each as likely as the other. `bound` is 1 or more.
    pub fn below(&mut self, bound: u64) -> u64 {
        // The lowest numbers would come once more often than the others, so they are drawn again.
        let uneven = bound.wrapping_neg() % bound;
        loop {
            let drawn = self.draw();
            if drawn >= uneven {
                return drawn % bound;
            }
        }
    }
}
