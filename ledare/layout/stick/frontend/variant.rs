// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `Variant`: a stick diagram in one variant that passes every check,
//! which the lowering reads (proposals/done/stick.md, "The functions";
//! proposals/done/stick_blocks.md, "Scope").
//!
//! It holds the entries that exist in the variant and nothing else. Each
//! thing that exists has an [`Id`], its index in [`Variant::things`], and
//! every reference is to the one definition that exists. Each formula is its
//! value, and a keyword that is `None` or left out is its default. A thing
//! keeps its label and its place in the text, from which the lowering names
//! what it draws and reports at the diagram's places.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use formulas::EdgePin;

use crate::document::Span;
pub use crate::document::{LineCoord, PartEnd, PinEntry, PinFilter, PinFilterKind};

/// A thing of a variant: its index in [`Variant::things`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(pub u32);

impl Id {
    /// Its index in [`Variant::things`].
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A stick diagram in a variant that passes every check.
#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    /// Every thing that exists, by its [`Id`]: rows, passive rows, rails,
    /// tracks, columns, wires, vias, frames, labelled straps, and labelled
    /// mirrors.
    pub things: Vec<Thing>,
    /// Optional explicit physical interface (`interface = interface(...)`).
    pub interface: Option<Interface>,
    /// The frames, left to right.
    pub frames: Vec<Id>,
    /// `align`: the edge at which the frames' rows stand level, if any.
    pub align: Option<Edge>,
    /// The straps that join things of two frames.
    pub straps: Vec<Strap>,
    /// Every statement but the symmetry statements and the `require`s, which
    /// hold.
    pub statements: Vec<Statement>,
    /// The points that no symmetry statement gives an image, though one
    /// compares them, and the free ends that the statements pair but none
    /// places, in the order of the text (stick_format.md, "The symmetry statements and
    /// their listed points").
    pub unpaired: Vec<Unpaired>,
    /// The pairs that the written order binds, which the lowering keeps
    /// (stick_format.md, "What the order binds"), as `resolve` judges them,
    /// frame by frame in the order of `columns` and of `rows`: the checks
    /// of `left_of` and `above` read the same rule, and the expansion
    /// states each as the graph's orders.
    pub bound: Vec<Bound>,
    /// Of the block's own layout, each subcell of the diagram's call tree in
    /// the variant, those that the block's layout calls and those that they
    /// call, at every level, resolved in its own scope, in the order of the
    /// text; a subcell's layout has none of its own here. A subcell whose
    /// call a `when` drops isn't drawn there, nor are those that it calls,
    /// and they aren't here.
    pub subcells: Vec<Subcell>,
    /// Of a subcell's layout, its part, which the centroid guard holds its
    /// share of each matched group to; None of the block's own layout.
    pub part: Option<crate::parts::Part>,
    /// The parts of the subcells that its rows of cells call, the level
    /// below its own, sorted by name, whose subtrees the centroid guard
    /// counts in those rows: of the whole file, those of its call tree; of
    /// a derived source, those that its scope gives.
    pub callees: Vec<crate::parts::Part>,
}

/// A subcell of the diagram in the variant: its layout resolved in its own
/// scope, its labels and formulas its own, and checked against the block's
/// circuit, with its part's ports as the ports, its level, and its part, a
/// cut of the block's circuit (stick_format.md, "Subcells").
#[derive(Clone, Debug, PartialEq)]
pub struct Subcell {
    /// Its name, its `def`'s.
    pub name: String,
    /// Its layout, of its own things.
    pub variant: Variant,
    /// Its level: 1 where the block's own layout calls it, k + 1 where a
    /// subcell of level k does.
    pub level: usize,
    /// Its part.
    pub part: crate::parts::Part,
}

impl Variant {
    /// The part of the subcell `name` that a row of cells of this layout
    /// calls: among its `callees`, or, of the whole file's block, its
    /// `subcells`.
    pub fn callee(&self, name: &str) -> Option<&crate::parts::Part> {
        (self.callees.iter())
            .chain(self.subcells.iter().map(|s| &s.part))
            .find(|p| p.name == name)
    }

    /// The nets of the pins that this layout makes, each once, sorted: those
    /// that a wire, a column, a rail or a strap pins, and the ports that a
    /// `pass_through` passes, its rows' cells' pins; a subcell's exports,
    /// which the row of cells that calls it takes as its contacts.
    pub fn exports(&self) -> Vec<String> {
        let mut nets: Vec<String> = self
            .things
            .iter()
            .filter_map(|thing| match &thing.def {
                Def::Wire(Wire {
                    net, pin: Some(_), ..
                })
                | Def::Rail(Rail {
                    net, pin: Some(_), ..
                })
                | Def::Column(Column {
                    net, pin: Some(_), ..
                }) => Some(net.clone()),
                _ => None,
            })
            .collect();
        for statement in &self.statements {
            if let StatementKind::PassThrough { ports, .. } = &statement.kind {
                nets.extend(ports.iter().cloned());
            }
        }
        // A strap that is a pin, of the layout's or of a frame's.
        let frames = self.things.iter().filter_map(|thing| match &thing.def {
            Def::Frame(frame) => Some(&frame.straps),
            _ => None,
        });
        for straps in std::iter::once(&self.straps).chain(frames) {
            nets.extend(
                straps
                    .iter()
                    .filter(|s| s.pin.is_some())
                    .map(|s| s.net.clone()),
            );
        }
        if let Some(iface) = &self.interface {
            nets.extend(iface.ports.iter().map(|p| p.name.clone()));
        }
        nets.sort();
        nets.dedup();
        nets
    }

    /// The resolved strap referenced by a `Def::Strap` `Id`.
    pub fn strap_of(&self, id: Id) -> &Strap {
        match &self.thing(id).def {
            Def::Strap(r) => match r.frame {
                Some(f) => &self.frame(self.frames[f]).straps[r.index],
                None => &self.straps[r.index],
            },
            other => panic!("{id:?} is a {}, not a strap", other.word()),
        }
    }

    /// The resolved `(frame_index, Symmetry)` referenced by a `Def::Mirror` `Id`.
    pub fn mirror_of(&self, id: Id) -> (usize, &Symmetry) {
        match &self.thing(id).def {
            Def::Mirror(r) => (r.frame, &self.frame(self.frames[r.frame]).symmetry[r.index]),
            other => panic!("{id:?} is a {}, not a mirror", other.word()),
        }
    }

    /// The net carried by a conductor thing (`Wire`, `Column`, `Rail`, `Strap`),
    /// or `None` for other things.
    pub fn conductor_net(&self, id: Id) -> Option<&str> {
        match &self.thing(id).def {
            Def::Wire(w) => Some(&w.net),
            Def::Column(c) => Some(&c.net),
            Def::Rail(r) => Some(&r.net),
            Def::Strap(_) => Some(&self.strap_of(id).net),
            _ => None,
        }
    }

