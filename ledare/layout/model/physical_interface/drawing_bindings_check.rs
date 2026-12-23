// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Whether [`DrawingBindings`] fit the drawn cell library that they describe:
//! every index, rectangle, net, scope and placement that they name.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::{Geometry, Rect as ProtoRect, cell};
use cell_tree::Tree;
use geometry::Rect;
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ContributionKind, DrawingBindings, FinishingKind, FinishingProvenance,
    ForwardedCopy, RunContribution, SiteBacking,
};

use crate::{FORMAT_VERSION, InterfaceError, Region, placed_child_instances};

#[cfg(test)]
#[path = "drawing_bindings_check_tests.rs"]
mod tests;

fn check_proto_rect(rect: Option<&ProtoRect>, ctx: &str) -> Result<Rect, InterfaceError> {
    let Some(r) = rect else {
        return Err(InterfaceError::Malformed(format!("{ctx}: missing rect")));
    };
    Rect::checked(r.x0, r.y0, r.x1, r.y1)
        .map_err(|_| InterfaceError::Malformed(format!("{ctx}: empty rect")))
}

/// The region of `proto`, which must be canonical and not empty.
fn check_strict_region(proto: &CanonicalRegion, ctx: &str) -> Result<Region, InterfaceError> {
    let region = Region::from_proto_strict(proto)
        .map_err(|e| InterfaceError::Malformed(format!("{ctx}: invalid region: {e}")))?;
    if region.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: region must be non-empty"
        )));
    }
    Ok(region)
}

fn check_shape_reference(
    shapes: &[cell_rust_proto::ledare::Shape],
    shape_index: u32,
    layer: &str,
    net: &str,
    rect: Option<&ProtoRect>,
    scope: &str,
    ctx: &str,
) -> Result<(), InterfaceError> {
    let expected_rect = check_proto_rect(rect, ctx)?;
    let idx = shape_index as usize;
    let Some(shape) = shapes.get(idx) else {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} out of bounds (cell has {} shapes)",
            shapes.len()
        )));
    };
    let actual_rect = cell_tree::rect(shape.rect.as_option());
    if shape.layer != layer {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} layer {:?} does not match cell shape layer {:?}",
            layer, shape.layer
        )));
    }
    if shape.net != net {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} net {:?} does not match cell shape net {:?}",
            net, shape.net
        )));
    }
    if actual_rect != expected_rect {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} rect {expected_rect} does not match cell shape rect \
             {actual_rect}"
        )));
    }
    if shape.scope != scope {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: shape_index {shape_index} scope {:?} does not match cell shape scope {:?}",
            scope, shape.scope
        )));
    }
    Ok(())
}

/// Validates index, geometry, scope, identity, and placement integrity of
/// `bindings` against the drawn cell library `tree`.
///
/// Every `shape_index` must be in bounds of the top cell's `shapes` and match
/// its `(layer, net, rect, scope)`; every `pin_index` must be in bounds of the
/// top cell's `pins` and match its `(net, layer, rect, scope)`; every
/// `contribution_id` referenced by `site_backings` must exist on the same net;
/// and `instances` must match all placed non-subcell child instances in `tree`.
pub fn validate_drawing_bindings(
    bindings: &DrawingBindings,
    tree: &Tree,
) -> Result<(), InterfaceError> {
    validate_drawing_bindings_inner(bindings, tree, false)
}

/// Validates an unmerged private subcell's [`DrawingBindings`] against its
/// drawn `tree`, permitting unmerged `flattened_subcells`, unresolved subcell
/// `child_pin_index` placeholders, and schematic child placements whose
/// `PlacedInstanceBinding`s reside in those not-yet-merged subcells.
pub(crate) fn validate_unmerged_drawing_bindings(
    bindings: &DrawingBindings,
    tree: &Tree,
) -> Result<(), InterfaceError> {
    validate_drawing_bindings_inner(bindings, tree, true)
}

fn validate_drawing_bindings_inner(
    bindings: &DrawingBindings,
    tree: &Tree,
    allow_unmerged_subcells: bool,
) -> Result<(), InterfaceError> {
    let geom = check_library(bindings, tree, allow_unmerged_subcells)?;
    check_source_handles(bindings)?;
    let contributions = check_run_contributions(bindings, geom)?;
    check_layer_ownership(bindings, geom)?;
    check_terminal_pieces(bindings, geom)?;
    check_finishing_provenance(bindings, geom, &contributions)?;
    check_forwarded_copies(bindings, geom, allow_unmerged_subcells)?;
    check_unattributed_pins(bindings, geom)?;
    check_site_backings(bindings, geom, &contributions)?;
    check_private_sites(bindings)?;
    check_instances(bindings, tree, allow_unmerged_subcells)
}

