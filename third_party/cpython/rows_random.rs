// SPDX-License-Identifier: PSF-2.0 AND BSD-3-Clause
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation
// SPDX-FileCopyrightText: Copyright (C) 1997 - 2002, Makoto Matsumoto and Takuji Nishimura

//! `PyRandom`'s Mersenne Twister (`init_genrand`, `init_by_array`, `next`
//! and `random`) is derived from CPython 3.12's Modules/_randommodule.c,
//! whose MT19937 is Copyright (C) 1997 - 2002, Makoto Matsumoto and Takuji
//! Nishimura, All rights reserved, under the licence in
//! third_party/licenses/MT19937-LICENSE.txt; its seeding by a str's SHA-512
//! (`seed`, version 2), `randrange`, `randint`, `choice` and `below`
//! (`_randbelow_with_getrandbits`) from Lib/random.py, and its `bits` from
//! _randommodule.c's `getrandbits`, Copyright (c) 2001 Python Software
//! Foundation; All Rights Reserved; under the PSF License Agreement; as
//! third_party/licenses/README.md says.

/// Python's `random.Random`, as CPython draws it: the Mersenne Twister,
/// seeded by a str as `random.seed(str)` seeds it (version 2), so that the
/// random pictures are rows/testing.py's and the random gaps a Python
/// test's.
pub struct PyRandom {
    state: [u32; 624],
    index: usize,
}

impl PyRandom {
    const N: usize = 624;

    /// Seeded as `random.Random(seed)`: by the int of `seed`'s UTF-8 bytes
    /// followed by their SHA-512, big-endian, its 32-bit words least
    /// significant first (`init_by_array`).
    pub fn new(seed: &str) -> PyRandom {
        use sha2::Digest;
        let mut bytes = seed.as_bytes().to_vec();
        bytes.extend(sha2::Sha512::digest(seed.as_bytes()));
        let mut key = Vec::new();
        let mut end = bytes.len();
        while end > 0 {
            let start = end.saturating_sub(4);
            key.push(
                bytes[start..end]
                    .iter()
                    .fold(0u32, |w, b| (w << 8) | u32::from(*b)),
            );
            end = start;
        }
        while key.len() > 1 && key.last() == Some(&0) {
            key.pop();
        }
        let mut random = PyRandom {
            state: [0; 624],
            index: Self::N,
        };
        random.init_by_array(&key);
        random
    }

    fn init_genrand(&mut self, seed: u32) {
        self.state[0] = seed;
        for i in 1..Self::N {
            let prev = self.state[i - 1];
            self.state[i] = 1812433253u32
                .wrapping_mul(prev ^ (prev >> 30))
                .wrapping_add(i as u32);
        }
        self.index = Self::N;
    }

    fn init_by_array(&mut self, key: &[u32]) {
        self.init_genrand(19650218);
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..Self::N.max(key.len()) {
            let prev = self.state[i - 1];
            self.state[i] = (self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1664525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= Self::N {
                self.state[0] = self.state[Self::N - 1];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..Self::N - 1 {
            let prev = self.state[i - 1];
            self.state[i] = (self.state[i] ^ (prev ^ (prev >> 30)).wrapping_mul(1566083941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= Self::N {
                self.state[0] = self.state[Self::N - 1];
                i = 1;
            }
        }
        self.state[0] = 0x8000_0000;
    }

    /// The next 32 random bits (`genrand_uint32`).
    fn next(&mut self) -> u32 {
        const M: usize = 397;
        if self.index >= Self::N {
            for k in 0..Self::N {
                let y =
                    (self.state[k] & 0x8000_0000) | (self.state[(k + 1) % Self::N] & 0x7fff_ffff);
                let mag = if y & 1 == 1 { 0x9908_b0df } else { 0 };
                self.state[k] = self.state[(k + M) % Self::N] ^ (y >> 1) ^ mag;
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

    /// `random()`: a float in [0, 1) of 53 random bits.
    pub fn random(&mut self) -> f64 {
        let a = f64::from(self.next() >> 5);
        let b = f64::from(self.next() >> 6);
        (a * 67108864.0 + b) * (1.0 / 9007199254740992.0)
    }

    /// `getrandbits(k)`, for k from 1 to 32.
    pub fn bits(&mut self, k: u32) -> u32 {
        self.next() >> (32 - k)
    }

    /// `_randbelow(n)`: below `n`, by drawing `n.bit_length()` bits again
    /// while they are at or past it.
    fn below(&mut self, n: u32) -> u32 {
        let k = 32 - n.leading_zeros();
        loop {
            let r = self.bits(k);
            if r < n {
                return r;
            }
        }
    }

    /// `randint(a, b)`.
    pub fn randint(&mut self, a: u32, b: u32) -> u32 {
        a + self.below(b - a + 1)
    }

    /// `randrange(start, stop, step)`, for a step above 0: one of start,
    /// start + step, ... below `stop`.
    pub fn randrange(&mut self, start: i64, stop: i64, step: i64) -> i64 {
        let n = (stop - start + step - 1) / step;
        start + step * i64::from(self.below(u32::try_from(n).expect("a range of 32 bits")))
    }

    /// `choice(items)`.
    pub fn choice<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u32) as usize]
    }
}
