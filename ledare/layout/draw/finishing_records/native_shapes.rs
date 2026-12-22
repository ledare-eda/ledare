// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The provenance of the shapes that the cell's rows and its other native
//! drawing drew, before its subcells are flattened into it
//! (`record_own_rows_and_instances`): each device's terminals with their
//! logical endpoints (terminal_endpoints.rs), the native vias' stacks, and the
//! wires, each with the row that owns it; and the cell's own placed blocks.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use circuit_rust_proto::ledare::device;
use connectivity::DeviceTerminalMatcher;
use draw_inputs::Failure;
use draw_rows::provenance::{DrawingProvenance, RowShapeKind};
use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::PlacedInstanceBinding;
use rows::native::Native;

use super::terminal_endpoints::{TerminalEndpointContext, terminal_endpoints};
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

/// Resolved row ownership for a native shape: keeps explicit user-declared row
/// names (including a row literally named `"rows"`) distinct from the generic
/// native-rows fallback.
#[derive(Clone, Debug)]
pub(super) struct ShapeOwner {
    pub(super) name: String,
    pub(super) is_fallback: bool,
}

/// A shape of the cell's: its index, its layer, its net, its rectangle and
/// its scope.
pub(super) type OwnShape = (usize, String, String, Rect, String);

/// `shapes` as the spacing and the fingers read them.
pub(super) fn spacing_shapes(shapes: &[OwnShape]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|(_, layer, net, rect, _)| spacing::Shape {
            layer: layer.as_str(),
            rect: *rect,
            net: net.as_str(),
        })
        .collect()
}

/// The row that owns each of the cell's shapes, by its index: the one that
/// the placement gives it, else "rows" of a shape among those that the rows
/// drew (`native`), and none of another.
struct Owners {
    by_shape: HashMap<usize, String>,
    native: Option<Range<usize>>,
}

impl Owners {
    fn of(&self, idx: usize) -> ShapeOwner {
        let in_native = self.native.as_ref().is_some_and(|r| r.contains(&idx));
        match self.by_shape.get(&idx) {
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
    }
}

/// The cell's own shapes before its subcells are flattened into it, with
/// what their provenance is read of: the shapes whose contributions and whose
/// owners are recorded already, by their indices; the row of each; and the
/// rails' rectangles, by layer and net, which are no via's pads.
struct OwnShapes<'a> {
    tech: &'a tech::Tech,
    shapes: Vec<OwnShape>,
    recorded_contribs: HashSet<u32>,
    recorded_owners: HashSet<u32>,
    owners: Owners,
    excluded_rail_rects: HashSet<(String, String, Rect)>,
}

impl OwnShapes<'_> {
    /// Records in `provenance` each netted conductor and cut: a device's
    /// terminal with its endpoints, as `devices` gives them, and each shape
    /// that isn't recorded yet as a native via's cut or pad or as a wire.
    fn record(
        &self,
        provenance: &mut DrawingProvenance,
        devices: &TerminalEndpointContext<'_>,
    ) -> Result<(), Stop> {
        let tech = self.tech;
        let matcher = DeviceTerminalMatcher::new(&spacing_shapes(&self.shapes), tech);
        let mut endpoints = terminal_endpoints(tech, &matcher, &self.shapes, devices, |idx| {
            self.owners.of(idx)
        });
        let native_vias = self.native_vias(&matcher);
        for (idx, layer, net, rect, scope) in &self.shapes {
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
            let owner = self.owners.of(*idx);
            let need_contrib = !self.recorded_contribs.contains(&shape_index);
            let need_owner = !self.recorded_owners.contains(&shape_index);

            if is_conductor && let Some(term_kind) = matcher.terminal_kind(layer, rect) {
                let endpoints = endpoints.remove(idx).unwrap_or_else(|| {
                    vec![format!("{}:{}:{net}", term_kind.as_str(), owner.name)]
                });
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

    /// The native cuts whose contributions aren't recorded yet and the pads
    /// about them, by their indices, each with its stack's name
    /// (`build_native_via_stacks`). A pad as wide or as high as a tap of its
    /// net is the tap's rail, not a pad.
    fn native_vias(
        &self,
        matcher: &DeviceTerminalMatcher,
    ) -> HashMap<usize, (RowShapeKind, String)> {
        let tech = self.tech;
        let mut tap_spans: HashSet<(String, String, i64, i64)> = HashSet::new();
        let mut native_cuts: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
        let mut native_conductors: Vec<(usize, &str, &str, Rect, &str)> = Vec::new();
        for (idx, layer, net, rect, scope) in &self.shapes {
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
            if self.recorded_contribs.contains(&shape_index) {
                continue;
            }
            if tech.is_cut(layer) {
                native_cuts.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
            } else if tech.is_conductor(layer) && matcher.terminal_kind(layer, rect).is_none() {
                native_conductors.push((*idx, layer.as_str(), net.as_str(), *rect, scope.as_str()));
            }
        }
        build_native_via_stacks(
            tech,
            &native_cuts,
            &native_conductors,
            &self.excluded_rail_rects,
            &tap_spans,
            &|idx| self.owners.of(idx),
        )
    }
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

        let own_shapes: Vec<OwnShape> = self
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

        OwnShapes {
            tech: &self.inputs.tech,
            shapes: own_shapes,
            recorded_contribs,
            recorded_owners,
            owners: Owners {
                by_shape: owner_by_shape,
                native: native_range,
            },
            excluded_rail_rects,
        }
        .record(&mut self.drawing.provenance, &endpoint_ctx)?;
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
