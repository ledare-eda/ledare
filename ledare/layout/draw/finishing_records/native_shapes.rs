// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The provenance of the shapes that the cell's rows and its other native
//! drawing drew, before its subcells are flattened into it
//! (`record_own_rows_and_instances`): each device's terminals with their
//! logical endpoints, the native vias' stacks, and the wires, each with the row
//! that owns it; and the cell's own placed blocks.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use circuit_rust_proto::ledare::device;
use draw_inputs::Failure;
use draw_rows::provenance::RowShapeKind;
use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::PlacedInstanceBinding;
use rows::native::Native;

use crate::checks::RowsView;
use crate::{Finishing, Stop, instances};

/// Builds a deterministic, stack-specific non-empty `via_name` shared by all
/// native cuts and enclosing native via pads belonging to one connected stack.
fn native_via_stack_name(
    scope: &str,
    owner: &str,
    net: &str,
    cut_layers: &str,
    stack_ordinal: usize,
) -> String {
    let origin = if !scope.is_empty() {
        scope
    } else if !owner.is_empty() {
        owner
    } else {
        "row"
    };
    if !net.is_empty() {
        format!("native:{origin}:{net}:{cut_layers}#{stack_ordinal}")
    } else {
        format!("native:{origin}:{cut_layers}#{stack_ordinal}")
    }
}

/// Checks whether a native non-terminal conductor shape acts as a tight
/// via-enclosure pad over unrecorded native cuts of the same `(net, scope)`
/// (such as MIM capacitor `m5`/`m4` top/bottom contact pads, resistor/diode
/// `up_to_m1` pads, or transistor contact landing pads) rather than a rail,
/// guard ring, bridging strap, or general wire.
///
/// Returns the indices into `native_cuts` covered by this pad when it qualifies
/// as a native via pad, or `None` when it should remain a wire.
#[allow(clippy::too_many_arguments)]
fn classify_native_via_pad(
    tech: &tech::Tech,
    shape_idx: usize,
    layer: &str,
    net: &str,
    rect: &Rect,
    scope: &str,
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    tap_spans: &HashSet<(String, String, i64, i64)>,
    native_cuts: &[(usize, &str, &str, Rect, &str)],
    native_conductors: &[(usize, &str, &str, Rect, &str)],
) -> Option<Vec<usize>> {
    if !tech.conductors().contains(&layer) {
        return None;
    }
    if excluded_rail_rects.contains(&(layer.to_string(), net.to_string(), *rect)) {
        return None;
    }
    if tap_spans.contains(&(net.to_string(), scope.to_string(), rect.x0, rect.x1))
        || tap_spans.contains(&(net.to_string(), scope.to_string(), rect.y0, rect.y1))
    {
        return None;
    }

    let mut covered_cut_positions: Vec<usize> = Vec::new();
    let mut covered_cut_rects: Vec<Rect> = Vec::new();
    let mut covered_cut_layers: BTreeSet<&str> = BTreeSet::new();
    for (pos, &(_, cut_layer, cut_net, cut_rect, cut_scope)) in native_cuts.iter().enumerate() {
        if cut_net != net || cut_scope != scope || !rect.contains(&cut_rect) {
            continue;
        }
        if tech
            .connects(cut_layer)
            .is_ok_and(|connected| connected.contains(&layer))
        {
            covered_cut_positions.push(pos);
            covered_cut_rects.push(cut_rect);
            covered_cut_layers.insert(cut_layer);
        }
    }
    if covered_cut_rects.is_empty() {
        return None;
    }

    // If a strictly smaller native conductor on the same (layer, net, scope)
    // already encloses some of these cuts (for example, parallel resistor unit
    // pads bridged by a spanning `m1` bar), this outer shape is a bridging
    // strap/wire rather than a via pad.
    let bridges_smaller_pads = native_conductors.iter().any(
        |&(other_idx, other_layer, other_net, other_rect, other_scope)| {
            other_idx != shape_idx
                && other_layer == layer
                && other_net == net
                && other_scope == scope
                && other_rect != *rect
                && rect.contains(&other_rect)
                && covered_cut_rects.iter().any(|c| other_rect.contains(c))
        },
    );
    if bridges_smaller_pads {
        return None;
    }

    let cuts_bbox = Rect::bounding(covered_cut_rects)?;
    let left = cuts_bbox.x0 - rect.x0;
    let right = rect.x1 - cuts_bbox.x1;
    let bottom = cuts_bbox.y0 - rect.y0;
    let top = rect.y1 - cuts_bbox.y1;

    let mut base_margin = 0i64;
    for &cut_layer in &covered_cut_layers {
        let enc = tech
            .enclosure(layer, cut_layer)
            .map_or(0, |e| e.sides.max(e.ends));
        let matched = tech.matched_enclosure(layer, cut_layer).unwrap_or(0);
        base_margin = base_margin.max(enc.max(matched));
    }

    let mut min_pad_width = tech.width(layer).unwrap_or(0);
    for cut_rule in &tech.pdk().layout.cuts {
        if cut_rule.below.iter().any(|below| below == layer) {
            let enc = tech
                .enclosure(layer, &cut_rule.name)
                .map_or(0, |e| e.sides.max(e.ends));
            let matched = tech.matched_enclosure(layer, &cut_rule.name).unwrap_or(0);
            min_pad_width = min_pad_width.max(cut_rule.size_nm + 2 * enc.max(matched));
        }
    }

    let grid = tech.grid().max(1);
    let min_area = tech.area(layer).unwrap_or(0);
    let axis_tight = |lo: i64, hi: i64, span: i64, other_span: i64| -> bool {
        if lo <= base_margin && hi <= base_margin {
            return true;
        }
        let symmetric = (lo - hi).abs() <= 2 * grid;
        if !symmetric {
            return false;
        }
        if span <= min_pad_width + 2 * grid {
            return true;
        }
        min_area > 0
            && i128::from((span - 2 * grid).max(0)) * i128::from(other_span) < i128::from(min_area)
    };
    if !axis_tight(left, right, rect.width(), rect.height())
        || !axis_tight(bottom, top, rect.height(), rect.width())
    {
        return None;
    }

    Some(covered_cut_positions)
}

