// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Canonical orthogonal planar region algebra in integer nanometers.
//!
//! A [`Region`] represents a finite union of non-empty axis-aligned rectangles
//! as a unique sorted sequence of disjoint vertical [`Slab`]s `[x0, x1]`, each
//! holding a non-empty sorted sequence of strictly disjoint merged
//! [`YInterval`]s `[y0, y1]` (`prev.y1 < next.y0`), with adjacent touching
//! slabs (`prev.x1 == next.x0`) having equal `y_intervals` coalesced.
//!
//! Because this decomposition is unique for any regular closed orthogonal set,
//! two regions have identical planar coverage iff their canonical slabs are
//! identical (`PartialEq`/`Eq`), independent of rectangle ordering or
//! horizontal-vs-vertical subdivision.

use std::fmt;

use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, RegionSlab, YInterval as YIntervalPb,
};

/// A non-empty vertical interval `[y0, y1]` in integer nm (`y0 < y1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct YInterval {
    pub y0: i64,
    pub y1: i64,
}

impl YInterval {
    /// Creates a checked non-empty y-interval (`y0 < y1`).
    pub fn new(y0: i64, y1: i64) -> Result<Self, RegionError> {
        if y0 < y1 {
            Ok(Self { y0, y1 })
        } else {
            Err(RegionError::InvalidInterval { y0, y1 })
        }
    }
}

/// One vertical slab `[x0, x1]` (`x0 < x1`) holding strictly disjoint sorted
/// merged y-intervals.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slab {
    pub x0: i64,
    pub x1: i64,
    pub y_intervals: Vec<YInterval>,
}

/// Why a region could not be built, decoded strictly, or transformed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegionError {
    /// An input rectangle has `x0 >= x1` or `y0 >= y1`.
    EmptyRect(Rect),
    /// A proto slab has `x0 >= x1` or no y-intervals.
    InvalidSlab { x0: i64, x1: i64 },
    /// A proto y-interval has `y0 >= y1`.
    InvalidInterval { y0: i64, y1: i64 },
    /// A proto region is valid geometrically but not strictly canonical.
    NonCanonical(String),
    /// A transform has a rotation not in `{0, 90, 180, 270}`.
    InvalidRotation(i32),
    /// Transforming a rectangle overflowed 64-bit integer nanometers.
    Overflow,
}

impl fmt::Display for RegionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RegionError::EmptyRect(rect) => write!(f, "empty rectangle in region: {rect}"),
            RegionError::InvalidSlab { x0, x1 } => {
                write!(f, "invalid region slab [{x0}, {x1}]")
            }
            RegionError::InvalidInterval { y0, y1 } => {
                write!(f, "invalid y-interval [{y0}, {y1}]")
            }
            RegionError::NonCanonical(reason) => {
                write!(f, "region proto is not canonical: {reason}")
            }
            RegionError::InvalidRotation(rot) => {
                write!(f, "rotation must be a multiple of 90, not {rot}")
            }
            RegionError::Overflow => {
                write!(f, "transforming region overflowed 64-bit coordinates")
            }
        }
    }
}

impl std::error::Error for RegionError {}

/// Canonical orthogonal region represented as coalesced vertical slabs.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Region {
    slabs: Vec<Slab>,
}

impl Region {
    /// The empty region.
    pub fn empty() -> Self {
        Self { slabs: Vec::new() }
    }

    /// The canonical vertical slabs of this region.
    pub fn slabs(&self) -> &[Slab] {
        &self.slabs
    }

