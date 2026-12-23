// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The anchors that frames side by side align at, each resolved to its height
//! in its frame as placed: a row's edge or rail, a subcell's axis, a landmark,
//! or a placed pin's midline, or the middle of two.

use ledare_literals::quoted;
use physical_interface::{
    format_quarter_nm, placed_site_effective_orientation, placed_site_strip_rect,
    rect_midline_quarter_nm,
};
use physical_interface_rust_proto::ledare::Axis;
use placed::Gap;

use super::{
    Contact, DeclaredAlignAnchor, Failure, Frame, Given, Native, PinPart, Placement, Placing, Row,
    StatedGap, refused,
};
use crate::Error;
use crate::declarations::{
    FilterScope, Half, Pins, SiteCandidate, pins_repr, resolve_pin_site_filter,
};

/// One resolved alignment anchor in a placed frame: its row name, its vertical
/// coordinate in signed quarter-nm (`4 * y`), a rail's height, whether it is a
/// frame edge or a subcell's axis, and a short label for diagnostics; and, for
/// a refusal of one that stands between two grid points, what puts it there and
/// what would move it.
pub(super) struct ResolvedAnchor {
    pub(super) row: String,
    pub(super) quarter_y: i128,
    pub(super) rail: Option<i64>,
    pub(super) is_edge: bool,
    pub(super) subcell: bool,
    pub(super) detail: String,
    pub(super) why: String,
}

impl ResolvedAnchor {
    /// A line at `quarter_y` in row `row`, neither a rail, a frame's edge nor
    /// a subcell's axis, which `why` puts there.
    fn line(row: &str, quarter_y: i128, detail: String, why: String) -> ResolvedAnchor {
        ResolvedAnchor {
            row: row.to_string(),
            quarter_y,
            rail: None,
            is_edge: false,
            subcell: false,
            detail,
            why,
        }
    }
}

/// A frame that anchors are resolved in: as declared, and as placed,
/// `native`; `context` begins each refusal.
pub(super) struct AnchorFrame<'a> {
    pub(super) given: &'a Given<'a>,
    pub(super) frame: &'a Frame,
    pub(super) native: &'a Placement,
    pub(super) context: &'a str,
}

