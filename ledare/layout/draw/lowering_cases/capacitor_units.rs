//! The requests of rows/capacitor_units_check_test.py's tests: a row of
//! capacitor units that the rows' placement placed, legs down, routed by a
//! channel below it and checked with the PDK's DRC (`channel`, `tight`),
//! and what the lowering makes of three orders that hold no pad off its
//! plate. The row is the one that the test's script declared,
//! `capacitor_units` of the pattern, its legs down and its units turned,
//! placed as the drawing places a script's rows (rows_cases' `place`); the
//! channel's graph is the test's `_graph`, of the row's contacts, its pins
//! the contacts' shapes and two vss columns, drawn into the cell as the
//! block's own (`Placed::draw`); and each lowering is the drawing's own,
//! of the test's first request (draw_lowering's `lowered_from`), what it
//! drew applied (`applied`), as `apply_lowering` lowered and applied it,
//! each request that it sends recorded by the lowering's cases' stand-in
//! (`record_lowered_requests`). What the test checked with DRC, the drawn
//! cell with a fill exclusion over the bottom plates, is written as a GDS
//! by the layout's own writer (`cell_gds::write`) and checked by the DRC
//! package's program (`//drc:check`), its report adapted for Ledare as
//! drc_check.py's `adapt` adapted it (`drc_adapter::adapt`). A crate of
//! its own beside rows_cases, whose helpers it uses: a test's library,
//! which no action's program links.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use circuit_rust_proto::ledare::Package;
use draw_lowering::{Lowered, Refusal, Said};
use draw_rows::Object;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::record_lowered_requests;
use lowering_cases::request_testing::{pin, request_pin, segment, via};
use lowering_rust_proto::ledare::lowering;
use placement_rust_proto::ledare::rows::{
    CapacitorUnits, DeclaredRow, Placed as Rows, Turn, Value, declared_row, value,
};
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::declared::{declarations, ground, inout};
use rows_cases::{Placed, descriptor, place};
use statements::Stated;
use tech::Tech;

/// The processes, in the Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// How far left and right of the row the vss columns stand, and how wide
/// and tall they are, which the shields run between (the test's `_COLUMN`).
const COLUMN: (i64, i64, i64) = (2500, 1000, 14000);

/// The id of the Python's test `name` on `pdk`, as the recorder named it.
fn id(pdk: &str, name: &str) -> String {
    format!("ledare.layout.rows.capacitor_units_check_test.{pdk}.CapacitorUnitsCheckTest.{name}")
}

/// Each case here by its Python test's id on each PDK, with its requests,
/// in their order; the test of the shortest leg on gf180mcuD alone, as the
/// Python's skips sky130A, whose decks don't grow the plate.
pub fn cases() -> Vec<(String, Vec<lowering::LoweringRequest>)> {
    let mut all = Vec::new();
    for pdk in PDKS {
        all.push((
            id(pdk, "test_a_channel_below_the_row_passes_drc"),
            channel(pdk).asked,
        ));
        if pdk == "gf180mcuD" {
            all.push((
                id(
                    pdk,
                    "test_the_shortest_leg_with_its_pad_at_the_bounds_space_passes_drc",
                ),
                tight(pdk)
                    .into_iter()
                    .flat_map(|(_, run)| run.asked)
                    .collect(),
            ));
        }
        all.push((
            id(
                pdk,
                "test_what_the_lowering_makes_of_a_track_that_no_order_holds",
            ),
            unordered(pdk).asked,
        ));
        all.push((
            id(
                pdk,
                "test_a_track_ordered_above_a_legs_down_rows_bound_is_refused",
            ),
            reversed(pdk).asked,
        ));
        all.push((
            id(
                pdk,
                "test_what_the_lowering_makes_of_an_order_of_the_tracks_metal_alone",
            ),
            layers(pdk).asked,
        ));
    }
    all
}

