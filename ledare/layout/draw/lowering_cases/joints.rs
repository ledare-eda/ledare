// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Two rows' gate straps of "g", or two rows' contacts of "d", on one wire,
//! joined on one via by a joint (graph.proto's `Junction.joint`;
//! decisions/routing.md, "A joint of two rows' joins on one via is drawn as
//! one region, ..."), each graph as steps 3 and 4 of the shared-via
//! proposal's expansion emit it (proposals/done/shared_via_any_offset.md,
//! "Steps"; reaching.rs draws the expansion's own): the expansion's own
//! graph of a wire on m2 with a column beside the keeping join, that join's
//! via and access as today, and the reaching join added by hand, its pin,
//! its escape to the turn, the turn, marked, and the piece to the kept via,
//! with no access, and the column held beside both joins (`beside`). Each
//! is placed on `gates_block_marked` (`Marks::Critical` of the marked
//! devices), or of contacts on `contacts_block`, the marked contacts'
//! devices a matched group, whose mark the lowering reads as it reads any
//! (`Contact.matched`), though the expansion keeps such contacts on today's
//! rule, as a device whose other end is on a resistance-critical net marks
//! contacts that it doesn't; the two rows' spacers placing the two joins
//! `offset` apart across, lowered through production
//! `draw_lowering::lowered` and applied, and what it draws read back: the
//! via stacks of the net, the metal 1 that joins the cuts to both native
//! terminals, each cut's enclosure on each metal, the joint's region and
//! its metal 1's gaps (`faults`), and the wire's run on metal 2 from the
//! kept via to the column (`wire_spans`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use buffa::EnumValue;
use cell_rust_proto::ledare::Shape;
use graph_rust_proto::ledare::routing::{self as graph, node, segment};
use rows_cases::descriptor;

use crate::{LoweredFixture, LoweringFailed, PlacedFixture};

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

/// What a case joins: two rows' gate straps of "g", the rows' gates facing
/// the track, or two rows' contacts of "d", the drains of MD0 and MD1 of
/// `contacts_block`, the rows' sources and drains facing it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joins {
    Gates,
    Contacts,
}

impl Joins {
    /// The net that the wire joins.
    pub fn net(self) -> &'static str {
        match self {
            Joins::Gates => "g",
            Joins::Contacts => "d",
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
/// straps stand, in nm; whether the upper join keeps the via, its row's
/// spacer the longer, so that its strap stands farther from the column than
/// the lower one's; where the column stands, beside both joins; which
/// straps are marked; the cuts that the keeping join states, if any; and
/// what stands beside. Where the column stands after the joins, each row's
/// devices are written the other way round, its gate's device before its
/// spacer, so that the spacers leave the column room beside both joins
/// within the rows' ends: the case is the image of the one whose column
/// stands before them, reflected about the cell's axis. And what it joins,
/// gate straps or contacts.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub joins: Joins,
    pub pdk: &'static str,
    pub offset: i64,
    pub upper_keeps: bool,
    pub column: Column,
    pub marked: Marked,
    pub cuts: Option<&'static str>,
    pub beside: Beside,
}

impl Case {
    /// A plain case of gate straps: no cuts stated and nothing beside.
    pub fn new(
        pdk: &'static str,
        offset: i64,
        upper_keeps: bool,
        column: Column,
        marked: Marked,
    ) -> Case {
        Case {
            joins: Joins::Gates,
            pdk,
            offset,
            upper_keeps,
            column,
            marked,
            cuts: None,
            beside: Beside::Nothing,
        }
    }

    /// A plain case of contacts: no cuts stated and nothing beside.
    pub fn contacts(
        pdk: &'static str,
        offset: i64,
        upper_keeps: bool,
        column: Column,
        marked: Marked,
    ) -> Case {
        Case {
            joins: Joins::Contacts,
            ..Case::new(pdk, offset, upper_keeps, column, marked)
        }
    }