    /// Every leaf `AccessExpr` in `self.interface` that directly selects
    /// conductor `id` (unwrapping `AccessExpr::Union` recursively, across both
    /// single-site and named-site ports).
    pub fn interface_access_for(&self, id: Id) -> Vec<&AccessExpr> {
        fn collect<'a>(expr: &'a AccessExpr, target: Id, out: &mut Vec<&'a AccessExpr>) {
            match expr {
                AccessExpr::Run { id, .. }
                | AccessExpr::EdgePart { run: id, .. }
                | AccessExpr::RunAtEnd { run: id, .. }
                | AccessExpr::BetweenJoins { run: id, .. }
                    if *id == target =>
                {
                    out.push(expr);
                }
                AccessExpr::Union { items, .. } => {
                    for item in items {
                        collect(item, target, out);
                    }
                }
                _ => {}
            }
        }
        let Some(iface) = &self.interface else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for port in &iface.ports {
            match &port.body {
                PortBody::Single(expr) => collect(expr, id, &mut out),
                PortBody::Sites { sites, .. } => {
                    for site in sites {
                        collect(&site.access, id, &mut out);
                    }
                }
                PortBody::Forward { .. } => {}
            }
        }
        out
    }

    /// Whether conductor `id` is referenced by any active port access expression
    /// in `self.interface`.
    pub fn is_interface_exported(&self, id: Id) -> bool {
        !self.interface_access_for(id).is_empty()
    }

    /// Whether `strap` (identified by its call `range`) is referenced by any
    /// active port access expression in `self.interface`.
    pub fn is_interface_strap_exported(&self, strap: &Strap) -> bool {
        let Some(id) = self.strap_id(strap) else {
            return false;
        };
        self.is_interface_exported(id)
    }

    /// The `Def::Strap` [`Id`] for `strap` if it was labelled, else `None`.
    pub fn strap_id(&self, strap: &Strap) -> Option<Id> {
        self.things.iter().enumerate().find_map(|(i, thing)| {
            if matches!(thing.def, Def::Strap(_)) && thing.range == strap.range {
                Some(Id(i as u32))
            } else {
                None
            }
        })
    }

    /// Descriptive name for a run (`Wire`, `Rail`, or `Strap`) in diagnostics,
    /// naming an unlabelled wire by its track.
    pub fn run_owner_name(&self, id: Id) -> String {
        let thing = self.thing(id);
        if let Some(label) = &thing.label {
            return format!("`{label}`");
        }
        match &thing.def {
            Def::Wire(w) => format!("a wire on {}", self.name(w.track)),
            _ => self.name(id),
        }
    }

    /// Returns `(owner_id, owner_description)` for the wire, rail, or strap
    /// that contains `via_id`.
    pub fn via_owner(&self, via_id: Id) -> (Option<Id>, String) {
        let v = self.via(via_id);
        if let Some(of) = v.of {
            return (Some(of), self.run_owner_name(of));
        }
        for strap in self
            .frames
            .iter()
            .flat_map(|&f| self.frame(f).straps.iter())
            .chain(&self.straps)
        {
            let has_via = strap
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, StrapJoin::Via(id) if *id == via_id));
            if has_via {
                return match self.strap_id(strap) {
                    Some(sid) => (Some(sid), self.name(sid)),
                    None => (None, format!("a strap on {:?}", strap.net)),
                };
            }
        }
        (None, "another run".to_string())
    }

    /// Returns `(owner_id, owner_description)` for the wire, rail, or strap
    /// that contains the labelled join at `def_range`.
    pub fn join_label_owner(&self, def_range: Span) -> Option<(Option<Id>, String)> {
        for (i, thing) in self.things.iter().enumerate() {
            let id = Id(i as u32);
            match &thing.def {
                Def::Wire(w) => {
                    let owns = w.joins.iter().flat_map(Item::joins).any(|j| match j {
                        Join::Contacts(c) => c.range == def_range,
                        Join::Gate(g) => g.range == def_range,
                        _ => false,
                    });
                    if owns {
                        return Some((Some(id), self.run_owner_name(id)));
                    }
                }
                Def::Rail(r) => {
                    let owns = r.joins.iter().any(|j| match j {
                        RailJoin::Contacts(c) => c.range == def_range,
                        RailJoin::Gate(g) => g.range == def_range,
                        _ => false,
                    });
                    if owns {
                        return Some((Some(id), self.name(id)));
                    }
                }
                _ => {}
            }
        }
        for strap in self
            .frames
            .iter()
            .flat_map(|&f| self.frame(f).straps.iter())
            .chain(&self.straps)
        {
            let owns = strap.joins.iter().flat_map(Item::joins).any(|j| match j {
                StrapJoin::Contacts(c) => c.range == def_range,
                StrapJoin::Gate(g) => g.range == def_range,
                StrapJoin::Rail(l) => l.range == def_range,
                _ => false,
            });
            if owns {
                return Some(match self.strap_id(strap) {
                    Some(sid) => (Some(sid), self.name(sid)),
                    None => (None, format!("a strap on {:?}", strap.net)),
                });
            }
        }
        None
    }

    /// Whether two `between_joins` endpoints on `run` name the same target
    /// (including column/via aliases, identical `contact_set`/`gate` selectors
    /// ignoring spans and filter entry order, and a join label paired with its
    /// matching `contact_set`, `gate`, or rail target).
    pub fn same_join_endpoint(&self, run: Id, a: &JoinEndpoint, b: &JoinEndpoint) -> bool {
        enum EndpointKey<'a> {
            Thing(Id),
            JoinRange(Span),
            Contacts(Of, &'a str, &'a [Part], Option<&'a PinFilter>),
            Gate(Of, &'a str, &'a [Part]),
        }

        fn canonical_thing(variant: &Variant, run_is_col: bool, id: Id) -> Id {
            match &variant.thing(id).def {
                Def::Via(v) if run_is_col => match v.of {
                    Some(owner) => match &variant.thing(owner).def {
                        Def::Wire(w) => w.track,
                        _ => owner,
                    },
                    None => id,
                },
                Def::Via(v) => v.column,
                _ => id,
            }
        }
        fn join_label_key(
            variant: &Variant,
            run: Id,
            run_is_col: bool,
            def_range: Span,
        ) -> EndpointKey<'_> {
            match &variant.thing(run).def {
                Def::Wire(w) => {
                    for join in w.joins.iter().flat_map(Item::joins) {
                        match join {
                            Join::Contacts(c) if c.range == def_range => {
                                return EndpointKey::Contacts(
                                    c.of,
                                    c.net.as_str(),
                                    &c.parts,
                                    c.pins.as_ref(),
                                );
                            }
                            Join::Gate(g) if g.range == def_range => {
                                return EndpointKey::Gate(g.of, g.net.as_str(), &g.parts);
                            }
                            _ => {}
                        }
                    }
                }
                Def::Rail(r) => {
                    for join in &r.joins {
                        match join {
                            RailJoin::Contacts(c) if c.range == def_range => {
                                return EndpointKey::Contacts(
                                    c.of,
                                    c.net.as_str(),
                                    &c.parts,
                                    c.pins.as_ref(),
                                );
                            }
                            RailJoin::Gate(g) if g.range == def_range => {
                                return EndpointKey::Gate(g.of, g.net.as_str(), &g.parts);
                            }
                            _ => {}
                        }
                    }
                }
                Def::Strap(_) => {
                    let strap = variant.strap_of(run);
                    for join in strap.joins.iter().flat_map(Item::joins) {
                        match join {
                            StrapJoin::Contacts(c) if c.range == def_range => {
                                return EndpointKey::Contacts(
                                    c.of,
                                    c.net.as_str(),
                                    &c.parts,
                                    c.pins.as_ref(),
                                );
                            }
                            StrapJoin::Gate(g) if g.range == def_range => {
                                return EndpointKey::Gate(g.of, g.net.as_str(), &g.parts);
                            }
                            StrapJoin::Rail(l) if l.range == def_range => {
                                return EndpointKey::Thing(canonical_thing(
                                    variant, run_is_col, l.rail,
                                ));
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            EndpointKey::JoinRange(def_range)
        }
        fn key_of<'a>(
            variant: &'a Variant,
            run: Id,
            run_is_col: bool,
            ep: &'a JoinEndpoint,
        ) -> EndpointKey<'a> {
            match ep {
                JoinEndpoint::Thing(id, _) => {
                    EndpointKey::Thing(canonical_thing(variant, run_is_col, *id))
                }
                JoinEndpoint::JoinLabel { def_range, .. } => {
                    join_label_key(variant, run, run_is_col, *def_range)
                }
                JoinEndpoint::ContactSet(cs) => {
                    EndpointKey::Contacts(cs.of, cs.net.as_str(), &cs.parts, cs.pins.as_ref())
                }
                JoinEndpoint::Gate { of, net, parts, .. } => {
                    EndpointKey::Gate(*of, net.as_str(), parts)
                }
            }
        }
        let run_is_col = matches!(self.thing(run).def, Def::Column(_));
        let same_parts = |pa: &[Part], pb: &[Part]| -> bool {
            match (
                crate::symmetry::eval_part_slice(pa),
                crate::symmetry::eval_part_slice(pb),
            ) {
                (Some(sa), Some(sb)) => sa == sb,
                _ => {
                    pa.len() == pb.len()
                        && pa.iter().zip(pb).all(|(x, y)| x.end == y.end && x.n == y.n)
                }
            }
        };
        let same_pins = |fa: Option<&PinFilter>, fb: Option<&PinFilter>| -> bool {
            match (fa, fb) {
                (None, None) => true,
                (Some(x), Some(y)) => {
                    if x.kind != y.kind {
                        return false;
                    }
                    let xp: BTreeSet<(&str, &str, Option<&str>)> = x
                        .pins
                        .iter()
                        .map(|p| {
                            (
                                p.device.as_str(),
                                p.terminal.as_str(),
                                p.site.as_ref().map(|s| s.value.as_str()),
                            )
                        })
                        .collect();
                    let yp: BTreeSet<(&str, &str, Option<&str>)> = y
                        .pins
                        .iter()
                        .map(|p| {
                            (
                                p.device.as_str(),
                                p.terminal.as_str(),
                                p.site.as_ref().map(|s| s.value.as_str()),
                            )
                        })
                        .collect();
                    let xs: BTreeSet<&str> = x.sites.iter().map(|s| s.value.as_str()).collect();
                    let ys: BTreeSet<&str> = y.sites.iter().map(|s| s.value.as_str()).collect();
                    xp == yp && xs == ys
                }
                _ => false,
            }
        };

        match (
            key_of(self, run, run_is_col, a),
            key_of(self, run, run_is_col, b),
        ) {
            (EndpointKey::Thing(x), EndpointKey::Thing(y)) => x == y,
            (EndpointKey::JoinRange(x), EndpointKey::JoinRange(y)) => x == y,
            (EndpointKey::Contacts(oa, na, pa, fa), EndpointKey::Contacts(ob, nb, pb, fb)) => {
                oa == ob && na == nb && same_parts(pa, pb) && same_pins(fa, fb)
            }
            (EndpointKey::Gate(oa, na, pa), EndpointKey::Gate(ob, nb, pb)) => {
                oa == ob && na == nb && same_parts(pa, pb)
            }
            _ => false,
        }
    }

    /// Whether `run_id` (a wire, rail, or labelled strap) directly lists a via
    /// on `col_id`.
    pub fn run_lists_column(&self, run_id: Id, col_id: Id) -> bool {
        match &self.thing(run_id).def {
            Def::Wire(w) => w
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, Join::Via(v) if self.via(*v).column == col_id)),
            Def::Rail(r) => r
                .joins
                .iter()
                .any(|j| matches!(j, RailJoin::Via(v) if self.via(*v).column == col_id)),
            Def::Strap(_) => self
                .strap_of(run_id)
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, StrapJoin::Via(v) if self.via(*v).column == col_id)),
            _ => false,
        }
    }

    /// Whether labelled strap `strap_id` directly owns `via_id`.
    pub fn strap_owns_via(&self, strap_id: Id, via_id: Id) -> bool {
        matches!(self.thing(strap_id).def, Def::Strap(_))
            && self
                .strap_of(strap_id)
                .joins
                .iter()
                .flat_map(Item::joins)
                .any(|j| matches!(j, StrapJoin::Via(v) if *v == via_id))
    }

    /// The thing `id`.
    pub fn thing(&self, id: Id) -> &Thing {
        &self.things[id.index()]
    }

    /// What a diagnostic or a report calls the thing `id`: its label, or its
    /// word where it has none.
    pub fn name(&self, id: Id) -> String {
        let thing = self.thing(id);
        match &thing.label {
            Some(label) => format!("`{label}`"),
            None => format!("a {}", thing.def.word()),
        }
    }

    /// The frame `id`.
    pub fn frame(&self, id: Id) -> &Frame {
        match &self.thing(id).def {
            Def::Frame(frame) => frame,
            other => panic!("{id:?} is a {}, not a frame", other.word()),
        }
    }

    /// The column `id`.
    pub fn column(&self, id: Id) -> &Column {
        match &self.thing(id).def {
            Def::Column(column) => column,
            other => panic!("{id:?} is a {}, not a column", other.word()),
        }
    }

    /// The via `id`.
    pub fn via(&self, id: Id) -> &Via {
        match &self.thing(id).def {
            Def::Via(via) => via,
            other => panic!("{id:?} is a {}, not a via", other.word()),
        }
    }

    /// The wire `id`.
    pub fn wire(&self, id: Id) -> &Wire {
        match &self.thing(id).def {
            Def::Wire(wire) => wire,
            other => panic!("{id:?} is a {}, not a wire", other.word()),
        }
    }

    /// The track `id`.
    pub fn track(&self, id: Id) -> &Track {
        match &self.thing(id).def {
            Def::Track(track) => track,
            other => panic!("{id:?} is a {}, not a track", other.word()),
        }
    }

    /// The rail `id`.
    pub fn rail(&self, id: Id) -> &Rail {
        match &self.thing(id).def {
            Def::Rail(rail) => rail,
            other => panic!("{id:?} is a {}, not a rail", other.word()),
        }
    }

    /// The single-row placement-time axis sources declared by frame `frame`'s
    /// whole-frame `mirror_y` statements (without `within`), and whether any
    /// statement pairs two distinct passive rows (`a != b`).
    ///
    /// Reads each statement's judged line pairs when populated, and falls back
    /// to pairing non-track bands in `frame.rows` in reverse order before
    /// symmetry judgement has filled `judged.lines`.
    pub fn frame_axis_anchors(&self, frame: Id) -> (Vec<Id>, bool) {
        let whole_y: Vec<_> = self
            .frame(frame)
            .symmetry
            .iter()
            .filter(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none())
            .collect();
        let bodies: BTreeSet<Id> = self
            .frame(frame)
            .rows
            .iter()
            .filter_map(|&id| match &self.thing(id).def {
                Def::Resistors(row) => Some(row.body),
                Def::Diodes(row) => Some(row.body),
                _ => None,
            })
            .collect();
        let mut single_rows: Vec<Id> = Vec::new();
        let mut has_paired_passives = false;
        let is_passive = |id: Id| {
            matches!(
                self.thing(id).def,
                Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Resistors(_)
            )
        };
        let push = |rows: &mut Vec<Id>, id: Id| {
            if !rows.contains(&id) {
                rows.push(id);
            }
        };
        let fallback_bands: Vec<Id> = self
            .frame(frame)
            .rows
            .iter()
            .copied()
            .filter(|&id| !matches!(self.thing(id).def, Def::Track(_)))
            .collect();
        for s in &whole_y {
            let pairs: Vec<(Id, Id)> = if !s.judged.lines.is_empty() {
                s.judged.lines.clone()
            } else {
                let n = fallback_bands.len();
                (0..n)
                    .filter(|&i| i <= n - 1 - i)
                    .map(|i| (fallback_bands[i], fallback_bands[n - 1 - i]))
                    .collect()
            };
            for (a, b) in pairs {
                if a == b {
                    if (!bodies.contains(&a) && matches!(self.thing(a).def, Def::Rail(_)))
                        || matches!(
                            self.thing(a).def,
                            Def::Capacitors(_) | Def::CapacitorUnits(_)
                        )
                    {
                        push(&mut single_rows, a);
                    }
                } else if is_passive(a) && is_passive(b) {
                    has_paired_passives = true;
                }
            }
            if let Some(cells_row) = s.axis_cells {
                push(&mut single_rows, cells_row);
            }
        }
        (single_rows, has_paired_passives)
    }

    /// Groups of rails in different frames whose middles frame alignment holds
    /// at one height: from `align_axes(...)` statements (including `Frame`
    /// items whose whole-frame `mirror_y` axis anchor is a rail), and—when
    /// `layout(align = ...)` is unset and `align_axes` does not already cover
    /// every frame—from inter-frame rail straps (`self.straps`).
    pub fn aligned_rail_groups(&self) -> Vec<AlignedRails> {
        let n = self.frames.len();
        if n < 2 {
            return Vec::new();
        }
        let axis_statements: Vec<&[Id]> = self
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::AlignAxes { items } => Some(items.as_slice()),
                _ => None,
            })
            .collect();
        let line_statements: Vec<&[LineExpr]> = self
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                StatementKind::AlignLines { lines } => Some(lines.as_slice()),
                _ => None,
            })
            .collect();
        let strap_groups = || -> Vec<BTreeMap<usize, Id>> {
            let mut raw: Vec<BTreeSet<Id>> = Vec::new();
            for strap in &self.straps {
                let rails: BTreeSet<Id> = strap
                    .joins
                    .iter()
                    .flat_map(Item::joins)
                    .filter_map(|join| match join {
                        StrapJoin::Rail(Landing { rail, .. }) => Some(*rail),
                        _ => None,
                    })
                    .collect();
                if rails.len() < 2 {
                    continue;
                }
                let (meeting, apart): (Vec<_>, Vec<_>) =
                    raw.into_iter().partition(|g| !g.is_disjoint(&rails));
                let mut merged = rails;
                for g in meeting {
                    merged.extend(g);
                }
                raw = apart;
                raw.push(merged);
            }
            raw.into_iter()
                .filter_map(|group| {
                    let mut by_frame: BTreeMap<usize, Id> = BTreeMap::new();
                    for id in group {
                        let f = self.thing(id).frame?;
                        if by_frame.insert(f, id).is_some() {
                            return None;
                        }
                    }
                    (by_frame.len() >= 2).then_some(by_frame)
                })
                .collect()
        };
        if axis_statements.is_empty() && !line_statements.is_empty() {
            // Merge connected `align_lines(...)` groups across ALL frame anchors
            // (including non-rail anchors such as `midline(g3, g4)`, `axis(...)`,
            // and `landmark_of(...)`) before projecting rail members, and
            // combine partial `align_lines` with inter-frame rail straps.
            #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
            struct ContactSetFilterKey {
                kind: u8,
                pins: Vec<(String, String, Option<String>)>,
                sites: Vec<String>,
            }
            #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
            enum AlignSourceKey {
                Rail(Id),
                Site(String, String, String),
                ContactSet(
                    Id,
                    Option<Half>,
                    String,
                    Option<ContactSetFilterKey>,
                    Vec<(u8, i64)>,
                ),
            }
            #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
            enum AlignAnchorKey {
                Rail(Id),
                AxisRow(Id),
                LandmarkOfInstance(String, String),
                Site(String, String, String),
                ContactSet(
                    Id,
                    Option<Half>,
                    String,
                    Option<ContactSetFilterKey>,
                    Vec<(u8, i64)>,
                ),
                Midpoint(AlignSourceKey, AlignSourceKey),
            }
            let instance_frame = |inst: &str| -> Option<usize> {
                let mut found = None;
                for thing in &self.things {
                    if let Def::Cells(cells) = &thing.def
                        && cells.subcell.is_none()
                        && cells.pattern.half(None).iter().any(|name| *name == inst)
                        && let Some(frame) = thing.frame
                        && found.replace(frame).is_some()
                    {
                        return None;
                    }
                }
                found
            };
            let source_frame_and_key = |src: &MidlineSource| -> Option<(usize, AlignSourceKey)> {
                match src {
                    MidlineSource::Conductor(id, _) => match &self.thing(*id).def {
                        Def::Rail(_) => Some((self.thing(*id).frame?, AlignSourceKey::Rail(*id))),
                        _ => None,
                    },
                    MidlineSource::Site { pin, .. } => Some((
                        instance_frame(&pin.device)?,
                        AlignSourceKey::Site(
                            pin.device.clone(),
                            pin.terminal.clone(),
                            pin.site
                                .as_ref()
                                .map(|s| s.value.clone())
                                .unwrap_or_default(),
                        ),
                    )),
                    MidlineSource::ContactSet(set) => {
                        let thing = self.thing(set.of.band);
                        if !matches!(thing.def, Def::Cells(_)) {
                            return None;
                        }
                        let filter_key = set.pins.as_ref().map(|f| ContactSetFilterKey {
                            kind: match f.kind {
                                PinFilterKind::Only => 0,
                                PinFilterKind::Without => 1,
                                PinFilterKind::OnlySites => 2,
                                PinFilterKind::WithoutSites => 3,
                            },
                            pins: f
                                .sorted_triples()
                                .into_iter()
                                .map(|(d, t, s)| {
                                    (d.to_string(), t.to_string(), s.map(str::to_string))
                                })
                                .collect(),
                            sites: f
                                .sorted_sites()
                                .into_iter()
                                .map(|s| s.value.clone())
                                .collect(),
                        });
                        let parts_key: Vec<(u8, i64)> = set
                            .parts
                            .iter()
                            .map(|p| {
                                (
                                    match p.end {
                                        PartEnd::Inner => 0,
                                        PartEnd::Outer => 1,
                                    },
                                    p.n,
                                )
                            })
                            .collect();
                        Some((
                            thing.frame?,
                            AlignSourceKey::ContactSet(
                                set.of.band,
                                set.of.half,
                                set.net.clone(),
                                filter_key,
                                parts_key,
                            ),
                        ))
                    }
                }
            };
            let single_anchor = |key: AlignSourceKey| -> AlignAnchorKey {
                match key {
                    AlignSourceKey::Rail(id) => AlignAnchorKey::Rail(id),
                    AlignSourceKey::Site(d, t, s) => AlignAnchorKey::Site(d, t, s),
                    AlignSourceKey::ContactSet(b, h, n, f, p) => {
                        AlignAnchorKey::ContactSet(b, h, n, f, p)
                    }
                }
            };
            let resolve_anchor = |start: &LineExpr| -> Option<(usize, AlignAnchorKey)> {
                let mut cur = start;
                let mut seen: BTreeSet<&str> = BTreeSet::new();
                while let LineExpr::Landmark { name, .. } = cur {
                    if !seen.insert(name.as_str()) {
                        return None;
                    }
                    let iface = self.interface.as_ref()?;
                    cur = &iface.landmarks.iter().find(|l| l.name == *name)?.line;
                }
                match cur {
                    LineExpr::Midline {
                        first,
                        second: None,
                        ..
                    } => {
                        let (f, key) = source_frame_and_key(first)?;
                        Some((f, single_anchor(key)))
                    }
                    LineExpr::Midline {
                        first,
                        second: Some(second),
                        ..
                    } => {
                        let (fa, ka) = source_frame_and_key(first)?;
                        let (fb, kb) = source_frame_and_key(second)?;
                        if fa != fb {
                            return None;
                        }
                        let anchor = if ka == kb {
                            single_anchor(ka)
                        } else if ka < kb {
                            AlignAnchorKey::Midpoint(ka, kb)
                        } else {
                            AlignAnchorKey::Midpoint(kb, ka)
                        };
                        Some((fa, anchor))
                    }
                    LineExpr::Axis { mirror, .. } => {
                        let (f, sym) = self.mirror_of(*mirror);
                        if sym.kind != SymmetryKind::MirrorY || sym.within.is_some() {
                            return None;
                        }
                        let (single_rows, _) = self.frame_axis_anchors(self.frames[f]);
                        let [only] = single_rows.as_slice() else {
                            return None;
                        };
                        let anchor = if matches!(self.thing(*only).def, Def::Rail(_)) {
                            AlignAnchorKey::Rail(*only)
                        } else {
                            AlignAnchorKey::AxisRow(*only)
                        };
                        Some((f, anchor))
                    }
                    LineExpr::LandmarkOf { target, name, .. } => match target {
                        LandmarkTarget::Instance(inst, _) => Some((
                            instance_frame(inst)?,
                            AlignAnchorKey::LandmarkOfInstance(inst.clone(), name.clone()),
                        )),
                        LandmarkTarget::Row(row_id, _) => {
                            let thing = self.thing(*row_id);
                            let Def::Cells(cells) = &thing.def else {
                                return None;
                            };
                            let inst = if let Some(subcell) = &cells.subcell {
                                subcell.clone()
                            } else {
                                let placed = cells.pattern.half(None);
                                match placed.as_slice() {
                                    [only] => (*only).to_string(),
                                    _ => return None,
                                }
                            };
                            Some((
                                thing.frame?,
                                AlignAnchorKey::LandmarkOfInstance(inst, name.clone()),
                            ))
                        }
                    },
                    LineExpr::Landmark { .. } => None,
                }
            };
            let mut groups: Vec<BTreeMap<usize, AlignAnchorKey>> = Vec::new();
            for lines in &line_statements {
                let mut own: BTreeMap<usize, AlignAnchorKey> = BTreeMap::new();
                for line in *lines {
                    let Some((f, anchor)) = resolve_anchor(line) else {
                        return Vec::new();
                    };
                    if own.insert(f, anchor).is_some() {
                        return Vec::new();
                    }
                }
                if own.len() < 2 {
                    continue;
                }
                let (meeting, apart): (Vec<_>, Vec<_>) = groups
                    .into_iter()
                    .partition(|g| own.keys().any(|f| g.contains_key(f)));
                let mut merged = BTreeMap::new();
                for g in meeting {
                    merged.extend(g);
                }
                for (f, anchor) in own {
                    if let Some(earlier) = merged.get(&f)
                        && *earlier != anchor
                    {
                        return Vec::new();
                    }
                    merged.insert(f, anchor);
                }
                groups = apart;
                groups.push(merged);
            }
            if groups.len() != 1 {
                return Vec::new();
            }
            let line_group = groups.into_iter().next().expect("one align_lines group");
            if line_group.len() == n || self.align.is_some() {
                if line_group.len() == n && self.align.is_some() {
                    return Vec::new();
                }
                let rails: Vec<Id> = line_group
                    .into_values()
                    .filter_map(|a| match a {
                        AlignAnchorKey::Rail(id) => Some(id),
                        _ => None,
                    })
                    .collect();
                return if rails.len() >= 2 {
                    vec![AlignedRails {
                        rails,
                        by: AlignedBy::AlignLines,
                    }]
                } else {
                    Vec::new()
                };
            }
            // Partial `align_lines` without `layout(align = ...)`: combine with
            // inter-frame rail straps via frame + anchor union-find.
            let mut frame_uf: Vec<usize> = (0..n).collect();
            let find_frame = |uf: &mut [usize], mut x: usize| -> usize {
                while uf[x] != x {
                    uf[x] = uf[uf[x]];
                    x = uf[x];
                }
                x
            };
            let mut anchor_uf: BTreeMap<AlignAnchorKey, AlignAnchorKey> = BTreeMap::new();
            let find_anchor = |uf: &BTreeMap<AlignAnchorKey, AlignAnchorKey>,
                               mut x: AlignAnchorKey|
             -> AlignAnchorKey {
                while let Some(p) = uf.get(&x) {
                    if *p == x {
                        break;
                    }
                    x = p.clone();
                }
                x
            };
            let mut anchor_sources: BTreeMap<AlignAnchorKey, (bool, bool)> = BTreeMap::new();
            let mut all_anchors: BTreeMap<AlignAnchorKey, usize> = BTreeMap::new();
            let mut add_edge =
                |u: usize, v: usize, bu: AlignAnchorKey, bv: AlignAnchorKey, from_line: bool| {
                    let ru = find_frame(&mut frame_uf, u);
                    let rv = find_frame(&mut frame_uf, v);
                    let rbu = find_anchor(&anchor_uf, bu.clone());
                    let rbv = find_anchor(&anchor_uf, bv.clone());
                    if ru == rv {
                        return;
                    }
                    frame_uf[rv] = ru;
                    all_anchors.insert(bu, u);
                    all_anchors.insert(bv, v);
                    let (au, su) = anchor_sources.get(&rbu).copied().unwrap_or((false, false));
                    let (av, sv) = anchor_sources.get(&rbv).copied().unwrap_or((false, false));
                    if rbu != rbv {
                        anchor_uf.insert(rbv, rbu.clone());
                    }
                    anchor_sources.insert(rbu, (au || av || from_line, su || sv || !from_line));
                };
            if let Some((&s_0, s_0_anchor)) = line_group.iter().next() {
                for (&f, anchor) in line_group.iter().skip(1) {
                    add_edge(s_0, f, s_0_anchor.clone(), anchor.clone(), true);
                }
            }
            for group in strap_groups() {
                if let Some((&g_0, &gb_0)) = group.iter().next() {
                    for (&f, &gb) in group.iter().skip(1) {
                        add_edge(
                            g_0,
                            f,
                            AlignAnchorKey::Rail(gb_0),
                            AlignAnchorKey::Rail(gb),
                            false,
                        );
                    }
                }
            }
            let mut by_root: BTreeMap<AlignAnchorKey, Vec<(usize, Id)>> = BTreeMap::new();
            for (anchor, frame_idx) in all_anchors {
                if let AlignAnchorKey::Rail(id) = anchor {
                    let root = find_anchor(&anchor_uf, AlignAnchorKey::Rail(id));
                    by_root.entry(root).or_default().push((frame_idx, id));
                }
            }
            let mut result: Vec<AlignedRails> = Vec::new();
            for (root, mut members) in by_root {
                if members.len() < 2 {
                    continue;
                }
                members.sort_by_key(|&(f, id)| (f, id));
                let (has_line, has_strap) =
                    anchor_sources.get(&root).copied().unwrap_or((false, false));
                let by = match (has_line, has_strap) {
                    (true, true) => AlignedBy::AlignLinesAndStrap,
                    (true, false) => AlignedBy::AlignLines,
                    (false, _) => AlignedBy::Strap,
                };
                result.push(AlignedRails {
                    rails: members.into_iter().map(|(_, id)| id).collect(),
                    by,
                });
            }
            result.sort_by_key(|g| g.rails.first().copied());
            return result;
        }

        if axis_statements.is_empty() {
            if self.align.is_some() {
                return Vec::new();
            }
            let groups = strap_groups();
            if groups.len() != 1 {
                return Vec::new();
            }
            let rails: Vec<Id> = groups[0]
                .values()
                .copied()
                .filter(|&id| matches!(self.thing(id).def, Def::Rail(_)))
                .collect();
            return if rails.len() >= 2 {
                vec![AlignedRails {
                    rails,
                    by: AlignedBy::Strap,
                }]
            } else {
                Vec::new()
            };
        }

        // Resolve `align_axes(...)` into one connected frame -> anchor map,
        // mirroring `declarations::align_axes`.
        let mut groups: Vec<BTreeMap<usize, Id>> = Vec::new();
        for items in axis_statements {
            let mut own: BTreeMap<usize, Id> = BTreeMap::new();
            for &item in items {
                let resolved = match &self.thing(item).def {
                    Def::Frame(_) => {
                        let f = self.frames.iter().position(|&id| id == item);
                        let has_whole_y = self
                            .frame(item)
                            .symmetry
                            .iter()
                            .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none());
                        let anchor = if has_whole_y {
                            let (single_rows, _) = self.frame_axis_anchors(item);
                            (single_rows.len() == 1).then(|| single_rows[0])
                        } else {
                            None
                        };
                        f.zip(anchor)
                    }
                    Def::Rail(_) => self.thing(item).frame.and_then(|f| {
                        let frame_id = self.frames[f];
                        let has_whole_y = self
                            .frame(frame_id)
                            .symmetry
                            .iter()
                            .any(|s| s.kind == SymmetryKind::MirrorY && s.within.is_none());
                        if has_whole_y {
                            let (single_rows, _) = self.frame_axis_anchors(frame_id);
                            if single_rows.as_slice() != [item] {
                                return None;
                            }
                        }
                        Some((f, item))
                    }),
                    _ => None,
                };
                let Some((f, anchor)) = resolved else {
                    return Vec::new();
                };
                if own.insert(f, anchor).is_some() {
                    return Vec::new();
                }
            }
            let (meeting, apart): (Vec<_>, Vec<_>) = groups
                .into_iter()
                .partition(|g| own.keys().any(|f| g.contains_key(f)));
            let mut merged = BTreeMap::new();
            for g in meeting {
                for (f, anchor) in g {
                    merged.insert(f, anchor);
                }
            }
            for (f, anchor) in own {
                if let Some(&earlier) = merged.get(&f)
                    && earlier != anchor
                {
                    return Vec::new();
                }
                merged.insert(f, anchor);
            }
            groups = apart;
            groups.push(merged);
        }
        if groups.len() != 1 {
            return Vec::new();
        }
        let axis_group = groups.into_iter().next().expect("one align_axes group");
        if axis_group.len() == n {
            if self.align.is_some() {
                return Vec::new();
            }
            let rails: Vec<Id> = axis_group
                .values()
                .copied()
                .filter(|&id| matches!(self.thing(id).def, Def::Rail(_)))
                .collect();
            return if rails.len() >= 2 {
                vec![AlignedRails {
                    rails,
                    by: AlignedBy::AlignAxes,
                }]
            } else {
                Vec::new()
            };
        }
        if self.align.is_some() {
            let rails: Vec<Id> = axis_group
                .values()
                .copied()
                .filter(|&id| matches!(self.thing(id).def, Def::Rail(_)))
                .collect();
            return if rails.len() >= 2 {
                vec![AlignedRails {
                    rails,
                    by: AlignedBy::AlignAxes,
                }]
            } else {
                Vec::new()
            };
        }

        // Partial `align_axes` without `layout(align = ...)`: combine with
        // inter-frame rail straps using the same frame + row union-find as
        // `declarations::align_axes`.
        let mut frame_uf: Vec<usize> = (0..n).collect();
        let find_frame = |uf: &mut [usize], mut x: usize| -> usize {
            while uf[x] != x {
                uf[x] = uf[uf[x]];
                x = uf[x];
            }
            x
        };
        let mut row_uf: BTreeMap<Id, Id> = BTreeMap::new();
        let find_row = |uf: &BTreeMap<Id, Id>, mut x: Id| -> Id {
            while let Some(&p) = uf.get(&x) {
                if p == x {
                    break;
                }
                x = p;
            }
            x
        };
        let mut row_sources: BTreeMap<Id, (bool, bool)> = BTreeMap::new();
        let mut all_anchors: BTreeMap<Id, usize> = BTreeMap::new();
        let mut add_edge = |u: usize, v: usize, bu: Id, bv: Id, from_axis: bool| {
            let ru = find_frame(&mut frame_uf, u);
            let rv = find_frame(&mut frame_uf, v);
            let rbu = find_row(&row_uf, bu);
            let rbv = find_row(&row_uf, bv);
            if ru == rv {
                // Either already aligned on the same row (redundant link) or an
                // overconstrained cycle on different rows (refused by declarations).
                return;
            }
            frame_uf[rv] = ru;
            all_anchors.insert(bu, u);
            all_anchors.insert(bv, v);
            let (au, su) = row_sources.get(&rbu).copied().unwrap_or((false, false));
            let (av, sv) = row_sources.get(&rbv).copied().unwrap_or((false, false));
            if rbu != rbv {
                row_uf.insert(rbv, rbu);
            }
            row_sources.insert(rbu, (au || av || from_axis, su || sv || !from_axis));
        };
        if let Some((&s_0, &s_0_band)) = axis_group.iter().next() {
            for (&f, &band) in axis_group.iter().skip(1) {
                add_edge(s_0, f, s_0_band, band, true);
            }
        }
        for group in strap_groups() {
            if let Some((&g_0, &gb_0)) = group.iter().next() {
                for (&f, &gb) in group.iter().skip(1) {
                    add_edge(g_0, f, gb_0, gb, false);
                }
            }
        }
        let mut by_root: BTreeMap<Id, Vec<(usize, Id)>> = BTreeMap::new();
        for (anchor, frame_idx) in all_anchors {
            if matches!(self.thing(anchor).def, Def::Rail(_)) {
                let root = find_row(&row_uf, anchor);
                by_root.entry(root).or_default().push((frame_idx, anchor));
            }
        }
        let mut result: Vec<AlignedRails> = Vec::new();
        for (root, mut members) in by_root {
            if members.len() < 2 {
                continue;
            }
            members.sort_by_key(|&(f, id)| (f, id));
            let (has_axis, has_strap) = row_sources.get(&root).copied().unwrap_or((false, false));
            let by = match (has_axis, has_strap) {
                (true, true) => AlignedBy::AlignAxesAndStrap,
                (true, false) => AlignedBy::AlignAxes,
                (false, _) => AlignedBy::Strap,
            };
            result.push(AlignedRails {
                rails: members.into_iter().map(|(_, id)| id).collect(),
                by,
            });
        }
        result.sort_by_key(|g| g.rails.first().copied());
        result
    }

    /// Refusals for columns that join two or more rails in the same aligned
    /// rail group in a collinear or overlapping way (on the same side of the
    /// column, within one rail's ends alongside another aligned rail, or
    /// continuing past the column into the opposing aligned rail).
    pub fn aligned_rail_column_problems(&self, groups: &[AlignedRails]) -> Vec<(Span, String)> {
        if groups.is_empty() {
            return Vec::new();
        }
        let mut group_of: BTreeMap<Id, usize> = BTreeMap::new();
        for (gi, g) in groups.iter().enumerate() {
            for &r in &g.rails {
                group_of.insert(r, gi);
            }
        }
        // Global column positions and band ends left to right across frames.
        type ColPos = (usize, usize);
        let mut col_pos: BTreeMap<Id, ColPos> = BTreeMap::new();
        let mut ends: BTreeMap<Id, (ColPos, ColPos)> = BTreeMap::new();
        for (f, &frame_id) in self.frames.iter().enumerate() {
            let mut lefts: BTreeMap<Id, ColPos> = BTreeMap::new();
            for (at, entry) in self.frame(frame_id).columns.iter().enumerate() {
                match entry {
                    ColumnsEntry::Column(c) => {
                        col_pos.insert(*c, (f, at));
                    }
                    ColumnsEntry::LeftEnd(bands) => {
                        for &b in bands {
                            lefts.insert(b, (f, at));
                        }
                    }
                    ColumnsEntry::RightEnd(bands) => {
                        for &b in bands {
                            if let Some(&l) = lefts.get(&b) {
                                ends.insert(b, (l, (f, at)));
                            }
                        }
                    }
                }
            }
        }
        let beyond = |col: Id, rail: Id| -> Option<Option<Edge>> {
            let at = *col_pos.get(&col)?;
            let &(left, right) = ends.get(&rail)?;
            if at < left {
                Some(Some(Edge::Left))
            } else if at > right {
                Some(Some(Edge::Right))
            } else {
                Some(None)
            }
        };

        // Per (column, aligned group): direct rail joins and side-by-side strap
        // rail joins.
        type DirectJoin = (Id, Option<Edge>);
        #[derive(Clone, Copy)]
        struct StrappedJoin<'a> {
            strap_idx: usize,
            rail: Id,
            rail_side: Option<Edge>,
            leaves_left: bool,
            leaves_right: bool,
            layer: &'a str,
        }
        let mut direct: BTreeMap<(Id, usize), Vec<DirectJoin>> = BTreeMap::new();
        let mut strapped: BTreeMap<(Id, usize), Vec<StrappedJoin<'_>>> = BTreeMap::new();
        for (i, thing) in self.things.iter().enumerate() {
            let rail_id = Id(i as u32);
            let Def::Rail(rail) = &thing.def else {
                continue;
            };
            let Some(&gi) = group_of.get(&rail_id) else {
                continue;
            };
            for join in &rail.joins {
                if let RailJoin::Via(via) = join {
                    let col = self.via(*via).column;
                    if let Some(side) = beyond(col, rail_id) {
                        let entry = direct.entry((col, gi)).or_default();
                        if !entry.iter().any(|&(r, _)| r == rail_id) {
                            entry.push((rail_id, side));
                        }
                    }
                }
            }
        }
        let all_straps = self
            .frames
            .iter()
            .flat_map(|&f| self.frame(f).straps.iter())
            .chain(&self.straps);
        for (strap_idx, strap) in all_straps.enumerate() {
            let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
            let strap_rails: Vec<Id> = joins
                .iter()
                .filter_map(|j| match j {
                    StrapJoin::Rail(Landing { rail, .. }) => Some(*rail),
                    _ => None,
                })
                .collect();
            if strap_rails.is_empty() {
                continue;
            }
            for (item_idx, item) in strap.joins.iter().enumerate() {
                let outer_left = strap.joins[..item_idx]
                    .iter()
                    .any(|it| !it.joins().is_empty());
                let outer_right = strap.joins[item_idx + 1..]
                    .iter()
                    .any(|it| !it.joins().is_empty());
                let cols_in_item: Vec<Id> = item
                    .joins()
                    .iter()
                    .filter_map(|j| match j {
                        StrapJoin::Via(via) => Some(self.via(*via).column),
                        _ => None,
                    })
                    .collect();
                for (k, &col) in cols_in_item.iter().enumerate() {
                    let leaves_left = outer_left || k > 0;
                    let leaves_right = outer_right || k + 1 < cols_in_item.len();
                    for &rail_id in &strap_rails {
                        let Some(&gi) = group_of.get(&rail_id) else {
                            continue;
                        };
                        if let Some(rail_side) = beyond(col, rail_id) {
                            strapped.entry((col, gi)).or_default().push(StrappedJoin {
                                strap_idx,
                                rail: rail_id,
                                rail_side,
                                leaves_left,
                                leaves_right,
                                layer: strap.layer.as_str(),
                            });
                        }
                    }
                }
            }
        }

        let keys: BTreeSet<(Id, usize)> = direct.keys().chain(strapped.keys()).copied().collect();
        let mut problems: Vec<(Span, String)> = Vec::new();
        for (col, gi) in keys {
            let dir = direct.get(&(col, gi)).map(Vec::as_slice).unwrap_or(&[]);
            let strp = strapped.get(&(col, gi)).map(Vec::as_slice).unwrap_or(&[]);
            let distinct_rails: BTreeSet<Id> = dir
                .iter()
                .map(|&(r, _)| r)
                .chain(strp.iter().map(|s| s.rail))
                .collect();
            if distinct_rails.len() < 2 {
                continue;
            }
            let by = groups[gi].by;
            let range = self.thing(col).range;

            // 1. Direct rail join within ends alongside another direct rail join.
            if let Some(&(r_in, _)) = dir.iter().find(|&&(_, s)| s.is_none())
                && let Some(&(r_other, _)) = dir.iter().find(|&&(r, _)| r != r_in)
            {
                problems.push((
                    range,
                    format!(
                        "{} lands within {}'s ends and also joins {}, which {} at one height: \
                         {}'s m1 taken on beyond its end would run into {}: drop {} from {} and \
                         join {} and {} with a strap on m2 or above if needed",
                        self.name(col),
                        self.name(r_in),
                        self.name(r_other),
                        by.holds_phrase(),
                        self.name(r_other),
                        self.name(r_in),
                        self.name(col),
                        self.name(r_other),
                        self.name(r_in),
                        self.name(r_other),
                    ),
                ));
                continue;
            }

            // 2. Two or more direct rail joins on the same side of `col`.
            let mut same_side_refused = false;
            for edge in [Edge::Left, Edge::Right] {
                let mut on_side: Vec<Id> = dir
                    .iter()
                    .filter(|&&(_, s)| s == Some(edge))
                    .map(|&(r, _)| r)
                    .collect();
                if on_side.len() < 2 {
                    continue;
                }
                // Order nearest to `col` first.
                on_side.sort_by_key(|&r| {
                    let (l, rr) = ends[&r];
                    match edge {
                        Edge::Left => (l.0, l.1),
                        _ => (usize::MAX - rr.0, usize::MAX - rr.1),
                    }
                });
                let (near, far) = (on_side[0], on_side[1]);
                problems.push((
                    range,
                    format!(
                        "{} joins {} and {}, which {} at one height on the same side of {}: \
                         taking {}'s m1 on to {} would run through {}: join only {} to {}, and \
                         bridge {} and {} with a strap on m2 or above (or place a column between \
                         them)",
                        self.name(col),
                        self.name(near),
                        self.name(far),
                        by.holds_phrase(),
                        self.name(col),
                        self.name(far),
                        self.name(col),
                        self.name(near),
                        self.name(near),
                        self.name(col),
                        self.name(near),
                        self.name(far),
                    ),
                ));
                same_side_refused = true;
                break;
            }
            if same_side_refused {
                continue;
            }

            // 3. Opposite-side direct rail joins where either rail continues past `col`.
            if let (Some(&(r_left, _)), Some(&(r_right, _))) = (
                dir.iter().find(|&&(_, s)| s == Some(Edge::Right)),
                dir.iter().find(|&&(_, s)| s == Some(Edge::Left)),
            ) {
                let my_pos = col_pos[&col];
                let left_continues = self.rail(r_left).to.contains(&Edge::Right)
                    || self.rail(r_left).joins.iter().any(|j| match j {
                        RailJoin::Via(v) => col_pos
                            .get(&self.via(*v).column)
                            .is_some_and(|&p| p > my_pos),
                        _ => false,
                    });
                if left_continues {
                    problems.push((
                        range,
                        format!(
                            "{} joins {} and {}, which {} at one height, and {} continues past \
                             {} to the right, where {} stands at the same height: stop {} at {}",
                            self.name(col),
                            self.name(r_left),
                            self.name(r_right),
                            by.holds_phrase(),
                            self.name(r_left),
                            self.name(col),
                            self.name(r_right),
                            self.name(r_left),
                            self.name(col),
                        ),
                    ));
                    continue;
                }
                let right_continues = self.rail(r_right).to.contains(&Edge::Left)
                    || self.rail(r_right).joins.iter().any(|j| match j {
                        RailJoin::Via(v) => col_pos
                            .get(&self.via(*v).column)
                            .is_some_and(|&p| p < my_pos),
                        _ => false,
                    });
                if right_continues {
                    problems.push((
                        range,
                        format!(
                            "{} joins {} and {}, which {} at one height, and {} continues past \
                             {} to the left, where {} stands at the same height: stop {} at {}",
                            self.name(col),
                            self.name(r_left),
                            self.name(r_right),
                            by.holds_phrase(),
                            self.name(r_right),
                            self.name(col),
                            self.name(r_left),
                            self.name(r_right),
                            self.name(col),
                        ),
                    ));
                    continue;
                }
            }

            // 4. Direct rail continuation passing through another aligned rail that `col`
            //    joins via a strap.
            let mut through_strapped = false;
            for &(r_dir, dir_side) in dir {
                let Some(edge) = dir_side else {
                    continue;
                };
                let (dl, dr) = ends[&r_dir];
                let hit = strp.iter().find_map(|s| {
                    if s.rail == r_dir {
                        return None;
                    }
                    let (sl, sr) = ends[&s.rail];
                    let in_way = match edge {
                        Edge::Left => {
                            s.rail_side.is_none() || (s.rail_side == Some(Edge::Left) && sl < dl)
                        }
                        Edge::Right => {
                            s.rail_side.is_none() || (s.rail_side == Some(Edge::Right) && sr > dr)
                        }
                        _ => false,
                    };
                    in_way.then_some(s.rail)
                });
                if let Some(r_near) = hit {
                    problems.push((
                        range,
                        format!(
                            "{} joins {} and {}, which {} at one height: taking {}'s m1 on to {} \
                             would run through {}: join {} to {} with a strap on m2 or above \
                             instead",
                            self.name(col),
                            self.name(r_near),
                            self.name(r_dir),
                            by.holds_phrase(),
                            self.name(r_dir),
                            self.name(col),
                            self.name(r_near),
                            self.name(r_near),
                            self.name(r_dir),
                        ),
                    ));
                    through_strapped = true;
                    break;
                }
            }
            if through_strapped {
                continue;
            }

            // 5. Two different straps on the same layer occupying the same side
            //    of `col` (whether their aligned rails stand on the same side of
            //    `col` or one strap continues past `col` onto the other's side).
            let mut by_side_layer: BTreeMap<(Edge, &str), Vec<StrappedJoin<'_>>> = BTreeMap::new();
            for &s in strp {
                for (edge, occupied) in [(Edge::Left, s.leaves_left), (Edge::Right, s.leaves_right)]
                {
                    if !occupied {
                        continue;
                    }
                    by_side_layer.entry((edge, s.layer)).or_default().push(s);
                }
            }
            for ((edge, layer), entries) in by_side_layer {
                let mut per_strap: Vec<(usize, Vec<DirectJoin>)> = Vec::new();
                for s in entries {
                    if let Some((_, rails)) = per_strap.iter_mut().find(|(i, _)| *i == s.strap_idx)
                    {
                        if !rails.iter().any(|&(r, _)| r == s.rail) {
                            rails.push((s.rail, s.rail_side));
                        }
                    } else {
                        per_strap.push((s.strap_idx, vec![(s.rail, s.rail_side)]));
                    }
                }
                if per_strap.len() < 2 {
                    continue;
                }
                let (r1, side1) = per_strap[0].1[0];
                let (r2, side2) = per_strap[1]
                    .1
                    .iter()
                    .copied()
                    .find(|&(r, _)| r != r1)
                    .unwrap_or(per_strap[1].1[0]);
                if let (Some(rail_edge), Some(other_edge)) = (side1, side2)
                    && rail_edge == other_edge
                {
                    let mut rails = [r1, r2];
                    rails.sort_by_key(|&r| {
                        let (l, rr) = ends[&r];
                        match rail_edge {
                            Edge::Left => (l.0, l.1),
                            _ => (usize::MAX - rr.0, usize::MAX - rr.1),
                        }
                    });
                    let (near, far) = (rails[0], rails[1]);
                    problems.push((
                        range,
                        format!(
                            "{} joins {} and {} on {layer} on the same side of {}, which {} at \
                             one height: the strap to {} would run through the landing on {}: \
                             join only {} to {} and bridge {} and {} with a strap, or use another \
                             layer",
                            self.name(col),
                            self.name(near),
                            self.name(far),
                            self.name(col),
                            by.holds_phrase(),
                            self.name(far),
                            self.name(near),
                            self.name(near),
                            self.name(col),
                            self.name(near),
                            self.name(far),
                        ),
                    ));
                } else {
                    let dir = if edge == Edge::Left { "left" } else { "right" };
                    problems.push((
                        range,
                        format!(
                            "{} joins {} and {} on {layer}, which {} at one height, and both \
                             straps leave {} to the {dir}: combine them into one strap, stop each \
                             at {}, or use another layer",
                            self.name(col),
                            self.name(r1),
                            self.name(r2),
                            by.holds_phrase(),
                            self.name(col),
                            self.name(col),
                        ),
                    ));
                }
                break;
            }
        }
        problems
    }
}

