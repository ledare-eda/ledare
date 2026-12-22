// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The logical endpoints of the devices' terminals that the cell's rows drew
//! (`terminal_endpoints`): `"<device>.<terminal>"` of a device's, read of its
//! channels, its body or its plates and of the schematic (`Terminals`), and a
//! name of its own for each connected group of taps, dummy gates or dummy
//! diffusions, which are no device's.

use std::collections::{BTreeMap, HashMap};

use circuit_rust_proto::ledare::{Mosfet, PdkCapacitor, PdkDiode, PdkResistor};
use connectivity::{DeviceTerminalKind, DeviceTerminalMatcher};
use geometry::Rect;

use super::native_shapes::{OwnShape, ShapeOwner};

/// Schematic & placed-row device metadata used to resolve logical endpoint
/// identities (`"<device>.<terminal>"`, `"tap:..."`, `"dummy:..."`) for each
/// `TerminalPiece` recorded in `OwnShapes::record`.
pub(super) struct TerminalEndpointContext<'a> {
    pub(super) mosfets: Vec<(String, Mosfet)>,
    pub(super) resistors: HashMap<String, &'a PdkResistor>,
    pub(super) capacitors: HashMap<String, &'a PdkCapacitor>,
    pub(super) diodes: HashMap<String, &'a PdkDiode>,
    pub(super) passive_units: Vec<(String, Rect)>,
    /// Placed row contacts carrying explicit `(device, terminal)`:
    /// `(row_name, device, terminal, net, rect)`.
    pub(super) placed_contacts: Vec<(String, String, String, String, Rect)>,
    /// The fingers that the layout's drawings drew, each its channel and its
    /// device (`Finishing::drawn_fingers`).
    pub(super) fingers: Vec<(Rect, String)>,
    /// Diode device names declared in each `Diodes` row.
    pub(super) diode_rows: HashMap<String, Vec<String>>,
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

/// What gives a device's terminal its endpoints: the devices (`devices`),
/// and the transistors' channels with the poly and the diffusion of a net
/// about them.
struct Terminals<'a> {
    devices: &'a TerminalEndpointContext<'a>,
    mosfets: HashMap<&'a str, &'a Mosfet>,
    channels: Vec<(String, Rect)>,
    polys: Vec<spacing::Shape<'a>>,
    diffs: Vec<spacing::Shape<'a>>,
}

