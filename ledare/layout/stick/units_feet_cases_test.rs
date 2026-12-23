// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Holds a table of diagrams of two rows of capacitor units, `upper` and
//! `lower`, whose feet of C1 one wire takes across their channel, to what
//! Stick makes of them (proposals/done/frame_fill.md, step 3; stick_format.md,
//! "Passive rows" and "Where the joins stand"), on sky130A's layers, as the
//! wire's column lands on its `m4` from `m5`, and gf180mcuD's feet's wire is
//! its top metal.
//!
//! The diagrams are written from two templates, each on its block's
//! circuit, its nets' images and its parameters that a flag names:
//!
//! - `two_bit`, of `diagram_facing_feet` (two_bit.schi.star): one unit of C1
//!   in each row, two feet of b1. Each case writes the two feet in one
//!   order, upper first or lower first; the rows place them aligned, or the
//!   lower one left or right of the upper one; and the column `b1_col` stands
//!   between them as written, in brackets with the first, with the second or
//!   with both, or is absent.
//! - `pair`, of `pair_centroid` (pair_units.schi.star): two units of C1 in
//!   each row, staggered, the upper row's at the first and third places and
//!   the lower row's at the second and fourth, four feet of bn, of which
//!   halves of the rows take one or two, and `bn_col` in brackets with some.
//!
//! Each case's outcome is one of: the front end refuses the order written,
//! as two rows' joins with no column between them are written the upper
//! row's first (`Unwritten`); the two facing feet share one via (`Shared`);
//! each foot takes a via of its own (`Apart`); or the expansion refuses the
//! join written as the case names, naming the column (`Refused`). Where the
//! column stands, it stands where the text puts it: right of every foot
//! written before it, or before its brackets, and left of every one written
//! after, each foot by the middle of its window as the rows place it, the
//! column by the stops that its landing stands between, or by its run's
//! neighbours.
//!
//! A test of Ledare's in this package, which may see Stick's expansion.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::Package;
use graph_rust_proto::ledare::routing::node::Kind;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, Node};
use net_images_rust_proto::ledare::NetImages;
use pdk_rust_proto::ledare::Pdk;
use placed_rust_proto::ledare::rows::Rows;
use placement_rust_proto::ledare::rows::place_result;
use stick_frontend::{Facts, PdkLayers, Schema};

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The facts that Stick's front end reads of `package` with `images` on
/// `pdk`: its devices, ports and pairs, the nets' images, and the PDK's
/// layers, as procedural_comparisons_test reads them.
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
        pads: Default::default(),
        cuts: Default::default(),
        matched: Default::default(),
        diode_bodies: Default::default(),
    };
    Facts::new(package, images, layers)
        .expect("the facts")
        .without_port_pin_check()
}

/// A block's inputs that a flag names.
struct Block {
    name: String,
    pool: Arc<DescriptorPool>,
    message: String,
    values: DynamicMessage,
    pdk: Pdk,
    package: Package,
    facts: Facts,
}

/// The rows of the two templates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Upper,
    Lower,
}

impl Row {
    fn name(self) -> &'static str {
        match self {
            Row::Upper => "upper",
            Row::Lower => "lower",
        }
    }
}

/// A join of the wire that takes the feet: a row's feet of the net, or of
/// one half of it, the column, or brackets.
#[derive(Clone, Debug)]
enum Item {
    Feet(Row, Option<&'static str>),
    Column,
    Bracket(Vec<Item>),
}

/// Where a foot's join stands from the column as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Written {
    Before,
    Among,
    After,
}

/// What Stick makes of a case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Expect {
    /// The front end refuses the joins' order.
    Unwritten,
    /// The two facing feet share one via.
    Shared,
    /// Each foot takes a via of its own.
    Apart,
    /// The expansion refuses the join of this row, or of this half of it,
    /// naming the column.
    Refused(Row, Option<&'static str>),
}

/// A template's words: its net, its capacitor, its column and its track.
struct Template {
    net: &'static str,
    capacitor: &'static str,
    column: &'static str,
    track: &'static str,
}

const TWO_BIT: Template = Template {
    net: "b1",
    capacitor: "C1",
    column: "b1_col",
    track: "t_b1",
};

const PAIR: Template = Template {
    net: "bn",
    capacitor: "C1",
    column: "bn_col",
    track: "t_bn",
};