/// Checks that `bindings` are of the drawn library `tree` and, unless
/// `allow_unmerged_subcells`, merged, and returns the top cell's geometry.
fn check_library<'a>(
    bindings: &DrawingBindings,
    tree: &'a Tree,
    allow_unmerged_subcells: bool,
) -> Result<&'a Geometry, InterfaceError> {
    if bindings.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: bindings.format_version,
            expected: FORMAT_VERSION,
        });
    }
    let id = bindings.identity.as_option().ok_or_else(|| {
        InterfaceError::Malformed("DrawingBindings is missing identity".to_string())
    })?;
    if id.top_cell != tree.library().top {
        return Err(InterfaceError::IdentityMismatch(format!(
            "DrawingBindings top_cell {:?} does not match cell library top {:?}",
            id.top_cell,
            tree.library().top
        )));
    }
    if id.pdk != tree.library().pdk {
        return Err(InterfaceError::IdentityMismatch(format!(
            "DrawingBindings pdk {:?} does not match cell library pdk {:?}",
            id.pdk,
            tree.library().pdk
        )));
    }
    if tree.cells().is_empty() {
        return Err(InterfaceError::Malformed(
            "drawn cell library has no top cell".to_string(),
        ));
    }
    if !allow_unmerged_subcells && !bindings.flattened_subcells.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "DrawingBindings contains {} unmerged flattened_subcells entry(ies); merge subcell \
             bindings before validation or emission",
            bindings.flattened_subcells.len()
        )));
    }
    let Some(cell::Body::Geometry(geom)) = &tree.message(0).body else {
        return Err(InterfaceError::Malformed(format!(
            "top cell {:?} does not have a Geometry body",
            tree.library().top
        )));
    };
    Ok(geom)
}

fn check_source_handles(bindings: &DrawingBindings) -> Result<(), InterfaceError> {
    for (i, handle) in bindings.source_handles.iter().enumerate() {
        if handle.handle.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "source_handles[{i}]: handle must be non-empty"
            )));
        }
        match handle.orientation.as_known() {
            Some(Axis::AXIS_UNSPECIFIED | Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL) => {}
            _ => {
                return Err(InterfaceError::Malformed(format!(
                    "source_handles[{i}] ({}): unknown orientation {}",
                    handle.handle,
                    handle.orientation.to_i32()
                )));
            }
        }
        if let Some(loc) = handle.location.as_option()
            && loc.end_line > 0
            && (loc.line > loc.end_line
                || (loc.line == loc.end_line && loc.end_column > 0 && loc.column > loc.end_column))
        {
            return Err(InterfaceError::Malformed(format!(
                "source_handles[{i}] ({}): inverted source location {}:{}-{}:{}",
                handle.handle, loc.line, loc.column, loc.end_line, loc.end_column
            )));
        }
    }
    Ok(())
}

/// The run contributions by their ids.
type Contributions<'a> = HashMap<&'a str, &'a RunContribution>;

fn check_run_contributions<'a>(
    bindings: &'a DrawingBindings,
    geom: &Geometry,
) -> Result<Contributions<'a>, InterfaceError> {
    let mut contributions = Contributions::with_capacity(bindings.run_contributions.len());
    for (i, contrib) in bindings.run_contributions.iter().enumerate() {
        let ctx = format!("run_contributions[{i}] ({})", contrib.contribution_id);
        if contrib.contribution_id.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "run_contributions[{i}]: contribution_id must be non-empty"
            )));
        }
        if contributions
            .insert(contrib.contribution_id.as_str(), contrib)
            .is_some()
        {
            return Err(InterfaceError::Malformed(format!(
                "run_contributions[{i}]: duplicate contribution_id {:?}",
                contrib.contribution_id
            )));
        }
        match contrib.kind.as_known() {
            Some(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED) | None => {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: invalid ContributionKind {}",
                    contrib.kind.to_i32()
                )));
            }
            Some(_) => {}
        }
        let mut seen_segs: HashSet<&str> = HashSet::with_capacity(contrib.segment_handles.len());
        for (j, seg) in contrib.segment_handles.iter().enumerate() {
            if seg.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: segment_handles[{j}] must be non-empty"
                )));
            }
            if !seen_segs.insert(seg.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: duplicate segment handle {seg:?}"
                )));
            }
        }
        check_shape_reference(
            &geom.shapes,
            contrib.shape_index,
            &contrib.layer,
            &contrib.net,
            contrib.rect.as_option(),
            &contrib.scope,
            &ctx,
        )?;
    }
    Ok(contributions)
}