impl<'a> Terminals<'a> {
    fn of(
        devices: &'a TerminalEndpointContext<'a>,
        shapes: &[spacing::Shape<'a>],
    ) -> Terminals<'a> {
        let netted = |layer: &str| -> Vec<spacing::Shape<'a>> {
            shapes
                .iter()
                .filter(|s| s.layer == layer && !s.net.is_empty())
                .copied()
                .collect()
        };
        Terminals {
            devices,
            mosfets: devices
                .mosfets
                .iter()
                .map(|(n, m)| (n.as_str(), m))
                .collect(),
            channels: fingers::channels(shapes, &devices.fingers, &devices.mosfets),
            polys: netted("poly"),
            diffs: netted("diff"),
        }
    }

    /// The device and the terminal of each of the rows' contacts on `net`
    /// that overlaps `rect`, of the devices in `among`.
    fn contacts<T>(
        &self,
        among: &HashMap<String, T>,
        net: &str,
        rect: &Rect,
    ) -> Vec<(&'a str, &'a str)> {
        self.devices
            .placed_contacts
            .iter()
            .filter(|(_, dev, _, c_net, c_rect)| {
                among.contains_key(dev) && c_net == net && c_rect.overlaps(rect)
            })
            .map(|(_, dev, term, _, _)| (dev.as_str(), term.as_str()))
            .collect()
    }

    /// The gates, of transistors whose channels the poly at `rect` crosses;
    /// none of a dummy's.
    fn gate(&self, net: &str, rect: &Rect) -> Vec<String> {
        self.channels
            .iter()
            .filter(|(dev, ch)| {
                ch.overlaps(rect) && self.mosfets.get(dev.as_str()).is_some_and(|m| m.g == net)
            })
            .map(|(dev, _)| format!("{dev}.g"))
            .collect()
    }

    /// The drains and sources, of transistors whose channels the diffusion
    /// at `rect` meets; else the diode's end there: by the rows' contacts,
    /// by the diodes that its row declares, or, where no row declares any,
    /// as the only diode's end on the net. None of a dummy's.
    fn diffusion(&self, owner: &ShapeOwner, net: &str, rect: &Rect) -> Vec<String> {
        let mut eps: Vec<String> = Vec::new();
        for (dev, ch) in &self.channels {
            if shares_edge_or_overlaps(ch, rect)
                && let Some(m) = self.mosfets.get(dev.as_str())
            {
                if m.d == net && m.s == net {
                    eps.extend(self.tied_ends(dev, ch, rect));
                } else {
                    if m.d == net {
                        eps.push(format!("{dev}.d"));
                    }
                    if m.s == net {
                        eps.push(format!("{dev}.s"));
                    }
                }
            }
        }
        if eps.is_empty() {
            eps.extend(
                self.contacts(&self.devices.diodes, net, rect)
                    .iter()
                    .map(|(dev, term)| format!("{dev}.{term}")),
            );
        }
        if eps.is_empty()
            && !owner.is_fallback
            && let Some(row_diodes) = self.devices.diode_rows.get(&owner.name)
        {
            for dev in row_diodes {
                if let Some(d) = self.devices.diodes.get(dev) {
                    eps.extend(diode_ends(dev, d, net));
                }
            }
        }
        if eps.is_empty() && self.devices.diode_rows.is_empty() {
            let matching: Vec<String> = self
                .devices
                .diodes
                .iter()
                .flat_map(|(dev, d)| diode_ends(dev, d, net))
                .collect();
            if matching.len() == 1 {
                eps.extend(matching);
            }
        }
        eps
    }

    /// The ends of `dev`, whose drain and source are on one net, that the
    /// diffusion at `rect` is.
    ///
    /// Tied drain and source: match `fingers::diffusions` convention (source
    /// on the first end: Left for vertical gates, Bottom for horizontal
    /// gates; drain on the second end: Right / Top).
    fn tied_ends(&self, dev: &str, channel: &Rect, rect: &Rect) -> Vec<String> {
        let (first, second) = match channel_gate_direction(channel, &self.polys, &self.diffs) {
            fingers::Direction::Y => (fingers::Side::Left, fingers::Side::Right),
            fingers::Direction::X => (fingers::Side::Bottom, fingers::Side::Top),
        };
        let mut ends = Vec::new();
        if is_beside_channel(channel, first, rect) {
            ends.push(format!("{dev}.s"));
        }
        if is_beside_channel(channel, second, rect) {
            ends.push(format!("{dev}.d"));
        }
        ends
    }

    /// The resistors' ends at `rect`: by the rows' contacts and by the
    /// bodies that the head meets, a head between two units of one device
    /// its internal node; else every resistor's end on the net; else a name
    /// of the head's row.
    fn resistor_head(&self, owner: &ShapeOwner, net: &str, rect: &Rect) -> Vec<String> {
        let resistors = &self.devices.resistors;
        let contacts = self.contacts(resistors, net, rect);
        let mut eps: Vec<String> = contacts
            .iter()
            .map(|(dev, term)| format!("{dev}.{term}"))
            .collect();
        for (dev, body_rect) in &self.devices.passive_units {
            if let Some(r) = resistors.get(dev)
                && shares_edge_or_overlaps(body_rect, rect)
            {
                if r.a == net && r.b != net {
                    eps.push(format!("{dev}.a"));
                } else if r.b == net && r.a != net {
                    eps.push(format!("{dev}.b"));
                } else if r.a == net && r.b == net {
                    if !contacts.iter().any(|(contacted, _)| contacted == dev) {
                        eps.push(format!("{dev}.a"));
                        eps.push(format!("{dev}.b"));
                    }
                } else {
                    eps.push(format!("{dev}:internal:{net}"));
                }
            }
        }
        if eps.is_empty() {
            for (dev, r) in resistors {
                if r.a == net {
                    eps.push(format!("{dev}.a"));
                }
                if r.b == net {
                    eps.push(format!("{dev}.b"));
                }
            }
        }
        if eps.is_empty() {
            eps.push(unnamed(DeviceTerminalKind::ResistorHead, owner, net));
        }
        eps
    }

    /// The capacitors' plates at `rect`, their top ones where `kind` is:
    /// by the top plates that it meets; else by the rows' contacts; else
    /// every capacitor's plate of the kind on the net; else a name of the
    /// plate's row.
    fn capacitor_plate(
        &self,
        kind: DeviceTerminalKind,
        owner: &ShapeOwner,
        net: &str,
        rect: &Rect,
    ) -> Vec<String> {
        let capacitors = &self.devices.capacitors;
        let is_top = matches!(kind, DeviceTerminalKind::CapacitorTopPlate);
        let mut eps: Vec<String> = Vec::new();
        for (dev, plate_rect) in &self.devices.passive_units {
            if let Some(c) = capacitors.get(dev)
                && plate_rect.overlaps(rect)
            {
                if is_top && c.a == net {
                    eps.push(format!("{dev}.a"));
                } else if !is_top && c.b == net {
                    eps.push(format!("{dev}.b"));
                } else if c.a == net {
                    eps.push(format!("{dev}.a"));
                } else if c.b == net {
                    eps.push(format!("{dev}.b"));
                }
            }
        }
        if eps.is_empty() {
            eps.extend(
                self.contacts(capacitors, net, rect)
                    .iter()
                    .map(|(dev, term)| format!("{dev}.{term}")),
            );
        }
        if eps.is_empty() {
            for (dev, c) in capacitors {
                if is_top && c.a == net {
                    eps.push(format!("{dev}.a"));
                } else if !is_top && c.b == net {
                    eps.push(format!("{dev}.b"));
                }
            }
        }
        if eps.is_empty() {
            eps.push(unnamed(kind, owner, net));
        }
        eps
    }

    /// The ends of the diodes that the tap's row declares, each the end
    /// that its contacts in the row aren't on; none of another row's tap.
    fn tap(&self, owner: &ShapeOwner, net: &str) -> Vec<String> {
        let mut eps: Vec<String> = Vec::new();
        if owner.is_fallback {
            return eps;
        }
        let Some(row_diodes) = self.devices.diode_rows.get(&owner.name) else {
            return eps;
        };
        for dev in row_diodes {
            let Some(d) = self.devices.diodes.get(dev) else {
                continue;
            };
            let inner_term = self
                .devices
                .placed_contacts
                .iter()
                .find(|(r, cd, _, _, _)| r == &owner.name && cd == dev)
                .map(|(_, _, t, _, _)| t.as_str());
            match inner_term {
                Some("a") if d.c == net => eps.push(format!("{dev}.c")),
                Some("c") if d.a == net => eps.push(format!("{dev}.a")),
                _ => eps.extend(diode_ends(dev, d, net)),
            }
        }
        eps
    }
}