    /// Whether the keeping strap stands right of the reaching one: the
    /// right-hand join keeps where the column stands before both, the
    /// left-hand one where it stands after.
    pub fn keeping_right(&self) -> bool {
        self.column == Column::Before
    }

    /// Whether the upper join keeps the via.
    pub fn upper_keeps(&self) -> bool {
        self.upper_keeps
    }

    /// Whether each row's devices are written the other way round, its
    /// gate's device before its spacer: where the column stands after the
    /// joins.
    pub fn reversed(&self) -> bool {
        self.column == Column::After
    }

    /// Its name, which its files and messages take.
    pub fn label(&self) -> String {
        format!(
            "{}{} {} nm, the {} join keeping, the reaching {} {}, marked {:?}{}{}",
            match self.joins {
                Joins::Gates => "",
                Joins::Contacts => "contacts, ",
            },
            self.pdk,
            self.offset,
            if self.upper_keeps() { "upper" } else { "lower" },
            match self.joins {
                Joins::Gates => "strap",
                Joins::Contacts => "contact",
            },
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
            }
        )
    }

    /// A name of its files, of letters, digits and underscores.
    fn tag(&self) -> String {
        format!(
            "joint_{:?}_{}_{}_{}_{}_{:?}_{}_{:?}",
            self.joins,
            self.pdk,
            self.offset,
            if self.upper_keeps { "uk" } else { "lk" },
            if self.column == Column::Before {
                "before"
            } else {
                "after"
            },
            self.marked,
            self.cuts.unwrap_or("none"),
            self.beside
        )
    }
}

