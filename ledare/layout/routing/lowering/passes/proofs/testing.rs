// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests of the crate's modules share: the requests' edits and
//! what `checked` gives of one as a text, footprints, the physical inputs of
//! a proof (`Physical`), and the counts of what the proof reads (`Counts`).

#[path = "../../testing/request_testing.rs"]
pub(super) mod request_testing;

use std::cell::Cell;
use std::collections::BTreeSet;

use constraints::Constraints;
use exact::Ordered;
use failures::{By, CornerKind, Lack, Lacking};
use geometry::Rect;
use graph_order::Places;
use graph_rust_proto::ledare::routing::Graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use lowered_rows::Object;
use lowering_rust_proto::ledare::lowering;
use placing::{Expr, Footprint};
use results::Clusters;
use shapes::Shape;
use spacings::Asked;
use tech::Tech;

use crate::Error;
use crate::checked::checked;
use crate::conductor::{ContinuedRuns, HeldRails, RailSides, one_conductor};
use crate::continuing::Continued;
use crate::joints::{native_joints, pin_pieces};
use crate::lacks::lacks;
use crate::separation::Lacked;
use request_testing::graph::pin::NativeArea;
use request_testing::{boundary, pin, request, segment, with_cells};

fn shape_text(s: &Shape) -> String {
    let r = &s.rect;
    format!(
        "{} {} ({}, {}, {}, {})",
        s.layer, s.net, r.x0, r.y0, r.x1, r.y1
    )
}