/// How a group of rails in different frames is held level at their middles
/// ([`Variant::aligned_rail_groups`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignedBy {
    /// Held level by `align_axes(...)`.
    AlignAxes,
    /// Held level by `align_lines(...)`.
    AlignLines,
    /// Held level by inter-frame rail straps without `layout(align = ...)`.
    Strap,
    /// Held level by `align_axes(...)` combined with inter-frame rail straps.
    AlignAxesAndStrap,
    /// Held level by `align_lines(...)` combined with inter-frame rail straps.
    AlignLinesAndStrap,
}

impl AlignedBy {
    /// Subject and verb phrase for diagnostics (`"which <holds_phrase> at one height"`).
    pub fn holds_phrase(self) -> &'static str {
        match self {
            AlignedBy::AlignAxes => "`align_axes` holds",
            AlignedBy::AlignLines => "`align_lines` holds",
            AlignedBy::Strap => "inter-frame rail straps hold",
            AlignedBy::AlignAxesAndStrap => "`align_axes` and inter-frame rail straps hold",
            AlignedBy::AlignLinesAndStrap => "`align_lines` and inter-frame rail straps hold",
        }
    }

    /// Prepositional object for diagnostics (`"held level by <by_phrase>"`).
    pub fn by_phrase(self) -> &'static str {
        match self {
            AlignedBy::AlignAxes => "`align_axes`",
            AlignedBy::AlignLines => "`align_lines`",
            AlignedBy::Strap => "inter-frame rail straps",
            AlignedBy::AlignAxesAndStrap => "`align_axes` and inter-frame rail straps",
            AlignedBy::AlignLinesAndStrap => "`align_lines` and inter-frame rail straps",
        }
    }
}