/// Groups native cuts and their enclosing native via pads into connected stacks
/// so every cut and every pad in one stack shares a common, stack-specific
/// `via_name`, while separate stacks on the same row receive distinct names.
#[allow(clippy::too_many_arguments)]
fn build_native_via_stacks(
    tech: &tech::Tech,
    native_cuts: &[(usize, &str, &str, Rect, &str)],
    native_conductors: &[(usize, &str, &str, Rect, &str)],
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    tap_spans: &HashSet<(String, String, i64, i64)>,
    owner_for: &impl Fn(usize) -> ShapeOwner,
) -> HashMap<usize, (RowShapeKind, String)> {
    let mut native_pads: Vec<(usize, Vec<usize>)> = Vec::new();
    for &(shape_idx, layer, net, rect, scope) in native_conductors {
        if let Some(covered_cuts) = classify_native_via_pad(
            tech,
            shape_idx,
            layer,
            net,
            &rect,
            scope,
            excluded_rail_rects,
            tap_spans,
            native_cuts,
            native_conductors,
        ) {
            native_pads.push((shape_idx, covered_cuts));
        }
    }

    let num_cuts = native_cuts.len();
    let total = num_cuts + native_pads.len();
    let mut parent: Vec<usize> = (0..total).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    fn unite(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            if ra < rb {
                parent[rb] = ra;
            } else {
                parent[ra] = rb;
            }
        }
    }

    for (pad_pos, (_, covered_cuts)) in native_pads.iter().enumerate() {
        let pad_node = num_cuts + pad_pos;
        for &cut_pos in covered_cuts {
            unite(&mut parent, pad_node, cut_pos);
        }
    }

    let mut components: BTreeMap<usize, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for cut_pos in 0..num_cuts {
        let root = find(&mut parent, cut_pos);
        components.entry(root).or_default().0.push(cut_pos);
    }
    for pad_pos in 0..native_pads.len() {
        let root = find(&mut parent, num_cuts + pad_pos);
        components.entry(root).or_default().1.push(pad_pos);
    }

    struct StackInfo<'a> {
        scope: &'a str,
        owner: String,
        net: &'a str,
        cut_layers: String,
        min_shape_idx: usize,
        cut_shapes: Vec<usize>,
        pad_shapes: Vec<usize>,
    }

    let mut stacks: Vec<StackInfo<'_>> = Vec::with_capacity(components.len());
    for (cut_positions, pad_positions) in components.into_values() {
        if cut_positions.is_empty() {
            continue;
        }
        let mut cut_layers_set: BTreeSet<&str> = BTreeSet::new();
        let mut cut_shapes: Vec<usize> = Vec::with_capacity(cut_positions.len());
        let mut min_shape_idx = usize::MAX;
        for &cut_pos in &cut_positions {
            let (shape_idx, layer, _, _, _) = native_cuts[cut_pos];
            cut_layers_set.insert(layer);
            cut_shapes.push(shape_idx);
            min_shape_idx = min_shape_idx.min(shape_idx);
        }
        let mut pad_shapes: Vec<usize> = Vec::with_capacity(pad_positions.len());
        for &pad_pos in &pad_positions {
            let shape_idx = native_pads[pad_pos].0;
            pad_shapes.push(shape_idx);
            min_shape_idx = min_shape_idx.min(shape_idx);
        }
        let (_, _, net, _, scope) = native_cuts[cut_positions[0]];
        let owner = owner_for(min_shape_idx).name;
        let cut_layers = cut_layers_set.into_iter().collect::<Vec<_>>().join("+");
        stacks.push(StackInfo {
            scope,
            owner,
            net,
            cut_layers,
            min_shape_idx,
            cut_shapes,
            pad_shapes,
        });
    }

    stacks.sort_by(|a, b| {
        (a.scope, a.owner.as_str(), a.net, a.min_shape_idx).cmp(&(
            b.scope,
            b.owner.as_str(),
            b.net,
            b.min_shape_idx,
        ))
    });

    let mut ordinals: HashMap<(&str, &str, &str), usize> = HashMap::new();
    let mut by_shape: HashMap<usize, (RowShapeKind, String)> = HashMap::new();
    for stack in &stacks {
        let ordinal_entry = ordinals
            .entry((stack.scope, stack.owner.as_str(), stack.net))
            .or_insert(0);
        let ordinal = *ordinal_entry;
        *ordinal_entry += 1;
        let name = native_via_stack_name(
            stack.scope,
            &stack.owner,
            stack.net,
            &stack.cut_layers,
            ordinal,
        );
        for &shape_idx in &stack.cut_shapes {
            by_shape.insert(shape_idx, (RowShapeKind::ViaCut, name.clone()));
        }
        for &shape_idx in &stack.pad_shapes {
            by_shape.insert(shape_idx, (RowShapeKind::ViaPad, name.clone()));
        }
    }
    by_shape
}

