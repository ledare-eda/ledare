// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps of "g" on one wire, joined on one via by a joint
//! (graph.proto's `Junction.joint`; decisions/routing.md, "A joint of two
//! rows' joins on one via is drawn as one region, ..."), each graph as step
//! 3 of the shared-via proposal's expansion will emit it
//! (proposals/shared_via_any_offset.md, "Steps"): the expansion's own graph
//! of a wire on m2 with a column beside the keeping join, that join's via
//! and access as today, and the reaching join added by hand, its pin, its
//! escape to the turn, the turn, marked, and the piece to the kept via, with
//! no access. Each is placed on `gates_block_marked`, the two rows' spacers
//! placing the straps `offset` apart across, lowered through production
//! `draw_lowering::lowered` and applied, and what it draws read back: the
//! via stacks of "g", the metal 1 that joins the cuts to both native
//! terminals, and each cut's enclosure on each metal.

use std::collections::BTreeMap;
use std::path::PathBuf;

use buffa::EnumValue;
use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{DeclaredIntent, Net, declared_intent};
use graph_rust_proto::ledare::routing::{self as graph, node, segment};
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use procedural_finish::netlist::Netlist;
use rows_cases::declared::{ground, input, output};
use rows_cases::descriptor;

use crate::{LoweredFixture, LoweringFailed, PlacedFixture, mos_pins};

/// Which of the two joins the wire's column stands beside: before both, so
/// that the right-hand join is the wire's last stop and keeps the via, or
/// after both, so that the left-hand one does (the proposal's "Which join
/// keeps the via").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Before,
    After,
}

/// Which of the two rows' straps are a matched device's
/// (`Contact.matched`): neither, both, the upper row's MG1 alone or the
/// lower row's MG0 alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marked {
    Neither,
    Both,
    Upper,
    Lower,
}

impl Marked {
    /// The devices that it marks.
    pub fn devices(self) -> &'static [&'static str] {
        match self {
            Marked::Neither => &[],
            Marked::Both => &["MG0", "MG1"],
            Marked::Upper => &["MG1"],
            Marked::Lower => &["MG0"],
        }
    }

    /// Whether the row `upper`, or else the lower one, is marked.
    pub fn marks(self, upper: bool) -> bool {
        match self {
            Marked::Neither => false,
            Marked::Both => true,
            Marked::Upper => upper,
            Marked::Lower => !upper,
        }
    }
}

/// What a case adds beside the two joins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beside {
    /// Nothing.
    Nothing,
    /// "h"'s gate strap in the reaching row, between the two straps across,
    /// on a track of its own on the keeping row's side of "g"'s, so that its
    /// escape on metal 1 crosses "g"'s track where the piece runs.
    Crossing,
    /// "h"'s gate strap in the keeping row, beside the keeping one, on a
    /// track of its own between "g"'s and the keeping row, so that its wire
    /// on metal 2 runs beside the kept via.
    Neighbour,
}

/// A placement of the two joins: its PDK; how far apart across the two
/// straps stand, in nm; whether the upper row's spacer is the longer, so
/// that the upper strap stands right of the lower; where the column
/// stands; which straps are marked; the cuts that the keeping join states,
/// if any; what stands beside; and whether its rows' devices stand in the
/// other order, each row's gate's device before its spacer, which reflects
/// the rows about the cell's axis and the upper strap to the lower one's
/// left.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub pdk: &'static str,
    pub offset: i64,
    pub upper_right: bool,
    pub column: Column,
    pub marked: Marked,
    pub cuts: Option<&'static str>,
    pub beside: Beside,
    pub reflected: bool,
}

impl Case {
    /// A plain case: no cuts stated and nothing beside.
    pub fn new(
        pdk: &'static str,
        offset: i64,
        upper_right: bool,
        column: Column,
        marked: Marked,
    ) -> Case {
        Case {
            pdk,
            offset,
            upper_right,
            column,
            marked,
            cuts: None,
            beside: Beside::Nothing,
            reflected: false,
        }
    }

    /// Whether the keeping strap stands right of the reaching one: the upper
    /// one stands right where it does, and stands left in a reflected case,
    /// whose rows' devices are in the other order.
    pub fn keeping_right(&self) -> bool {
        self.upper_keeps() == (self.upper_right != self.reflected)
    }