/// One group of rails in different frames whose middles frame alignment holds
/// at one height ([`Variant::aligned_rail_groups`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlignedRails {
    /// The rail `Id`s (tap rails or passive-row body rails) held level,
    /// ordered left to right by frame index.
    pub rails: Vec<Id>,
    /// What holds them level, for diagnostics.
    pub by: AlignedBy,
}

/// A thing that exists in the variant.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    /// Its label, if the text writes one.
    pub label: Option<String>,
    /// Its definition, label included.
    pub range: Span,
    /// The frame that it stands in, by its index in [`Variant::frames`]: a
    /// frame's own index for a frame, and for a wire or a via, its track's
    /// or its rail's, or that of the frame whose straps hold it; `None` for
    /// a via of a strap of the layout's, which joins two frames.
    pub frame: Option<usize>,
    /// What it is.
    pub def: Def,
}

/// What a thing is.
#[derive(Clone, Debug, PartialEq)]
pub enum Def {
    /// `frame(...)`.
    Frame(Frame),
    /// `row(...)`.
    Row(Row),
    /// `resistors(...)`.
    Resistors(Resistors),
    /// `capacitors(...)`.
    Capacitors(Capacitors),
    /// `capacitor_units(...)`.
    CapacitorUnits(CapacitorUnits),
    /// `diodes(...)`.
    Diodes(Diodes),
    /// `cells(...)`.
    Cells(Cells),
    /// `rail(...)`, a resistors' or a diodes' body too.
    Rail(Rail),
    /// `track(...)`.
    Track(Track),
    /// `column(...)`.
    Column(Column),
    /// `wire(...)`.
    Wire(Wire),
    /// A join with a column: `via(column, ...)`, or the column's bare name.
    Via(Via),
    /// A labelled strap (`label := strap(...)`).
    Strap(StrapRef),
    /// A labelled whole-frame `mirror_x` or `mirror_y`.
    Mirror(MirrorRef),
}

