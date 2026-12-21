// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Shared drawing-provenance helpers for exact-region geometric
//! representative points, per-port pin-shape ordinal tracking, collision-free
//! `SiteBacking` construction, and recursive bottom-up subcell
//! `DrawingBindings` merging.
//!
//! Both `//ledare/layout/draw` (emitting local per-cell `DrawingBindings`) and
//! `//ledare/layout/model:physical_interface_tool` (`merge-bindings`, combining
//! subcell provenance outside ancestor `draw` actions) use this single
//! implementation.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Geometry, Library, Rect as ProtoRect, Shape, cell};
use cell_tree::Tree;
use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::{
    Axis, DrawingBindings, FinishingProvenance, FlattenedSubcell, ForwardedCopy, LayerOwnership,
    PhysicalInterface, PlacedInstanceBinding, PrivateSite, RunContribution, SiteBacking,
    SiteOrigin, SitePoint, SourceHandle, TerminalPiece,
};

use crate::region::Region;
use crate::{validate_drawing_bindings, validate_unmerged_drawing_bindings};

/// Full origin identity key for preserved forwarded geometric representative
/// points: `(pin_index, instance, child_port, child_site_key)`.
pub type ForwardedOriginKey = (u32, String, String, String);

fn proto_rect_inline(r: &Rect) -> MessageField<ProtoRect, buffa::Inline<ProtoRect>> {
    MessageField::some(ProtoRect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

/// Rotates an [`Axis`] by a multiple-of-90 degree `rotation`.
pub fn rotate_axis(axis: EnumValue<Axis>, rotation: i32) -> EnumValue<Axis> {
    if rotation.rem_euclid(180) == 0 {
        return axis;
    }
    match axis.as_known() {
        Some(Axis::AXIS_HORIZONTAL) => EnumValue::from(Axis::AXIS_VERTICAL),
        Some(Axis::AXIS_VERTICAL) => EnumValue::from(Axis::AXIS_HORIZONTAL),
        _ => axis,
    }
}

/// Computes the default integer-midpoint geometric [`SitePoint`] for `rect` on
/// `layer` in local coordinates.
pub fn midpoint_site_point(layer: &str, rect: &Rect) -> SitePoint {
    let dx = (i128::from(rect.x1) - i128::from(rect.x0)) / 2;
    let dy = (i128::from(rect.y1) - i128::from(rect.y0)) / 2;
    SitePoint {
        layer: layer.to_string(),
        x_nm: (i128::from(rect.x0) + dx) as i64,
        y_nm: (i128::from(rect.y0) + dy) as i64,
        ..Default::default()
    }
}

/// Computes a deterministic geometric [`SitePoint`] strictly covered by
/// `region` (`region.contains_point(x_nm, y_nm)`), returning `None` iff
/// `region` is empty.
pub fn region_site_point(layer: &str, region: &Region) -> Option<SitePoint> {
    let (x_nm, y_nm) = region.interior_point()?;
    Some(SitePoint {
        layer: layer.to_string(),
        x_nm,
        y_nm,
        ..Default::default()
    })
}

/// Selects a consistent child-local geometric representative point for
/// `site_region` carved from an underlying pin rectangle `pin_rect`: preserves
/// the pin's geometric midpoint whenever `site_region` covers it, and falls
/// back to [`region_site_point`] only when the pin midpoint lies outside (such
/// as in an L/U notch or sub-site split).
pub fn site_representative_point_for_pin(
    layer: &str,
    site_region: &Region,
    pin_rect: &Rect,
) -> Option<SitePoint> {
    let pin_pt = midpoint_site_point(layer, pin_rect);
    if site_region.contains_point(pin_pt.x_nm, pin_pt.y_nm) {
        Some(pin_pt)
    } else {
        region_site_point(layer, site_region)
    }
}

const IDENTITY_TRANSFORM: Transform = Transform {
    x: 0,
    y: 0,
    rotation: 0,
    mirror: false,
};

/// Walks a pin's `/`-separated `scope` path through `tree` (`cells.binpb`)
/// down to the originating descendant cell or flattened subcell scope that
/// drew the pin, returning the composed `origin_to_top` transform from that
/// originating cell's local coordinates into `tree` cell 0's coordinates.
pub fn originating_cell_transform(tree: &Tree, scope: &str) -> Transform {
    let mut cell_idx = 0usize;
    let mut composed = IDENTITY_TRANSFORM;
    let mut rem = scope;
    while !rem.is_empty() {
        let (segment, rest) = rem.split_once('/').unwrap_or((rem, ""));
        if segment.is_empty() {
            break;
        }
        if let Some(inst) = tree.cells()[cell_idx]
            .instances
            .iter()
            .find(|i| i.name == segment)
        {
            let Some(next) = inst.transform.checked_then(&composed) else {
                break;
            };
            composed = next;
            cell_idx = inst.cell;
            rem = rest;
            continue;
        }
        if let Some(sub) = tree
            .geometry(cell_idx)
            .subcells
            .iter()
            .find(|s| s.path == rem)
            && let Ok(sub_tf) =
                Transform::checked(sub.x, sub.y, i64::from(sub.rotation), sub.mirror)
            && let Some(next) = sub_tf.checked_then(&composed)
        {
            composed = next;
        }
        break;
    }
    composed
}

/// Library-backed equivalent of [`originating_cell_transform`] for callers
/// holding a [`Library`] before a [`Tree`] has been materialized.
pub fn originating_cell_transform_in_library(library: &Library, scope: &str) -> Transform {
    let mut cell_name = library.top.as_str();
    let mut composed = IDENTITY_TRANSFORM;
    let mut rem = scope;
    while !rem.is_empty() {
        let (segment, rest) = rem.split_once('/').unwrap_or((rem, ""));
        if segment.is_empty() {
            break;
        }
        let Some(geom) = library
            .cells
            .iter()
            .rev()
            .find(|c| c.name == cell_name)
            .and_then(|c| match &c.body {
                Some(cell::Body::Geometry(g)) => Some(g),
                _ => None,
            })
        else {
            break;
        };
        if let Some(p) = geom.placements.iter().find(|p| p.name == segment) {
            let Ok(step) = Transform::checked(p.x, p.y, i64::from(p.rotation), p.mirror) else {
                break;
            };
            let Some(next) = step.checked_then(&composed) else {
                break;
            };
            composed = next;
            cell_name = p.cell.as_str();
            rem = rest;
            continue;
        }
        if let Some(sub) = geom.subcells.iter().find(|s| s.path == rem)
            && let Ok(sub_tf) =
                Transform::checked(sub.x, sub.y, i64::from(sub.rotation), sub.mirror)
            && let Some(next) = sub_tf.checked_then(&composed)
        {
            composed = next;
        }
        break;
    }
    composed
}

/// Selects a cell-local geometric representative point for `site_region`
/// carved from `pin_rect` that remains invariant across arbitrary chains of
/// checked and unchecked wrappers (including mirrored symmetric U-shapes,
/// odd-width narrow L-shapes, and 180-degree rotated odd-height pins), without
/// reading any child's private `DrawingBindings`.
///
/// Pulls `site_region` and `pin_rect` back into the originating descendant
/// cell's frame via `origin_to_cell.checked_inverse()`, selects the point via
/// [`site_representative_point_for_pin`] in that originating frame, and
/// transforms it back through `origin_to_cell`.
pub fn originating_site_point(
    origin_to_cell: &Transform,
    layer: &str,
    site_region: &Region,
    pin_rect: &Rect,
) -> Option<SitePoint> {
    if *origin_to_cell != IDENTITY_TRANSFORM
        && let Some(inv) = origin_to_cell.checked_inverse()
        && let Some(orig_pin) = inv.checked_rect(pin_rect)
        && let Ok(orig_region) = site_region.transform(&inv)
        && !orig_region.is_empty()
        && let Some(orig_pt) = site_representative_point_for_pin(layer, &orig_region, &orig_pin)
        && let Some(moved_pt) = transform_site_point(origin_to_cell, &orig_pt)
    {
        return Some(moved_pt);
    }
    site_representative_point_for_pin(layer, site_region, pin_rect)
}

/// Transforms a geometric [`SitePoint`] by `tf`, returning `None` on 64-bit
/// coordinate overflow.
pub fn transform_site_point(tf: &Transform, pt: &SitePoint) -> Option<SitePoint> {
    let (x_nm, y_nm) = tf.checked_point(pt.x_nm, pt.y_nm)?;
    Some(SitePoint {
        layer: pt.layer.clone(),
        x_nm,
        y_nm,
        ..Default::default()
    })
}

/// Deduplicates and canonicalizes `ForwardedCopy` records by their exact
/// logical identity `(pin_index, instance, child_port, child_site_key,
/// parent_site_key)` while preserving first-seen order.
///
/// Whenever orthogonal rotations (such as 90°/270° or mirror+quarter-turn)
/// change a nonrectangular site's canonical slab subdivision so one parent pin
/// slab overlaps multiple forwarded subcell slabs of the same logical child
/// site, merging them unions their exact canonical `Region`s and recomputes
/// `rect = region.bounds()`, emitting a single canonical record per logical
/// `(pin_index, origin)`.
fn canonicalize_forwarded_copies(entries: Vec<ForwardedCopy>) -> Vec<ForwardedCopy> {
    let mut merged: Vec<ForwardedCopy> = Vec::with_capacity(entries.len());
    let mut index_by_key: HashMap<(u32, String, String, String, String), usize> =
        HashMap::with_capacity(entries.len());
    for entry in entries {
        let key = (
            entry.pin_index,
            entry.instance.clone(),
            entry.child_port.clone(),
            entry.child_site_key.clone(),
            entry.parent_site_key.clone(),
        );
        if let Some(&pos) = index_by_key.get(&key) {
            let existing = &mut merged[pos];
            let combined = forwarded_copy_region(existing).union(&forwarded_copy_region(&entry));
            if let Some(bounds) = combined.bounds() {
                existing.rect = proto_rect_inline(&bounds);
                existing.region = MessageField::some(combined.to_proto());
            }
            if existing.child_pin_index != entry.child_pin_index {
                existing.child_pin_index = None;
            }
        } else {
            let pos = merged.len();
            index_by_key.insert(key, pos);
            merged.push(entry);
        }
    }
    merged
}

fn forwarded_copy_region(fc: &ForwardedCopy) -> Region {
    if let Some(proto_reg) = fc.region.as_option()
        && let Ok(region) = Region::from_proto_normalized(proto_reg)
        && !region.is_empty()
    {
        return region;
    }
    let rect = cell_tree::rect(fc.rect.as_option());
    Region::from_rects([rect]).unwrap_or_else(|_| Region::empty())
}

fn site_backing_region(sb: &SiteBacking, sub_bindings: &DrawingBindings, layer: &str) -> Region {
    if let Some(proto_reg) = sb.region.as_option()
        && let Ok(region) = Region::from_proto_normalized(proto_reg)
        && !region.is_empty()
    {
        return region;
    }
    let mut union = Region::empty();
    for fc in &sub_bindings.forwarded_copies {
        if fc.parent_port != sb.port || fc.layer != layer {
            continue;
        }
        if !sb.pin_indices.is_empty() && !sb.pin_indices.contains(&fc.pin_index) {
            continue;
        }
        if !sb.site_key.is_empty()
            && !fc.parent_site_key.is_empty()
            && fc.parent_site_key != sb.site_key
        {
            continue;
        }
        union = union.union(&forwarded_copy_region(fc));
    }
    union
}

fn allocate_unique_key(base: String, used_keys: &mut HashSet<String>) -> String {
    if used_keys.insert(base.clone()) {
        return base;
    }
    for suffix in 0u64.. {
        let candidate = format!("{base}_{suffix}");
        if used_keys.insert(candidate.clone()) {
            return candidate;
        }
    }
    unreachable!("unbounded suffix search")
}

struct PinInfo {
    pin_idx: u32,
    port: String,
    layer: String,
    region: Region,
}

/// Builds `SiteBacking` associations over the finalized `cell.pins`,
/// `cell.shapes`, `forwarded_copies`, and `run_contributions`.
///
/// Key allocation is strictly collision-free:
/// - Only slices sharing an explicit non-empty `parent_site_key` are merged.
/// - Slices lacking `parent_site_key` remain distinct entries keyed by full
///   origin identity `(pin_idx, instance, child_port, child_site_key)`.
/// - Pass 1 allocates authored `child_site_key`s (raw if unique, then
///   `{instance}:{child_site_key}` if unique, else `pin_{pin_order}:{key}` with
///   collision-free suffixing).
/// - Pass 2 allocates unnamed slices (`""` when the port has one sole unnamed
///   slice, otherwise `pin_{pin_order}` with collision-free `_<k>` suffixing so
///   an authored site named `pin_1` never collides with an unnamed pin).
/// - Exact canonical `Region`s are recorded on every `SiteBacking` and used
///   (`overlaps_interior_rect`) for shape and contribution matching so shapes
///   in the empty notch of an L/U-shaped site are never attributed to it.
pub fn build_site_backings(
    cell: &Geometry,
    forwarded_copies: &[ForwardedCopy],
    run_contributions: &[RunContribution],
    forwarded_representative_points: &HashMap<ForwardedOriginKey, Vec<SitePoint>>,
) -> Vec<SiteBacking> {
    let mut pins: Vec<PinInfo> = Vec::with_capacity(cell.pins.len());
    for (idx, pin) in cell.pins.iter().enumerate() {
        let Ok(pin_idx) = u32::try_from(idx) else {
            continue;
        };
        let rect = cell_tree::rect(pin.rect.as_option());
        let region = Region::from_rects([rect]).unwrap_or_else(|_| Region::empty());
        pins.push(PinInfo {
            pin_idx,
            port: pin.net.clone(),
            layer: pin.layer.clone(),
            region,
        });
    }
    build_site_backings_from_pins(
        &pins,
        &cell.shapes,
        forwarded_copies,
        run_contributions,
        forwarded_representative_points,
    )
}

fn build_site_backings_from_pins(
    pins: &[PinInfo],
    shapes: &[Shape],
    forwarded_copies: &[ForwardedCopy],
    run_contributions: &[RunContribution],
    forwarded_representative_points: &HashMap<ForwardedOriginKey, Vec<SitePoint>>,
) -> Vec<SiteBacking> {
    let mut pins_by_port: BTreeMap<&str, Vec<&PinInfo>> = BTreeMap::new();
    for pin in pins {
        pins_by_port.entry(pin.port.as_str()).or_default().push(pin);
    }

    let mut forwarded_by_pin: HashMap<(&str, u32), Vec<&ForwardedCopy>> = HashMap::new();
    for fc in forwarded_copies {
        forwarded_by_pin
            .entry((fc.parent_port.as_str(), fc.pin_index))
            .or_default()
            .push(fc);
    }

    struct RawSlice<'a> {
        pin_order: usize,
        pin_idx: u32,
        layer: &'a str,
        region: Region,
        parent_site_key: &'a str,
        child_site_key: &'a str,
        instance: &'a str,
        child_port: &'a str,
    }

    let mut backings = Vec::new();
    for (port, port_pins) in pins_by_port {
        let mut slices: Vec<RawSlice<'_>> = Vec::new();
        for (pin_order, pin) in port_pins.iter().enumerate() {
            if let Some(fwds) = forwarded_by_pin.get(&(port, pin.pin_idx))
                && !fwds.is_empty()
            {
                for &fc in fwds {
                    slices.push(RawSlice {
                        pin_order,
                        pin_idx: pin.pin_idx,
                        layer: fc.layer.as_str(),
                        region: forwarded_copy_region(fc),
                        parent_site_key: fc.parent_site_key.as_str(),
                        child_site_key: fc.child_site_key.as_str(),
                        instance: fc.instance.as_str(),
                        child_port: fc.child_port.as_str(),
                    });
                }
            } else {
                slices.push(RawSlice {
                    pin_order,
                    pin_idx: pin.pin_idx,
                    layer: pin.layer.as_str(),
                    region: pin.region.clone(),
                    parent_site_key: "",
                    child_site_key: "",
                    instance: "",
                    child_port: "",
                });
            }
        }

        let mut used_keys: HashSet<String> = HashSet::new();
        let mut explicit_groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut assigned: Vec<Option<String>> = vec![None; slices.len()];

        // Reserve and group explicit non-empty `parent_site_key` slices first.
        for (idx, s) in slices.iter().enumerate() {
            if !s.parent_site_key.is_empty() {
                let key = s.parent_site_key.to_string();
                used_keys.insert(key.clone());
                explicit_groups.entry(key).or_default().push(idx);
            }
        }

        let mut child_key_counts: HashMap<&str, usize> = HashMap::new();
        let mut inst_child_key_counts: HashMap<(&str, &str), usize> = HashMap::new();
        for s in &slices {
            if s.parent_site_key.is_empty() && !s.child_site_key.is_empty() {
                *child_key_counts.entry(s.child_site_key).or_insert(0) += 1;
                *inst_child_key_counts
                    .entry((s.instance, s.child_site_key))
                    .or_insert(0) += 1;
            }
        }

        // Pass 1a: unique raw authored `child_site_key`s.
        for (idx, s) in slices.iter().enumerate() {
            if s.parent_site_key.is_empty()
                && !s.child_site_key.is_empty()
                && child_key_counts.get(s.child_site_key).copied().unwrap_or(0) == 1
                && !used_keys.contains(s.child_site_key)
            {
                let key = s.child_site_key.to_string();
                used_keys.insert(key.clone());
                assigned[idx] = Some(key);
            }
        }

        // Pass 1b: unique `{instance}:{child_site_key}` disambiguations.
        for (idx, s) in slices.iter().enumerate() {
            if s.parent_site_key.is_empty()
                && !s.child_site_key.is_empty()
                && assigned[idx].is_none()
                && !s.instance.is_empty()
                && inst_child_key_counts
                    .get(&(s.instance, s.child_site_key))
                    .copied()
                    .unwrap_or(0)
                    == 1
            {
                let cand = format!("{}:{}", s.instance, s.child_site_key);
                if !used_keys.contains(&cand) {
                    used_keys.insert(cand.clone());
                    assigned[idx] = Some(cand);
                }
            }
        }

        // Pass 1c: remaining authored `child_site_key`s (`pin_{pin_order}:{key}`
        // with collision-free suffixing).
        for (idx, s) in slices.iter().enumerate() {
            if s.parent_site_key.is_empty()
                && !s.child_site_key.is_empty()
                && assigned[idx].is_none()
            {
                let base = format!("pin_{}:{}", s.pin_order, s.child_site_key);
                assigned[idx] = Some(allocate_unique_key(base, &mut used_keys));
            }
        }

        // Pass 2: unnamed slices (`""` only when sole slice on this port,
        // otherwise collision-free `pin_{pin_order}` / `pin_{pin_order}_{k}`).
        let single_unnamed = slices.len() == 1
            && slices[0].parent_site_key.is_empty()
            && slices[0].child_site_key.is_empty();
        for (idx, s) in slices.iter().enumerate() {
            if s.parent_site_key.is_empty() && s.child_site_key.is_empty() {
                let key = if single_unnamed {
                    used_keys.insert(String::new());
                    String::new()
                } else {
                    allocate_unique_key(format!("pin_{}", s.pin_order), &mut used_keys)
                };
                assigned[idx] = Some(key);
            }
        }

        let mut grouped: BTreeMap<String, Vec<&RawSlice<'_>>> = BTreeMap::new();
        for (key, idxs) in explicit_groups {
            grouped.insert(key, idxs.into_iter().map(|i| &slices[i]).collect());
        }
        for (idx, key_opt) in assigned.into_iter().enumerate() {
            if let Some(key) = key_opt {
                grouped.insert(key, vec![&slices[idx]]);
            }
        }

        for (site_key, site_slices) in grouped {
            let mut pin_pairs: Vec<(u32, u32)> = site_slices
                .iter()
                .filter_map(|s| u32::try_from(s.pin_order).ok().map(|ord| (s.pin_idx, ord)))
                .collect();
            pin_pairs.sort_unstable();
            pin_pairs.dedup();
            let pin_indices: Vec<u32> = pin_pairs.iter().map(|&(idx, _)| idx).collect();
            let pin_shape_ordinals: Vec<u32> = pin_pairs.iter().map(|&(_, ord)| ord).collect();

            let mut site_region = Region::empty();
            let mut common_layer: Option<&str> = None;
            let mut mixed_layer = false;
            for s in &site_slices {
                site_region = site_region.union(&s.region);
                if !s.layer.is_empty() {
                    match common_layer {
                        None => common_layer = Some(s.layer),
                        Some(prev) if prev == s.layer => {}
                        Some(_) => mixed_layer = true,
                    }
                }
            }
            let site_layer = if mixed_layer {
                String::new()
            } else {
                common_layer.unwrap_or("").to_string()
            };

            let mut seen_shapes: HashSet<u32> = HashSet::new();
            let mut shape_indices: Vec<u32> = Vec::new();
            let mut seen_contribs: HashSet<&str> = HashSet::new();
            let mut contribution_ids: Vec<String> = Vec::new();

            for rc in run_contributions {
                if rc.net != port {
                    continue;
                }
                let rc_rect = cell_tree::rect(rc.rect.as_option());
                let overlaps_site = site_slices
                    .iter()
                    .any(|s| s.layer == rc.layer && s.region.overlaps_interior_rect(&rc_rect));
                if overlaps_site {
                    if seen_contribs.insert(rc.contribution_id.as_str()) {
                        contribution_ids.push(rc.contribution_id.clone());
                    }
                    if seen_shapes.insert(rc.shape_index) {
                        shape_indices.push(rc.shape_index);
                    }
                }
            }

            for (idx, shape) in shapes.iter().enumerate() {
                if shape.net != port {
                    continue;
                }
                let Ok(shape_idx) = u32::try_from(idx) else {
                    continue;
                };
                if seen_shapes.contains(&shape_idx) {
                    continue;
                }
                let shape_rect = cell_tree::rect(shape.rect.as_option());
                if site_slices
                    .iter()
                    .any(|s| s.layer == shape.layer && s.region.overlaps_interior_rect(&shape_rect))
                {
                    seen_shapes.insert(shape_idx);
                    shape_indices.push(shape_idx);
                }
            }

            let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
            let mut representative_points: Vec<SitePoint> = Vec::new();
            let mut push_pt = |pt: SitePoint| {
                let key = (pt.layer.clone(), pt.x_nm, pt.y_nm);
                if seen_pts.insert(key) {
                    representative_points.push(pt);
                }
            };

            for s in &site_slices {
                let origin_key = (
                    s.pin_idx,
                    s.instance.to_string(),
                    s.child_port.to_string(),
                    s.child_site_key.to_string(),
                );
                if let Some(preserved) = forwarded_representative_points.get(&origin_key)
                    && !preserved.is_empty()
                {
                    for pt in preserved {
                        push_pt(pt.clone());
                    }
                    continue;
                }
                if let Some(pt) = region_site_point(s.layer, &s.region) {
                    push_pt(pt);
                }
            }

            backings.push(SiteBacking {
                port: port.to_string(),
                site_key,
                pin_indices,
                pin_shape_ordinals,
                shape_indices,
                contribution_ids,
                representative_points,
                region: if site_region.is_empty() {
                    MessageField::none()
                } else {
                    MessageField::some(site_region.to_proto())
                },
                layer: site_layer,
                ..Default::default()
            });
        }
    }

    backings.sort_by(|a, b| {
        a.port
            .cmp(&b.port)
            .then_with(|| a.site_key.cmp(&b.site_key))
    });
    backings
}

/// Transforms and merges one already-resolved flattened subcell's
/// `DrawingBindings` into `target`, expanding any caller `ForwardedCopy`
/// placeholders referencing `flat.instance` to preserve named forwarded sites,
/// exact clipped nonrectangular regions, and exact transformed geometric
/// representative points.
pub fn merge_flattened_subcell(
    target: &mut DrawingBindings,
    flat: &FlattenedSubcell,
    sub_bindings: &DrawingBindings,
    forwarded_representative_points: &mut HashMap<ForwardedOriginKey, Vec<SitePoint>>,
) -> Result<(), String> {
    let path = flat.instance.as_str();
    let tf = Transform::checked(flat.x, flat.y, i64::from(flat.rotation), flat.mirror)
        .map_err(|u| format!("invalid transform on flattened subcell {path}: {u}"))?;
    let inv = tf
        .checked_inverse()
        .ok_or_else(|| format!("transform inverse overflow flattening subcell {path}"))?;

    let blocks: HashSet<&str> = flat.block_instances.iter().map(String::as_str).collect();
    let scope_rewrite = |scope: &str| -> String {
        let head = scope.split('/').next().unwrap_or("");
        if !head.is_empty() && blocks.contains(head) {
            scope.to_string()
        } else if scope.is_empty() {
            path.to_string()
        } else {
            format!("{path}/{scope}")
        }
    };
    let ns = |id: &str| -> String {
        if id.is_empty() {
            String::new()
        } else {
            format!("{path}/{id}")
        }
    };
    let moved = |r: Option<&ProtoRect>|
     -> Result<MessageField<ProtoRect, buffa::Inline<ProtoRect>>, String> {
        let rect = cell_tree::rect(r);
        let shifted = tf
            .checked_rect(&rect)
            .ok_or_else(|| format!("rectangle overflow flattening subcell {path}"))?;
        Ok(proto_rect_inline(&shifted))
    };
    let shift_idx = |idx: u32| -> Result<u32, String> {
        if idx >= flat.shape_count {
            return Err(format!(
                "subcell {path} ({}) shape_index {idx} exceeds flattened shape_count {}",
                flat.subcell_name, flat.shape_count
            ));
        }
        idx.checked_add(flat.shape_offset)
            .ok_or_else(|| format!("shape_index overflow flattening subcell {path}"))
    };

    for sh in &sub_bindings.source_handles {
        target.source_handles.push(SourceHandle {
            handle: sh.handle.clone(),
            kind: sh.kind.clone(),
            scope: scope_rewrite(&sh.scope),
            location: sh.location.clone(),
            along_handle: sh.along_handle.clone(),
            orientation: rotate_axis(sh.orientation, tf.rotation),
            ..Default::default()
        });
    }

    for rc in &sub_bindings.run_contributions {
        target.run_contributions.push(RunContribution {
            contribution_id: ns(&rc.contribution_id),
            run_id: ns(&rc.run_id),
            scope: scope_rewrite(&rc.scope),
            layer: rc.layer.clone(),
            net: rc.net.clone(),
            rect: moved(rc.rect.as_option())?,
            shape_index: shift_idx(rc.shape_index)?,
            kind: rc.kind,
            segment_handles: rc.segment_handles.iter().map(|s| ns(s)).collect(),
            ..Default::default()
        });
    }

    for lo in &sub_bindings.layer_ownership {
        target.layer_ownership.push(LayerOwnership {
            layer: lo.layer.clone(),
            net: lo.net.clone(),
            owner_id: ns(&lo.owner_id),
            via_name: ns(&lo.via_name),
            scope: scope_rewrite(&lo.scope),
            rect: moved(lo.rect.as_option())?,
            shape_index: shift_idx(lo.shape_index)?,
            is_via_cut: lo.is_via_cut,
            is_via_pad: lo.is_via_pad,
            ..Default::default()
        });
    }

    let ns_endpoint = |ep: &str| -> String {
        if let Some(rest) = ep.strip_prefix("tap:") {
            format!("tap:{path}/{rest}")
        } else if let Some(rest) = ep.strip_prefix("dummy:") {
            format!("dummy:{path}/{rest}")
        } else {
            // Schematic device endpoints (e.g. `M1.s`, `R1.a`, `C1.a`, `D1.c`)
            // belong to the owning block's module namespace across private
            // subcell flattening.
            ep.to_string()
        }
    };
    for tp in &sub_bindings.terminal_pieces {
        let mut endpoints: Vec<String> = tp.endpoints.iter().map(|ep| ns_endpoint(ep)).collect();
        endpoints.sort();
        endpoints.dedup();
        target.terminal_pieces.push(TerminalPiece {
            piece_id: ns(&tp.piece_id),
            scope: scope_rewrite(&tp.scope),
            owner: tp.owner.clone(),
            fallback_owner: tp.fallback_owner,
            terminal: tp.terminal.clone(),
            layer: tp.layer.clone(),
            net: tp.net.clone(),
            rect: moved(tp.rect.as_option())?,
            shape_index: shift_idx(tp.shape_index)?,
            endpoints,
            ..Default::default()
        });
    }

    for fp in &sub_bindings.finishing_provenance {
        let origin_shape_index = match fp.origin_shape_index {
            Some(idx) => Some(shift_idx(idx)?),
            None => None,
        };
        target.finishing_provenance.push(FinishingProvenance {
            kind: fp.kind,
            scope: scope_rewrite(&fp.scope),
            layer: fp.layer.clone(),
            net: fp.net.clone(),
            rect: moved(fp.rect.as_option())?,
            shape_index: shift_idx(fp.shape_index)?,
            owner_id: ns(&fp.owner_id),
            reason: fp.reason.clone(),
            origin_shape_index,
            origin_contribution_id: ns(&fp.origin_contribution_id),
            ..Default::default()
        });
    }

    for inst in &sub_bindings.instances {
        let child_tf = Transform::checked(inst.x, inst.y, i64::from(inst.rotation), inst.mirror)
            .map_err(|u| u.to_string())?;
        let composed = child_tf
            .checked_then(&tf)
            .ok_or_else(|| format!("placement overflow flattening subcell {path}"))?;
        target.instances.push(PlacedInstanceBinding {
            instance: inst.instance.clone(),
            scope: scope_rewrite(&inst.scope),
            child_field: inst.child_field.clone(),
            child_target_label: inst.child_target_label.clone(),
            child_top_cell: inst.child_top_cell.clone(),
            child_interface_digest: inst.child_interface_digest.clone(),
            x: composed.x,
            y: composed.y,
            rotation: composed.rotation,
            mirror: composed.mirror,
            ..Default::default()
        });
    }

    // Expand caller `ForwardedCopy` placeholders targeting `flat.instance`
    // so schematic child origins, named sites, clipped regions, and
    // transformed extraction points survive private subcell boundaries.
    let sub_unattributed: HashSet<u32> = sub_bindings
        .unattributed_copied_pins
        .iter()
        .copied()
        .collect();
    let existing = std::mem::take(&mut target.forwarded_copies);
    let mut updated: Vec<ForwardedCopy> = Vec::with_capacity(existing.len());
    for fwd in existing {
        if fwd.instance != path {
            updated.push(fwd);
            continue;
        }
        if let Some(target_pin_idx) = fwd.child_pin_index
            && sub_unattributed.contains(&target_pin_idx)
        {
            // This parent pin copied a subcell pin that was itself copied from
            // a checked child outside every declared site. Propagate its
            // unattributed status by pin index and preserve its transformed
            // geometric representative point (for 1 nm parity under
            // rotation/mirroring) without fabricating a subcell-owned
            // `ForwardedCopy` attribution, even when local wires or via pads
            // overlapped that pin inside the subcell.
            target.unattributed_copied_pins.push(fwd.pin_index);
            let fwd_region = forwarded_copy_region(&fwd);
            let local_region = fwd_region
                .transform(&inv)
                .map_err(|e| format!("transforming unattributed region for subcell {path}: {e}"))?;
            let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
            let mut moved_pts: Vec<SitePoint> = Vec::new();
            for sb in &sub_bindings.site_backings {
                if sb.port != fwd.child_port || !sb.pin_indices.contains(&target_pin_idx) {
                    continue;
                }
                if !sb.layer.is_empty() && sb.layer != fwd.layer {
                    continue;
                }
                if let Some(sb_proto) = sb.region.as_option()
                    && let Ok(sb_region) = Region::from_proto_normalized(sb_proto)
                    && !sb_region.is_empty()
                    && !sb_region.overlaps_interior(&local_region)
                {
                    continue;
                }
                for pt in &sb.representative_points {
                    if pt.layer == fwd.layer && local_region.contains_point(pt.x_nm, pt.y_nm) {
                        let moved_pt = transform_site_point(&tf, pt).ok_or_else(|| {
                            format!("representative point overflow forwarding subcell {path}")
                        })?;
                        let key = (moved_pt.layer.clone(), moved_pt.x_nm, moved_pt.y_nm);
                        if seen_pts.insert(key) {
                            moved_pts.push(moved_pt);
                        }
                    }
                }
            }
            if moved_pts.is_empty()
                && let Some(local_pt) = region_site_point(&fwd.layer, &local_region)
            {
                let moved_pt = transform_site_point(&tf, &local_pt).ok_or_else(|| {
                    format!("representative point overflow forwarding subcell {path}")
                })?;
                moved_pts.push(moved_pt);
            }
            if !moved_pts.is_empty() {
                forwarded_representative_points
                    .entry((fwd.pin_index, String::new(), String::new(), String::new()))
                    .or_default()
                    .extend(moved_pts);
            }
            continue;
        }
        let fwd_region = forwarded_copy_region(&fwd);
        let local_region = fwd_region
            .transform(&inv)
            .map_err(|e| format!("transforming forwarded region for subcell {path}: {e}"))?;

        let mut expanded: Vec<(ForwardedCopy, Vec<SitePoint>)> = Vec::new();
        // When the flattened subcell itself forwarded this pin from an
        // underlying schematic child (directly or through deeper private cuts),
        // carry forward that original `(instance, child_port, child_site_key)`
        // rather than substituting the flattened private subcell identity.
        //
        // Group all intersecting `sub_bindings.forwarded_copies` by logical
        // child origin `(instance, child_port, child_site_key)` first: under a
        // 90°/270° rotation (or mirror+quarter-turn), a nonrectangular site's
        // vertical slab subdivision changes so one parent pin slab can overlap
        // multiple subcell pin slabs belonging to the same logical child site.
        // Unioning their clipped local sub-regions before transforming and
        // gathering representative points emits one canonical `ForwardedCopy`
        // per logical `(pin_index, origin)`.
        struct GroupedSubForward<'a> {
            instance: &'a str,
            child_port: &'a str,
            child_site_key: &'a str,
            local_clipped: Region,
            sub_pin_indices: HashSet<u32>,
        }
        let mut grouped_sub_fwds: BTreeMap<(&str, &str, &str), GroupedSubForward<'_>> =
            BTreeMap::new();
        for sub_fwd in &sub_bindings.forwarded_copies {
            if sub_fwd.parent_port != fwd.child_port || sub_fwd.layer != fwd.layer {
                continue;
            }
            if let Some(target_pin_idx) = fwd.child_pin_index
                && sub_fwd.pin_index != target_pin_idx
            {
                continue;
            }
            let sub_region = forwarded_copy_region(sub_fwd);
            let local_clipped = sub_region.intersect(&local_region);
            if local_clipped.is_empty() {
                continue;
            }
            let origin_key = (
                sub_fwd.instance.as_str(),
                sub_fwd.child_port.as_str(),
                sub_fwd.child_site_key.as_str(),
            );
            grouped_sub_fwds
                .entry(origin_key)
                .and_modify(|group| {
                    group.local_clipped = group.local_clipped.union(&local_clipped);
                    group.sub_pin_indices.insert(sub_fwd.pin_index);
                })
                .or_insert_with(|| {
                    let mut sub_pin_indices = HashSet::new();
                    sub_pin_indices.insert(sub_fwd.pin_index);
                    GroupedSubForward {
                        instance: origin_key.0,
                        child_port: origin_key.1,
                        child_site_key: origin_key.2,
                        local_clipped,
                        sub_pin_indices,
                    }
                });
        }
        for group in grouped_sub_fwds.into_values() {
            let parent_region = group
                .local_clipped
                .transform(&tf)
                .map_err(|e| format!("transforming clipped subcell forward for {path}: {e}"))?;
            let Some(parent_bounds) = parent_region.bounds() else {
                continue;
            };

            let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
            let mut moved_pts: Vec<SitePoint> = Vec::new();
            for sb in &sub_bindings.site_backings {
                if sb.port != fwd.child_port
                    || !sb
                        .pin_indices
                        .iter()
                        .any(|idx| group.sub_pin_indices.contains(idx))
                {
                    continue;
                }
                if !sb.layer.is_empty() && sb.layer != fwd.layer {
                    continue;
                }
                if let Some(sb_proto) = sb.region.as_option()
                    && let Ok(sb_region) = Region::from_proto_normalized(sb_proto)
                    && !sb_region.is_empty()
                    && !sb_region.overlaps_interior(&group.local_clipped)
                {
                    continue;
                }
                for pt in &sb.representative_points {
                    if pt.layer == fwd.layer && group.local_clipped.contains_point(pt.x_nm, pt.y_nm)
                    {
                        let moved_pt = transform_site_point(&tf, pt).ok_or_else(|| {
                            format!("representative point overflow forwarding subcell {path}")
                        })?;
                        let key = (moved_pt.layer.clone(), moved_pt.x_nm, moved_pt.y_nm);
                        if seen_pts.insert(key) {
                            moved_pts.push(moved_pt);
                        }
                    }
                }
            }
            if moved_pts.is_empty()
                && let Some(local_pt) = region_site_point(&fwd.layer, &group.local_clipped)
            {
                let moved_pt = transform_site_point(&tf, &local_pt).ok_or_else(|| {
                    format!("representative point overflow forwarding subcell {path}")
                })?;
                moved_pts.push(moved_pt);
            }

            expanded.push((
                ForwardedCopy {
                    scope: fwd.scope.clone(),
                    instance: group.instance.to_string(),
                    child_port: group.child_port.to_string(),
                    child_site_key: group.child_site_key.to_string(),
                    parent_port: fwd.parent_port.clone(),
                    parent_site_key: fwd.parent_site_key.clone(),
                    layer: fwd.layer.clone(),
                    rect: proto_rect_inline(&parent_bounds),
                    region: MessageField::some(parent_region.to_proto()),
                    pin_index: fwd.pin_index,
                    child_pin_index: None,
                    ..Default::default()
                },
                moved_pts,
            ));
        }

        if expanded.is_empty() {
            // Subcell drew this pin natively (not forwarded from a child):
            // expand against `sub_bindings.site_backings` restricted to
            // `child_pin_index`.
            for sb in &sub_bindings.site_backings {
                if sb.port != fwd.child_port {
                    continue;
                }
                if let Some(target_pin_idx) = fwd.child_pin_index
                    && !sb.pin_indices.contains(&target_pin_idx)
                {
                    continue;
                }
                if !sb.layer.is_empty() {
                    if sb.layer != fwd.layer {
                        continue;
                    }
                } else if !sb.representative_points.is_empty()
                    && !sb
                        .representative_points
                        .iter()
                        .any(|pt| pt.layer == fwd.layer)
                {
                    continue;
                }
                let sb_region = site_backing_region(sb, sub_bindings, &fwd.layer);
                let local_clipped = sb_region.intersect(&local_region);
                if local_clipped.is_empty() {
                    continue;
                }
                let parent_region = local_clipped
                    .transform(&tf)
                    .map_err(|e| format!("transforming clipped subcell site for {path}: {e}"))?;
                let Some(parent_bounds) = parent_region.bounds() else {
                    continue;
                };

                let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
                let mut moved_pts: Vec<SitePoint> = Vec::new();
                for pt in &sb.representative_points {
                    if pt.layer == fwd.layer && local_clipped.contains_point(pt.x_nm, pt.y_nm) {
                        let moved_pt = transform_site_point(&tf, pt).ok_or_else(|| {
                            format!("representative point overflow forwarding subcell {path}")
                        })?;
                        let key = (moved_pt.layer.clone(), moved_pt.x_nm, moved_pt.y_nm);
                        if seen_pts.insert(key) {
                            moved_pts.push(moved_pt);
                        }
                    }
                }
                if moved_pts.is_empty()
                    && let Some(local_pt) = region_site_point(&fwd.layer, &local_clipped)
                {
                    let moved_pt = transform_site_point(&tf, &local_pt).ok_or_else(|| {
                        format!("representative point overflow forwarding subcell {path}")
                    })?;
                    moved_pts.push(moved_pt);
                }

                expanded.push((
                    ForwardedCopy {
                        scope: fwd.scope.clone(),
                        instance: fwd.instance.clone(),
                        child_port: fwd.child_port.clone(),
                        child_site_key: sb.site_key.clone(),
                        parent_port: fwd.parent_port.clone(),
                        parent_site_key: fwd.parent_site_key.clone(),
                        layer: fwd.layer.clone(),
                        rect: proto_rect_inline(&parent_bounds),
                        region: MessageField::some(parent_region.to_proto()),
                        pin_index: fwd.pin_index,
                        child_pin_index: None,
                        ..Default::default()
                    },
                    moved_pts,
                ));
            }
        }

        if expanded.is_empty() {
            // Subcell bindings had no matching `SiteBacking` (e.g. minimal
            // synthetic fixture); preserve the placeholder and transform its
            // local interior point.
            let mut cleared = fwd;
            cleared.child_pin_index = None;
            if let Some(local_pt) = region_site_point(&cleared.layer, &local_region)
                && let Some(moved_pt) = transform_site_point(&tf, &local_pt)
            {
                forwarded_representative_points
                    .entry((
                        cleared.pin_index,
                        cleared.instance.clone(),
                        cleared.child_port.clone(),
                        cleared.child_site_key.clone(),
                    ))
                    .or_default()
                    .push(moved_pt);
            }
            updated.push(cleared);
        } else {
            expanded.sort_by(|(a, _), (b, _)| {
                let ra = cell_tree::rect(a.rect.as_option());
                let rb = cell_tree::rect(b.rect.as_option());
                (
                    a.instance.as_str(),
                    a.child_port.as_str(),
                    a.child_site_key.as_str(),
                )
                    .cmp(&(
                        b.instance.as_str(),
                        b.child_port.as_str(),
                        b.child_site_key.as_str(),
                    ))
                    .then_with(|| (ra.x0, ra.y0, ra.x1, ra.y1).cmp(&(rb.x0, rb.y0, rb.x1, rb.y1)))
            });
            for (exp_fwd, pts) in expanded {
                if !pts.is_empty() {
                    forwarded_representative_points
                        .entry((
                            exp_fwd.pin_index,
                            exp_fwd.instance.clone(),
                            exp_fwd.child_port.clone(),
                            exp_fwd.child_site_key.clone(),
                        ))
                        .or_default()
                        .extend(pts);
                }
                updated.push(exp_fwd);
            }
        }
    }
    target.forwarded_copies = canonicalize_forwarded_copies(updated);
    target.unattributed_copied_pins.sort_unstable();
    target.unattributed_copied_pins.dedup();

    // Preserve transformed private subcell site regions so external wiring can
    // recognize legal via landings inside composite private sites while still
    // verifying genuine same-layer support and underlying child obligations.
    for sb in &sub_bindings.site_backings {
        if sb.port.is_empty() || sb.layer.is_empty() {
            continue;
        }
        let Some(proto_reg) = sb.region.as_option() else {
            continue;
        };
        let Ok(reg) = Region::from_proto_normalized(proto_reg) else {
            continue;
        };
        if reg.is_empty() {
            continue;
        }
        let moved_reg = reg
            .transform(&tf)
            .map_err(|e| format!("transforming private site region for subcell {path}: {e}"))?;
        if !moved_reg.is_empty() {
            target.private_sites.push(PrivateSite {
                scope: path.to_string(),
                port: sb.port.clone(),
                site_key: sb.site_key.clone(),
                layer: sb.layer.clone(),
                region: MessageField::some(moved_reg.to_proto()),
                ..Default::default()
            });
        }
    }
    for sub_ps in &sub_bindings.private_sites {
        if sub_ps.port.is_empty() || sub_ps.layer.is_empty() {
            continue;
        }
        let Some(proto_reg) = sub_ps.region.as_option() else {
            continue;
        };
        let Ok(reg) = Region::from_proto_normalized(proto_reg) else {
            continue;
        };
        if reg.is_empty() {
            continue;
        }
        let moved_reg = reg.transform(&tf).map_err(|e| {
            format!("transforming nested private site region for subcell {path}: {e}")
        })?;
        if !moved_reg.is_empty() {
            target.private_sites.push(PrivateSite {
                scope: scope_rewrite(&sub_ps.scope),
                port: sub_ps.port.clone(),
                site_key: sub_ps.site_key.clone(),
                layer: sub_ps.layer.clone(),
                region: MessageField::some(moved_reg.to_proto()),
                ..Default::default()
            });
        }
    }
    target.private_sites.sort_by(|a, b| {
        (
            a.scope.as_str(),
            a.port.as_str(),
            a.site_key.as_str(),
            a.layer.as_str(),
        )
            .cmp(&(
                b.scope.as_str(),
                b.port.as_str(),
                b.site_key.as_str(),
                b.layer.as_str(),
            ))
    });
    target.private_sites.dedup();

    Ok(())
}