/// A case of the table.
struct Case {
    name: String,
    block: &'static str,
    upper: &'static str,
    lower: &'static str,
    joins: Vec<Item>,
    expect: Expect,
}

impl Case {
    fn template(&self) -> &'static Template {
        match self.block {
            "two_bit" => &TWO_BIT,
            _ => &PAIR,
        }
    }

    /// The text of a join.
    fn text(&self, item: &Item) -> String {
        let t = self.template();
        match item {
            Item::Feet(row, None) => format!("contacts({})", row.name()),
            Item::Feet(row, Some(half)) => {
                format!("contacts({half}({}))", row.name())
            }
            Item::Column => t.column.to_string(),
            Item::Bracket(items) => format!(
                "[{}]",
                items
                    .iter()
                    .map(|i| self.text(i))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }

    /// Whether the wire lists the column.
    fn lists_column(&self) -> bool {
        fn lists(items: &[Item]) -> bool {
            items.iter().any(|i| match i {
                Item::Column => true,
                Item::Bracket(items) => lists(items),
                Item::Feet(..) => false,
            })
        }
        lists(&self.joins)
    }

    /// Each feet join, with where it stands from the column as written.
    fn written(&self) -> Vec<(Row, Option<&'static str>, Written)> {
        let column = self.joins.iter().position(|i| match i {
            Item::Column => true,
            Item::Bracket(items) => items.iter().any(|i| matches!(i, Item::Column)),
            Item::Feet(..) => false,
        });
        let mut feet = Vec::new();
        for (n, item) in self.joins.iter().enumerate() {
            let side = match column {
                Some(c) if n < c => Written::Before,
                Some(c) if n == c => Written::Among,
                _ => Written::After,
            };
            match item {
                Item::Feet(row, half) => feet.push((*row, *half, side)),
                Item::Bracket(items) => {
                    for item in items {
                        if let Item::Feet(row, half) = item {
                            feet.push((*row, *half, side));
                        }
                    }
                }
                Item::Column => {}
            }
        }
        feet
    }

    /// The diagram's text.
    fn diagram(&self) -> String {
        let joins = (self.joins.iter())
            .map(|i| self.text(i))
            .collect::<Vec<_>>()
            .join(", ");
        let t = self.template();
        let column = if self.lists_column() {
            format!(
                "                {} := column(net(\"{}\"), layer = \"m5\", unordered = [upper], to = \
                 \"top\"),\n",
                t.column, t.net
            )
        } else {
            String::new()
        };
        let extra_port = if self.lists_column() {
            format!("            expose(port(\"{}\"), {}),\n", t.net, t.column)
        } else {
            String::new()
        };
        let (upper, lower) = (self.upper, self.lower);
        match self.block {
            "two_bit" => format!(
                r#"above_plate = "m4"

layout(
    frames = [
        frame(
            columns = [
                top_col := column(net("top"), to = ["bottom", "top"]),
                left_end(upper, lower, tie),
{column}                right_end(upper, lower, tie),
                exit_col := column(net("b1"), to = "top"),
                bd_col := column(net("bd"), to = ["bottom", "top"]),
                b0_col := column(net("b0"), to = ["bottom", "top"]),
                vss_col := column(net("vss"), to = ["bottom", "top"]),
            ],
            rows = [
                upper := capacitor_units("{upper}", legs = "down"),
                t_bd := track(wire(net("bd"), contacts(upper), bd_col, layer = above_plate)),
                t_b1 := track(wire(net("b1"), {joins}, exit_col, layer = above_plate)),
                t_b0 := track(wire(net("b0"), contacts(lower), b0_col, layer = above_plate)),
                lower := capacitor_units("{lower}", legs = "up"),
                tie := rail(net("vss"), vss_col),
            ],
            straps = [
                strap(net("top"), top_col, contacts(upper), layer = above_plate),
                strap(net("top"), top_col, contacts(lower), layer = above_plate),
            ],
        ),
    ],
    statements = [exact_gap(upper, lower, p().channel)],
    interface = interface(
        exports = [
            expose(port("top"), top_col),
            expose(port("bd"), bd_col),
            expose(port("b0"), b0_col),
            expose(port("vss"), vss_col),
{extra_port}        ],
    ),
)
"#
            ),
            _ => format!(
                r#"above_plate = "m4"

layout(
    frames = [
        frame(
            columns = [
                top_col := column(net("top"), to = ["bottom", "top"]),
                left_end(upper, lower, tie),
{column}                right_end(upper, lower, tie),
                exit_col := column(net("bn"), to = "top"),
                bp_col := column(net("bp"), to = ["bottom", "top"]),
                vss_col := column(net("vss"), to = ["bottom", "top"]),
            ],
            rows = [
                upper := capacitor_units("{upper}", legs = "down"),
                t_bn := track(wire(net("bn"), {joins}, exit_col, layer = above_plate)),
                t_bp := track(
                    wire(net("bp"), contacts(upper), contacts(lower), bp_col, layer = above_plate),
                ),
                lower := capacitor_units("{lower}", legs = "up"),
                tie := rail(net("vss"), vss_col),
            ],
            straps = [
                strap(net("top"), top_col, contacts(upper), layer = above_plate),
                strap(net("top"), top_col, contacts(lower), layer = above_plate),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port("top"), top_col),
            expose(port("bp"), bp_col),
            expose(port("vss"), vss_col),
{extra_port}        ],
    ),
)
"#
            ),
        }
    }
}

/// Where the rows place the two_bit template's two feet of C1.
#[derive(Clone, Copy, Debug)]
enum Place {
    Aligned,
    LowerLeft,
    LowerRight,
}

/// Where the column stands in the two_bit template's wire.
#[derive(Clone, Copy, Debug)]
enum Mode {
    Absent,
    Between,
    WithFirst,
    WithSecond,
    WithBoth,
}

/// The two_bit template's cases, the written order, the place and the
/// column's each, and their outcomes.
fn two_bit_cases() -> Vec<Case> {
    use Expect::{Apart, Refused, Shared, Unwritten};
    use Mode::{Absent, Between, WithBoth, WithFirst, WithSecond};
    use Place::{Aligned, LowerLeft, LowerRight};
    use Row::{Lower, Upper};
    let table: [(Row, Place, Mode, Expect); 30] = [
        (Upper, Aligned, Absent, Shared),
        (Upper, Aligned, Between, Refused(Lower, None)),
        (Upper, Aligned, WithFirst, Refused(Lower, None)),
        (Upper, Aligned, WithSecond, Refused(Lower, None)),
        (Upper, Aligned, WithBoth, Shared),
        (Upper, LowerRight, Absent, Apart),
        (Upper, LowerRight, Between, Apart),
        (Upper, LowerRight, WithFirst, Apart),
        (Upper, LowerRight, WithSecond, Apart),
        (Upper, LowerRight, WithBoth, Apart),
        (Upper, LowerLeft, Absent, Apart),
        (Upper, LowerLeft, Between, Refused(Lower, None)),
        (Upper, LowerLeft, WithFirst, Refused(Lower, None)),
        (Upper, LowerLeft, WithSecond, Refused(Lower, None)),
        (Upper, LowerLeft, WithBoth, Apart),
        (Lower, Aligned, Absent, Unwritten),
        (Lower, Aligned, Between, Refused(Upper, None)),
        (Lower, Aligned, WithFirst, Refused(Upper, None)),
        (Lower, Aligned, WithSecond, Unwritten),
        (Lower, Aligned, WithBoth, Unwritten),
        // The review's case of round 4: the column in brackets with the
        // lower row's foot, which the rows place right of the upper one's,
        // written after them.
        (Lower, LowerRight, Absent, Unwritten),
        (Lower, LowerRight, Between, Refused(Upper, None)),
        (Lower, LowerRight, WithFirst, Refused(Upper, None)),
        (Lower, LowerRight, WithSecond, Unwritten),
        (Lower, LowerRight, WithBoth, Unwritten),
        (Lower, LowerLeft, Absent, Unwritten),
        (Lower, LowerLeft, Between, Apart),
        (Lower, LowerLeft, WithFirst, Apart),
        (Lower, LowerLeft, WithSecond, Unwritten),
        (Lower, LowerLeft, WithBoth, Unwritten),
    ];
    table
        .into_iter()
        .map(|(first, place, mode, expect)| {
            let second = match first {
                Upper => Lower,
                Lower => Upper,
            };
            let (f, s) = (Item::Feet(first, None), Item::Feet(second, None));
            let joins = match mode {
                Absent => vec![f, s],
                Between => vec![f, Item::Column, s],
                WithFirst => vec![Item::Bracket(vec![f, Item::Column]), s],
                WithSecond => vec![f, Item::Bracket(vec![s, Item::Column])],
                WithBoth => vec![Item::Bracket(vec![f, s, Item::Column])],
            };
            let (upper, lower) = match place {
                Aligned => ("C1 CD", "C1 C0"),
                LowerRight => ("C1 CD", "C0 C1"),
                LowerLeft => ("CD C1", "C1 C0"),
            };
            Case {
                name: format!("{} first, {place:?}, {mode:?}", first.name()),
                block: "two_bit",
                upper,
                lower,
                joins,
                expect,
            }
        })
        .collect()
}

/// The pair template's cases: the upper row's feet of C1 at the first and
/// third places, the lower row's at the second and fourth.
fn pair_cases() -> Vec<Case> {
    use Item::{Bracket, Column, Feet};
    use Row::{Lower, Upper};
    let case = |name: &str, joins: Vec<Item>, expect: Expect| Case {
        name: name.to_string(),
        block: "pair",
        upper: "C1 C2 | C1 C2",
        lower: "C2 C1 | C2 C1",
        joins,
        expect,
    };
    vec![
        // The column among the upper row's two feet and left of the lower
        // row's, the first of which stands between those two: on the upper
        // row's first foot alone.
        case(
            "the column with the upper row's feet, before the lower row's",
            vec![Bracket(vec![Feet(Upper, None), Column]), Feet(Lower, None)],
            Expect::Apart,
        ),
        // The column among the lower row's two feet and right of the upper
        // row's: on the lower row's last foot alone.
        case(
            "the column with the lower row's feet, after the upper row's",
            vec![Feet(Upper, None), Bracket(vec![Feet(Lower, None), Column])],
            Expect::Apart,
        ),
        // The column among the lower row's feet and left of the upper row's,
        // the first of which stands left of them all.
        case(
            "the column with the lower row's feet, before the upper row's",
            vec![Bracket(vec![Feet(Lower, None), Column]), Feet(Upper, None)],
            Expect::Refused(Upper, None),
        ),
        // Three feet in brackets with the column, left of the fourth.
        case(
            "three feet with the column, before the lower row's right half's",
            vec![
                Bracket(vec![Feet(Upper, None), Feet(Lower, Some("left")), Column]),
                Feet(Lower, Some("right")),
            ],
            Expect::Apart,
        ),
        // A foot written after the brackets that the rows place left of one
        // written before them.
        case(
            "the upper row's left half's foot after the column, left of its right half's before it",
            vec![
                Feet(Upper, Some("right")),
                Bracket(vec![Feet(Lower, Some("right")), Column]),
                Feet(Upper, Some("left")),
                Feet(Lower, Some("left")),
            ],
            Expect::Refused(Upper, Some("left")),
        ),
    ]
}

/// The name of `node`.
fn node_name(node: &Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(p)) => &p.name,
        Some(Kind::Junction(j)) => &j.name,
        Some(Kind::Via(v)) => &v.name,
        Some(Kind::Boundary(b)) => &b.name,
        None => "",
    }
}