/// Reference to a labelled strap stored in `Frame.straps` or `Variant.straps`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StrapRef {
    /// Owning frame index, or `None` for a layout-level strap.
    pub frame: Option<usize>,
    /// Index into the owning `straps` vector.
    pub index: usize,
}

/// Reference to a labelled whole-frame symmetry stored in `Frame.symmetry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MirrorRef {
    /// Owning frame index.
    pub frame: usize,
    /// Index into `Frame.symmetry`.
    pub index: usize,
}

impl Def {
    /// The word that defines it.
    pub fn word(&self) -> &'static str {
        match self {
            Def::Frame(_) => "frame",
            Def::Row(_) => "row",
            Def::Resistors(_) => "resistors",
            Def::Capacitors(_) => "capacitors",
            Def::CapacitorUnits(_) => "capacitor_units",
            Def::Diodes(_) => "diodes",
            Def::Cells(_) => "cells",
            Def::Rail(_) => "rail",
            Def::Track(_) => "track",
            Def::Column(_) => "column",
            Def::Wire(_) => "wire",
            Def::Via(_) => "via",
            Def::Strap(_) => "strap",
            Def::Mirror(_) => "mirror",
        }
    }
}

/// A frame: rows and columns that stand together.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The columns and the bands' ends, left to right.
    pub columns: Vec<ColumnsEntry>,
    /// The rows, passive rows, rows of cells, rails and tracks, top to
    /// bottom: a row's own tracks, and a row of cells', are in its `above`
    /// and `below`, and a resistors' or a diodes' body in it.
    pub rows: Vec<Id>,
    /// The straps whose joins are all of this frame.
    pub straps: Vec<Strap>,
    /// Its symmetry statements.
    pub symmetry: Vec<Symmetry>,
}

/// An entry of a frame's `columns`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnsEntry {
    /// A column.
    Column(Id),
    /// `left_end(...)`: the left ends of these bands, which exist.
    LeftEnd(Vec<Id>),
    /// `right_end(...)`: the right ends of these bands, which exist.
    RightEnd(Vec<Id>),
}

/// A row's, a passive row's or a row of cells' pattern, in `place_rows`'s
/// syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    /// The pattern as written, which the rows' placement reads.
    pub text: String,
    /// The devices left of its `|`, or all of them where it has none, left
    /// to right, without the marks.
    pub left: Vec<String>,
    /// The devices right of its `|`, if it has one.
    pub right: Option<Vec<String>>,
}

impl Pattern {
    /// Its devices, left to right.
    pub fn devices(&self) -> impl Iterator<Item = &String> {
        self.left.iter().chain(self.right.iter().flatten())
    }

    /// The devices of a half, or of the whole row.
    pub fn half(&self, half: Option<Half>) -> Vec<&String> {
        match (half, &self.right) {
            (None, _) => self.devices().collect(),
            (Some(Half::Left), _) => self.left.iter().collect(),
            (Some(Half::Right), Some(right)) => right.iter().collect(),
            (Some(Half::Right), None) => Vec::new(),
        }
    }
}

/// `row(...)`: a row of transistors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Its pattern.
    pub pattern: Pattern,
    /// The tracks that may lie over it, above its middle, top to bottom.
    pub above: Vec<Id>,
    /// The tracks that may lie over it, below its middle, top to bottom.
    pub below: Vec<Id>,
    /// Which side its sources and drains are contacted from.
    pub sd: Side,
    /// The dummy fingers at each outer end.
    pub dummies: i64,
    /// Whether its end sources butt the taps beside them.
    pub butted: bool,
}

/// `resistors(...)`: a row of resistors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resistors {
    /// Its pattern.
    pub pattern: Pattern,
    /// The rail of its own tap, above or below it as `tap` says.
    pub body: Id,
    /// Which side of the resistors their own tap stands on.
    pub tap: Side,
    /// The units that it turns, each in the order written: a half turn,
    /// 180, stands a unit upside down, and a quarter turn, 90 or 270, lays
    /// it across.
    pub turned: Turned,
}

/// What a row turns: each unit or instance that it names, in the order
/// written, each once, and its counterclockwise turn in degrees, 90, 180 or
/// 270. A list's names turn 180.
pub type Turned = Vec<(String, i64)>;

/// `capacitors(...)`: a row of one capacitor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capacitors {
    /// Its pattern.
    pub pattern: Pattern,
    /// The side of its top plates on which its bottom plate's cuts stand,
    /// `Edge::Left` or `Edge::Right`, as drawn before it is turned.
    pub contacts: Edge,
    /// Its capacitor's turn, once at most, 90, 180 or 270, the side of its
    /// cuts turning with it.
    pub turned: Turned,
}

/// `capacitor_units(...)`: a row of capacitor units.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorUnits {
    /// Its pattern: its places, a capacitor's name or `-` at each, left to
    /// right, `|` the axis.
    pub pattern: Pattern,
    /// The side that its units' legs leave from, towards the channel where
    /// its feet's track stands.
    pub legs: Side,
    /// Its capacitors' turns, each once, 90, 180 or 270: every unit of one
    /// turned so about its own centre, its leg on the row's `legs` side.
    pub turned: Turned,
    /// Each net of its pads, the units' terminals a over their top plates,
    /// each once, sorted.
    pub pads: Vec<String>,
    /// Each net of its feet, the ends of the units' legs, their terminals
    /// b, each once, sorted.
    pub feet: Vec<String>,
}

impl CapacitorUnits {
    /// Whether its terminals of `net` are its units' feet.
    pub fn feet_of(&self, net: &str) -> bool {
        self.feet.iter().any(|n| n == net)
    }
}

