// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Final-root electrical graph (`RootGraph`), budgeted orthogonal cross-section
//! extraction (natural collinear edge-to-edge runs + critical-coordinate
//! coboundary completion with whole-section `{C_L, C_H}` reflection symmetry
//! and exact `±∂_G(R)` collapse), witness-family retention for diagonal
//! pruning, and consistent fixed-offset `poly` sampling with an explicit
//! zero-flux Neumann boundary stencil on `∂U`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

use super::clip::FaceGeom;
use super::coords::{CoordSpace, ExactCoord, LineKey, exact_midpoint_side_of_axis};
use super::pruning::{MAX_PRUNE_FACES, MAX_PRUNE_INDEX_FACES, MAX_PRUNED_DIAGONALS};
use super::quadtree::PieceFeatures;
use super::strip_bvh::sort_step_cost;
use super::{Axis, Mesh, Run, Span, SpecialNode};
use crate::Raised;
use crate::exact::binary_search_steps;

/// Maximum orthogonal chord inspection and deformation steps per net.
pub const MOST_ORTHO_STEPS: usize = 1 << 26;

/// Maximum emitted orthogonal section-face incidence entries per net.
pub const MOST_SECTION_FACES: usize = 1 << 24;

/// Explicit work and storage budget for post-cut orthogonal cross-section
/// extraction and coboundary completion.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OrthoBudget {
    pub(crate) steps_left: usize,
    pub(crate) faces_left: usize,
}

impl Default for OrthoBudget {
    fn default() -> Self {
        Self {
            steps_left: MOST_ORTHO_STEPS,
            faces_left: MOST_SECTION_FACES,
        }
    }
}

impl OrthoBudget {
    pub(crate) fn take_steps(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.steps_left {
            return Err(Raised::Memory(format!(
                "more than {MOST_ORTHO_STEPS} steps extracting orthogonal cross-sections \
                 (needed {count}, {} remaining)",
                self.steps_left
            )));
        }
        self.steps_left -= count;
        Ok(())
    }

    /// Normalizes a step-budget exhaustion to zero remaining steps and a
    /// canonical 1-step deficit so piece-wide extraction reports identical
    /// refusal details across all `D_4` rotations, reflections, and
    /// transpositions.
    pub(crate) fn exhaust_steps(&mut self) -> Raised {
        self.steps_left = 0;
        Raised::Memory(format!(
            "more than {MOST_ORTHO_STEPS} steps extracting orthogonal cross-sections \
             (needed 1, 0 remaining)"
        ))
    }

    pub(crate) fn take_faces(&mut self, count: usize) -> Result<(), Raised> {
        if count > self.faces_left {
            return Err(Raised::Memory(format!(
                "more than {MOST_SECTION_FACES} orthogonal cross-section face entries \
                 (needed {count}, {} remaining)",
                self.faces_left
            )));
        }
        self.faces_left -= count;
        Ok(())
    }
}

fn normalize_ortho_steps(err: Raised, budget: &mut OrthoBudget) -> Raised {
    match err {
        Raised::Memory(_) => budget.exhaust_steps(),
        other => other,
    }
}

/// Piece-local view of the final electrical root graph `G` after cuts,
/// compact footprints, `Face` contacts, and pins have merged cells into roots.
pub(crate) struct RootGraph {
    pub(crate) num_roots: usize,
    pub(crate) cell_root: Vec<usize>,
    pub(crate) root_to_global: Vec<usize>,
    pub(crate) global_to_local: HashMap<usize, usize>,
    /// True iff root has any cut, pin, or `Face` contact injection.
    pub(crate) sourced: Vec<bool>,
    /// True iff root has a cut or pin (excluding bare `Face`-only roots).
    pub(crate) is_cut_or_pin: Vec<bool>,
    cell_face_off: Vec<usize>,
    cell_face_ids: Vec<usize>,
    root_adj_off: Vec<usize>,
    /// Incident unshorted edges `(face_idx, neighbor_local_root, sign)` where
    /// `sign = +1` when `face.a` is in this root and `-1` when `face.b` is.
    root_adj_edges: Vec<(usize, usize, i8)>,
}

impl RootGraph {
    /// `D_4`-invariant work bound for building the piece's cell/root adjacency
    /// graph (cell numbering, both CSR prefix sums, and both face-degree and
    /// adjacency-fill passes).
    pub(crate) fn build_cost(mesh: &Mesh) -> usize {
        mesh.cells
            .len()
            .saturating_mul(3)
            .saturating_add(mesh.a.len().saturating_mul(4))
            .max(1)
    }

    pub(crate) fn build(
        mesh: &Mesh,
        first: usize,
        root_of: &mut impl FnMut(usize) -> usize,
        cut_roots: &HashSet<usize>,
        pins_by_root: &HashMap<usize, Vec<(i128, i128)>>,
        face_roots: &HashSet<usize>,
    ) -> Self {
        let n_cells = mesh.cells.len();
        let mut cell_root = Vec::with_capacity(n_cells);
        let mut root_to_global = Vec::new();
        let mut global_to_local: HashMap<usize, usize> = HashMap::new();
        let mut sourced = Vec::new();
        let mut is_cut_or_pin = Vec::new();

        for c in 0..n_cells {
            let g = root_of(first + c);
            let local = *global_to_local.entry(g).or_insert_with(|| {
                let id = root_to_global.len();
                root_to_global.push(g);
                let cp = cut_roots.contains(&g) || pins_by_root.contains_key(&g);
                is_cut_or_pin.push(cp);
                sourced.push(cp || face_roots.contains(&g));
                id
            });
            cell_root.push(local);
        }
        let num_roots = root_to_global.len();

        let mut cell_deg = vec![0usize; n_cells];
        let mut root_deg = vec![0usize; num_roots];
        for (f, (&a, &b)) in mesh.a.iter().zip(&mesh.b).enumerate() {
            let _ = f;
            cell_deg[a] += 1;
            cell_deg[b] += 1;
            let ra = cell_root[a];
            let rb = cell_root[b];
            if ra != rb {
                root_deg[ra] += 1;
                root_deg[rb] += 1;
            }
        }

        let mut cell_face_off = vec![0usize; n_cells + 1];
        for c in 0..n_cells {
            cell_face_off[c + 1] = cell_face_off[c] + cell_deg[c];
        }
        let mut cell_cursor = cell_face_off[..n_cells].to_vec();
        let mut cell_face_ids = vec![0usize; cell_face_off[n_cells]];

        let mut root_adj_off = vec![0usize; num_roots + 1];
        for u in 0..num_roots {
            root_adj_off[u + 1] = root_adj_off[u] + root_deg[u];
        }
        let mut root_cursor = root_adj_off[..num_roots].to_vec();
        let mut root_adj_edges = vec![(0usize, 0usize, 0i8); root_adj_off[num_roots]];

        for (f, (&a, &b)) in mesh.a.iter().zip(&mesh.b).enumerate() {
            cell_face_ids[cell_cursor[a]] = f;
            cell_cursor[a] += 1;
            cell_face_ids[cell_cursor[b]] = f;
            cell_cursor[b] += 1;
            let ra = cell_root[a];
            let rb = cell_root[b];
            if ra != rb {
                root_adj_edges[root_cursor[ra]] = (f, rb, 1);
                root_cursor[ra] += 1;
                root_adj_edges[root_cursor[rb]] = (f, ra, -1);
                root_cursor[rb] += 1;
            }
        }

        Self {
            num_roots,
            cell_root,
            root_to_global,
            global_to_local,
            sourced,
            is_cut_or_pin,
            cell_face_off,
            cell_face_ids,
            root_adj_off,
            root_adj_edges,
        }
    }

    pub(crate) fn cell_faces(&self, cell: usize) -> &[usize] {
        &self.cell_face_ids[self.cell_face_off[cell]..self.cell_face_off[cell + 1]]
    }

    pub(crate) fn root_edges(&self, u: usize) -> &[(usize, usize, i8)] {
        &self.root_adj_edges[self.root_adj_off[u]..self.root_adj_off[u + 1]]
    }

    pub(crate) fn root_degree(&self, u: usize) -> usize {
        self.root_adj_off[u + 1] - self.root_adj_off[u]
    }