fn recover_direct_forwarded_representative_points(
    local: &DrawingBindings,
    flattened_instances: &HashSet<&str>,
) -> HashMap<ForwardedOriginKey, Vec<SitePoint>> {
    let mut found: HashMap<ForwardedOriginKey, Vec<SitePoint>> = HashMap::new();
    for fc in &local.forwarded_copies {
        if flattened_instances.contains(fc.instance.as_str()) {
            continue;
        }
        let fc_region = forwarded_copy_region(fc);
        let mut pts: Vec<SitePoint> = Vec::new();
        let mut seen: HashSet<(String, i64, i64)> = HashSet::new();
        for sb in &local.site_backings {
            if sb.port != fc.parent_port || !sb.pin_indices.contains(&fc.pin_index) {
                continue;
            }
            if !sb.layer.is_empty() && sb.layer != fc.layer {
                continue;
            }
            if let Some(sb_proto) = sb.region.as_option()
                && let Ok(sb_region) = Region::from_proto_normalized(sb_proto)
                && !sb_region.is_empty()
                && !sb_region.overlaps_interior(&fc_region)
            {
                continue;
            }
            for pt in &sb.representative_points {
                if pt.layer == fc.layer && fc_region.contains_point(pt.x_nm, pt.y_nm) {
                    let key = (pt.layer.clone(), pt.x_nm, pt.y_nm);
                    if seen.insert(key) {
                        pts.push(pt.clone());
                    }
                }
            }
        }
        if !pts.is_empty() {
            found.insert(
                (
                    fc.pin_index,
                    fc.instance.clone(),
                    fc.child_port.clone(),
                    fc.child_site_key.clone(),
                ),
                pts,
            );
        }
    }
    // Also preserve transformed geometric representative points for direct
    // unattributed copied pins so merging sibling flattened subcells never
    // recomputes their midpoints.
    for &pin_idx in &local.unattributed_copied_pins {
        let mut pts: Vec<SitePoint> = Vec::new();
        let mut seen: HashSet<(String, i64, i64)> = HashSet::new();
        for sb in &local.site_backings {
            if !sb.pin_indices.contains(&pin_idx) {
                continue;
            }
            for pt in &sb.representative_points {
                let key = (pt.layer.clone(), pt.x_nm, pt.y_nm);
                if seen.insert(key) {
                    pts.push(pt.clone());
                }
            }
        }
        if !pts.is_empty() {
            found.insert((pin_idx, String::new(), String::new(), String::new()), pts);
        }
    }
    found
}