/// The middle of each placed contact's window across, by its name.
fn middles(rows: &Rows) -> BTreeMap<String, i64> {
    (rows.rows.iter())
        .flat_map(|row| row.contacts.iter())
        .map(|c| {
            let w = stick_expansion::contacts::window(c);
            (c.name.clone(), (w.x0 + w.x1) / 2)
        })
        .collect()
}

/// Of `graph`, each stub from a foot of `capacitor`'s units
/// (`<row>.<capacitor>.b.<k>`): its row, its foot and the via that it ends
/// at.
fn stubs<'g>(graph: &'g Graph, capacitor: &str) -> Vec<(&'g str, &'g str, &'g str)> {
    graph
        .segments
        .iter()
        .filter(|s| s.name.ends_with(".stub"))
        .filter_map(
            |s| match s.start.split('.').collect::<Vec<_>>().as_slice() {
                [row, unit, "b", _] if *unit == capacitor => {
                    Some((*row, s.start.as_str(), s.end.as_str()))
                }
                _ => None,
            },
        )
        .collect()
}

/// Checks the outcome of `case` on `block`: `Err` with what differs.
fn check(case: &Case, block: &Block) -> Result<(), String> {
    let template = case.template();
    let text = case.diagram();
    let stick_pdk = stick_frontend::Pdk::new(&block.name);
    let schema = Schema::new(
        &block.pool,
        &block.message,
        std::slice::from_ref(&stick_pdk),
    )
    .expect("the schema");
    let front = (|| -> Result<_, String> {
        let document = stick_frontend::read(&text, &schema).map_err(|e| format!("{e:?}"))?;
        let evaluated = stick_frontend::evaluate(&document, &block.values, stick_pdk.clone())
            .map_err(|e| format!("{e:?}"))?;
        let switches = stick_frontend::switches(&document, &block.values, stick_pdk.clone());
        stick_frontend::resolve(&document, &switches, &evaluated, &block.facts)
            .map_err(|e| format!("{e:?}"))
    })();
    let variant = match (front, case.expect) {
        (Err(shown), Expect::Unwritten) => {
            return if shown.contains("the upper row first") {
                Ok(())
            } else {
                Err(format!("refused, but not for the order written: {shown}"))
            };
        }
        (Err(shown), _) => return Err(format!("the front end refuses it: {shown}")),
        (Ok(_), Expect::Unwritten) => {
            return Err("the front end takes the order written".to_string());
        }
        (Ok(variant), _) => variant,
    };
    let declared = stick_expansion::declarations(&variant, "case.stk", &text)
        .map_err(|e| format!("its declarations fail: {e:?}"))?;
    let module = (block.package.modules.iter())
        .find(|m| m.name == block.package.top)
        .expect("the top module");
    let mut request = rows_inputs::request(&block.pdk, &declared, module, &[]);
    request.modules = rows_inputs::modules(&block.package, module);
    let Some(place_result::Result::Placed(placed)) = rows::messages::place(&request).result else {
        return Err("the rows don't place".to_string());
    };
    let rows = placed.rows.as_option().cloned().unwrap_or_default();
    let middle = middles(&rows);
    let expanded = stick_expansion::expand(&variant, &rows, &block.facts);
    let column = format!("`{}`", template.column);
    let graph = match (expanded, case.expect) {
        (Err(refused), Expect::Refused(row, half)) => {
            let join = case.text(&Item::Feet(row, half));
            let at = refused.iter().find(|d| {
                let (start, end) = (d.range.start as usize, d.range.end as usize);
                d.message.contains(&column) && text.get(start..end) == Some(join.as_str())
            });
            return match at {
                Some(_) => Ok(()),
                None => Err(format!(
                    "refused, but not at {join} naming {column}: {:?}",
                    refused
                        .iter()
                        .map(|d| (
                            text.get(d.range.start as usize..d.range.end as usize),
                            &d.message
                        ))
                        .collect::<Vec<_>>()
                )),
            };
        }
        (Err(refused), _) => {
            return Err(format!(
                "refused: {:?}",
                refused.iter().map(|d| &d.message).collect::<Vec<_>>()
            ));
        }
        (Ok(_), Expect::Refused(..)) => return Err("expanded".to_string()),
        (Ok(expanded), _) => expanded.graph.as_option().cloned().unwrap_or_default(),
    };
    let stubs = stubs(&graph, template.capacitor);
    // Each foot's via and its middle across, by its row, left to right.
    let mut feet: BTreeMap<&str, Vec<(i64, &str, &str)>> = BTreeMap::new();
    for &(row, foot, via) in &stubs {
        let x = *middle
            .get(foot)
            .ok_or_else(|| format!("{foot} isn't placed"))?;
        feet.entry(row).or_default().push((x, foot, via));
    }
    for row in feet.values_mut() {
        row.sort();
    }
    let x_of: BTreeMap<&str, i64> = (feet.values().flatten())
        .map(|&(x, _, via)| (via, x))
        .collect();
    if case.block == "two_bit" {
        let (Some([(_, _, upper)]), Some([(_, _, lower)])) = (
            feet.get("upper").map(Vec::as_slice),
            feet.get("lower").map(Vec::as_slice),
        ) else {
            return Err(format!("not one foot of C1 in each row: {feet:?}"));
        };
        match (case.expect, upper == lower) {
            (Expect::Shared, false) => {
                return Err(format!("the feet take vias of their own: {upper}, {lower}"));
            }
            (Expect::Apart, true) => return Err(format!("the feet share {upper}")),
            _ => {}
        }
    }
    if !case.lists_column() {
        return Ok(());
    }
    // Where the column stands: between the stops that its landing names, or
    // between its neighbours on the run.
    let station = format!("{}@{}", template.column, template.track);
    let node = (graph.nodes.iter())
        .find(|n| node_name(n) == station)
        .ok_or_else(|| format!("no node {station}"))?;
    let landing = match &node.kind {
        Some(Kind::Via(v)) => v.on.as_option(),
        _ => None,
    };
    let (lo, hi, landed) = match landing {
        Some(on) => {
            let (a, b) = (x_of.get(on.first.as_str()), x_of.get(on.second.as_str()));
            let (Some(&a), Some(&b)) = (a, b) else {
                return Err(format!("{station} lands between {on:?}, not feet's vias"));
            };
            (a.min(b), a.max(b), true)
        }
        None => {
            let mut lo = i64::MIN;
            let mut hi = i64::MAX;
            for s in &graph.segments {
                let (other, left) = match s.direction.as_known() {
                    Some(Direction::RIGHT) if s.end == station => (&s.start, true),
                    Some(Direction::RIGHT) if s.start == station => (&s.end, false),
                    Some(Direction::LEFT) if s.start == station => (&s.end, true),
                    Some(Direction::LEFT) if s.end == station => (&s.start, false),
                    _ => continue,
                };
                if let Some(&x) = x_of.get(other.as_str()) {
                    if left {
                        lo = lo.max(x);
                    } else {
                        hi = hi.min(x);
                    }
                }
            }
            (lo, hi, false)
        }
    };
    for (row, half, side) in case.written() {
        let all = feet.get(row.name()).cloned().unwrap_or_default();
        let n = all.len();
        let taken: Vec<(i64, &str, &str)> = match half {
            None => all,
            Some("left") => all[..n / 2].to_vec(),
            Some(_) => all[n / 2..].to_vec(),
        };
        for (x, foot, _) in taken {
            let wrong = match (side, landed) {
                (Written::Before, true) => x >= lo,
                (Written::After, true) => x <= hi,
                (Written::Before, false) => x > lo,
                (Written::After, false) => x < hi,
                (Written::Among, _) => false,
            };
            if wrong {
                return Err(format!(
                    "{foot}, at {x}, written {side:?} {column}, which stands within {lo}..{hi}"
                ));
            }
        }
    }
    Ok(())
}