    /// Exact verification that `faces_h - faces_l == +∂_G(R)` or `-∂_G(R)`
    /// with zero leftover edges, where every root in `R` is strictly
    /// source-free.
    pub(crate) fn equals_pm_coboundary(
        &self,
        reassigned: &[usize],
        faces_h: &[(usize, i8)],
        faces_l: &[(usize, i8)],
    ) -> bool {
        if reassigned.is_empty() {
            return false;
        }
        let mut r_set = HashSet::with_capacity(reassigned.len());
        for &u in reassigned {
            if self.sourced[u] {
                return false;
            }
            r_set.insert(u);
        }
        let mut diff: HashMap<usize, i16> = HashMap::with_capacity(faces_h.len() + faces_l.len());
        for &(f, s) in faces_h {
            *diff.entry(f).or_insert(0) += i16::from(s);
        }
        for &(f, s) in faces_l {
            *diff.entry(f).or_insert(0) -= i16::from(s);
        }
        diff.retain(|_, v| *v != 0);
        if diff.values().any(|&v| v != 1 && v != -1) {
            return false;
        }
        let mut coboundary: HashMap<usize, i8> = HashMap::new();
        for &u in &r_set {
            for &(f, nb, s) in self.root_edges(u) {
                if !r_set.contains(&nb) {
                    coboundary.insert(f, s);
                }
            }
        }
        if diff.len() != coboundary.len() {
            return false;
        }
        let matches_sign = |flip: i16| -> bool {
            coboundary
                .iter()
                .all(|(&f, &s)| diff.get(&f).copied() == Some(i16::from(s) * flip))
        };
        matches_sign(1) || matches_sign(-1)
    }
}

/// Normalized `(low, high)` end-weight maps for a `poly` cross-section.
pub(crate) type PolyEnds = (Vec<(i64, f64)>, Vec<(i64, f64)>);

/// Emitted orthogonal section with optional `poly` fixed-offset `SectionEnds`.
pub(crate) struct BuiltOrthoSection {
    pub(crate) run: Run,
    pub(crate) ends: Option<PolyEnds>,
}

/// Eligible witness family retained for post-cut diagonal pruning (stores both
/// KCL-equivalent face sets `{C_L, C_H}` whenever a pair collapsed).
pub(crate) struct AxisWitnessFamily {
    pub(crate) length: f64,
    pub(crate) variants: Vec<Vec<(usize, i8)>>,
}

/// Axis straddle metadata for an emitted full-chord root-clean `Span::Axis`
/// section at `at` over `[lo_int, hi_int]`, recorded only when every cell
/// straddling `at` is single-cell and strictly source-free.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CleanChordMeta {
    /// Axis extent `[lo, hi]` of all straddling cells (`(at, at)` when
    /// strictly collinear).
    pub(crate) body: (LineKey, LineKey),
    /// Axis extent `[lo, hi]` of straddling cells reaching `lo_int`.
    pub(crate) at_lo: (LineKey, LineKey),
    /// Axis extent `[lo, hi]` of straddling cells reaching `hi_int`.
    pub(crate) at_hi: (LineKey, LineKey),
}

impl CleanChordMeta {
    pub(crate) fn collinear(at: LineKey) -> Self {
        Self {
            body: (at, at),
            at_lo: (at, at),
            at_hi: (at, at),
        }
    }
}

/// Complete output of orthogonal cross-section extraction for one piece.
pub(crate) struct ExtractedOrtho {
    pub(crate) sections: Vec<BuiltOrthoSection>,
    pub(crate) witnesses: Vec<AxisWitnessFamily>,
    pub(crate) witness_overflow: bool,
    /// Emitted full-chord root-clean `Axis::X` sections `(at, lo_int, hi_int)`
    /// whose straddling cells (if any) are single-cell and strictly source-free.
    pub(crate) full_clean_x: HashMap<(LineKey, i128, i128), CleanChordMeta>,
    /// Emitted full-chord root-clean `Axis::Y` sections `(at, lo_int, hi_int)`.
    pub(crate) full_clean_y: HashMap<(LineKey, i128, i128), CleanChordMeta>,
}

pub(crate) fn line_key_from_local_int(v: i128) -> LineKey {
    ExactCoord::from_int(v)
}

