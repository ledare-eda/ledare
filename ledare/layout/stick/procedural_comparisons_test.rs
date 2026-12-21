// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds a procedural layout's rows to a stick diagram's where both say the
//! same thing, as the two formats share their rows' words
//! (proposals/done/procedural_layouts.md, "The rows and their placement"): each
//! pair of procedural_comparisons/, `<case>.stk.star` and `<case>.stk`, on the
//! procedural layouts host's fixtures' circuit and parameters on each PDK.
//! The host's rows' declarations are Stick's expansion's, byte for byte,
//! but for each row's source, the script's line or the diagram's; and the
//! rows that the host placed are those that the rows' placement places of
//! Stick's declarations with the host's rows' statements. A keyword given
//! None, written or computed, is as if left out in both. A case named
//! `refused_*` is one that both take and the rows' placement refuses: the
//! host's error at `place_rows` is the placement's refusal of Stick's
//! declarations, in its words. And the statements that both state are the
//! same, byte for byte, as the `Expanded`s hold them, and the graph's
//! spacings, widths and same metals but for their names and labels, each
//! format's text of its statement (procedural_comparisons/statements.stk.star,
//! a width's layers as written among them). So are the graph's distances, withins and
//! orders against a pin's support, field by field, but for their names and
//! labels, each item named as the diagram names it (`SAME`): two columns
//! across x and two joins up and down (procedural_comparisons/
//! gaps_up_and_down.stk.star), a column held within the rows that it
//! crosses, a strap's landing at its rail's end and a column ordered against
//! a row's contacts (procedural_comparisons/holds.stk.star); and whether the layout asks for fill mirrored across the
//! middle row (procedural_comparisons/mirrored.stk.star).
//!
//! A case named after `--images`' prefix, `image_*`, is on that flag's
//! circuit, Stick's expansion's fixtures', on each PDK, with the parameters'
//! defaults, as its diagram reads none: image_gaps.stk is the expansion's
//! own fixture, a `mirror_y` over rows of one device in two rows, whose
//! script states the gaps that the statement keeps each other's images by
//! `alike`, and the drawing's mark by `top_to_bottom`. No case is lowered,
//! so the gaps as solved aren't compared: the expansion's lowered_test draws
//! the diagram's.
//!
//! A case named after `--cells`' prefix, `cells_*`, is of rows of cells, on
//! that flag's PDK, circuit, children's cells and parameters, the rows'
//! fixtures' DAC's, which both are given as Stick's rows step is: its
//! declarations, their meets, line-ups and fill groups among them, and its
//! rows placed with the children's cells, as above; and the rest of what
//! the `Expanded`s hold of rows of cells, byte for byte, the authored
//! physical interface, the fill's exclusions and each meet's net and sets, but for
//! its name and its range, each format's text of it, and the graph whole,
//! which the host writes of the script as Stick's expansion writes of the
//! diagram. Each declares an authored interface; each meets, but
//! procedural_comparisons/cells_line_up.stk.star, whose line-ups join
//! nothing, so that neither format writes a meet for the drawing to check.
//!
//! A case named `subcells_*` is of a script with subcells and a diagram
//! with the same, on each PDK: the host's plan's parts, each at its level,
//! are those that Stick's front end finds of the diagram's call tree, byte
//! for byte, though the host reads each cut from its declarations and Stick
//! from the metal on either side of it; and of each subcell that places
//! none, the rows' declarations of the host's run of its function are
//! those that Stick's expansion writes of its derived source, but for each
//! row's source, and the rows that it placed are those that the rows'
//! placement places of Stick's declarations with the host's rows'
//! statements. The graphs differ, as a diagram's wires and a script's
//! exports are other constructions of the same pins; so this test holds
//! neither the subcell's expansion nor the block's, nor any drawing, which
//! the build's subcells' chains draw (stick_hierarchy.md, Phase 3, P4).
//!
//! A case whose diagram is one of Stick's expansion's own fixtures
//! (expansion/fixtures/<case>.stk), its script procedural_comparisons/
//! fixtures/<case>.stk.star, is on `--fixtures`' process, those fixtures'
//! block on gf180mcuD: their circuit, the images of its nets and the cells
//! of its children, with the parameters' defaults, as the diagrams read
//! none, and the mirrored pairs that the drawing's placement asks of their
//! mirrored rows. Its script names each thing as the diagram's expansion
//! names it, `~` standing for the `/` that a script's names don't hold
//! (`stick_names`), and makes it in the order in which the expansion writes
//! it, so the graph is compared whole, each list in its order, but for the
//! nodes of cells' pins, which a script's graph holds where the first thing
//! that meets each is written and the expansion's at the join that takes
//! it, compared as a set (`split_nodes`), and for the names and labels of
//! the spacings, widths, same metals and distances, each format's text of
//! its statement; and so are the cells' pins that a correspondence lists
//! as having no image, but for their places, which in the script are its
//! terminal's call and the correspondence's, and, of frames side by side,
//! the frames' names. Of a fixture that the expansion refuses, as a matched
//! group's centroids could move apart, the host's refusals are the
//! expansion's, in the same words. The cases are the topology that the
//! host's words write as the expansion does: a landing between two vias
//! (cells_landing_straddle_wide.stk), a correspondence that pairs nodes
//! with themselves, of facing terminals in brackets with their column on
//! one landing (gates_facing_mirrored.stk), one that pairs a part of a
//! row of cells' pins and lists the rest (cells_layers.stk), frames side by
//! side (frames_mirror_y.stk), and a matched group across frames, refused
//! where the gap between them is derived (centroids_frames_derived.stk) and
//! taken where it is pinned (centroids_frames_pinned.stk).
//!
//! A case whose diagram a `--units` flag names is of rows of capacitor
//! units (proposals/done/frame_fill.md, step 3): a diagram of
//! //ledare/tests/capacitor_units_test's held to the script there that draws
//! the same rows, on that script's fixture's circuit, its nets' images and
//! its parameters, on each PDK that a flag gives. Beside the rows'
//! declarations and the rows placed, as above, it compares what the two
//! graphs make of the rows, with the generated names normalized, not their
//! lists as they stand: what each graph's metal joins, each set by the rows'
//! contacts and the ports in it ([`connectivity`]); what each of their
//! correspondences says, its transform, its free axes, its centre and the
//! pairs that it makes of the units' terminals, a foot by the via at its
//! stub's end, and of the columns' vias and ends, by logical anchors
//! ([`said`]); and the clearance that an order holds each
//! foot's via at beyond its row's bound ([`clearances`]), each foot held
//! once at least. Each graph is held to the feet's rule too, the crate
//! `unit_feet`'s, which holds a script's and a diagram's alike. Of a script
//! whose parameters pin the gap between its rows (`channel`), the host and
//! the expansion refuse the same matched group across the gap that the
//! lowering derives, once the parameters leave it unset, each in its own
//! words of what to state. A diagram of a `--units` flag that defines
//! subcells, whose subcells hold its rows of units, //ledare/tests/
//! paired_tiles_test's (proposals/done/frame_fill.md, step 6), is compared as a
//! case `subcells_*` is: its parts, each tile's part counting its units of
//! each capacitor and the pair that it pictures, and each leaf subcell's
//! rows, placed with the units that its part counts. A script's subcell
//! placed as a call of its function with arguments is named by the call,
//! `tile(0)`, which no `def` can be named: the diagram's subcell at its
//! place in the order of their subcells stands for it. Such a flag may name
//! the diagram's block's PDKs after its own fields, which its schema types
//! its formulas by, where its script, and so the case, is of fewer.
//!
//! A test of Ledare's in this package, which may see Stick's expansion,
//! where the host's package may not.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::{AuthoredInterface, Expanded, Meeting, UnpairedPin};
use graph_rust_proto::ledare::routing::{
    Distance, Graph, SameMetal, Spacing, SpatialOrder, Width, Within,
};
use net_images_rust_proto::ledare::NetImages;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placed_rust_proto::ledare::rows::object::Role;
use placement_rust_proto::ledare::rows::Declarations;
use placement_rust_proto::ledare::rows::declared_row::Row;
use placement_rust_proto::ledare::rows::place_result;
use procedural_layout::{Inputs, run};
use statements_rust_proto::ledare::{Statement, statement};
use stick_frontend::{Facts, PdkLayers, Schema};

const PARAMETERS: &str = "ledare.procedural_layout_test.LayoutTestParameters";

/// The prefix of the names of the cases of scripts and diagrams with
/// subcells.
const SUBCELLS: &str = "subcells_";

/// The field of the gap between the rows of the parameters of
/// //ledare/tests/capacitor_units_test (`UnitsParameters.channel`).
const CHANNEL: u64 = 7;

/// `bytes`, a message's encoding, without its field `number`, which so
/// stands unset: each record a varint tag, then a varint, 8 bytes, a length
/// and as many bytes, or 4 bytes, by its wire type.
fn without_field(bytes: &[u8], number: u64) -> Vec<u8> {
    let varint = |at: &mut usize| -> u64 {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let byte = bytes[*at];
            *at += 1;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return value;
            }
            shift += 7;
        }
    };
    let mut kept = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let tag = varint(&mut at);
        match tag & 7 {
            0 => {
                varint(&mut at);
            }
            1 => at += 8,
            2 => {
                let length = usize::try_from(varint(&mut at)).expect("a length");
                at += length;
            }
            5 => at += 4,
            wire => {
                panic!("a record of wire type {wire}, which a message's encoding holds none of")
            }
        }
        if tag >> 3 != number {
            kept.extend_from_slice(&bytes[start..at]);
        }
    }
    kept
}

