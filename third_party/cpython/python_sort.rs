// SPDX-License-Identifier: PSF-2.0
// SPDX-FileCopyrightText: Copyright (c) 2001 Python Software Foundation

//! CPython 3.12's `list.sort` (Objects/listobject.c, `list_sort_impl`), by
//! a `<` of its keys alone, as Python's `sorted(..., key=...)` orders them:
//! its runs (`count_run`), a run short of `minrun` extended by binary
//! insertion (`binarysort`), the runs merged as powersort places them
//! (`found_new_run`, `powerloop`, `merge_force_collapse`), and each merge
//! from the lower end or the higher (`merge_lo`, `merge_hi`), galloping
//! where one run keeps winning (`gallop_left`, `gallop_right`,
//! `min_gallop`). Where `<` is a total order, any stable sort agrees with
//! it; where it isn't, as of keys that hold a NaN, the order is the
//! algorithm's, which this follows step for step, so that the words of
//! what a verdict lists are in Python's order whatever its figures.
//! voltages_reading_rust_test holds it to the interpreter's `sorted`, of
//! the orders that python_sort_cases.py writes as a build action.
//!
//! Derived from CPython 3.12's Objects/listobject.c (`list_sort_impl`,
//! `count_run`, `binarysort`, `gallop_left`, `gallop_right`, `merge_lo`,
//! `merge_hi`, `merge_at`, `powerloop`, `found_new_run`,
//! `merge_force_collapse`, `merge_compute_minrun`), Copyright (c) 2001
//! Python Software Foundation; All Rights Reserved; under the PSF License
//! Agreement, as third_party/licenses/README.md says.

/// The least number of wins in a row before a merge gallops.
const MIN_GALLOP: usize = 7;

/// A pending run: where it starts, how long it is, and its powersort power.
#[derive(Clone, Copy, Debug)]
struct Run {
    base: usize,
    len: usize,
    power: u32,
}

struct Merge<'a, T, F: Fn(&T, &T) -> bool> {
    items: &'a mut [T],
    lt: F,
    min_gallop: usize,
    pending: Vec<Run>,
}

/// `items` sorted as CPython 3.12's `list.sort` sorts them, by `lt`.
pub fn sort<T: Clone, F: Fn(&T, &T) -> bool>(items: &mut [T], lt: F) {
    let n = items.len();
    if n < 2 {
        return;
    }
    let mut ms = Merge {
        items,
        lt,
        min_gallop: MIN_GALLOP,
        pending: Vec::new(),
    };
    let mut lo = 0;
    let mut remaining = n;
    let minrun = compute_minrun(remaining);
    while remaining > 0 {
        let (mut run, descending) = ms.count_run(lo, lo + remaining);
        if descending {
            ms.items[lo..lo + run].reverse();
        }
        if run < minrun {
            let force = remaining.min(minrun);
            ms.binarysort(lo, lo + force, lo + run);
            run = force;
        }
        ms.found_new_run(run, n);
        ms.pending.push(Run {
            base: lo,
            len: run,
            power: 0,
        });
        lo += run;
        remaining -= run;
    }
    ms.force_collapse();
}

/// `merge_compute_minrun`.
fn compute_minrun(mut n: usize) -> usize {
    let mut r = 0;
    while n >= 64 {
        r |= n & 1;
        n >>= 1;
    }
    n + r
}

/// `powerloop`: the powersort power of the boundary between the run of
/// `n1` from `s1` and the next of `n2`, of a list of `n`.
fn powerloop(s1: usize, n1: usize, n2: usize, n: usize) -> u32 {
    let mut result = 0;
    let mut a = 2 * s1 + n1;
    let mut b = a + n1 + n2;
    loop {
        result += 1;
        if a >= n {
            a -= n;
            b -= n;
        } else if b >= n {
            break;
        }
        a <<= 1;
        b <<= 1;
    }
    result
}