fn reconstruct_pins_from_local(local: &DrawingBindings) -> Vec<PinInfo> {
    let mut by_pin: BTreeMap<u32, PinInfo> = BTreeMap::new();
    for fc in &local.forwarded_copies {
        let fc_region = forwarded_copy_region(fc);
        by_pin
            .entry(fc.pin_index)
            .and_modify(|info| {
                info.region = info.region.union(&fc_region);
            })
            .or_insert_with(|| PinInfo {
                pin_idx: fc.pin_index,
                port: fc.parent_port.clone(),
                layer: fc.layer.clone(),
                region: fc_region,
            });
    }
    for sb in &local.site_backings {
        let sb_region = sb
            .region
            .as_option()
            .and_then(|r| Region::from_proto_normalized(r).ok())
            .unwrap_or_else(Region::empty);
        let layer = if !sb.layer.is_empty() {
            sb.layer.clone()
        } else {
            sb.representative_points
                .first()
                .map(|pt| pt.layer.clone())
                .unwrap_or_default()
        };
        for &pin_idx in &sb.pin_indices {
            by_pin.entry(pin_idx).or_insert_with(|| PinInfo {
                pin_idx,
                port: sb.port.clone(),
                layer: layer.clone(),
                region: sb_region.clone(),
            });
        }
    }
    by_pin.into_values().collect()
}