fn main() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a file");
    let mut blocks: BTreeMap<String, Block> = BTreeMap::new();
    for arg in std::env::args().skip(1) {
        let Some(flag) = arg.strip_prefix("--block=") else {
            panic!("{arg}: not --block=<template>:<message>:<descriptors>:<pdk>:...");
        };
        let parts: Vec<&str> = flag.split(':').collect();
        let [
            key,
            message,
            descriptors,
            name,
            descriptor,
            circuit,
            images,
            parameters,
        ] = parts.as_slice()
        else {
            panic!(
                "--block={flag}: not --block=<template>:<message>:<descriptors>:<pdk>:\
                 <descriptor>:<circuit>:<images>:<parameters>"
            );
        };
        let pool = Arc::new(DescriptorPool::decode(&read(descriptors)).expect("a descriptor set"));
        let mut values =
            DynamicMessage::new_by_name(pool.clone(), message).expect("the parameters' message");
        values
            .merge(&read(parameters))
            .expect("the block's parameters");
        let pdk = Pdk::decode_from_slice(&read(descriptor)).expect("a PDK's descriptor");
        let package = Package::decode_from_slice(&read(circuit)).expect("a circuit");
        let net_images = NetImages::decode_from_slice(&read(images)).expect("the nets' images");
        let facts = facts_of(&package, &net_images, &pdk);
        blocks.insert(
            key.to_string(),
            Block {
                name: name.to_string(),
                pool,
                message: message.to_string(),
                values,
                pdk,
                package,
                facts,
            },
        );
    }
    let cases: Vec<Case> = two_bit_cases().into_iter().chain(pair_cases()).collect();
    let mut failed = Vec::new();
    for case in &cases {
        let block = blocks
            .get(case.block)
            .unwrap_or_else(|| panic!("no --block={}:...", case.block));
        if let Err(why) = check(case, block) {
            failed.push(format!(
                "{} ({:?}): {why}\n  wire: {}",
                case.name,
                case.expect,
                (case.joins.iter())
                    .map(|i| case.text(i))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} cases differ:\n{}",
        failed.len(),
        cases.len(),
        failed.join("\n")
    );
    println!("{} cases hold", cases.len());
}