/// The block of capacitors C1 and C2 of `pdk`'s MIM class, two units each,
/// 5 um wide and `length` long, from top to b1 and to b2, its ports those
/// three and vss, ground, which no device connects (the test's `_layout`'s
/// `Netlist.build`).
pub fn block(pdk: &str, length: i64) -> Package {
    let classes = pdk_classes::Pdk::new(descriptor(pdk)).expect("the PDK's classes");
    let mim = classes.capacitor_class("mim").expect("its MIM class");
    let mut netlist = Netlist::default();
    for (name, net) in [("C1", "b1"), ("C2", "b2")] {
        let kind = mim.capacitor(5000, length, 2).expect("a MIM capacitor");
        let pins: BTreeMap<String, Connected> = [("a", "top"), ("b", net)]
            .into_iter()
            .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
            .collect();
        netlist
            .place_device(name, kind, &pins)
            .expect("the capacitor placed");
    }
    let mut vss = ground("vss");
    vss.no_connect = true;
    let ports = [inout("top"), inout("b1"), inout("b2"), vss];
    netlist
        .build("capacitor_units_check", &ports)
        .expect("the block built")
}

fn of(v: value::Value) -> Value {
    Value {
        value: Some(v),
        ..Default::default()
    }
}

/// The row of units `pattern`, legs down, each unit of the capacitors that
/// it names turned `turned`, as the test's script declared it
/// (`capacitor_units("units", pattern, legs = "down", turned = ...)`).
fn units(pattern: &str, turned: i64) -> DeclaredRow {
    DeclaredRow {
        row: Some(declared_row::Row::CapacitorUnits(Box::new(
            CapacitorUnits {
                places: pattern.split_whitespace().map(String::from).collect(),
                name: MessageField::some(of(value::Value::Str("units".into()))),
                legs: MessageField::some(of(value::Value::Str("down".into()))),
                turned: ["C1", "C2"]
                    .into_iter()
                    .filter(|n| turned != 0 && pattern.split_whitespace().any(|p| p == *n))
                    .map(|n| Turn {
                        instance: n.into(),
                        degrees: turned,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// A layout of the row of units `pattern` of C1 and C2, `length` long,
/// every unit turned `turned`, legs down, placed alone (the test's
/// `_layout`).
pub fn layout(pdk: &str, pattern: &str, length: i64, turned: i64) -> Placed {
    place(
        block(pdk, length),
        pdk,
        declarations(vec![units(pattern, turned)], &[]),
    )
}

/// The rows as the placement placed them.
pub fn rows(placed: &Placed) -> Rows {
    draw_lowering::placed_of(&placed.drawing)
        .unwrap_or_else(|failure| panic!("the rows: {}", failure.said()))
}

/// The row's bound, the object of its obstacle (`row.units`).
pub fn bound(placed: &Placed) -> RectMessage {
    rows(placed)
        .rows
        .as_option()
        .expect("the rows")
        .objects
        .iter()
        .find(|o| o.name == "row.units")
        .and_then(|o| o.rect.as_option().cloned())
        .expect("the row's bound")
}

/// The PDK's capacitors' rules, its one MIM's (`tech.rules.capacitors`).
pub fn capacitor_rules(tech: &Tech) -> pdk_rust_proto::ledare::CapacitorLayout {
    let layout = tech.pdk().layout.as_option().expect("the layout's rules");
    let [rules] = &layout.capacitors[..] else {
        panic!("one capacitor's rules: {}", layout.capacitors.len());
    };
    rules.clone()
}

/// The metal above `bottom` among the conductors.
pub fn above(tech: &Tech, bottom: &str) -> String {
    let conductors = tech.conductors();
    let at = conductors
        .iter()
        .position(|c| *c == bottom)
        .expect("the bottom plates' metal");
    conductors[at + 1].to_string()
}

/// The order of the channel, from the top down: from the row's bound,
/// with the tracks above it, or none.
#[derive(Clone, Copy, Debug)]
pub enum Ordering {
    Bound,
    Reversed,
    Unordered,
}

/// The channel's graph, its pins, in their order, and its vias (the test's
/// `_graph`).
pub struct Channel {
    pub graph: graph::Graph,
    pub pins: Vec<(String, Shape)>,
    pub vias: Vec<String>,
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> RectMessage {
    RectMessage {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

/// The channel of `nets` on `placed` (the test's `_graph`): a stub down
/// from each foot of `nets`' units to a via, a track for each net between
/// its vias, the top plates joined over them, shields on vss above and
/// below the tracks where `shields` says, between two vss columns, drawn
/// into the cell as the block's own; and the order `ordering` from the top
/// down, on `layers` alone where given.
pub fn channel_of(
    tech: &Tech,
    placed: &mut Placed,
    nets: &[&str],
    shields: (bool, bool),
    ordering: Ordering,
    layers: &[&str],
) -> Channel {
    let bottom = capacitor_rules(tech).bottom;
    let above = above(tech, &bottom);
    let row = {
        let mut rows = placed.rows_placed();
        assert_eq!(rows.len(), 1, "one row");
        rows.remove(0)
    };
    let named = |name: &str| name.replace('.', "_");
    let mut pins: Vec<(String, Shape)> = Vec::new();
    let mut nodes = Vec::new();
    let mut segments = Vec::new();
    let mut vias: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for contact in &row.contacts {
        let terminal = contact.name.split('.').nth(2).expect("its terminal");
        let pin = named(&contact.name);
        let shape = contact.shape.as_option().cloned().expect("its shape");
        pins.push((pin.clone(), shape.clone()));
        if terminal == "b" && nets.contains(&shape.net.as_str()) {
            let name = format!("v_{pin}");
            vias.entry(shape.net.clone())
                .or_default()
                .push(name.clone());
            nodes.push(via(&name, &bottom, &above, None, None));
            segments.push(segment(
                &format!("stub_{pin}"),
                &bottom,
                &pin,
                &name,
                Direction::DOWN,
                0,
                false,
            ));
        }
    }
    // Twice each top plate's centre, as `rect.cx` orders them.
    let centre = |c: &placed_rust_proto::ledare::rows::Contact| {
        let r = c
            .shape
            .as_option()
            .and_then(|s| s.rect.as_option())
            .expect("its rectangle");
        r.x0 + r.x1
    };
    let mut tops: Vec<&placed_rust_proto::ledare::rows::Contact> = row
        .contacts
        .iter()
        .filter(|c| c.name.contains(".a."))
        .collect();
    tops.sort_by_key(|c| centre(c));
    for pair in tops.windows(2) {
        let (start, end) = (named(&pair[0].name), named(&pair[1].name));
        segments.push(segment(
            &format!("top_{start}"),
            &above,
            &start,
            &end,
            Direction::RIGHT,
            0,
            false,
        ));
    }
    let bound = bound(placed);
    let (gap, width, height) = COLUMN;
    let mut columns = Vec::new();
    for (side, at) in [
        (
            "l",
            rect(
                bound.x0 - gap - width,
                bound.y0 - height,
                bound.x0 - gap,
                bound.y0,
            ),
        ),
        (
            "r",
            rect(
                bound.x1 + gap,
                bound.y0 - height,
                bound.x1 + gap + width,
                bound.y0,
            ),
        ),
    ] {
        let shape = placed.draw(&above, "vss", at);
        for end in ["t", "b"] {
            columns.push((format!("{side}{end}"), shape.clone()));
        }
    }
    let mut items = vec!["row.units".to_string()];
    for (end, wanted) in [("t", shields.0), ("b", shields.1)] {
        if !wanted {
            let (left, right) = (format!("l{end}"), format!("r{end}"));
            columns.retain(|(name, _)| *name != left && *name != right);
            continue;
        }
        segments.push(segment(
            &format!("shield_{end}"),
            &above,
            &format!("l{end}"),
            &format!("r{end}"),
            Direction::RIGHT,
            0,
            false,
        ));
    }
    pins.extend(columns);
    let mut tracks = Vec::new();
    let mut all_vias = Vec::new();
    for net in nets {
        let of_net = &vias[*net];
        let (head, rest) = of_net.split_first().expect("a via of the net");
        for (k, via) in rest.iter().enumerate() {
            let start = if k == 0 { head } else { &rest[k - 1] };
            segments.push(segment(
                &format!("track_{net}_{k}"),
                &above,
                start,
                via,
                Direction::RIGHT,
                0,
                false,
            ));
        }
        tracks.push(format!("track_{net}_0"));
        all_vias.extend(of_net.iter().cloned());
    }
    if shields.0 {
        items.push("shield_t".into());
    }
    items.extend(tracks);
    if shields.1 {
        items.push("shield_b".into());
    }
    if matches!(ordering, Ordering::Reversed) {
        items.rotate_left(1);
    }
    let orders = match ordering {
        Ordering::Unordered => Vec::new(),
        _ => vec![graph::SpatialOrder {
            direction: Order::TOP_TO_BOTTOM.into(),
            items,
            layers: layers.iter().map(|&l| l.into()).collect(),
            name: "channel".into(),
            ..Default::default()
        }],
    };
    let mut graph_nodes: Vec<graph::Node> = pins
        .iter()
        .map(|(name, _)| pin(name, name, NativeArea::OFF))
        .collect();
    graph_nodes.extend(nodes);
    Channel {
        graph: graph::Graph {
            nodes: graph_nodes,
            segments,
            orders,
            ..Default::default()
        },
        pins,
        vias: all_vias,
    }
}

/// The first request of `channel` on `placed`, its pins the channel's
/// alone and its objects the rows', as `apply_lowering` built it
/// (`lowered.request_of(snapshot, graph, pins, objects_of(native))`).
pub fn request(placed: &Placed, channel: &Channel) -> lowering::Request {
    let mut request = placed.request(&channel.graph, &[], &[]);
    request.pins = channel
        .pins
        .iter()
        .map(|(name, shape)| request_pin(name, shape.clone()))
        .collect();
    request
}

/// A directory of its own under the test's own temporary directory, or the
/// system's where a program run by hand has none, of this process and this
/// call, removed with what it holds when dropped.
pub struct Work(pub PathBuf);

impl Work {
    pub fn new(what: &str) -> Work {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!(
            "capacitor_units.{what}.{}.{call}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("the work directory");
        Work(dir)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A case's lowering: the layout, what the drawing's own lowering drew
/// applied to it where it drew (`placed`); the row's bound and the vias of
/// the channel, which the test measures; what the lowering gave, or its
/// refusal; and the requests that it sent, in their order.
pub struct Run {
    pub placed: Placed,
    pub bound: RectMessage,
    pub vias: Vec<String>,
    pub lowered: Result<Lowered, Refusal>,
    pub asked: Vec<lowering::LoweringRequest>,
}

/// The row of `pattern` on `pdk`, `length` long and turned `turned`, its
/// channel of `nets`, `shields` and `ordering` on `layers` lowered by the
/// drawing's own lowering and what it drew applied (the test's `_lowered`,
/// `apply_lowering`), each request that it sent recorded.
pub fn run(
    pdk: &str,
    pattern: &str,
    (length, turned): (i64, i64),
    nets: &[&str],
    shields: (bool, bool),
    ordering: Ordering,
    layers: &[&str],
) -> Run {
    let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
    let mut placed = layout(pdk, pattern, length, turned);
    let bound = bound(&placed);
    let channel = channel_of(&tech, &mut placed, nets, shields, ordering, layers);
    let request = request(&placed, &channel);
    let work = Work::new("lowered");
    // A diagram of no text, which locates nothing in a refusal's words.
    let diagram = work.0.join("units.stk");
    std::fs::write(&diagram, "").expect("the diagram written");
    let block = placed.inputs.package.top.clone();
    let said = Said {
        block: &block,
        name: "units",
        path: diagram.as_os_str(),
        script: false,
    };
    let stand_in = Work::new("stand_in");
    let target = &mut placed;
    let (lowered, asked) = record_lowered_requests(&stand_in.0, || {
        let lowered = draw_lowering::lowered_from(
            &mut target.drawing,
            &target.inputs,
            &request,
            &Expanded::default(),
            &said,
            &[],
        )?;
        draw_lowering::applied::applied(
            &mut target.drawing,
            &target.inputs,
            &lowered.result,
            lowered.moved.clone(),
            &lowered.choices,
        )?;
        Ok(lowered)
    });
    Run {
        placed,
        bound,
        vias: channel.vias,
        lowered,
        asked,
    }
}

/// The channel below the row: the bound, a shield on vss, C1's track, C2's
/// track and a second shield, of units 5 um long, upright.
pub fn channel(pdk: &str) -> Run {
    run(
        pdk,
        "C1 C2 C1 C2",
        (5000, 0),
        &["b1", "b2"],
        (true, true),
        Ordering::Bound,
        &[],
    )
}

/// The bound and C1's track alone, of units upright and of units 5 um by
/// 8 um turned a quarter, each by its name.
pub fn tight(pdk: &str) -> Vec<(&'static str, Run)> {
    [("tight", 5000, 0), ("tight_turned", 8000, 90)]
        .into_iter()
        .map(|(name, length, turned)| {
            (
                name,
                run(
                    pdk,
                    "C1 C1",
                    (length, turned),
                    &["b1"],
                    (false, false),
                    Ordering::Bound,
                    &[],
                ),
            )
        })
        .collect()
}

/// C1's track, which no order holds.
pub fn unordered(pdk: &str) -> Run {
    run(
        pdk,
        "C1 C1",
        (5000, 0),
        &["b1"],
        (false, false),
        Ordering::Unordered,
        &[],
    )
}

/// C1's track ordered above the row's bound, which the feet end.
pub fn reversed(pdk: &str) -> Run {
    run(
        pdk,
        "C1 C1",
        (5000, 0),
        &["b1"],
        (false, false),
        Ordering::Reversed,
        &[],
    )
}

/// C1's track ordered below the bound on the tracks' metal alone.
pub fn layers(pdk: &str) -> Run {
    let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
    let above = above(&tech, &capacitor_rules(&tech).bottom);
    run(
        pdk,
        "C1 C1",
        (5000, 0),
        &["b1"],
        (false, false),
        Ordering::Bound,
        &[&above],
    )
}

/// The orders stated that the drawing's lowerings found their graphs
/// held, as it records them (`Layout._orders_found`), each in its words:
/// its first, its relation, its second and its layers, or a record of no
/// order as it debugs.
pub fn orders(placed: &Placed) -> Vec<String> {
    placed
        .drawing
        .orders
        .records()
        .iter()
        .map(|record| match &record.object {
            Object::Stated(Stated::Ordered(order)) => format!(
                "{} {} {} on {:?}",
                order.first,
                order.relation.word(),
                order.second,
                order.layers
            ),
            other => format!("{other:?}"),
        })
        .collect()
}

/// What the lowering drew, its result's message.
pub fn drawn(lowered: &Lowered) -> lowering::Drawn {
    let result =
        lowering::Result::decode_from_slice(&lowered.result).expect("the lowering's result");
    lowering_cases::drawn(&result).clone()
}

/// The pads on the bottom plates' metal of `vias`, the shapes on that metal
/// that the lowering drew of each, in the vias' order; and the vias of
/// none (the test's `pads`, which requires every via to have some).
pub fn pads(
    tech: &Tech,
    drawn: &lowering::Drawn,
    vias: &[String],
) -> (Vec<RectMessage>, Vec<String>) {
    let bottom = capacitor_rules(tech).bottom;
    let mut owned: BTreeMap<&str, Vec<RectMessage>> = BTreeMap::new();
    for o in &drawn.shapes {
        let shape = o.shape.as_option().expect("its shape");
        if shape.layer == bottom {
            owned
                .entry(o.owner.as_str())
                .or_default()
                .push(shape.rect.as_option().cloned().expect("its rectangle"));
        }
    }
    let missing = vias
        .iter()
        .filter(|v| owned.get(v.as_str()).is_none_or(Vec::is_empty))
        .cloned()
        .collect();
    let found = vias
        .iter()
        .flat_map(|v| owned.get(v.as_str()).cloned().unwrap_or_default())
        .collect();
    (found, missing)
}

/// The violations of the DRC of everything drawn on `placed`, by rule,
/// with one fill exclusion over the bottom plates, as an array states one
/// over its units, its files written under `directory`, named `name` (the
/// test's `_drc`): the cell of every shape drawn, its layer, rectangle and
/// net, written as a GDS by the layout's own writer, checked by the DRC
/// package's program at `program` and its report adapted for Ledare,
/// mandatory rules apart from guidelines; each rule that it violates by
/// its name, or its description where it has none, with its count.
pub fn drc(
    tech: &Tech,
    placed: &Placed,
    name: &str,
    program: &Path,
    directory: &Path,
) -> BTreeMap<String, i64> {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    let bottom = capacitor_rules(tech).bottom;
    assert!(
        placed.drawing.cell.placements.is_empty(),
        "a cell of shapes alone"
    );
    let mut shapes: Vec<Shape> = placed
        .drawing
        .cell
        .shapes
        .iter()
        .map(|s| Shape {
            layer: s.layer.clone(),
            net: s.net.clone(),
            rect: s.rect.clone(),
            ..Default::default()
        })
        .collect();
    let fill = tech
        .pdk()
        .layout
        .as_option()
        .map(|l| l.fill_exclusion.clone())
        .unwrap_or_default();
    if !fill.is_empty() {
        let plates: Vec<RectMessage> = rows(placed)
            .rows
            .as_option()
            .expect("the rows")
            .shapes
            .iter()
            .filter(|s| s.layer == bottom)
            .filter_map(|s| s.rect.as_option().cloned())
            .filter(|r| r.y1 - r.y0 > 2000)
            .collect();
        let bounding = rect(
            plates.iter().map(|r| r.x0).min().expect("a plate"),
            plates.iter().map(|r| r.y0).min().expect("a plate"),
            plates.iter().map(|r| r.x1).max().expect("a plate"),
            plates.iter().map(|r| r.y1).max().expect("a plate"),
        );
        shapes.push(Shape {
            layer: fill,
            rect: MessageField::some(bounding),
            ..Default::default()
        });
    }
    let library = Library {
        cells: vec![Cell {
            name: name.into(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: name.into(),
        ..Default::default()
    };
    let gds = cell_gds::write(&library, tech, cell_gds::FRACTURED)
        .unwrap_or_else(|_| panic!("{name}: the cell written as a GDS"));
    let at = directory.join(name);
    std::fs::create_dir_all(&at).expect("the case's directory");
    let path = at.join(format!("{name}.gds"));
    std::fs::write(&path, gds).expect("the GDS written");
    let report = at.join("report.binpb");
    let ran = std::process::Command::new(program)
        .arg(format!("--pdk={}", tech.pdk().name))
        .arg(format!("--gds={}", path.display()))
        .arg(format!("--report={}", report.display()))
        .arg(format!("--files={}", at.join("drc").display()))
        .output()
        .expect("the DRC program runs");
    assert!(
        ran.status.success(),
        "{name}: the DRC program: {}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let found = report_rust_proto::drc::Report::decode_from_slice(
        &std::fs::read(&report).expect("the report"),
    )
    .expect("the report read");
    let adapted = drc_adapter::adapt(&found, None)
        .unwrap_or_else(|raised| panic!("{name}: the report adapted: {raised:?}"));
    adapted
        .rules
        .iter()
        .filter(|r| r.violations != 0)
        .map(|r| {
            let named = if r.name.is_empty() {
                r.description.clone()
            } else {
                r.name.clone()
            };
            (named, r.violations)
        })
        .collect()
}