impl<T: Clone, F: Fn(&T, &T) -> bool> Merge<'_, T, F> {
    fn lt_at(&self, a: usize, b: usize) -> bool {
        (self.lt)(&self.items[a], &self.items[b])
    }

    /// `count_run` (3.12): the length of the run from `lo`, and whether it
    /// strictly descends.
    fn count_run(&self, lo: usize, hi: usize) -> (usize, bool) {
        let mut at = lo + 1;
        if at == hi {
            return (1, false);
        }
        let mut n = 2;
        if self.lt_at(at, at - 1) {
            at += 1;
            while at < hi {
                if !self.lt_at(at, at - 1) {
                    break;
                }
                at += 1;
                n += 1;
            }
            (n, true)
        } else {
            at += 1;
            while at < hi {
                if self.lt_at(at, at - 1) {
                    break;
                }
                at += 1;
                n += 1;
            }
            (n, false)
        }
    }

    /// `binarysort`: `[lo, hi)` sorted, `[lo, start)` being so already.
    fn binarysort(&mut self, lo: usize, hi: usize, mut start: usize) {
        if lo == start {
            start += 1;
        }
        while start < hi {
            let pivot = self.items[start].clone();
            let mut l = lo;
            let mut r = start;
            loop {
                let p = l + ((r - l) >> 1);
                if (self.lt)(&pivot, &self.items[p]) {
                    r = p;
                } else {
                    l = p + 1;
                }
                if l >= r {
                    break;
                }
            }
            let mut p = start;
            while p > l {
                self.items[p] = self.items[p - 1].clone();
                p -= 1;
            }
            self.items[l] = pivot;
            start += 1;
        }
    }

    /// `found_new_run`: merges the pending runs that powersort puts before
    /// a run of `n2`, and records the power of the boundary before it.
    fn found_new_run(&mut self, n2: usize, n: usize) {
        if let Some(last) = self.pending.last().copied() {
            let power = powerloop(last.base, last.len, n2, n);
            while self.pending.len() > 1 && self.pending[self.pending.len() - 2].power > power {
                self.merge_at(self.pending.len() - 2);
            }
            let at = self.pending.len() - 1;
            self.pending[at].power = power;
        }
    }

    /// `merge_force_collapse`.
    fn force_collapse(&mut self) {
        while self.pending.len() > 1 {
            let mut n = self.pending.len() - 2;
            if n > 0 && self.pending[n - 1].len < self.pending[n + 1].len {
                n -= 1;
            }
            self.merge_at(n);
        }
    }

    /// `merge_at`: the pending runs `i` and `i + 1` merged.
    fn merge_at(&mut self, i: usize) {
        let mut base_a = self.pending[i].base;
        let mut na = self.pending[i].len;
        let base_b = self.pending[i + 1].base;
        let mut nb = self.pending[i + 1].len;
        self.pending[i].len = na + nb;
        self.pending.remove(i + 1);
        let key = self.items[base_b].clone();
        let k = self.gallop_right(&key, base_a, na, 0);
        base_a += k;
        na -= k;
        if na == 0 {
            return;
        }
        let key = self.items[base_a + na - 1].clone();
        nb = self.gallop_left(&key, base_b, nb, nb - 1);
        if nb == 0 {
            return;
        }
        if na <= nb {
            self.merge_lo(base_a, na, base_b, nb);
        } else {
            self.merge_hi(base_a, na, base_b, nb);
        }
    }

    /// `gallop_left`: where `key` belongs in the sorted `n` from `base`,
    /// left of any equal to it, from `hint`.
    fn gallop_left(&self, key: &T, base: usize, n: usize, hint: usize) -> usize {
        self.gallop_left_in(key, &self.items[base..base + n], hint)
    }

    fn gallop_left_in(&self, key: &T, a: &[T], hint: usize) -> usize {
        let n = a.len();
        let lt = &self.lt;
        let mut lastofs: isize = 0;
        let mut ofs: isize = 1;
        if lt(&a[hint], key) {
            let maxofs = (n - hint) as isize;
            while ofs < maxofs {
                if lt(&a[hint + ofs as usize], key) {
                    lastofs = ofs;
                    ofs = (ofs << 1) + 1;
                } else {
                    break;
                }
            }
            if ofs > maxofs {
                ofs = maxofs;
            }
            lastofs += hint as isize;
            ofs += hint as isize;
        } else {
            let maxofs = (hint + 1) as isize;
            while ofs < maxofs {
                if lt(&a[hint - ofs as usize], key) {
                    break;
                }
                lastofs = ofs;
                ofs = (ofs << 1) + 1;
            }
            if ofs > maxofs {
                ofs = maxofs;
            }
            let k = lastofs;
            lastofs = hint as isize - ofs;
            ofs = hint as isize - k;
        }
        lastofs += 1;
        while lastofs < ofs {
            let m = lastofs + ((ofs - lastofs) >> 1);
            if lt(&a[m as usize], key) {
                lastofs = m + 1;
            } else {
                ofs = m;
            }
        }
        ofs as usize
    }

    /// `gallop_right`: where `key` belongs in the sorted `n` from `base`,
    /// right of any equal to it, from `hint`.
    fn gallop_right(&self, key: &T, base: usize, n: usize, hint: usize) -> usize {
        self.gallop_right_in(key, &self.items[base..base + n], hint)
    }

    fn gallop_right_in(&self, key: &T, a: &[T], hint: usize) -> usize {
        let n = a.len();
        let lt = &self.lt;
        let mut lastofs: isize = 0;
        let mut ofs: isize = 1;
        if lt(key, &a[hint]) {
            let maxofs = (hint + 1) as isize;
            while ofs < maxofs {
                if lt(key, &a[hint - ofs as usize]) {
                    lastofs = ofs;
                    ofs = (ofs << 1) + 1;
                } else {
                    break;
                }
            }
            if ofs > maxofs {
                ofs = maxofs;
            }
            let k = lastofs;
            lastofs = hint as isize - ofs;
            ofs = hint as isize - k;
        } else {
            let maxofs = (n - hint) as isize;
            while ofs < maxofs {
                if lt(key, &a[hint + ofs as usize]) {
                    break;
                }
                lastofs = ofs;
                ofs = (ofs << 1) + 1;
            }
            if ofs > maxofs {
                ofs = maxofs;
            }
            lastofs += hint as isize;
            ofs += hint as isize;
        }
        lastofs += 1;
        while lastofs < ofs {
            let m = lastofs + ((ofs - lastofs) >> 1);
            if lt(key, &a[m as usize]) {
                ofs = m;
            } else {
                lastofs = m + 1;
            }
        }
        ofs as usize
    }

    /// `merge_lo`: the run of `na` from `pa` merged with the following one
    /// of `nb` from `pb`, `na <= nb`, through a copy of the first.
    fn merge_lo(&mut self, pa: usize, na: usize, pb: usize, nb: usize) {
        let a: Vec<T> = self.items[pa..pa + na].to_vec();
        let mut ai = 0;
        let mut na = na;
        let mut bi = pb;
        let mut nb = nb;
        let mut dest = pa;
        self.items[dest] = self.items[bi].clone();
        dest += 1;
        bi += 1;
        nb -= 1;
        if nb == 0 {
            return self.finish_lo(&a, ai, na, dest);
        }
        if na == 1 {
            return self.copy_b_lo(&a, ai, bi, nb, dest);
        }
        let mut min_gallop = self.min_gallop;
        loop {
            let mut acount = 0;
            let mut bcount = 0;
            loop {
                if (self.lt)(&self.items[bi], &a[ai]) {
                    self.items[dest] = self.items[bi].clone();
                    dest += 1;
                    bi += 1;
                    bcount += 1;
                    acount = 0;
                    nb -= 1;
                    if nb == 0 {
                        return self.finish_lo(&a, ai, na, dest);
                    }
                    if bcount >= min_gallop {
                        break;
                    }
                } else {
                    self.items[dest] = a[ai].clone();
                    dest += 1;
                    ai += 1;
                    acount += 1;
                    bcount = 0;
                    na -= 1;
                    if na == 1 {
                        return self.copy_b_lo(&a, ai, bi, nb, dest);
                    }
                    if acount >= min_gallop {
                        break;
                    }
                }
            }
            min_gallop += 1;
            loop {
                min_gallop -= usize::from(min_gallop > 1);
                self.min_gallop = min_gallop;
                let key = self.items[bi].clone();
                let k = self.gallop_right_in(&key, &a[ai..ai + na], 0);
                acount = k;
                if k > 0 {
                    self.items[dest..dest + k].clone_from_slice(&a[ai..ai + k]);
                    dest += k;
                    ai += k;
                    na -= k;
                    if na == 1 {
                        return self.copy_b_lo(&a, ai, bi, nb, dest);
                    }
                    if na == 0 {
                        return self.finish_lo(&a, ai, na, dest);
                    }
                }
                self.items[dest] = self.items[bi].clone();
                dest += 1;
                bi += 1;
                nb -= 1;
                if nb == 0 {
                    return self.finish_lo(&a, ai, na, dest);
                }
                let key = a[ai].clone();
                let k = self.gallop_left(&key, bi, nb, 0);
                bcount = k;
                if k > 0 {
                    for j in 0..k {
                        self.items[dest + j] = self.items[bi + j].clone();
                    }
                    dest += k;
                    bi += k;
                    nb -= k;
                    if nb == 0 {
                        return self.finish_lo(&a, ai, na, dest);
                    }
                }
                self.items[dest] = a[ai].clone();
                dest += 1;
                ai += 1;
                na -= 1;
                if na == 1 {
                    return self.copy_b_lo(&a, ai, bi, nb, dest);
                }
                if acount < MIN_GALLOP && bcount < MIN_GALLOP {
                    break;
                }
            }
            min_gallop += 1;
            self.min_gallop = min_gallop;
        }
    }

    /// `merge_lo`'s end: what is left of the copy of a, at `dest`.
    fn finish_lo(&mut self, a: &[T], ai: usize, na: usize, dest: usize) {
        self.items[dest..dest + na].clone_from_slice(&a[ai..ai + na]);
    }

    /// `merge_lo`'s `CopyB`: the rest of b, then a's last.
    fn copy_b_lo(&mut self, a: &[T], ai: usize, bi: usize, nb: usize, dest: usize) {
        for j in 0..nb {
            self.items[dest + j] = self.items[bi + j].clone();
        }
        self.items[dest + nb] = a[ai].clone();
    }

    /// `merge_hi`: the run of `na` from `pa` merged with the following one
    /// of `nb` from `pb`, `na > nb`, from the high end, through a copy of
    /// the second. Each place is one past the last of what is left, so
    /// that none goes below nought.
    fn merge_hi(&mut self, pa: usize, na: usize, pb: usize, nb: usize) {
        let b: Vec<T> = self.items[pb..pb + nb].to_vec();
        let mut dest = pb + nb;
        let mut ae = pa + na;
        let mut be = nb;
        let mut na = na;
        let mut nb = nb;
        self.items[dest - 1] = self.items[ae - 1].clone();
        dest -= 1;
        ae -= 1;
        na -= 1;
        if na == 0 {
            return self.finish_hi(&b, be, nb, dest);
        }
        if nb == 1 {
            return self.copy_a_hi(&b, be, ae, na, dest);
        }
        let mut min_gallop = self.min_gallop;
        loop {
            let mut acount = 0;
            let mut bcount = 0;
            loop {
                if (self.lt)(&b[be - 1], &self.items[ae - 1]) {
                    self.items[dest - 1] = self.items[ae - 1].clone();
                    dest -= 1;
                    ae -= 1;
                    acount += 1;
                    bcount = 0;
                    na -= 1;
                    if na == 0 {
                        return self.finish_hi(&b, be, nb, dest);
                    }
                    if acount >= min_gallop {
                        break;
                    }
                } else {
                    self.items[dest - 1] = b[be - 1].clone();
                    dest -= 1;
                    be -= 1;
                    bcount += 1;
                    acount = 0;
                    nb -= 1;
                    if nb == 1 {
                        return self.copy_a_hi(&b, be, ae, na, dest);
                    }
                    if bcount >= min_gallop {
                        break;
                    }
                }
            }
            min_gallop += 1;
            loop {
                min_gallop -= usize::from(min_gallop > 1);
                self.min_gallop = min_gallop;
                let key = b[be - 1].clone();
                let k = na - self.gallop_right(&key, pa, na, na - 1);
                acount = k;
                if k > 0 {
                    for j in 1..=k {
                        self.items[dest - j] = self.items[ae - j].clone();
                    }
                    dest -= k;
                    ae -= k;
                    na -= k;
                    if na == 0 {
                        return self.finish_hi(&b, be, nb, dest);
                    }
                }
                self.items[dest - 1] = b[be - 1].clone();
                dest -= 1;
                be -= 1;
                nb -= 1;
                if nb == 1 {
                    return self.copy_a_hi(&b, be, ae, na, dest);
                }
                let key = self.items[ae - 1].clone();
                let k = nb - self.gallop_left_in(&key, &b[..nb], nb - 1);
                bcount = k;
                if k > 0 {
                    for j in 1..=k {
                        self.items[dest - j] = b[be - j].clone();
                    }
                    dest -= k;
                    be -= k;
                    nb -= k;
                    if nb == 1 {
                        return self.copy_a_hi(&b, be, ae, na, dest);
                    }
                    if nb == 0 {
                        return self.finish_hi(&b, be, nb, dest);
                    }
                }
                self.items[dest - 1] = self.items[ae - 1].clone();
                dest -= 1;
                ae -= 1;
                na -= 1;
                if na == 0 {
                    return self.finish_hi(&b, be, nb, dest);
                }
                if acount < MIN_GALLOP && bcount < MIN_GALLOP {
                    break;
                }
            }
            min_gallop += 1;
            self.min_gallop = min_gallop;
        }
    }

    /// `merge_hi`'s end: what is left of the copy of b, below `dest`.
    fn finish_hi(&mut self, b: &[T], be: usize, nb: usize, dest: usize) {
        for j in 0..nb {
            self.items[dest - nb + j] = b[be - nb + j].clone();
        }
    }

    /// `merge_hi`'s `CopyA`: the rest of a moved up, then b's first below
    /// it.
    fn copy_a_hi(&mut self, b: &[T], be: usize, ae: usize, na: usize, dest: usize) {
        for j in 1..=na {
            self.items[dest - j] = self.items[ae - j].clone();
        }
        self.items[dest - na - 1] = b[be - 1].clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_total_order_sorts_stably() {
        let mut items: Vec<(i32, usize)> = (0..500).map(|k| ((k * 7919 % 13) as i32, k)).collect();
        let mut expected = items.clone();
        expected.sort_by_key(|&(key, _)| key);
        sort(&mut items, |a, b| a.0 < b.0);
        assert_eq!(items, expected);
    }
}
