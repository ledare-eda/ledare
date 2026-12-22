// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The construction catalogue's finite-grid qualification on a PDK
//! (proposals/done/lowering_construction_choices.md, §5, layer 3): rows' gate
//! straps facing each other across a channel, two of a net, placed
//! `offset` nm apart across by the rows' spacers, joined by a site that the
//! catalogue instantiates (`constructions::site`) where the offset lies
//! within the family's envelope, and by the family's fallback, plainly,
//! beyond it, as a writer of the graph would; each placement lowered by
//! production `draw_lowering::lowered` and finished by production
//! `draw_finishing::checked`, its rows placed again in the process for each
//! placement from the diagram's declarations (`PlacedFixture::again`).
//!
//! The block (`package`) is finished whole: every source on "vss", which
//! a ring of taps joins, the spacers diode-connected each on a net of its
//! own, a device of each joined net diode-connected so that the net reaches
//! "vss" through its channel, and the net a port pinned on its track where
//! the family keeps one (`Family::OnTrack`). Stick's expansion runs once
//! per configuration, on a diagram that wires each joined net as a two-join
//! wire, whose items the harness strips: the sites, or the fallbacks, are
//! the graph's only routing between the straps. A pair of sites
//! (`Pairing`) stands side by side in one channel, or in two channels of
//! four rows, the second the first's image under the pairing's transform,
//! the graph's correspondence pairing their pins and tracks and the
//! catalogue the sites (`constructions::images`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use buffa::{EnumValue, Message};
use cell_rust_proto::ledare::{Library, Shape};
use circuit_rust_proto::ledare::Package;
use constructions::{Access, Bindings};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, Group as DeclaredGroup, Net as DeclaredNet, declared_intent,
};
use draw_lowering::Said;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::{self as graph, boundary, segment};
use lowering_rust_proto::ledare::lowering;
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placement_rust_proto::ledare::rows::Placed;
use procedural_finish::netlist::Netlist;
use rows_cases::declared::{ground, input};
use rows_cases::descriptor;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as StatementKind;
use statements_rust_proto::ledare::two_cuts::Axis as CutsAxis;
use statements_rust_proto::ledare::{Statement, TwoCuts};
use tech::Tech;

use crate::{LoweredFixture, PlacedFixture, mos_pins};

/// The family that joins the two straps: a wire of the two joins alone, or
/// one that keeps a track of its own, pinned at the cell's edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    Direct,
    OnTrack,
}

impl Family {
    pub fn name(self) -> &'static str {
        match self {
            Family::Direct => constructions::DIRECT,
            Family::OnTrack => constructions::ON_TRACK,
        }
    }
}

/// Which strap of the first pair stands right of the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Orientation {
    UpperRight,
    LowerRight,
}

/// Which straps are a matched device's (`Contact.matched`), of a single
/// pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marked {
    Neither,
    Upper,
    Lower,
    Both,
}

impl Marked {
    /// The devices of "g" diode-connected on it: of one marked strap its
    /// device, which carries the current of "g" stated resistance-critical,
    /// else MG0, so that "g" reaches "vss" through a channel. Both straps
    /// are marked as a matched group's, of their two devices alike.
    pub fn diodes(self) -> &'static [&'static str] {
        match self {
            Marked::Neither | Marked::Lower | Marked::Both => &["MG0"],
            Marked::Upper => &["MG1"],
        }
    }
}

/// The cuts that the statements ask of the joins' vias, by the sites' via
/// slots: none; one cut at both; two along x, or along y, at both; two along
/// x at the upper join alone; and two along x at the upper join and along y
/// at the lower, which leaves a via each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Cuts {
    Free,
    One,
    TwoX,
    TwoY,
    OneSided,
    Conflicting,
}

/// What stands beside a single pair of joins: nothing; a strap of "h" in
/// the upper row wired on a track below the channel to the cell's right
/// edge, so that its escape on metal 1 crosses the channel; or, as PR
/// #320's cramped case, a strap of "h" in the lower row beside the lower
/// join, wired on a track above the channel, so that its escape crosses
/// the track beside the lower join.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Neighbour {
    Clear,
    Crossing,
    Cramped,
}

/// One pair of joins, or two pairs: side by side in one channel, as two
/// independent sites or each the other's image across x; or in two
/// channels of four rows, the second the first's image across y, the four
/// rows' tracks paired as `mirror_y(columns = {c1: c2, d1: d2})` pairs
/// columns, or by a half turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pairing {
    Single,
    Adjacent,
    MirrorX,
    MirrorY,
    HalfTurn,
}

impl Pairing {
    /// The transform that pairs the two sites, if one does.
    pub fn transform(self) -> Option<Transform> {
        match self {
            Pairing::MirrorX => Some(Transform::MIRROR_X),
            Pairing::MirrorY => Some(Transform::MIRROR_Y),
            Pairing::HalfTurn => Some(Transform::HALF_TURN),
            Pairing::Single | Pairing::Adjacent => None,
        }
    }

    /// Whether its rows are four, two channels.
    fn four_rows(self) -> bool {
        matches!(self, Pairing::MirrorY | Pairing::HalfTurn)
    }
}

/// One configuration of the matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Config {
    pub pdk: &'static str,
    pub family: Family,
    pub orientation: Orientation,
    pub marked: Marked,
    pub cuts: Cuts,
    pub neighbour: Neighbour,
    pub pairing: Pairing,
}

impl Config {
    /// Its name, which its messages take.
    pub fn label(&self) -> String {
        format!(
            "{} {:?} {:?} marked {:?} cuts {:?} {:?} {:?}",
            self.pdk,
            self.family,
            self.orientation,
            self.marked,
            self.cuts,
            self.neighbour,
            self.pairing
        )
    }

    /// A name of its files, of letters, digits and underscores.
    fn tag(&self) -> String {
        format!(
            "cq_{}_{:?}_{:?}_{:?}_{:?}_{:?}_{:?}",
            self.pdk,
            self.family,
            self.orientation,
            self.marked,
            self.cuts,
            self.neighbour,
            self.pairing
        )
    }

    /// Its joins, each a site of its own.
    fn joins(&self) -> Vec<Join> {
        match self.pairing {
            Pairing::Single => vec![Join {
                site: "g.joins",
                net: "g",
                upper: ("upper", "MG1"),
                lower: ("lower", "MG0"),
                track: "t",
                right_edge: false,
            }],
            Pairing::Adjacent | Pairing::MirrorX => vec![
                Join {
                    site: "g1.joins",
                    net: "g1",
                    upper: ("upper", "MG1"),
                    lower: ("lower", "MG0"),
                    track: "t",
                    right_edge: false,
                },
                Join {
                    site: "g2.joins",
                    net: "g2",
                    upper: ("upper", "MG3"),
                    lower: ("lower", "MG2"),
                    track: "t",
                    right_edge: true,
                },
            ],
            Pairing::MirrorY | Pairing::HalfTurn => vec![
                Join {
                    site: "g1.joins",
                    net: "g1",
                    upper: ("r1", "MG1"),
                    lower: ("r2", "MG0"),
                    track: "t1",
                    right_edge: false,
                },
                Join {
                    site: "g2.joins",
                    net: "g2",
                    upper: ("r3", "MG2"),
                    lower: ("r4", "MG3"),
                    track: "t2",
                    right_edge: self.pairing == Pairing::HalfTurn,
                },
            ],
        }
    }
}