fn check_layer_ownership(
    bindings: &DrawingBindings,
    geom: &Geometry,
) -> Result<(), InterfaceError> {
    for (i, owner) in bindings.layer_ownership.iter().enumerate() {
        let ctx = format!("layer_ownership[{i}]");
        if owner.is_via_cut && owner.is_via_pad {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: cannot set both is_via_cut and is_via_pad"
            )));
        }
        check_shape_reference(
            &geom.shapes,
            owner.shape_index,
            &owner.layer,
            &owner.net,
            owner.rect.as_option(),
            &owner.scope,
            &ctx,
        )?;
    }
    Ok(())
}

fn check_terminal_pieces(
    bindings: &DrawingBindings,
    geom: &Geometry,
) -> Result<(), InterfaceError> {
    let mut piece_ids: HashSet<&str> = HashSet::with_capacity(bindings.terminal_pieces.len());
    for (i, piece) in bindings.terminal_pieces.iter().enumerate() {
        let ctx = format!("terminal_pieces[{i}] ({})", piece.piece_id);
        if piece.piece_id.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "terminal_pieces[{i}]: piece_id must be non-empty"
            )));
        }
        if !piece_ids.insert(piece.piece_id.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "terminal_pieces[{i}]: duplicate piece_id {:?}",
                piece.piece_id
            )));
        }
        if piece.terminal.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: terminal must be non-empty"
            )));
        }
        if piece.endpoints.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: endpoints must be non-empty"
            )));
        }
        for (j, ep) in piece.endpoints.iter().enumerate() {
            if ep.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: endpoints[{j}] must be non-empty"
                )));
            }
            if j > 0 && piece.endpoints[j - 1] >= *ep {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: endpoints must be strictly sorted and unique ({:?} >= {:?})",
                    piece.endpoints[j - 1],
                    ep
                )));
            }
        }
        check_shape_reference(
            &geom.shapes,
            piece.shape_index,
            &piece.layer,
            &piece.net,
            piece.rect.as_option(),
            &piece.scope,
            &ctx,
        )?;
    }
    Ok(())
}

fn check_finishing_provenance(
    bindings: &DrawingBindings,
    geom: &Geometry,
    contributions: &Contributions<'_>,
) -> Result<(), InterfaceError> {
    for (i, fin) in bindings.finishing_provenance.iter().enumerate() {
        let ctx = format!("finishing_provenance[{i}]");
        match fin.kind.as_known() {
            Some(FinishingKind::FINISHING_KIND_UNSPECIFIED) | None => {
                return Err(InterfaceError::Malformed(format!(
                    "{ctx}: invalid FinishingKind {}",
                    fin.kind.to_i32()
                )));
            }
            Some(_) => {}
        }
        check_shape_reference(
            &geom.shapes,
            fin.shape_index,
            &fin.layer,
            &fin.net,
            fin.rect.as_option(),
            &fin.scope,
            &ctx,
        )?;
        check_finishing_origin(fin, geom, contributions, &ctx)?;
    }
    Ok(())
}

/// Checks that the shape and the contribution that `fin` says it comes from, if
/// any, are on its net and the same.
fn check_finishing_origin(
    fin: &FinishingProvenance,
    geom: &Geometry,
    contributions: &Contributions<'_>,
    ctx: &str,
) -> Result<(), InterfaceError> {
    if let Some(orig_idx) = fin.origin_shape_index {
        if orig_idx == fin.shape_index {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: origin_shape_index {orig_idx} cannot equal shape_index"
            )));
        }
        let Some(orig_shape) = geom.shapes.get(orig_idx as usize) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: origin_shape_index {orig_idx} out of bounds (cell has {} shapes)",
                geom.shapes.len()
            )));
        };
        if orig_shape.net != fin.net {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: origin_shape_index {orig_idx} net {:?} does not match finishing net \
                 {:?}",
                orig_shape.net, fin.net
            )));
        }
    }
    if !fin.origin_contribution_id.is_empty() {
        let Some(origin) = contributions.get(fin.origin_contribution_id.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: references unknown origin_contribution_id {:?}",
                fin.origin_contribution_id
            )));
        };
        if origin.net != fin.net {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: origin_contribution_id {:?} is on net {:?}, expected {:?}",
                fin.origin_contribution_id, origin.net, fin.net
            )));
        }
        if let Some(orig_idx) = fin.origin_shape_index
            && origin.shape_index != orig_idx
        {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: origin_contribution_id {:?} targets shape_index {}, expected \
                 origin_shape_index {orig_idx}",
                fin.origin_contribution_id, origin.shape_index
            )));
        }
    }
    Ok(())
}