/// The diagram of `case`: two rows, each its spacer before its gate's
/// device, or before its drain's of "d", and the wire of the net on m2
/// between them with the net's column, on the keeping join alone, which
/// the expansion draws as today; and, of what stands beside, "h"'s strap
/// in a row and its wire on a track of its own to the cell's right edge.
/// Of contacts, the upper row's sources and drains face down and the lower
/// one's up, towards the track.
fn diagram(case: &Case) -> String {
    let keep = if case.upper_keeps() { "upper" } else { "lower" };
    let cuts = case
        .cuts
        .map(|c| format!(", cuts = \"{c}\""))
        .unwrap_or_default();
    let net = case.joins.net();
    let join = match case.joins {
        Joins::Gates => format!("gate({keep}, \"g\"{cuts})"),
        Joins::Contacts => format!("contacts({keep}, \"d\"{cuts})"),
    };
    let wire = match case.column {
        Column::Before => format!("wire(\"{net}\", c, {join})"),
        Column::After => format!("wire(\"{net}\", {join}, c)"),
    };
    let reach = if case.upper_keeps() { "lower" } else { "upper" };
    // The rows' devices, each row's spacer first, and where "h" stands, its
    // track's place among the rows and its column's among the columns.
    let (mut upper, mut lower) = match case.joins {
        Joins::Gates => ("MSA MG1".to_string(), "MSB MG0".to_string()),
        Joins::Contacts => ("MSA MD1".to_string(), "MSB MD0".to_string()),
    };
    assert!(
        case.joins == Joins::Gates || case.beside == Beside::Nothing,
        "{}: nothing stands beside two rows' contacts",
        case.label()
    );
    let (upper_sd, lower_sd) = match case.joins {
        Joins::Gates => ("up", "down"),
        Joins::Contacts => ("down", "up"),
    };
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
    if case.reversed() {
        for row in [&mut upper, &mut lower] {
            *row = row.split(' ').rev().collect::<Vec<_>>().join(" ");
        }
    }
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""
    gates_offset.stk with a column of the net beside its two joins, the keeping join alone on the
    wire, which the expansion draws as today: the reaching join's joint is added to its graph.
"""

layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                c := column("{net}", to = "top", pin = True),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row("{upper}", sd = "{upper_sd}"),
                {above}
                t := track({wire}),
                {below}
                lower := row("{lower}", sd = "{lower_sd}"),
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
    terminal(rows, row, Joins::Gates)
}

/// What `joins` joins of the row `row` among `placed`'s contacts, its gate
/// strap of "g" or its one contact of "d": its name and its metal.
pub fn terminal(
    rows: &placement_rust_proto::ledare::rows::Placed,
    row: &str,
    joins: Joins,
) -> (String, Shape) {
    use placed_rust_proto::ledare::rows::contact::Kind;
    let (kind, net) = match joins {
        Joins::Gates => (Kind::GATE, "g"),
        Joins::Contacts => (Kind::SD, "d"),
    };
    let placed = rows.rows.as_option().expect("the rows");
    let of: Vec<_> = placed
        .rows
        .iter()
        .find(|r| r.name == row)
        .unwrap_or_else(|| panic!("no row {row}"))
        .contacts
        .iter()
        .filter(|c| {
            c.kind.as_known() == Some(kind) && c.shape.as_option().is_some_and(|s| s.net == net)
        })
        .collect();
    let [found] = of[..] else {
        panic!("{} of {joins:?} of {net} in {row}, where one", of.len());
    };
    (
        found.name.clone(),
        found.shape.as_option().cloned().expect("a strap's metal"),
    )
}

/// The names of the joint that `graph` gains: the reaching join's pin, its
/// escape, the turn, the piece and the kept via; and the keeping strap's pin
/// and its escape to the via; and the net that it joins.
#[derive(Clone, Debug)]
pub struct Joint {
    pub net: String,
    pub pin: String,
    pub escape: String,
    pub turn: String,
    pub piece: String,
    pub via: String,
    pub kept: String,
    /// The keeping strap's escape, the access's, to the via.
    pub keeping: String,
}

/// `graph`, the expansion's of the keeping join alone, with the reaching
/// join's joint as step 3 emits it: the reaching strap `reaching`'s pin,
/// its escape on its metal, `layer`, up where `up`, to the turn, marked, and
/// the piece from the turn to the via that the keeping strap `keeping`'s
/// access lands on, right where `right`; named as the expansion names an
/// access's parts, after the wire's join of the strap; of the net `net`.
pub fn with_joint(
    graph: &mut graph::Graph,
    net: &str,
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
    let keeping = graph
        .segments
        .iter()
        .find(|s| {
            s.layer == layer
                && s.name != piece
                && (s.start == access.landing || s.end == access.landing)
        })
        .map(|s| s.name.clone())
        .expect("the keeping strap's escape to its via");
    Joint {
        net: net.to_string(),
        pin,
        escape,
        turn,
        piece,
        via: access.landing,
        kept: access.pin,
        keeping,
    }
}

/// `graph` with the wire's column held beside both joins, on the side
/// that `column` says, as the column of a wire that lists both joins stands
/// (the proposal's "Which join keeps the via"): an order of the column's via,
/// where the wire on m2 from the kept via ends, and the joint's turn, whose
/// shapes, its region among them, span the two joins across, of every
/// layer, so that the column's shapes stand beyond the turn's and the wire's
/// run on m2 from the kept via to the column passes over the reaching join.
/// The expansion of the keeping join alone holds the column beside it alone.
pub fn beside(graph: &mut graph::Graph, joint: &Joint, column: Column) {
    let station = graph
        .segments
        .iter()
        .find(|s| s.layer == "m2" && (s.start == joint.via || s.end == joint.via))
        .map(|s| {
            if s.start == joint.via {
                s.end.clone()
            } else {
                s.start.clone()
            }
        })
        .expect("the wire on m2 from the kept via to its column");
    let items = match column {
        Column::Before => vec![station, joint.turn.clone()],
        Column::After => vec![joint.turn.clone(), station],
    };
    graph.orders.push(graph::SpatialOrder {
        direction: EnumValue::from(graph::spatial_order::Direction::LEFT_TO_RIGHT),
        items,
        name: "the column beside both joins".to_string(),
        ..Default::default()
    });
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
    // The keeping row's spacer the longer, so that its strap stands
    // farther from the column.
    let (a, b) = if case.upper_keeps {
        (500 + 2 * case.offset, 500)
    } else {
        (500, 500 + 2 * case.offset)
    };
    let spacers = [("MSA", a), ("MSB", b)];
    let package = match case.joins {
        Joins::Gates => {
            let devices = case.marked.devices();
            let marks = if devices.is_empty() {
                crate::Marks::None
            } else {
                crate::Marks::Critical(devices)
            };
            crate::gates_block_marked(desc.clone(), &spacers, &marks)
        }
        // The marked contacts' devices a matched group, which the rows
        // enclose as a matched device's, with MD2, which no row places,
        // where one row's alone is marked.
        Joins::Contacts => {
            let groups: &[&[&str]] = match case.marked {
                Marked::Neither => &[],
                Marked::Both => &[&["MD0", "MD1"]],
                Marked::Upper => &[&["MD1", "MD2"]],
                Marked::Lower => &[&["MD0", "MD2"]],
            };
            crate::contacts_block(desc.clone(), &spacers, groups)
        }
    };
    let placed = PlacedFixture::place_with(&tag, case.pdk, &desc, &package, Vec::new(), path);
    let mut expanded = placed.expand();
    let (keep_row, reach_row) = if case.upper_keeps() {
        ("upper", "lower")
    } else {
        ("lower", "upper")
    };
    let keeping = terminal(&placed.rows, keep_row, case.joins);
    let reaching = terminal(&placed.rows, reach_row, case.joins);
    let middle = |s: &Shape| {
        let r = s.rect.as_option().expect("a strap's rect");
        r.x0 + r.x1
    };
    let right = middle(&keeping.1) > middle(&reaching.1);
    let graph = expanded.graph.get_or_insert_default();
    let joint = with_joint(
        graph,
        case.joins.net(),
        &keeping.0,
        &reaching.0,
        &reaching.1.layer,
        // The lower join reaches up, the upper one down.
        case.upper_keeps(),
        right,
    );
    beside(graph, &joint, case.column);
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
pub fn touch(a: R, b: R) -> bool {
    let (ox, oy) = (a.0.max(b.0) <= a.2.min(b.2), a.1.max(b.1) <= a.3.min(b.3));
    let (px, py) = (a.0.max(b.0) < a.2.min(b.2), a.1.max(b.1) < a.3.min(b.3));
    (ox && py) || (oy && px)
}

/// The cut between the joint's metal and the wire's, metal 1 and metal 2,
/// on both PDKs.
pub const FIRST_CUT: &str = "via1";

/// What a drawn case shows: the cuts of the net between metal 1 and metal
/// 2, by their owner; whether metal 1 of the net joins every one of them to
/// each strap, the keeping one and the reaching one; and each cut's
/// enclosure by the union of the net's metal 1 and of its metal 2, on each
/// side, left,
/// bottom, right and top, in 5 nm steps.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub stacks: BTreeMap<String, Vec<R>>,
    pub joined: (bool, bool),
    pub enclosures: Vec<(R, [i64; 4], [i64; 4])>,
}

/// What `lowered` draws of the net of its straps `keeping` and `reaching`.
pub fn drawn(lowered: &LoweredFixture, keeping: &Shape, reaching: &Shape) -> Drawn {
    drawn_of(lowered, keeping, reaching, None)
}

/// What `lowered` draws of the net of its straps `keeping` and `reaching`,
/// as [`drawn`] says, of the cuts of the via `via` alone where its metal 1
/// joins the straps and its cuts are enclosed, as another via of it may
/// stand beside the joint on its own strap; `stacks` holds every via's.
pub fn drawn_at(lowered: &LoweredFixture, keeping: &Shape, reaching: &Shape, via: &str) -> Drawn {
    drawn_of(lowered, keeping, reaching, Some(via))
}

/// [`drawn`], of the cuts of `only` alone where it names a via.
fn drawn_of(
    lowered: &LoweredFixture,
    keeping: &Shape,
    reaching: &Shape,
    only: Option<&str>,
) -> Drawn {
    let (cut, low, high) = (FIRST_CUT, "m1", "m2");
    let net = keeping.net.as_str();
    let mut stacks: BTreeMap<String, Vec<R>> = BTreeMap::new();
    for o in &lowered.drawn.shapes {
        let s = o.shape.as_option().expect("a drawn shape");
        if s.layer == cut && s.net == net {
            stacks.entry(o.owner.clone()).or_default().push(rect_of(s));
        }
    }
    let on = |layer: &str| -> Vec<R> {
        lowered
            .drawing
            .cell
            .shapes
            .iter()
            .filter(|s| s.layer == layer && s.net == net)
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
    let cuts: Vec<R> = stacks
        .iter()
        .filter(|(owner, _)| only.is_none_or(|via| via == owner.as_str()))
        .flat_map(|(_, cuts)| cuts.iter().copied())
        .collect();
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

/// The drawn shapes on metal 1 that `owner` owns, their rectangles.
fn owned(lowered: &LoweredFixture, owner: &str) -> Vec<R> {
    lowered
        .drawn
        .shapes
        .iter()
        .filter(|o| o.owner == owner)
        .filter_map(|o| o.shape.as_option())
        .filter(|s| s.layer == "m1")
        .map(rect_of)
        .collect()
}

/// The box of `rects`.
fn bounding(rects: &[R]) -> Option<R> {
    rects
        .iter()
        .copied()
        .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
}

/// What the drawn joint of `lowered` lacks of what makes it sound, each in
/// words (`faults`), none where it is sound:
///
/// - its region, the one shape on metal 1 that the turn owns, isn't the
///   rectangle that the drawn escape's and pad's edges give: along the
///   track from the reaching escape's outer edge to the far edge of the
///   kept via's pad on metal 1, and across it from the pad's edge on the
///   escape's side to the escape's end;
/// - the net's metal 1 as drawn, the cell's every shape of it, leaves a gap
///   or a notch narrower than metal 1's space `space` within the joint's
///   members' box, the two escapes, the piece, the pad and the region:
///   along a row or a column of the 5 nm grid, an empty run between two
///   pieces of metal shorter than the space, or two corners of the merged
///   metal facing each other diagonally nearer than it, with nothing of
///   the net between them.
pub fn faults(lowered: &LoweredFixture, joint: &Joint, space: i64) -> Vec<String> {
    let mut found = Vec::new();
    let one = |owner: &str| -> Option<R> { bounding(&owned(lowered, owner)) };
    let (Some(escape), Some(piece), Some(keeping), Some(pad)) = (
        one(&joint.escape),
        one(&joint.piece),
        one(&joint.keeping),
        one(&joint.via),
    ) else {
        return vec!["a member of the joint draws nothing on m1".to_string()];
    };
    let regions = owned(lowered, &joint.turn);
    let middle = |r: R| (r.0 + r.2, r.1 + r.3);
    // The piece runs right where the pad stands right of the escape; the
    // escape comes up where it stands below the pad.
    let right = middle(pad).0 > middle(escape).0;
    let up = middle(escape).1 < middle(pad).1;
    let wanted = (
        if right { escape.0 } else { pad.0 },
        if up { pad.1 } else { escape.1 },
        if right { pad.2 } else { escape.2 },
        if up { escape.3 } else { pad.3 },
    );
    match regions[..] {
        [region] if region == wanted => {}
        _ => found.push(format!(
            "the region {regions:?}, where the escape {escape:?} and the pad {pad:?} give \
             {wanted:?}"
        )),
    }
    let mut members = vec![escape, piece, keeping, pad];
    members.extend(regions.iter().copied());
    let Some(inside) = bounding(&members) else {
        return found;
    };
    let window = (
        inside.0 - space,
        inside.1 - space,
        inside.2 + space,
        inside.3 + space,
    );
    let metal: Vec<R> = lowered
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m1" && s.net == joint.net)
        .map(rect_of)
        .filter(|r| r.0 < window.2 && window.0 < r.2 && r.1 < window.3 && window.1 < r.3)
        .collect();
    let step = 5;
    let (nx, ny) = (
        ((window.2 - window.0) / step) as usize,
        ((window.3 - window.1) / step) as usize,
    );
    let mut filled = vec![false; nx * ny];
    for r in &metal {
        let span = |low: i64, high: i64, origin: i64, n: usize| {
            let a = ((low.max(origin) - origin) / step).max(0) as usize;
            let b = (((high - origin) + step - 1) / step).clamp(0, n as i64) as usize;
            a..b
        };
        for j in span(r.1, r.3, window.1, ny) {
            for i in span(r.0, r.2, window.0, nx) {
                filled[j * nx + i] = true;
            }
        }
    }
    let at = |i: usize, j: usize| filled[j * nx + i];
    let within = |i: usize, j: usize| {
        let (x, y) = (window.0 + i as i64 * step, window.1 + j as i64 * step);
        inside.0 <= x && x < inside.2 && inside.1 <= y && y < inside.3
    };
    // Empty runs along each row and each column, between metal on both
    // sides, shorter than the space, of a cell within the members' box.
    let mut runs =
        |count: usize, length: usize, cell: &dyn Fn(usize, usize) -> (usize, usize), axis: &str| {
            for k in 0..count {
                let mut last: Option<usize> = None;
                for t in 0..length {
                    let (i, j) = cell(k, t);
                    if !at(i, j) {
                        continue;
                    }
                    if let Some(l) = last
                        && t > l + 1
                    {
                        let gap = (t - l - 1) as i64 * step;
                        let held = (l + 1..t).any(|u| {
                            let (i, j) = cell(k, u);
                            within(i, j)
                        });
                        if gap < space && held {
                            let (i, j) = cell(k, l + 1);
                            found.push(format!(
                            "a gap of {gap} nm on m1 along {axis} at ({}, {}), under m1's space, \
                             {space} nm",
                            window.0 + i as i64 * step,
                            window.1 + j as i64 * step
                        ));
                        }
                    }
                    last = Some(t);
                }
            }
        };
    runs(ny, nx, &|k, t| (t, k), "x");
    runs(nx, ny, &|k, t| (k, t), "y");
    // Whether the point (`x`, `y`) of the grid is a corner of the merged
    // metal that faces (`sx`, `sy`): the cell on its other side filled, the
    // three on the side that it faces and beside it empty.
    let cell = |x: i64, y: i64| -> bool {
        let (i, j) = (
            (x - window.0).div_euclid(step),
            (y - window.1).div_euclid(step),
        );
        (0..nx as i64).contains(&i) && (0..ny as i64).contains(&j) && at(i as usize, j as usize)
    };
    let corner = |x: i64, y: i64, sx: i64, sy: i64| -> bool {
        let near = |dx: i64, dy: i64| {
            cell(
                if dx > 0 { x } else { x - step },
                if dy > 0 { y } else { y - step },
            )
        };
        near(-sx, -sy) && !near(sx, -sy) && !near(-sx, sy) && !near(sx, sy)
    };
    // Two corners of the merged metal facing each other diagonally, nearer
    // than the space, nothing of the net in the box between them.
    for (a, ra) in metal.iter().enumerate() {
        for rb in &metal[a + 1..] {
            let dx = (rb.0 - ra.2).max(ra.0 - rb.2);
            let dy = (rb.1 - ra.3).max(ra.1 - rb.3);
            if dx <= 0 || dy <= 0 || dx * dx + dy * dy >= space * space {
                continue;
            }
            let gap = (
                ra.2.min(rb.2),
                ra.3.min(rb.3),
                ra.0.max(rb.0),
                ra.1.max(rb.1),
            );
            let gap = (
                gap.0.min(gap.2),
                gap.1.min(gap.3),
                gap.0.max(gap.2),
                gap.1.max(gap.3),
            );
            let touches = |r: &R| r.0 < gap.2 && gap.0 < r.2 && r.1 < gap.3 && gap.1 < r.3;
            let near = gap.0 < inside.2 && inside.0 < gap.2 && gap.1 < inside.3 && inside.1 < gap.3;
            // The facing corners: of `ra` towards `rb` and of `rb` back.
            let (sx, sy) = (
                if rb.0 >= ra.2 { 1 } else { -1 },
                if rb.1 >= ra.3 { 1 } else { -1 },
            );
            let (ax, ay) = (
                if sx > 0 { ra.2 } else { ra.0 },
                if sy > 0 { ra.3 } else { ra.1 },
            );
            let (bx, by) = (
                if sx > 0 { rb.0 } else { rb.2 },
                if sy > 0 { rb.1 } else { rb.3 },
            );
            if near
                && !metal.iter().any(touches)
                && corner(ax, ay, sx, sy)
                && corner(bx, by, -sx, -sy)
            {
                found.push(format!(
                    "the corners of {ra:?} and {rb:?} on m1 {dx} by {dy} nm apart, under m1's \
                     space, {space} nm"
                ));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The cut between the wire's metal and the column's, metal 2 and metal 3,
/// on both PDKs.
pub const COLUMN_CUT: &str = "via2";

/// Each of `rects`' piece of touching rectangles, by a representative's
/// place.
pub fn pieces(rects: &[R]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for i in 0..rects.len() {
        for j in i + 1..rects.len() {
            if touch(rects[i], rects[j]) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    (0..rects.len()).map(|i| find(&mut parent, i)).collect()
}

/// Whether the drawn metal 2 of the joint's net, the cell's every shape of
/// it, runs unbroken from the kept via to the wire's column (`wire_spans`): one
/// piece of touching rectangles meets every cut of the kept via from metal
/// 1 and every cut from metal 2 up of the column's via, the wire's run from
/// its one stop to its other; or, where it doesn't, why.
pub fn wire_spans(lowered: &LoweredFixture, joint: &Joint) -> Result<(), String> {
    let cuts_of = |layer: &str, owner: Option<&str>| -> Vec<R> {
        lowered
            .drawn
            .shapes
            .iter()
            .filter(|o| owner.is_none_or(|w| o.owner == w))
            .filter_map(|o| o.shape.as_option())
            .filter(|s| s.layer == layer && s.net == joint.net)
            .map(rect_of)
            .collect()
    };
    let kept = cuts_of(FIRST_CUT, Some(&joint.via));
    let column = cuts_of(COLUMN_CUT, None);
    if kept.is_empty() || column.is_empty() {
        return Err(format!(
            "the kept via draws {} cut(s) of {FIRST_CUT} and the column {} of {COLUMN_CUT}",
            kept.len(),
            column.len()
        ));
    }
    let m2: Vec<R> = lowered
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m2" && s.net == joint.net)
        .map(rect_of)
        .collect();
    let roots = pieces(&m2);
    let under = |cut: &R| -> BTreeSet<usize> {
        (0..m2.len())
            .filter(|&i| touch(m2[i], *cut))
            .map(|i| roots[i])
            .collect()
    };
    let mut shared: Option<BTreeSet<usize>> = None;
    for cut in kept.iter().chain(&column) {
        let here = under(cut);
        shared = Some(match shared {
            None => here,
            Some(was) => was.intersection(&here).copied().collect(),
        });
    }
    if shared.is_some_and(|s| !s.is_empty()) {
        Ok(())
    } else {
        Err(format!(
            "no piece of {}'s m2 meets both the kept via's cuts {kept:?} and the column's {column:?}",
            joint.net
        ))
    }
}