/// `diodes(...)`: a row of one diode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diodes {
    /// Its pattern.
    pub pattern: Pattern,
    /// The rail of its own tap, below it: its body, the diode's terminal
    /// in the substrate or the well.
    pub body: Id,
}

/// `cells(...)`: a row of cells, the schematic's instances, each placed as
/// the cell that its block's own target drew.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cells {
    /// Its pattern: its instances, left to right, `|` the axis; empty where
    /// it places a subcell.
    pub pattern: Pattern,
    /// The subcell that it places alone, by name, if it places one.
    pub subcell: Option<String>,
    /// Of a subcell's row, the nets of the pins that its subcell makes, each
    /// once, sorted: its contacts, as an instance's pins on its connections'
    /// nets are a row of instances' (stick_format.md, "Subcells").
    pub exports: Vec<String>,
    /// The tracks that may lie over it, above its middle, top to bottom.
    pub above: Vec<Id>,
    /// The tracks that may lie over it, below its middle, top to bottom.
    pub below: Vec<Id>,
    /// The instances that it mirrors left to right, before they are
    /// turned, in the order written, each once, or its subcell.
    pub mirrored: Vec<String>,
    /// The instances that it turns, each by 90, 180 or 270, or its subcell.
    pub turned: Turned,
}

/// `rail(...)`: a row of taps and its metal 1 rail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rail {
    /// Its net.
    pub net: String,
    /// Its joins: `contacts` first, then columns in the order of `columns`.
    pub joins: Vec<RailJoin>,
    /// The tap's rows of contacts.
    pub contact_rows: i64,
    /// The rail's width in nm; the PDK's where `None`.
    pub width: Option<i64>,
    /// The top rail of the ring that it is the bottom of.
    pub ring: Option<Id>,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// A rail's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RailJoin {
    /// A column that lands on it: a [`Via`].
    Via(Id),
    /// Contacts of the row above or below, strapped on metal 1 to it.
    Contacts(Contacts),
    /// Gate straps of the row above or below, strapped on metal 1 to it.
    Gate(Gate),
}

/// `track(...)`: one horizontal track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// Its wires, left to right.
    pub wires: Vec<Id>,
    /// The row whose `above` or `below` it is in, and which; `None` for a
    /// track in `rows`, in the channel between rows.
    pub row: Option<(Id, Side)>,
}

/// `wire(...)`: one horizontal piece on its track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wire {
    /// Its track.
    pub track: Id,
    /// Its net.
    pub net: String,
    /// Its joins, left to right.
    pub joins: Vec<Item<Join>>,
    /// Its layer.
    pub layer: String,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// One join, or joins in square brackets, which stand among each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item<J> {
    /// One join.
    One(J),
    /// `[a, b, ...]`.
    Group(Vec<J>),
}

impl<J> Item<J> {
    /// Its joins.
    pub fn joins(&self) -> &[J] {
        match self {
            Item::One(join) => std::slice::from_ref(join),
            Item::Group(joins) => joins,
        }
    }
}

/// A wire's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Join {
    /// A column of the wire's net: a [`Via`].
    Via(Id),
    /// Every contact of a net in a row, a half or a passive row.
    Contacts(Contacts),
    /// A via on each gate strap of a net in a row or a half.
    Gate(Gate),
    /// `end()`, at its place in the text.
    End(Span),
}

/// A join with a column, `via(column, ...)` or the column's bare name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Via {
    /// The column.
    pub column: Id,
    /// What lists it: a wire or a rail, or `None` for a strap.
    pub of: Option<Id>,
    /// The room for cuts: its own `cuts`, else its wire's, rail's or strap's;
    /// `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
}

/// Whose contacts or gate straps: a row, a half of one, or a passive row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Of {
    /// The row or the passive row.
    pub band: Id,
    /// The half, if a half.
    pub half: Option<Half>,
}

/// `contacts(of, net)`, optionally narrowed by `only`/`without`, or a part of
/// it, `inner(contacts(...), n)` or `outer(...)`, which only a wire takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contacts {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The room for cuts at each; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set. A part's set is a half,
    /// and the parts of one set that a wire joins cover it exactly once.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]` on a row of schematic instances or
    /// a passive row; always `None` on a rail or with `parts`.
    pub pins: Option<PinFilter>,
    /// True when `continues = True` requests a same-layer, same-width
    /// continuation of the joined child strip.
    pub continues: bool,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `gate(of, net)`, or a part of it, `inner(gate(...), n)` or
/// `outer(...)`, which only a wire takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The room for cuts at each; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The cuts of each head that it lands on; `None` where the rows draw
    /// two.
    pub head_cuts: Option<HeadCuts>,
    /// The parts taken of the set, as a `contacts` join's.
    pub parts: Vec<Part>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `contact_set(of, net)`, optionally narrowed by `only`/`without`, or a part
/// of it, `inner(set, n)` or `outer(set, n)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContactSet {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set. A part's set is a half.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]` on a row of schematic instances or
    /// a passive row; always `None` with `parts`.
    pub pins: Option<PinFilter>,
    /// The whole reference, its words of parts included.
    pub range: Span,
}

/// `inner(set, n)` or `outer(set, n)`: of what it is taken of, the `n`
/// contacts or gate straps nearest to the frame's axis, or farthest from
/// it, as the rows place them; all but the `|n|` at the other end where `n`
/// is negative. Never 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Which end it is counted from.
    pub end: PartEnd,
    /// How many.
    pub n: i64,
    /// The call.
    pub range: Span,
}

impl Part {
    /// What it takes, in words: "the 2 nearest the frame's axis", "all but
    /// the 1 farthest from it".
    pub fn words(&self) -> String {
        let (n, end) = if self.n > 0 {
            (format!("the {}", self.n), self.end)
        } else {
            (
                format!("all but the {}", self.n.unsigned_abs()),
                self.end.other(),
            )
        };
        match end {
            PartEnd::Inner => format!("{n} nearest the frame's axis"),
            PartEnd::Outer => format!("{n} farthest from the frame's axis"),
        }
    }

    /// Of `members`, contacts in the order of their distance from the
    /// frame's axis, nearest first, those that the part takes, in the same
    /// order; `None` where they are fewer than `|n|`, or as many with `n`
    /// negative, so that the part would take none.
    pub fn take<T: Copy>(&self, members: &[T]) -> Option<Vec<T>> {
        let count = usize::try_from(self.n.unsigned_abs()).ok()?;
        let len = members.len();
        let kept = if self.n > 0 {
            (count <= len).then_some(count)?
        } else {
            (count < len).then(|| len - count)?
        };
        Some(match self.end {
            PartEnd::Inner => members[..kept].to_vec(),
            PartEnd::Outer => members[len - kept..].to_vec(),
        })
    }
}

/// `column(...)`: one vertical wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its net.
    pub net: String,
    /// The contacts whose middle it stands on.
    pub over: Option<ContactSet>,
    /// Its layer.
    pub layer: String,
    /// Its width in nm; the layer's least where `None`.
    pub width: Option<i64>,
    /// The bands of its frame, each of which exists, that `columns` orders
    /// it on neither side of, in the order written (stick_format.md, "Row
    /// ends"): [`Variant::bound`] holds no pair of the column and one of
    /// them.
    pub unordered: Vec<Id>,
    /// The edges that it runs on to.
    pub to: Vec<Edge>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin>,
}

/// A piece that is a pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pin {
    /// `pin = True`: the whole thing.
    Whole,
    /// `pin = edge`: from the edge to the nearest thing joined to it.
    Edge(Edge),
    /// `pin = [a, b]`: between two things joined to it.
    Between(Id, Id),
}

/// `strap(...)`: straight wire that takes no track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Strap {
    /// Its net.
    pub net: String,
    /// Its joins.
    pub joins: Vec<Item<StrapJoin>>,
    /// Its layer.
    pub layer: String,
    /// Its pieces' width in nm, as graph.proto's `Segment.width` draws
    /// them; its net's on its layer where `None`.
    pub width: Option<i64>,
    /// Whether the text writes its layer, rather than taking m1 by default:
    /// a strap that is the pin of one terminal alone stands on the
    /// terminal's own metal, and a layer written otherwise is refused.
    pub layer_written: bool,
    /// The piece of it that is a pin: [`Pin::Whole`], all of it, or
    /// [`Pin::Between`] two columns that it joins; never an edge, as a
    /// strap runs on to none.
    pub pin: Option<Pin>,
    /// The call.
    pub range: Span,
}

impl Strap {
    /// The layer that its pieces stand on: its own, but a diode's, a row's
    /// contacts joined to its gate straps beside them, whose pieces stand
    /// on m1, as the expansion draws a diode whatever the strap's layer.
    pub fn pieces_layer(&self) -> &str {
        if self.is_diode() { "m1" } else { &self.layer }
    }

    /// Whether it is a diode: one row's contacts joined to its gate straps
    /// beside them, on m1.
    pub fn is_diode(&self) -> bool {
        let joins: Vec<&StrapJoin> = self.joins.iter().flat_map(Item::joins).collect();
        let sets: Vec<(Id, bool)> = joins
            .iter()
            .filter_map(|j| match j {
                StrapJoin::Contacts(c) => Some((c.of.band, false)),
                StrapJoin::Gate(g) => Some((g.of.band, true)),
                _ => None,
            })
            .collect();
        sets.len() == joins.len()
            && sets.iter().any(|&(_, gate)| gate)
            && sets.iter().all(|&(band, _)| band == sets[0].0)
    }

    /// The end of the rail that is the strap's join `k`, its joins counted
    /// one after another, brackets aside, so that an empty bracket counts
    /// none: where the strap lands on that rail (stick_format.md,
    /// "Straps"), the end on the side where its other joins stand, its right
    /// end where they are all written after the rail, its left where they
    /// are all written before; `None` where they stand on both sides of it,
    /// or where there are none, which the format defines no end for and the
    /// front end refuses. The front end's checks and points and Stick's
    /// expansion all read a landing's end here, so that they agree.
    pub fn landing_end(&self, k: usize) -> Option<Half> {
        let count: usize = self.joins.iter().map(|item| item.joins().len()).sum();
        match (k > 0, k + 1 < count) {
            (false, true) => Some(Half::Right),
            (true, false) => Some(Half::Left),
            _ => None,
        }
    }
}

/// A strap's join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StrapJoin {
    /// A rail, which the strap lands on at its end.
    Rail(Landing),
    /// A column: a [`Via`].
    Via(Id),
    /// `contacts(of, net)`.
    Contacts(Contacts),
    /// `gate(of, net)`.
    Gate(Gate),
}

/// A strap's landing on a rail, the rail's bare name or `via(rail, cuts =
/// ...)` among its joins (stick_format.md, "Straps").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    /// The rail.
    pub rail: Id,
    /// The room for cuts at the landing's via: its own `cuts`, else its
    /// strap's; `None` where the lowering chooses.
    pub cuts: Option<Cuts>,
    /// The join, as the text writes it.
    pub range: Span,
}

/// A symmetry statement of a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symmetry {
    /// Which.
    pub kind: SymmetryKind,
    /// Partner nets, each pair once as written; of `nets = schematic()`,
    /// each net of the statement's frame whose image under the schematic's
    /// pairs is another net, with that image, each pair once, the lesser
    /// net first, sorted.
    pub nets: Vec<(String, String)>,
    /// Partner columns, of `mirror_x` and `half_turn`.
    pub columns: Vec<(Id, Id)>,
    /// The lines between which it speaks, if not the whole frame.
    pub within: Option<(Id, Id)>,
    /// The track that a `mirror_y`'s axis lies on.
    pub about_track: Option<Id>,
    /// The row of cells, of a `mirror_y`'s `axis`, whose subcell is its own
    /// image top to bottom, whose own axis height the statement relies on
    /// for its frame's fill (stick_format.md, "Symmetry").
    pub axis_cells: Option<Id>,
    /// The two sets of contacts midway between whose first a `half_turn`'s
    /// centre is.
    pub about: Option<(ContactSet, ContactSet)>,
    /// The call.
    pub range: Span,
    /// The call as `print` writes it on one line, without its `when`, which
    /// names its correspondence (proposals/done/stick_blocks.md, "Naming").
    pub text: String,
    /// What `resolve` judges of it, which the expansion reads.
    pub judged: Judged,
}

/// What `resolve` judges of a symmetry statement on the text
/// (stick_format.md, "Symmetry"), which the expansion takes rather than
/// judging the text again (decisions/routing.md, "The expansion
/// takes the front end's judgements of the text from the `Variant`, ...").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Judged {
    /// The points that are each other's images, each two once, and the
    /// points that are their own images, each paired with itself, in the
    /// order of their points. Of two sets of contacts or gate straps, the
    /// text says only that they are each other's images; which contact of
    /// one is which of the other's image is where the rows place them,
    /// which the expansion finds (stick_format.md, "Symmetry").
    pub images: Vec<(Point, Point)>,
    /// The lines between its `first` and `last` that have an image, each
    /// with its image, each two once and a line that is its own image with
    /// itself, top to bottom.
    pub lines: Vec<(Id, Id)>,
    /// Whether it turns top to bottom over lines that hold no band, as a
    /// crossing's tracks, whose centre across the lines no contacts give,
    /// so that its pairs alone place it.
    pub free: bool,
    /// The sets whose contacts may give its centre, the first that holds a
    /// contact and its image as placed giving it: of `about` on a
    /// `half_turn`, alone,
    /// as a written centre binds; else each set and its image among its
    /// points; and where only its centre
    /// across the columns is needed (`mirror_x`, or a centre free across the
    /// lines) and its points hold no set, each set of its frame's rows and
    /// its image across the columns.
    pub centres: Vec<Centre>,
}