/// The PDKs that `process`'s diagram's schema types its formulas by
/// (`Process::pdks`).
fn schema_pdks(process: &Process) -> Vec<stick_frontend::Pdk> {
    process.pdks.iter().map(stick_frontend::Pdk::new).collect()
}

/// Whether `diagram`, a diagram's text typed on `process`, defines a
/// subcell.
fn with_subcells(process: &Process, diagram: &str) -> bool {
    let schema =
        Schema::new(&process.pool, &process.message, &schema_pdks(process)).expect("the schema");
    let document = stick_frontend::read(diagram, &schema)
        .unwrap_or_else(|e| panic!("a diagram that reads: {e:?}"));
    !document.subcells.is_empty()
}

/// The rows of capacitor units of `declarations`, each by its name with
/// whether its legs leave down.
fn unit_rows(declarations: &Declarations) -> BTreeMap<String, bool> {
    use placement_rust_proto::ledare::rows::value::Value;
    let text = |value: Option<&placement_rust_proto::ledare::rows::Value>| match value
        .and_then(|v| v.value.as_ref())
    {
        Some(Value::Str(s)) => s.clone(),
        _ => String::new(),
    };
    (declarations.frames.iter())
        .flat_map(|f| &f.rows)
        .filter_map(|row| match &row.row {
            Some(Row::CapacitorUnits(units)) => Some((
                text(units.name.as_option()),
                text(units.legs.as_option()) != "up",
            )),
            _ => None,
        })
        .collect()
}

/// Whether the rows' contact `name`, `<row>.<capacitor>.<a|b>.<k>`, is a
/// unit's foot, its terminal b, which the test may take apart, as the
/// expansion and the host never do.
fn is_foot(name: &str) -> bool {
    let parts: Vec<&str> = name.split('.').collect();
    matches!(parts.as_slice(), [_, _, "b", _])
}

/// The node named `name` of `graph`.
fn node_of<'g>(
    graph: &'g Graph,
    name: &str,
) -> Option<&'g graph_rust_proto::ledare::routing::Node> {
    use graph_rust_proto::ledare::routing::node::Kind;
    graph.nodes.iter().find(|n| match &n.kind {
        Some(Kind::Pin(p)) => p.name == name,
        Some(Kind::Junction(j)) => j.name == name,
        Some(Kind::Via(v)) => v.name == name,
        Some(Kind::Boundary(b)) => b.name == name,
        None => false,
    })
}

/// What `graph`'s metal joins, each set by its anchors, sorted: the rows'
/// contacts of its pins (`Pin.source`) and `port:<net>` of each export of
/// its, each set's nodes joined by a segment's two ends, a via and the node
/// that it stands at (`Via.at`) or the two that it lands between
/// (`Via.on`), and two pins of one contact, whose metal is the contact's;
/// the sets sorted, those with no anchor left out. So two graphs that join
/// the same contacts and ports alike compare equal, whatever they name the
/// rest.
fn connectivity(graph: &Graph) -> Vec<Vec<String>> {
    joined(graph).0
}

/// What `graph`'s metal joins ([`connectivity`]), and each node by its name
/// with its set's anchors, `,` between them, "" of a set with none.
fn joined(graph: &Graph) -> (Vec<Vec<String>>, BTreeMap<String, String>) {
    use graph_rust_proto::ledare::routing::node::Kind;
    let mut parent: BTreeMap<String, String> = BTreeMap::new();
    fn find(parent: &mut BTreeMap<String, String>, name: &str) -> String {
        let mut at = name.to_string();
        while let Some(up) = parent.get(&at).filter(|up| **up != at).cloned() {
            at = up;
        }
        parent.entry(name.to_string()).or_insert_with(|| at.clone());
        at
    }
    let union = |parent: &mut BTreeMap<String, String>, a: &str, b: &str| {
        let (x, y) = (find(parent, a), find(parent, b));
        if x != y {
            parent.insert(x, y);
        }
    };
    let mut by_source: BTreeMap<String, String> = BTreeMap::new();
    for node in &graph.nodes {
        match &node.kind {
            Some(Kind::Pin(p)) => {
                find(&mut parent, &p.name);
                match by_source.get(&p.source) {
                    Some(first) => union(&mut parent, &p.name, &first.clone()),
                    None => {
                        by_source.insert(p.source.clone(), p.name.clone());
                    }
                }
            }
            Some(Kind::Via(v)) => {
                find(&mut parent, &v.name);
                if let Some(at) = &v.at {
                    union(&mut parent, &v.name, at);
                }
                if let Some(on) = v.on.as_option() {
                    union(&mut parent, &v.name, &on.first);
                    union(&mut parent, &v.name, &on.second);
                }
            }
            Some(Kind::Junction(j)) => {
                find(&mut parent, &j.name);
            }
            Some(Kind::Boundary(b)) => {
                find(&mut parent, &b.name);
            }
            None => {}
        }
    }
    let mut ends: BTreeMap<&str, &str> = BTreeMap::new();
    for segment in &graph.segments {
        union(&mut parent, &segment.start, &segment.end);
        ends.insert(&segment.name, &segment.start);
    }
    let mut sets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (source, pin) in &by_source {
        let root = find(&mut parent, pin);
        sets.entry(root).or_default().insert(source.clone());
    }
    for export in &graph.exports {
        let at = ends
            .get(export.segment.as_str())
            .copied()
            .unwrap_or(&export.segment);
        let root = find(&mut parent, at);
        sets.entry(root)
            .or_default()
            .insert(format!("port:{}", export.net));
    }
    let names: Vec<String> = parent.keys().cloned().collect();
    let mut of_node: BTreeMap<String, String> = BTreeMap::new();
    for name in names {
        let root = find(&mut parent, &name);
        let anchors = sets.get(&root).map_or_else(String::new, |set| {
            set.iter().cloned().collect::<Vec<_>>().join(",")
        });
        of_node.insert(name, anchors);
    }
    let mut found: Vec<Vec<String>> = sets
        .into_values()
        .filter(|set| !set.is_empty())
        .map(|set| set.into_iter().collect())
        .collect();
    found.sort();
    (found, of_node)
}

/// What a correspondence of a graph says, by logical anchors, which two
/// graphs of the same rows share whatever they name their nodes: its
/// transform; its free axes; its centre, of four times the midpoint of its
/// `about` pins' windows as the rows place them, on each axis that the
/// transform turns and doesn't free; the pairs that it makes of the vias
/// at the units' terminals and at the feet's stubs' ends ([`unit_anchor`]),
/// not of two pins, which the rows place, which a script's `image` pairs
/// where it attaches them and a diagram's strap on the pads' own metal makes
/// no node of; and the pairs that it makes of the columns' vias, a via at no
/// pin nor at a foot's stub's end, each by its metals, what the graph's metal
/// joins it to ([`joined`]) and what it is next to, on which side
/// ([`neighbours`]), so that two drops of one net and one stack tell apart.
/// A via that feet share stands for every foot whose stub ends at it. Not
/// the columns' ends at the cell's edges, which a script's `image` pairs
/// with the rest of what it copies and a diagram's statement doesn't, as
/// they stand where their columns' vias put them.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Said {
    transform: i32,
    free: Vec<i32>,
    centre: (Option<i64>, Option<i64>),
    units: Vec<(String, String)>,
    columns: Vec<(String, String)>,
}

/// What each correspondence of `graph` says ([`Said`]), of `rows`, the rows
/// placed, where `unit` says a contact is a unit's; sorted.
fn said(graph: &Graph, rows: &Rows, unit: &dyn Fn(&str) -> bool) -> Vec<Said> {
    use graph_rust_proto::ledare::routing::correspondence::{Axis, Transform};
    use graph_rust_proto::ledare::routing::node::Kind;
    let (_, of_node) = joined(graph);
    let set = |name: &str| of_node.get(name).cloned().unwrap_or_default();
    // A column's via, by its metal, its set and what it is next to; `None`
    // of any other node, a unit's terminal's among them.
    let column = |name: &str| -> Option<String> {
        if unit_anchor(graph, name, unit).is_some() {
            return None;
        }
        match node_of(graph, name).and_then(|n| n.kind.as_ref())? {
            Kind::Via(v) if v.at.is_none() => Some(format!(
                "via {}-{} in {} next to [{}]",
                v.bottom,
                v.top,
                set(name),
                neighbours(graph, name, unit).join("; ")
            )),
            _ => None,
        }
    };
    let windows: BTreeMap<&str, cell_rust_proto::ledare::Rect> = (rows.rows.iter())
        .flat_map(|r| r.contacts.iter().chain(r.rail.as_option()))
        .filter_map(|c| {
            let rect = c.shape.as_option()?.rect.as_option()?.clone();
            Some((c.name.as_str(), rect))
        })
        .collect();
    let source = |name: &str| match node_of(graph, name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(p)) => Some(p.source.clone()),
        _ => None,
    };
    let mut found: Vec<Said> = graph
        .correspondences
        .iter()
        .map(|c| {
            let free: Vec<i32> = c.free.iter().map(|a| a.to_i32()).collect();
            let transform = c.transform.as_known();
            let turns = |axis: Axis| {
                !free.contains(&(axis as i32))
                    && match axis {
                        Axis::X => {
                            matches!(transform, Some(Transform::MIRROR_X | Transform::HALF_TURN))
                        }
                        _ => matches!(transform, Some(Transform::MIRROR_Y | Transform::HALF_TURN)),
                    }
            };
            let about = c.about.as_option().and_then(|about| {
                let a = windows.get(source(&about.first)?.as_str())?;
                let b = windows.get(source(&about.second)?.as_str())?;
                Some((a.x0 + a.x1 + b.x0 + b.x1, a.y0 + a.y1 + b.y0 + b.y1))
            });
            let centre = (
                about.filter(|_| turns(Axis::X)).map(|(x, _)| x),
                about.filter(|_| turns(Axis::Y)).map(|(_, y)| y),
            );
            let ordered = |a: String, b: String| if a <= b { (a, b) } else { (b, a) };
            let mut units: BTreeSet<(String, String)> = BTreeSet::new();
            let mut columns: BTreeSet<(String, String)> = BTreeSet::new();
            let via = |name: &str| {
                matches!(
                    node_of(graph, name).and_then(|n| n.kind.as_ref()),
                    Some(Kind::Via(_))
                )
            };
            for pair in &c.pairs {
                if let (Some(a), Some(b)) = (
                    unit_anchor(graph, &pair.first, unit),
                    unit_anchor(graph, &pair.second, unit),
                ) && via(&pair.first)
                    && via(&pair.second)
                {
                    units.insert(ordered(a, b));
                }
                if let (Some(a), Some(b)) = (column(&pair.first), column(&pair.second)) {
                    columns.insert(ordered(a, b));
                }
            }
            Said {
                transform: c.transform.to_i32(),
                free,
                centre,
                units: units.into_iter().collect(),
                columns: columns.into_iter().collect(),
            }
        })
        .collect();
    found.sort();
    found
}