/// A pair of joins: its site's name, its net, its upper and lower straps'
/// rows and devices, its wire's track in the diagram, and the edge that its
/// track runs to where the family keeps one.
#[derive(Clone, Copy, Debug)]
struct Join {
    site: &'static str,
    net: &'static str,
    upper: (&'static str, &'static str),
    lower: (&'static str, &'static str),
    track: &'static str,
    right_edge: bool,
}

/// The neighbour's wire of "h" in the diagram (`Neighbour`), and what the
/// name of each of its items starts with, by which a conflict names it.
const NEIGHBOUR: &str = "w_h";
const NEIGHBOUR_ITEMS: &str = "w_h/";

impl Join {
    /// Its wire's name in the diagram of `family`, which starts its items'
    /// names: its label where the family keeps a track, as its port takes
    /// it, else its track's label and its net.
    fn wire(&self, family: Family) -> String {
        match family {
            Family::Direct => format!("{}.{}", self.track, self.net),
            Family::OnTrack => format!("w_{}", self.net),
        }
    }

    /// The device diode-connected on its net, which carries its current.
    fn diodes(&self, config: &Config) -> Vec<&'static str> {
        if config.pairing == Pairing::Single {
            config.marked.diodes().to_vec()
        } else {
            vec![self.lower.1]
        }
    }

    /// The names of its track's nodes and segment.
    fn track_names(&self) -> (String, String, String) {
        (
            format!("{}.edge", self.net),
            format!("{}.end", self.net),
            format!("{}.track", self.net),
        )
    }
}

/// A diagram's strap of `net` from its contact in `row` to its gate strap
/// there, a diode's.
fn strapped(net: &str, row: &str) -> String {
    format!("strap(\"{net}\", contacts({row}, \"{net}\"), gate({row}, \"{net}\")),")
}