/// Whether two rectangles overlap in interior area or share a positive-length
/// edge (excluding corner-only contact).
fn shares_edge_or_overlaps(a: &Rect, b: &Rect) -> bool {
    if a.overlaps(b) {
        return true;
    }
    let touch_x = (a.x1 == b.x0 || b.x1 == a.x0) && a.y0 < b.y1 && b.y0 < a.y1;
    let touch_y = (a.y1 == b.y0 || b.y1 == a.y0) && a.x0 < b.x1 && b.x0 < a.x1;
    touch_x || touch_y
}

/// Matches `fingers::is_beside`: whether diffusion `r` reaches `channel`'s
/// `side` edge from outside along a positive-length stretch.
fn is_beside_channel(channel: &Rect, side: fingers::Side, r: &Rect) -> bool {
    match side {
        fingers::Side::Left => {
            r.y1.min(channel.y1) > r.y0.max(channel.y0) && r.x0 < channel.x0 && channel.x0 <= r.x1
        }
        fingers::Side::Right => {
            r.y1.min(channel.y1) > r.y0.max(channel.y0) && r.x0 <= channel.x1 && channel.x1 < r.x1
        }
        fingers::Side::Bottom => {
            r.x1.min(channel.x1) > r.x0.max(channel.x0) && r.y0 < channel.y0 && channel.y0 <= r.y1
        }
        fingers::Side::Top => {
            r.x1.min(channel.x1) > r.x0.max(channel.x0) && r.y0 <= channel.y1 && channel.y1 < r.y1
        }
    }
}