/// The contact of a row of capacitor units that node `name` of `graph`
/// stands for, where `unit` says a contact is a unit's: its pin, a via at
/// it, or the via at the end of a foot's stub, which leaves the foot's pin;
/// not a column's via at the end of a strap's piece from a pad.
fn unit_anchor(graph: &Graph, name: &str, unit: &dyn Fn(&str) -> bool) -> Option<String> {
    use graph_rust_proto::ledare::routing::node::Kind;
    let pin_source = |name: &str| match node_of(graph, name).and_then(|n| n.kind.as_ref()) {
        Some(Kind::Pin(p)) if unit(&p.source) => Some(p.source.clone()),
        _ => None,
    };
    if let Some(source) = pin_source(name) {
        return Some(source);
    }
    let Some(Kind::Via(via)) = node_of(graph, name).and_then(|n| n.kind.as_ref()) else {
        return None;
    };
    if let Some(source) = via.at.as_deref().and_then(pin_source) {
        return Some(source);
    }
    // Every foot whose stub ends at the via, as two rows' facing feet
    // share one.
    let foot = |name: &str| pin_source(name).filter(|source| is_foot(source));
    let feet: BTreeSet<String> = (graph.segments.iter())
        .filter_map(|s| {
            if s.end == name {
                foot(&s.start)
            } else if s.start == name {
                foot(&s.end)
            } else {
                None
            }
        })
        .collect();
    (!feet.is_empty()).then(|| feet.into_iter().collect::<Vec<_>>().join("+"))
}