fn check_forwarded_copies(
    bindings: &DrawingBindings,
    geom: &Geometry,
    allow_unmerged_subcells: bool,
) -> Result<(), InterfaceError> {
    let mut seen_forwarded: HashSet<(u32, &str, &str, &str, &str)> =
        HashSet::with_capacity(bindings.forwarded_copies.len());
    for (i, fwd) in bindings.forwarded_copies.iter().enumerate() {
        let ctx = format!("forwarded_copies[{i}]");
        if fwd.instance.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: instance must be non-empty"
            )));
        }
        if fwd.child_port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: child_port must be non-empty"
            )));
        }
        if fwd.parent_port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: parent_port must be non-empty"
            )));
        }
        if !allow_unmerged_subcells && fwd.child_pin_index.is_some() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: unresolved subcell child_pin_index; merge subcell bindings first"
            )));
        }
        if !seen_forwarded.insert((
            fwd.pin_index,
            fwd.instance.as_str(),
            fwd.child_port.as_str(),
            fwd.child_site_key.as_str(),
            fwd.parent_site_key.as_str(),
        )) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate forwarded copy for (pin_index={}, instance={:?}, \
                 child_port={:?}, child_site_key={:?}, parent_site_key={:?})",
                fwd.pin_index,
                fwd.instance,
                fwd.child_port,
                fwd.child_site_key,
                fwd.parent_site_key
            )));
        }
        check_forwarded_pin(fwd, geom, &ctx)?;
    }
    Ok(())
}

/// Checks that the top cell's pin that `fwd` names is the parent port's, on its
/// layer and in its scope, and holds its rectangle and region.
fn check_forwarded_pin(
    fwd: &ForwardedCopy,
    geom: &Geometry,
    ctx: &str,
) -> Result<(), InterfaceError> {
    let expected_rect = check_proto_rect(fwd.rect.as_option(), ctx)?;
    let pin_idx = fwd.pin_index as usize;
    let Some(pin) = geom.pins.get(pin_idx) else {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_index {} out of bounds (cell has {} pins)",
            fwd.pin_index,
            geom.pins.len()
        )));
    };
    let actual_rect = cell_tree::rect(pin.rect.as_option());
    if pin.net != fwd.parent_port {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_index {} net {:?} does not match parent_port {:?}",
            fwd.pin_index, pin.net, fwd.parent_port
        )));
    }
    if pin.layer != fwd.layer {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_index {} layer {:?} does not match cell pin layer {:?}",
            fwd.pin_index, fwd.layer, pin.layer
        )));
    }
    if !actual_rect.contains(&expected_rect) {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_index {} rect {expected_rect} is not contained within cell pin rect \
             {actual_rect}",
            fwd.pin_index
        )));
    }
    if let Some(proto_reg) = fwd.region.as_option() {
        let fwd_region = check_strict_region(proto_reg, ctx)?;
        if fwd_region.bounds() != Some(expected_rect) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: region bounds {:?} do not match rect {expected_rect}",
                fwd_region.bounds()
            )));
        }
        if !fwd_region.rects().iter().all(|r| actual_rect.contains(r)) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {} region is not contained within cell pin rect \
                 {actual_rect}",
                fwd.pin_index
            )));
        }
    }
    if pin.scope != fwd.scope {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_index {} scope {:?} does not match cell pin scope {:?}",
            fwd.pin_index, fwd.scope, pin.scope
        )));
    }
    Ok(())
}

/// Checks that each copied pin without an attribution exists and is no
/// forwarded copy's.
fn check_unattributed_pins(
    bindings: &DrawingBindings,
    geom: &Geometry,
) -> Result<(), InterfaceError> {
    let forwarded_pin_indices: HashSet<u32> = bindings
        .forwarded_copies
        .iter()
        .map(|f| f.pin_index)
        .collect();
    let mut seen_unattributed_pins: HashSet<u32> =
        HashSet::with_capacity(bindings.unattributed_copied_pins.len());
    for (i, &pin_index) in bindings.unattributed_copied_pins.iter().enumerate() {
        let ctx = format!("unattributed_copied_pins[{i}]");
        if !seen_unattributed_pins.insert(pin_index) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate pin_index {pin_index}"
            )));
        }
        if (pin_index as usize) >= geom.pins.len() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} out of bounds (cell has {} pins)",
                geom.pins.len()
            )));
        }
        if forwarded_pin_indices.contains(&pin_index) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} is also present in forwarded_copies"
            )));
        }
    }
    Ok(())
}

