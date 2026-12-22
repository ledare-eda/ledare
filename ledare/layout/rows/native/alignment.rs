// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The heights at which frames side by side stand: what `align` and the
//! alignment links name, checked against the frames as declared, and each
//! anchor's height in its frame as placed.

use ledare_literals::quoted;
use physical_interface::{
    placed_site_effective_orientation, placed_site_strip_rect, rect_midline_quarter_nm,
};
use physical_interface_rust_proto::ledare::Axis;
use placed::Gap;

use super::{
    Contact, DeclaredAlignAnchor, DeclaredAlignLink, Failure, Frame, Given, Native, Placement,
    Placing, Row, StatedGap, refused,
};
use crate::Error;
use crate::declarations::{
    FilterScope, Half, Instances, Pins, SiteCandidate, pins_repr, resolve_pin_site_filter,
};
use crate::text::Value;

/// The rows that `align` names, one of each frame, left to right, or none
/// where it is "top" or "bottom" (native.py's `_named`).
pub(super) fn named_rows(frames: &[Frame], align: &Value) -> Placing<Vec<String>> {
    if matches!(align.str(), Some("top" | "bottom")) {
        return Ok(Vec::new());
    }
    let takes = "frames are aligned at their top rows' tops, \"top\", at their bottom rows' \
                 bottoms, \"bottom\", or at the rails of named rows, one in each frame, left \
                 to right (align=(\"ground\", \"rz\"))";
    let shown = align.repr();
    let Value::Tuple(items) = align else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    let Some(names) = items
        .iter()
        .map(|v| v.str().map(str::to_string))
        .collect::<Option<Vec<String>>>()
    else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    if names.len() != frames.len() {
        return refused(format!(
            "place_frames align={shown} names {} rows for {} frames: {takes}",
            names.len(),
            frames.len()
        ));
    }
    for (name, f) in names.iter().zip(frames) {
        let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
        if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
            let listed: Vec<String> = rows
                .iter()
                .map(|r| match r {
                    Value::Str(s) => s.clone(),
                    other => other.repr(),
                })
                .collect();
            return refused(format!(
                "place_frames align={shown}: frame {} has no row {} (its rows are {}): {takes}",
                quoted(&f.name),
                quoted(name),
                listed.join(", ")
            ));
        }
    }
    Ok(names)
}

/// Half of `twice`, as a height in nm, ".5" where it is odd.
fn halved(twice: i128) -> String {
    let sign = if twice < 0 { "-" } else { "" };
    let whole = twice.unsigned_abs();
    let half = if whole % 2 == 1 { ".5" } else { "" };
    format!("{sign}{}{half}", whole / 2)
}