/// The diagram of `config`: its rows, each spacer beside a gate's device,
/// inside a ring of taps of "vss" whose rails take the rows' sources and
/// drains, each spacer's drain and each diode's strapped to its gate, and
/// each joined net's two-join wire across its channel; with "h"'s strap
/// and wire where something stands beside.
fn diagram(config: &Config) -> String {
    let joins = config.joins();
    let mut straps: Vec<String> = Vec::new();
    for join in &joins {
        for diode in join.diodes(config) {
            let row = if diode == join.upper.1 {
                join.upper.0
            } else {
                join.lower.0
            };
            let net = join.net;
            straps.push(strapped(net, row));
        }
    }
    // A wire of the two joins alone, or, of the family that keeps a track,
    // one to the cell's edge that the harness's track takes, its pin, so
    // that the expansion makes the run whose orders hold the track there.
    let mut ports: Vec<String> = vec!["port(\"vss\", ground),".to_string()];
    let wire = |j: &Join, ports: &mut Vec<String>| {
        let (label, to) = match config.family {
            Family::Direct => (String::new(), String::new()),
            Family::OnTrack => {
                let name = j.wire(config.family);
                let side = if j.right_edge { "right" } else { "left" };
                ports.push(format!("port(\"{}\", {name}),", j.net));
                (format!("{name} := "), format!(", to = [\"{side}\"]"))
            }
        };
        format!(
            "{label}wire(\"{n}\", gate({u}, \"{n}\"), gate({l}, \"{n}\"){to})",
            n = j.net,
            u = j.upper.0,
            l = j.lower.0
        )
    };
    let h = |row: &str, ports: &mut Vec<String>| {
        ports.push(format!("port(\"h\", edge_part({NEIGHBOUR}, \"right\")),"));
        format!("h := track({NEIGHBOUR} := wire(\"h\", gate({row}, \"h\"), to = [\"right\"])),")
    };
    let (rows, ends) = if config.pairing.four_rows() {
        for (row, spacer) in [("r1", "sa"), ("r2", "sb"), ("r3", "sd"), ("r4", "sc")] {
            straps.push(strapped(spacer, row));
        }
        let (r3, r4) = if config.pairing == Pairing::HalfTurn {
            ("MG2 MSD", "MG3 MSC")
        } else {
            ("MSD MG2", "MSC MG3")
        };
        let w1 = wire(&joins[0], &mut ports);
        let w2 = wire(&joins[1], &mut ports);
        (
            format!(
                r#"top := rail("vss", contacts(r1, "vss")),
                r1 := row("MSA MG1", sd = "up"),
                t1 := track({w1}),
                r2 := row("MSB MG0", sd = "down"),
                mid := rail("vss", contacts(r2, "vss"), contacts(r3, "vss")),
                r3 := row("{r3}", sd = "up"),
                t2 := track({w2}),
                r4 := row("{r4}", sd = "down"),
                ground := rail("vss", contacts(r4, "vss"), ring = top),"#,
            ),
            "top, r1, r2, mid, r3, r4, ground",
        )
    } else {
        let (upper, lower, above, below, track) = match config.pairing {
            Pairing::Single => {
                for (row, spacer) in [("upper", "sa"), ("lower", "sb")] {
                    straps.push(strapped(spacer, row));
                }
                let (upper, lower, above, below) = match config.neighbour {
                    Neighbour::Clear => ("MSA MG1", "MSB MG0", String::new(), String::new()),
                    Neighbour::Crossing => (
                        "MSA MH0 MG1",
                        "MSB MG0",
                        String::new(),
                        h("upper", &mut ports),
                    ),
                    Neighbour::Cramped => (
                        "MSA MG1",
                        "MSB MG0 MH0",
                        h("lower", &mut ports),
                        String::new(),
                    ),
                };
                (upper, lower, above, below, wire(&joins[0], &mut ports))
            }
            _ => {
                for (row, spacer) in [
                    ("upper", "sa"),
                    ("upper", "sc"),
                    ("lower", "sb"),
                    ("lower", "sd"),
                ] {
                    straps.push(strapped(spacer, row));
                }
                let w1 = wire(&joins[0], &mut ports);
                let w2 = wire(&joins[1], &mut ports);
                (
                    "MG1 MSA MSC MG3",
                    "MG0 MSB MSD MG2",
                    String::new(),
                    String::new(),
                    format!("{w1}, {w2}"),
                )
            }
        };
        (
            format!(
                r#"top := rail("vss", contacts(upper, "vss")),
                upper := row("{upper}", sd = "up"),
                {above}
                t := track({track}),
                {below}
                lower := row("{lower}", sd = "down"),
                ground := rail("vss", contacts(lower, "vss"), ring = top),"#
            ),
            "top, upper, lower, ground",
        )
    };
    let straps = straps.join("\n                ");
    let ports = ports.join("\n            ");
    format!(
        r#"# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""
    Rows' gate straps across a channel, each joined net's two, spacers beside them, inside a ring
    of taps that takes every source and drain: the construction catalogue's qualification, whose
    graph of each joined net the site or its fallback replaces.
"""

layout(
    frames = [
        frame(
            columns = [
                left_end({ends}),
                right_end({ends}),
            ],
            rows = [
                {rows}
            ],
            straps = [
                {straps}
            ],
        ),
    ],
    interface = interface(
        ports = [
            {ports}
        ],
    ),
)
"#
    )
}

/// The spacers' gate lengths, by their device, with the "A" spacers, of the
/// first pair's upper row and its image, `500 + a` long and the "B"
/// spacers, of its lower row and its image, `500 + b`.
fn spacer_lengths(config: &Config, (a, b): (i64, i64)) -> Vec<(&'static str, &'static str, i64)> {
    let mut found = vec![("MSA", "sa", 500 + a), ("MSB", "sb", 500 + b)];
    if config.pairing != Pairing::Single {
        found.extend([("MSC", "sc", 500 + a), ("MSD", "sd", 500 + b)]);
    }
    found
}

/// `config`'s block with the spacers lengthened by `lengthened`
/// (`spacer_lengths`): every source and bulk on "vss"; each joined net's
/// two devices on it, its diodes (`Join::diodes`) diode-connected and the
/// others' drains on "vss"; of a single pair, "g" stated resistance-critical
/// where one strap is marked, MG0 and MG1 a matched group where both are;
/// MH0, where it stands, on "h", its drain on "vss"; and the spacers
/// diode-connected, each on a net of its own.
pub fn package(desc: &PdkDescriptor, config: &Config, lengthened: (i64, i64)) -> Package {
    let classes = Pdk::new(desc.clone()).expect("pdk classes");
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
    let mut ports = vec![ground("vss")];
    for join in config.joins() {
        let diodes = join.diodes(config);
        for device in [join.lower.1, join.upper.1] {
            let drain = if diodes.contains(&device) {
                join.net
            } else {
                "vss"
            };
            netlist
                .place_device(device, nmos(500), &mos_pins(drain, join.net, "vss", "vss"))
                .expect(device);
        }
        if config.family == Family::OnTrack {
            ports.push(input(join.net));
        }
    }
    if config.neighbour != Neighbour::Clear {
        netlist
            .place_device("MH0", nmos(500), &mos_pins("vss", "h", "vss", "vss"))
            .expect("MH0");
        ports.push(input("h"));
    }
    for (name, net, length) in spacer_lengths(config, lengthened) {
        netlist
            .place_device(name, nmos(length), &mos_pins(net, net, "vss", "vss"))
            .expect(name);
    }
    // One marked strap's device carries the current of "g", stated
    // resistance-critical; both straps' devices are a matched group of the
    // same well: the rows enclose each as a matched device's.
    if config.marked == Marked::Both {
        let group = DeclaredIntent {
            intent: Some(declared_intent::Intent::Group(Box::new(DeclaredGroup {
                kind: "same_well".into(),
                members: vec!["MG0".into(), "MG1".into()],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let expanded = procedural_finish::intents::expand(&group).expect("the group");
        netlist.add_intents(&expanded);
    } else if config.marked != Marked::Neither {
        let critical = DeclaredIntent {
            intent: Some(declared_intent::Intent::ResistanceCritical(Box::new(
                DeclaredNet {
                    net: "g".into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        };
        let expanded = procedural_finish::intents::expand(&critical).expect("g");
        netlist.add_intents(&expanded);
    }
    netlist.build("fixture", &ports).expect("the block")
}

/// The working directory's file `name`.
fn tmp(name: &str) -> PathBuf {
    std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(name)
}

/// `expanded` without the items in `names`, its sites and copper groups
/// among them, and without every item of its graph, provenance, frames and
/// statements that names one.
fn stripped(expanded: &mut Expanded, names: &BTreeSet<String>) {
    let graph = expanded.graph.get_or_insert_default();
    let named = |n: &str| names.contains(n);
    graph.nodes.retain(|n| !named(node_name(n)));
    graph.segments.retain(|s| !named(&s.name));
    graph.accesses.retain(|a| !named(&a.name));
    graph.sites.retain(|s| !named(&s.name));
    graph.copper_groups.retain(|g| !named(&g.name));
    expanded.constructions.retain(|c| !named(c));
    for order in &mut graph.orders {
        order.items.retain(|i| !named(i));
    }
    graph.orders.retain(|o| o.items.len() >= 2);
    graph.exports.retain(|e| !named(&e.segment));
    graph.withins.retain(|w| !named(&w.item));
    graph
        .distances
        .retain(|d| !named(&d.first) && !named(&d.second));
    for c in &mut graph.correspondences {
        c.pairs.retain(|p| !named(&p.first) && !named(&p.second));
    }
    expanded.provenance.retain(|o| !named(&o.name));
    for frame in &mut expanded.frames {
        for t in &mut frame.tracks {
            t.wires.retain(|w| !w.stops.iter().any(|n| named(n)));
        }
        for c in &mut frame.columns {
            c.nodes.retain(|n| !named(n));
        }
    }
    expanded.statements.retain(|s| {
        let text = format!("{s:?}");
        !names.iter().any(|n| text.contains(&format!("\"{n}\"")))
    });
}

fn node_name(node: &graph::Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(p)) => &p.name,
        Some(Kind::Junction(j)) => &j.name,
        Some(Kind::Via(v)) => &v.name,
        Some(Kind::Boundary(b)) => &b.name,
        None => "",
    }
}

/// The gate strap of `net` in the row `row` among `rows`' contacts: its
/// name and its metal.
fn strap(rows: &Placed, row: &str, net: &str) -> (String, Shape) {
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
    let placed = rows.rows.as_option().expect("the rows");
    let of: Vec<_> = placed
        .rows
        .iter()
        .find(|r| r.name == row)
        .unwrap_or_else(|| panic!("no row {row}"))
        .contacts
        .iter()
        .filter(|c| {
            c.kind.as_known() == Some(ContactKind::GATE)
                && c.shape.as_option().is_some_and(|s| s.net == net)
        })
        .collect();
    let [found] = of[..] else {
        panic!("{} gate straps of {net} in {row}, where one", of.len());
    };
    (
        found.name.clone(),
        found.shape.as_option().cloned().expect("a strap's metal"),
    )
}

/// The strap's middle, twice, across.
fn twice_middle(s: &Shape) -> i64 {
    let r = s.rect.as_option().expect("a strap's rect");
    r.x0 + r.x1
}

/// The first join's straps' offset in `rows`, the upper's x less the
/// lower's.
fn first_offset(config: &Config, rows: &Placed) -> i64 {
    let join = config.joins()[0];
    let (_, upper) = strap(rows, join.upper.0, join.net);
    let (_, lower) = strap(rows, join.lower.0, join.net);
    (twice_middle(&upper) - twice_middle(&lower)) / 2
}

/// A configuration placed and expanded once with its spacers alike, its
/// expansion stripped of the joined wires (`stripped`), ready to place
/// again at each offset (`at`).
pub struct Prepared {
    pub config: Config,
    pub desc: PdkDescriptor,
    pub tech: Tech,
    placed: PlacedFixture,
    base: Expanded,
    /// The orders of the expansion that named the wires' items, each with
    /// the join of each item that it named, by its place: each that the
    /// join's track takes, where the family keeps one.
    orders: Vec<(graph::SpatialOrder, BTreeMap<usize, usize>)>,
    /// The first join's straps' offset with the spacers alike, the upper's
    /// x less the lower's, in nm.
    pub skew: i64,
    /// How far the first join's upper strap moves right of its lower one as
    /// the "A" spacers lengthen by 100 nm, in nm.
    pub slope: i64,
    /// The escape layer's pitch, its least width and space, in nm.
    pub pitch: i64,
}

/// `config` placed and expanded with its spacers alike, and placed again
/// with its "A" spacers 100 nm longer, to measure how the spacers move the
/// straps.
pub fn prepare(config: &Config) -> Prepared {
    let tag = config.tag();
    let path = tmp(&format!("{tag}.stk"));
    std::fs::write(&path, diagram(config)).expect("the configuration's diagram");
    let desc = descriptor(config.pdk);
    let alike = package(&desc, config, (0, 0));
    let placed = PlacedFixture::place_with(&tag, config.pdk, &desc, &alike, Vec::new(), path);
    let skew = first_offset(config, &placed.rows);
    let longer = placed.again(&format!("{tag}_slope"), &package(&desc, config, (100, 0)));
    let slope = first_offset(config, &longer.rows) - skew;
    assert!(
        slope != 0,
        "{}: the spacers don't move the straps",
        config.label()
    );
    let mut base = placed.expand();
    // Each joined wire's own items, which its name starts (`w_g/`, `t.g/`):
    // not the straps' pins, nor the diodes' straps.
    let joins = config.joins();
    // Of the wire's run, its ends' nodes and their holds too (`w_g.left`,
    // `w_g.left/<pin>`).
    let join_of = |name: &str| {
        joins.iter().position(|j| {
            name.strip_prefix(&j.wire(config.family))
                .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('.'))
        })
    };
    // Of the expansion's own construction of a joined wire's straps, its
    // site, slots and alternatives' items too, which the harness writes
    // again as its own.
    let names: BTreeSet<String> = {
        let graph = base.graph.as_option().expect("a graph");
        let site_items = graph.sites.iter().flat_map(|site| {
            std::iter::once(site.name.clone())
                .chain(site.slots.iter().cloned())
                .chain(site.alternatives.iter().flat_map(|a| {
                    a.nodes
                        .iter()
                        .map(|n| node_name(n).to_string())
                        .chain(a.segments.iter().map(|s| s.name.clone()))
                        .chain(a.accesses.iter().map(|x| x.name.clone()))
                        .chain(a.copper_groups.iter().map(|g| g.name.clone()))
                }))
        });
        graph
            .nodes
            .iter()
            .map(|n| node_name(n).to_string())
            .chain(graph.segments.iter().map(|s| s.name.clone()))
            .chain(graph.accesses.iter().map(|a| a.name.clone()))
            .chain(graph.copper_groups.iter().map(|g| g.name.clone()))
            .chain(graph.distances.iter().map(|d| d.name.clone()))
            .chain(site_items)
            .filter(|n| join_of(n).is_some())
            .collect()
    };
    // One left in would route its straps beside the harness's own site.
    for (k, join) in joins.iter().enumerate() {
        assert!(
            names.iter().any(|n| join_of(n) == Some(k)),
            "{}: the expansion names no item of the wire {}",
            config.label(),
            join.wire(config.family)
        );
    }
    let orders = base
        .graph
        .as_option()
        .expect("a graph")
        .orders
        .iter()
        .filter_map(|o| {
            let at: BTreeMap<usize, usize> = o
                .items
                .iter()
                .enumerate()
                .filter(|(_, i)| names.contains(*i))
                .filter_map(|(k, i)| join_of(i).map(|j| (k, j)))
                .collect();
            (!at.is_empty()).then(|| (o.clone(), at))
        })
        .collect();
    stripped(&mut base, &names);
    let tech = Tech::new(desc.clone()).expect("the PDK's rules");
    let (_, upper) = strap(&placed.rows, joins[0].upper.0, joins[0].net);
    let pitch = tech.width(&upper.layer).expect("a width")
        + tech.space(&upper.layer, None).expect("a space");
    Prepared {
        config: *config,
        desc,
        tech,
        placed,
        base,
        orders,
        skew,
        slope,
        pitch,
    }
}

/// What a placement drew: the alternatives that the lowering chose, or the
/// fallbacks' names where the offset lies beyond the envelope, the sites'
/// joined by "+"; the first join's straps' offset as placed; the finished
/// cells; and the time of each step.
pub struct Finished {
    pub chosen: String,
    pub placed_offset: i64,
    pub library: Library,
    /// Seconds spent placing the rows, lowering and applying, and
    /// finishing.
    pub seconds: [f64; 3],
}

/// Why a placement did not finish: a lowering constraint conflict, carrying
/// its structured [`lowering::Conflict`] alongside the formatted message, or
/// any other failure (a work limit, an unproven separation, a request/fault
/// refusal, a conflictless `Held` error, `said`, `finish`, or an unreachable
/// offset).
#[derive(Clone, Debug)]
pub enum Failed {
    Conflict {
        conflict: Box<lowering::Conflict>,
        text: String,
    },
    Other(String),
}

impl Failed {
    /// The human-readable refusal message.
    pub fn text(&self) -> &str {
        match self {
            Failed::Conflict { text, .. } | Failed::Other(text) => text,
        }
    }
}

/// Whether `row` references `needle` in its structured routing-object names,
/// variable terms, source, or reason (ruled-out site orders record the pair's
/// items in `reason` while putting the site name in `names`).
fn row_references(row: &lowering::ConflictRow, needle: &str) -> bool {
    row.names.iter().any(|n| n.contains(needle))
        || row.terms.iter().any(|t| t.variable.contains(needle))
        || row.source.contains(needle)
        || row.reason.contains(needle)
}

/// Whether `conflict` has a non-empty, non-stopped set of rows, and if
/// `needle` is given, at least one row referencing it.
fn clean_conflict(conflict: &lowering::Conflict, needle: Option<&str>) -> bool {
    conflict.stopped.is_empty()
        && !conflict.rows.is_empty()
        && needle.is_none_or(|n| conflict.rows.iter().any(|r| row_references(r, n)))
}

/// The exclusion text that `site_locals::dead_or_fatal` records when a local
/// alternative is ruled out by its own geometric constraints (as distinct from
/// a structural / malformed-alternative refusal).
const GEOMETRIC_EXCLUSION: &str = "contradictory constraints";

/// Whether `alternative` is cleanly explained: either excluded before the
/// joint solve by its own geometric constraints (with no conflict), or backed
/// by a non-stopped, non-empty per-alternative conflict.
fn clean_alternative(alternative: &lowering::AlternativeConflict) -> bool {
    if !alternative.excluded.is_empty() {
        return alternative.excluded == GEOMETRIC_EXCLUSION
            && alternative.conflict.as_option().is_none();
    }
    alternative
        .conflict
        .as_option()
        .is_some_and(|c| clean_conflict(c, None))
}

/// Whether `sites.alternatives` covers every alternative of `family` once.
fn covers_family_alternatives(sites: &lowering::SiteConflict, family_name: &str) -> bool {
    let family = constructions::family(family_name).expect("the family");
    if sites.alternatives.len() != family.alternatives.len() {
        return false;
    }
    let expected: BTreeSet<&str> = family
        .alternatives
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    let actual: BTreeSet<&str> = sites
        .alternatives
        .iter()
        .map(|a| a.alternative.as_str())
        .collect();
    actual == expected
}

/// Whether `alternative` implicates `needle`, either in its exclusion reason
/// or in its per-alternative conflict rows.
fn alternative_references(alternative: &lowering::AlternativeConflict, needle: &str) -> bool {
    alternative.excluded.contains(needle)
        || alternative
            .conflict
            .as_option()
            .is_some_and(|c| clean_conflict(c, Some(needle)))
}

/// Whether a live (non-excluded) alternative's conflict in a neighbour case
/// has an expected cause: either it implicates the neighbour's wire, or
/// it is `two_vias` failing between its own two vias while the straps stand
/// closer than two vias fit.
fn neighbour_alternative_explained(alternative: &lowering::AlternativeConflict) -> bool {
    if !clean_alternative(alternative) {
        return false;
    }
    if !alternative.excluded.is_empty() {
        return true;
    }
    alternative_references(alternative, NEIGHBOUR_ITEMS)
        || (alternative.alternative == "two_vias"
            && alternative_references(alternative, "g.joins.two_vias."))
}

/// Whether `failure` of `config` at an offset that `opens` the site proves
/// that no construction exists, rather than a dead zone or a budget stop:
/// - `Failed::Other` (work limits, unproven proofs, faults, finish refusals,
///   mispositioned placements) is never accepted;
/// - any stopped outer or per-alternative conflict narrowing is rejected;
/// - for [`Cuts::Conflicting`], the offset must be inside the envelope, the
///   conflict must implicate the site (`g.joins`) with `two_vias` as its lone
///   offered alternative cleanly explained and referencing `g.joins.two_vias.`;
/// - for [`Family::OnTrack`] with [`Neighbour::Crossing`] or
///   [`Neighbour::Cramped`]:
///   - inside the envelope (`opens == true`), `conflict.sites` must be present
///     for `g.joins` and cover every alternative of `opposing_joins_on_track`,
///     each either geometrically excluded (`"contradictory constraints"`) or
///     backed by a clean conflict implicating the neighbour's wire (or `g.joins.two_vias.`
///     for `two_vias`), with at least one naming the neighbour's wire;
///   - past the envelope (`opens == false`), `conflict.sites` must be unset
///     and the plain conflict must implicate the neighbour's wire;
/// - all other configurations accept no conflict.
pub fn no_construction(config: &Config, opens: bool, failure: &Failed) -> bool {
    let Failed::Conflict { conflict, .. } = failure else {
        return false;
    };
    if !clean_conflict(conflict, None) {
        return false;
    }
    if config.cuts == Cuts::Conflicting {
        if !opens {
            return false;
        }
        let Some(sites) = conflict.sites.as_option() else {
            return false;
        };
        if sites.site != "g.joins" || sites.alternatives.len() != 1 {
            return false;
        }
        let only = &sites.alternatives[0];
        return only.alternative == "two_vias"
            && clean_alternative(only)
            && (alternative_references(only, "g.joins.two_vias.")
                || clean_conflict(conflict, Some("g.joins.two_vias.")));
    }
    if config.family == Family::OnTrack && config.neighbour != Neighbour::Clear {
        if opens {
            let Some(sites) = conflict.sites.as_option() else {
                return false;
            };
            if sites.site != "g.joins"
                || !covers_family_alternatives(sites, constructions::ON_TRACK)
            {
                return false;
            }
            if !sites
                .alternatives
                .iter()
                .all(neighbour_alternative_explained)
            {
                return false;
            }
            return clean_conflict(conflict, Some(NEIGHBOUR_ITEMS))
                || sites
                    .alternatives
                    .iter()
                    .any(|a| alternative_references(a, NEIGHBOUR_ITEMS));
        }
        return conflict.sites.as_option().is_none()
            && clean_conflict(conflict, Some(NEIGHBOUR_ITEMS));
    }
    false
}

/// Checks that the infeasible offsets of a whole-grid unit of `config` form
/// the expected single interval with drawn placements on the expected sides:
/// - for [`Cuts::Conflicting`], `infeasible` must be a strict prefix of
///   `offsets`, at least one offset must draw, and the last offset must draw;
/// - for [`Family::OnTrack`] with a neighbour, if `infeasible` is non-empty,
///   it must be a single contiguous interior slice of `offsets` with both the
///   first and last offsets drawn;
/// - for all other configurations, `infeasible` must be empty.
pub fn validate_infeasible(
    config: &Config,
    offsets: &[i64],
    chosen: &BTreeMap<i64, String>,
    infeasible: &[i64],
) -> Vec<String> {
    let mut errors = Vec::new();
    let label = config.label();
    if offsets.is_empty() {
        return errors;
    }
    let first = offsets[0];
    let last = *offsets.last().expect("non-empty offsets");
    if config.cuts == Cuts::Conflicting {
        if chosen.is_empty() {
            errors.push(format!("{label}: conflicting cuts drew no offset at all"));
            return errors;
        }
        if !chosen.contains_key(&last) {
            errors.push(format!(
                "{label}: conflicting cuts did not draw at the end of the grid ({last} nm)"
            ));
        }
        if !offsets.starts_with(infeasible) {
            errors.push(format!(
                "{label}: conflicting cuts infeasible offsets {infeasible:?} are not a \
                 contiguous prefix of the grid"
            ));
        }
        if let Some(&first_drawn) = chosen.keys().next()
            && infeasible.iter().any(|&o| o >= first_drawn)
        {
            errors.push(format!(
                "{label}: conflicting cuts had an infeasible offset at or past the first drawn \
                 offset ({first_drawn} nm)"
            ));
        }
        return errors;
    }
    if config.family == Family::OnTrack && config.neighbour != Neighbour::Clear {
        if infeasible.is_empty() {
            return errors;
        }
        let contiguous = offsets
            .iter()
            .position(|&o| o == infeasible[0])
            .is_some_and(|start| offsets.get(start..start + infeasible.len()) == Some(infeasible));
        if !contiguous {
            errors.push(format!(
                "{label}: infeasible offsets {infeasible:?} do not form a single contiguous \
                 interval"
            ));
        }
        if !chosen.contains_key(&first) {
            errors.push(format!(
                "{label}: expected a drawn placement before the infeasible interval at {first} nm"
            ));
        }
        if !chosen.contains_key(&last) {
            errors.push(format!(
                "{label}: expected a drawn placement after the infeasible interval at {last} nm"
            ));
        }
        return errors;
    }
    if !infeasible.is_empty() {
        errors.push(format!(
            "{label}: unexpected infeasible offsets {infeasible:?}"
        ));
    }
    errors
}

/// Whether `config` must stay as one whole-grid unit (not split into chunks)
/// so its infeasible interval and both drawn sides are checked together.
pub fn whole_unit(config: &Config) -> bool {
    config.cuts == Cuts::Conflicting
        || (config.family == Family::OnTrack && config.neighbour != Neighbour::Clear)
}

/// Partitions `unit_lengths` (the offset count of each unit) across `total`
/// shards and returns the unit indices assigned to `index`, keeping chunked
/// units of the same configuration contiguous while giving whole-grid units
/// dedicated shards when enough shards exist so no shard is overloaded.
pub fn shard_units(unit_lengths: &[usize], chunk: usize, index: usize, total: usize) -> Vec<usize> {
    if total <= 1 {
        return (0..unit_lengths.len()).collect();
    }
    let whole: Vec<usize> = unit_lengths
        .iter()
        .enumerate()
        .filter_map(|(i, &len)| (len > chunk).then_some(i))
        .collect();
    let chunked: Vec<usize> = unit_lengths
        .iter()
        .enumerate()
        .filter_map(|(i, &len)| (len <= chunk).then_some(i))
        .collect();
    if whole.len() < total {
        if index < whole.len() {
            return vec![whole[index]];
        }
        let rest_shards = total - whole.len();
        let rest_index = index - whole.len();
        let from = chunked.len() * rest_index / rest_shards;
        let to = chunked.len() * (rest_index + 1) / rest_shards;
        return chunked[from..to].to_vec();
    }
    // Fewer shards than whole-grid units: assign whole units greedily to the
    // lightest shard, then append contiguous slices of chunked units.
    let mut loads = vec![0_usize; total];
    let mut assigned = vec![Vec::new(); total];
    for i in whole {
        let best = (0..total).min_by_key(|&s| loads[s]).expect("total > 0");
        loads[best] += unit_lengths[i];
        assigned[best].push(i);
    }
    let from = chunked.len() * index / total;
    let to = chunked.len() * (index + 1) / total;
    assigned[index].extend_from_slice(&chunked[from..to]);
    assigned.swap_remove(index)
}

/// A statement of two cuts along `along` at `at`.
fn two_cuts(at: &str, along: CutsAxis) -> Statement {
    Statement {
        kind: Some(StatementKind::TwoCuts(Box::new(TwoCuts {
            at: vec![at.into()],
            along: along.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A statement of one cut at `at`, of `net`'s vias.
fn one_cut(net: &str, at: &str) -> Statement {
    Statement {
        kind: Some(StatementKind::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec![net.into()],
                at: vec![at.into()],
                why: Some("the qualification's".into()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn node(kind: Kind) -> graph::Node {
    graph::Node {
        kind: Some(kind),
        ..Default::default()
    }
}

fn pair(first: &str, second: &str) -> graph::Pair {
    graph::Pair {
        first: first.into(),
        second: second.into(),
        ..Default::default()
    }
}

/// The name that a plain fallback gives the item `id` of `alternative`
/// (`constructions::fallback`): the slot's name of a via bound to one, else
/// the site's and the id.
fn plain_name(
    site: &str,
    alternative: &constructions_rust_proto::ledare::routing::Construction,
    id: &str,
) -> String {
    alternative
        .bindings
        .iter()
        .find(|b| b.node == id)
        .map_or_else(
            || format!("{site}.{id}"),
            |b| constructions::slot_name(site, &b.slot),
        )
}

impl Prepared {
    /// Whether `offset` opens the sites of the family, by its envelope.
    pub fn opens(&self, offset: i64) -> bool {
        let family = constructions::family(self.config.family.name()).expect("the family");
        constructions::opens(family, self.pitch, offset)
    }

    /// The family's envelope, in nm.
    pub fn envelope(&self) -> i64 {
        let family = constructions::family(self.config.family.name()).expect("the family");
        constructions::envelope_nm(family, self.pitch)
    }

    /// The signed target offset (`upper_x - lower_x`) for `offset` under
    /// `self.config.orientation`.
    fn target_offset(&self, offset: i64) -> i64 {
        match self.config.orientation {
            Orientation::UpperRight => offset,
            Orientation::LowerRight => -offset,
        }
    }

    /// The spacers' lengthening that places the first join's straps
    /// `offset` apart as the orientation says: the "A" spacers by
    /// `slope` nm per 100 nm, from `skew`, or the "B" spacers the other way.
    fn lengthened(&self, offset: i64) -> Result<(i64, i64), String> {
        let target = self.target_offset(offset);
        let moved = (target - self.skew) * 100;
        if moved % self.slope != 0 {
            return Err(format!(
                "{} at {offset} nm: the spacers move the straps {} nm per 100 nm, which doesn't \
                 reach it",
                self.config.label(),
                self.slope
            ));
        }
        let a = moved / self.slope;
        Ok(if a >= 0 { (a, 0) } else { (0, -a) })
    }

    /// The configuration placed with its first join's straps `offset`
    /// apart, its graph of the joined nets the sites or the fallbacks,
    /// lowered, applied and finished; or the structured failure of the first
    /// step that failed.
    pub fn at(&self, offset: i64) -> Result<Finished, Failed> {
        let config = &self.config;
        let label = format!("{} at {offset} nm", config.label());
        let started = std::time::Instant::now();
        let package = package(
            &self.desc,
            config,
            self.lengthened(offset).map_err(Failed::Other)?,
        );
        let tag = format!("{}_{offset}", config.tag());
        let placed = self.placed.again(&tag, &package);
        let placing = started.elapsed().as_secs_f64();
        let placed_offset = first_offset(config, &placed.rows);
        let target = self.target_offset(offset);
        if placed_offset != target {
            return Err(Failed::Other(format!(
                "{label}: the straps stand {placed_offset} nm apart, expected {target} nm"
            )));
        }
        let mut expanded = self.base.clone();
        let mut chosen = self
            .graph_of(&mut expanded, &placed.rows, offset)
            .map_err(Failed::Other)?;
        let name = format!("{tag}.stk");
        let lowered = LoweredFixture::lower_expanded_unrecorded(placed, &name, expanded, true)
            .map_err(|f| {
                let text = format!(
                    "{label}: the lowering refused: {}",
                    f.refusal.failure.said()
                );
                if let Some(lowering::failure::Failure::Conflict(cf)) = f
                    .refusal
                    .lowering
                    .as_deref()
                    .and_then(|l| l.failure.as_ref())
                    .and_then(|m| m.failure.as_ref())
                    && let Some(conflict) = cf.conflict.as_option()
                {
                    Failed::Conflict {
                        conflict: Box::new(conflict.clone()),
                        text,
                    }
                } else {
                    Failed::Other(text)
                }
            })?;
        let LoweredFixture {
            mut drawing,
            mut inputs,
            expanded,
            drawn,
            ..
        } = lowered;
        let sites = expanded
            .graph
            .as_option()
            .map(|g| g.sites.clone())
            .unwrap_or_default();
        if !sites.is_empty() {
            let choices = drawn
                .choices
                .as_option()
                .map(|c| c.sites.clone())
                .unwrap_or_default();
            let mut names = Vec::new();
            for site in &sites {
                let choice = choices
                    .iter()
                    .find(|c| c.site == site.name)
                    .ok_or_else(|| Failed::Other(format!("{label}: no choice of {}", site.name)))?;
                if !site
                    .alternatives
                    .iter()
                    .any(|a| a.name == choice.alternative)
                {
                    return Err(Failed::Other(format!(
                        "{label}: no alternative {}",
                        choice.alternative
                    )));
                }
                names.push(choice.alternative.clone());
            }
            chosen = names.join("+");
        }
        let lowering = started.elapsed().as_secs_f64() - placing;
        let path = tmp(&name);
        let said = Said {
            block: "fixture",
            name: &name,
            path: path.as_os_str(),
            script: false,
        };
        draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
            .map_err(|r| Failed::Other(format!("{label}: said: {}", r.failure.said())))?;
        let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
        if let Some(failure) = failure {
            return Err(Failed::Other(format!(
                "{label}: finish failed: {}",
                failure.said()
            )));
        }
        if let Some(refusal) = checked.refusal {
            return Err(Failed::Other(format!(
                "{label}: finish refused the cell: {refusal}"
            )));
        }
        let written = checked
            .written
            .ok_or_else(|| Failed::Other(format!("{label}: finish wrote nothing")))?;
        let bytes = written
            .files
            .into_iter()
            .find(|(flag, _)| *flag == "--cells")
            .ok_or_else(|| Failed::Other(format!("{label}: no cells written")))?
            .1;
        let library = Library::decode_from_slice(&bytes).expect("the finished cells");
        let finishing = started.elapsed().as_secs_f64() - placing - lowering;
        Ok(Finished {
            chosen,
            placed_offset,
            library,
            seconds: [placing, lowering, finishing],
        })
    }

    /// `expanded`'s graph with each joined net routed between its straps in
    /// `rows`: its pins, where the expansion's graph has none; its track
    /// pinned at its edge and ordered as the expansion ordered its wire,
    /// where the family keeps one; and its site, or its fallback beyond the
    /// envelope, with the statements of the configuration's cuts at its
    /// slots; and, of a pairing by a transform, the correspondence of the
    /// joins' pins, tracks and fallbacks' nodes, and the sites' images. The
    /// fallbacks' names, joined by "+", where it takes them.
    fn graph_of(
        &self,
        expanded: &mut Expanded,
        rows: &Placed,
        offset: i64,
    ) -> Result<String, String> {
        let config = &self.config;
        let family = constructions::family(config.family.name())?;
        let joins = config.joins();
        let opens = self.opens(offset);
        let graph = expanded.graph.get_or_insert_default();
        let mut sites: Vec<graph::Site> = Vec::new();
        let mut fallbacks: Vec<String> = Vec::new();
        let mut pins: Vec<(String, String)> = Vec::new();
        let mut statements: Vec<Statement> = Vec::new();
        for (k, join) in joins.iter().enumerate() {
            let (upper, upper_strap) = strap(rows, join.upper.0, join.net);
            let (lower, lower_strap) = strap(rows, join.lower.0, join.net);
            for pin in [&upper, &lower] {
                if graph.nodes.iter().any(|n| node_name(n) == pin) {
                    continue;
                }
                graph.nodes.push(node(Kind::Pin(Box::new(graph::Pin {
                    name: pin.clone(),
                    source: pin.clone(),
                    native_area: EnumValue::from(graph::pin::NativeArea::AUTO),
                    ..Default::default()
                }))));
            }
            let mut slots: Vec<(&str, &str)> = vec![
                ("upper_pin", &upper),
                ("lower_pin", &lower),
                ("escape", upper_strap.layer.as_str()),
                ("wire", "m2"),
            ];
            let (edge, end, track) = join.track_names();
            if config.family == Family::OnTrack {
                let side = if join.right_edge {
                    boundary::Side::RIGHT
                } else {
                    boundary::Side::LEFT
                };
                graph
                    .nodes
                    .push(node(Kind::Boundary(Box::new(graph::Boundary {
                        name: edge.clone(),
                        layer: "m2".into(),
                        side: EnumValue::from(side),
                        ..Default::default()
                    }))));
                graph
                    .nodes
                    .push(node(Kind::Junction(Box::new(graph::Junction {
                        name: end.clone(),
                        layer: "m2".into(),
                        ..Default::default()
                    }))));
                let (left, right) = if join.right_edge {
                    (&end, &edge)
                } else {
                    (&edge, &end)
                };
                graph.segments.push(graph::Segment {
                    name: track.clone(),
                    layer: "m2".into(),
                    start: left.clone(),
                    end: right.clone(),
                    direction: EnumValue::from(segment::Direction::RIGHT),
                    ..Default::default()
                });
                graph.exports.push(graph::Export {
                    net: join.net.into(),
                    segment: track.clone(),
                    run: true,
                    ..Default::default()
                });
                // The expansion's orders of the wire, its track in its
                // items' place: between its rows, and above or below
                // another track.
                for (order, at) in &self.orders {
                    if !at.values().any(|j| *j == k) {
                        continue;
                    }
                    let mut items: Vec<String> = Vec::new();
                    for (place, item) in order.items.iter().enumerate() {
                        let item = match at.get(&place) {
                            Some(j) if *j == k => track.clone(),
                            Some(j) => joins[*j].track_names().2,
                            None => item.clone(),
                        };
                        if !items.contains(&item) {
                            items.push(item);
                        }
                    }
                    if items.len() >= 2 && !graph.orders.iter().any(|o| o.items == items) {
                        graph.orders.push(graph::SpatialOrder {
                            items,
                            name: format!("{}/{}", order.name, join.net),
                            ..order.clone()
                        });
                    }
                }
                slots.extend([
                    ("track_left", left.as_str()),
                    ("track_right", right.as_str()),
                ]);
            }
            let mut bindings = Bindings::new(join.site, join.net, &slots);
            for pin in ["upper_pin", "lower_pin"] {
                bindings.accesses.insert(pin.into(), Access::default());
            }
            let (up, low) = (
                constructions::slot_name(join.site, "upper_via"),
                constructions::slot_name(join.site, "lower_via"),
            );
            let stated: Vec<Statement> = match config.cuts {
                Cuts::Free => Vec::new(),
                Cuts::One => vec![one_cut(join.net, &up), one_cut(join.net, &low)],
                Cuts::TwoX => vec![two_cuts(&up, CutsAxis::X), two_cuts(&low, CutsAxis::X)],
                Cuts::TwoY => vec![two_cuts(&up, CutsAxis::Y), two_cuts(&low, CutsAxis::Y)],
                Cuts::OneSided => vec![two_cuts(&up, CutsAxis::X)],
                Cuts::Conflicting => vec![two_cuts(&up, CutsAxis::X), two_cuts(&low, CutsAxis::Y)],
            };
            bindings.vias_named = !stated.is_empty();
            bindings.vias_distinct = config.cuts == Cuts::Conflicting;
            statements.extend(stated);
            pins.push((upper.clone(), lower.clone()));
            if opens {
                sites.push(constructions::site(family, &bindings)?);
            } else {
                let upper_right = twice_middle(&upper_strap) > twice_middle(&lower_strap);
                let items = constructions::fallback(family, &bindings, upper_right)?;
                graph.nodes.extend(items.nodes);
                graph.segments.extend(items.segments);
                graph.accesses.extend(items.accesses);
                graph.copper_groups.extend(items.copper_groups);
                let named = family
                    .envelope
                    .as_option()
                    .map(|e| e.fallback_alternative.clone())
                    .unwrap_or_default();
                fallbacks.push(if upper_right {
                    constructions::mapped(family, Transform::MIRROR_X, &named)?
                        .to
                        .clone()
                } else {
                    named
                });
            }
        }
        if let Some(transform) = config.pairing.transform() {
            let swaps = constructions::swaps_rows(transform);
            let ((u1, l1), (u2, l2)) = (&pins[0], &pins[1]);
            let (pu, pl) = if swaps { (l2, u2) } else { (u2, l2) };
            let mut pairs = vec![pair(u1, pu), pair(l1, pl)];
            if config.family == Family::OnTrack {
                let ((e1, n1, _), (e2, n2, _)) = (joins[0].track_names(), joins[1].track_names());
                pairs.extend([pair(&e1, &e2), pair(&n1, &n2)]);
            }
            if !opens {
                // The fallbacks' nodes, each paired with its image's.
                let first = constructions_alternative(family, &fallbacks[0])?;
                let second = constructions_alternative(family, &fallbacks[1])?;
                let map = constructions::mapped(family, transform, &fallbacks[0])?;
                if map.to != fallbacks[1] {
                    return Err(format!(
                        "{}: the fallbacks {} and {} aren't images",
                        config.label(),
                        fallbacks[0],
                        fallbacks[1]
                    ));
                }
                for p in &map.nodes {
                    pairs.push(pair(
                        &plain_name(joins[0].site, first, &p.first),
                        &plain_name(joins[1].site, second, &p.second),
                    ));
                }
            }
            graph.correspondences.push(graph::Correspondence {
                name: "pairing".into(),
                pairs,
                about: buffa::MessageField::some(pair(u1, pu)),
                transform: EnumValue::from(transform),
                ..Default::default()
            });
            if opens {
                let (a, b) = sites.split_at_mut(1);
                constructions::images(family, transform, "pairing", &mut a[0], &mut b[0])?;
            }
        }
        graph.sites.extend(sites);
        expanded.statements.extend(statements);
        Ok(fallbacks
            .iter()
            .map(|f| format!("fallback {f}"))
            .collect::<Vec<_>>()
            .join("+"))
    }
}

/// The envelope of `config`'s family on the PDK of `tech`, in nm: of the
/// pitch of its first join's escape layer, metal 1, by the PDK's rules.
pub fn envelope_of(config: &Config, tech: &Tech) -> i64 {
    let family = constructions::family(config.family.name()).expect("the family");
    let pitch = tech.width("m1").expect("a width") + tech.space("m1", None).expect("a space");
    constructions::envelope_nm(family, pitch)
}

/// The alternative of `family` named `name`.
fn constructions_alternative<'f>(
    family: &'f constructions_rust_proto::ledare::routing::ConstructionFamily,
    name: &str,
) -> Result<&'f constructions_rust_proto::ledare::routing::Construction, String> {
    family
        .alternatives
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| format!("no alternative {name}"))
}

/// The configurations of the matrix on `pdk`, in a fixed order: each family
/// in each orientation at each marking, cuts free and nothing beside; the
/// on-track family in each orientation under each statement of cuts; each
/// family in each orientation with "h"'s escape crossing; PR #320's cramped
/// neighbour, both straps marked and two cuts along x at both joins, in
/// each orientation; and each family's pairs, by each pairing.
pub fn matrix(pdk: &'static str) -> Vec<Config> {
    let mut found = Vec::new();
    let base = |family, orientation| Config {
        pdk,
        family,
        orientation,
        marked: Marked::Neither,
        cuts: Cuts::Free,
        neighbour: Neighbour::Clear,
        pairing: Pairing::Single,
    };
    for family in [Family::Direct, Family::OnTrack] {
        for orientation in [Orientation::UpperRight, Orientation::LowerRight] {
            for marked in [Marked::Neither, Marked::Upper, Marked::Lower, Marked::Both] {
                found.push(Config {
                    marked,
                    ..base(family, orientation)
                });
            }
        }
    }
    for orientation in [Orientation::UpperRight, Orientation::LowerRight] {
        for cuts in [
            Cuts::One,
            Cuts::TwoX,
            Cuts::TwoY,
            Cuts::OneSided,
            Cuts::Conflicting,
        ] {
            found.push(Config {
                cuts,
                ..base(Family::OnTrack, orientation)
            });
        }
    }
    for family in [Family::Direct, Family::OnTrack] {
        for orientation in [Orientation::UpperRight, Orientation::LowerRight] {
            found.push(Config {
                neighbour: Neighbour::Crossing,
                ..base(family, orientation)
            });
        }
    }
    for orientation in [Orientation::UpperRight, Orientation::LowerRight] {
        found.push(Config {
            marked: Marked::Both,
            cuts: Cuts::TwoX,
            neighbour: Neighbour::Cramped,
            ..base(Family::OnTrack, orientation)
        });
    }
    for family in [Family::Direct, Family::OnTrack] {
        for pairing in [
            Pairing::Adjacent,
            Pairing::MirrorX,
            Pairing::MirrorY,
            Pairing::HalfTurn,
        ] {
            found.push(Config {
                pairing,
                ..base(family, Orientation::UpperRight)
            });
        }
    }
    found
}

/// The offsets of the grid: every 5 nm from 0 through `last`.
pub fn grid(last: i64) -> Vec<i64> {
    (0..=last / 5).map(|k| k * 5).collect()
}

/// Each offset at which the chosen construction changes along `points`,
/// in order, with the constructions on either side.
pub fn transitions(points: &BTreeMap<i64, String>) -> Vec<(i64, String, String)> {
    let mut found = Vec::new();
    let mut last: Option<&String> = None;
    for (offset, chosen) in points {
        if let Some(before) = last
            && before != chosen
        {
            found.push((*offset, before.clone(), chosen.clone()));
        }
        last = Some(chosen);
    }
    found
}