pub(crate) fn interior_chords_at_budgeted(
    at: LineKey,
    axis: Axis,
    features: &PieceFeatures,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<Vec<(i128, i128)>, Raised> {
    match axis {
        Axis::X => features
            .h_bvh
            .interior_chords_at_x_exact_budgeted(at, take_steps),
        Axis::Y => features
            .v_bvh
            .interior_chords_at_y_exact_budgeted(at, take_steps),
    }
}

fn is_root_clean(mesh: &Mesh, graph: &RootGraph, faces: &[(usize, i8)]) -> bool {
    if faces.is_empty() {
        return false;
    }
    let mut low = HashSet::with_capacity(faces.len());
    for &(f, sign) in faces {
        let ra = graph.cell_root[mesh.a[f]];
        let rb = graph.cell_root[mesh.b[f]];
        if ra == rb {
            return false;
        }
        let low_r = if sign > 0 { ra } else { rb };
        low.insert(low_r);
    }
    for &(f, sign) in faces {
        let ra = graph.cell_root[mesh.a[f]];
        let rb = graph.cell_root[mesh.b[f]];
        let high_r = if sign > 0 { rb } else { ra };
        if low.contains(&high_r) {
            return false;
        }
    }
    true
}

fn natural_chain_covering(
    line_faces: &[usize],
    face_geom: &[FaceGeom],
    lo_key: LineKey,
    hi_key: LineKey,
) -> Option<Vec<(usize, i8)>> {
    let start = line_faces.partition_point(|&f| face_geom[f].lo < lo_key);
    if start >= line_faces.len() || face_geom[line_faces[start]].lo != lo_key {
        return None;
    }
    let mut cursor = lo_key;
    let mut out = Vec::new();
    for &f in &line_faces[start..] {
        let g = face_geom[f];
        if g.lo != cursor {
            return None;
        }
        out.push((f, 1));
        cursor = g.hi;
        if cursor == hi_key {
            return Some(out);
        }
        if cursor > hi_key {
            return None;
        }
    }
    None
}

fn spec_side_of_axis(spec: &SpecialNode, at: LineKey, axis: Axis) -> i8 {
    let ex = spec.exact_box;
    let (lo, hi) = if axis == Axis::X {
        (ex[0], ex[2])
    } else {
        (ex[1], ex[3])
    };
    exact_midpoint_side_of_axis(lo, hi, at)
}

fn spec_stays_in_strip(spec: &SpecialNode, lo_int: i128, hi_int: i128, axis: Axis) -> bool {
    let ex = spec.exact_box;
    let (t0, t1) = if axis == Axis::Y {
        (ex[0], ex[2])
    } else {
        (ex[1], ex[3])
    };
    t0 >= ExactCoord::from_int(lo_int) && t1 <= ExactCoord::from_int(hi_int)
}

fn spec_pin_blocks_axis(spec: &SpecialNode, at: LineKey, axis: Axis, space: &CoordSpace) -> bool {
    if spec.pins.is_empty() {
        return false;
    }
    let along_x = axis == Axis::X;
    let orig = if along_x {
        space.origin.0
    } else {
        space.origin.1
    };
    let (mut has_low, mut has_high) = (false, false);
    for &(wx2, wy2) in &spec.pins {
        let d2 = if along_x { wx2 } else { wy2 } - 2 * i128::from(orig);
        let lhs = crate::exact::S384::from_i128(d2).mul(crate::exact::S384::from_i128(at.den));
        let rhs = crate::exact::S384::from_i128(at.num).mul(crate::exact::S384::from_u64(2));
        match lhs.cmp(&rhs) {
            std::cmp::Ordering::Less => has_low = true,
            std::cmp::Ordering::Greater => has_high = true,
            std::cmp::Ordering::Equal => return true,
        }
        if has_low && has_high {
            return true;
        }
    }
    false
}

struct ChordVariant {
    root_side: HashMap<usize, i8>,
    faces: Vec<(usize, i8)>,
    clean_meta: Option<CleanChordMeta>,
}

fn cell_axis_bounds(mesh: &Mesh, cell: usize, along_x: bool) -> (LineKey, LineKey) {
    let eb = mesh.local_cells[cell].exact_bounds(&mesh.space);
    if along_x {
        (eb[0], eb[2])
    } else {
        (eb[1], eb[3])
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_chord_root_masks(
    mesh: &Mesh,
    graph: &RootGraph,
    special_by_local: &HashMap<usize, &SpecialNode>,
    s_chord: &[usize],
    at: LineKey,
    lo_key: LineKey,
    hi_key: LineKey,
    along_x: bool,
) -> (BTreeMap<usize, u8>, Option<CleanChordMeta>, bool) {
    let mut root_mask: BTreeMap<usize, u8> = BTreeMap::new();
    let mut meta = CleanChordMeta::collinear(at);
    let mut all_straddlers_clean = true;
    let mut cut_or_pin_straddles = false;
    for &c in s_chord {
        let rc = graph.cell_root[c];
        let (c_lo, c_hi) = cell_axis_bounds(mesh, c, along_x);
        if c_lo < at && at < c_hi {
            if graph.is_cut_or_pin[rc] {
                cut_or_pin_straddles = true;
            }
            meta.body.0 = meta.body.0.min(c_lo);
            meta.body.1 = meta.body.1.max(c_hi);
            let (t_lo, t_hi) = cell_axis_bounds(mesh, c, !along_x);
            if t_lo <= lo_key {
                meta.at_lo.0 = meta.at_lo.0.min(c_lo);
                meta.at_lo.1 = meta.at_lo.1.max(c_hi);
            }
            if t_hi >= hi_key {
                meta.at_hi.0 = meta.at_hi.0.min(c_lo);
                meta.at_hi.1 = meta.at_hi.1.max(c_hi);
            }
            if graph.sourced[rc] || special_by_local.contains_key(&rc) {
                all_straddlers_clean = false;
            }
        }
        let side = mesh.local_cells[c].side_of_line_key(at, along_x, &mesh.space);
        let bit = match side {
            -1 => 1u8,
            0 => 2u8,
            _ => 4u8,
        };
        *root_mask.entry(rc).or_insert(0) |= bit;
    }
    (
        root_mask,
        all_straddlers_clean.then_some(meta),
        cut_or_pin_straddles,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_chord_variant(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    special_by_local: &HashMap<usize, &SpecialNode>,
    s_chord: &[usize],
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
    axis: Axis,
    tie_side: i8,
    budget: &mut OrthoBudget,
) -> Result<Option<ChordVariant>, Raised> {
    let along_x = axis == Axis::X;
    let lo_key = line_key_from_local_int(lo_int);
    let hi_key = line_key_from_local_int(hi_int);
    let (root_mask, clean_meta, cut_or_pin_straddles) = collect_chord_root_masks(
        mesh,
        graph,
        special_by_local,
        s_chord,
        at,
        lo_key,
        hi_key,
        along_x,
    );
    // Reject any chord geometrically crossed by a cut or pin root even when
    // that root's cell center lies wholly on one side of `at`.
    if cut_or_pin_straddles {
        return Ok(None);
    }

    let mut root_side: HashMap<usize, i8> = HashMap::with_capacity(root_mask.len());
    let mut local_cells: Vec<usize> = Vec::with_capacity(s_chord.len());
    let mut in_local: HashSet<usize> = HashSet::with_capacity(s_chord.len());
    for &c in s_chord {
        if in_local.insert(c) {
            local_cells.push(c);
        }
    }

    for (&u, &mask) in &root_mask {
        let assigned = match mask {
            1 => -1,
            4 => 1,
            2 => tie_side,
            _ => {
                // Never wrap an orthogonal chord around a straddling cut, via
                // array, or pin root, nor emit a partial chord that omits
                // current flowing inside the shorted root; flanking `∂B` chords
                // measure all entering and leaving wire current cleanly.
                if graph.is_cut_or_pin[u] {
                    return Ok(None);
                }
                let Some(&spec) = special_by_local.get(&u) else {
                    return Ok(None);
                };
                if !spec_stays_in_strip(spec, lo_int, hi_int, axis)
                    || spec_pin_blocks_axis(spec, at, axis, &mesh.space)
                {
                    return Ok(None);
                }
                budget.take_steps(spec.cells.len())?;
                for &c in &spec.cells {
                    if in_local.insert(c) {
                        local_cells.push(c);
                    }
                }
                let s = spec_side_of_axis(spec, at, axis);
                if s == 0 { tie_side } else { s }
            }
        };
        root_side.insert(u, assigned);
    }

    let mut seen_faces: HashSet<usize> = HashSet::new();
    let mut faces: Vec<(usize, i8)> = Vec::new();
    for &c in &local_cells {
        let rc = graph.cell_root[c];
        let sc = root_side[&rc];
        let incident = graph.cell_faces(c);
        budget.take_steps(incident.len().max(1))?;
        for &f in incident {
            if seen_faces.contains(&f) {
                continue;
            }
            let fg = face_geom[f];
            let in_strip = if fg.axis == axis {
                fg.lo < hi_key && lo_key < fg.hi
            } else {
                lo_key <= fg.at && fg.at <= hi_key
            };
            if !in_strip {
                continue;
            }
            let other = if mesh.a[f] == c { mesh.b[f] } else { mesh.a[f] };
            let ro = graph.cell_root[other];
            if rc == ro {
                continue;
            }
            let so = if let Some(&s) = root_side.get(&ro) {
                s
            } else {
                let s = mesh.local_cells[other].side_of_line_key(at, along_x, &mesh.space);
                if s == 0 { tie_side } else { s }
            };
            if sc != so {
                seen_faces.insert(f);
                let sign = if (mesh.a[f] == c) == (sc < so) { 1 } else { -1 };
                faces.push((f, sign));
            }
        }
    }

    if faces.is_empty() || !is_root_clean(mesh, graph, &faces) {
        return Ok(None);
    }
    budget.take_steps(sort_step_cost(faces.len()))?;
    faces.sort_unstable_by_key(|&(f, _)| f);
    faces.shrink_to_fit();
    Ok(Some(ChordVariant {
        root_side,
        faces,
        clean_meta,
    }))
}

#[derive(Clone, Copy)]
enum SampleKind {
    Strict,
    Neg,
    Pos,
}

#[derive(Clone, Copy)]
struct SampleCell {
    cell: usize,
    rel_a0: f64,
    rel_a1: f64,
    t0: LineKey,
    t1: LineKey,
    gap: f64,
    kind: SampleKind,
}

fn f64_order_key(v: f64) -> u64 {
    let bits = v.to_bits();
    if (bits >> 63) != 0 {
        !bits
    } else {
        bits ^ (1u64 << 63)
    }
}

fn pop_expired(heap: &mut BinaryHeap<Reverse<(u64, usize)>>, entries: &[SampleCell], ym: LineKey) {
    while let Some(&Reverse((_, idx))) = heap.peek() {
        if entries[idx].t1 <= ym {
            heap.pop();
        } else {
            break;
        }
    }
}

fn cells_share_axis_face(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    axis: Axis,
    cl: usize,
    cr: usize,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<bool, Raised> {
    let fl = graph.cell_faces(cl);
    let fr = graph.cell_faces(cr);
    let (scan, other) = if fl.len() <= fr.len() {
        (fl, cr)
    } else {
        (fr, cl)
    };
    take_steps(scan.len().max(1))?;
    Ok(scan.iter().any(|&f| {
        face_geom[f].axis == axis
            && ((mesh.a[f] == cl && mesh.b[f] == cr) || (mesh.a[f] == cr && mesh.b[f] == cl))
            && (mesh.a[f] == other || mesh.b[f] == other)
    }))
}

struct StrictCellCache {
    cell: usize,
    center: f64,
    at_center: bool,
    nbr_spans: Vec<(LineKey, LineKey, usize)>,
    cursor: usize,
}

#[allow(clippy::too_many_arguments)]
fn accumulate_sample_interval(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    strict_cell: Option<(usize, f64, f64)>,
    neg_cell: Option<(usize, f64, f64, f64)>,
    pos_cell: Option<(usize, f64, f64, f64)>,
    axis: Axis,
    at: LineKey,
    delta: f64,
    ya: LineKey,
    yb: LineKey,
    strict_cache: &mut Option<StrictCellCache>,
    adj_cache: &mut Option<(usize, usize, bool)>,
    acc: &mut BTreeMap<i64, f64>,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<f64, Raised> {
    let dy = LineKey::span_f64(ya, yb);
    if let Some((c, rel_a0, rel_a1)) = strict_cell {
        sample_inside_cell(
            mesh,
            face_geom,
            graph,
            c,
            rel_a0,
            rel_a1,
            axis,
            at,
            delta,
            ya,
            yb,
            strict_cache,
            acc,
            take_steps,
        )?;
        return Ok(dy);
    }
    if let (Some((cl, l0, l1, gl)), Some((cr, r0, r1, gr))) = (neg_cell, pos_cell) {
        let shared = match *adj_cache {
            Some((acl, acr, s)) if acl == cl && acr == cr => s,
            _ => {
                let s = cells_share_axis_face(mesh, face_geom, graph, axis, cl, cr, take_steps)?;
                *adj_cache = Some((cl, cr, s));
                s
            }
        };
        if shared {
            let (wl, wr) = (l1 - l0, r1 - r0);
            let denom = wl + wr;
            let rl = graph.root_to_global[graph.cell_root[cl]] as i64;
            let rr = graph.root_to_global[graph.cell_root[cr]] as i64;
            if denom > 0.0 {
                *acc.entry(rl).or_insert(0.0) += dy * (wr / denom);
                *acc.entry(rr).or_insert(0.0) += dy * (wl / denom);
            } else {
                *acc.entry(rl).or_insert(0.0) += 0.5 * dy;
                *acc.entry(rr).or_insert(0.0) += 0.5 * dy;
            }
            return Ok(dy);
        }
        // Empty space separates `cl` and `cr`: use only the boundary-incident cell.
        let c = if gl <= gr { cl } else { cr };
        let r = graph.root_to_global[graph.cell_root[c]] as i64;
        *acc.entry(r).or_insert(0.0) += dy;
        return Ok(dy);
    }
    if let Some((c, _, _, _)) = neg_cell.or(pos_cell) {
        // Sample lies on exterior boundary `∂U`: zero-flux Neumann stencil.
        let r = graph.root_to_global[graph.cell_root[c]] as i64;
        *acc.entry(r).or_insert(0.0) += dy;
        Ok(dy)
    } else {
        Ok(0.0)
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_sample_cells(
    mesh: &Mesh,
    axis: Axis,
    at: LineKey,
    delta: f64,
    lo: LineKey,
    hi: LineKey,
    bvh_pad: f64,
    rel_tol: f64,
    trans_pad: f64,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<(Vec<SampleCell>, Vec<LineKey>), Raised> {
    let along_x = axis == Axis::X;
    let at_c = at.to_centered_in(&mesh.space, along_x);
    let lo_c = lo.to_centered_in(&mesh.space, !along_x);
    let hi_c = hi.to_centered_in(&mesh.space, !along_x);
    let query = if along_x {
        [
            at_c - bvh_pad,
            lo_c - trans_pad,
            at_c + bvh_pad,
            hi_c + trans_pad,
        ]
    } else {
        [
            lo_c - trans_pad,
            at_c - bvh_pad,
            hi_c + trans_pad,
            at_c + bvh_pad,
        ]
    };
    let mut cands = Vec::new();
    mesh.cell_bvh
        .collect_touching_with_charge(&query, &mut cands, take_steps)?;

    let mut entries: Vec<SampleCell> = Vec::with_capacity(cands.len());
    let mut breaks: Vec<LineKey> = vec![lo, hi];
    for c in cands {
        let cell_geom = mesh.local_cells[c];
        let (t0, t1) = cell_geom.transverse_keys(&mesh.space, along_x);
        if !(t0 < hi && lo < t1) {
            continue;
        }
        let (rel_a0, rel_a1) = cell_geom.normal_bounds_rel_to(&mesh.space, along_x, at);
        let (kind, gap) = if rel_a0 < delta && delta < rel_a1 {
            (SampleKind::Strict, 0.0)
        } else if rel_a1 <= delta && delta - rel_a1 <= rel_tol {
            (SampleKind::Neg, delta - rel_a1)
        } else if rel_a0 >= delta && rel_a0 - delta <= rel_tol {
            (SampleKind::Pos, rel_a0 - delta)
        } else {
            continue;
        };
        entries.push(SampleCell {
            cell: c,
            rel_a0,
            rel_a1,
            t0,
            t1,
            gap,
            kind,
        });
        let c0 = t0.max(lo);
        let c1 = t1.min(hi);
        if c0 > lo && c0 < hi {
            breaks.push(c0);
        }
        if c1 > lo && c1 < hi {
            breaks.push(c1);
        }
    }
    take_steps(sort_step_cost(entries.len()).saturating_add(sort_step_cost(breaks.len())))?;
    entries.sort_unstable_by_key(|x| x.t0);
    breaks.sort_unstable();
    breaks.dedup();
    Ok((entries, breaks))
}

/// Samples potential weights along a fixed vertical (`axis == Axis::X`) or
/// horizontal (`axis == Axis::Y`) line at `at + delta` (evaluating normal-axis
/// cell intervals relative to `at` and keeping transverse endpoints exact so
/// 1 nm chords and small fixed offsets never collapse on `2^54 nm` pieces),
/// sweeping active cells in strict `O(K log K)` time via per-role gap-ordered
/// min-heaps with lazy expiration under `take_steps`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sample_line_weights_at(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    axis: Axis,
    at: LineKey,
    delta: f64,
    lo: LineKey,
    hi: LineKey,
    acc: &mut BTreeMap<i64, f64>,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<f64, Raised> {
    if hi <= lo {
        return Ok(0.0);
    }
    let along_x = axis == Axis::X;
    let (at_span, trans_span) = if along_x {
        (mesh.space.width as f64, mesh.space.height as f64)
    } else {
        (mesh.space.height as f64, mesh.space.width as f64)
    };
    let span_tol = (at_span * 4.0 * f64::EPSILON).max(1e-9);
    let bvh_pad = span_tol + delta.abs();
    let rel_tol = (delta.abs().max(1.0) * 4.0 * f64::EPSILON).max(1e-9);
    let trans_pad = (trans_span * 4.0 * f64::EPSILON).max(1e-9);
    let (entries, breaks) = collect_sample_cells(
        mesh, axis, at, delta, lo, hi, bvh_pad, rel_tol, trans_pad, take_steps,
    )?;

    let mut covered = 0.0f64;
    let mut covered_comp = 0.0f64;
    let mut next_entry = 0usize;
    let mut strict_heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    let mut neg_heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    let mut pos_heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    let mut strict_cache: Option<StrictCellCache> = None;
    let mut adj_cache: Option<(usize, usize, bool)> = None;
    for w in breaks.windows(2) {
        let (ya, yb) = (w[0], w[1]);
        if yb <= ya {
            continue;
        }
        take_steps(1)?;
        // Activate and expire cells directly against the exact interval bounds
        // `[ya, yb]` rather than a rounded midpoint `0.5 * (ya + yb)`, which
        // collapses onto an endpoint for adjacent `f64`s on `2^54 nm` bars.
        while next_entry < entries.len() && entries[next_entry].t0 <= ya {
            let e = entries[next_entry];
            if e.t1 >= yb {
                // Pre-pay both push and at-most-one lazy pop so step counts are
                // independent of traversal direction under reflection.
                take_steps(2)?;
                let item = Reverse((f64_order_key(e.gap), next_entry));
                match e.kind {
                    SampleKind::Strict => strict_heap.push(item),
                    SampleKind::Neg => neg_heap.push(item),
                    SampleKind::Pos => pos_heap.push(item),
                }
            }
            next_entry += 1;
        }
        pop_expired(&mut strict_heap, &entries, ya);
        pop_expired(&mut neg_heap, &entries, ya);
        pop_expired(&mut pos_heap, &entries, ya);
        let strict_cell = strict_heap
            .peek()
            .map(|&Reverse((_, i))| (entries[i].cell, entries[i].rel_a0, entries[i].rel_a1));
        let neg_cell = neg_heap.peek().map(|&Reverse((_, i))| {
            (
                entries[i].cell,
                entries[i].rel_a0,
                entries[i].rel_a1,
                entries[i].gap,
            )
        });
        let pos_cell = pos_heap.peek().map(|&Reverse((_, i))| {
            (
                entries[i].cell,
                entries[i].rel_a0,
                entries[i].rel_a1,
                entries[i].gap,
            )
        });
        let added = accumulate_sample_interval(
            mesh,
            face_geom,
            graph,
            strict_cell,
            neg_cell,
            pos_cell,
            axis,
            at,
            delta,
            ya,
            yb,
            &mut strict_cache,
            &mut adj_cache,
            acc,
            take_steps,
        )?;
        // Neumaier compensated sum keeps total covered length accurate and
        // reflection-invariant even when tiny 1 nm intervals follow 2^54 spans.
        let t = covered + added;
        if covered.abs() >= added.abs() {
            covered_comp += (covered - t) + added;
        } else {
            covered_comp += (added - t) + covered;
        }
        covered = t;
    }
    Ok(covered + covered_comp)
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn sample_line_weights(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    axis: Axis,
    at_local: i128,
    lo_local: i128,
    hi_local: i128,
    acc: &mut BTreeMap<i64, f64>,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<f64, Raised> {
    sample_line_weights_at(
        mesh,
        face_geom,
        graph,
        axis,
        ExactCoord::from_int(at_local),
        0.0,
        ExactCoord::from_int(lo_local),
        ExactCoord::from_int(hi_local),
        acc,
        take_steps,
    )
}

#[allow(clippy::too_many_arguments)]
fn sample_inside_cell(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    cell: usize,
    rel_a0: f64,
    rel_a1: f64,
    axis: Axis,
    at: LineKey,
    delta: f64,
    ya: LineKey,
    yb: LineKey,
    strict_cache: &mut Option<StrictCellCache>,
    acc: &mut BTreeMap<i64, f64>,
    take_steps: &mut impl FnMut(usize) -> Result<(), Raised>,
) -> Result<(), Raised> {
    let along_x = axis == Axis::X;
    let rc = graph.root_to_global[graph.cell_root[cell]] as i64;
    let dy = LineKey::span_f64(ya, yb);
    if strict_cache.as_ref().is_none_or(|c| c.cell != cell) {
        let center = 0.5 * (rel_a0 + rel_a1);
        let cell_w = rel_a1 - rel_a0;
        let at_center = (delta - center).abs() <= cell_w * 4.0 * f64::EPSILON;
        let mut nbr_spans: Vec<(LineKey, LineKey, usize)> = Vec::new();
        if !at_center {
            let toward_pos = delta > center;
            let incident = graph.cell_faces(cell);
            take_steps(incident.len().max(1))?;
            for &f in incident {
                let fg = face_geom[f];
                if fg.axis != axis {
                    continue;
                }
                let is_target_side = if toward_pos {
                    mesh.a[f] == cell
                } else {
                    mesh.b[f] == cell
                };
                if !is_target_side {
                    continue;
                }
                let nb = if toward_pos { mesh.b[f] } else { mesh.a[f] };
                if fg.hi > fg.lo {
                    nbr_spans.push((fg.lo, fg.hi, nb));
                }
            }
            take_steps(sort_step_cost(nbr_spans.len()))?;
            nbr_spans.sort_unstable_by_key(|x| x.0);
        }
        *strict_cache = Some(StrictCellCache {
            cell,
            center,
            at_center,
            nbr_spans,
            cursor: 0,
        });
    }
    let cache = strict_cache.as_mut().expect("strict cache populated");
    if cache.at_center {
        *acc.entry(rc).or_insert(0.0) += dy;
        return Ok(());
    }
    while cache.cursor < cache.nbr_spans.len() && cache.nbr_spans[cache.cursor].1 <= ya {
        cache.cursor += 1;
    }
    let mut y_cur = ya;
    let mut idx = cache.cursor;
    while idx < cache.nbr_spans.len() && cache.nbr_spans[idx].0 < yb {
        let (flo, fhi, nb) = cache.nbr_spans[idx];
        let ov0 = flo.max(ya);
        let ov1 = fhi.min(yb);
        if ov0 > y_cur {
            // Uncovered portion faces `∂U`: exact Neumann zero-flux stencil.
            *acc.entry(rc).or_insert(0.0) += LineKey::span_f64(y_cur, ov0);
        }
        let seg_lo = ov0.max(y_cur);
        if ov1 > seg_lo {
            let seg = LineKey::span_f64(seg_lo, ov1);
            let (nb_a0, nb_a1) =
                mesh.local_cells[nb].normal_bounds_rel_to(&mesh.space, along_x, at);
            let nb_center = 0.5 * (nb_a0 + nb_a1);
            let denom = (nb_center - cache.center).abs();
            let (w_rc, w_rn) = if denom > 0.0 {
                let dist_rc = (delta - cache.center).abs();
                let dist_nb = (delta - nb_center).abs();
                // Avoid catastrophic `1.0 - t` cancellation only when `delta`
                // sits vastly closer to `nb_center` than `cache.center` (e.g.
                // a `2^54 nm` cell abutting a `10 nm` cell).
                if dist_nb * 16.0 < denom {
                    let t_rc = (dist_nb / denom).clamp(0.0, 1.0);
                    (t_rc, 1.0 - t_rc)
                } else {
                    let t_nb = (dist_rc / denom).clamp(0.0, 1.0);
                    (1.0 - t_nb, t_nb)
                }
            } else {
                (1.0, 0.0)
            };
            let rn = graph.root_to_global[graph.cell_root[nb]] as i64;
            *acc.entry(rc).or_insert(0.0) += seg * w_rc;
            *acc.entry(rn).or_insert(0.0) += seg * w_rn;
            y_cur = ov1;
        }
        if fhi <= yb {
            cache.cursor = idx + 1;
        }
        idx += 1;
    }
    if y_cur < yb {
        *acc.entry(rc).or_insert(0.0) += LineKey::span_f64(y_cur, yb);
    }
    Ok(())
}

pub(crate) fn normalize_weight_map(acc: BTreeMap<i64, f64>, total: f64) -> Vec<(i64, f64)> {
    if total <= 0.0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(acc.len());
    for (r, w) in acc {
        if w > 0.0 {
            out.push((r, w / total));
        }
    }
    out.shrink_to_fit();
    out
}

#[allow(clippy::too_many_arguments)]
fn compute_poly_axis_ends(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    features: &PieceFeatures,
    axis: Axis,
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
    poly_min_width_nm: f64,
    budget: &mut OrthoBudget,
) -> Result<Option<PolyEnds>, Raised> {
    let along_x = axis == Axis::X;
    let Some((dist_lo, dist_hi)) = (if along_x {
        features
            .h_bvh
            .chord_clearances_at_x_budgeted(at, lo_int, hi_int, &mut |n| budget.take_steps(n))?
    } else {
        features
            .v_bvh
            .chord_clearances_at_y_budgeted(at, lo_int, hi_int, &mut |n| budget.take_steps(n))?
    }) else {
        return Ok(None);
    };
    let d = (poly_min_width_nm * 0.5).min(dist_lo).min(dist_hi);
    if !d.is_finite() || d <= 0.0 {
        return Ok(None);
    }
    let lo_key = line_key_from_local_int(lo_int);
    let hi_key = line_key_from_local_int(hi_int);
    let mut low_acc = BTreeMap::new();
    let mut high_acc = BTreeMap::new();
    let low_len = sample_line_weights_at(
        mesh,
        face_geom,
        graph,
        axis,
        at,
        -d,
        lo_key,
        hi_key,
        &mut low_acc,
        &mut |n| budget.take_steps(n),
    )?;
    let high_len = sample_line_weights_at(
        mesh,
        face_geom,
        graph,
        axis,
        at,
        d,
        lo_key,
        hi_key,
        &mut high_acc,
        &mut |n| budget.take_steps(n),
    )?;
    let low = normalize_weight_map(low_acc, low_len);
    let high = normalize_weight_map(high_acc, high_len);
    if low.is_empty() || high.is_empty() {
        return Ok(None);
    }
    Ok(Some((low, high)))
}

struct WitnessTracker {
    enabled: bool,
    total_faces: usize,
    overflow: bool,
    families: Vec<AxisWitnessFamily>,
}

impl WitnessTracker {
    fn new(piece_diagonals: usize) -> Self {
        Self {
            enabled: piece_diagonals > 0 && piece_diagonals <= MAX_PRUNED_DIAGONALS,
            total_faces: 0,
            overflow: false,
            families: Vec::new(),
        }
    }

    fn record_single(&mut self, length: f64, faces: &[(usize, i8)]) {
        if !self.enabled || self.overflow || faces.len() > MAX_PRUNE_FACES {
            return;
        }
        self.total_faces = self.total_faces.saturating_add(faces.len());
        if self.total_faces > MAX_PRUNE_INDEX_FACES {
            self.overflow = true;
            self.families.clear();
            return;
        }
        self.families.push(AxisWitnessFamily {
            length,
            variants: vec![faces.to_vec()],
        });
    }

    fn record_collapsed(&mut self, length: f64, faces_l: &[(usize, i8)], faces_h: &[(usize, i8)]) {
        if !self.enabled || self.overflow || faces_l.len().max(faces_h.len()) > MAX_PRUNE_FACES {
            return;
        }
        let added = faces_l.len().saturating_add(faces_h.len());
        self.total_faces = self.total_faces.saturating_add(added);
        if self.total_faces > MAX_PRUNE_INDEX_FACES {
            self.overflow = true;
            self.families.clear();
            return;
        }
        self.families.push(AxisWitnessFamily {
            length,
            variants: vec![faces_l.to_vec(), faces_h.to_vec()],
        });
    }
}

pub(super) fn axis_chord_reported_length(lo_int: i128, hi_int: i128) -> f64 {
    (hi_int - lo_int) as f64
}

fn make_axis_span(
    axis: Axis,
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
    space: &CoordSpace,
) -> (Span, super::ExactWorldCoord) {
    let along_x = axis == Axis::X;
    let (long_origin, trans_origin) = if along_x {
        (space.origin.0, space.origin.1)
    } else {
        (space.origin.1, space.origin.0)
    };
    let low = i64::try_from(i128::from(trans_origin) + lo_int).expect("axis span low in i64");
    let high = i64::try_from(i128::from(trans_origin) + hi_int).expect("axis span high in i64");
    let span = Span::Axis {
        axis,
        at: at.to_world_in(space, along_x),
        low,
        high,
    };
    let exact_at = super::ExactWorldCoord::from_line_key(at, long_origin);
    (span, exact_at)
}

struct PendingPolyOrtho {
    first_section: usize,
    copies: usize,
    axis: Axis,
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
}

struct OrthoSectionAccum {
    faces_budget: usize,
    total_faces: usize,
    total_sections: usize,
    sections: Vec<BuiltOrthoSection>,
    poly_chords: Vec<PendingPolyOrtho>,
    witnesses: WitnessTracker,
    full_clean_x: HashMap<(LineKey, i128, i128), CleanChordMeta>,
    full_clean_y: HashMap<(LineKey, i128, i128), CleanChordMeta>,
}

impl OrthoSectionAccum {
    fn new(faces_budget: usize, piece_diagonals: usize) -> Self {
        Self {
            faces_budget,
            total_faces: 0,
            total_sections: 0,
            sections: Vec::new(),
            poly_chords: Vec::new(),
            witnesses: WitnessTracker::new(piece_diagonals),
            full_clean_x: HashMap::new(),
            full_clean_y: HashMap::new(),
        }
    }

    fn over_budget(&self) -> bool {
        self.total_faces > self.faces_budget
    }

    fn drop_retained(&mut self) {
        self.sections.clear();
        self.sections.shrink_to_fit();
        self.poly_chords.clear();
        self.poly_chords.shrink_to_fit();
        self.witnesses.families.clear();
        self.witnesses.families.shrink_to_fit();
        self.full_clean_x.clear();
        self.full_clean_x.shrink_to_fit();
        self.full_clean_y.clear();
        self.full_clean_y.shrink_to_fit();
    }

    fn record_clean(&mut self, axis: Axis, key: (LineKey, i128, i128), meta: CleanChordMeta) {
        if self.over_budget() {
            return;
        }
        match axis {
            Axis::X => {
                self.full_clean_x.insert(key, meta);
            }
            Axis::Y => {
                self.full_clean_y.insert(key, meta);
            }
        }
    }

    fn push_section(
        &mut self,
        face_cost: usize,
        mut run: Run,
        poly_chord: Option<(Axis, LineKey, i128, i128)>,
    ) -> bool {
        self.total_faces = self.total_faces.saturating_add(face_cost);
        self.total_sections = self.total_sections.saturating_add(1);
        if self.over_budget() {
            self.drop_retained();
            return false;
        }
        run.faces.shrink_to_fit();
        let first_section = self.sections.len();
        self.sections.push(BuiltOrthoSection { run, ends: None });
        if let Some((axis, at, lo_int, hi_int)) = poly_chord {
            self.poly_chords.push(PendingPolyOrtho {
                first_section,
                copies: 1,
                axis,
                at,
                lo_int,
                hi_int,
            });
        }
        true
    }

    fn push_pair(
        &mut self,
        face_cost: usize,
        mut run_l: Run,
        mut run_h: Run,
        poly_chord: Option<(Axis, LineKey, i128, i128)>,
    ) -> bool {
        self.total_faces = self.total_faces.saturating_add(face_cost);
        self.total_sections = self.total_sections.saturating_add(2);
        if self.over_budget() {
            self.drop_retained();
            return false;
        }
        run_l.faces.shrink_to_fit();
        run_h.faces.shrink_to_fit();
        let first_section = self.sections.len();
        self.sections.push(BuiltOrthoSection {
            run: run_l,
            ends: None,
        });
        self.sections.push(BuiltOrthoSection {
            run: run_h,
            ends: None,
        });
        if let Some((axis, at, lo_int, hi_int)) = poly_chord {
            self.poly_chords.push(PendingPolyOrtho {
                first_section,
                copies: 2,
                axis,
                at,
                lo_int,
                hi_int,
            });
        }
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn extract_natural_axis_runs(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    line_faces: &BTreeMap<LineKey, Vec<usize>>,
    graph: &RootGraph,
    features: &PieceFeatures,
    axis: Axis,
    is_poly: bool,
    budget: &mut OrthoBudget,
    accum: &mut OrthoSectionAccum,
) -> Result<HashSet<(LineKey, i128, i128)>, Raised> {
    let mut covered: HashSet<(LineKey, i128, i128)> = HashSet::new();
    for (&at, faces_on_line) in line_faces {
        // Charge the disjoint chain traversal plus both passes of `is_root_clean`
        // across all faces on this line.
        budget
            .take_steps(faces_on_line.len().saturating_mul(3).max(1))
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        let chords = interior_chords_at_budgeted(at, axis, features, &mut |n| budget.take_steps(n))
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        // Charge each interior chord's `partition_point` lookup in `faces_on_line`.
        let chord_search = chords
            .len()
            .saturating_mul(binary_search_steps(faces_on_line.len()).saturating_add(1));
        budget
            .take_steps(chord_search)
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        for (lo_int, hi_int) in chords {
            let lo_key = line_key_from_local_int(lo_int);
            let hi_key = line_key_from_local_int(hi_int);
            let Some(chain) = natural_chain_covering(faces_on_line, face_geom, lo_key, hi_key)
            else {
                continue;
            };
            // Mark the chord covered even when a merged cut/pin root straddles
            // `at`, so critical-chord completion neither wraps around the cut's
            // perimeter nor emits a partial KCL-violating section.
            covered.insert((at, lo_int, hi_int));
            if !is_root_clean(mesh, graph, &chain) {
                continue;
            }
            let face_cost = chain.len();
            let (span, exact_at) = make_axis_span(axis, at, lo_int, hi_int, &mesh.space);
            let poly_chord = is_poly.then_some((axis, at, lo_int, hi_int));
            if accum.push_section(
                face_cost,
                Run {
                    span,
                    faces: chain,
                    exact_at: Some(exact_at),
                },
                poly_chord,
            ) {
                let faces = &accum.sections.last().expect("pushed").run.faces;
                accum.witnesses.record_single(span.length(), faces);
                accum.record_clean(axis, (at, lo_int, hi_int), CleanChordMeta::collinear(at));
            }
        }
    }
    Ok(covered)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_chord_cells(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    line_faces: &BTreeMap<LineKey, Vec<usize>>,
    axis: Axis,
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
    budget: &mut OrthoBudget,
) -> Result<Vec<usize>, Raised> {
    let along_x = axis == Axis::X;
    let at_c = at.to_centered_in(&mesh.space, along_x);
    let lo_c = mesh.space.local_int_to_centered_f64(lo_int, !along_x);
    let hi_c = mesh.space.local_int_to_centered_f64(hi_int, !along_x);
    let span = (mesh.space.width as f64).max(mesh.space.height as f64);
    let pad = (span * 1e-11).max(1e-9);
    let query = if along_x {
        [at_c - pad, lo_c - pad, at_c + pad, hi_c + pad]
    } else {
        [lo_c - pad, at_c - pad, hi_c + pad, at_c + pad]
    };
    let mut cands = Vec::new();
    mesh.cell_bvh
        .collect_touching_with_charge(&query, &mut cands, &mut |steps| budget.take_steps(steps))?;

    let mut seen: HashSet<usize> = HashSet::new();
    let mut s_chord = Vec::new();
    for c in cands {
        if mesh.local_cells[c].open_overlaps_axis_chord(at, lo_int, hi_int, along_x, &mesh.space)
            && seen.insert(c)
        {
            s_chord.push(c);
        }
    }
    budget.take_steps(binary_search_steps(line_faces.len()).max(1))?;
    if let Some(on_line) = line_faces.get(&at) {
        budget.take_steps(binary_search_steps(on_line.len()).saturating_mul(2))?;
        let lo_key = line_key_from_local_int(lo_int);
        let hi_key = line_key_from_local_int(hi_int);
        let start = on_line.partition_point(|&f| face_geom[f].hi <= lo_key);
        let end = on_line.partition_point(|&f| face_geom[f].lo < hi_key);
        let overlap_len = end.saturating_sub(start);
        budget.take_steps(overlap_len)?;
        for &f in &on_line[start..start + overlap_len] {
            if seen.insert(mesh.a[f]) {
                s_chord.push(mesh.a[f]);
            }
            if seen.insert(mesh.b[f]) {
                s_chord.push(mesh.b[f]);
            }
        }
    }
    Ok(s_chord)
}

#[allow(clippy::too_many_arguments)]
fn record_completed_chord(
    graph: &RootGraph,
    axis: Axis,
    at: LineKey,
    lo_int: i128,
    hi_int: i128,
    span: Span,
    exact_at: super::ExactWorldCoord,
    var_l: Option<ChordVariant>,
    var_h: Option<ChordVariant>,
    is_poly: bool,
    accum: &mut OrthoSectionAccum,
) {
    let poly_chord = is_poly.then_some((axis, at, lo_int, hi_int));
    match (var_l, var_h) {
        (None, None) => {}
        (Some(v), None) | (None, Some(v)) => {
            let face_cost = v.faces.len();
            if accum.push_section(
                face_cost,
                Run {
                    span,
                    faces: v.faces,
                    exact_at: Some(exact_at),
                },
                poly_chord,
            ) {
                let faces = &accum.sections.last().expect("pushed").run.faces;
                accum.witnesses.record_single(span.length(), faces);
                if let Some(meta) = v.clean_meta {
                    accum.record_clean(axis, (at, lo_int, hi_int), meta);
                }
            }
        }
        (Some(vl), Some(vh)) => {
            let clean_meta = vl.clean_meta;
            let reassigned: Vec<usize> = vl
                .root_side
                .iter()
                .filter_map(|(&u, &sl)| {
                    (sl == -1 && vh.root_side.get(&u).copied() == Some(1)).then_some(u)
                })
                .collect();
            if reassigned.is_empty() && vl.faces == vh.faces {
                let face_cost = vl.faces.len();
                if accum.push_section(
                    face_cost,
                    Run {
                        span,
                        faces: vl.faces,
                        exact_at: Some(exact_at),
                    },
                    poly_chord,
                ) {
                    let faces = &accum.sections.last().expect("pushed").run.faces;
                    accum.witnesses.record_single(span.length(), faces);
                    if let Some(meta) = clean_meta {
                        accum.record_clean(axis, (at, lo_int, hi_int), meta);
                    }
                }
            } else if !is_poly && graph.equals_pm_coboundary(&reassigned, &vh.faces, &vl.faces) {
                // Charge the reflection-invariant maximum variant face count so
                // collapsing `{C_L, C_H}` accepts/refuses identically under reflection.
                let face_cost = vl.faces.len().max(vh.faces.len());
                if accum.push_section(
                    face_cost,
                    Run {
                        span,
                        faces: vl.faces,
                        exact_at: Some(exact_at),
                    },
                    None,
                ) {
                    let faces_l = &accum.sections.last().expect("pushed").run.faces;
                    accum
                        .witnesses
                        .record_collapsed(span.length(), faces_l, &vh.faces);
                    if let Some(meta) = clean_meta {
                        accum.record_clean(axis, (at, lo_int, hi_int), meta);
                    }
                }
            } else {
                let face_cost = vl.faces.len().saturating_add(vh.faces.len());
                if accum.push_pair(
                    face_cost,
                    Run {
                        span,
                        faces: vl.faces,
                        exact_at: Some(exact_at),
                    },
                    Run {
                        span,
                        faces: vh.faces,
                        exact_at: Some(exact_at),
                    },
                    poly_chord,
                ) {
                    let n = accum.sections.len();
                    let faces_l = &accum.sections[n - 2].run.faces;
                    let faces_h = &accum.sections[n - 1].run.faces;
                    accum.witnesses.record_single(span.length(), faces_l);
                    accum.witnesses.record_single(span.length(), faces_h);
                    if let Some(meta) = clean_meta {
                        accum.record_clean(axis, (at, lo_int, hi_int), meta);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn complete_critical_axis_chords(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    line_faces: &BTreeMap<LineKey, Vec<usize>>,
    graph: &RootGraph,
    special_by_local: &HashMap<usize, &SpecialNode>,
    features: &PieceFeatures,
    crit_keys: &[LineKey],
    covered: &HashSet<(LineKey, i128, i128)>,
    axis: Axis,
    is_poly: bool,
    budget: &mut OrthoBudget,
    accum: &mut OrthoSectionAccum,
) -> Result<(), Raised> {
    for &at in crit_keys {
        budget
            .take_steps(1)
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        let chords = interior_chords_at_budgeted(at, axis, features, &mut |n| budget.take_steps(n))
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        budget
            .take_steps(chords.len())
            .map_err(|err| normalize_ortho_steps(err, budget))?;
        for (lo_int, hi_int) in chords {
            if covered.contains(&(at, lo_int, hi_int)) {
                continue;
            }
            let s_chord = collect_chord_cells(
                mesh, face_geom, line_faces, axis, at, lo_int, hi_int, budget,
            )
            .map_err(|err| normalize_ortho_steps(err, budget))?;
            if s_chord.is_empty() {
                continue;
            }
            let first_root = graph.cell_root[s_chord[0]];
            if graph.is_cut_or_pin[first_root]
                && s_chord.iter().all(|&c| graph.cell_root[c] == first_root)
            {
                continue;
            }
            let var_l = build_chord_variant(
                mesh,
                face_geom,
                graph,
                special_by_local,
                &s_chord,
                at,
                lo_int,
                hi_int,
                axis,
                -1,
                budget,
            )
            .map_err(|err| normalize_ortho_steps(err, budget))?;
            let var_h = build_chord_variant(
                mesh,
                face_geom,
                graph,
                special_by_local,
                &s_chord,
                at,
                lo_int,
                hi_int,
                axis,
                1,
                budget,
            )
            .map_err(|err| normalize_ortho_steps(err, budget))?;
            let (span, exact_at) = make_axis_span(axis, at, lo_int, hi_int, &mesh.space);
            record_completed_chord(
                graph, axis, at, lo_int, hi_int, span, exact_at, var_l, var_h, is_poly, accum,
            );
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn attach_poly_ortho_ends(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    graph: &RootGraph,
    features: &PieceFeatures,
    poly_min_width_nm: f64,
    sections: &mut [BuiltOrthoSection],
    poly_chords: &[PendingPolyOrtho],
    budget: &mut OrthoBudget,
) -> Result<(), Raised> {
    let mut collected: Vec<Option<PolyEnds>> = Vec::new();
    let mut total_poly_faces = 0usize;
    for chord in poly_chords {
        let ends = compute_poly_axis_ends(
            mesh,
            face_geom,
            graph,
            features,
            chord.axis,
            chord.at,
            chord.lo_int,
            chord.hi_int,
            poly_min_width_nm,
            budget,
        )
        .map_err(|err| normalize_ortho_steps(err, budget))?;
        let cost = ends.as_ref().map_or(0, |(lo, hi)| {
            lo.len()
                .saturating_add(hi.len())
                .saturating_mul(chord.copies)
        });
        total_poly_faces = total_poly_faces.saturating_add(cost);
        if total_poly_faces > budget.faces_left {
            collected.clear();
            collected.shrink_to_fit();
        } else {
            collected.push(ends);
        }
    }
    budget.take_faces(total_poly_faces)?;
    for (chord, ends) in poly_chords.iter().zip(collected) {
        if chord.copies == 2 {
            sections[chord.first_section + 1].ends = ends.clone();
        }
        sections[chord.first_section].ends = ends;
    }
    Ok(())
}

/// Extracts all final-root orthogonal cross-sections (`Span::Axis`) on one
/// piece: natural collinear edge-to-edge runs plus critical-coordinate
/// coboundary completion, witness-family staging for diagonal pruning, and
/// consistent fixed-offset `poly` sampling.
fn sorted_crit_keys(crit_int: &[i128], odd_flanks: &[LineKey]) -> Vec<LineKey> {
    let mut keys: Vec<LineKey> = crit_int
        .iter()
        .map(|&v| line_key_from_local_int(v))
        .chain(odd_flanks.iter().copied())
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn build_special_local_map<'a>(
    specials: &'a [SpecialNode],
    graph: &RootGraph,
) -> HashMap<usize, &'a SpecialNode> {
    let mut map = HashMap::with_capacity(specials.len());
    for spec in specials {
        if let Some(&local_r) = graph.global_to_local.get(&spec.root) {
            map.insert(local_r, spec);
        }
    }
    map
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn extract_ortho_sections(
    mesh: &Mesh,
    face_geom: &[FaceGeom],
    x_line_faces: &BTreeMap<LineKey, Vec<usize>>,
    y_line_faces: &BTreeMap<LineKey, Vec<usize>>,
    graph: &RootGraph,
    specials: &[SpecialNode],
    features: &PieceFeatures,
    odd_pin_x_flanks: &[LineKey],
    odd_pin_y_flanks: &[LineKey],
    piece_diagonals: usize,
    poly_min_width_nm: Option<f64>,
    budget: &mut OrthoBudget,
) -> Result<ExtractedOrtho, Raised> {
    let x_crit_raw = features
        .x_crit_int
        .len()
        .saturating_add(odd_pin_x_flanks.len());
    let y_crit_raw = features
        .y_crit_int
        .len()
        .saturating_add(odd_pin_y_flanks.len());
    let setup_steps = specials
        .len()
        .saturating_add(x_crit_raw)
        .saturating_add(y_crit_raw)
        .saturating_add(sort_step_cost(x_crit_raw))
        .saturating_add(sort_step_cost(y_crit_raw));
    budget
        .take_steps(setup_steps)
        .map_err(|err| normalize_ortho_steps(err, budget))?;

    let special_by_local = build_special_local_map(specials, graph);
    let is_poly = poly_min_width_nm.is_some();
    let mut accum = OrthoSectionAccum::new(budget.faces_left, piece_diagonals);

    let covered_x = extract_natural_axis_runs(
        mesh,
        face_geom,
        x_line_faces,
        graph,
        features,
        Axis::X,
        is_poly,
        budget,
        &mut accum,
    )?;
    let covered_y = extract_natural_axis_runs(
        mesh,
        face_geom,
        y_line_faces,
        graph,
        features,
        Axis::Y,
        is_poly,
        budget,
        &mut accum,
    )?;

    let x_crit = sorted_crit_keys(&features.x_crit_int, odd_pin_x_flanks);
    let y_crit = sorted_crit_keys(&features.y_crit_int, odd_pin_y_flanks);
    complete_critical_axis_chords(
        mesh,
        face_geom,
        x_line_faces,
        graph,
        &special_by_local,
        features,
        &x_crit,
        &covered_x,
        Axis::X,
        is_poly,
        budget,
        &mut accum,
    )?;
    complete_critical_axis_chords(
        mesh,
        face_geom,
        y_line_faces,
        graph,
        &special_by_local,
        features,
        &y_crit,
        &covered_y,
        Axis::Y,
        is_poly,
        budget,
        &mut accum,
    )?;

    budget
        .take_steps(sort_step_cost(accum.total_sections))
        .map_err(|err| normalize_ortho_steps(err, budget))?;
    budget.take_faces(accum.total_faces)?;
    if let Some(mw) = poly_min_width_nm
        && !accum.poly_chords.is_empty()
    {
        attach_poly_ortho_ends(
            mesh,
            face_geom,
            graph,
            features,
            mw,
            &mut accum.sections,
            &accum.poly_chords,
            budget,
        )?;
    }

    accum.sections.sort_by(|a, b| {
        super::cmp_span_with_exact(a.run.span, a.run.exact_at, b.run.span, b.run.exact_at)
    });
    Ok(ExtractedOrtho {
        sections: accum.sections,
        witnesses: accum.witnesses.families,
        witness_overflow: accum.witnesses.overflow,
        full_clean_x: accum.full_clean_x,
        full_clean_y: accum.full_clean_y,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;
    use crate::mesh::{DiagonalBudget, LayerSections, MOST_CELLS, MeshSize, meshed_raw_for_test};

    fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }

    /// Overflowing the piece-wide face budget on one axis (whether during
    /// natural extraction or critical completion) must immediately clear and
    /// shrink both `full_clean_x` and `full_clean_y` maps together with
    /// retained sections and witnesses.
    #[test]
    fn face_overflow_clears_both_axes_clean_chord_maps_immediately() {
        let piece = [rect(0, 0, 4, 8)];
        let raw = meshed_raw_for_test(
            &piece,
            MeshSize::int(2),
            3.0,
            &[],
            &[],
            &[],
            MOST_CELLS,
            LayerSections::KeepAllDiagonals,
            &mut DiagonalBudget::default(),
        )
        .expect("raw");
        let empty_set = HashSet::new();
        let empty_pins = HashMap::new();
        let graph = RootGraph::build(
            &raw.mesh,
            0,
            &mut |n| n,
            &empty_set,
            &empty_pins,
            &empty_set,
        );

        // Natural X has 1 chord of 4 faces (fits `faces_left = 4`), then the
        // first natural Y chord adds 2 faces (`6 > 4`) and must clear both
        // `full_clean_x` and `full_clean_y` immediately.
        let mut budget = OrthoBudget {
            steps_left: MOST_ORTHO_STEPS,
            faces_left: 4,
        };
        let mut accum = OrthoSectionAccum::new(budget.faces_left, 0);
        let _cov_x = extract_natural_axis_runs(
            &raw.mesh,
            &raw.face_geom,
            &raw.x_line_faces,
            &graph,
            &raw.features,
            Axis::X,
            false,
            &mut budget,
            &mut accum,
        )
        .expect("natural x");
        assert_eq!(accum.full_clean_x.len(), 1);
        assert!(accum.full_clean_y.is_empty());

        let _cov_y = extract_natural_axis_runs(
            &raw.mesh,
            &raw.face_geom,
            &raw.y_line_faces,
            &graph,
            &raw.features,
            Axis::Y,
            false,
            &mut budget,
            &mut accum,
        )
        .expect("natural y");
        assert!(accum.over_budget());
        assert!(accum.full_clean_x.is_empty());
        assert_eq!(accum.full_clean_x.capacity(), 0);
        assert!(accum.full_clean_y.is_empty());
        assert_eq!(accum.full_clean_y.capacity(), 0);
        assert!(accum.sections.is_empty());
        assert_eq!(accum.sections.capacity(), 0);
        assert!(accum.witnesses.families.is_empty());
        assert_eq!(accum.witnesses.families.capacity(), 0);

        // Critical-path overflow on Y while `full_clean_x` is populated must
        // likewise clear both axes' clean-chord maps immediately.
        let mut crit_accum = OrthoSectionAccum::new(1, 0);
        let dummy_key = (LineKey::from_int(2), 0, 8);
        crit_accum.record_clean(Axis::X, dummy_key, CleanChordMeta::collinear(dummy_key.0));
        assert_eq!(crit_accum.full_clean_x.len(), 1);
        let kept = crit_accum.push_section(
            2,
            Run {
                span: Span::Axis {
                    axis: Axis::Y,
                    at: 2.0,
                    low: 0,
                    high: 4,
                },
                faces: vec![(0, 1), (1, 1)],
                exact_at: None,
            },
            None,
        );
        assert!(!kept);
        assert!(crit_accum.over_budget());
        assert!(crit_accum.full_clean_x.is_empty());
        assert_eq!(crit_accum.full_clean_x.capacity(), 0);
        assert!(crit_accum.full_clean_y.is_empty());
        assert_eq!(crit_accum.full_clean_y.capacity(), 0);
    }
}