fn pairs<'a, V: std::fmt::Display + 'a>(items: impl Iterator<Item = (&'a String, V)>) -> String {
    items
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn keys<V>(map: &Ordered<String, V>) -> String {
    map.iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What `checked` gives of `m`, as a text that the cases compare: a
/// refusal's words, or what it checked, each mapping in its order.
pub(super) fn checked_text(m: &lowering::Request) -> String {
    let req = request(m);
    let tech = Tech::new(req.rules.clone()).expect("rules");
    let objects = req.objects.clone().unwrap_or_default();
    let c = match checked(&req, &req.graph, &req.pins, &objects, &tech) {
        Ok(c) => c,
        Err(Error::Layout(text)) => return format!("refused: {text}"),
        Err(Error::Rules(error)) => return format!("rules: {error}"),
    };
    let mut layers: Vec<(&String, &BTreeSet<String>)> = c.layers.iter().collect();
    layers.sort();
    [
        format!("nodes {}", keys(&c.nodes)),
        format!(
            "terminals {}",
            c.terminals
                .iter()
                .map(|(n, t)| format!("{n}={}", shape_text(t)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!(
            "layers {}",
            layers
                .iter()
                .map(|(n, ls)| format!("{n}={}", ls.iter().cloned().collect::<Vec<_>>().join(",")))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        format!("alias {}", pairs(c.alias.iter())),
        format!("landings {}", keys(&c.landings)),
        format!(
            "continued {}",
            pairs(c.continued.iter().map(|(s, v)| (s, v.join(","))))
        ),
        format!("boundaries {}", keys(&c.boundaries)),
        format!("reaching {}", keys(&c.reaching)),
        format!("nets {}", pairs(c.nets.iter())),
        format!(
            "widths {}",
            pairs(c.graph.segments.iter().map(|s| (&s.name, s.width)))
        ),
        format!("names {}", c.names.join(" ")),
    ]
    .join("\n")
}

pub(super) type Edit = fn(&mut lowering::Request);

pub(super) fn objects(
    m: &mut lowering::Request,
) -> &mut Vec<placed_rust_proto::ledare::rows::Object> {
    &mut m.objects.get_or_insert_default().objects
}

pub(super) fn graph(m: &mut lowering::Request) -> &mut request_testing::graph::Graph {
    m.graph.get_or_insert_default()
}

/// The row of cells (testdata/cells.txtpb) as the native rows, a pin `r`
/// of the pin `source` and a boundary `e` at the cell's `side`, and a
/// segment `c` on m1 from `r` to `e`, `way`, marked to continue a rail.
pub(super) fn cell_continued(
    m: &mut lowering::Request,
    source: &str,
    side: Side,
    way: request_testing::graph::segment::Direction,
) {
    with_cells(m);
    let g = graph(m);
    g.nodes.push(pin("r", source, NativeArea::OFF));
    g.nodes.push(boundary("e", "m1", side));
    g.segments.push(segment("c", "m1", "r", "e", way, 0, true));
}

/// The rules of `pdk`, "sky130A" or "gf180mcuD".
pub(super) fn tech(pdk: &str) -> Tech {
    Tech::new(request_testing::descriptor(pdk)).expect("the rules")
}

/// What the proof lacks, as a text that the cases compare: each lack and
/// what it says of its pair, a line each.
pub(super) fn lacked_text(found: &[Lacked]) -> Vec<String> {
    let flag = |b: bool| if b { "True" } else { "False" };
    found
        .iter()
        .map(|(lack, lacking)| {
            let head = format!(
                "{} {} {} {} [{}] [{}]",
                lack.first,
                lack.first_layer,
                lack.second,
                lack.second_layer,
                lack.first_fill,
                lack.second_fill
            );
            let tail = match lacking {
                Lacking::Corner(c) => format!(
                    "corner {} {} {} {} {} {} {}",
                    c.first,
                    c.second,
                    c.layer,
                    c.net,
                    c.distance,
                    match c.kind {
                        CornerKind::Width => "width",
                        CornerKind::Space => "space",
                    },
                    c.figure
                ),
                Lacking::Unfilled(u) => format!(
                    "unfilled {} {} {} {} {} {} {} {} {} {}",
                    u.first,
                    u.first_net,
                    u.second,
                    u.second_net,
                    u.layer,
                    u.gap,
                    u.space,
                    flag(u.fill),
                    u.across.map_or("None".to_string(), |a| a.to_string()),
                    u.least
                ),
                Lacking::Unseparated(u) => format!(
                    "unseparated {} {} {} {} {} {} [{}] {} [{}] {}",
                    u.first,
                    u.first_layer,
                    u.first_net,
                    u.second,
                    u.second_layer,
                    u.second_net,
                    match u.by {
                        By::None => "",
                        By::TopPlate => "top_plate",
                        By::BottomPlate => "bottom_plate",
                        By::Spacing => "spacing",
                        By::Array => "array",
                    },
                    u.gap,
                    u.statement,
                    flag(u.one_net)
                ),
            };
            format!("{head} | {tail}")
        })
        .collect()
}

/// A footprint fixed at `r`, with its explicit conductor joints.
pub(super) fn fixed_box(
    owner: &str,
    layer: &str,
    net: &str,
    r: (i64, i64, i64, i64),
    joins: &[&str],
) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new("$zero", r.0.into()),
        y0: Expr::new("$zero", r.1.into()),
        x1: Expr::new("$zero", r.2.into()),
        y1: Expr::new("$zero", r.3.into()),
        joins: joins.iter().map(|j| j.to_string()).collect(),
        of: Vec::new(),
    }
}

/// Physical inputs to the proof. Native membership is computed from the
/// original routing, before fills: a fill must not propagate a second hop.
pub(super) struct Physical {
    pub(super) tech: Tech,
    pub(super) graph: Graph,
    pub(super) terminals: Ordered<String, Shape>,
    pub(super) base: Vec<Shape>,
    pub(super) objects: Ordered<String, Object>,
    pub(super) places: Places,
    pub(super) clustered: Clusters,
    pub(super) sources: Ordered<String, String>,
    pub(super) continued: Continued,
    pub(super) held: HeldRails,
    pub(super) rail_sides: RailSides,
}

impl Physical {
    pub(super) fn new(pdk: &str) -> Self {
        Self {
            tech: tech(pdk),
            graph: Graph::default(),
            terminals: Ordered::new(),
            base: Vec::new(),
            objects: Ordered::new(),
            places: Places::default(),
            clustered: Clusters::default(),
            sources: Ordered::new(),
            continued: Ordered::new(),
            held: Ordered::new(),
            rail_sides: Ordered::new(),
        }
    }

    /// The pieces of merged metal that the pins' terminals are of, with the
    /// shapes drawn before the routing (`pin_pieces`).
    pub(super) fn pieces(&self) -> Ordered<String, usize> {
        pin_pieces(&self.terminals, &self.base, &[]).0
    }

    pub(super) fn continued_runs(&self) -> ContinuedRuns {
        let mut out = ContinuedRuns::new();
        for (name, rails) in self.continued.iter() {
            out.insert(name.clone(), rails.clone());
        }
        out
    }

    pub(super) fn pin(&mut self, name: &str, rect: Rect, net: &str) {
        self.graph.nodes.push(pin(name, name, NativeArea::OFF));
        self.terminals
            .insert(name.into(), Shape::new("m1", rect, net));
    }

    pub(super) fn proof(&self, original: &[Footprint], fills: &[Footprint]) -> Vec<Lacked> {
        self.proof_with_rooms(original, fills, &[])
    }

    /// `proof`, with `rooms`, the rooms of the end pads that G13 draws.
    pub(super) fn proof_with_rooms(
        &self,
        original: &[Footprint],
        fills: &[Footprint],
        rooms: &[Footprint],
    ) -> Vec<Lacked> {
        let joints = native_joints(
            &self.tech,
            &self.graph,
            &self.terminals,
            original,
            &self.base,
            &BTreeSet::new(),
        )
        .expect("native conductors");
        let all: Vec<Footprint> = original.iter().chain(fills).cloned().collect();
        let coordinates = [("$zero".into(), 0)].into();
        let at = |f: &Footprint| f.shape(&coordinates);
        let pieces = self.pieces();
        let continued_runs = self.continued_runs();
        let one = |a: &Footprint, b: &Footprint| {
            one_conductor(
                a,
                b,
                &continued_runs,
                &self.sources,
                &self.held,
                &pieces,
                &self.rail_sides,
            )
        };
        let mut cs = Constraints::new(self.tech.grid(), &[], metric::Native);
        lacks(
            &self.tech,
            &mut cs,
            &all,
            rooms,
            &self.base,
            &joints,
            &[],
            &self.objects,
            &Ordered::new(),
            &self.places,
            &Asked::default(),
            &self.clustered,
            &at,
            &one,
        )
        .expect("physical proof")
        .0
    }
}

pub(super) fn metal(owner: &str, r: (i64, i64, i64, i64), joins: &[&str]) -> Footprint {
    fixed_box(owner, "m1", "n", r, joins)
}

pub(super) fn named_lack(first: &str, layer: &str, second: &str) -> Lack {
    Lack {
        first: first.into(),
        first_layer: layer.into(),
        second: second.into(),
        second_layer: layer.into(),
        first_fill: String::new(),
        second_fill: String::new(),
        ruled_out: false,
        unseparated: false,
    }
}

/// The pairs that the proof lacks, as `named_lack` names them: each marked
/// a separation exactly where its lacking is one (`Lack.unseparated`,
/// which `lacked` sets for every caller), then without the mark.
pub(super) fn names(found: &[Lacked]) -> Vec<Lack> {
    found
        .iter()
        .map(|(lack, lacking)| {
            assert_eq!(
                lack.unseparated,
                matches!(lacking, Lacking::Unseparated(_)),
                "{lack:?} of {lacking:?}"
            );
            Lack {
                unseparated: false,
                ..lack.clone()
            }
        })
        .collect()
}

pub(super) fn optional_lack(lacking: bool, lack: Lack) -> Vec<Lack> {
    std::iter::once(lack).filter(|_| lacking).collect()
}

/// What `declared` reads, each reading counted: an object's spaces on a
/// layer of the routing's (`spaces`), a pair of an object and a routing
/// shape (`objects`), an object made a shape on a layer (`held`), a pair
/// of a cell's shape and a routing shape that its row's bound holds apart
/// (`crossing`), a list made of the routing shapes that a bound holds a
/// layer of its cells' shapes from (`lists`), and a pair of a shape drawn
/// before and a routing shape of its GDS layer (`aliased`); of `facing`,
/// the rules' space asked between two layers (`spaces_between`); and the
/// words that say a shape of a pair that the proof holds apart
/// (`labels`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub spaces: usize,
    pub objects: usize,
    pub held: usize,
    pub crossing: usize,
    pub lists: usize,
    pub aliased: usize,
    pub spaces_between: usize,
    pub labels: usize,
}

thread_local! {
    pub(super) static COUNTS: Cell<Counts> = Cell::new(Counts::default());
}

/// Counts one more reading, as `add` does.
pub(super) fn count(add: impl FnOnce(&mut Counts)) {
    COUNTS.with(|counts| {
        let mut c = counts.get();
        add(&mut c);
        counts.set(c);
    });
}

/// A deterministic stream of numbers, for the inputs that a test
/// generates.
pub(super) struct Stream(pub(super) u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    pub(super) fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }

    /// One of `items`.
    pub(super) fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// A footprint of `owner` fixed at `r`, joined to `joins`.
pub(super) fn boxed(owner: &str, layer: &str, net: &str, r: Rect, joins: &[&str]) -> Footprint {
    let mut f = placing::fixed(owner, &Shape::new(layer, r, net));
    f.joins = joins.iter().map(|j| j.to_string()).collect();
    f
}