    /// Whether the upper join keeps the via: the right-hand one where the
    /// column stands before both, the left-hand one where it stands after.
    pub fn upper_keeps(&self) -> bool {
        (self.column == Column::Before) == (self.upper_right != self.reflected)
    }

    /// Its name, which its files and messages take.
    pub fn label(&self) -> String {
        format!(
            "{} {} nm, the {} join keeping, the reaching strap {}, marked {:?}{}{}{}",
            self.pdk,
            self.offset,
            if self.upper_keeps() { "upper" } else { "lower" },
            if self.keeping_right() {
                "left"
            } else {
                "right"
            },
            self.marked,
            self.cuts.map(|c| format!(", cuts {c}")).unwrap_or_default(),
            match self.beside {
                Beside::Nothing => "",
                Beside::Crossing => ", h's escape crossing",
                Beside::Neighbour => ", h's wire beside",
            },
            if self.reflected { ", reflected" } else { "" }
        )
    }

    /// A name of its files, of letters, digits and underscores.
    fn tag(&self) -> String {
        format!(
            "joint_{}_{}_{}_{}_{:?}_{}_{:?}_{}",
            self.pdk,
            self.offset,
            if self.upper_right { "ur" } else { "ul" },
            if self.column == Column::Before {
                "before"
            } else {
                "after"
            },
            self.marked,
            self.cuts.unwrap_or("none"),
            self.beside,
            if self.reflected {
                "reflected"
            } else {
                "as_written"
            }
        )
    }
}