/// Two sets of contacts or gate straps that are each other's images, whose
/// contacts give a symmetry statement's centre: of a written `about`, the
/// first of each; else a contact of `a` and its image in `b`, the contact
/// of `b` at its mirror place as the rows place them, which the expansion
/// finds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Centre {
    /// The one set.
    pub a: Set,
    /// Its image.
    pub b: Set,
}

/// A point of the symmetry statements (stick_format.md, "Symmetry"): a
/// line and a place on it, where the written order puts it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// Its line.
    pub line: Line,
    /// Its place on the line.
    pub place: Place,
}

/// A line, or an edge of the cell beyond every line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Line {
    /// A band or a track.
    Line(Id),
    /// The cell's top or bottom edge.
    Edge(Edge),
}

/// A place on a line.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// A column.
    Column(Id),
    /// A net's contacts or gate straps in a row or a half: on the band's
    /// own line, the row's; on a track or a rail, the join that takes them.
    Set(Set),
    /// A wire's or a rail's end at an edge of the cell.
    Edge(Edge),
    /// A rail's end, where a strap lands.
    RailEnd(Id, Half),
    /// A wire's free end, at its left or right.
    End(Id, Half),
}

/// A net's contacts (`gate` false), a passive row's terminals among them,
/// or gate straps, in a row or a half.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Set {
    /// Whose.
    pub of: Of,
    /// Their net.
    pub net: String,
    /// Whether they are gate straps.
    pub gate: bool,
}

impl Symmetry {
    /// The partner of `net`: itself where `nets` names none.
    pub fn partner<'a>(&'a self, net: &'a str) -> &'a str {
        for (a, b) in &self.nets {
            if a == net {
                return b;
            }
            if b == net {
                return a;
            }
        }
        net
    }

    /// The partner of column `id` under `columns`, if it names one.
    pub fn column(&self, id: Id) -> Option<Id> {
        self.columns.iter().find_map(|&(a, b)| {
            if a == id {
                Some(b)
            } else if b == id {
                Some(a)
            } else {
                None
            }
        })
    }
}

/// `mirror_x`, `mirror_y` or `half_turn`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymmetryKind {
    /// Swaps left and right.
    MirrorX,
    /// Swaps up and down.
    MirrorY,
    /// Both.
    HalfTurn,
}

impl SymmetryKind {
    /// The word.
    pub fn word(self) -> &'static str {
        match self {
            SymmetryKind::MirrorX => "mirror_x",
            SymmetryKind::MirrorY => "mirror_y",
            SymmetryKind::HalfTurn => "half_turn",
        }
    }

    /// Whether it swaps left and right.
    pub fn swaps_x(self) -> bool {
        matches!(self, SymmetryKind::MirrorX | SymmetryKind::HalfTurn)
    }

    /// Whether it swaps up and down.
    pub fn swaps_y(self) -> bool {
        matches!(self, SymmetryKind::MirrorY | SymmetryKind::HalfTurn)
    }
}

/// A statement of the layout's, but `require`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
    /// Which, and its arguments' values.
    pub kind: StatementKind,
    /// Its `why`.
    pub why: Option<String>,
    /// The call.
    pub range: Span,
    /// Its text as `print` writes it, on one line, which names what the
    /// expansion makes of it and labels it in the lowering's reasons.
    pub text: String,
}

/// A pair that the written order binds (stick_format.md, "What the order
/// binds"): left to right, two columns whose metal overlaps in height and a
/// column against the ends of a band whose height it reaches, but one that
/// its `unordered` names ([`Column::unordered`]); top to
/// bottom, two tracks of a frame, a row's own among them, on each layer
/// where both have wires. A track against the bands is the order of the
/// frame's lines itself, which no pair here repeats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    /// Two columns of one frame, `left` before `right` in its `columns`.
    Columns {
        /// The column written first.
        left: Id,
        /// The column written after it.
        right: Id,
        /// The layers on which their metal overlaps in height, in the
        /// order in which `left`'s metal meets them.
        layers: Vec<String>,
    },
    /// Two tracks of one frame, `upper` above `lower` in its lines.
    Tracks {
        /// The track above.
        upper: Id,
        /// The track below.
        lower: Id,
        /// Each wire of `upper` and wire of `lower` on one layer, and the
        /// layer.
        wires: Vec<(Id, Id, String)>,
    },
    /// A column and a band of its frame whose height the column reaches.
    End {
        /// The column.
        column: Id,
        /// The band.
        band: Id,
        /// Where `columns` puts the column against the band's ends.
        against: Against,
    },
}

/// Where `columns` puts a column against a band's ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    /// Before the band's `left_end`: left of the band.
    Left,
    /// Between its `left_end` and its `right_end`: within its width.
    Within,
    /// After its `right_end`: right of the band.
    Right,
}

/// A join that `no_end_pads`' `at` names, whose vias it releases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Released {
    /// A join with a column, `via(column, ...)` on a wire, a rail or a
    /// strap: its via there.
    Via(Id),
    /// A join on contacts or gate straps, or a part of one, or a strap's
    /// landing on a rail, `via(rail)`, by its place in the text, which the
    /// join's `range` is (a [`Contacts`]', a [`Gate`]'s or a
    /// [`Landing`]'s): the vias that it makes.
    Join {
        /// The join's place.
        range: Span,
        /// Its net.
        net: String,
    },
}

/// The statements, by word, each argument its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatementKind {
    /// `spacing(a, b, times = k)`.
    Spacing {
        /// The first nets.
        a: Vec<String>,
        /// The second nets.
        b: Vec<String>,
        /// How many least spaces apart.
        times: i64,
    },
    /// `least_spaces(nets = [...], layers = [...])`: an empty list is none
    /// written.
    LeastSpaces {
        /// The nets; every net where empty.
        nets: Vec<String>,
        /// The layers; every metal where empty.
        layers: Vec<String>,
    },
    /// `least_widths(nets = [...], layers = [...])`: an empty list is none
    /// written.
    LeastWidths {
        /// The nets; every net where empty.
        nets: Vec<String>,
        /// The metals; every metal where empty.
        layers: Vec<String>,
    },
    /// `no_end_pads(nets = [...], layers = [...], at = [...])`: an empty
    /// list is none written.
    NoEndPads {
        /// The nets; every net where empty, and `at`'s joins' where `at`
        /// names some.
        nets: Vec<String>,
        /// The layers; every metal where empty.
        layers: Vec<String>,
        /// The joins whose vias alone it releases, in the order written;
        /// every via of its nets where empty.
        at: Vec<Released>,
    },
    /// `clear(first, last)`.
    Clear {
        /// The first band.
        first: Id,
        /// The last band, the first where only one is written.
        last: Id,
    },
    /// `same_metal(devices, coverage = ...)`.
    SameMetal {
        /// The devices.
        devices: Vec<String>,
        /// The coverage.
        coverage: Coverage,
    },
    /// `min_width(nets, value, layers = [...])`.
    Width {
        /// The nets.
        nets: Vec<String>,
        /// The width in nm.
        value: i64,
        /// The metals; every metal from m2 up where `None`.
        layers: Option<Vec<String>>,
    },
    /// `shield(net, by = net)`.
    Shield {
        /// The shielded net.
        net: String,
        /// The shield's net.
        by: String,
    },
    /// `allow_unrelated_conductors(devices)`.
    AllowUnrelatedConductors {
        /// The devices.
        devices: Vec<String>,
    },
    /// `abut(edge, ...)`.
    Abut {
        /// The edges.
        edges: Vec<Edge>,
    },
    /// `pins_at(pins)`.
    PinsAt {
        /// Each pin's place.
        pins: Vec<EdgePin>,
    },
    /// `single_cuts(nets)`.
    SingleCuts {
        /// The nets.
        nets: Vec<String>,
    },
    /// `left_of(a, b, layers = [...])`.
    LeftOf {
        /// What stands left.
        a: Id,
        /// What stands right.
        b: Id,
        /// The layers; every layer that both have metal on where `None`.
        layers: Option<Vec<String>>,
    },
    /// `left_of(column, set)` or `left_of(set, column)`: a column beside
    /// each contact of a set or a part of one, against its support, on
    /// every layer.
    LeftOfContacts {
        /// The column.
        column: Id,
        /// The contacts.
        contacts: ContactSet,
        /// Whether the column stands left of them.
        column_first: bool,
    },
    /// `above(a, b, layers = [...])`.
    Above {
        /// What stands above.
        a: Id,
        /// What stands below.
        b: Id,
        /// The layers.
        layers: Option<Vec<String>>,
    },
    /// `least_gap(a, b, length)`.
    LeastGap {
        /// One neighbour.
        a: Id,
        /// The other.
        b: Id,
        /// The gap in nm.
        length: i64,
    },
    /// `exact_gap(a, b, length)`.
    ExactGap {
        /// One neighbour.
        a: Id,
        /// The other.
        b: Id,
        /// The gap in nm.
        length: i64,
    },
    /// `most_gap(a, b, length)`: two columns' centre lines at most
    /// `length` nm apart across x, or two joins', vias', points at most
    /// `length` nm apart up and down, which the expansion states as the
    /// graph's `Distance`.
    MostGap {
        /// One column, or one join.
        a: Id,
        /// The other.
        b: Id,
        /// The most, in nm.
        length: i64,
    },
    /// `meet(a, b)`: two sets of pins of one net, of neighbouring rows of
    /// cells of one frame, `a`'s row right above `b`'s, which stand at one
    /// place across and are joined by touching. The rows' placement places
    /// them (declarations.proto's `Meet`), and the drawing step checks that
    /// they touch.
    Meet {
        /// The pins of the row above, a whole set.
        a: ContactSet,
        /// The pins of the row below, a whole set.
        b: ContactSet,
    },
    /// `line_up(a, b)`: two sets of pins of one net, of rows of cells of
    /// one frame, in either order and with any rows between: the rows'
    /// placement moves `b`'s row, or `b`'s half of a mirrored row with its
    /// image, across so that the middle of `b`'s pins stands at the middle
    /// of `a`'s (declarations.proto's `LineUp`). It joins nothing, and
    /// nothing after the placement reads it.
    LineUp {
        /// The pins of the row that stands, a whole set.
        a: ContactSet,
        /// The pins of the row, or of the half, that moves, a whole set.
        b: ContactSet,
    },
    /// `pass_through(row, ...)`: each port that nothing in the diagram
    /// pins takes these rows of cells' cells' pins of its net, where they
    /// stand, as this cell's pins.
    PassThrough {
        /// The rows of cells, in the order written.
        rows: Vec<Id>,
        /// The ports that it passes, sorted: each port of the schematic
        /// that no wire, column, rail or strap of the diagram pins and that
        /// an instance of `rows` joins.
        ports: Vec<String>,
    },
    /// `exclude_fill(row, ...)`: these rows of cells' cells and passive rows'
    /// devices stated as `Layout.exclude_fill` states placed blocks and
    /// devices, kept from the fill, its `why` the statement's.
    ExcludeFill {
        /// The rows of cells, resistors or capacitors, in the order written.
        rows: Vec<Id>,
    },
    /// `align_axes(item, ...)`: align these frames' horizontal (`mirror_y`)
    /// axes and rails at one height across frames side by side.
    AlignAxes {
        /// The frames and rails, in the order written.
        items: Vec<Id>,
    },
    /// `align_lines(first, second, *more)`: align horizontal lines across
    /// frames side by side in exact quarter-nm arithmetic.
    AlignLines {
        /// Two or more resolved horizontal line expressions.
        lines: Vec<LineExpr>,
    },
    /// `line_at(line, *, x | y)`: local line position constraint or check.
    LineAt(LineAtSpec),
}

/// Resolved explicit physical interface of a variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interface {
    /// Active port declarations in authored order.
    pub ports: Vec<PortDecl>,
    /// Active local landmark declarations in authored order.
    pub landmarks: Vec<LandmarkDecl>,
    /// Active public guarantees (`abut`, `line_at`).
    pub guarantees: Vec<GuaranteeDecl>,
    /// Active parent connection requirements (`connect`).
    pub requires_from_parent: Vec<ConnectDecl>,
    /// Source span of the `interface(...)` call.
    pub range: Span,
}

/// One active port declaration inside [`Interface`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortDecl {
    /// Schematic port name.
    pub name: String,
    /// Single unnamed site or named sites table.
    pub body: PortBody,
    /// Source span of the `port(...)` call.
    pub range: Span,
}

impl PortDecl {
    /// Human-readable description of the authoring source of this port entry
    /// for duplicate-destination and requirement diagnostics.
    pub fn source_desc(&self) -> String {
        match &self.body {
            PortBody::Single(_) | PortBody::Sites { .. } => {
                format!("`port({:?}, ...)`", self.name)
            }
            PortBody::Forward {
                instance,
                child_port,
                from_group: None,
            } => format!("`forward(\"{instance}.{child_port}\")`"),
            PortBody::Forward {
                instance,
                child_port,
                from_group: Some(group),
            } => format!(
                "`forward_group({instance:?}, {group:?})` (member `{instance}.{child_port}`)"
            ),
        }
    }
}

