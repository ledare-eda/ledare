// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cuts of the cell's placed drawings that the cell's own metal reaches,
//! which its G13 passes judge beside its own cuts: found by net and conductor
//! as the cell's metal is drawn (`ForeignCutIndex`), where it joins separate
//! pieces of the placed drawings' metal too (`BridgeTracker`); and the cell's
//! cuts as first recorded (`Recorded`).

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::shape::Source;
use geometry::Rect;
use relaxed_room::Kept;

use crate::cells::Flat;

#[cfg(test)]
thread_local! {
    /// Entries inspected by `ForeignCutIndex::discover` on this thread, which
    /// tests count to hold discovery to O(1) expected work per own shape.
    static FOREIGN_CUTS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Component-build and root-deduplication steps taken by `BridgeTracker` on
    /// this thread, which tests count to guard against quadratic dense-net work.
    static BRIDGE_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn note_bridge_steps(_steps: usize) {
    #[cfg(test)]
    BRIDGE_STEPS.with(|c| c.set(c.get() + _steps));
}

/// Whether two rectangles stand within `reach` nm of each other on both axes.
fn within_reach(a: &Rect, b: &Rect, reach: i128) -> bool {
    i128::from(a.x0) <= i128::from(b.x1) + reach
        && i128::from(b.x0) <= i128::from(a.x1) + reach
        && i128::from(a.y0) <= i128::from(b.y1) + reach
        && i128::from(b.y0) <= i128::from(a.y1) + reach
}

/// Tracks foreign connected components on one `(net, layer)` so own shapes
/// bridging two previously separate foreign components enroll all foreign cuts
/// on those components (even beyond `end_pad_reach`).
struct BridgeTracker {
    can_bridge: bool,
    rects: Vec<Rect>,
    near: relaxed_room::Near,
    parent: Vec<usize>,
    has_foreign: Vec<bool>,
    cuts: HashMap<usize, Vec<usize>>,
    seen_own: HashSet<Rect>,
}

impl BridgeTracker {
    fn empty() -> BridgeTracker {
        BridgeTracker {
            can_bridge: false,
            rects: Vec::new(),
            near: relaxed_room::Near::new(),
            parent: Vec::new(),
            has_foreign: Vec::new(),
            cuts: HashMap::new(),
            seen_own: HashSet::new(),
        }
    }

    fn build(foreign_rects: &[Rect], cut_rects: &[(usize, Rect)]) -> BridgeTracker {
        let mut unique: Vec<Rect> = Vec::new();
        let mut seen: HashSet<Rect> = HashSet::new();
        for &r in foreign_rects {
            if seen.insert(r) {
                unique.push(r);
            }
        }
        let n = unique.len();
        if n <= 1 {
            return BridgeTracker::empty();
        }
        let inverted = |r: &Rect| r.x0 > r.x1 || r.y0 > r.y1;
        let ordinary: Vec<usize> = (0..n).filter(|&i| !inverted(&unique[i])).collect();
        let mut ord_id: Vec<Option<usize>> = vec![None; n];
        for (idx, &u) in ordinary.iter().enumerate() {
            ord_id[u] = Some(idx);
        }
        let boxes: Vec<Rect> = ordinary.iter().map(|&u| unique[u]).collect();
        let mut taking = meeting::Taking::new(&boxes);
        let mut apart: Vec<usize> = (0..n).filter(|&i| inverted(&unique[i])).collect();
        let mut parent: Vec<usize> = vec![usize::MAX; n];
        let mut distinct = 0usize;
        for seed in 0..n {
            if parent[seed] != usize::MAX {
                continue;
            }
            distinct += 1;
            parent[seed] = seed;
            if let Some(id) = ord_id[seed] {
                taking.remove(id);
            }
            let mut stack = vec![seed];
            while let Some(u) = stack.pop() {
                let r = unique[u];
                if inverted(&r) {
                    for id in taking.meeting(&meeting::spanned(&r)) {
                        let v = ordinary[id];
                        if parent[v] == usize::MAX && within_reach(&unique[v], &r, 0) {
                            taking.remove(id);
                            parent[v] = seed;
                            stack.push(v);
                        }
                    }
                } else {
                    for id in taking.take(&r) {
                        let v = ordinary[id];
                        if parent[v] == usize::MAX {
                            parent[v] = seed;
                            stack.push(v);
                        }
                    }
                }
                note_bridge_steps(apart.len());
                apart.retain(|&v| {
                    if parent[v] == usize::MAX && within_reach(&unique[v], &r, 0) {
                        parent[v] = seed;
                        stack.push(v);
                        false
                    } else {
                        parent[v] == usize::MAX
                    }
                });
            }
        }
        note_bridge_steps(taking.steps());
        if distinct <= 1 {
            return BridgeTracker::empty();
        }
        let mut near = relaxed_room::Near::new();
        for &r in &unique {
            near.add(Kept {
                layer: String::new(),
                rect: meeting::spanned(&r),
                net: String::new(),
                relaxed_strip: false,
            });
        }
        let mut cuts: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(cut_idx, cut_rect) in cut_rects {
            for hit in near.indices(&[""], &meeting::spanned(&cut_rect), 0) {
                if unique[hit].overlaps(&cut_rect) {
                    let root = parent[hit];
                    cuts.entry(root).or_default().push(cut_idx);
                }
            }
        }
        for list in cuts.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        BridgeTracker {
            can_bridge: true,
            rects: unique,
            near,
            parent,
            has_foreign: vec![true; n],
            cuts,
            seen_own: HashSet::new(),
        }
    }

    fn root(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            self.parent[x] = self.parent[self.parent[x]];
            x = self.parent[x];
        }
        x
    }

    /// Adds an own rectangle and returns any foreign cut indices whose foreign
    /// component was just bridged to another distinct foreign component.
    fn add_own(&mut self, rect: Rect) -> Vec<usize> {
        if !self.can_bridge || !self.seen_own.insert(rect) {
            return Vec::new();
        }
        let id = self.rects.len();
        let span = meeting::spanned(&rect);
        let hits = self.near.indices(&[""], &span, 0);
        self.rects.push(rect);
        self.parent.push(id);
        self.has_foreign.push(false);
        self.near.add(Kept {
            layer: String::new(),
            rect: span,
            net: String::new(),
            relaxed_strip: false,
        });
        let mut touched_roots: Vec<usize> = Vec::new();
        let mut seen_roots: HashSet<usize> = HashSet::new();
        let mut foreign_roots = 0usize;
        for hit in hits {
            note_bridge_steps(1);
            if !within_reach(&self.rects[hit], &rect, 0) {
                continue;
            }
            let r = self.root(hit);
            if seen_roots.insert(r) {
                if self.has_foreign[r] {
                    foreign_roots += 1;
                }
                touched_roots.push(r);
            }
        }
        if touched_roots.is_empty() {
            return Vec::new();
        }
        let mut keep = id;
        for r in touched_roots {
            let rk = self.root(keep);
            let rr = self.root(r);
            if rk == rr {
                continue;
            }
            self.parent[rr] = rk;
            self.has_foreign[rk] |= self.has_foreign[rr];
            if let Some(moved) = self.cuts.remove(&rr) {
                note_bridge_steps(moved.len());
                let target = self.cuts.entry(rk).or_default();
                if moved.len() > target.len() {
                    let mut larger = moved;
                    note_bridge_steps(target.len());
                    larger.extend(target.iter().copied());
                    *target = larger;
                } else {
                    target.extend(moved);
                }
            }
            keep = rk;
        }
        if foreign_roots >= 2 {
            let rk = self.root(keep);
            if let Some(mut list) = self.cuts.remove(&rk) {
                note_bridge_steps(list.len());
                list.sort_unstable();
                list.dedup();
                return list;
            }
        }
        Vec::new()
    }
}