fn check_site_backings(
    bindings: &DrawingBindings,
    geom: &Geometry,
    contributions: &Contributions<'_>,
) -> Result<(), InterfaceError> {
    let pin_ordinals = pin_ordinals(geom);
    let mut seen_site_backings: HashSet<(&str, &str)> =
        HashSet::with_capacity(bindings.site_backings.len());
    let mut port_backing_counts: HashMap<&str, (usize, bool)> = HashMap::new();
    for (i, backing) in bindings.site_backings.iter().enumerate() {
        let ctx = format!("site_backings[{i}] ({})", backing.port);
        if backing.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "site_backings[{i}]: port must be non-empty"
            )));
        }
        if !seen_site_backings.insert((backing.port.as_str(), backing.site_key.as_str())) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate site_backing for (port={:?}, site_key={:?})",
                backing.port, backing.site_key
            )));
        }
        let entry = port_backing_counts
            .entry(backing.port.as_str())
            .or_insert((0, false));
        entry.0 += 1;
        if backing.site_key.is_empty() {
            entry.1 = true;
        }
        check_backing_pins(backing, geom, &pin_ordinals, &ctx)?;
        check_backing_metal(backing, geom, contributions, &ctx)?;
        check_backing_points(backing, &ctx)?;
    }
    // In the backings' order, so that the first such port is named each time.
    for SiteBacking { port, .. } in &bindings.site_backings {
        let (count, has_empty_key) = port_backing_counts[port.as_str()];
        if count > 1 && has_empty_key {
            return Err(InterfaceError::Malformed(format!(
                "site_backings for port {port:?}: cannot combine an empty site_key with multiple \
                 pin backings ({count})"
            )));
        }
    }
    Ok(())
}

/// For each pin of the top cell, how many of its net's pins come before it.
fn pin_ordinals(geom: &Geometry) -> Vec<u32> {
    let mut port_pin_counts: HashMap<&str, u32> = HashMap::new();
    let mut pin_ordinals: Vec<u32> = Vec::with_capacity(geom.pins.len());
    for pin in &geom.pins {
        let next = port_pin_counts.entry(pin.net.as_str()).or_insert(0);
        pin_ordinals.push(*next);
        *next += 1;
    }
    pin_ordinals
}

/// Checks that the drawn pins behind a pin are its port's, each once and with its
/// ordinal.
fn check_backing_pins(
    backing: &SiteBacking,
    geom: &Geometry,
    pin_ordinals: &[u32],
    ctx: &str,
) -> Result<(), InterfaceError> {
    let mut seen_pins: HashSet<u32> = HashSet::with_capacity(backing.pin_indices.len());
    for &pin_index in &backing.pin_indices {
        if !seen_pins.insert(pin_index) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate pin_index {pin_index}"
            )));
        }
        let Some(pin) = geom.pins.get(pin_index as usize) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} out of bounds (cell has {} pins)",
                geom.pins.len()
            )));
        };
        if pin.net != backing.port {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_index {pin_index} net {:?} does not match port {:?}",
                pin.net, backing.port
            )));
        }
    }
    if backing.pin_shape_ordinals.len() != backing.pin_indices.len() {
        return Err(InterfaceError::Malformed(format!(
            "{ctx}: pin_shape_ordinals length {} does not match pin_indices length {}",
            backing.pin_shape_ordinals.len(),
            backing.pin_indices.len()
        )));
    }
    for (j, (&pin_index, &ordinal)) in backing
        .pin_indices
        .iter()
        .zip(&backing.pin_shape_ordinals)
        .enumerate()
    {
        let expected_ordinal = pin_ordinals[pin_index as usize];
        if ordinal != expected_ordinal {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: pin_shape_ordinals[{j}] ({ordinal}) does not match expected per-port \
                 ordinal {expected_ordinal} for pin_index {pin_index}"
            )));
        }
    }
    Ok(())
}