fn merge_node<F>(
    local: &DrawingBindings,
    top_cell: Option<&Geometry>,
    depth: usize,
    load_subcell: &F,
) -> Result<DrawingBindings, String>
where
    F: Fn(usize, &str) -> Result<DrawingBindings, String>,
{
    if local.flattened_subcells.is_empty() {
        let mut out = local.clone();
        backfill_finishing_origins(&mut out);
        return Ok(out);
    }

    let flattened_instances: HashSet<&str> = local
        .flattened_subcells
        .iter()
        .map(|f| f.instance.as_str())
        .collect();
    let mut forwarded_representative_points =
        recover_direct_forwarded_representative_points(local, &flattened_instances);

    let mut merged = local.clone();
    merged.flattened_subcells.clear();
    merged.site_backings.clear();

    for flat in &local.flattened_subcells {
        if flat.instance.is_empty() || flat.subcell_name.is_empty() {
            return Err(format!(
                "flattened_subcell at depth {depth} has empty instance ({:?}) or subcell_name \
                 ({:?})",
                flat.instance, flat.subcell_name
            ));
        }
        let raw_sub = load_subcell(depth, &flat.subcell_name)?;
        let resolved_sub = merge_node(&raw_sub, None, depth + 1, load_subcell)?;
        merge_flattened_subcell(
            &mut merged,
            flat,
            &resolved_sub,
            &mut forwarded_representative_points,
        )?;
    }

    // Backfill `origin_contribution_id` (and generic fallback owners) for any
    // parent finishing strip whose `origin_shape_index` targeted a shape
    // flattened from a subcell whose bindings were merged above.
    backfill_finishing_origins(&mut merged);

    merged.site_backings = match top_cell {
        Some(geom) => build_site_backings(
            geom,
            &merged.forwarded_copies,
            &merged.run_contributions,
            &forwarded_representative_points,
        ),
        None if local.authored_sites_bound => refresh_authored_site_backings(
            &local.site_backings,
            &merged.run_contributions,
            &merged.forwarded_copies,
            &forwarded_representative_points,
        ),
        None => {
            let pins = reconstruct_pins_from_local(local);
            build_site_backings_from_pins(
                &pins,
                &[],
                &merged.forwarded_copies,
                &merged.run_contributions,
                &forwarded_representative_points,
            )
        }
    };

    Ok(merged)
}