impl AnchorFrame<'_> {
    /// Resolve `anchor` in the frame's placed rows.
    pub(super) fn resolve(&self, anchor: &DeclaredAlignAnchor) -> Placing<ResolvedAnchor> {
        let rows = &self.native.rows;
        let edge = |row: &Row, y: i64, end: &str| ResolvedAnchor {
            row: row.name.clone(),
            quarter_y: 4 * i128::from(y),
            rail: None,
            is_edge: true,
            subcell: false,
            detail: format!("the {end} of row {}", quoted(&row.name)),
            why: String::new(),
        };
        match anchor {
            DeclaredAlignAnchor::Top => Ok(edge(&rows[0], rows[0].envelope.y1, "top")),
            DeclaredAlignAnchor::Bottom => {
                let row = &rows[rows.len() - 1];
                Ok(edge(row, row.envelope.y0, "bottom"))
            }
            DeclaredAlignAnchor::Row(name) => self.row(name),
            DeclaredAlignAnchor::Landmark { instance, landmark } => {
                self.landmark(instance, landmark)
            }
            DeclaredAlignAnchor::Site {
                instance,
                port,
                site,
            } => self.site(instance, port, site),
            DeclaredAlignAnchor::ContactSet { pins, parts } => self.contact_set(pins, parts),
            DeclaredAlignAnchor::MidlinePair(first, second) => self.midline_pair(first, second),
        }
    }

    /// Row `name`'s line: its rail's middle, its lone subcell's axis
    /// ([`Self::subcell_axis`]), or the middle of a passive row that is its
    /// own image.
    fn row(&self, name: &str) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            frame,
            native,
            context,
            ..
        } = *self;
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
                row: name.to_string(),
                quarter_y: 2 * (i128::from(rect.y0) + i128::from(rect.y1)),
                rail: Some(rect.height()),
                is_edge: false,
                subcell: false,
                detail: format!("the middle of rail {}", quoted(name)),
                why: format!(
                    "the rail is {} nm tall, an odd number of grid steps: {}",
                    rect.height(),
                    if matches!(row.declaration, Native::Cell(_)) {
                        format!(
                            "give it a `width` of {} nm",
                            rect.height() + self.given.tech.grid()
                        )
                    } else {
                        "align the frame at another line".to_string()
                    }
                ),
            });
        }
        if matches!(row.declaration, Native::Instances(_)) {
            return self.subcell_axis(row);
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
            return Ok(ResolvedAnchor::line(
                name,
                2 * twice_y,
                format!("the middle of row {}", quoted(name)),
                format!(
                    "the row's devices are {} nm tall, an odd number of grid steps: change their \
                     size by one step, or align the frame at another line",
                    bounds.height()
                ),
            ));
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

    /// The horizontal axis that the lone subcell of `row`, a row of cells,
    /// records in its own drawing, where the row stands it.
    fn subcell_axis(&self, row: &Row) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            given,
            frame,
            context,
            ..
        } = *self;
        let name = row.name.as_str();
        let alone = match row.placements.as_slice() {
            [cell] if given.children.subcells.contains_key(&cell.name) => Some(cell),
            _ => None,
        };
        let Some(cell) = alone else {
            return refused(format!(
                "{context}: row {} of frame {} has no rail and places no subcell alone; \
                 frames align at named rows' rails, single-subcell rows of cells with a \
                 recorded horizontal axis, or self-image passive rows",
                quoted(name),
                quoted(&frame.name)
            ));
        };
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
                Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) if c.name == lib.top => {
                    Some(g)
                }
                _ => None,
            })
        });
        let off_grid = geometry
            .map(|g| g.axis_off_grid.clone())
            .unwrap_or_default();
        let Some(own) = geometry.and_then(|g| g.twice_axis_y) else {
            let unsettled = geometry.map(|g| g.axis_unsettled.as_str()).unwrap_or("");
            let why = if unsettled.is_empty() {
                "its layout says of no height that it is its own image about it: a \
                 diagram's `mirror_y` without `within` in its one frame, or a script's \
                 `mirrored_fill(axis = ...)`, says it"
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
        Ok(ResolvedAnchor {
            subcell: true,
            ..ResolvedAnchor::line(
                name,
                2 * twice_y,
                format!(
                    "the axis of subcell `{}` in row {}",
                    cell.name,
                    quoted(name)
                ),
                off_grid,
            )
        })
    }

    /// The horizontal landmark `landmark` of the checked child `instance`.
    fn landmark(&self, instance: &str, landmark: &str) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            frame,
            native,
            context,
            ..
        } = *self;
        let found = native.rows.iter().find_map(|row| {
            row.placed_instances
                .iter()
                .find(|inst| inst.instance == instance)
                .map(|inst| (row, inst))
        });
        let Some((row, inst)) = found else {
            let exists = native
                .rows
                .iter()
                .any(|r| r.placements.iter().any(|p| p.name == instance));
            if exists {
                return refused(format!(
                    "{context}: landmark_of(part({}), {}) in frame {} requires a checked physical \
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
        let Some(lm) = inst.landmarks.iter().find(|lm| lm.name == landmark) else {
            let available: Vec<String> = inst.landmarks.iter().map(|l| quoted(&l.name)).collect();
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
                "{context}: landmark_of(part({}), {}) in frame {} is vertical after placement and \
                 cannot align frames horizontally",
                quoted(instance),
                quoted(landmark),
                quoted(&frame.name),
            ));
        }
        Ok(ResolvedAnchor::line(
            &row.name,
            i128::from(lm.coordinate_quarter_nm),
            format!(
                "landmark_of(part({}), {})",
                quoted(instance),
                quoted(landmark)
            ),
            format!(
                "the layout of {} puts the landmark there: where it is midway between two lines, \
                 pin one gap between them, which no symmetry holds equal to another, with \
                 `exact_gap`, a grid step wider than it is drawn (of a stick diagram, `bazel \
                 build :<block>_<pdk>_choices` says how wide that is)",
                quoted(instance)
            ),
        ))
    }

    /// The midline of the pin `site`, "" for a single unnamed one, of port
    /// `port` of `instance`.
    fn site(&self, instance: &str, port: &str, site: &str) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            frame,
            native,
            context,
            ..
        } = *self;
        let found_row = native
            .rows
            .iter()
            .find(|row| row.placements.iter().any(|p| p.name == instance));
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
            .filter(|c| c.device == instance && c.terminal == port)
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
                    "{context}: instance {} port {} in frame {} has multiple pins ({}); name \
                     a specific pin",
                    quoted(instance),
                    quoted(port),
                    quoted(&frame.name),
                    available.join(", ")
                ));
            }
            if !matching[0].site_key.is_empty() {
                return refused(format!(
                    "{context}: `pin(port(\"{instance}.{port}\"))` expects an unnamed pin, but \
                     {instance}.{port} in frame {} has named pin {}: write \
                     `pin(port(\"{instance}.{port}\"), key = {})`",
                    quoted(&frame.name),
                    quoted(&matching[0].site_key),
                    quoted(&matching[0].site_key),
                ));
            }
            matching[0]
        } else {
            let Some(contact) = matching.iter().copied().find(|c| c.site_key == site) else {
                let available: Vec<String> = matching
                    .iter()
                    .filter(|c| !c.site_key.is_empty())
                    .map(|c| quoted(&c.site_key))
                    .collect();
                let avail = if available.is_empty() {
                    "none (unnamed pin)".to_string()
                } else {
                    available.join(", ")
                };
                return refused(format!(
                    "{context}: instance {} port {} in frame {} has no pin {} (available \
                     pins: {avail})",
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
            format!("midline(pin(port(\"{instance}.{port}\"), key = \"{site}\"))")
        };
        self.site_midline(&row.name, selected, &format!("{instance}.{port}"), detail)
    }

    /// The midline of the one pin that `pins`, narrowed by `parts`, selects.
    fn contact_set(&self, pins: &Pins, parts: &[PinPart]) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            frame,
            native,
            context,
            ..
        } = *self;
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
        let scope = PlacedRowAlignScope {
            pins,
            half_devices: &half_devices,
            contacts: &row.contacts,
        };
        let mut selected_indices =
            resolve_pin_site_filter(&candidates, &pins.net, pins.filter.as_ref(), &scope, false)
                .map_err(|msg| Error::Rows(format!("{context}: {msg}")))?;
        let set_repr = parts.iter().fold(pins_repr(pins), |acc, part| {
            if part.count == 1 {
                format!("{}({acc})", part.word())
            } else {
                format!("{}({acc}, {})", part.word(), part.count)
            }
        });
        if !parts.is_empty() {
            selected_indices = self.kept(row, pins, parts, &set_repr, selected_indices)?;
        }
        let selected = match selected_indices.as_slice() {
            [only] => &row.contacts[*only],
            [] => {
                return refused(format!(
                    "{context}: `{set_repr}` in frame {} matched 0 pins (expected exactly \
                     one horizontal pin)",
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
                    "{context}: `{set_repr}` in frame {} matched {} pins ({}); choose a \
                     single pin with `key`",
                    quoted(&frame.name),
                    many.len(),
                    descs.join(", ")
                ));
            }
        };
        self.site_midline(
            &row.name,
            selected,
            &format!("{}.{}", selected.device, selected.terminal),
            format!("midline({set_repr})"),
        )
    }

    /// Those of `row`'s contacts `selected`, by their indices, that `parts`
    /// keep of `pins`' half, left to right, `set_repr` the set as written.
    fn kept(
        &self,
        row: &Row,
        pins: &Pins,
        parts: &[PinPart],
        set_repr: &str,
        selected: Vec<usize>,
    ) -> Placing<Vec<usize>> {
        let AnchorFrame { frame, context, .. } = *self;
        let mut selected_indices = selected;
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
        Ok(taken)
    }

    /// The line midway between those of `first` and `second`, two conductors
    /// whose rows no free gap parts.
    fn midline_pair(
        &self,
        first: &DeclaredAlignAnchor,
        second: &DeclaredAlignAnchor,
    ) -> Placing<ResolvedAnchor> {
        let AnchorFrame {
            frame,
            native,
            context,
            ..
        } = *self;
        if matches!(*first, DeclaredAlignAnchor::MidlinePair(_, _))
            || matches!(*second, DeclaredAlignAnchor::MidlinePair(_, _))
        {
            return refused(format!(
                "{context}: nested midlines are not supported; bisect two conductors directly"
            ));
        }
        let a = self.resolve(first)?;
        let b = self.resolve(second)?;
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
        Ok(ResolvedAnchor::line(
            &a.row,
            sum / 2,
            format!("midline({}, {})", a.detail, b.detail),
            format!(
                "it is midway between lines at y = {} and y = {}, whose sum is no even number of \
                 grid steps: move one of them, by a gap or a conductor's width, so that it is",
                format_quarter_nm(a.quarter_y),
                format_quarter_nm(b.quarter_y)
            ),
        ))
    }

    /// Resolves a single placed checked-pin contact into a horizontal frame
    /// alignment anchor (`ResolvedAnchor`), honoring both `straight_orientation`
    /// and any `designated` conductor strip orientation via
    /// [`placed_site_effective_orientation`].
    fn site_midline(
        &self,
        row_name: &str,
        selected: &Contact,
        site_label: &str,
        detail: String,
    ) -> Placing<ResolvedAnchor> {
        let context = self.context;
        let Some(region) = &selected.site_region else {
            return refused(format!(
                "{context}: pin of {site_label} in frame {} has no checked physical \
                 interface; publish a named landmark on the child block instead",
                quoted(&self.frame.name),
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
                "{context}: pin of {site_label} in frame {} is not a straight directed \
                 conductor; publish a named child landmark instead",
                quoted(&self.frame.name),
            ));
        };
        if effective_axis != Axis::AXIS_HORIZONTAL {
            return refused(format!(
                "{context}: pin of {site_label} in frame {} is vertical after placement \
                 and cannot align frames horizontally",
                quoted(&self.frame.name),
            ));
        }
        let Some(quarter_y) = rect_midline_quarter_nm(strip_rect, Axis::AXIS_HORIZONTAL) else {
            return refused(format!(
                "{context}: pin of {site_label} in frame {} is not a straight \
                 horizontal conductor",
                quoted(&self.frame.name),
            ));
        };
        let why = format!(
            "the conductor is {} nm across, an odd number of grid steps: make it a grid step \
             wider or narrower in the layout of {}",
            strip_rect.height(),
            quoted(&selected.device)
        );
        Ok(ResolvedAnchor::line(row_name, quarter_y, detail, why))
    }
}

/// The half of a placed row of cells that a set of pins names, as its filter
/// is resolved against it.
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