/// What node `name` of `graph` is next to, each by the metal of the segment
/// that joins them, the way that the segment leaves the node, and what the
/// other node is in itself, sorted: a pin by its contact, a via by its
/// metals and a foot's stub's end by its feet, a junction by its metal and
/// a boundary by its metal and its edge; so two drops of one net and one
/// stack in one set tell apart by the side that each meets its pieces on.
fn neighbours(graph: &Graph, name: &str, unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    use graph_rust_proto::ledare::routing::node::Kind;
    use graph_rust_proto::ledare::routing::segment::Direction;
    let what = |other: &str| -> String {
        match node_of(graph, other).and_then(|n| n.kind.as_ref()) {
            Some(Kind::Pin(p)) => format!("pin {}", p.source),
            Some(Kind::Via(v)) => match unit_anchor(graph, other, unit) {
                Some(feet) => format!("via {}-{} of {feet}", v.bottom, v.top),
                None => format!("via {}-{}", v.bottom, v.top),
            },
            Some(Kind::Junction(j)) => format!("junction {}", j.layer),
            Some(Kind::Boundary(b)) => format!("edge {} {}", b.layer, b.side.to_i32()),
            None => "nothing".to_string(),
        }
    };
    let away = |direction: Option<Direction>, from_start: bool| -> &'static str {
        match (direction, from_start) {
            (Some(Direction::RIGHT), true) | (Some(Direction::LEFT), false) => "right",
            (Some(Direction::LEFT), true) | (Some(Direction::RIGHT), false) => "left",
            (Some(Direction::UP), true) | (Some(Direction::DOWN), false) => "up",
            (Some(Direction::DOWN), true) | (Some(Direction::UP), false) => "down",
            _ => "unknown",
        }
    };
    let mut found: Vec<String> = (graph.segments.iter())
        .filter_map(|s| {
            let direction = s.direction.as_known();
            if s.start == name {
                Some(format!(
                    "{} {} {}",
                    s.layer,
                    away(direction, true),
                    what(&s.end)
                ))
            } else if s.end == name {
                Some(format!(
                    "{} {} {}",
                    s.layer,
                    away(direction, false),
                    what(&s.start)
                ))
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found
}

/// Of each foot of `graph`'s, a pin whose source is a foot of one of
/// `units`' rows, each order that holds the via at its stub's end next to
/// the row's bound, with their pads, from the top down: the foot, whether
/// the via stands below the bound, and whether the order holds it on every
/// layer; each once, sorted. The via is held by the order of it, or of a
/// segment other than the stub that ends at it, as the feet's rule takes
/// them (the crate `unit_feet`).
fn clearances(graph: &Graph, units: &BTreeMap<String, bool>) -> Vec<(String, bool, bool)> {
    use graph_rust_proto::ledare::routing::node::Kind;
    use graph_rust_proto::ledare::routing::spatial_order::Direction;
    let mut found: BTreeSet<(String, bool, bool)> = BTreeSet::new();
    for stub in &graph.segments {
        for (at, other) in [(&stub.start, &stub.end), (&stub.end, &stub.start)] {
            let Some(Kind::Pin(pin)) = node_of(graph, at).and_then(|n| n.kind.as_ref()) else {
                continue;
            };
            let row = pin.source.split('.').next().unwrap_or_default();
            if !is_foot(&pin.source) || !units.contains_key(row) {
                continue;
            }
            let held: Vec<&str> = std::iter::once(other.as_str())
                .chain(
                    (graph.segments.iter())
                        .filter(|s| s.name != stub.name && (s.start == *other || s.end == *other))
                        .map(|s| s.name.as_str()),
                )
                .collect();
            let bound = format!("row.{row}");
            for order in &graph.orders {
                if order.own || order.direction.as_known() != Some(Direction::TOP_TO_BOTTOM) {
                    continue;
                }
                let Some(b) = order.items.iter().position(|i| *i == bound) else {
                    continue;
                };
                for (k, item) in order.items.iter().enumerate() {
                    if k.abs_diff(b) == 1 && held.contains(&item.as_str()) {
                        found.insert((pin.source.clone(), k > b, order.layers.is_empty()));
                    }
                }
            }
        }
    }
    found.into_iter().collect()
}

/// Holds the graph of `outputs`, a script's, and of `expanded`, a
/// diagram's of the same rows of capacitor units, to each other where the
/// generated names differ, on `pdk`: what their metal joins, the pairs that
/// their correspondences make of the units' terminals and the clearance of
/// each foot's order, every foot of the rows placed held so; and each to the
/// feet's rule, the crate `unit_feet`'s.
fn compare_units(
    label: &str,
    outputs: &procedural_layout::Outputs,
    expanded: &expansion_rust_proto::ledare::stick::Expanded,
    pdk: &Pdk,
) {
    let ours = outputs
        .expanded
        .graph
        .as_option()
        .cloned()
        .unwrap_or_default();
    let theirs = expanded.graph.as_option().cloned().unwrap_or_default();
    let units = unit_rows(&outputs.declarations);
    assert!(!units.is_empty(), "{label}: the case draws no row of units");
    assert_eq!(
        connectivity(&ours),
        connectivity(&theirs),
        "{label}: what the graphs' metal joins differs from the diagram's"
    );
    let unit = |source: &str| {
        let row = source.split('.').next().unwrap_or_default();
        units.contains_key(row)
    };
    let (ours_said, theirs_said) = (
        said(&ours, &outputs.rows, &unit),
        said(&theirs, &outputs.rows, &unit),
    );
    assert_eq!(
        ours_said, theirs_said,
        "{label}: the correspondences differ from the diagram's: their transforms, free axes, \
         centres, or the pairs that they make of the units' terminals or the columns' vias and \
         ends"
    );
    // A case of mirrored rows pairs both the units' terminals and the
    // columns' vias, so that neither is compared empty.
    if !ours.correspondences.is_empty() {
        assert!(
            ours_said
                .iter()
                .any(|s| !s.units.is_empty() && !s.columns.is_empty() && s.centre.0.is_some()),
            "{label}: the correspondences pair no units' terminals or no columns: {ours_said:?}"
        );
    }
    let held = clearances(&ours, &units);
    assert_eq!(
        held,
        clearances(&theirs, &units),
        "{label}: the clearances of the feet's orders differ from the diagram's"
    );
    let contacts = (outputs.rows.rows.iter())
        .filter(|r| units.contains_key(&r.name))
        .flat_map(|r| &r.contacts);
    let feet: BTreeSet<&str> = contacts
        .clone()
        .filter(|c| is_foot(&c.name))
        .map(|c| c.name.as_str())
        .collect();
    let held_feet: BTreeSet<&str> = held.iter().map(|(foot, ..)| foot.as_str()).collect();
    assert!(!feet.is_empty(), "{label}: the rows place no foot");
    assert_eq!(held_feet, feet, "{label}: a foot that no order holds");
    let layers: BTreeMap<&str, &str> = contacts
        .map(|c| {
            (
                c.name.as_str(),
                c.shape.as_option().map_or("", |s| s.layer.as_str()),
            )
        })
        .collect();
    let foot = |source: &str| {
        let row = source.split('.').next().unwrap_or_default();
        let &down = units.get(row).filter(|_| is_foot(source))?;
        Some(unit_feet::Foot {
            row: row.to_string(),
            down,
            layer: layers.get(source)?.to_string(),
        })
    };
    for (graph, whose) in [(&ours, "the script's"), (&theirs, "the diagram's")] {
        let found = unit_feet::check(graph, &pdk.layout.metals, foot);
        assert!(
            found.is_empty(),
            "{label}: {whose} graph breaks the feet's rule: {found:?}"
        );
    }
}

/// Holds the host's refusal of `script` and the expansion's of `diagram`,
/// of rows of capacitor units on `process` with the gap between the rows
/// left unset, to each other: each refuses the matched group whose members
/// stand in the rows in unequal shares across the gap that the lowering
/// then derives, by the same members, rows and gap, each in its own words
/// of what to state, a script's `alike` and a diagram's symmetry statement.
fn derived_gap(
    label: &str,
    process: &Process,
    script_name: &str,
    script: &str,
    diagram: &str,
    schema: &Schema,
    facts: &Facts,
) {
    let Some(unpinned) = &process.unpinned else {
        return;
    };
    let module = (process.package.modules.iter())
        .find(|m| m.name == process.package.top)
        .expect("the top module");
    let inputs = Inputs::new(
        script_name,
        script.to_string(),
        unpinned.clone(),
        process.package.clone(),
        process.pdk.clone(),
    )
    .expect("the host's inputs");
    let Err(errors) = run(&inputs) else {
        panic!("{label}: the host takes the rows with the gap between them derived");
    };
    let stick_pdk = stick_frontend::Pdk::new(&process.name);
    let document = stick_frontend::read(diagram, schema).expect("the diagram reads");
    let values = stick_frontend::evaluate(&document, unpinned, stick_pdk.clone())
        .expect("the diagram evaluates");
    let switches = stick_frontend::switches(&document, unpinned, stick_pdk);
    let variant = stick_frontend::resolve(&document, &switches, &values, facts)
        .unwrap_or_else(|e| panic!("{label}: the diagram's variant: {e:?}"));
    let declared = stick_expansion::declarations(&variant, "diagram.stk", diagram)
        .unwrap_or_else(|e| panic!("{label}: the diagram's declarations: {e:?}"));
    let mut request = rows_inputs::request(&process.pdk, &declared, module, &[]);
    request.modules = rows_inputs::modules(&process.package, module);
    let Some(place_result::Result::Placed(placed)) = rows::messages::place(&request).result else {
        panic!("{label}: the diagram's rows don't place with the gap between them derived");
    };
    let rows = placed.rows.as_option().cloned().unwrap_or_default();
    let Err(refused) = stick_expansion::expand(&variant, &rows, facts) else {
        panic!("{label}: the expansion takes the rows with the gap between them derived");
    };
    // What each says of the members, the rows and the gap, before the
    // words of what to state, which are each format's.
    let head = |message: &str| {
        message
            .split(", which could move the members' centroids apart")
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let ours: Vec<String> = errors.iter().map(|e| head(&e.message)).collect();
    let theirs: Vec<String> = refused.iter().map(|d| head(&d.message)).collect();
    assert!(
        ours.iter().any(|m| m.contains("in unequal shares")),
        "{label}: the host's refusal: {ours:?}"
    );
    assert_eq!(
        ours, theirs,
        "{label}: the host's refusal of the derived gap differs from the expansion's"
    );
}

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// Of each case that names things of the graph, each of the script's names
/// and the diagram's name of the same thing.
const SAME: &[(&str, &[(&str, &str)])] = &[
    (
        "gaps_and_pads.stk.star",
        &[
            ("outn_column", "outn_col/t_out-top"),
            ("outp_column", "outp_col/t_out-top"),
            ("bend", "bend@t_out"),
            ("outn_end", "outn_end"),
            ("outp_end", "outp_end"),
        ],
    ),
    (
        "gaps_up_and_down.stk.star",
        &[
            ("outn_column", "outn_col/t_out-top"),
            ("outp_column", "outp_col/t_out-top"),
            ("bend", "bend@t_out"),
            ("outn_end", "outn_end"),
            ("outp_end", "outp_end"),
        ],
    ),
    (
        "image_gaps.stk.star",
        &[
            ("vss_column", "vss_col/bottom-t_vss_a"),
            ("out_column", "out_col/t_out_d-t_out_a"),
        ],
    ),
    (
        "holds.stk.star",
        &[
            ("outn_column", "outn_col/t_out-top"),
            ("vss_strap_ground", "strap.vss.ground-vss_col/ground"),
        ],
    ),
];

/// `name`, of the script of the case `case`, as the diagram names it.
fn same(case: &str, name: &str) -> String {
    SAME.iter()
        .find(|(c, _)| *c == case)
        .and_then(|(_, names)| names.iter().find(|(own, _)| *own == name))
        .map_or(name, |(_, theirs)| theirs)
        .to_string()
}

/// `statements`, each `no_end_pads`' `at` named as `rename` names its vias
/// and sorted by those names, after checking that it was sorted by its
/// own, as each format writes it.
fn renamed(label: &str, statements: &[Statement], rename: impl Fn(&str) -> String) -> Vec<Vec<u8>> {
    statements
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if let Some(statement::Kind::NoEndPads(r)) = &mut s.kind {
                assert!(r.at.is_sorted(), "{label}: `at` unsorted: {:?}", r.at);
                let mut at: Vec<String> = r.at.iter().map(|v| rename(v)).collect();
                at.sort();
                r.at = at;
            }
            s.encode_to_vec()
        })
        .collect()
}

/// `graph`'s withins without their names and labels, each format's text of
/// its statement, each item named as `rename` names it.
fn withins(graph: Option<&Graph>, rename: impl Fn(&str) -> String) -> Vec<Within> {
    let graph = graph.cloned().unwrap_or_default();
    graph
        .withins
        .into_iter()
        .map(|w| Within {
            name: String::new(),
            label: String::new(),
            item: rename(&w.item),
            ..w
        })
        .collect()
}

/// `graph`'s orders that name a pin's support, one of `rows`' objects of
/// that role, as Stick's expansion orders a column against the contacts
/// that it passes, without their names and labels, each item named as
/// `rename` names it.
fn support_orders(
    graph: Option<&Graph>,
    rows: &Rows,
    rename: impl Fn(&str) -> String,
) -> Vec<SpatialOrder> {
    let supports: Vec<&str> = (rows.objects.iter())
        .filter(|o| o.role.as_known() == Some(Role::SUPPORT))
        .map(|o| o.name.as_str())
        .collect();
    let graph = graph.cloned().unwrap_or_default();
    graph
        .orders
        .into_iter()
        .filter(|o| o.items.iter().any(|i| supports.contains(&i.as_str())))
        .map(|o| SpatialOrder {
            name: String::new(),
            label: String::new(),
            items: o.items.iter().map(|i| rename(i)).collect(),
            ..o
        })
        .collect()
}

/// `graph`'s distances without their names and labels, each item named as
/// `rename` names it.
fn distances(graph: Option<&Graph>, rename: impl Fn(&str) -> String) -> Vec<Distance> {
    let graph = graph.cloned().unwrap_or_default();
    graph
        .distances
        .into_iter()
        .map(|d| Distance {
            name: String::new(),
            label: String::new(),
            first: rename(&d.first),
            second: rename(&d.second),
            ..d
        })
        .collect()
}

/// `declarations`' bytes with no row's source, nor a gap's
/// (`StatedGap.source`), which a diagram's front end writes of its gap
/// statements' lines and the host doesn't, nor a meet's or a line-up's,
/// each format's line.
fn without_sources(mut declarations: Declarations) -> Vec<u8> {
    for frame in &mut declarations.frames {
        for row in &mut frame.rows {
            match row.row.as_mut() {
                Some(Row::Transistors(r)) => r.source = None,
                Some(Row::Taps(r)) => r.source = None,
                Some(Row::Resistors(r)) => r.source = None,
                Some(Row::Capacitors(r)) => r.source = None,
                Some(Row::CapacitorUnits(r)) => r.source = None,
                Some(Row::Instances(r)) => r.source = None,
                _ => {}
            }
        }
        for gap in &mut frame.gaps {
            gap.source.clear();
        }
    }
    for gap in &mut declarations.gaps {
        gap.source.clear();
    }
    for meet in &mut declarations.meets {
        meet.source = None;
    }
    for line_up in &mut declarations.line_ups {
        line_up.source = None;
    }
    for group in &mut declarations.fill_groups {
        group.source = None;
    }
    declarations.encode_to_vec()
}

/// Each of `meets`' bytes without its name and its range, each format's
/// text of it and its place in it.
fn meetings_of(meets: &[Meeting]) -> Vec<Vec<u8>> {
    meets
        .iter()
        .map(|m| {
            Meeting {
                name: String::new(),
                start: 0,
                end: 0,
                ..m.clone()
            }
            .encode_to_vec()
        })
        .collect()
}

fn authored_interface_of(iface: Option<&AuthoredInterface>) -> Option<AuthoredInterface> {
    let mut out = iface?.clone();
    out.start = 0;
    out.end = 0;
    for port in &mut out.ports {
        port.start = 0;
        port.end = 0;
        for site in &mut port.sites {
            site.start = 0;
            site.end = 0;
            for leaf in &mut site.leaves {
                leaf.label.clear();
                leaf.start = 0;
                leaf.end = 0;
            }
        }
    }
    for connect in &mut out.connects {
        connect.start = 0;
        connect.end = 0;
    }
    Some(out)
}

/// A process that cases are compared on: the PDK's name and descriptor,
/// the circuit, the images of its nets, the parameters and the children's
/// cells.
struct Process {
    name: String,
    pdk: Pdk,
    package: Package,
    images: NetImages,
    parameters: DynamicMessage,
    cells: Vec<Library>,
    /// The descriptors of the block's parameters, and its message's name.
    pool: Arc<DescriptorPool>,
    message: String,
    /// Of a case of rows of capacitor units whose parameters pin the gap
    /// between its rows (`channel`), the parameters with it unset.
    unpinned: Option<DynamicMessage>,
    /// The PDKs that the diagram's schema types its formulas by, as its
    /// block's parameters files are keyed by them: this process's alone
    /// but of a case of rows of capacitor units, which takes its block's
    /// PDKs where its `--units` flag names them, else each PDK that a
    /// `--units` flag names for its diagram, as its tables name them.
    pdks: Vec<String>,
}

/// What a case is of, which says what of the `Expanded`s is compared
/// beside what every case compares.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Of {
    /// Native rows alone.
    Rows,
    /// Rows of cells: the authored interface, the meets, the fill's
    /// exclusions and the graph whole.
    Cells,
    /// One of Stick's expansion's own fixtures: the graph item by item, the
    /// unpaired pins and the frames' names.
    Fixture,
    /// Rows of capacitor units: what the graphs join, the units' terminals'
    /// pairs and the feet's clearances.
    Units,
}