/// Preserves authored `site_backings` on a checked nested private subcell when
/// its own flattened child subcells are merged bottom-up, refreshing
/// `shape_indices` and `contribution_ids` against the merged run contributions
/// while keeping the subcell's authored site keys, regions, and pin indices.
fn refresh_authored_site_backings(
    authored: &[SiteBacking],
    merged_run_contributions: &[RunContribution],
    merged_forwarded: &[ForwardedCopy],
    forwarded_representative_points: &HashMap<ForwardedOriginKey, Vec<SitePoint>>,
) -> Vec<SiteBacking> {
    let mut refreshed = Vec::with_capacity(authored.len());
    for sb in authored {
        let mut updated = sb.clone();
        let sb_region = sb
            .region
            .as_option()
            .and_then(|r| Region::from_proto_normalized(r).ok())
            .filter(|r| !r.is_empty());
        if let Some(region) = sb_region.as_ref() {
            let mut seen_shapes: HashSet<u32> = updated.shape_indices.iter().copied().collect();
            let mut seen_contribs: HashSet<String> =
                updated.contribution_ids.iter().cloned().collect();
            for rc in merged_run_contributions {
                if rc.net != sb.port || (!sb.layer.is_empty() && rc.layer != sb.layer) {
                    continue;
                }
                let rc_rect = cell_tree::rect(rc.rect.as_option());
                if region.overlaps_interior_rect(&rc_rect) {
                    if seen_contribs.insert(rc.contribution_id.clone()) {
                        updated.contribution_ids.push(rc.contribution_id.clone());
                    }
                    if seen_shapes.insert(rc.shape_index) {
                        updated.shape_indices.push(rc.shape_index);
                    }
                }
            }
        }
        if updated.representative_points.is_empty() {
            let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
            for fc in merged_forwarded {
                if fc.parent_port != sb.port
                    || !sb.pin_indices.contains(&fc.pin_index)
                    || (!sb.layer.is_empty() && fc.layer != sb.layer)
                {
                    continue;
                }
                let origin_key = (
                    fc.pin_index,
                    fc.instance.clone(),
                    fc.child_port.clone(),
                    fc.child_site_key.clone(),
                );
                if let Some(pts) = forwarded_representative_points.get(&origin_key) {
                    for pt in pts {
                        if let Some(region) = sb_region.as_ref()
                            && !region.contains_point(pt.x_nm, pt.y_nm)
                        {
                            continue;
                        }
                        if seen_pts.insert((pt.layer.clone(), pt.x_nm, pt.y_nm)) {
                            updated.representative_points.push(pt.clone());
                        }
                    }
                }
            }
        }
        refreshed.push(updated);
    }
    refreshed
}