/// Spatial index of a cell's foreign generated cuts, keyed by net and each
/// cut's landing conductors (`relaxed_fill::landing_layers`, so poly contacts
/// and all metal vias are included from the PDK descriptor), for initial and
/// per-round discovery as own metal is drawn (both locally within reach and
/// remotely when own metal bridges separate foreign components).
pub(super) struct ForeignCutIndex {
    reading: relaxed_fill::Reading,
    cuts: Vec<Flat>,
    by_net: HashMap<String, (relaxed_room::Near, Vec<usize>)>,
    seen: HashSet<usize>,
    /// For `Reading::EndPads`, foreign non-cut shapes and cuts by `(net, layer)`
    /// for lazy `BridgeTracker` construction when own metal exists on `(net, layer)`.
    foreign_metal: HashMap<(String, String), Vec<Rect>>,
    cuts_by_net_layer: HashMap<(String, String), Vec<(usize, Rect)>>,
    bridges: HashMap<(String, String), BridgeTracker>,
}

impl ForeignCutIndex {
    pub(super) fn build(
        tech: &tech::Tech,
        reading: relaxed_fill::Reading,
        foreign_shapes: &[Flat],
        own_cuts: &Recorded,
    ) -> Result<ForeignCutIndex, relaxed_room::Failure> {
        let generated = Source::GENERATED as i32;
        let mut recorded = Recorded::default();
        for cut in foreign_shapes {
            if cut.source != generated || !tech.is_cut(&cut.layer) {
                continue;
            }
            if own_cuts.holds(cut) || recorded.holds(cut) {
                continue;
            }
            let layers = relaxed_fill::landing_layers(tech, reading, &cut.layer)?;
            if !layers.is_empty() {
                recorded.put(cut);
            }
        }
        let cuts = recorded.cuts;
        let mut by_net: HashMap<String, (relaxed_room::Near, Vec<usize>)> = HashMap::new();
        let mut cuts_by_net_layer: HashMap<(String, String), Vec<(usize, Rect)>> = HashMap::new();
        for (cut_idx, cut) in cuts.iter().enumerate() {
            let layers = relaxed_fill::landing_layers(tech, reading, &cut.layer)?;
            let reach: i64 = match reading {
                relaxed_fill::Reading::Enclosures => 0,
                relaxed_fill::Reading::EndPads => {
                    i64::try_from(relaxed_fill::end_pad_reach(&cut.rect)).unwrap_or(i64::MAX)
                }
            };
            let r = meeting::spanned(&cut.rect);
            let search = Rect::new(
                r.x0.saturating_sub(reach),
                r.y0.saturating_sub(reach),
                r.x1.saturating_add(reach),
                r.y1.saturating_add(reach),
            );
            let (near, entries) = by_net.entry(cut.net.clone()).or_default();
            for layer in layers {
                near.add(Kept {
                    layer: layer.to_string(),
                    rect: meeting::spanned(&search),
                    net: cut.net.clone(),
                    relaxed_strip: false,
                });
                entries.push(cut_idx);
                if reading == relaxed_fill::Reading::EndPads {
                    cuts_by_net_layer
                        .entry((cut.net.clone(), layer.to_string()))
                        .or_default()
                        .push((cut_idx, cut.rect));
                }
            }
        }
        let mut foreign_metal: HashMap<(String, String), Vec<Rect>> = HashMap::new();
        if reading == relaxed_fill::Reading::EndPads && !cuts_by_net_layer.is_empty() {
            for shape in foreign_shapes {
                if tech.is_cut(&shape.layer) {
                    continue;
                }
                let key = (shape.net.clone(), shape.layer.clone());
                if cuts_by_net_layer.contains_key(&key) {
                    foreign_metal.entry(key).or_default().push(shape.rect);
                }
            }
        }
        Ok(ForeignCutIndex {
            reading,
            cuts,
            by_net,
            seen: HashSet::new(),
            foreign_metal,
            cuts_by_net_layer,
            bridges: HashMap::new(),
        })
    }