    /// Builds the canonical region covering the single rectangle `[x0, x1] × [y0, y1]`.
    ///
    /// Rejects an empty rectangle (`x0 >= x1 || y0 >= y1`).
    pub fn from_bounds(x0: i64, y0: i64, x1: i64, y1: i64) -> Result<Self, RegionError> {
        let rect = Rect::new(x0, y0, x1, y1);
        if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
            return Err(RegionError::EmptyRect(rect));
        }
        Ok(build_canonical(&[rect]))
    }

    /// Builds the canonical region covering the union of `rects`.
    ///
    /// Rejects any empty rectangle (`x0 >= x1 || y0 >= y1`). An empty iterator
    /// yields [`Region::empty`].
    pub fn from_rects(rects: impl IntoIterator<Item = Rect>) -> Result<Self, RegionError> {
        let mut valid = Vec::new();
        for rect in rects {
            if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
                return Err(RegionError::EmptyRect(rect));
            }
            valid.push(rect);
        }
        Ok(build_canonical(&valid))
    }

    /// Returns the canonical union of `self` and `other`.
    pub fn union(&self, other: &Self) -> Self {
        if self.is_empty() {
            return other.clone();
        }
        if other.is_empty() {
            return self.clone();
        }
        let mut rects = Vec::with_capacity(self.rect_count() + other.rect_count());
        self.push_rects(&mut rects);
        other.push_rects(&mut rects);
        build_canonical(&rects)
    }

    /// Returns the exact canonical intersection of `self` with axis-aligned
    /// rectangle `rect`. Returns [`Region::empty`] if `rect` is empty or
    /// shares no positive-area interior with `self`.
    pub fn intersect_rect(&self, rect: &Rect) -> Self {
        if self.is_empty() || rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
            return Self::empty();
        }
        let start = self.slabs.partition_point(|slab| slab.x1 <= rect.x0);
        let mut slabs: Vec<Slab> = Vec::new();
        for slab in &self.slabs[start..] {
            if slab.x0 >= rect.x1 {
                break;
            }
            let x0 = slab.x0.max(rect.x0);
            let x1 = slab.x1.min(rect.x1);
            if x0 >= x1 {
                continue;
            }
            let y_start = slab.y_intervals.partition_point(|iv| iv.y1 <= rect.y0);
            let mut y_intervals: Vec<YInterval> = Vec::new();
            for iv in &slab.y_intervals[y_start..] {
                if iv.y0 >= rect.y1 {
                    break;
                }
                let y0 = iv.y0.max(rect.y0);
                let y1 = iv.y1.min(rect.y1);
                if y0 < y1 {
                    y_intervals.push(YInterval { y0, y1 });
                }
            }
            if y_intervals.is_empty() {
                continue;
            }
            push_coalesced_slab(&mut slabs, x0, x1, y_intervals);
        }
        Self { slabs }
    }

    /// Returns the exact canonical complement `outer \ self` (points inside
    /// `outer` that do not lie in `self`). Returns [`Region::empty`] if
    /// `outer` is empty.
    pub fn complement_in(&self, outer: &Rect) -> Self {
        if outer.x0 >= outer.x1 || outer.y0 >= outer.y1 {
            return Self::empty();
        }
        let full_y = vec![YInterval {
            y0: outer.y0,
            y1: outer.y1,
        }];
        let mut slabs: Vec<Slab> = Vec::new();
        let mut cur_x = outer.x0;
        let start = self.slabs.partition_point(|slab| slab.x1 <= outer.x0);
        for slab in &self.slabs[start..] {
            if slab.x0 >= outer.x1 {
                break;
            }
            let sx0 = slab.x0.max(outer.x0);
            let sx1 = slab.x1.min(outer.x1);
            if sx0 > cur_x {
                push_coalesced_slab(&mut slabs, cur_x, sx0, full_y.clone());
            }
            if sx0 < sx1 {
                let mut cur_y = outer.y0;
                let mut y_intervals: Vec<YInterval> = Vec::new();
                let y_start = slab.y_intervals.partition_point(|iv| iv.y1 <= outer.y0);
                for iv in &slab.y_intervals[y_start..] {
                    if iv.y0 >= outer.y1 {
                        break;
                    }
                    let iy0 = iv.y0.max(outer.y0);
                    let iy1 = iv.y1.min(outer.y1);
                    if iy0 > cur_y {
                        y_intervals.push(YInterval { y0: cur_y, y1: iy0 });
                    }
                    cur_y = cur_y.max(iy1);
                }
                if cur_y < outer.y1 {
                    y_intervals.push(YInterval {
                        y0: cur_y,
                        y1: outer.y1,
                    });
                }
                if !y_intervals.is_empty() {
                    push_coalesced_slab(&mut slabs, sx0, sx1, y_intervals);
                }
                cur_x = sx1;
            }
        }
        if cur_x < outer.x1 {
            push_coalesced_slab(&mut slabs, cur_x, outer.x1, full_y);
        }
        Self { slabs }
    }

    /// Returns the exact canonical intersection of `self` and `other`.
    pub fn intersect(&self, other: &Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::empty();
        }
        let mut slabs: Vec<Slab> = Vec::new();
        let mut i = 0usize;
        let mut j = 0usize;
        while i < self.slabs.len() && j < other.slabs.len() {
            let a = &self.slabs[i];
            let b = &other.slabs[j];
            let x0 = a.x0.max(b.x0);
            let x1 = a.x1.min(b.x1);
            if x0 < x1 {
                let mut y_intervals: Vec<YInterval> = Vec::new();
                let mut ia = 0usize;
                let mut ib = 0usize;
                while ia < a.y_intervals.len() && ib < b.y_intervals.len() {
                    let ya = a.y_intervals[ia];
                    let yb = b.y_intervals[ib];
                    let y0 = ya.y0.max(yb.y0);
                    let y1 = ya.y1.min(yb.y1);
                    if y0 < y1 {
                        y_intervals.push(YInterval { y0, y1 });
                    }
                    if ya.y1 < yb.y1 {
                        ia += 1;
                    } else {
                        ib += 1;
                    }
                }
                if !y_intervals.is_empty() {
                    push_coalesced_slab(&mut slabs, x0, x1, y_intervals);
                }
            }
            if a.x1 < b.x1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        Self { slabs }
    }

    /// Whether the open interior of `self` intersects the open interior of
    /// `rect` (strict positive-area overlap; shared boundary edges do not
    /// count).
    pub fn overlaps_interior_rect(&self, rect: &Rect) -> bool {
        if self.is_empty() || rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
            return false;
        }
        let start = self.slabs.partition_point(|slab| slab.x1 <= rect.x0);
        for slab in &self.slabs[start..] {
            if slab.x0 >= rect.x1 {
                break;
            }
            let y_start = slab.y_intervals.partition_point(|iv| iv.y1 <= rect.y0);
            if let Some(iv) = slab.y_intervals.get(y_start)
                && iv.y0 < rect.y1
            {
                return true;
            }
        }
        false
    }

    /// Returns a deterministic point `(x, y)` guaranteed to satisfy
    /// [`Region::contains_point`], or `None` if this region is empty.
    ///
    /// For a single rectangle this is its exact integer midpoint
    /// `(x0 + (x1 - x0) / 2, y0 + (y1 - y0) / 2)`. For a nonrectangular region
    /// it selects the midpoint of the largest-area canonical vertical slab
    /// rectangle, breaking area ties deterministically by smallest
    /// `(x0, y0, x1, y1)` coordinates so the point never lands in an empty
    /// notch.
    pub fn interior_point(&self) -> Option<(i64, i64)> {
        let mut best: Option<(u128, Rect)> = None;
        for slab in &self.slabs {
            let width = (i128::from(slab.x1) - i128::from(slab.x0)) as u128;
            for iv in &slab.y_intervals {
                let height = (i128::from(iv.y1) - i128::from(iv.y0)) as u128;
                let area = width.saturating_mul(height);
                let rect = Rect::new(slab.x0, iv.y0, slab.x1, iv.y1);
                if best.is_none_or(|(best_area, _)| area > best_area) {
                    best = Some((area, rect));
                }
            }
        }
        let (_, r) = best?;
        let dx = (i128::from(r.x1) - i128::from(r.x0)) / 2;
        let dy = (i128::from(r.y1) - i128::from(r.y0)) / 2;
        Some((
            (i128::from(r.x0) + dx) as i64,
            (i128::from(r.y0) + dy) as i64,
        ))
    }

    /// Whether the region covers zero area.
    pub fn is_empty(&self) -> bool {
        self.slabs.is_empty()
    }

    /// Whether the region is exactly one non-empty axis-aligned rectangle.
    pub fn is_rectangle(&self) -> bool {
        self.slabs.len() == 1 && self.slabs[0].y_intervals.len() == 1
    }

    /// Returns the single rectangle iff [`Region::is_rectangle`] is true.
    pub fn single_rect(&self) -> Option<Rect> {
        if !self.is_rectangle() {
            return None;
        }
        let slab = &self.slabs[0];
        let iv = slab.y_intervals[0];
        Some(Rect::new(slab.x0, iv.y0, slab.x1, iv.y1))
    }

    /// Returns the tight axis-aligned bounding box, or `None` if empty.
    pub fn bounds(&self) -> Option<Rect> {
        let first = self.slabs.first()?;
        let last = self.slabs.last()?;
        let mut y0 = i64::MAX;
        let mut y1 = i64::MIN;
        for slab in &self.slabs {
            if let Some(low) = slab.y_intervals.first() {
                y0 = y0.min(low.y0);
            }
            if let Some(high) = slab.y_intervals.last() {
                y1 = y1.max(high.y1);
            }
        }
        Some(Rect::new(first.x0, y0, last.x1, y1))
    }

    /// Iterates over the canonical disjoint rectangles making up this region.
    pub fn rects(&self) -> Vec<Rect> {
        let mut out = Vec::with_capacity(self.rect_count());
        self.push_rects(&mut out);
        out
    }

    fn rect_count(&self) -> usize {
        self.slabs.iter().map(|s| s.y_intervals.len()).sum()
    }

    fn push_rects(&self, out: &mut Vec<Rect>) {
        for slab in &self.slabs {
            for iv in &slab.y_intervals {
                out.push(Rect::new(slab.x0, iv.y0, slab.x1, iv.y1));
            }
        }
    }

    /// Closed planar membership: whether `(x, y)` lies inside or on the
    /// boundary of the region (invariant under all 8 orthogonal orientations
    /// and slab decompositions).
    pub fn contains_point(&self, x: i64, y: i64) -> bool {
        let start = self.slabs.partition_point(|slab| slab.x1 < x);
        for slab in &self.slabs[start..] {
            if slab.x0 > x {
                break;
            }
            if slab_contains_y(&slab.y_intervals, y) {
                return true;
            }
        }
        false
    }

    /// Whether every point of the non-empty rectangle `rect` is covered by this
    /// region. Returns `false` if `rect` is empty (`x0 >= x1 || y0 >= y1`).
    pub fn contains_rect(&self, rect: &Rect) -> bool {
        if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
            return false;
        }
        let start = self.slabs.partition_point(|slab| slab.x1 <= rect.x0);
        let mut covered_x = rect.x0;
        for slab in &self.slabs[start..] {
            if slab.x0 >= rect.x1 {
                break;
            }
            if slab.x0 > covered_x {
                return false;
            }
            if !slab_contains_y_interval(&slab.y_intervals, rect.y0, rect.y1) {
                return false;
            }
            covered_x = slab.x1;
            if covered_x >= rect.x1 {
                return true;
            }
        }
        covered_x >= rect.x1
    }

    /// Whether every point of `other` is covered by this region.
    pub fn contains_region(&self, other: &Self) -> bool {
        for slab in &other.slabs {
            for iv in &slab.y_intervals {
                if !self.contains_rect(&Rect::new(slab.x0, iv.y0, slab.x1, iv.y1)) {
                    return false;
                }
            }
        }
        true
    }

    /// Whether this region forms one edge-connected component: two canonical
    /// rectangles connect iff they share an edge of positive length (corner
    /// touches do not connect). Empty regions return `false`.
    pub fn is_connected(&self) -> bool {
        let total = self.rect_count();
        if total == 0 {
            return false;
        }
        if total == 1 {
            return true;
        }
        let mut parent: Vec<usize> = (0..total).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        let mut slab_offsets: Vec<usize> = Vec::with_capacity(self.slabs.len());
        let mut offset = 0usize;
        for slab in &self.slabs {
            slab_offsets.push(offset);
            offset += slab.y_intervals.len();
        }
        for s in 0..self.slabs.len().saturating_sub(1) {
            let left = &self.slabs[s];
            let right = &self.slabs[s + 1];
            if left.x1 != right.x0 {
                continue;
            }
            let left_off = slab_offsets[s];
            let right_off = slab_offsets[s + 1];
            let mut i = 0usize;
            let mut j = 0usize;
            while i < left.y_intervals.len() && j < right.y_intervals.len() {
                let a = left.y_intervals[i];
                let b = right.y_intervals[j];
                if a.y0.max(b.y0) < a.y1.min(b.y1) {
                    let ra = find(&mut parent, left_off + i);
                    let rb = find(&mut parent, right_off + j);
                    if ra != rb {
                        parent[rb] = ra;
                    }
                }
                if a.y1 < b.y1 {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        let root0 = find(&mut parent, 0);
        (1..total).all(|k| find(&mut parent, k) == root0)
    }

    /// Splits this region into its maximal edge-connected components (two
    /// canonical rectangles connect iff they share an edge of positive length).
    /// Returns an empty vector for an empty region, and a single element for a
    /// connected region.
    pub fn connected_components(&self) -> Vec<Region> {
        let total = self.rect_count();
        if total == 0 {
            return Vec::new();
        }
        if total == 1 {
            return vec![self.clone()];
        }
        let mut parent: Vec<usize> = (0..total).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        let mut slab_offsets: Vec<usize> = Vec::with_capacity(self.slabs.len());
        let mut offset = 0usize;
        for slab in &self.slabs {
            slab_offsets.push(offset);
            offset += slab.y_intervals.len();
        }
        for s in 0..self.slabs.len().saturating_sub(1) {
            let left = &self.slabs[s];
            let right = &self.slabs[s + 1];
            if left.x1 != right.x0 {
                continue;
            }
            let left_off = slab_offsets[s];
            let right_off = slab_offsets[s + 1];
            let mut i = 0usize;
            let mut j = 0usize;
            while i < left.y_intervals.len() && j < right.y_intervals.len() {
                let a = left.y_intervals[i];
                let b = right.y_intervals[j];
                if a.y0.max(b.y0) < a.y1.min(b.y1) {
                    let ra = find(&mut parent, left_off + i);
                    let rb = find(&mut parent, right_off + j);
                    if ra != rb {
                        parent[rb] = ra;
                    }
                }
                if a.y1 < b.y1 {
                    i += 1;
                } else {
                    j += 1;
                }
            }
        }
        let rects = self.rects();
        let mut groups: std::collections::BTreeMap<usize, Vec<Rect>> =
            std::collections::BTreeMap::new();
        for (idx, rect) in rects.into_iter().enumerate() {
            let root = find(&mut parent, idx);
            groups.entry(root).or_default().push(rect);
        }
        groups
            .into_values()
            .map(|group| build_canonical(&group))
            .collect()
    }

    /// Whether the open interiors of `self` and `other` intersect (strict
    /// positive overlap on both axes; shared boundary edges do not count).
    pub fn overlaps_interior(&self, other: &Self) -> bool {
        let mut i = 0usize;
        let mut j = 0usize;
        while i < self.slabs.len() && j < other.slabs.len() {
            let a = &self.slabs[i];
            let b = &other.slabs[j];
            if a.x0.max(b.x0) < a.x1.min(b.x1) {
                let mut ia = 0usize;
                let mut ib = 0usize;
                while ia < a.y_intervals.len() && ib < b.y_intervals.len() {
                    let ya = a.y_intervals[ia];
                    let yb = b.y_intervals[ib];
                    if ya.y0.max(yb.y0) < ya.y1.min(yb.y1) {
                        return true;
                    }
                    if ya.y1 < yb.y1 {
                        ia += 1;
                    } else {
                        ib += 1;
                    }
                }
            }
            if a.x1 < b.x1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        false
    }

    /// Computes the unique maximal continuous full-width strip contained in
    /// `self` along `orientation` that contains `strip` and keeps its
    /// transverse edges fixed. Returns `None` if `strip` is not contained in
    /// `self` or `orientation` is unspecified.
    pub fn maximal_strip(&self, orientation: Axis, strip: &Rect) -> Option<Rect> {
        if !self.contains_rect(strip) {
            return None;
        }
        match orientation {
            Axis::AXIS_VERTICAL => {
                let start = self.slabs.partition_point(|slab| slab.x1 <= strip.x0);
                let mut y0 = i64::MIN;
                let mut y1 = i64::MAX;
                let mut saw_any = false;
                for slab in &self.slabs[start..] {
                    if slab.x0 >= strip.x1 {
                        break;
                    }
                    let iv = slab
                        .y_intervals
                        .iter()
                        .find(|iv| iv.y0 <= strip.y0 && iv.y1 >= strip.y1)?;
                    y0 = y0.max(iv.y0);
                    y1 = y1.min(iv.y1);
                    saw_any = true;
                }
                if !saw_any || y0 >= y1 {
                    return None;
                }
                Some(Rect::new(strip.x0, y0, strip.x1, y1))
            }
            Axis::AXIS_HORIZONTAL => {
                let mut lo = self.slabs.partition_point(|slab| slab.x1 <= strip.x0);
                if lo >= self.slabs.len() || self.slabs[lo].x0 > strip.x0 {
                    return None;
                }
                let mut hi = lo;
                while hi + 1 < self.slabs.len() && self.slabs[hi].x1 < strip.x1 {
                    hi += 1;
                }
                while lo > 0
                    && self.slabs[lo - 1].x1 == self.slabs[lo].x0
                    && slab_contains_y_interval(&self.slabs[lo - 1].y_intervals, strip.y0, strip.y1)
                {
                    lo -= 1;
                }
                while hi + 1 < self.slabs.len()
                    && self.slabs[hi].x1 == self.slabs[hi + 1].x0
                    && slab_contains_y_interval(&self.slabs[hi + 1].y_intervals, strip.y0, strip.y1)
                {
                    hi += 1;
                }
                Some(Rect::new(
                    self.slabs[lo].x0,
                    strip.y0,
                    self.slabs[hi].x1,
                    strip.y1,
                ))
            }
            Axis::AXIS_UNSPECIFIED => None,
        }
    }

    /// Computes the deterministic cover of all inclusion-maximal axis-aligned
    /// rectangles contained in `self`.
    ///
    /// A positive-area axis-aligned rectangle `q` lies inside `self` iff `q`
    /// lies inside at least one returned maximal rectangle. Rectangular
    /// regions take an O(1) fast path; general rectilinear unions are
    /// decomposed from canonical vertical slabs and sorted deterministically by
    /// `(x0, y0, x1, y1)`. This cover is private to routing/model geometry and
    /// is never serialized into `PhysicalInterface`.
    pub fn maximal_rectangles(&self) -> Vec<Rect> {
        if self.slabs.is_empty() {
            return Vec::new();
        }
        if let Some(rect) = self.single_rect() {
            return vec![rect];
        }
        let mut out: Vec<Rect> = Vec::new();
        let mut run_start = 0usize;
        while run_start < self.slabs.len() {
            let mut run_end = run_start + 1;
            while run_end < self.slabs.len() && self.slabs[run_end - 1].x1 == self.slabs[run_end].x0
            {
                run_end += 1;
            }
            let run = &self.slabs[run_start..run_end];
            for i in 0..run.len() {
                let mut current = run[i].y_intervals.clone();
                for j in i..run.len() {
                    if j > i {
                        current = intersect_y_intervals(&current, &run[j].y_intervals);
                    }
                    if current.is_empty() {
                        break;
                    }
                    let x0 = run[i].x0;
                    let x1 = run[j].x1;
                    for iv in &current {
                        if i > 0 && slab_contains_y_interval(&run[i - 1].y_intervals, iv.y0, iv.y1)
                        {
                            continue;
                        }
                        if j + 1 < run.len()
                            && slab_contains_y_interval(&run[j + 1].y_intervals, iv.y0, iv.y1)
                        {
                            continue;
                        }
                        out.push(Rect::new(x0, iv.y0, x1, iv.y1));
                    }
                }
            }
            run_start = run_end;
        }
        out.sort_unstable_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
        out.dedup();
        out
    }

    /// Translates this region by `(dx, dy)` in nm, returning
    /// [`RegionError::Overflow`] if any coordinate leaves 64-bit signed range.
    pub fn translate(&self, dx: i128, dy: i128) -> Result<Self, RegionError> {
        if self.is_empty() || (dx == 0 && dy == 0) {
            return Ok(self.clone());
        }
        let shift = |v: i64, d: i128| -> Result<i64, RegionError> {
            i64::try_from(i128::from(v) + d).map_err(|_| RegionError::Overflow)
        };
        let mut slabs = Vec::with_capacity(self.slabs.len());
        for slab in &self.slabs {
            let x0 = shift(slab.x0, dx)?;
            let x1 = shift(slab.x1, dx)?;
            let mut y_intervals = Vec::with_capacity(slab.y_intervals.len());
            for iv in &slab.y_intervals {
                y_intervals.push(YInterval {
                    y0: shift(iv.y0, dy)?,
                    y1: shift(iv.y1, dy)?,
                });
            }
            slabs.push(Slab {
                x0,
                x1,
                y_intervals,
            });
        }
        Ok(Self { slabs })
    }

    /// Reflects this region across optional vertical/horizontal mirror sums:
    /// when `sum_x = Some(sx)`, maps `x -> sx - x`; when `sum_y = Some(sy)`,
    /// maps `y -> sy - y` (handling half-integer axes exactly in `i128`) and
    /// re-canonicalizes the resulting vertical slabs.
    pub fn reflect(&self, sum_x: Option<i128>, sum_y: Option<i128>) -> Result<Self, RegionError> {
        if self.is_empty() || (sum_x.is_none() && sum_y.is_none()) {
            return Ok(self.clone());
        }
        let map_span = |lo: i64, hi: i64, sum: Option<i128>| -> Result<(i64, i64), RegionError> {
            match sum {
                None => Ok((lo, hi)),
                Some(s) => {
                    let nlo =
                        i64::try_from(s - i128::from(hi)).map_err(|_| RegionError::Overflow)?;
                    let nhi =
                        i64::try_from(s - i128::from(lo)).map_err(|_| RegionError::Overflow)?;
                    Ok((nlo, nhi))
                }
            }
        };
        let mut moved = Vec::with_capacity(self.rect_count());
        for slab in &self.slabs {
            let (x0, x1) = map_span(slab.x0, slab.x1, sum_x)?;
            for iv in &slab.y_intervals {
                let (y0, y1) = map_span(iv.y0, iv.y1, sum_y)?;
                moved.push(Rect::new(x0, y0, x1, y1));
            }
        }
        Ok(build_canonical(&moved))
    }

    /// Transforms this region by any orthogonal [`Transform`] (all 8
    /// orientations: rotations `0, 90, 180, 270` with optional mirror, plus
    /// translation) and re-canonicalizes the resulting vertical slabs.
    pub fn transform(&self, transform: &Transform) -> Result<Self, RegionError> {
        if transform.unit_images().is_err() {
            return Err(RegionError::InvalidRotation(transform.rotation));
        }
        if self.is_empty() {
            return Ok(Self::empty());
        }
        let mut moved = Vec::with_capacity(self.rect_count());
        for slab in &self.slabs {
            for iv in &slab.y_intervals {
                let r = Rect::new(slab.x0, iv.y0, slab.x1, iv.y1);
                let tr = transform.checked_rect(&r).ok_or(RegionError::Overflow)?;
                moved.push(tr);
            }
        }
        Ok(build_canonical(&moved))
    }

    /// Converts this canonical region to its deterministic protobuf message.
    pub fn to_proto(&self) -> CanonicalRegion {
        CanonicalRegion {
            slabs: self
                .slabs
                .iter()
                .map(|slab| RegionSlab {
                    x0: slab.x0,
                    x1: slab.x1,
                    y_intervals: slab
                        .y_intervals
                        .iter()
                        .map(|iv| YIntervalPb {
                            y0: iv.y0,
                            y1: iv.y1,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// Reads a protobuf `CanonicalRegion`, rejecting invalid slabs/intervals
    /// and normalizing equivalent subdivisions into canonical slabs.
    pub fn from_proto_normalized(proto: &CanonicalRegion) -> Result<Self, RegionError> {
        let mut rects = Vec::new();
        for slab in &proto.slabs {
            if slab.x0 >= slab.x1 || slab.y_intervals.is_empty() {
                return Err(RegionError::InvalidSlab {
                    x0: slab.x0,
                    x1: slab.x1,
                });
            }
            for iv in &slab.y_intervals {
                if iv.y0 >= iv.y1 {
                    return Err(RegionError::InvalidInterval {
                        y0: iv.y0,
                        y1: iv.y1,
                    });
                }
                rects.push(Rect::new(slab.x0, iv.y0, slab.x1, iv.y1));
            }
        }
        Ok(build_canonical(&rects))
    }

    /// Reads a protobuf `CanonicalRegion` and verifies it is ALREADY strictly
    /// canonical (sorted disjoint slabs, strictly disjoint sorted merged
    /// y-intervals, adjacent identical slabs coalesced).
    pub fn from_proto_strict(proto: &CanonicalRegion) -> Result<Self, RegionError> {
        let mut slabs: Vec<Slab> = Vec::with_capacity(proto.slabs.len());
        for slab in &proto.slabs {
            if slab.x0 >= slab.x1 || slab.y_intervals.is_empty() {
                return Err(RegionError::InvalidSlab {
                    x0: slab.x0,
                    x1: slab.x1,
                });
            }
            let mut y_intervals: Vec<YInterval> = Vec::with_capacity(slab.y_intervals.len());
            for iv in &slab.y_intervals {
                if iv.y0 >= iv.y1 {
                    return Err(RegionError::InvalidInterval {
                        y0: iv.y0,
                        y1: iv.y1,
                    });
                }
                if let Some(prev) = y_intervals.last()
                    && iv.y0 <= prev.y1
                {
                    return Err(RegionError::NonCanonical(format!(
                        "y-intervals [{}, {}] and [{}, {}] are out of order, overlapping, or \
                         unmerged in slab [{}, {}]",
                        prev.y0, prev.y1, iv.y0, iv.y1, slab.x0, slab.x1
                    )));
                }
                y_intervals.push(YInterval {
                    y0: iv.y0,
                    y1: iv.y1,
                });
            }
            if let Some(prev) = slabs.last() {
                if slab.x0 < prev.x1 {
                    return Err(RegionError::NonCanonical(format!(
                        "slabs [{}, {}] and [{}, {}] are out of order or overlapping",
                        prev.x0, prev.x1, slab.x0, slab.x1
                    )));
                }
                if slab.x0 == prev.x1 && prev.y_intervals == y_intervals {
                    return Err(RegionError::NonCanonical(format!(
                        "adjacent slabs [{}, {}] and [{}, {}] have identical y-intervals and were \
                         not coalesced",
                        prev.x0, prev.x1, slab.x0, slab.x1
                    )));
                }
            }
            slabs.push(Slab {
                x0: slab.x0,
                x1: slab.x1,
                y_intervals,
            });
        }
        Ok(Self { slabs })
    }
}

fn push_coalesced_slab(slabs: &mut Vec<Slab>, x0: i64, x1: i64, y_intervals: Vec<YInterval>) {
    if let Some(prev) = slabs.last_mut()
        && prev.x1 == x0
        && prev.y_intervals == y_intervals
    {
        prev.x1 = x1;
        return;
    }
    slabs.push(Slab {
        x0,
        x1,
        y_intervals,
    });
}

fn slab_contains_y(intervals: &[YInterval], y: i64) -> bool {
    let idx = intervals.partition_point(|iv| iv.y1 < y);
    intervals
        .get(idx)
        .is_some_and(|iv| iv.y0 <= y && y <= iv.y1)
}

fn slab_contains_y_interval(intervals: &[YInterval], y0: i64, y1: i64) -> bool {
    let idx = intervals.partition_point(|iv| iv.y1 < y1);
    intervals
        .get(idx)
        .is_some_and(|iv| iv.y0 <= y0 && y1 <= iv.y1)
}

fn intersect_y_intervals(a: &[YInterval], b: &[YInterval]) -> Vec<YInterval> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < a.len() && j < b.len() {
        let y0 = a[i].y0.max(b[j].y0);
        let y1 = a[i].y1.min(b[j].y1);
        if y0 < y1 {
            out.push(YInterval { y0, y1 });
        }
        if a[i].y1 < b[j].y1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Builds the unique canonical slab decomposition from validated non-empty
/// rectangles (`x0 < x1 && y0 < y1`).
fn build_canonical(rects: &[Rect]) -> Region {
    if rects.is_empty() {
        return Region::empty();
    }
    let mut xs = Vec::with_capacity(rects.len() * 2);
    for rect in rects {
        xs.push(rect.x0);
        xs.push(rect.x1);
    }
    xs.sort_unstable();
    xs.dedup();

    // Sweep elementary x-strips [xs[k], xs[k+1]] using sorted start/end events.
    let mut events: Vec<(i64, bool, YInterval)> = Vec::with_capacity(rects.len() * 2);
    for rect in rects {
        let iv = YInterval {
            y0: rect.y0,
            y1: rect.y1,
        };
        events.push((rect.x0, true, iv));
        events.push((rect.x1, false, iv));
    }
    events.sort_unstable_by_key(|(x, _, _)| *x);

    let mut active: Vec<YInterval> = Vec::new();
    let mut ev_idx = 0usize;
    let mut slabs: Vec<Slab> = Vec::new();

    for window in xs.windows(2) {
        let (x0, x1) = (window[0], window[1]);
        while ev_idx < events.len() && events[ev_idx].0 <= x0 {
            let (_, add, iv) = events[ev_idx];
            if add {
                active.push(iv);
            } else if let Some(pos) = active.iter().position(|cur| *cur == iv) {
                active.swap_remove(pos);
            }
            ev_idx += 1;
        }
        if active.is_empty() {
            continue;
        }
        let merged = merge_y_intervals(&active);
        if let Some(prev) = slabs.last_mut()
            && prev.x1 == x0
            && prev.y_intervals == merged
        {
            prev.x1 = x1;
            continue;
        }
        slabs.push(Slab {
            x0,
            x1,
            y_intervals: merged,
        });
    }

    Region { slabs }
}

fn merge_y_intervals(active: &[YInterval]) -> Vec<YInterval> {
    let mut sorted = active.to_vec();
    sorted.sort_unstable();
    let mut merged: Vec<YInterval> = Vec::with_capacity(sorted.len());
    for iv in sorted {
        if let Some(last) = merged.last_mut()
            && iv.y0 <= last.y1
        {
            last.y1 = last.y1.max(iv.y1);
            continue;
        }
        merged.push(iv);
    }
    merged
}