fn backfill_finishing_origins(merged: &mut DrawingBindings) {
    let mut shape_origin: HashMap<u32, (String, String)> = HashMap::new();
    for rc in &merged.run_contributions {
        shape_origin
            .entry(rc.shape_index)
            .or_insert_with(|| (rc.contribution_id.clone(), rc.run_id.clone()));
    }
    for lo in &merged.layer_ownership {
        if !lo.owner_id.is_empty() {
            let entry = shape_origin
                .entry(lo.shape_index)
                .or_insert_with(|| (String::new(), String::new()));
            if entry.1.is_empty() {
                entry.1 = lo.owner_id.clone();
            }
        }
    }
    for tp in &merged.terminal_pieces {
        if !tp.owner.is_empty() {
            let entry = shape_origin
                .entry(tp.shape_index)
                .or_insert_with(|| (String::new(), String::new()));
            if entry.1.is_empty() {
                entry.1 = tp.owner.clone();
            }
        }
    }

    let is_fallback_owner = |owner: &str, reason: &str| -> bool {
        owner.is_empty()
            || owner == reason
            || owner.rsplit('/').next().is_some_and(|tail| tail == reason)
    };

    let mut owner_updates: HashMap<u32, String> = HashMap::new();
    for fp in &mut merged.finishing_provenance {
        let Some(orig_idx) = fp.origin_shape_index else {
            continue;
        };
        let Some((cid, orig_owner)) = shape_origin.get(&orig_idx).cloned() else {
            continue;
        };
        let had_empty_cid = fp.origin_contribution_id.is_empty();
        if had_empty_cid && !cid.is_empty() {
            fp.origin_contribution_id = cid;
        }
        let generic_owner = is_fallback_owner(&fp.owner_id, &fp.reason)
            || (had_empty_cid
                && !fp.net.is_empty()
                && fp.owner_id.ends_with(&format!(".{}", fp.net)));
        if generic_owner && !orig_owner.is_empty() && !is_fallback_owner(&orig_owner, &fp.reason) {
            fp.owner_id = orig_owner.clone();
            owner_updates.insert(fp.shape_index, orig_owner.clone());
            if let Some((_, entry_owner)) = shape_origin.get_mut(&fp.shape_index) {
                *entry_owner = orig_owner;
            }
        }
    }
    if !owner_updates.is_empty() {
        for rc in &mut merged.run_contributions {
            if let Some(new_owner) = owner_updates.get(&rc.shape_index) {
                rc.run_id = new_owner.clone();
            }
        }
        for lo in &mut merged.layer_ownership {
            if let Some(new_owner) = owner_updates.get(&lo.shape_index) {
                lo.owner_id = new_owner.clone();
            }
        }
    }
}