fn validate_align_anchor(
    frames: &[Frame],
    f_idx: usize,
    anchor: &DeclaredAlignAnchor,
    nested: bool,
) -> Placing<()> {
    let f = &frames[f_idx];
    let frame_instances = |frame: &Frame| -> Vec<String> {
        frame
            .rows
            .iter()
            .filter_map(|r| match r {
                Native::Instances(i) => Some(i.names()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    match anchor {
        DeclaredAlignAnchor::Top | DeclaredAlignAnchor::Bottom => Ok(()),
        DeclaredAlignAnchor::Row(name) => {
            let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
            if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
                let listed: Vec<String> = rows
                    .iter()
                    .map(|r| match r {
                        Value::Str(s) => s.clone(),
                        other => other.repr(),
                    })
                    .collect();
                return refused(format!(
                    "place_frames align_links: frame {} has no row {} (its rows are {})",
                    quoted(&f.name),
                    quoted(name),
                    listed.join(", ")
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::Landmark { instance, .. }
        | DeclaredAlignAnchor::Site { instance, .. } => {
            let own_instances = frame_instances(f);
            if !own_instances.iter().any(|n| n == instance) {
                if let Some(other) = frames
                    .iter()
                    .find(|other| frame_instances(other).iter().any(|n| n == instance))
                {
                    return refused(format!(
                        "place_frames align_links: instance {} belongs to frame {}, not frame {}",
                        quoted(instance),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} places no instance {}",
                    quoted(&f.name),
                    quoted(instance)
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::ContactSet { pins, parts } => {
            fn find_cells<'a>(frame: &'a Frame, row_name: &str) -> Option<&'a Instances> {
                frame.rows.iter().find_map(|r| match r {
                    Native::Instances(cells) if cells.name.str() == Some(row_name) => Some(cells),
                    _ => None,
                })
            }
            let Some(cells) = find_cells(f, pins.row.as_str()) else {
                if let Some(other) = frames
                    .iter()
                    .find(|other| find_cells(other, pins.row.as_str()).is_some())
                {
                    return refused(format!(
                        "place_frames align_links: row {} belongs to frame {}, not frame {}",
                        quoted(&pins.row),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} has no row of cells {}",
                    quoted(&f.name),
                    quoted(&pins.row)
                ));
            };
            if pins.half != Half::Whole && cells.right.is_none() {
                return refused(format!(
                    "place_frames align_links: row {} in frame {} has no axis, and so no halves",
                    quoted(&pins.row),
                    quoted(&f.name),
                ));
            }
            if !parts.is_empty() {
                if pins.half == Half::Whole {
                    return refused(format!(
                        "place_frames align_links: `inner`/`outer` on row {} requires a half \
                         (`left(...)` or `right(...)`)",
                        quoted(&pins.row),
                    ));
                }
                for part in parts {
                    if part.count == 0 {
                        return refused(format!(
                            "place_frames align_links: `{}` count must be non-zero",
                            part.word()
                        ));
                    }
                }
            }
            Ok(())
        }
        DeclaredAlignAnchor::MidlinePair(first, second) => {
            if nested {
                return refused(
                    "place_frames align_links: nested midlines are not supported; pass two \
                     conductors directly",
                );
            }
            validate_align_anchor(frames, f_idx, first, true)?;
            validate_align_anchor(frames, f_idx, second, true)
        }
    }
}

/// Validate `links` for `frames`: `n - 1` links covering frames `1..n` once
/// each and forming a spanning tree rooted at frame `0`, with every named row
/// or instance present in its frame, returned in topological order (parent
/// before child).
pub(super) fn validate_align_links(
    frames: &[Frame],
    links: &[DeclaredAlignLink],
) -> Placing<Vec<DeclaredAlignLink>> {
    if links.len() + 1 != frames.len() {
        return refused(format!(
            "place_frames align_links needs {} links for {} frames, not {}",
            frames.len() - 1,
            frames.len(),
            links.len()
        ));
    }
    let mut by_frame: Vec<Option<DeclaredAlignLink>> = vec![None; frames.len()];
    for link in links {
        if link.frame == 0
            || link.frame >= frames.len()
            || link.reference >= frames.len()
            || link.reference == link.frame
        {
            return refused(format!(
                "place_frames align_links links frame {} to frame {}: expected distinct frames in \
                 0..{} with frame >= 1",
                link.frame,
                link.reference,
                frames.len()
            ));
        }
        if by_frame[link.frame].is_some() {
            return refused(format!(
                "place_frames align_links links frame {} ({}) more than once",
                link.frame,
                quoted(&frames[link.frame].name)
            ));
        }
        validate_align_anchor(frames, link.frame, &link.anchor, false)?;
        validate_align_anchor(frames, link.reference, &link.ref_anchor, false)?;
        by_frame[link.frame] = Some(link.clone());
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); frames.len()];
    for (frame, link) in by_frame.iter().enumerate().skip(1) {
        let link = link.as_ref().expect("every frame 1..n linked");
        children[link.reference].push(frame);
    }
    let mut ordered = Vec::with_capacity(links.len());
    let mut queue = std::collections::VecDeque::from([0usize]);
    while let Some(parent) = queue.pop_front() {
        for &child in &children[parent] {
            ordered.push(by_frame[child].clone().expect("child linked"));
            queue.push_back(child);
        }
    }
    if ordered.len() != links.len() {
        return refused(
            "place_frames align_links forms a cycle instead of a tree rooted at frame 0",
        );
    }
    Ok(ordered)
}

/// One resolved alignment anchor in a placed frame: its row name, its vertical
/// coordinate in signed quarter-nm (`4 * y`), whether it is a rail or a frame
/// edge, and a short label for diagnostics.
pub(super) struct ResolvedAnchor {
    pub(super) row: String,
    pub(super) quarter_y: i128,
    pub(super) is_rail: bool,
    pub(super) is_edge: bool,
    pub(super) detail: String,
}

/// Resolves a single placed checked-site contact into a horizontal frame
/// alignment anchor (`ResolvedAnchor`), honoring both `straight_orientation`
/// and any `designated` conductor strip orientation via
/// [`placed_site_effective_orientation`].
fn resolve_checked_site_midline(
    row_name: &str,
    selected: &Contact,
    site_label: &str,
    detail: String,
    frame_name: &str,
    context: &str,
) -> Placing<ResolvedAnchor> {
    let Some(region) = &selected.site_region else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} has no checked physical \
             interface; publish a named landmark on the child block instead",
            quoted(frame_name),
        ));
    };
    let effective_axis = placed_site_effective_orientation(
        selected.site_orientation,
        selected.site_designated_rect.is_some(),
        selected.site_designated_orientation,
    );
    let Some(strip_rect) =
        placed_site_strip_rect(effective_axis, selected.site_designated_rect, Some(region))
    else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is not a straight directed \
             conductor; publish a named child landmark instead",
            quoted(frame_name),
        ));
    };
    if effective_axis != Axis::AXIS_HORIZONTAL {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is vertical after placement \
             and cannot align frames horizontally",
            quoted(frame_name),
        ));
    }
    let Some(quarter_y) = rect_midline_quarter_nm(strip_rect, Axis::AXIS_HORIZONTAL) else {
        return refused(format!(
            "{context}: site of {site_label} in frame {} is not a straight \
             horizontal conductor",
            quoted(frame_name),
        ));
    };
    Ok(ResolvedAnchor {
        row: row_name.to_string(),
        quarter_y,
        is_rail: false,
        is_edge: false,
        detail,
    })
}