    fn bridged_cuts(&mut self, net: &str, layer: &str, rect: &Rect) -> Vec<usize> {
        if self.reading != relaxed_fill::Reading::EndPads {
            return Vec::new();
        }
        let key = (net.to_string(), layer.to_string());
        if !self.cuts_by_net_layer.contains_key(&key) {
            return Vec::new();
        }
        let tracker = self.bridges.entry(key.clone()).or_insert_with(|| {
            let rects = self.foreign_metal.remove(&key).unwrap_or_default();
            let cut_rects = self
                .cuts_by_net_layer
                .get(&key)
                .map_or(&[][..], Vec::as_slice);
            BridgeTracker::build(&rects, cut_rects)
        });
        tracker.add_own(*rect)
    }

    /// Foreign cuts reached on `layer` by an own conductor shape `(net, layer, rect)`,
    /// in their original order, including cuts already enrolled via another conductor
    /// or an earlier shape and cuts bridged across foreign components.
    pub(super) fn affected(&mut self, net: &str, layer: &str, rect: &Rect) -> Vec<Flat> {
        let mut found: Vec<usize> = Vec::new();
        if let Some((near, entries)) = self.by_net.get(net) {
            let (hits, _inspected) = near.inspected(&[layer], &meeting::spanned(rect), 0);
            #[cfg(test)]
            FOREIGN_CUTS_READ.with(|c| c.set(c.get() + _inspected));
            for hit in hits {
                let cut_idx = entries[hit];
                let cut = &self.cuts[cut_idx];
                let reached = match self.reading {
                    relaxed_fill::Reading::Enclosures => rect.overlaps(&cut.rect),
                    relaxed_fill::Reading::EndPads => {
                        within_reach(rect, &cut.rect, relaxed_fill::end_pad_reach(&cut.rect))
                    }
                };
                if reached {
                    found.push(cut_idx);
                }
            }
        }
        found.extend(self.bridged_cuts(net, layer, rect));
        found.sort_unstable();
        found.dedup();
        for &idx in &found {
            self.seen.insert(idx);
        }
        found
            .into_iter()
            .map(|idx| self.cuts[idx].clone())
            .collect()
    }