/// Binds each authored port's declared sites from a resolved checked
/// [`PhysicalInterface`] onto `raw_db.site_backings` during post-draw
/// interface emission, without modifying drawn cell pins or electrical
/// extraction semantics.
///
/// Each valid authored site receives its exact canonical `Region`, `layer`,
/// authored `site_key`, overlapping `pin_indices`, corresponding per-port
/// `pin_shape_ordinals`, `shape_indices`, `contribution_ids`, and geometric
/// interior `representative_points` (computed per backing pin via
/// [`originating_site_point`] and falling back to [`region_site_point`] for
/// pinless sites). Ports with malformed or unnormalized authored declarations
/// retain their raw `SiteBacking`s so inspection remains valid even on failing
/// interface checks.
pub fn bind_authored_sites_to_drawing_bindings(
    raw_db: &DrawingBindings,
    interface: &PhysicalInterface,
    tree: &Tree,
) -> DrawingBindings {
    let geom = tree.geometry(0);
    let mut raw_by_port: BTreeMap<&str, Vec<&SiteBacking>> = BTreeMap::new();
    for sb in &raw_db.site_backings {
        raw_by_port.entry(sb.port.as_str()).or_default().push(sb);
    }

    struct AuthoredSiteRef<'a> {
        key: &'a str,
        layer: &'a str,
        region: Region,
        origins: &'a [SiteOrigin],
    }

    let mut handled_ports: HashSet<&str> = HashSet::new();
    let mut bound_backings: Vec<SiteBacking> = Vec::new();
    let mut authored_sites_by_port: BTreeMap<&str, Vec<AuthoredSiteRef<'_>>> = BTreeMap::new();

    for port in &interface.ports {
        if port.name.is_empty() {
            continue;
        }
        handled_ports.insert(port.name.as_str());

        let mut parsed_sites: Vec<AuthoredSiteRef<'_>> = Vec::with_capacity(port.sites.len());
        let mut seen_keys: HashSet<&str> = HashSet::new();
        let mut port_valid = !port.sites.is_empty();
        for site in &port.sites {
            if site.layer.is_empty()
                || !seen_keys.insert(site.key.as_str())
                || (port.sites.len() > 1 && site.key.is_empty())
            {
                port_valid = false;
                break;
            }
            let Some(proto_reg) = site.region.as_option() else {
                port_valid = false;
                break;
            };
            let Ok(reg) = Region::from_proto_normalized(proto_reg) else {
                port_valid = false;
                break;
            };
            if reg.is_empty() {
                port_valid = false;
                break;
            }
            parsed_sites.push(AuthoredSiteRef {
                key: site.key.as_str(),
                layer: site.layer.as_str(),
                region: reg,
                origins: site.origins.as_slice(),
            });
        }

        if !port_valid {
            if let Some(raw_list) = raw_by_port.get(port.name.as_str()) {
                for &sb in raw_list {
                    bound_backings.push(sb.clone());
                }
            }
            continue;
        }

        let raw_port_backings = raw_by_port
            .get(port.name.as_str())
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        for site in &parsed_sites {
            let site_key = site.key;
            let site_layer = site.layer;
            let site_region = &site.region;
            let mut pin_indices: Vec<u32> = Vec::new();
            let mut pin_shape_ordinals: Vec<u32> = Vec::new();
            let mut port_ordinal: u32 = 0;
            for (idx, pin) in geom.pins.iter().enumerate() {
                if pin.net != port.name {
                    continue;
                }
                let this_ordinal = port_ordinal;
                port_ordinal += 1;
                if pin.layer != site_layer {
                    continue;
                }
                let pin_rect = cell_tree::rect(pin.rect.as_option());
                if site_region.overlaps_interior_rect(&pin_rect)
                    && let Ok(pin_idx) = u32::try_from(idx)
                {
                    pin_indices.push(pin_idx);
                    pin_shape_ordinals.push(this_ordinal);
                }
            }

            let mut seen_shapes: HashSet<u32> = HashSet::new();
            let mut shape_indices: Vec<u32> = Vec::new();
            let mut seen_contribs: HashSet<&str> = HashSet::new();
            let mut contribution_ids: Vec<String> = Vec::new();

            for rc in &raw_db.run_contributions {
                if rc.net != port.name || rc.layer != site_layer {
                    continue;
                }
                let rc_rect = cell_tree::rect(rc.rect.as_option());
                if site_region.overlaps_interior_rect(&rc_rect) {
                    if seen_contribs.insert(rc.contribution_id.as_str()) {
                        contribution_ids.push(rc.contribution_id.clone());
                    }
                    if seen_shapes.insert(rc.shape_index) {
                        shape_indices.push(rc.shape_index);
                    }
                }
            }
            for (idx, shape) in geom.shapes.iter().enumerate() {
                if shape.net != port.name || shape.layer != site_layer {
                    continue;
                }
                let Ok(shape_idx) = u32::try_from(idx) else {
                    continue;
                };
                if seen_shapes.contains(&shape_idx) {
                    continue;
                }
                let shape_rect = cell_tree::rect(shape.rect.as_option());
                if site_region.overlaps_interior_rect(&shape_rect) {
                    seen_shapes.insert(shape_idx);
                    shape_indices.push(shape_idx);
                }
            }

            let mut seen_pts: HashSet<(String, i64, i64)> = HashSet::new();
            let mut representative_points: Vec<SitePoint> = Vec::new();
            if !pin_indices.is_empty() {
                for &pin_idx in &pin_indices {
                    let Some(pin) = geom.pins.get(pin_idx as usize) else {
                        continue;
                    };
                    let pin_rect = cell_tree::rect(pin.rect.as_option());
                    let clipped = site_region.intersect_rect(&pin_rect);
                    if clipped.is_empty() {
                        continue;
                    }
                    let origin_to_self = originating_cell_transform(tree, &pin.scope);
                    if let Some(pt) =
                        originating_site_point(&origin_to_self, site_layer, &clipped, &pin_rect)
                    {
                        let key = (pt.layer.clone(), pt.x_nm, pt.y_nm);
                        if seen_pts.insert(key) {
                            representative_points.push(pt);
                        }
                    }
                }
            }
            if representative_points.is_empty() {
                for raw_sb in raw_port_backings {
                    if !raw_sb.layer.is_empty() && raw_sb.layer != site_layer {
                        continue;
                    }
                    if let Some(sb_proto) = raw_sb.region.as_option()
                        && let Ok(sb_region) = Region::from_proto_normalized(sb_proto)
                        && !sb_region.is_empty()
                        && !sb_region.overlaps_interior(site_region)
                    {
                        continue;
                    }
                    for pt in &raw_sb.representative_points {
                        if pt.layer == site_layer && site_region.contains_point(pt.x_nm, pt.y_nm) {
                            let key = (pt.layer.clone(), pt.x_nm, pt.y_nm);
                            if seen_pts.insert(key) {
                                representative_points.push(pt.clone());
                            }
                        }
                    }
                }
                if representative_points.is_empty()
                    && let Some(pt) = region_site_point(site_layer, site_region)
                {
                    representative_points.push(pt);
                }
            }

            bound_backings.push(SiteBacking {
                port: port.name.clone(),
                site_key: site_key.to_string(),
                pin_indices,
                pin_shape_ordinals,
                shape_indices,
                contribution_ids,
                representative_points,
                region: MessageField::some(site_region.to_proto()),
                layer: site_layer.to_string(),
                ..Default::default()
            });
        }
        authored_sites_by_port.insert(port.name.as_str(), parsed_sites);
    }

    // Retain raw backings for any drawn port omitted by a failing declaration.
    for (port_name, raw_list) in raw_by_port {
        if !handled_ports.contains(port_name) {
            for sb in raw_list {
                bound_backings.push(sb.clone());
            }
        }
    }

    bound_backings.sort_by(|a, b| {
        a.port
            .cmp(&b.port)
            .then_with(|| a.site_key.cmp(&b.site_key))
    });

    // Bind explicit authored `parent_site_key`s (and exact clipped site
    // regions) onto `forwarded_copies` so forwarded provenance agrees with the
    // checked parent's declared site names.
    let mut bound_forwarded: Vec<ForwardedCopy> = Vec::with_capacity(raw_db.forwarded_copies.len());
    for fwd in &raw_db.forwarded_copies {
        let Some(port_sites) = authored_sites_by_port.get(fwd.parent_port.as_str()) else {
            bound_forwarded.push(fwd.clone());
            continue;
        };
        let fwd_region = forwarded_copy_region(fwd);
        let mut matched: Vec<(&str, Region)> = Vec::new();
        for site in port_sites {
            if site.layer != fwd.layer {
                continue;
            }
            let origin_matches = site.origins.iter().any(|o| {
                o.instance == fwd.instance
                    && o.port == fwd.child_port
                    && o.site_key == fwd.child_site_key
            });
            if !origin_matches {
                continue;
            }
            let clipped = fwd_region.intersect(&site.region);
            if !clipped.is_empty() {
                matched.push((site.key, clipped));
            }
        }
        if matched.is_empty() {
            for site in port_sites {
                if site.layer != fwd.layer {
                    continue;
                }
                let clipped = fwd_region.intersect(&site.region);
                if !clipped.is_empty() {
                    matched.push((site.key, clipped));
                }
            }
        }
        if matched.is_empty() {
            // Checked port has valid authored sites, none of which intersect
            // this copied slice; drop the site attribution rather than
            // retaining an unattributed `parent_site_key = ""`. The physical
            // copy remains recorded in `run_contributions` and
            // `layer_ownership`.
            continue;
        } else {
            matched.sort_by(|(ka, ra), (kb, rb)| {
                ka.cmp(kb).then_with(|| {
                    let ba = ra.bounds();
                    let bb = rb.bounds();
                    ba.map(|r| (r.x0, r.y0, r.x1, r.y1))
                        .cmp(&bb.map(|r| (r.x0, r.y0, r.x1, r.y1)))
                })
            });
            for (site_key, clipped) in matched {
                let Some(bounds) = clipped.bounds() else {
                    continue;
                };
                let mut updated = fwd.clone();
                updated.parent_site_key = site_key.to_string();
                updated.rect = proto_rect_inline(&bounds);
                updated.region = MessageField::some(clipped.to_proto());
                bound_forwarded.push(updated);
            }
        }
    }

    let mut bound = raw_db.clone();
    bound.site_backings = bound_backings;
    bound.forwarded_copies = canonicalize_forwarded_copies(bound_forwarded);
    bound.authored_sites_bound = true;
    let valid = if bound.flattened_subcells.is_empty() {
        validate_drawing_bindings(&bound, tree).is_ok()
    } else {
        validate_unmerged_drawing_bindings(&bound, tree).is_ok()
    };
    if valid { bound } else { raw_db.clone() }
}