/// Resolve `anchor` in `frame`'s placed `native` rows.
pub(super) fn resolve_anchor(
    given: &Given<'_>,
    frame: &Frame,
    native: &Placement,
    anchor: &DeclaredAlignAnchor,
    context: &str,
) -> Placing<ResolvedAnchor> {
    match anchor {
        DeclaredAlignAnchor::Top => {
            let row = &native.rows[0];
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: 4 * i128::from(row.envelope.y1),
                is_rail: false,
                is_edge: true,
                detail: format!("top of row {}", quoted(&row.name)),
            })
        }
        DeclaredAlignAnchor::Bottom => {
            let row = &native.rows[native.rows.len() - 1];
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: 4 * i128::from(row.envelope.y0),
                is_rail: false,
                is_edge: true,
                detail: format!("bottom of row {}", quoted(&row.name)),
            })
        }
        DeclaredAlignAnchor::Row(name) => {
            let found: Vec<(usize, &Row)> = native
                .rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.name == *name)
                .collect();
            let [(row_idx, row)] = found.as_slice() else {
                return Err(Failure::Error(Error::value(format!(
                    "{} values to unpack (expected 1{})",
                    if found.is_empty() {
                        "not enough"
                    } else {
                        "too many"
                    },
                    if found.is_empty() { ", got 0" } else { "" }
                ))));
            };
            if let Some(rail) = &row.rail {
                let rect = rail.shape.rect;
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * (i128::from(rect.y0) + i128::from(rect.y1)),
                    is_rail: true,
                    is_edge: false,
                    detail: format!("{name}'s {} nm", rect.height()),
                });
            }
            if matches!(row.declaration, Native::Instances(_)) {
                let [cell] = row.placements.as_slice() else {
                    return refused(format!(
                        "{context}: row {} of frame {} has no rail and places no subcell alone; \
                         frames align at named rows' rails, single-subcell rows of cells with a \
                         recorded horizontal axis, or self-image passive rows",
                        quoted(name),
                        quoted(&frame.name)
                    ));
                };
                if !given.children.subcells.contains_key(&cell.name) {
                    return refused(format!(
                        "{context}: row {} of frame {} has no rail and places no subcell alone; \
                         frames align at named rows' rails, single-subcell rows of cells with a \
                         recorded horizontal axis, or self-image passive rows",
                        quoted(name),
                        quoted(&frame.name)
                    ));
                }
                if cell.transform.rotation.rem_euclid(180) == 90 {
                    return refused(format!(
                        "{context}: row {} of frame {} turns subcell `{}` by {}, which lays its \
                         horizontal axis across, where no height can stand on it",
                        quoted(name),
                        quoted(&frame.name),
                        cell.name,
                        cell.transform.rotation
                    ));
                }
                let geometry = given.children.cells.get(&cell.cell).and_then(|lib| {
                    lib.cells.iter().find_map(|c| match &c.body {
                        Some(cell_rust_proto::ledare::cell::Body::Geometry(g))
                            if c.name == lib.top =>
                        {
                            Some(g)
                        }
                        _ => None,
                    })
                });
                let Some(own) = geometry.and_then(|g| g.twice_axis_y) else {
                    let unsettled = geometry.map(|g| g.axis_unsettled.as_str()).unwrap_or("");
                    let why = if unsettled.is_empty() {
                        "its layout says of no height that it is its own image about it: a \
                         diagram's `mirror_y` without `within` in its one frame, or a script's \
                         `top_to_bottom(axis = ...)`, says it"
                    } else {
                        unsettled
                    };
                    return refused(format!(
                        "{context}: row {} of frame {} places subcell `{}`, whose own drawing \
                         records no horizontal axis: {why}",
                        quoted(name),
                        quoted(&frame.name),
                        cell.name
                    ));
                };
                let beyond = || {
                    Failure::Error(Error::Overflow(format!(
                        "{context}: subcell `{}` in row {} of frame {} moves its axis past 128 \
                         bits",
                        cell.name,
                        quoted(name),
                        quoted(&frame.name)
                    )))
                };
                let (_, low) = cell.transform.wide_point(0, 0).ok_or_else(beyond)?;
                let (_, high) = cell.transform.wide_point(0, 1).ok_or_else(beyond)?;
                let twice_y = (high - low) * i128::from(own) + 2 * low;
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * twice_y,
                    is_rail: false,
                    is_edge: false,
                    detail: format!("subcell `{}` in row {}", cell.name, quoted(name)),
                });
            }
            if frame
                .images
                .iter()
                .any(|img| img.a == img.b && img.a == *row_idx)
            {
                let bounds = devices::bounding(
                    native
                        .owners
                        .entries
                        .iter()
                        .filter(|(shape, owner)| owner == name && !shape.net.is_empty())
                        .map(|(shape, _)| shape.rect),
                )?;
                let twice_y = i128::from(bounds.y0) + i128::from(bounds.y1);
                return Ok(ResolvedAnchor {
                    row: name.clone(),
                    quarter_y: 2 * twice_y,
                    is_rail: false,
                    is_edge: false,
                    detail: format!("self-image row {}", quoted(name)),
                });
            }
            if frame
                .images
                .iter()
                .any(|img| img.a != img.b && (img.a == *row_idx || img.b == *row_idx))
            {
                return refused(format!(
                    "{context}: row {} of frame {} is paired with another passive row rather than \
                     its own image; aligning frames at a horizontal axis anchors a single row (a \
                     rail, a single-subcell row of cells, or a self-image passive row): add a \
                     rail on the axis or wrap the frame in a subcell",
                    quoted(name),
                    quoted(&frame.name)
                ));
            }
            refused(format!(
                "{context}: row {} of frame {} has no rail; frames align at named rows' rails, a \
                 tap row's or a resistor or diode row's tap's, a single-subcell row of cells with \
                 a recorded horizontal axis, or a self-image passive row",
                quoted(name),
                quoted(&frame.name)
            ))
        }
        DeclaredAlignAnchor::Landmark { instance, landmark } => {
            let found = native.rows.iter().find_map(|row| {
                row.placed_instances
                    .iter()
                    .find(|inst| inst.instance == *instance)
                    .map(|inst| (row, inst))
            });
            let Some((row, inst)) = found else {
                let exists = native
                    .rows
                    .iter()
                    .any(|r| r.placements.iter().any(|p| p.name == *instance));
                if exists {
                    return refused(format!(
                        "{context}: landmark_of({}, {}) in frame {} requires a checked physical \
                         interface on instance {}",
                        quoted(instance),
                        quoted(landmark),
                        quoted(&frame.name),
                        quoted(instance),
                    ));
                }
                return refused(format!(
                    "{context}: frame {} places no instance {}",
                    quoted(&frame.name),
                    quoted(instance)
                ));
            };
            let Some(lm) = inst.landmarks.iter().find(|lm| lm.name == *landmark) else {
                let available: Vec<String> =
                    inst.landmarks.iter().map(|l| quoted(&l.name)).collect();
                let avail = if available.is_empty() {
                    "none".to_string()
                } else {
                    available.join(", ")
                };
                return refused(format!(
                    "{context}: instance {} in frame {} has no landmark {} (available landmarks: \
                     {avail})",
                    quoted(instance),
                    quoted(&frame.name),
                    quoted(landmark),
                ));
            };
            if lm.axis != Axis::AXIS_HORIZONTAL {
                return refused(format!(
                    "{context}: landmark_of({}, {}) in frame {} is vertical after placement and \
                     cannot align frames horizontally",
                    quoted(instance),
                    quoted(landmark),
                    quoted(&frame.name),
                ));
            }
            Ok(ResolvedAnchor {
                row: row.name.clone(),
                quarter_y: i128::from(lm.coordinate_quarter_nm),
                is_rail: false,
                is_edge: false,
                detail: format!("landmark_of({}, {})", quoted(instance), quoted(landmark)),
            })
        }
        DeclaredAlignAnchor::Site {
            instance,
            port,
            site,
        } => {
            let found_row = native
                .rows
                .iter()
                .find(|row| row.placements.iter().any(|p| p.name == *instance));
            let Some(row) = found_row else {
                return refused(format!(
                    "{context}: frame {} places no instance {}",
                    quoted(&frame.name),
                    quoted(instance)
                ));
            };
            let matching: Vec<&Contact> = row
                .contacts
                .iter()
                .filter(|c| c.device == *instance && c.terminal == *port)
                .collect();
            if matching.is_empty() {
                return refused(format!(
                    "{context}: instance {} in frame {} has no port {}",
                    quoted(instance),
                    quoted(&frame.name),
                    quoted(port)
                ));
            }
            let selected: &Contact = if site.is_empty() {
                if matching.len() != 1 {
                    let available: Vec<String> = matching
                        .iter()
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| quoted(&c.site_key))
                        .collect();
                    return refused(format!(
                        "{context}: instance {} port {} in frame {} has multiple sites ({}); name \
                         a specific site",
                        quoted(instance),
                        quoted(port),
                        quoted(&frame.name),
                        available.join(", ")
                    ));
                }
                if !matching[0].site_key.is_empty() {
                    return refused(format!(
                        "{context}: `site(\"{instance}.{port}\")` expects an unnamed site, but \
                         {instance}.{port} in frame {} has named site {}: write \
                         `site(\"{instance}.{port}\", {})`",
                        quoted(&frame.name),
                        quoted(&matching[0].site_key),
                        quoted(&matching[0].site_key),
                    ));
                }
                matching[0]
            } else {
                let Some(contact) = matching.iter().copied().find(|c| c.site_key == *site) else {
                    let available: Vec<String> = matching
                        .iter()
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| quoted(&c.site_key))
                        .collect();
                    let avail = if available.is_empty() {
                        "none (unnamed site)".to_string()
                    } else {
                        available.join(", ")
                    };
                    return refused(format!(
                        "{context}: instance {} port {} in frame {} has no site {} (available \
                         sites: {avail})",
                        quoted(instance),
                        quoted(port),
                        quoted(&frame.name),
                        quoted(site),
                    ));
                };
                contact
            };
            let detail = if site.is_empty() {
                format!("midline({instance}.{port})")
            } else {
                format!("midline(site(\"{instance}.{port}\", \"{site}\"))")
            };
            resolve_checked_site_midline(
                &row.name,
                selected,
                &format!("{instance}.{port}"),
                detail,
                &frame.name,
                context,
            )
        }
        DeclaredAlignAnchor::ContactSet { pins, parts } => {
            let Some(row) = native.rows.iter().find(|r| r.name == pins.row) else {
                return refused(format!(
                    "{context}: frame {} has no placed row {}",
                    quoted(&frame.name),
                    quoted(&pins.row)
                ));
            };
            let Some(cells) = frame.rows.iter().find_map(|r| match r {
                Native::Instances(c) if c.name.str() == Some(pins.row.as_str()) => Some(c),
                _ => None,
            }) else {
                return refused(format!(
                    "{context}: row {} in frame {} is not a row of cells",
                    quoted(&pins.row),
                    quoted(&frame.name)
                ));
            };
            let half_devices: Vec<&str> = match pins.half {
                Half::Whole => cells
                    .left
                    .iter()
                    .chain(cells.right.iter().flatten())
                    .map(String::as_str)
                    .collect(),
                Half::Left => cells.left.iter().map(String::as_str).collect(),
                Half::Right => cells.right.iter().flatten().map(String::as_str).collect(),
            };
            let in_half = |device: &str| half_devices.contains(&device);
            let mut candidates: Vec<SiteCandidate<'_>> = Vec::new();
            for (idx, c) in row.contacts.iter().enumerate() {
                if !in_half(c.device.as_str()) || c.shape.net != pins.net {
                    continue;
                }
                candidates.push(SiteCandidate {
                    index: idx,
                    device: c.device.as_str(),
                    terminal: c.terminal.as_str(),
                    site_key: c.site_key.as_str(),
                    optional_site: c.optional_site,
                    checked_site: c.checked_site,
                });
            }
            struct PlacedRowAlignScope<'a> {
                pins: &'a Pins,
                half_devices: &'a [&'a str],
                contacts: &'a [Contact],
            }
            impl FilterScope for PlacedRowAlignScope<'_> {
                fn scope_name(&self) -> String {
                    match self.pins.half {
                        Half::Whole => format!("row {}", self.pins.row),
                        Half::Left => format!("the left half of row {}", self.pins.row),
                        Half::Right => format!("the right half of row {}", self.pins.row),
                    }
                }
                fn is_device_row(&self) -> bool {
                    false
                }
                fn has_device(&self, device: &str) -> bool {
                    self.half_devices.contains(&device)
                }
                fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str> {
                    self.contacts
                        .iter()
                        .filter(|c| c.device == device && c.terminal == terminal)
                        .map(|c| c.shape.net.as_str())
                        .collect()
                }
            }
            let scope = PlacedRowAlignScope {
                pins,
                half_devices: &half_devices,
                contacts: &row.contacts,
            };
            let mut selected_indices = resolve_pin_site_filter(
                &candidates,
                &pins.net,
                pins.filter.as_ref(),
                &scope,
                false,
            )
            .map_err(|msg| Error::Rows(format!("{context}: {msg}")))?;
            let set_repr = parts.iter().fold(pins_repr(pins), |acc, part| {
                if part.count == 1 {
                    format!("{}({acc})", part.word())
                } else {
                    format!("{}({acc}, {})", part.word(), part.count)
                }
            });
            if !parts.is_empty() {
                // Order left to right by contact midpoint (matching Stick's
                // `contacts::select_checked` and `contacts::part`) before
                // counting from the frame axis.
                selected_indices.sort_by_key(|&idx| {
                    let r = row.contacts[idx].shape.rect;
                    i128::from(r.x0) + i128::from(r.x1)
                });
                let mut taken: Vec<usize> = match pins.half {
                    Half::Left => selected_indices.iter().rev().copied().collect(),
                    Half::Right => selected_indices,
                    Half::Whole => {
                        return refused(format!(
                            "{context}: `{set_repr}` requires a half (`left(...)` or `right(...)`)"
                        ));
                    }
                };
                for part in parts {
                    let available = taken.len();
                    let Some(next) = part.take(&taken) else {
                        return refused(format!(
                            "{context}: `{set_repr}` in frame {} asked for {}({}) on {available} \
                             available contact(s)",
                            quoted(&frame.name),
                            part.word(),
                            part.count,
                        ));
                    };
                    taken = next;
                }
                if pins.half == Half::Left {
                    taken.reverse();
                }
                selected_indices = taken;
            }
            let selected = match selected_indices.as_slice() {
                [only] => &row.contacts[*only],
                [] => {
                    return refused(format!(
                        "{context}: `{set_repr}` in frame {} matched 0 sites (expected exactly \
                         one horizontal site)",
                        quoted(&frame.name)
                    ));
                }
                many => {
                    let descs: Vec<String> = many
                        .iter()
                        .map(|&idx| {
                            let c = &row.contacts[idx];
                            if c.site_key.is_empty() {
                                format!("{}.{}", c.device, c.terminal)
                            } else {
                                quoted(&c.site_key)
                            }
                        })
                        .collect();
                    return refused(format!(
                        "{context}: `{set_repr}` in frame {} matched {} sites ({}); narrow to a \
                         single site with `only_sites` or `without_sites`",
                        quoted(&frame.name),
                        many.len(),
                        descs.join(", ")
                    ));
                }
            };
            resolve_checked_site_midline(
                &row.name,
                selected,
                &format!("{}.{}", selected.device, selected.terminal),
                format!("midline({set_repr})"),
                &frame.name,
                context,
            )
        }
        DeclaredAlignAnchor::MidlinePair(first, second) => {
            if matches!(**first, DeclaredAlignAnchor::MidlinePair(_, _))
                || matches!(**second, DeclaredAlignAnchor::MidlinePair(_, _))
            {
                return refused(format!(
                    "{context}: nested midlines are not supported; bisect two conductors directly"
                ));
            }
            let a = resolve_anchor(given, frame, native, first, context)?;
            let b = resolve_anchor(given, frame, native, second, context)?;
            if a.row != b.row {
                // Two rows in the same frame have a fixed relative offset iff
                // every gap between them is pinned (not `AtLeast`).
                let row_index = |name: &str| {
                    native
                        .rows
                        .iter()
                        .position(|r| r.name == name)
                        .expect("resolved row exists")
                };
                let ia = row_index(&a.row);
                let ib = row_index(&b.row);
                let (lo, hi) = if ia < ib { (ia, ib) } else { (ib, ia) };
                let has_free_gap = if frame.gaps.is_empty() {
                    true
                } else {
                    (lo..hi).any(|g| {
                        !matches!(
                            frame.gaps.get(g).and_then(StatedGap::gap),
                            Some(Gap::Pinned(_))
                        )
                    })
                };
                if has_free_gap {
                    return refused(format!(
                        "{context}: midpoint of {} (row {}) and {} (row {}) in frame {} depends \
                         on a free gap between those rows and cannot align frames before lowering",
                        a.detail,
                        quoted(&a.row),
                        b.detail,
                        quoted(&b.row),
                        quoted(&frame.name),
                    ));
                }
            }
            let sum = a.quarter_y.checked_add(b.quarter_y).ok_or_else(|| {
                Failure::Error(Error::Overflow(format!(
                    "{context}: midpoint coordinate overflowed 128-bit quarter-nm"
                )))
            })?;
            if sum.rem_euclid(2) != 0 {
                return refused(format!(
                    "{context}: midpoint of {} and {} in frame {} cannot be represented in exact \
                     quarter-nm",
                    a.detail,
                    b.detail,
                    quoted(&frame.name),
                ));
            }
            Ok(ResolvedAnchor {
                row: a.row,
                quarter_y: sum / 2,
                is_rail: false,
                is_edge: false,
                detail: format!("midline({}, {})", a.detail, b.detail),
            })
        }
    }
}

