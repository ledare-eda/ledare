// SPDX-License-Identifier: PSF-2.0 AND BSD-3-Clause
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation
// SPDX-FileCopyrightText: Copyright (C) 1997 - 2002, Makoto Matsumoto and Takuji Nishimura

//! Python's random numbers, from which the seeded tests of the lowering's
//! crates draw their cases (proposals/done/lowering_in_rust.md,
//! "Exactness", "Seeded cases"): CPython's `random.Random`, its Mersenne
//! Twister seeded by an int below 2^32, and its `getrandbits`, `randrange`,
//! `randint` and `random` as CPython 3.12 computes them, so that a seed
//! gives a test the cases that it gives in Python, in the same order, one
//! generator for every crate's tests. Testonly: no lowering draws a random
//! number.
//!
//! The Mersenne Twister (`new`'s `init_genrand` and `init_by_array`,
//! `word` and `random`) is derived from CPython 3.12's
//! Modules/_randommodule.c, whose MT19937 is Copyright (C) 1997 - 2002,
//! Makoto Matsumoto and Takuji Nishimura, All rights reserved, under the
//! licence in third_party/licenses/MT19937-LICENSE.txt; its seeding by an
//! int (`random_seed`) and `getrandbits` from the same file, and
//! `randrange`, `randint` and `below` from Lib/random.py
//! (`_randbelow_with_getrandbits`), Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement; as
//! third_party/licenses/README.md says.

/// The words of the Mersenne Twister's state.
const WORDS: usize = 624;

/// Python's `random.Random(seed)`.
pub struct Random {
    state: [u32; WORDS],
    index: usize,
}

impl Random {
    /// The generator that `random.Random(seed)` makes: CPython's
    /// `init_by_array` of the seed's one word.
    pub fn new(seed: u32) -> Random {
        let mut state = [0_u32; WORDS];
        state[0] = 19_650_218;
        for i in 1..WORDS {
            let previous = state[i - 1] ^ (state[i - 1] >> 30);
            state[i] = 1_812_433_253_u32
                .wrapping_mul(previous)
                .wrapping_add(i as u32);
        }
        let mut i = 1;
        for _ in 0..WORDS {
            let previous = state[i - 1] ^ (state[i - 1] >> 30);
            state[i] = (state[i] ^ previous.wrapping_mul(1_664_525)).wrapping_add(seed);
            i += 1;
            if i >= WORDS {
                state[0] = state[WORDS - 1];
                i = 1;
            }
        }
        for _ in 0..WORDS - 1 {
            let previous = state[i - 1] ^ (state[i - 1] >> 30);
            state[i] = (state[i] ^ previous.wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= WORDS {
                state[0] = state[WORDS - 1];
                i = 1;
            }
        }
        state[0] = 0x8000_0000;
        Random {
            state,
            index: WORDS,
        }
    }

    /// The next word, CPython's `genrand_uint32`.
    fn word(&mut self) -> u32 {
        if self.index >= WORDS {
            for k in 0..WORDS {
                let y = (self.state[k] & 0x8000_0000) | (self.state[(k + 1) % WORDS] & 0x7fff_ffff);
                let mut next = self.state[(k + 397) % WORDS] ^ (y >> 1);
                if y & 1 != 0 {
                    next ^= 0x9908_b0df;
                }
                self.state[k] = next;
            }
            self.index = 0;
        }
        let mut y = self.state[self.index];
        self.index += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// Python's `getrandbits(bits)`, for up to 128 bits: as many words as
    /// the bits fill, the least significant first, the last one's bits past
    /// `bits` dropped from its low end, as CPython draws them; none drawn
    /// for 0.
    pub fn getrandbits(&mut self, bits: u32) -> u128 {
        assert!(bits <= 128, "{bits} bits");
        let (mut value, mut left, mut shift) = (0_u128, bits, 0);
        while left > 0 {
            let mut word = self.word();
            if left < 32 {
                word >>= 32 - left;
            }
            value |= u128::from(word) << shift;
            left = left.saturating_sub(32);
            shift += 32;
        }
        value
    }

    /// Python's `_randbelow(n)`: as many bits as `n` has, drawn again until
    /// they are below `n`.
    fn below(&mut self, n: u128) -> u128 {
        let bits = u128::BITS - n.leading_zeros();
        loop {
            let r = self.getrandbits(bits);
            if r < n {
                return r;
            }
        }
    }

    /// Python's `randrange(start, stop, step)`, for a positive step, over
    /// any range of i64's numbers; it panics on an empty one, where Python
    /// raises.
    pub fn randrange(&mut self, start: i64, stop: i64, step: i64) -> i64 {
        self.drawn(start.into(), stop.into(), step.into())
    }

    /// Python's `randint(a, b)`, `randrange(a, b + 1)`.
    pub fn randint(&mut self, a: i64, b: i64) -> i64 {
        self.drawn(a.into(), i128::from(b) + 1, 1)
    }

    /// `randrange` in i128, as Python's ints compute it, where a range's
    /// width and a step's multiple may pass 64 bits though its numbers
    /// don't: at most 2^64 numbers, of 65 bits, and a step's multiple below
    /// 2^127.
    fn drawn(&mut self, start: i128, stop: i128, step: i128) -> i64 {
        assert!(step > 0, "step {step}");
        let n = (stop - start + step - 1).div_euclid(step);
        assert!(n > 0, "empty range in randrange({start}, {stop}, {step})");
        let n = u128::try_from(n).expect("a positive count");
        let drawn = i128::try_from(self.below(n)).expect("below 2^65");
        i64::try_from(start + step * drawn).expect("a number of the range, of 64 bits")
    }

    /// Python's `random()`: 53 bits of two words, by the same IEEE
    /// operations as CPython's.
    pub fn random(&mut self) -> f64 {
        let a = self.word() >> 5;
        let b = self.word() >> 6;
        (f64::from(a) * 67_108_864.0 + f64::from(b)) * (1.0 / 9_007_199_254_740_992.0)
    }
}

#[cfg(test)]
#[path = "py_random_tests.rs"]
mod tests;