    /// Unseen foreign cuts reached by any of `own_shapes` (unscoped non-cuts),
    /// in their original order across all shapes.
    pub(super) fn discover_all(&mut self, tech: &tech::Tech, own_shapes: &[Flat]) -> Vec<Flat> {
        let mut found: Vec<usize> = Vec::new();
        let mut added: HashSet<usize> = HashSet::new();
        for m in own_shapes {
            if !m.scope.is_empty() || tech.is_cut(&m.layer) {
                continue;
            }
            if let Some((near, entries)) = self.by_net.get(&m.net) {
                let (hits, _inspected) =
                    near.inspected(&[m.layer.as_str()], &meeting::spanned(&m.rect), 0);
                #[cfg(test)]
                FOREIGN_CUTS_READ.with(|c| c.set(c.get() + _inspected));
                for hit in hits {
                    let cut_idx = entries[hit];
                    if self.seen.contains(&cut_idx) || added.contains(&cut_idx) {
                        continue;
                    }
                    let cut = &self.cuts[cut_idx];
                    let reached = match self.reading {
                        relaxed_fill::Reading::Enclosures => m.rect.overlaps(&cut.rect),
                        relaxed_fill::Reading::EndPads => {
                            within_reach(&m.rect, &cut.rect, relaxed_fill::end_pad_reach(&cut.rect))
                        }
                    };
                    if reached && added.insert(cut_idx) {
                        found.push(cut_idx);
                    }
                }
            }
            for cut_idx in self.bridged_cuts(&m.net, &m.layer, &m.rect) {
                if !self.seen.contains(&cut_idx) && added.insert(cut_idx) {
                    found.push(cut_idx);
                }
            }
        }
        found.sort_unstable();
        found
            .into_iter()
            .filter(|&idx| self.seen.insert(idx))
            .map(|idx| self.cuts[idx].clone())
            .collect()
    }
}

/// The cuts that G13 pads, in the order first recorded, a cut recorded
/// again in its place, as a dict of the Python's holds them: by layer,
/// net and rectangle.
#[derive(Default)]
pub(super) struct Recorded {
    pub(super) cuts: Vec<Flat>,
    at: HashMap<(String, String, Rect), usize>,
}

impl Recorded {
    pub(super) fn put(&mut self, cut: &Flat) {
        let key = (cut.layer.clone(), cut.net.clone(), cut.rect);
        match self.at.get(&key) {
            Some(&at) => self.cuts[at] = cut.clone(),
            None => {
                self.at.insert(key, self.cuts.len());
                self.cuts.push(cut.clone());
            }
        }
    }

    pub(super) fn holds(&self, cut: &Flat) -> bool {
        self.at
            .contains_key(&(cut.layer.clone(), cut.net.clone(), cut.rect))
    }
}

#[cfg(test)]
#[path = "foreign_cuts_tests.rs"]
mod tests;