/// `name` as Stick's expansion names its thing, where a script's names
/// write its `/`, which they don't hold, as `~`.
fn slashed(name: &mut String) {
    if name.contains('~') {
        *name = name.replace('~', "/");
    }
}

/// `graph` with every name of its things and statements as Stick's
/// expansion names them ([`slashed`]).
fn stick_names(graph: &mut Graph) {
    use graph_rust_proto::ledare::routing::node::Kind;
    for n in &mut graph.nodes {
        match &mut n.kind {
            Some(Kind::Pin(p)) => slashed(&mut p.name),
            Some(Kind::Junction(j)) => slashed(&mut j.name),
            Some(Kind::Boundary(b)) => slashed(&mut b.name),
            Some(Kind::Via(v)) => {
                slashed(&mut v.name);
                if let Some(at) = &mut v.at {
                    slashed(at);
                }
                if let Some(on) = v.on.as_option_mut() {
                    slashed(&mut on.first);
                    slashed(&mut on.second);
                }
            }
            None => {}
        }
    }
    for s in &mut graph.segments {
        for name in [&mut s.name, &mut s.start, &mut s.end] {
            slashed(name);
        }
    }
    for a in &mut graph.accesses {
        for name in [&mut a.name, &mut a.pin, &mut a.landing] {
            slashed(name);
        }
        a.envelope.iter_mut().for_each(slashed);
    }
    for e in &mut graph.exports {
        slashed(&mut e.segment);
        e.parts.iter_mut().for_each(slashed);
    }
    for o in &mut graph.orders {
        slashed(&mut o.name);
        slashed(&mut o.label);
        o.items.iter_mut().for_each(slashed);
    }
    for c in &mut graph.correspondences {
        slashed(&mut c.name);
        for pair in &mut c.pairs {
            slashed(&mut pair.first);
            slashed(&mut pair.second);
        }
        if let Some(about) = c.about.as_option_mut() {
            slashed(&mut about.first);
            slashed(&mut about.second);
        }
    }
    for w in &mut graph.withins {
        for name in [&mut w.name, &mut w.item, &mut w.object, &mut w.label] {
            slashed(name);
        }
    }
    for d in &mut graph.distances {
        for name in [&mut d.name, &mut d.first, &mut d.second, &mut d.label] {
            slashed(name);
        }
    }
}

/// `graph`'s nodes, apart: the others, in their order, and those at the
/// pins of the rows of cells `cells`, sorted by their bytes, which a script
/// writes where the first thing that meets each is written, and Stick's
/// expansion at the join that takes it, where the two orders differ.
fn split_nodes(
    graph: &Graph,
    cells: &[String],
) -> (
    Vec<graph_rust_proto::ledare::routing::Node>,
    Vec<graph_rust_proto::ledare::routing::Node>,
) {
    use graph_rust_proto::ledare::routing::node::Kind;
    let at_cell = |n: &graph_rust_proto::ledare::routing::Node| match &n.kind {
        Some(Kind::Pin(p)) => cells
            .iter()
            .any(|row| p.source.starts_with(&format!("{row}."))),
        _ => false,
    };
    let (mut pins, others): (Vec<_>, Vec<_>) = graph.nodes.iter().cloned().partition(at_cell);
    pins.sort_by_key(|n| n.encode_to_vec());
    (others, pins)
}

/// `unpaired` without its places, each format's.
fn unplaced(unpaired: &[UnpairedPin]) -> Vec<UnpairedPin> {
    unpaired
        .iter()
        .map(|u| UnpairedPin {
            start: 0,
            end: 0,
            statement_start: 0,
            ..u.clone()
        })
        .collect()
}

/// The pairs that the expansion's fixtures' mirrored rows place, which their
/// circuit asks to match and doesn't mirror: as the drawing places a
/// diagram's rows by `Layout.place_rows`, which checks a mirrored row's
/// pairs against the schematic's, and the host by the same check, which
/// the expansion's own tests, expanding alone, never make, the fixtures'
/// block is given them as mirrored pairs (gates_facing_mirrored.stk's
/// `MA | MB` and `MC | MD`), as the expansion's lowered_test declares them
/// for that fixture, which both formats read.
const FIXTURE_PAIRS: &[(&str, &str)] = &[("MA", "MB"), ("MC", "MD")];