/// Checks that the shapes and contributions behind a pin are on its port's net.
fn check_backing_metal(
    backing: &SiteBacking,
    geom: &Geometry,
    contributions: &Contributions<'_>,
    ctx: &str,
) -> Result<(), InterfaceError> {
    for &shape_index in &backing.shape_indices {
        let Some(shape) = geom.shapes.get(shape_index as usize) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: shape_index {shape_index} out of bounds (cell has {} shapes)",
                geom.shapes.len()
            )));
        };
        if shape.net != backing.port {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: shape_index {shape_index} net {:?} does not match port {:?}",
                shape.net, backing.port
            )));
        }
    }
    for cid in &backing.contribution_ids {
        let Some(contrib) = contributions.get(cid.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: references unknown contribution_id {cid:?}"
            )));
        };
        if contrib.net != backing.port {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: contribution_id {cid:?} is on net {:?}, expected {:?}",
                contrib.net, backing.port
            )));
        }
    }
    Ok(())
}

/// Checks that a pin's representative points are on its layer and in its
/// region.
fn check_backing_points(backing: &SiteBacking, ctx: &str) -> Result<(), InterfaceError> {
    let backing_region = if let Some(proto_reg) = backing.region.as_option() {
        Some(check_strict_region(proto_reg, ctx)?)
    } else {
        None
    };
    for (j, pt) in backing.representative_points.iter().enumerate() {
        if pt.layer.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: representative_points[{j}] layer must be non-empty"
            )));
        }
        if !backing.layer.is_empty() && pt.layer != backing.layer {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: representative_points[{j}] layer {:?} does not match pin backing \
                 layer {:?}",
                pt.layer, backing.layer
            )));
        }
        if let Some(region) = &backing_region
            && !region.contains_point(pt.x_nm, pt.y_nm)
        {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: representative_points[{j}] ({}, {}) lies outside pin backing region",
                pt.x_nm, pt.y_nm
            )));
        }
    }
    Ok(())
}

fn check_private_sites(bindings: &DrawingBindings) -> Result<(), InterfaceError> {
    for (i, ps) in bindings.private_sites.iter().enumerate() {
        let ctx = format!("private_sites[{i}] ({}:{})", ps.scope, ps.port);
        if ps.scope.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: scope must be non-empty"
            )));
        }
        if ps.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: port must be non-empty"
            )));
        }
        if ps.layer.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: layer must be non-empty"
            )));
        }
        let Some(proto_reg) = ps.region.as_option() else {
            return Err(InterfaceError::Malformed(format!("{ctx}: missing region")));
        };
        check_strict_region(proto_reg, &ctx)?;
    }
    Ok(())
}

/// Checks that each instance binding is of an instance that the drawn cell
/// places so and, unless `allow_unmerged_subcells`, that each of those has one.
fn check_instances(
    bindings: &DrawingBindings,
    tree: &Tree,
    allow_unmerged_subcells: bool,
) -> Result<(), InterfaceError> {
    let placed_scan = placed_child_instances(tree, &[]);
    if !placed_scan.duplicates.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "drawn cell {:?} places duplicate non-subcell instance(s): {:?}",
            tree.library().top,
            placed_scan.duplicates
        )));
    }
    let mut seen_instances: HashSet<&str> = HashSet::with_capacity(bindings.instances.len());
    for (i, inst) in bindings.instances.iter().enumerate() {
        let ctx = format!("instances[{i}] ({})", inst.instance);
        if inst.instance.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "instances[{i}]: instance name must be non-empty"
            )));
        }
        if !seen_instances.insert(inst.instance.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: duplicate PlacedInstanceBinding"
            )));
        }
        let Some(embedded) = placed_scan.instances.get(inst.instance.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: instance is not placed as a non-subcell instance in {:?}",
                tree.library().top
            )));
        };
        if embedded.cell_name != inst.child_top_cell {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: child_top_cell {:?} does not match placed cell {:?}",
                inst.child_top_cell, embedded.cell_name
            )));
        }
        let tf = embedded.transform;
        if (inst.x, inst.y, inst.rotation, inst.mirror) != (tf.x, tf.y, tf.rotation, tf.mirror) {
            return Err(InterfaceError::Malformed(format!(
                "{ctx}: placement ({}, {}, {}, {}) does not match cell placement ({}, {}, {}, {})",
                inst.x, inst.y, inst.rotation, inst.mirror, tf.x, tf.y, tf.rotation, tf.mirror
            )));
        }
    }
    if !allow_unmerged_subcells {
        for placed_name in placed_scan.instances.keys() {
            if !seen_instances.contains(placed_name.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "DrawingBindings is missing PlacedInstanceBinding for placed instance \
                     {placed_name:?}"
                )));
            }
        }
    }
    Ok(())
}