/// The ends of the diode `dev` that are on `net`.
fn diode_ends(dev: &str, d: &PdkDiode, net: &str) -> Vec<String> {
    let mut ends = Vec::new();
    if d.a == net {
        ends.push(format!("{dev}.a"));
    }
    if d.c == net {
        ends.push(format!("{dev}.c"));
    }
    ends
}

/// The name of a terminal of `kind` that no device is found for, by its row
/// and its net.
fn unnamed(kind: DeviceTerminalKind, owner: &ShapeOwner, net: &str) -> String {
    let owner = if owner.name.is_empty() {
        "unowned"
    } else {
        &owner.name
    };
    format!("{}:{owner}:{net}", kind.as_str())
}

/// The logical endpoints of each of `shapes` that is a device's terminal, by
/// its index, each terminal's sorted, each once. The groups that are no
/// device's (taps, dummy gates, dummy diffusions) are identified together, so
/// that touching subdivisions of one physical tap or guard ring receive one
/// shared logical endpoint.
pub(super) fn terminal_endpoints(
    tech: &tech::Tech,
    matcher: &DeviceTerminalMatcher,
    shapes: &[OwnShape],
    devices: &TerminalEndpointContext<'_>,
    owner_for: impl Fn(usize) -> ShapeOwner,
) -> HashMap<usize, Vec<String>> {
    let terminals = Terminals::of(devices, &super::native_shapes::spacing_shapes(shapes));
    let mut endpoints: HashMap<usize, Vec<String>> = HashMap::new();
    let mut taps: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_gates: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    let mut dummy_diffs: Vec<(usize, String, bool, String, Rect)> = Vec::new();
    for (idx, layer, net, rect, _) in shapes {
        if net.is_empty() || tech.is_cut(layer) || !tech.is_conductor(layer) {
            continue;
        }
        let Some(kind) = matcher.terminal_kind(layer, rect) else {
            continue;
        };
        let owner = owner_for(*idx);
        // A terminal's endpoints, and the group that it is of where it has
        // none.
        let (mut eps, group) = match kind {
            DeviceTerminalKind::Gate => (terminals.gate(net, rect), Some(&mut dummy_gates)),
            DeviceTerminalKind::Diff => (
                terminals.diffusion(&owner, net, rect),
                Some(&mut dummy_diffs),
            ),
            DeviceTerminalKind::Tap => (terminals.tap(&owner, net), Some(&mut taps)),
            DeviceTerminalKind::ResistorHead => (terminals.resistor_head(&owner, net, rect), None),
            DeviceTerminalKind::CapacitorTopPlate | DeviceTerminalKind::CapacitorBottomPlate => {
                (terminals.capacitor_plate(kind, &owner, net, rect), None)
            }
        };
        if !eps.is_empty() {
            eps.sort();
            eps.dedup();
            endpoints.insert(*idx, eps);
        } else if let Some(group) = group {
            group.push((*idx, owner.name, owner.is_fallback, net.clone(), *rect));
        }
    }
    for (prefix, group) in [
        ("tap", &taps),
        ("dummy:gate", &dummy_gates),
        ("dummy:diff", &dummy_diffs),
    ] {
        for (idx, ep) in assign_connected_physical_endpoints(prefix, group) {
            endpoints.insert(idx, vec![ep]);
        }
    }
    endpoints
}