/// `package`'s top module with `pairs` declared as the schematic's
/// mirrored pairs (circuit.proto's `MirroredPair`).
fn declare_pairs(package: &mut Package, pairs: &[(&str, &str)]) {
    use circuit_rust_proto::ledare::{Intent, MirroredPair, intent, module};
    let top = package.top.clone();
    let module = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the top module");
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        panic!("the top module's netlist");
    };
    for (a, b) in pairs {
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Mirrored(Box::new(MirroredPair {
                a: a.to_string(),
                b: b.to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
}

/// Each cell of `library` as a Library of its own, its top that cell, on
/// `library`'s PDK, as each child's own target writes its cells, which the
/// rows' placement finds by their tops.
fn alone(library: &Library) -> Vec<Library> {
    library
        .cells
        .iter()
        .map(|cell| Library {
            top: cell.name.clone(),
            pdk: library.pdk.clone(),
            cells: vec![cell.clone()],
            ..Default::default()
        })
        .collect()
}

/// What the frames of `expanded` ask of their fill top to bottom
/// (`Expanded.frame_fills`), frame by frame: each statement's sources, its
/// correspondence, rails and rows' images by name, without its words and
/// place, which a script and a diagram write in their own. A script states
/// no frame's mirror left to right, which the comparison leaves out.
type AxisSources = (String, Vec<String>, Vec<(String, String)>);

fn frames_top_to_bottom(expanded: &Expanded) -> Vec<(String, Vec<AxisSources>)> {
    (expanded.frame_fills.iter())
        .map(|fill| {
            let axes = (fill.top_to_bottom.iter())
                .map(|axis| {
                    let images = (axis.images.iter())
                        .map(|pair| (pair.upper.clone(), pair.lower.clone()))
                        .collect();
                    (axis.correspondence.clone(), axis.rails.clone(), images)
                })
                .collect();
            (fill.frame.clone(), axes)
        })
        .collect()
}

/// Each of `messages`' bytes.
fn messages_of<M: Message>(messages: &[M]) -> Vec<Vec<u8>> {
    messages.iter().map(Message::encode_to_vec).collect()
}

/// The spacings, widths and same metals of `graph`, without their names
/// and labels.
fn unnamed(graph: Option<&Graph>) -> (Vec<Spacing>, Vec<Width>, Vec<SameMetal>) {
    let graph = graph.cloned().unwrap_or_default();
    (
        (graph.spacings.into_iter())
            .map(|s| Spacing {
                name: String::new(),
                label: String::new(),
                ..s
            })
            .collect(),
        (graph.widths.into_iter())
            .map(|w| Width {
                name: String::new(),
                label: String::new(),
                ..w
            })
            .collect(),
        (graph.same_metals.into_iter())
            .map(|m| SameMetal {
                name: String::new(),
                ..m
            })
            .collect(),
    )
}

fn main() {
    let flag = |name: &str| -> Option<String> {
        std::env::args().find_map(|arg| arg.strip_prefix(&format!("{name}=")).map(String::from))
    };
    let descriptors = flag("--descriptors").expect("--descriptors");
    let parameters_path = flag("--parameters").expect("--parameters");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pdks: Vec<&str> = args
        .iter()
        .filter_map(|arg| arg.strip_prefix("--pdk="))
        .collect();
    let cases: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with("--"))
        .map(String::as_str)
        .collect();
    assert!(!cases.is_empty(), "no case");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a file");
    let pool = Arc::new(DescriptorPool::decode(&read(&descriptors)).expect("a descriptor set"));
    // The parameters of the file at `path`, or where it is "", the
    // message's defaults.
    let parameters_of = |path: &str| {
        let mut parameters =
            DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the fixtures' message");
        if !path.is_empty() {
            parameters
                .merge(&read(path))
                .expect("the fixtures' parameters");
        }
        parameters
    };
    let process =
        |name: &str, descriptor: &str, circuit: &str, parameters: &str, cells: &[&str]| Process {
            name: name.to_string(),
            pdk: Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor"),
            package: Package::decode_from_slice(&read(circuit)).expect("a circuit"),
            images: NetImages::default(),
            parameters: parameters_of(parameters),
            cells: cells
                .iter()
                .map(|path| Library::decode_from_slice(&read(path)).expect("a child's cells"))
                .collect(),
            pool: pool.clone(),
            message: PARAMETERS.to_string(),
            unpinned: None,
            pdks: vec![name.to_string()],
        };
    let processes: Vec<Process> = pdks
        .iter()
        .map(|pdk_flag| {
            let parts: Vec<&str> = pdk_flag.split(':').collect();
            let [name, descriptor, circuit] = parts[..] else {
                panic!("--pdk={pdk_flag}: not --pdk=<name>:<descriptor>:<circuit>");
            };
            process(name, descriptor, circuit, &parameters_path, &[])
        })
        .collect();
    // The cases of rows of cells, by their prefix, and the process that
    // they are compared on.
    let cells_process = flag("--cells").map(|given| {
        let parts: Vec<&str> = given.split(':').collect();
        let [prefix, name, descriptor, circuit, libraries, parameters] = parts[..] else {
            panic!(
                "--cells={given}: not --cells=<prefix>:<pdk>:<descriptor>:<circuit>:\
                 <library>,...:<parameters>"
            );
        };
        let libraries: Vec<&str> = libraries.split(',').collect();
        (
            prefix.to_string(),
            process(name, descriptor, circuit, parameters, &libraries),
        )
    });
    // The cases of the expansion's fixtures' circuit, by their prefix, and
    // the processes that they are compared on: each PDK's, with that
    // circuit and the parameters' defaults, as the diagrams read none.
    let images_processes = flag("--images").map(|given| {
        let Some((prefix, circuit)) = given.split_once(':') else {
            panic!("--images={given}: not --images=<prefix>:<circuit>");
        };
        let processes: Vec<Process> = pdks
            .iter()
            .map(|pdk_flag| {
                let parts: Vec<&str> = pdk_flag.split(':').collect();
                process(parts[0], parts[1], circuit, "", &[])
            })
            .collect();
        (prefix.to_string(), processes)
    });
    // The process of the cases of Stick's expansion's own fixtures: their
    // block on its PDK, its circuit, its nets' images and its children's
    // cells, each a Library of its own, with the parameters' defaults.
    let fixtures_process = flag("--fixtures").map(|given| {
        let parts: Vec<&str> = given.split(':').collect();
        let [name, descriptor, circuit, images, library] = parts[..] else {
            panic!(
                "--fixtures={given}: not --fixtures=<pdk>:<descriptor>:<circuit>:<images>:\
                 <library>"
            );
        };
        let library = Library::decode_from_slice(&read(library)).expect("the children's cells");
        let mut found = Process {
            images: NetImages::decode_from_slice(&read(images)).expect("the nets' images"),
            cells: alone(&library),
            ..process(name, descriptor, circuit, "", &[])
        };
        declare_pairs(&mut found.package, FIXTURE_PAIRS);
        found
    });
    // The processes of the cases of rows of capacitor units, each with the
    // name of its diagram's file, and the PDKs of its diagram's block where
    // the flag names them, which may be more than it is compared on.
    let mut units_processes: Vec<(String, Process, Option<Vec<String>>)> = args
        .iter()
        .filter_map(|arg| arg.strip_prefix("--units="))
        .map(|given| {
            let parts: Vec<&str> = given.split(':').collect();
            // The diagram's block's PDKs, where the flag names them.
            let (fields, block) = match parts.len() {
                9 => (&parts[..8], Some(parts[8])),
                _ => (&parts[..], None),
            };
            let [
                diagram,
                message,
                descriptors,
                name,
                descriptor,
                circuit,
                images,
                parameters,
            ] = fields[..]
            else {
                panic!(
                    "--units={given}: not --units=<diagram>:<message>:<descriptors>:<pdk>:\
                     <descriptor>:<circuit>:<images>:<parameters>[:<pdk>,...]"
                );
            };
            let pool =
                Arc::new(DescriptorPool::decode(&read(descriptors)).expect("a descriptor set"));
            let bytes = read(parameters);
            let mut values =
                DynamicMessage::new_by_name(pool.clone(), message).expect("the fixture's message");
            values.merge(&bytes).expect("the fixture's parameters");
            // `UnitsParameters.channel`, the gap between the rows, field 7,
            // left unset where it is set.
            let unset = without_field(&bytes, CHANNEL);
            let unpinned = (unset.len() != bytes.len()).then(|| {
                let mut values = DynamicMessage::new_by_name(pool.clone(), message)
                    .expect("the fixture's message");
                values.merge(&unset).expect("the fixture's parameters");
                values
            });
            let found = Process {
                name: name.to_string(),
                pdk: Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor"),
                package: Package::decode_from_slice(&read(circuit)).expect("a circuit"),
                images: NetImages::decode_from_slice(&read(images)).expect("the nets' images"),
                parameters: values,
                cells: Vec::new(),
                pool,
                message: message.to_string(),
                unpinned,
                pdks: Vec::new(),
            };
            let block = block.map(|pdks| pdks.split(',').map(String::from).collect());
            (diagram.to_string(), found, block)
        })
        .collect();
    // Each diagram's PDKs: its block's, where a flag names them, else every
    // one that a flag compares it on.
    let units_pdks: Vec<(String, String)> = units_processes
        .iter()
        .map(|(diagram, process, _)| (diagram.clone(), process.name.clone()))
        .collect();
    for (diagram, process, block) in &mut units_processes {
        process.pdks = block.take().unwrap_or_else(|| {
            (units_pdks.iter())
                .filter(|(d, _)| d == diagram)
                .map(|(_, pdk)| pdk.clone())
                .collect()
        });
    }
    for case in &cases {
        let (script_path, diagram_path) = case.split_once(':').expect("a script and a diagram");
        let script_name = Path::new(script_path)
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a file's name");
        let diagram_name = Path::new(diagram_path)
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a file's name");
        let units: Vec<&Process> = (units_processes.iter())
            .filter(|(diagram, _, _)| diagram == diagram_name)
            .map(|(_, process, _)| process)
            .collect();
        if !units.is_empty() {
            // A diagram with subcells, whose rows of units its subcells
            // hold, is compared as a case of subcells is.
            for process in units {
                if with_subcells(
                    process,
                    &String::from_utf8(read(diagram_path)).expect("UTF-8"),
                ) {
                    compare_subcells(case, process, &read);
                } else {
                    compare(case, process, &read, Of::Units);
                }
            }
            continue;
        }
        if diagram_path.contains("/expansion/fixtures/") {
            let process = fixtures_process.as_ref().expect("--fixtures");
            compare(case, process, &read, Of::Fixture);
            continue;
        }
        match (&cells_process, &images_processes) {
            (Some((prefix, process)), _) if script_name.starts_with(prefix.as_str()) => {
                compare(case, process, &read, Of::Cells);
            }
            (_, Some((prefix, processes))) if script_name.starts_with(prefix.as_str()) => {
                for process in processes {
                    compare(case, process, &read, Of::Rows);
                }
            }
            _ if script_name.starts_with(SUBCELLS) => {
                for process in &processes {
                    compare_subcells(case, process, &read);
                }
            }
            _ => {
                for process in &processes {
                    compare(case, process, &read, Of::Rows);
                }
            }
        }
    }
}

/// The facts that Stick's front end reads of `package`, the block's
/// circuit, with `images`, its nets' images, on `pdk`: its devices, ports
/// and pairs, the nets' images, and the PDK's layers.
fn facts_of(package: &Package, images: &NetImages, pdk: &Pdk) -> Facts {
    let layers = PdkLayers {
        layers: (pdk.layout.layers.iter().map(|l| l.name.clone()))
            .chain(pdk.layout.cuts.iter().map(|c| c.name.clone()))
            .collect(),
        metals: pdk.layout.metals.clone(),
        min_widths: (pdk.layout.layers.iter())
            .filter(|l| l.min_width_nm > 0)
            .map(|l| (l.name.clone(), l.min_width_nm))
            .collect(),
        min_spaces: (pdk.layout.layers.iter())
            .filter(|l| l.min_space_nm > 0)
            .map(|l| (l.name.clone(), l.min_space_nm))
            .collect(),
        grid: pdk.grid_nm,
        // The vias' pads, which only a strap on one terminal alone as
        // its pin reads, as no case here writes one.
        pads: Default::default(),
        // The vias' cuts, which only judge two rows' facing joins that
        // stand too near for a via each, as no case here writes one.
        cuts: Default::default(),
        // The figures of a matched device's cuts, which judge the same
        // facing joins alone.
        matched: Default::default(),
        // The diodes' bodies, which a row of a diode's body reads, as no
        // case here draws one.
        diode_bodies: Default::default(),
    };
    Facts::new(package, images, layers)
        .expect("the facts")
        .without_port_pin_check()
}

/// Holds `case`, a script's path and a diagram's, `<script>:<diagram>`, of
/// subcells, to each other on `process`, as the module's documentation
/// says.
fn compare_subcells(case: &str, process: &Process, read: &dyn Fn(&str) -> Vec<u8>) {
    let Process {
        name,
        pdk,
        package,
        images,
        parameters,
        cells: children,
        pool,
        message,
        ..
    } = process;
    let module = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("the top module");
    let facts = facts_of(package, images, pdk);
    let stick_pdk = stick_frontend::Pdk::new(name);
    let schema = Schema::new(pool, message, &schema_pdks(process)).expect("the schema");
    let (script_path, diagram_path) = case.split_once(':').expect("a script and a diagram");
    let file = |path: &str| {
        Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a file's name")
            .to_string()
    };
    let (script_name, diagram_name) = (file(script_path), file(diagram_path));
    let script = String::from_utf8(read(script_path)).expect("UTF-8");
    let diagram = String::from_utf8(read(diagram_path)).expect("UTF-8");
    let label = format!("{script_name} on {name}");
    let document =
        stick_frontend::read(&diagram, &schema).unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
    // The block's `subcell_depth`, which both are drawn at: as deep as the
    // diagram's call tree nests.
    let depth = (stick_frontend::levels(&document).values())
        .map(|&(level, _)| level)
        .max()
        .unwrap_or(1);
    let inputs = || {
        Inputs::new(
            &script_name,
            script.clone(),
            parameters.clone(),
            package.clone(),
            pdk.clone(),
        )
        .expect("the host's inputs")
        .with_cells(children.clone())
        .with_depth(depth)
    };
    let shown = |errors: Vec<procedural_layout::Diagnostic>| -> String {
        errors
            .iter()
            .map(|e| e.render(&script_name, &script))
            .collect()
    };
    let planned = procedural_layout::plan(&inputs())
        .unwrap_or_else(|errors| panic!("{label}: the host's plan fails:\n{}", shown(errors)));
    let values = stick_frontend::evaluate(&document, parameters, stick_pdk.clone())
        .unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
    let switches = stick_frontend::switches(&document, parameters, stick_pdk.clone());
    let variant = stick_frontend::resolve(&document, &switches, &values, &facts)
        .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
    // Each script's subcell's name as the diagram names it: a script's
    // subcell placed as a call of its function with arguments is named by
    // the call, `tile(0)`, which no `def` can be named, so the diagram's
    // subcell at its place in the order of each's subcells, the defs' order
    // and the calls' (a diagram's subcells stand in its defs' order), stands
    // for it; any other is named alike in both.
    assert_eq!(
        planned.subcells.len(),
        variant.subcells.len(),
        "{label}: the script and the diagram have as many subcells"
    );
    let named: BTreeMap<String, String> = (planned.subcells.iter().zip(&variant.subcells))
        .map(|((_, ours), theirs)| {
            let name = if ours.function.is_empty() {
                ours.name.clone()
            } else {
                theirs.name.clone()
            };
            (ours.name.clone(), name)
        })
        .collect();
    let mut ours: Vec<(String, usize, Vec<u8>)> = (planned.subcells.iter())
        .map(|(level, part)| {
            let mut renamed = part.clone();
            renamed.name = named[&part.name].clone();
            renamed.subcells = (part.subcells.iter())
                .map(|callee| named[callee].clone())
                .collect();
            renamed.subcells.sort();
            renamed.function.clear();
            renamed.arguments.clear();
            (renamed.name.clone(), *level, renamed.encode_to_vec())
        })
        .collect();
    let mut theirs: Vec<(String, usize, Vec<u8>)> = (variant.subcells.iter())
        .map(|s| (s.name.clone(), s.level, s.part.message().encode_to_vec()))
        .collect();
    ours.sort();
    theirs.sort();
    assert!(!ours.is_empty(), "{label}: the case has subcells");
    assert_eq!(ours, theirs, "{label}: the parts differ from the diagram's");
    for (_, part) in planned
        .subcells
        .iter()
        .filter(|(_, p)| p.subcells.is_empty())
    {
        let outputs = run(&inputs().of_subcell(part.clone())).unwrap_or_else(|errors| {
            panic!(
                "{label}: the host refuses the subcell {}:\n{}",
                part.name,
                shown(errors)
            )
        });
        let theirs = &named[&part.name];
        let subcell = (variant.subcells.iter())
            .find(|s| s.name == *theirs)
            .expect("the diagram's subcell");
        let text = stick_frontend::derived(&document, Some(theirs)).expect("a derived source");
        let derived = stick_frontend::read_resolved(
            &text,
            &schema,
            parameters,
            stick_pdk.clone(),
            &facts,
            Some(stick_frontend::Scope::Subcell(&subcell.part, &[])),
        )
        .unwrap_or_else(|e| panic!("{diagram_name}'s {theirs}: {e:?}"));
        let declared = stick_expansion::declarations(&derived, theirs, &text)
            .unwrap_or_else(|e| panic!("{diagram_name}'s {theirs}: {e:?}"));
        assert_eq!(
            without_sources(outputs.declarations.clone()),
            without_sources(declared.clone()),
            "{label}: the subcell {}'s rows' declarations differ from the diagram's {theirs}'s",
            part.name
        );
        let stated: Vec<statements::Stated> = (outputs.statements.statements.iter())
            .map(|s| statements::from_message(s).expect("a statement"))
            .collect();
        let mut request = rows_inputs::request(pdk, &declared, module, &stated);
        request.cells = children.clone();
        request.modules = rows_inputs::modules(package, module);
        // Of a capacitor that the subcell draws in part, the units that its
        // rows are to draw, its part's count, as the build's rows step
        // gives them (rows/placing.rs).
        request.units = rows_inputs::own_units(module, Some(part), &[]);
        let Some(place_result::Result::Placed(placed)) = rows::messages::place(&request).result
        else {
            panic!("{label}: the diagram's subcell {theirs}'s rows don't place");
        };
        assert!(
            Some(&outputs.rows) == placed.rows.as_option(),
            "{label}: the subcell {}'s rows placed differ from the diagram's {theirs}'s",
            part.name
        );
    }
}

/// Holds `case`, a script's path and a diagram's, `<script>:<diagram>`, to
/// each other on `process`, as the module's documentation says of a case
/// of what `of` says.
fn compare(case: &str, process: &Process, read: &dyn Fn(&str) -> Vec<u8>, of: Of) {
    let Process {
        name,
        pdk,
        package,
        images,
        parameters,
        cells: children,
        pool,
        message,
        ..
    } = process;
    let module = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .expect("the top module");
    let facts = facts_of(package, images, pdk);
    let stick_pdk = stick_frontend::Pdk::new(name);
    let schema = Schema::new(pool, message, &schema_pdks(process)).expect("the schema");
    let (script_path, diagram_path) = case.split_once(':').expect("a script and a diagram");
    let file = |path: &str| {
        Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a file's name")
            .to_string()
    };
    let (script_name, diagram_name) = (file(script_path), file(diagram_path));
    let script = String::from_utf8(read(script_path)).expect("UTF-8");
    let diagram = String::from_utf8(read(diagram_path)).expect("UTF-8");
    let label = format!("{script_name} on {name}");
    let inputs = Inputs::new(
        &script_name,
        script.clone(),
        parameters.clone(),
        package.clone(),
        pdk.clone(),
    )
    .expect("the host's inputs")
    .with_cells(children.clone())
    .without_port_pin_check();
    let found = run(&inputs);
    let document =
        stick_frontend::read(&diagram, &schema).unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
    let values = stick_frontend::evaluate(&document, parameters, stick_pdk.clone())
        .unwrap_or_else(|e| panic!("{diagram_name}: {e:?}"));
    let switches = stick_frontend::switches(&document, parameters, stick_pdk.clone());
    let variant = stick_frontend::resolve(&document, &switches, &values, &facts)
        .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
    let declared = stick_expansion::declarations(&variant, &diagram_name, &diagram)
        .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
    // The request that places the diagram's rows, as Stick's rows step
    // makes it, with the children's cells and the modules that the circuit's
    // instances name (place_rows.rs).
    let request_of = |stated: &[statements::Stated]| {
        let mut request = rows_inputs::request(pdk, &declared, module, stated);
        request.cells = children.clone();
        request.modules = rows_inputs::modules(package, module);
        request
    };
    if script_name.starts_with("refused_") {
        let errors = found.expect_err("the host refuses the case");
        let Some(place_result::Result::Problems(problems)) =
            rows::messages::place(&request_of(&[])).result
        else {
            panic!("{label}: the diagram's rows place");
        };
        let words = problems.failure.as_option().map(|f| f.words.clone());
        assert_eq!(
            errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>(),
            words.into_iter().collect::<Vec<_>>(),
            "{label}: the host's refusal differs from the placement's of the diagram"
        );
        return;
    }
    // A fixture that Stick's expansion refuses, as one of the matched
    // groups' centroids could move apart, the host refuses in the same words.
    if of == Of::Fixture
        && let Err(errors) = &found
    {
        let Some(place_result::Result::Placed(placed)) =
            rows::messages::place(&request_of(&[])).result
        else {
            panic!("{label}: the diagram's rows don't place");
        };
        let rows = placed.rows.as_option().cloned().unwrap_or_default();
        let Err(refused) = stick_expansion::expand(&variant, &rows, &facts) else {
            let shown: String = errors
                .iter()
                .map(|e| e.render(&script_name, &script))
                .collect();
            panic!("{label}: the host refuses what Stick takes:\n{shown}")
        };
        assert_eq!(
            errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>(),
            refused
                .iter()
                .map(|d| d.message.clone())
                .collect::<Vec<_>>(),
            "{label}: the host's refusal differs from the expansion's of the diagram"
        );
        return;
    }
    let mut outputs = found.unwrap_or_else(|errors| {
        let shown: String = errors
            .iter()
            .map(|e| e.render(&script_name, &script))
            .collect();
        panic!("{label}: the host refuses what Stick takes:\n{shown}")
    });
    if of == Of::Fixture
        && let Some(graph) = outputs.expanded.graph.as_option_mut()
    {
        stick_names(graph);
    }
    assert_eq!(
        without_sources(outputs.declarations.clone()),
        without_sources(declared.clone()),
        "{label}: the rows' declarations differ from the diagram's"
    );
    let stated: Vec<statements::Stated> = outputs
        .statements
        .statements
        .iter()
        .map(|s| statements::from_message(s).expect("a statement"))
        .collect();
    let Some(place_result::Result::Placed(placed)) =
        rows::messages::place(&request_of(&stated)).result
    else {
        panic!("{label}: the diagram's rows don't place");
    };
    assert!(
        Some(&outputs.rows) == placed.rows.as_option(),
        "{label}: the rows placed differ from the diagram's"
    );
    // The statements that both state, byte for byte, and the graph's
    // spacings, widths and same metals but for their names and labels, each
    // format's text of its statement.
    let expanded = stick_expansion::expand(&variant, &outputs.rows, &facts)
        .unwrap_or_else(|e| panic!("{diagram_name} on {name}: {e:?}"));
    let theirs = |name: &str| name.to_string();
    let ours = |name: &str| same(&script_name, name);
    assert_eq!(
        renamed(&label, &outputs.expanded.statements, ours),
        renamed(&label, &expanded.statements, theirs),
        "{label}: the layout's statements differ from the diagram's"
    );
    assert_eq!(
        distances(outputs.expanded.graph.as_option(), ours),
        distances(expanded.graph.as_option(), theirs),
        "{label}: the graph's distances differ from the diagram's"
    );
    assert_eq!(
        withins(outputs.expanded.graph.as_option(), ours),
        withins(expanded.graph.as_option(), theirs),
        "{label}: the graph's withins differ from the diagram's"
    );
    assert_eq!(
        support_orders(outputs.expanded.graph.as_option(), &outputs.rows, ours),
        support_orders(expanded.graph.as_option(), &outputs.rows, theirs),
        "{label}: the graph's orders against pins' supports differ from the diagram's"
    );
    assert_eq!(
        outputs.expanded.top_to_bottom, expanded.top_to_bottom,
        "{label}: whether fill mirroring across the middle row is asked differs from the diagram's"
    );
    assert_eq!(
        frames_top_to_bottom(&outputs.expanded),
        frames_top_to_bottom(&expanded),
        "{label}: what the frames ask of their fill top to bottom differs from the diagram's"
    );
    assert_eq!(
        messages_of(&outputs.expanded.fill_exclusions),
        messages_of(&expanded.fill_exclusions),
        "{label}: the fill's exclusions differ from the diagram's"
    );
    let (host, stick) = (
        unnamed(outputs.expanded.graph.as_option()),
        unnamed(expanded.graph.as_option()),
    );
    assert_eq!(
        host, stick,
        "{label}: the graph's statements differ from the diagram's"
    );
    if script_name == "holds.stk.star" {
        // A within of each kind, and an order against each support.
        let found = withins(outputs.expanded.graph.as_option(), ours);
        assert!(
            found.iter().any(|w| w.points) && found.iter().any(|w| !w.layers.is_empty()),
            "{label}: {found:?}"
        );
        let orders = support_orders(outputs.expanded.graph.as_option(), &outputs.rows, ours);
        assert!(
            !orders.is_empty() && orders.iter().all(|o| o.own),
            "{label}: {orders:?}"
        );
    }
    if script_name == "mirrored.stk.star" || script_name == "image_gaps.stk.star" {
        assert!(
            outputs.expanded.top_to_bottom,
            "{label}: marked top to bottom"
        );
    }
    if script_name == "image_gaps.stk.star" {
        // Two sets of gaps held alike, as the diagram's mirror_y keeps them
        // each other's images.
        let alike = (outputs.expanded.statements.iter())
            .filter(|s| matches!(s.kind, Some(statement::Kind::Alike(_))))
            .count();
        assert_eq!(alike, 2, "{label}");
    }
    if script_name == "statements.stk.star" {
        // A width's layers as written, one repeated and out of order,
        // where `Design.width` writes them sorted, each once.
        assert_eq!(host.1[0].layers, ["m3", "m2", "m3"], "{label}");
    }
    if of == Of::Fixture {
        // The graph whole, each list in its order, the cells' pins' nodes
        // apart ([`split_nodes`]).
        let cells: Vec<String> = (outputs.declarations.frames.iter())
            .flat_map(|f| &f.rows)
            .filter_map(|r| match &r.row {
                Some(Row::Instances(cells)) => match &cells.name.as_option()?.value {
                    Some(placement_rust_proto::ledare::rows::value::Value::Str(name)) => {
                        Some(name.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        // The statements' names and labels are each format's text of the
        // statement, as above.
        let statements_unnamed = |graph: Option<&Graph>| {
            let mut graph = graph.cloned().unwrap_or_default();
            let (spacings, widths, same_metals) = unnamed(Some(&graph));
            graph.spacings = spacings;
            graph.widths = widths;
            graph.same_metals = same_metals;
            graph.distances = distances(Some(&graph), |n| n.to_string());
            graph
        };
        let (ours, theirs) = (
            statements_unnamed(outputs.expanded.graph.as_option()),
            statements_unnamed(expanded.graph.as_option()),
        );
        assert_eq!(
            split_nodes(&ours, &cells),
            split_nodes(&theirs, &cells),
            "{label}: the nodes differ"
        );
        assert_eq!(
            ours.segments, theirs.segments,
            "{label}: the segments differ"
        );
        assert_eq!(
            ours.accesses, theirs.accesses,
            "{label}: the accesses differ"
        );
        assert_eq!(ours.exports, theirs.exports, "{label}: the exports differ");
        assert_eq!(ours.orders, theirs.orders, "{label}: the orders differ");
        assert_eq!(
            ours.correspondences, theirs.correspondences,
            "{label}: the correspondences differ"
        );
        assert_eq!(ours.withins, theirs.withins, "{label}: the withins differ");
        assert_eq!(ours.widths, theirs.widths, "{label}: the widths differ");
        assert!(
            Graph {
                nodes: Vec::new(),
                ..ours.clone()
            } == Graph {
                nodes: Vec::new(),
                ..theirs.clone()
            },
            "{label}: the graph differs from the diagram's"
        );
        // The unpaired pins, but for their places, each format's, the
        // script's at the call that made the pin's terminal and at the
        // correspondence's.
        for unpaired in &outputs.expanded.unpaired {
            let at = |n: u32| &script[n as usize..];
            assert!(
                at(unpaired.start).starts_with("contacts(")
                    || at(unpaired.start).starts_with("terminal("),
                "{label}: {unpaired:?}"
            );
            assert!(
                at(unpaired.statement_start).starts_with("correspondence("),
                "{label}: {unpaired:?}"
            );
        }
        assert_eq!(
            unplaced(&outputs.expanded.unpaired),
            unplaced(&expanded.unpaired),
            "{label}: the unpaired pins differ from the diagram's"
        );
        if outputs.declarations.frames.len() > 1 {
            let names = |e: &expansion_rust_proto::ledare::stick::Expanded| -> Vec<String> {
                e.frames.iter().map(|f| f.name.clone()).collect()
            };
            assert_eq!(
                names(&outputs.expanded),
                names(&expanded),
                "{label}: the frames' names differ from the diagram's"
            );
        }
        // What each case shows of the topology, so that none is compared
        // empty.
        let graph = &ours;
        let landed = |n: &graph_rust_proto::ledare::routing::Node| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Via(v)) => {
                v.on.as_option().is_some()
            }
            _ => false,
        };
        let shown = match script_name.as_str() {
            "gates_facing_mirrored.stk.star" => graph
                .correspondences
                .iter()
                .flat_map(|c| &c.pairs)
                .any(|p| p.first == p.second),
            "cells_landing_straddle_wide.stk.star" => graph.nodes.iter().any(landed),
            "cells_layers.stk.star" => !outputs.expanded.unpaired.is_empty(),
            "frames_mirror_y.stk.star" => {
                outputs.declarations.frames.len() == 2
                    && outputs.declarations.align.as_option().is_some()
            }
            _ => true,
        };
        assert!(shown, "{label}: the case shows nothing of what it is for");
    }
    if of == Of::Units {
        compare_units(&label, &outputs, &expanded, pdk);
        if script_name == "units.stk.star" {
            derived_gap(
                &label,
                process,
                &script_name,
                &script,
                &diagram,
                &schema,
                &facts,
            );
        }
    }
    if of == Of::Cells {
        assert_eq!(
            authored_interface_of(outputs.expanded.authored_interface.as_option()),
            authored_interface_of(expanded.authored_interface.as_option()),
            "{label}: the authored interface differs from the diagram's"
        );
        assert_eq!(
            messages_of(&outputs.expanded.fill_exclusions),
            messages_of(&expanded.fill_exclusions),
            "{label}: the fill's exclusions differ from the diagram's"
        );
        assert_eq!(
            meetings_of(&outputs.expanded.meets),
            meetings_of(&expanded.meets),
            "{label}: the meets differ from the diagram's"
        );
        assert!(
            outputs.expanded.graph == expanded.graph,
            "{label}: the graph differs from the diagram's"
        );
        assert!(
            outputs
                .expanded
                .authored_interface
                .as_option()
                .is_some_and(|iface| !iface.ports.is_empty()),
            "{label}: the case declares an authored interface"
        );
        if script_name == "cells_line_up.stk.star" {
            // A line-up joins nothing: neither format writes it as a meet,
            // whose pins the drawing would check touch.
            assert!(
                !outputs.declarations.line_ups.is_empty()
                    && outputs.declarations.meets.is_empty()
                    && outputs.expanded.meets.is_empty()
                    && expanded.meets.is_empty(),
                "{label}: the case lines up, and writes no meet"
            );
        } else {
            assert!(
                !outputs.expanded.meets.is_empty(),
                "{label}: the case meets"
            );
        }
    }
}