/// Recursively resolves all `flattened_subcells` bottom-up into `local`,
/// rebuilding final `site_backings` against `top_cell` and clearing
/// `flattened_subcells`.
///
/// `load_subcell(depth, subcell_name)` resolves subcell bindings at level
/// `depth + 1` (`depth == 0` is level 1, direct subcells of the top block).
pub fn merge_drawing_bindings<F>(
    local: &DrawingBindings,
    top_cell: &Geometry,
    load_subcell: &F,
) -> Result<DrawingBindings, String>
where
    F: Fn(usize, &str) -> Result<DrawingBindings, String>,
{
    merge_node(local, Some(top_cell), 0, load_subcell)
}

/// Convenience wrapper around [`merge_drawing_bindings`] loading each subcell's
/// `drawing_bindings.binpb` from `level_dirs[depth]/<subcell_name>/drawing_bindings.binpb`.
pub fn merge_drawing_bindings_from_dirs(
    local: &DrawingBindings,
    top_cell: &Geometry,
    level_dirs: &[PathBuf],
) -> Result<DrawingBindings, String> {
    merge_drawing_bindings(local, top_cell, &|depth, subcell_name| {
        let Some(dir) = level_dirs.get(depth) else {
            return Err(format!(
                "missing --subcell-bindings-dir for level {} (needed for flattened subcell \
                 {subcell_name:?})",
                depth + 1
            ));
        };
        let path = dir.join(subcell_name).join("drawing_bindings.binpb");
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        build_decode::decode::<DrawingBindings>(&bytes)
            .map_err(|e| format!("{}: {e}", path.display()))
    })
}