/// `expansion_cases::gates_block` with "g" stated resistance-critical and
/// only `marked` of its devices diode-connected, so that the rows mark
/// only their straps as a matched device's (`intents::enclosed_as_matched`);
/// none marked is `gates_block` uncritical.
pub fn gates_block_marked(
    desc: PdkDescriptor,
    spacers: &[(&str, i64)],
    marked: &[&str],
) -> Package {
    if marked.is_empty() {
        return crate::gates_block(desc, spacers, false);
    }
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = |length_nm: i64| {
        core.nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um")
    };
    let mut netlist = Netlist::default();
    for (gate, devices) in [("g", &["MG0", "MG1", "MG2"][..]), ("h", &["MH0", "MH1"])] {
        for &name in devices {
            let drain = if marked.contains(&name) { gate } else { "tail" };
            netlist
                .place_device(name, nmos(500), &mos_pins(drain, gate, "vss", "vss"))
                .expect(name);
        }
    }
    let critical = DeclaredIntent {
        intent: Some(declared_intent::Intent::ResistanceCritical(Box::new(Net {
            net: "g".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let expanded = procedural_finish::intents::expand(&critical).expect("g");
    netlist.add_intents(&expanded);
    for &(name, length) in spacers {
        netlist
            .place_device(name, nmos(length), &mos_pins("tail", "bias", "vss", "vss"))
            .expect(name);
    }
    netlist
        .build(
            "stick_gates",
            &[
                input("g"),
                input("h"),
                crate::bias("bias"),
                output("tail"),
                ground("vss"),
            ],
        )
        .expect("stick_gates")
}

/// The diagram of `case`: two rows, each its spacer before its gate's
/// device, and the wire of "g" on m2 between them with the column of "g",
/// on the keeping join alone, which the expansion draws as today; and, of
/// what stands beside, "h"'s strap in a row and its wire on a track of its
/// own to the cell's right edge.
fn diagram(case: &Case) -> String {
    let keep = if case.upper_keeps() { "upper" } else { "lower" };
    let cuts = case
        .cuts
        .map(|c| format!(", cuts = \"{c}\""))
        .unwrap_or_default();
    let join = format!("gate({keep}, \"g\"{cuts})");
    let wire = match case.column {
        Column::Before => format!("wire(\"g\", c, {join})"),
        Column::After => format!("wire(\"g\", {join}, c)"),
    };
    let reach = if case.upper_keeps() { "lower" } else { "upper" };
    // The rows' devices, each row's spacer first, and where "h" stands, its
    // track's place among the rows and its column's among the columns.
    let (mut upper, mut lower) = ("MSA MG1".to_string(), "MSB MG0".to_string());
    let (mut above, mut below) = (String::new(), String::new());
    // "h"'s wire to the cell's right edge, with no column, which a row's ends
    // would hold within it where "h"'s strap stands past them.
    let h_wire = |row: &str| format!("track(wire(\"h\", gate({row}, \"h\"), to = [\"right\"]))");
    match case.beside {
        Beside::Nothing => {}
        Beside::Crossing => {
            // In the reaching row, on the keeping strap's side of its gate's
            // device, so that its strap stands between the two across where
            // they stand a device's pitch apart or more; its track on the
            // keeping row's side of "g"'s, so that its escape crosses "g"'s
            // track there.
            let row = if reach == "upper" {
                &mut upper
            } else {
                &mut lower
            };
            if case.keeping_right() {
                row.push_str(" MH0");
            } else {
                *row = row.replacen(' ', " MH0 ", 1);
            }
            let track = format!("h := {},", h_wire(reach));
            if reach == "upper" {
                below = track;
            } else {
                above = track;
            }
        }
        Beside::Neighbour => {
            // In the keeping row, after its gate's device, its track between
            // "g"'s and the keeping row.
            let row = if keep == "upper" {
                &mut upper
            } else {
                &mut lower
            };
            row.push_str(" MH0");
            let track = format!("h := {},", h_wire(keep));
            if keep == "upper" {
                above = track;
            } else {
                below = track;
            }
        }
    }
    if case.reflected {
        for row in [&mut upper, &mut lower] {
            *row = row.split(' ').rev().collect::<Vec<_>>().join(" ");
        }
    }
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""
    gates_offset.stk with a column of "g" beside its two joins, the keeping join alone on the
    wire, which the expansion draws as today: the reaching join's joint is added to its graph.
"""

layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                c := column("g", to = "top", pin = True),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row("{upper}", sd = "up"),
                {above}
                t := track({wire}),
                {below}
                lower := row("{lower}", sd = "down"),
                ground := rail("vss"),
            ],
        ),
    ],
)
"#
    )
}

/// The working directory's file `name`.
fn tmp(name: &str) -> PathBuf {
    std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
}

/// The gate strap of "g" of the row `row` among `placed`'s contacts: its
/// name and its metal.
pub fn strap(rows: &placement_rust_proto::ledare::rows::Placed, row: &str) -> (String, Shape) {
    let placed = rows.rows.as_option().expect("the rows");
    let found = placed
        .rows
        .iter()
        .find(|r| r.name == row)
        .unwrap_or_else(|| panic!("no row {row}"))
        .contacts
        .iter()
        .find(|c| {
            c.kind.as_known() == Some(placed_rust_proto::ledare::rows::contact::Kind::GATE)
                && c.shape.as_option().is_some_and(|s| s.net == "g")
        })
        .unwrap_or_else(|| panic!("no gate strap of g in {row}"));
    (
        found.name.clone(),
        found.shape.as_option().cloned().expect("a strap's metal"),
    )
}

/// The names of the joint that `graph` gains: the reaching join's pin, its
/// escape, the turn, the piece and the kept via.
#[derive(Clone, Debug)]
pub struct Joint {
    pub pin: String,
    pub escape: String,
    pub turn: String,
    pub piece: String,
    pub via: String,
    pub kept: String,
}

/// `graph`, the expansion's of the keeping join alone, with the reaching
/// join's joint as step 3 will emit it: the reaching strap `reaching`'s pin,
/// its escape on its metal, `layer`, up where `up`, to the turn, marked, and
/// the piece from the turn to the via that the keeping strap `keeping`'s
/// access lands on, right where `right`; named as the expansion names an
/// access's parts, after the wire's join of the strap.
pub fn with_joint(
    graph: &mut graph::Graph,
    keeping: &str,
    reaching: &str,
    layer: &str,
    up: bool,
    right: bool,
) -> Joint {
    let access = graph
        .accesses
        .iter()
        .find(|a| {
            graph.nodes.iter().any(|n| match &n.kind {
                Some(node::Kind::Pin(p)) => p.name == a.pin && p.source == keeping,
                _ => false,
            })
        })
        .unwrap_or_else(|| panic!("no access of {keeping} among {:?}", graph.accesses))
        .clone();
    let base = access.name.replace(keeping, reaching);
    assert_ne!(base, access.name, "the access's name names its strap");
    let pin = reaching.to_string();
    let turn = format!("{base}.turn");
    let escape = format!("{base}.escape");
    let piece = format!("{base}.piece");
    graph.nodes.push(graph::Node {
        kind: Some(node::Kind::Pin(Box::new(graph::Pin {
            name: pin.clone(),
            source: reaching.to_string(),
            native_area: EnumValue::from(graph::pin::NativeArea::AUTO),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.nodes.push(graph::Node {
        kind: Some(node::Kind::Junction(Box::new(graph::Junction {
            name: turn.clone(),
            layer: layer.to_string(),
            joint: true,
            ..Default::default()
        }))),
        ..Default::default()
    });
    let direction = |d: segment::Direction| EnumValue::from(d);
    graph.segments.push(graph::Segment {
        name: escape.clone(),
        layer: layer.to_string(),
        start: pin.clone(),
        end: turn.clone(),
        direction: direction(if up {
            segment::Direction::UP
        } else {
            segment::Direction::DOWN
        }),
        ..Default::default()
    });
    graph.segments.push(graph::Segment {
        name: piece.clone(),
        layer: layer.to_string(),
        start: turn.clone(),
        end: access.landing.clone(),
        direction: direction(if right {
            segment::Direction::RIGHT
        } else {
            segment::Direction::LEFT
        }),
        ..Default::default()
    });
    Joint {
        pin,
        escape,
        turn,
        piece,
        via: access.landing,
        kept: access.pin,
    }
}

/// A case placed, expanded and its joint added, ready to lower: the placed
/// fixture, the expansion's message with the joint, the joint's names and
/// the two straps, the keeping one first, each its name and metal.
pub struct Ready {
    pub placed: PlacedFixture,
    pub expanded: expansion_rust_proto::ledare::stick::Expanded,
    pub joint: Joint,
    pub keeping: (String, Shape),
    pub reaching: (String, Shape),
}

/// `case` placed on its block, expanded and its joint added.
pub fn ready(case: &Case) -> Ready {
    let tag = case.tag();
    let path = tmp(&format!("{tag}.stk"));
    std::fs::write(&path, diagram(case)).expect("the case's diagram");
    let desc = descriptor(case.pdk);
    let (a, b) = if case.upper_right {
        (500 + 2 * case.offset, 500)
    } else {
        (500, 500 + 2 * case.offset)
    };
    let package = gates_block_marked(
        desc.clone(),
        &[("MSA", a), ("MSB", b)],
        case.marked.devices(),
    );
    let placed = PlacedFixture::place_with(&tag, case.pdk, &desc, &package, Vec::new(), path);
    let mut expanded = placed.expand();
    let (keep_row, reach_row) = if case.upper_keeps() {
        ("upper", "lower")
    } else {
        ("lower", "upper")
    };
    let keeping = strap(&placed.rows, keep_row);
    let reaching = strap(&placed.rows, reach_row);
    let middle = |s: &Shape| {
        let r = s.rect.as_option().expect("a strap's rect");
        r.x0 + r.x1
    };
    let right = middle(&keeping.1) > middle(&reaching.1);
    let graph = expanded.graph.get_or_insert_default();
    let joint = with_joint(
        graph,
        &keeping.0,
        &reaching.0,
        &reaching.1.layer,
        // The lower join reaches up, the upper one down.
        case.upper_keeps(),
        right,
    );
    Ready {
        placed,
        expanded,
        joint,
        keeping,
        reaching,
    }
}

/// A case lowered and applied: the lowered fixture, the joint's names and
/// the two straps, each its name and metal.
pub struct Lowered {
    pub fixture: LoweredFixture,
    pub joint: Joint,
    pub keeping: (String, Shape),
    pub reaching: (String, Shape),
}

/// `ready` lowered and applied, or the lowering's refusal.
pub fn lowered(ready: Ready) -> Result<Lowered, Box<LoweringFailed>> {
    let Ready {
        placed,
        expanded,
        joint,
        keeping,
        reaching,
    } = ready;
    let name = format!("{}.stk", placed.work.0.display());
    LoweredFixture::lower_expanded(placed, &name, expanded, true).map(|fixture| Lowered {
        fixture,
        joint,
        keeping,
        reaching,
    })
}

/// A rectangle as (x0, y0, x1, y1).
pub type R = (i64, i64, i64, i64);

/// `shape`'s rectangle.
pub fn rect_of(shape: &Shape) -> R {
    let r = shape.rect.as_option().expect("a shape's rect");
    (r.x0, r.y0, r.x1, r.y1)
}

/// Whether `a` and `b` overlap or abut along a positive length.
fn touch(a: R, b: R) -> bool {
    let (ox, oy) = (a.0.max(b.0) <= a.2.min(b.2), a.1.max(b.1) <= a.3.min(b.3));
    let (px, py) = (a.0.max(b.0) < a.2.min(b.2), a.1.max(b.1) < a.3.min(b.3));
    (ox && py) || (oy && px)
}

/// The cut between the joint's metal and the wire's, metal 1 and metal 2,
/// on both PDKs.
pub const FIRST_CUT: &str = "via1";

/// What a drawn case shows: the cuts of "g" between metal 1 and metal 2,
/// by their owner; whether metal 1 of "g" joins every one of them to each
/// strap, the keeping one and the reaching one; and each cut's enclosure by
/// the union of "g"'s metal 1 and of its metal 2, on each side, left,
/// bottom, right and top, in 5 nm steps.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub stacks: BTreeMap<String, Vec<R>>,
    pub joined: (bool, bool),
    pub enclosures: Vec<(R, [i64; 4], [i64; 4])>,
}

/// What `lowered` draws of "g", its straps `keeping` and `reaching`.
pub fn drawn(lowered: &LoweredFixture, keeping: &Shape, reaching: &Shape) -> Drawn {
    let (cut, low, high) = (FIRST_CUT, "m1", "m2");
    let mut stacks: BTreeMap<String, Vec<R>> = BTreeMap::new();
    for o in &lowered.drawn.shapes {
        let s = o.shape.as_option().expect("a drawn shape");
        if s.layer == cut && s.net == "g" {
            stacks.entry(o.owner.clone()).or_default().push(rect_of(s));
        }
    }
    let on = |layer: &str| -> Vec<R> {
        lowered
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == layer && s.net == "g")
            .map(rect_of)
            .collect()
    };
    let m1 = on(low);
    let m2 = on(high);
    // Union-find over metal 1's rectangles.
    let mut parent: Vec<usize> = (0..m1.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..m1.len() {
        for j in i + 1..m1.len() {
            if touch(m1[i], m1[j]) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    let roots: Vec<usize> = (0..m1.len()).map(|i| find(&mut parent, i)).collect();
    let cuts: Vec<R> = stacks.values().flatten().copied().collect();
    let reaches = |terminal: R| -> bool {
        let at: Vec<usize> = (0..m1.len())
            .filter(|&i| touch(m1[i], terminal))
            .map(|i| roots[i])
            .collect();
        !cuts.is_empty()
            && cuts
                .iter()
                .all(|c| (0..m1.len()).any(|i| touch(m1[i], *c) && at.contains(&roots[i])))
    };
    let joined = (reaches(rect_of(keeping)), reaches(rect_of(reaching)));
    let enclosures = cuts
        .iter()
        .map(|c| (*c, enclosure(*c, &m1), enclosure(*c, &m2)))
        .collect();
    Drawn {
        stacks,
        joined,
        enclosures,
    }
}

/// Whether `r` lies within the union of `rs`, sampled on a 5 nm grid at
/// its cells' centres.
fn covered(r: R, rs: &[R]) -> bool {
    let step = 5;
    let mut x = r.0;
    while x < r.2 {
        let mut y = r.1;
        while y < r.3 {
            let (cx, cy) = (2 * x + step, 2 * y + step);
            if !rs
                .iter()
                .any(|q| 2 * q.0 <= cx && cx < 2 * q.2 && 2 * q.1 <= cy && cy < 2 * q.3)
            {
                return false;
            }
            y += step;
        }
        x += step;
    }
    true
}

/// The enclosure of `cut` by the union of `metal` on each side, left,
/// bottom, right and top, in 5 nm steps, up to 1 um.
fn enclosure(cut: R, metal: &[R]) -> [i64; 4] {
    let mut out = [0; 4];
    for (side, slot) in out.iter_mut().enumerate() {
        let mut d = 0;
        while d < 1000 {
            let n = d + 5;
            let probe = match side {
                0 => (cut.0 - n, cut.1, cut.0, cut.3),
                1 => (cut.0, cut.1 - n, cut.2, cut.1),
                2 => (cut.2, cut.1, cut.2 + n, cut.3),
                _ => (cut.0, cut.3, cut.2, cut.3 + n),
            };
            if !covered(probe, metal) {
                break;
            }
            d = n;
        }
        *slot = d;
    }
    out
}