/// Vertical anchor coordinate in quarter-nm of each frame's named row, as
/// placed alone, left to right; empty where the frames align at their top or
/// bottom rows or via `align_links`.
pub(super) fn named_anchors(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    named: &[String],
    align: &Value,
) -> Placing<Vec<i128>> {
    if named.is_empty() {
        return Ok(Vec::new());
    }
    let context = format!("place_frames align={}", align.repr());
    let mut anchors = Vec::with_capacity(named.len());
    for ((name, f), native) in named.iter().zip(frames).zip(placed) {
        anchors.push(resolve_anchor(
            given,
            f,
            native,
            &DeclaredAlignAnchor::Row(name.clone()),
            &context,
        )?);
    }
    let step = 4 * i128::from(given.tech.grid());
    let all_rails = anchors.iter().all(|a| a.is_rail);
    if let Some((k, bad)) = anchors
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, a)| (a.quarter_y - anchors[0].quarter_y).rem_euclid(step) != 0)
    {
        if all_rails {
            let heights: Vec<&str> = anchors.iter().map(|a| a.detail.as_str()).collect();
            return refused(format!(
                "{context}: the rails' middles can't stand level on the {} nm grid, the rails \
                 being {} tall: make a tap row's a grid step taller or shorter (rail_width)",
                given.tech.grid(),
                heights.join(", ")
            ));
        }
        let diff = anchors[0].quarter_y - bad.quarter_y;
        return refused(format!(
            "{context}: frame {}'s {} (at y = {} nm) and frame {}'s {} (at y = {} nm) can't \
             stand level on the {} nm grid (their axes differ by {} nm, which is not a multiple \
             of the grid): adjust a gap between mirrored rows inside one of the frames or its \
             subcell by a grid step so both axes share grid parity",
            quoted(&frames[0].name),
            anchors[0].detail,
            halved(anchors[0].quarter_y / 2),
            quoted(&frames[k].name),
            bad.detail,
            halved(bad.quarter_y / 2),
            given.tech.grid(),
            halved(diff / 2),
        ));
    }
    Ok(anchors.into_iter().map(|a| a.quarter_y).collect())
}

#[cfg(test)]
#[path = "alignment_tests.rs"]
mod tests;