/// Resolved site body of a [`PortDecl`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortBody {
    /// Single unnamed site (`port("a", access)`).
    Single(AccessExpr),
    /// Named sites table (`port("vdd", sites = {...}, optional_sites = [...])`).
    Sites {
        /// Declared sites in authored order.
        sites: Vec<SiteDecl>,
        /// Site keys marked optional in authored order.
        optional_sites: Vec<String>,
        /// Source span of the `sites` dictionary.
        range: Span,
    },
    /// Whole-pin forward (`forward("X.pin")` or one expanded member of
    /// `forward_group("X", "group")`).
    Forward {
        /// Direct schematic instance name (`X`).
        instance: String,
        /// Child port name (`pin`).
        child_port: String,
        /// Originating port group name when expanded from `forward_group`.
        from_group: Option<String>,
    },
}

/// One resolved named site of a multi-site or named single-site port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteDecl {
    /// Public site key.
    pub key: String,
    /// Resolved access expression for this site.
    pub access: AccessExpr,
    /// Whether this site is listed in `optional_sites`.
    pub optional: bool,
    /// Source span of the site key in the `sites` dictionary.
    pub key_range: Span,
}

/// Resolved access expression for a port or site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessExpr {
    /// Whole local wire, column, rail, or strap.
    Run {
        /// Resolved thing [`Id`].
        id: Id,
        /// Reference span.
        range: Span,
    },
    /// Outermost piece of `run` to `edge`, stopping at the first join.
    EdgePart {
        /// Resolved conductor [`Id`].
        run: Id,
        /// Target cell edge.
        edge: Edge,
        /// Call span.
        range: Span,
    },
    /// Entire straight run reaching `edge`.
    RunAtEnd {
        /// Resolved conductor [`Id`].
        run: Id,
        /// Target cell edge.
        edge: Edge,
        /// Call span.
        range: Span,
    },
    /// Continuous subrun of `run` between `first` and `last` joins.
    BetweenJoins {
        /// Resolved conductor [`Id`].
        run: Id,
        /// First join endpoint.
        first: Box<JoinEndpoint>,
        /// Second join endpoint.
        last: Box<JoinEndpoint>,
        /// Call span.
        range: Span,
    },
    /// Selected direct child site (`site("X1.vdd"[, "key"])`).
    Site {
        /// Child instance pin and optional site key.
        pin: PinEntry,
        /// Call span.
        range: Span,
    },
    /// Singleton private subcell contact set.
    ContactSet(ContactSet),
    /// Flattened union of two or more access expressions.
    Union {
        /// Member access leaves in authored order.
        items: Vec<AccessExpr>,
        /// Call span.
        range: Span,
    },
}

impl AccessExpr {
    /// Source span of this resolved access expression.
    pub fn range(&self) -> Span {
        match self {
            AccessExpr::Run { range, .. }
            | AccessExpr::EdgePart { range, .. }
            | AccessExpr::RunAtEnd { range, .. }
            | AccessExpr::BetweenJoins { range, .. }
            | AccessExpr::Site { range, .. }
            | AccessExpr::Union { range, .. } => *range,
            AccessExpr::ContactSet(set) => set.range,
        }
    }
}

/// One resolved endpoint of [`AccessExpr::BetweenJoins`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinEndpoint {
    /// Resolved thing [`Id`] (column, rail, wire, via, row, or strap).
    Thing(Id, Span),
    /// Label of a named join (`contacts` / `gate`) on a wire or strap.
    JoinLabel {
        /// Join label name.
        name: String,
        /// Span of the active join definition.
        def_range: Span,
        /// Span of the reference in `between_joins`.
        range: Span,
    },
    /// Resolved `contact_set(...)` endpoint.
    ContactSet(ContactSet),
    /// Resolved `gate(...)` endpoint.
    Gate {
        /// Target row or half-row.
        of: Of,
        /// Gate net name.
        net: String,
        /// Optional `inner`/`outer` part selectors.
        parts: Vec<Part>,
        /// Call span.
        range: Span,
    },
}

impl JoinEndpoint {
    /// Source span of this resolved join endpoint.
    pub fn range(&self) -> Span {
        match self {
            JoinEndpoint::Thing(_, range)
            | JoinEndpoint::JoinLabel { range, .. }
            | JoinEndpoint::Gate { range, .. } => *range,
            JoinEndpoint::ContactSet(set) => set.range,
        }
    }
}

/// One resolved local landmark declaration inside [`Interface::landmarks`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LandmarkDecl {
    /// Public landmark name.
    pub name: String,
    /// Resolved line expression defining this landmark.
    pub line: LineExpr,
    /// Source span of the landmark name.
    pub name_range: Span,
}

/// One resolved input to [`LineExpr::Midline`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MidlineSource {
    /// Resolved local wire, column, rail, or straight strap.
    Conductor(Id, Span),
    /// Direct child site (`site("X1.y"[, "k"])`).
    Site {
        /// Child instance pin and optional site key.
        pin: PinEntry,
        /// Call span.
        range: Span,
    },
    /// Singleton contact set on a private subcell row.
    ContactSet(ContactSet),
}

impl MidlineSource {
    /// Source span of this midline source.
    pub fn range(&self) -> Span {
        match self {
            MidlineSource::Conductor(_, range) | MidlineSource::Site { range, .. } => *range,
            MidlineSource::ContactSet(set) => set.range,
        }
    }
}

/// Resolved target of [`LineExpr::LandmarkOf`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LandmarkTarget {
    /// Direct schematic child instance name.
    Instance(String, Span),
    /// Resolved private `cells` row [`Id`].
    Row(Id, Span),
}

impl LandmarkTarget {
    /// Source span of this landmark target.
    pub fn range(&self) -> Span {
        match self {
            LandmarkTarget::Instance(_, range) | LandmarkTarget::Row(_, range) => *range,
        }
    }
}

/// Resolved line expression (`axis`, `midline`, `landmark`, or `landmark_of`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LineExpr {
    /// Symmetry axis of a labelled whole-frame `mirror_x` or `mirror_y`.
    Axis {
        /// Resolved `Def::Mirror` thing [`Id`].
        mirror: Id,
        /// Call span.
        range: Span,
    },
    /// Centreline of one source or midpoint of two parallel sources.
    Midline {
        /// First source.
        first: Box<MidlineSource>,
        /// Optional second parallel source.
        second: Option<Box<MidlineSource>>,
        /// Call span.
        range: Span,
    },
    /// Local landmark reference (`landmark("name")`).
    Landmark {
        /// Landmark name in `interface.landmarks`.
        name: String,
        /// Call span.
        range: Span,
    },
    /// Child block or private subcell row landmark (`landmark_of(...)`).
    LandmarkOf {
        /// Direct child instance or private cells row.
        target: LandmarkTarget,
        /// Public landmark name exported by the child.
        name: String,
        /// Call span.
        range: Span,
    },
}

impl LineExpr {
    /// Source span of this line expression.
    pub fn range(&self) -> Span {
        match self {
            LineExpr::Axis { range, .. }
            | LineExpr::Midline { range, .. }
            | LineExpr::Landmark { range, .. }
            | LineExpr::LandmarkOf { range, .. } => *range,
        }
    }
}

/// Resolved `line_at(line, x = value | y = value)` specification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineAtSpec {
    /// Target line expression.
    pub line: LineExpr,
    /// Coordinate axis (`X` or `Y`).
    pub coord: LineCoord,
    /// Required line coordinate in nm.
    pub value: i64,
    /// Call span.
    pub range: Span,
}

/// Resolved guarantee inside [`Interface::guarantees`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuaranteeDecl {
    /// Guarantee payload (`Abut` or `LineAt`).
    pub kind: GuaranteeKind,
    /// Call span.
    pub range: Span,
}

/// Resolved guarantee payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuaranteeKind {
    /// Cell edge abutment guarantee (`abut(...)`).
    Abut {
        /// Guaranteed abutting edges.
        edges: Vec<Edge>,
    },
    /// Published landmark position guarantee (`line_at(landmark(...), ...)`).
    LineAt(LineAtSpec),
    /// Continuation offer (`continuable(port, *, site = None, along = None, to = None)`).
    Continuable {
        /// Target local port name.
        port: String,
        /// Optional local site key (`None` when omitted).
        site: Option<String>,
        /// Optional explicit straight source designating the strip.
        along: Option<Box<AccessExpr>>,
        /// Optional promised local outline edge (`None` promises both opposite edges).
        to: Option<Edge>,
    },
    /// Mating offer (`reaches(port, *, to, site = None, along = None)` or expanded
    /// member of `reaches_group(group, *, to)`).
    Reaches {
        /// Target local port name.
        port: String,
        /// Required local outline edges (non-empty, deduplicated).
        to: Vec<Edge>,
        /// Optional local site key (`None` when omitted).
        site: Option<String>,
        /// Optional explicit straight source designating the strip.
        along: Option<Box<AccessExpr>>,
        /// Originating local schematic port group name when expanded from `reaches_group`.
        from_group: Option<String>,
    },
}

/// Resolved parent connection requirement (`connect(...)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectDecl {
    /// Target port name.
    pub port: String,
    /// Requirement payload.
    pub kind: ConnectKind,
    /// Call span.
    pub range: Span,
}

/// Resolved requirement form of a [`ConnectDecl`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConnectKind {
    /// Every listed site must be connected.
    AllOf(Vec<String>),
    /// At least one listed site must be connected.
    AnyOf(Vec<String>),
    /// Every site of the port must be connected.
    AllSites,
}

impl ConnectDecl {
    /// Human-readable form of this `connect(...)` declaration for diagnostics.
    pub fn display_call(&self) -> String {
        match &self.kind {
            ConnectKind::AllOf(sites) => {
                let items: Vec<String> = sites.iter().map(|s| format!("{s:?}")).collect();
                format!("connect({:?}, all_of = [{}])", self.port, items.join(", "))
            }
            ConnectKind::AnyOf(sites) => {
                let items: Vec<String> = sites.iter().map(|s| format!("{s:?}")).collect();
                format!("connect({:?}, any_of = [{}])", self.port, items.join(", "))
            }
            ConnectKind::AllSites => format!("connect({:?}, all_sites = True)", self.port),
        }
    }
}

/// A point that the symmetry statements that compare it give no image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unpaired {
    /// Where the text writes what makes the point: a join, an `end()`, a
    /// column's definition at its end, a row's at its contacts.
    pub range: Span,
    /// What the point is, in the diagram's names.
    pub point: String,
    /// The statements that compare it, by their places in the text; of a
    /// free end that no statement places, those that pair it, each with an
    /// end.
    pub statements: Vec<Span>,
    /// Why it is listed.
    pub kind: Listed,
    /// Optional suggestion when a `mirror_y` leaves a column point unpaired
    /// despite an unpaired column of the partner net matching at the image
    /// line.
    pub hint: Option<String>,
}

/// Why a point is listed among a variant's points that the
/// symmetry statements leave alone (stick_format.md, "The symmetry
/// statements and their listed points").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listed {
    /// A point that no statement that compares it gives an image.
    NoImage,
    /// A free end that the statements pair, but only with free ends, which
    /// places neither: no statement gives it a join with a column as its
    /// image, at whose mirror place it would stand (stick_format.md, "Free
    /// ends"), so its length is the lowering's: the current lowering's
    /// reaching ends draw it toward its image, out as far as the rules allow
    /// where the image lies ahead of it, back to its last join where behind.
    Unplaced,
}

/// An edge of the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Edge {
    /// `"top"`.
    Top,
    /// `"bottom"`.
    Bottom,
    /// `"left"`.
    Left,
    /// `"right"`.
    Right,
}

impl Edge {
    /// The edge named `name`.
    pub fn new(name: &str) -> Option<Edge> {
        match name {
            "top" => Some(Edge::Top),
            "bottom" => Some(Edge::Bottom),
            "left" => Some(Edge::Left),
            "right" => Some(Edge::Right),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            Edge::Top => "top",
            Edge::Bottom => "bottom",
            Edge::Left => "left",
            Edge::Right => "right",
        }
    }
}

impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `"up"` or `"down"`; of a track in a row, whether it is in its `above`
/// (`Up`) or its `below` (`Down`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Up.
    Up,
    /// Down.
    Down,
}

/// `left(row)` or `right(row)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Half {
    /// Left of the `|`.
    Left,
    /// Right of it.
    Right,
}

impl Half {
    /// The other half.
    pub fn other(self) -> Half {
        match self {
            Half::Left => Half::Right,
            Half::Right => Half::Left,
        }
    }
}

/// The room for cuts in a via.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cuts {
    /// `"one"`.
    One,
    /// `"two_x"`: two, side by side left to right.
    TwoX,
    /// `"two_y"`: two, one above the other.
    TwoY,
}

impl Cuts {
    /// The value named `name`.
    pub fn new(name: &str) -> Option<Cuts> {
        match name {
            "one" => Some(Cuts::One),
            "two_x" => Some(Cuts::TwoX),
            "two_y" => Some(Cuts::TwoY),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            Cuts::One => "one",
            Cuts::TwoX => "two_x",
            Cuts::TwoY => "two_y",
        }
    }
}

/// The cuts of a gate's head that a gate join states (`head_cuts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeadCuts {
    /// `"one"`: the head holds one cut, on every cut layer of its stack.
    One,
}

impl HeadCuts {
    /// The value named `name`.
    pub fn new(name: &str) -> Option<HeadCuts> {
        match name {
            "one" => Some(HeadCuts::One),
            _ => None,
        }
    }

    /// Its name.
    pub fn as_str(self) -> &'static str {
        match self {
            HeadCuts::One => "one",
        }
    }
}

/// A `same_metal`'s coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coverage {
    /// `"none"`: no metal over the gates.
    None,
    /// `"equal"`: the same share of each one's gates under each metal.
    Equal,
}