/// Determines which axis the poly gate crosses `channel` along (`Y` means
/// vertical gate with left/right diffusions; `X` means horizontal gate with
/// bottom/top diffusions), as the fingers' recognition reads it.
fn channel_gate_direction(
    channel: &Rect,
    polys: &[spacing::Shape<'_>],
    diff_regions: &[spacing::Shape<'_>],
) -> fingers::Direction {
    let over: Vec<Rect> = polys
        .iter()
        .filter(|p| p.rect.overlaps(channel))
        .map(|p| p.rect)
        .collect();
    if let Some(rect) = Rect::bounding(over) {
        let mut crossing = Vec::new();
        if rect.y0 < channel.y0
            && rect.y1 > channel.y1
            && rect.x0 <= channel.x0
            && rect.x1 >= channel.x1
        {
            crossing.push(fingers::Direction::Y);
        }
        if rect.x0 < channel.x0
            && rect.x1 > channel.x1
            && rect.y0 <= channel.y0
            && rect.y1 >= channel.y1
        {
            crossing.push(fingers::Direction::X);
        }
        if crossing.len() > 1 {
            let has_side = |side: fingers::Side| {
                diff_regions
                    .iter()
                    .any(|d| is_beside_channel(channel, side, &d.rect))
            };
            let ended: Vec<fingers::Direction> = crossing
                .iter()
                .copied()
                .filter(|&dir| {
                    let (first, second) = match dir {
                        fingers::Direction::Y => (fingers::Side::Left, fingers::Side::Right),
                        fingers::Direction::X => (fingers::Side::Bottom, fingers::Side::Top),
                    };
                    has_side(first) && has_side(second)
                })
                .collect();
            if !ended.is_empty() {
                crossing = ended;
            }
        }
        if let Some(&dir) = crossing.first() {
            return dir;
        }
    }
    let has_lr = diff_regions.iter().any(|d| {
        is_beside_channel(channel, fingers::Side::Left, &d.rect)
            || is_beside_channel(channel, fingers::Side::Right, &d.rect)
    });
    if has_lr {
        fingers::Direction::Y
    } else {
        fingers::Direction::X
    }
}

/// Resolved row ownership for a native shape: keeps explicit user-declared row
/// names (including a row literally named `"rows"`) distinct from the generic
/// native-rows fallback.
#[derive(Clone, Debug)]
struct ShapeOwner {
    name: String,
    is_fallback: bool,
}

/// Groups physical shapes `(shape_idx, owner, is_fallback, net, rect)` into
/// connected components under `shares_edge_or_overlaps` within each `net` and
/// assigns each component a stable logical endpoint ID (`"<prefix>:<owner>:<net>"`
/// or `"<prefix>:<owner>:<net>:<k>"` when multiple disconnected components share
/// the same canonical owner and net).
fn assign_connected_physical_endpoints(
    prefix: &str,
    items: &[(usize, String, bool, String, Rect)],
) -> HashMap<usize, String> {
    if items.is_empty() {
        return HashMap::new();
    }
    let n = items.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for i in 0..n {
        for j in (i + 1)..n {
            if items[i].3 == items[j].3 && shares_edge_or_overlaps(&items[i].4, &items[j].4) {
                let ra = find(&mut parent, i);
                let rb = find(&mut parent, j);
                if ra != rb {
                    parent[rb] = ra;
                }
            }
        }
    }
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..n {
        by_root.entry(find(&mut parent, i)).or_default().push(i);
    }
    // Group components by `(canonical_owner, net)` so disconnected components
    // sharing the same owner get deterministic sorted `:0`, `:1`, ... suffixes.
    type CompEntry = ((i64, i64, i64, i64), Vec<usize>);
    let mut grouped: BTreeMap<(String, String), Vec<CompEntry>> = BTreeMap::new();
    for members in by_root.into_values() {
        let net = items[members[0]].3.clone();
        let mut preferred_owner: Option<&str> = None;
        let mut fallback_owner: Option<&str> = None;
        let mut min_key = (i64::MAX, i64::MAX, i64::MAX, i64::MAX);
        for &m in &members {
            let (_, ref owner, is_fallback, _, r) = items[m];
            min_key = min_key.min((r.y0, r.x0, r.y1, r.x1));
            if !owner.is_empty() {
                if !is_fallback {
                    preferred_owner = match preferred_owner {
                        Some(cur) if cur <= owner.as_str() => Some(cur),
                        _ => Some(owner.as_str()),
                    };
                } else {
                    fallback_owner.get_or_insert(owner.as_str());
                }
            }
        }
        let canon_owner = preferred_owner
            .or(fallback_owner)
            .unwrap_or("unowned")
            .to_string();
        grouped
            .entry((canon_owner, net))
            .or_default()
            .push((min_key, members));
    }
    let mut result: HashMap<usize, String> = HashMap::with_capacity(n);
    for ((canon_owner, net), mut comps) in grouped {
        comps.sort_by_key(|(k, _)| *k);
        let multiple = comps.len() > 1;
        for (comp_idx, (_, members)) in comps.into_iter().enumerate() {
            let label = if multiple {
                format!("{prefix}:{canon_owner}:{net}:{comp_idx}")
            } else {
                format!("{prefix}:{canon_owner}:{net}")
            };
            for m in members {
                result.insert(items[m].0, label.clone());
            }
        }
    }
    result
}

/// Schematic & placed-row device metadata used to resolve logical endpoint
/// identities (`"<device>.<terminal>"`, `"tap:..."`, `"dummy:..."`) for each
/// `TerminalPiece` recorded in `record_native_shapes_provenance`.
struct TerminalEndpointContext<'a> {
    mosfets: Vec<(String, circuit_rust_proto::ledare::Mosfet)>,
    resistors: HashMap<String, &'a circuit_rust_proto::ledare::PdkResistor>,
    capacitors: HashMap<String, &'a circuit_rust_proto::ledare::PdkCapacitor>,
    diodes: HashMap<String, &'a circuit_rust_proto::ledare::PdkDiode>,
    passive_units: Vec<(String, Rect)>,
    /// Placed row contacts carrying explicit `(device, terminal)`:
    /// `(row_name, device, terminal, net, rect)`.
    placed_contacts: Vec<(String, String, String, String, Rect)>,
    /// The fingers that the layout's drawings drew, each its channel and its
    /// device (`Finishing::drawn_fingers`).
    fingers: Vec<(Rect, String)>,
    /// Diode device names declared in each `Diodes` row.
    diode_rows: HashMap<String, Vec<String>>,
}

/// Records provenance for a slice of unrecorded native/row shapes belonging to
/// this cell before subcell flattening.
#[allow(clippy::too_many_arguments)]
fn record_native_shapes_provenance(
    provenance: &mut draw_rows::provenance::DrawingProvenance,
    tech: &tech::Tech,
    shapes: &[(usize, String, String, Rect, String)],
    recorded_contribs: &HashSet<u32>,
    recorded_owners: &HashSet<u32>,
    owner_for: impl Fn(usize) -> ShapeOwner,
    excluded_rail_rects: &HashSet<(String, String, Rect)>,
    endpoint_ctx: &TerminalEndpointContext<'_>,
) -> Result<(), Stop> {
    let spacing_shapes: Vec<spacing::Shape<'_>> = shapes
        .iter()
        .map(|(_, layer, net, rect, _)| spacing::Shape {
            layer: layer.as_str(),
            rect: *rect,
            net: net.as_str(),
        })
        .collect();
    let matcher = connectivity::DeviceTerminalMatcher::new(&spacing_shapes, tech);

    let mosfets_by_name: HashMap<&str, &circuit_rust_proto::ledare::Mosfet> = endpoint_ctx
        .mosfets
        .iter()
        .map(|(n, m)| (n.as_str(), m))
        .collect();
    let mosfet_channels = fingers::channels(
        &spacing_shapes,
        &endpoint_ctx.fingers,
        &endpoint_ctx.mosfets,
    );
    let poly_shapes: Vec<spacing::Shape<'_>> = spacing_shapes
        .iter()
        .filter(|s| s.layer == "poly" && !s.net.is_empty())
        .copied()
        .collect();
    let diff_shapes: Vec<spacing::Shape<'_>> = spacing_shapes
        .iter()
        .filter(|s| s.layer == "diff" && !s.net.is_empty())
        .copied()
        .collect();

    // First pass over terminal pieces to classify and identify physical-only
    // groups (taps, dummy gates, dummy diffusions) so touching subdivisions of
    // one physical tap or guard ring receive one shared logical endpoint.
    let mut classified_terminals: Vec<(usize, connectivity::DeviceTerminalKind, String)> =
        Vec::new();
    let mut resolved_endpoints: HashMap<usize, Vec<String>> = HashMap::new();
    let mut non_diode_taps: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_gates: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_diffs: Vec<(usize, String, bool, String, Rect)> = Vec::new();

    for (idx, layer, net, rect, _) in shapes {
        if net.is_empty() || tech.is_cut(layer) || !tech.is_conductor(layer) {
            continue;
        }
        let Some(term_kind) = matcher.terminal_kind(layer, rect) else {
            continue;
        };
        let owner = owner_for(*idx);
        classified_terminals.push((*idx, term_kind, owner.name.clone()));
        let mut eps: Vec<String> = Vec::new();
        match term_kind {
            connectivity::DeviceTerminalKind::Gate => {
                for (dev, ch) in &mosfet_channels {
                    if ch.overlaps(rect)
                        && mosfets_by_name
                            .get(dev.as_str())
                            .is_some_and(|m| m.g == *net)
                    {
                        eps.push(format!("{dev}.g"));
                    }
                }
                if eps.is_empty() {
                    dummy_gates.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
            connectivity::DeviceTerminalKind::Diff => {
                for (dev, ch) in &mosfet_channels {
                    if shares_edge_or_overlaps(ch, rect)
                        && let Some(m) = mosfets_by_name.get(dev.as_str())
                    {
                        if m.d == *net && m.s == *net {
                            // Tied drain and source: match `fingers::diffusions`
                            // convention (source on the first end: Left for
                            // vertical gates, Bottom for horizontal gates;
                            // drain on the second end: Right / Top).
                            let dir = channel_gate_direction(ch, &poly_shapes, &diff_shapes);
                            let (first, second) = match dir {
                                fingers::Direction::Y => {
                                    (fingers::Side::Left, fingers::Side::Right)
                                }
                                fingers::Direction::X => {
                                    (fingers::Side::Bottom, fingers::Side::Top)
                                }
                            };
                            if is_beside_channel(ch, first, rect) {
                                eps.push(format!("{dev}.s"));
                            }
                            if is_beside_channel(ch, second, rect) {
                                eps.push(format!("{dev}.d"));
                            }
                        } else {
                            if m.d == *net {
                                eps.push(format!("{dev}.d"));
                            }
                            if m.s == *net {
                                eps.push(format!("{dev}.s"));
                            }
                        }
                    }
                }
                if eps.is_empty() {
                    for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                        if endpoint_ctx.diodes.contains_key(dev)
                            && c_net == net
                            && c_rect.overlaps(rect)
                        {
                            eps.push(format!("{dev}.{term}"));
                        }
                    }
                }
                if eps.is_empty()
                    && !owner.is_fallback
                    && let Some(row_diodes) = endpoint_ctx.diode_rows.get(&owner.name)
                {
                    for dev in row_diodes {
                        if let Some(d) = endpoint_ctx.diodes.get(dev) {
                            if d.a == *net {
                                eps.push(format!("{dev}.a"));
                            }
                            if d.c == *net {
                                eps.push(format!("{dev}.c"));
                            }
                        }
                    }
                }
                if eps.is_empty() && endpoint_ctx.diode_rows.is_empty() {
                    let matching: Vec<String> = endpoint_ctx
                        .diodes
                        .iter()
                        .flat_map(|(dev, d)| {
                            let mut out = Vec::new();
                            if d.a == *net {
                                out.push(format!("{dev}.a"));
                            }
                            if d.c == *net {
                                out.push(format!("{dev}.c"));
                            }
                            out
                        })
                        .collect();
                    if matching.len() == 1 {
                        eps.extend(matching);
                    }
                }
                if eps.is_empty() {
                    dummy_diffs.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
            connectivity::DeviceTerminalKind::ResistorHead => {
                let mut contact_devices: HashSet<&str> = HashSet::new();
                for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                    if endpoint_ctx.resistors.contains_key(dev)
                        && c_net == net
                        && c_rect.overlaps(rect)
                    {
                        contact_devices.insert(dev.as_str());
                        eps.push(format!("{dev}.{term}"));
                    }
                }
                for (dev, body_rect) in &endpoint_ctx.passive_units {
                    if let Some(r) = endpoint_ctx.resistors.get(dev)
                        && shares_edge_or_overlaps(body_rect, rect)
                    {
                        if r.a == *net && r.b != *net {
                            eps.push(format!("{dev}.a"));
                        } else if r.b == *net && r.a != *net {
                            eps.push(format!("{dev}.b"));
                        } else if r.a == *net && r.b == *net {
                            if !contact_devices.contains(dev.as_str()) {
                                eps.push(format!("{dev}.a"));
                                eps.push(format!("{dev}.b"));
                            }
                        } else {
                            eps.push(format!("{dev}:internal:{net}"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (dev, r) in &endpoint_ctx.resistors {
                        if r.a == *net {
                            eps.push(format!("{dev}.a"));
                        }
                        if r.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    let lbl = if owner.name.is_empty() {
                        "unowned"
                    } else {
                        &owner.name
                    };
                    eps.push(format!("resistor_head:{lbl}:{net}"));
                }
            }
            connectivity::DeviceTerminalKind::CapacitorTopPlate
            | connectivity::DeviceTerminalKind::CapacitorBottomPlate => {
                let is_top = matches!(
                    term_kind,
                    connectivity::DeviceTerminalKind::CapacitorTopPlate
                );
                for (dev, plate_rect) in &endpoint_ctx.passive_units {
                    if let Some(c) = endpoint_ctx.capacitors.get(dev)
                        && plate_rect.overlaps(rect)
                    {
                        if is_top && c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if !is_top && c.b == *net {
                            eps.push(format!("{dev}.b"));
                        } else if c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if c.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (_, dev, term, c_net, c_rect) in &endpoint_ctx.placed_contacts {
                        if endpoint_ctx.capacitors.contains_key(dev)
                            && c_net == net
                            && c_rect.overlaps(rect)
                        {
                            eps.push(format!("{dev}.{term}"));
                        }
                    }
                }
                if eps.is_empty() {
                    for (dev, c) in &endpoint_ctx.capacitors {
                        if is_top && c.a == *net {
                            eps.push(format!("{dev}.a"));
                        } else if !is_top && c.b == *net {
                            eps.push(format!("{dev}.b"));
                        }
                    }
                }
                if eps.is_empty() {
                    let lbl = if owner.name.is_empty() {
                        "unowned"
                    } else {
                        &owner.name
                    };
                    eps.push(format!("{}:{lbl}:{net}", term_kind.as_str()));
                }
            }
            connectivity::DeviceTerminalKind::Tap => {
                if !owner.is_fallback
                    && let Some(row_diodes) = endpoint_ctx.diode_rows.get(&owner.name)
                {
                    for dev in row_diodes {
                        if let Some(d) = endpoint_ctx.diodes.get(dev) {
                            let inner_term = endpoint_ctx
                                .placed_contacts
                                .iter()
                                .find(|(r, cd, _, _, _)| r == &owner.name && cd == dev)
                                .map(|(_, _, t, _, _)| t.as_str());
                            match inner_term {
                                Some("a") if d.c == *net => eps.push(format!("{dev}.c")),
                                Some("c") if d.a == *net => eps.push(format!("{dev}.a")),
                                _ => {
                                    if d.a == *net {
                                        eps.push(format!("{dev}.a"));
                                    }
                                    if d.c == *net {
                                        eps.push(format!("{dev}.c"));
                                    }
                                }
                            }
                        }
                    }
                }
                if eps.is_empty() {
                    non_diode_taps.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
                }
            }
        }
        if !eps.is_empty() {
            eps.sort();
            eps.dedup();
            resolved_endpoints.insert(*idx, eps);
        }
    }
    for (idx, ep) in assign_connected_physical_endpoints("tap", &non_diode_taps) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    for (idx, ep) in assign_connected_physical_endpoints("dummy:gate", &dummy_gates) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    for (idx, ep) in assign_connected_physical_endpoints("dummy:diff", &dummy_diffs) {
        resolved_endpoints.insert(idx, vec![ep]);
    }
    let _ = classified_terminals;

    let mut tap_spans: HashSet<(String, String, i64, i64)> = HashSet::new();
    let mut native_cuts: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
    let mut native_conductors: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
    for (idx, layer, net, rect, scope) in shapes {
        if net.is_empty() {
            continue;
        }
        if layer == "tap" {
            tap_spans.insert((net.clone(), scope.clone(), rect.x0, rect.x1));
            tap_spans.insert((net.clone(), scope.clone(), rect.y0, rect.y1));
        }
        let Ok(shape_index) = u32::try_from(*idx) else {
            continue;
        };
        if recorded_contribs.contains(&shape_index) {
            continue;
        }
        if tech.is_cut(layer) {
            native_cuts.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
        } else if tech.is_conductor(layer) && matcher.terminal_kind(layer, rect).is_none() {
            native_conductors.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
        }
    }

    let native_vias = build_native_via_stacks(
        tech,
        &native_cuts,
        &native_conductors,
        excluded_rail_rects,
        &tap_spans,
        &owner_for,
    );

    for (idx, layer, net, rect, scope) in shapes {
        if net.is_empty() {
            continue;
        }
        let is_cut = tech.is_cut(layer);
        let is_conductor = !is_cut && tech.is_conductor(layer);
        if !is_cut && !is_conductor {
            continue;
        }
        let shape_index = u32::try_from(*idx)
            .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
        let owner = owner_for(*idx);
        let need_contrib = !recorded_contribs.contains(&shape_index);
        let need_owner = !recorded_owners.contains(&shape_index);

        if is_conductor && let Some(term_kind) = matcher.terminal_kind(layer, rect) {
            let endpoints = resolved_endpoints
                .remove(idx)
                .unwrap_or_else(|| vec![format!("{}:{}:{net}", term_kind.as_str(), owner.name)]);
            provenance.record_terminal_piece(
                shape_index,
                scope,
                &owner.name,
                owner.is_fallback,
                term_kind.as_str(),
                layer,
                net,
                rect,
                endpoints,
                need_contrib,
            );
            if need_owner {
                provenance.record_row_shape(
                    shape_index,
                    scope,
                    &owner.name,
                    layer,
                    net,
                    rect,
                    RowShapeKind::Wire,
                    "",
                    false,
                    true,
                );
            }
        } else if need_contrib || need_owner {
            let (row_kind, via_name) = if let Some((kind, name)) = native_vias.get(idx) {
                (*kind, name.clone())
            } else if is_cut {
                (
                    RowShapeKind::ViaCut,
                    native_via_stack_name(scope, &owner.name, net, layer, 0),
                )
            } else {
                (RowShapeKind::Wire, String::new())
            };
            provenance.record_row_shape(
                shape_index,
                scope,
                &owner.name,
                layer,
                net,
                rect,
                row_kind,
                &via_name,
                need_contrib,
                need_owner,
            );
        }
    }
    Ok(())
}

impl Finishing<'_, '_> {
    /// Resolves a placed non-subcell child instance's binding metadata against
    /// `self.inputs.bindings` and `self.inputs.children`.
    fn resolve_placed_instance_binding(
        &self,
        instance: &str,
        cell_name: &str,
        scope: &str,
        tf: Transform,
    ) -> PlacedInstanceBinding {
        let module_name = instances(self.module)
            .iter()
            .find(|i| i.name == instance)
            .map(|i| i.module.as_str())
            .unwrap_or(cell_name);
        let mut child_field = self
            .inputs
            .bindings
            .as_ref()
            .and_then(|b| b.instances.iter().find(|ib| ib.name == instance))
            .map(|ib| ib.child_field.clone())
            .unwrap_or_default();
        let (child_target_label, child_interface_digest) =
            match draw_rows::row_cells::resolve_child_instance_readonly(
                instance,
                module_name,
                self.inputs.tech.name(),
                self.inputs.bindings.as_ref(),
                &self.inputs.children,
            ) {
                Ok(at) => {
                    let child = self.inputs.children.child(at);
                    if child_field.is_empty()
                        && let Some(binding) = child.binding()
                    {
                        child_field = binding.field.clone();
                    }
                    let target_label = match child.binding() {
                        Some(b) if !b.target_label.is_empty() => b.target_label.clone(),
                        _ => child
                            .source()
                            .strip_suffix("'s layout")
                            .unwrap_or(child.source())
                            .to_string(),
                    };
                    let digest = child
                        .binding()
                        .and_then(|b| b.expected.as_ref())
                        .map(|e| e.interface_digest.clone())
                        .filter(|d| !d.is_empty())
                        .or_else(|| child.interface().map(physical_interface::interface_digest))
                        .unwrap_or_default();
                    (target_label, digest)
                }
                Err(_) => (String::new(), String::new()),
            };
        PlacedInstanceBinding {
            instance: instance.to_string(),
            scope: scope.to_string(),
            child_field,
            child_target_label,
            child_top_cell: cell_name.to_string(),
            child_interface_digest,
            x: tf.x,
            y: tf.y,
            rotation: tf.rotation,
            mirror: tf.mirror,
            ..Default::default()
        }
    }

    /// Records provenance for this cell's own native/row shapes (classifying
    /// device terminals with [`connectivity::DeviceTerminalMatcher`] without
    /// pin-overlap fallback, and native cut-enclosure pads as
    /// `CONTRIBUTION_VIA_PAD`) and its own direct non-subcell placements before
    /// subcell flattening begins.
    pub(super) fn record_own_rows_and_instances(&mut self) -> Result<(), Stop> {
        let mut owner_by_shape: HashMap<usize, String> = HashMap::new();
        let mut excluded_rail_rects: HashSet<(String, String, Rect)> = HashSet::new();
        let mut passive_units: Vec<(String, Rect)> = Vec::new();
        let mut placed_contacts: Vec<(String, String, String, String, Rect)> = Vec::new();
        let mut diode_rows: HashMap<String, Vec<String>> = HashMap::new();
        let native_range = if let Some(view) = RowsView::of(self)? {
            let [start, end, _] = self.drawing.rows.native_at;
            for u in &view.placed.passives {
                passive_units.push((u.device.clone(), cell_tree::rect(u.rect.as_option())));
            }
            if let Some(rows) = view.placed.rows.as_option() {
                for o in &rows.owners {
                    if let Ok(k) = usize::try_from(o.shape) {
                        owner_by_shape.insert(start + k, o.row.clone());
                    }
                }
                for row in &rows.rows {
                    if let Some(rail) = row.rail.as_option()
                        && let Some(shape) = rail.shape.as_option()
                    {
                        excluded_rail_rects.insert((
                            shape.layer.clone(),
                            shape.net.clone(),
                            cell_tree::rect(shape.rect.as_option()),
                        ));
                    }
                    for contact in &row.contacts {
                        if !contact.device.is_empty()
                            && !contact.terminal.is_empty()
                            && let Some(shape) = contact.shape.as_option()
                        {
                            placed_contacts.push((
                                row.name.clone(),
                                contact.device.clone(),
                                contact.terminal.clone(),
                                shape.net.clone(),
                                cell_tree::rect(shape.rect.as_option()),
                            ));
                        }
                    }
                }
            }
            for row in &view.rows {
                let Some(declared) = row.declaration.as_ref() else {
                    continue;
                };
                if let Native::Diodes(d) = rows::messages::native_of(declared) {
                    diode_rows.insert(row.name.clone(), d.names.clone());
                }
            }
            Some(start..end)
        } else {
            None
        };
        let mut resistors: HashMap<String, &circuit_rust_proto::ledare::PdkResistor> =
            HashMap::new();
        let mut capacitors: HashMap<String, &circuit_rust_proto::ledare::PdkCapacitor> =
            HashMap::new();
        let mut diodes: HashMap<String, &circuit_rust_proto::ledare::PdkDiode> = HashMap::new();
        for dev in crate::devices(self.module) {
            match &dev.kind {
                Some(device::Kind::PdkResistor(r)) => {
                    resistors.insert(dev.name.clone(), r);
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    capacitors.insert(dev.name.clone(), c);
                }
                Some(device::Kind::PdkDiode(d)) => {
                    diodes.insert(dev.name.clone(), d);
                }
                _ => {}
            }
        }
        let endpoint_ctx = TerminalEndpointContext {
            mosfets: self.mosfets(),
            resistors,
            capacitors,
            diodes,
            passive_units,
            placed_contacts,
            fingers: self.drawn_fingers()?,
            diode_rows,
        };
        for ring in &self.drawing.cell.guard_rings {
            for r in [
                ring.top.as_option(),
                ring.bottom.as_option(),
                ring.left.as_option(),
                ring.right.as_option(),
            ]
            .into_iter()
            .flatten()
            {
                let rect = cell_tree::rect(Some(r));
                excluded_rail_rects.insert(("m1".to_string(), ring.net.clone(), rect));
                excluded_rail_rects.insert(("li".to_string(), ring.net.clone(), rect));
            }
        }

        let recorded_contribs: HashSet<u32> = self
            .drawing
            .provenance
            .run_contributions
            .iter()
            .map(|c| c.shape_index)
            .collect();
        let recorded_owners: HashSet<u32> = self
            .drawing
            .provenance
            .layer_ownership
            .iter()
            .map(|o| o.shape_index)
            .collect();

        let own_shapes: Vec<(usize, String, String, Rect, String)> = self
            .drawing
            .cell
            .shapes
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                (
                    idx,
                    s.layer.clone(),
                    s.net.clone(),
                    cell_tree::rect(s.rect.as_option()),
                    s.scope.clone(),
                )
            })
            .collect();

        record_native_shapes_provenance(
            &mut self.drawing.provenance,
            &self.inputs.tech,
            &own_shapes,
            &recorded_contribs,
            &recorded_owners,
            |idx| {
                let in_native = native_range.as_ref().is_some_and(|r| r.contains(&idx));
                match owner_by_shape.get(&idx) {
                    Some(row_name) => ShapeOwner {
                        name: row_name.clone(),
                        is_fallback: false,
                    },
                    None => ShapeOwner {
                        name: if in_native {
                            "rows".to_string()
                        } else {
                            String::new()
                        },
                        is_fallback: true,
                    },
                }
            },
            &excluded_rail_rects,
            &endpoint_ctx,
        )?;
        self.drawing.provenance.resolve_finishing_origins();

        let direct_placements: Vec<(String, String, Transform)> = self
            .drawing
            .cell
            .placements
            .iter()
            .enumerate()
            .filter(|&(k, _)| !self.placed[k].subcell())
            .map(|(_, p)| (p.name.clone(), p.cell.clone(), crate::transform_of(p)))
            .collect();
        for (inst_name, cell_name, tf) in direct_placements {
            let binding = self.resolve_placed_instance_binding(&inst_name, &cell_name, "", tf);
            self.drawing.provenance.record_placed_instance(binding);
        }
        Ok(())
    }
}
