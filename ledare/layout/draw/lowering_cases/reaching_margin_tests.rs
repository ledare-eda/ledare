// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rule's second pass on real rows, and the sweeps of both
//! passes (reaching.rs; proposals/done/shared_via_any_offset.md, step 5 and
//! the follow-up): two rows' gate straps, or contacts, past what two vias
//! need and under the hand-off, the escapes' metal's space more, which drew
//! with a via each before step 5, joined on one via, each diagram placed,
//! expanded and lowered, and held to joints.rs' checks where it reaches.
//! What the expansion made before step 5 is the same diagram's graph with
//! the reaching join moved past the hand-off in a copy of the rows
//! (`reaching::expanded_before`), lowered on the rows as placed. The grid
//! points on each side of each hand-off, of gate straps and of contacts;
//! the pairs that failed with two vias and draw with one, a mark and a
//! statement that asked for both straps among them; the things that taking
//! such a pair changes, each drawn; every pin form of the wire and of its
//! column, drawn on one stack, the pins where the lowering puts the track
//! (the user's decision of 2026-12-07); a wire of the two joins alone,
//! whose run ends past the reaching join at a tail, at short offsets too,
//! where the run's least area and a pin's least length lengthen it; both
//! passes swept, every pair that the rule takes drawn on one stack, every
//! 10 nm by hand and sampled in the suite; and the symmetry statements
//! whose images don't reach the same way, which leave a pair of the margin
//! a via each. The expansion's own tests hold the rest on moved straps
//! (stick/expansion's margin_tests.rs).

use cell_rust_proto::ledare::Shape;
use expansion_cases::joints::{self, Joint, R};
use expansion_cases::reaching::{
    self, assert_joint, contacts, diagram, drains_diagram, joint, joint_of, straps, turns,
};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use expansion_rust_proto::ledare::stick::Expanded;

/// The column of `net` to the top edge, its pin.
fn column(net: &str) -> String {
    format!("                c := column(\"{net}\", to = \"top\", pin = True),\n")
}

/// The track `t` of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t := track({wire}),\n")
}

/// The latch's wire of "g": a column, then both rows' gate straps.
const LATCH: &str = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"))";

/// A device of a block: its name, its gate's or drain's net and its length
/// in nm.
type Device = (&'static str, &'static str, i64);

/// The two rows' lengths that place the row whose spacer is the longer
/// `offset` nm right of the other's, the upper one's where `upper_right`.
fn spacers(offset: i64, upper_right: bool) -> (i64, i64) {
    if upper_right {
        (500 + 2 * offset, 500)
    } else {
        (500, 500 + 2 * offset)
    }
}

/// Two rows of gate straps of "g": the upper row's `MSA MG1` over the lower
/// one's `MSB MG0`, `offset` apart ([`spacers`]).
fn gates(offset: i64, upper_right: bool) -> Vec<Device> {
    let (a, b) = spacers(offset, upper_right);
    vec![
        ("MSA", "bias", a),
        ("MSB", "bias", b),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ]
}

/// A tag of `label`, of letters, digits and underscores.
fn tag(label: &str) -> String {
    label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
}

/// The left edge of `shape`'s window.
fn left(shape: &Shape) -> i64 {
    joints::rect_of(shape).0
}

/// A case of two rows' gate straps of "g": its PDK, the diagram's upper and
/// lower rows' patterns, columns, wire and statements, its devices and the
/// devices marked, and the straps `offset` apart, the upper one right of
/// the lower where `upper_right`.
struct Case<'a> {
    pdk: &'a str,
    upper: &'a str,
    lower: &'a str,
    columns: String,
    wire: String,
    statements: &'a str,
    devices: Vec<Device>,
    critical: &'a [&'a str],
    offset: i64,
    upper_right: bool,
}

impl<'a> Case<'a> {
    /// The latch's wire on `pdk`, the straps `offset` apart, the upper one
    /// right of the lower where `upper_right`, `critical` marked.
    fn latch(pdk: &'a str, offset: i64, upper_right: bool, critical: &'a [&'a str]) -> Self {
        Case {
            pdk,
            upper: "MSA MG1",
            lower: "MSB MG0",
            columns: column("g"),
            wire: LATCH.to_string(),
            statements: "",
            devices: gates(offset, upper_right),
            critical,
            offset,
            upper_right,
        }
    }

    /// Placed, tagged by `label`, and the straps' places held: the upper
    /// strap's name and metal, and the lower one's.
    fn placed(&self, label: &str) -> (PlacedFixture, (String, Shape), (String, Shape)) {
        let text = diagram(
            self.upper,
            self.lower,
            &self.columns,
            &track(&self.wire),
            "",
            self.statements,
        );
        let block = reaching::block(self.pdk, &self.devices, self.critical, &[]);
        let placed = reaching::placed(&tag(label), self.pdk, &text, &block);
        let upper = straps(&placed.rows, "upper")[0].clone();
        let lower = straps(&placed.rows, "lower")[0].clone();
        let apart = if self.upper_right {
            left(&upper.1) - left(&lower.1)
        } else {
            left(&lower.1) - left(&upper.1)
        };
        assert_eq!(apart, self.offset, "{label}: the straps as placed");
        (placed, upper, lower)
    }
}

/// What the expansion makes of `placed`, or a panic with what it said.
fn expanded(label: &str, placed: &PlacedFixture) -> Expanded {
    reaching::expanded(placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"))
}

/// `placed` lowered on `expanded`, or a panic with the lowering's refusal.
fn lowered(label: &str, placed: PlacedFixture, expanded: Expanded) -> LoweredFixture {
    reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()))
}

/// That `expanded` joins `reaching` to `keeping`'s via by the joint
/// `joint`, recording nothing; `placed` lowered on it and the joint held to
/// the joint's checks, one stack of vias of `net`, the matched enclosure
/// where `marked`. The drawing.
#[allow(clippy::too_many_arguments)]
fn reaches(
    label: &str,
    placed: PlacedFixture,
    expanded: Expanded,
    joint: &Joint,
    keeping: &Shape,
    reaching: &Shape,
    column: bool,
    marked: bool,
) -> LoweredFixture {
    assert_eq!(
        turns(&expanded),
        std::slice::from_ref(&joint.turn),
        "{label}"
    );
    assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
    let lowered = lowered(label, placed, expanded);
    let stacks = assert_joint(label, &lowered, joint, keeping, reaching, column, marked);
    assert_eq!(
        stacks.keys().collect::<Vec<_>>(),
        [&joint.via],
        "{label}: the vias of {}",
        joint.net
    );
    lowered
}

/// That `expanded` takes a via each for the joins `upper` and `lower`, no
/// turn and the pair recorded; `placed` lowered on it, or the lowering's
/// refusal, and where drawn, a stack over each, named after its join.
fn a_via_each(
    label: &str,
    placed: PlacedFixture,
    expanded: Expanded,
    wire: &str,
    upper: &(String, Shape),
    lower: &(String, Shape),
) -> Result<LoweredFixture, String> {
    assert!(turns(&expanded).is_empty(), "{label}");
    assert_eq!(expanded.apart.len(), 1, "{label}: {:?}", expanded.apart);
    let lowered =
        reaching::lowered(placed, expanded).map_err(|e| e.refusal.failure.said().to_string())?;
    let found = joints::drawn(&lowered, &upper.1, &lower.1);
    let mut wanted = vec![
        format!("{wire}/{}.via", lower.0),
        format!("{wire}/{}.via", upper.0),
    ];
    wanted.sort();
    assert_eq!(
        found.stacks.keys().cloned().collect::<Vec<_>>(),
        wanted,
        "{label}"
    );
    Ok(lowered)
}

#[test]
fn gate_straps_reach_under_the_hand_off_and_take_a_via_each_from_it_on() {
    // The latch's wire, the upper strap right of the lower one, the wire's
    // last stop, which reaches the lower one's via. The last grid point
    // under the hand-off reaches, in the second pass, drawn as one stack;
    // the hand-off takes a via each, as before, drawn as two. gf180mcuD's
    // hand-off is 750 nm with neither strap marked, 840 nm with the reaching
    // one alone, whose mark the kept via takes, and 960 nm with both;
    // sky130A's 540 nm by any marking, as its figure is of li.
    let cases: [(&str, &[&str], i64); 6] = [
        ("gf180mcuD", &[], 750),
        ("gf180mcuD", &["MG1"], 840),
        ("gf180mcuD", &["MG0", "MG1"], 960),
        ("sky130A", &[], 540),
        ("sky130A", &["MG0"], 540),
        ("sky130A", &["MG0", "MG1"], 540),
    ];
    for (pdk, critical, hand_off) in cases {
        let label = format!("{pdk} {} nm, marked {critical:?}", hand_off - 5);
        let case = Case::latch(pdk, hand_off - 5, true, critical);
        let (placed, upper, lower) = case.placed(&label);
        let joint = joint("t.g", &lower.0, &upper.0);
        let found = expanded(&label, &placed);
        reaches(
            &label,
            placed,
            found,
            &joint,
            &lower.1,
            &upper.1,
            true,
            !critical.is_empty(),
        );
        let label = format!("{pdk} {hand_off} nm, marked {critical:?}");
        let case = Case::latch(pdk, hand_off, true, critical);
        let (placed, upper, lower) = case.placed(&label);
        let found = expanded(&label, &placed);
        a_via_each(&label, placed, found, "t.g", &upper, &lower)
            .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    }
}

#[test]
fn contacts_reach_under_the_hand_off_and_take_a_via_each_from_it_on() {
    // Two rows' drains of "d", the upper one right of the lower one, the
    // wire's last stop, which reaches the lower one's via, and which no
    // intent excepts: unmarked on both PDKs, and on gf180mcuD the reaching
    // drain's device marked alone and both, by their sources on "s", stated
    // resistance-critical, which carries the mark to their metal and
    // excepts no contact of "d". The last grid point under the hand-off
    // reaches; the hand-off takes a via each, drawn.
    let cases: [(&str, &[&str], i64); 4] = [
        ("gf180mcuD", &[], 750),
        ("gf180mcuD", &["MD1"], 840),
        ("gf180mcuD", &["MD0", "MD1"], 960),
        ("sky130A", &[], 540),
    ];
    let text = drains_diagram(
        "MSA MD1",
        "MSB MD0",
        &column("d"),
        &track("wire(\"d\", c, contacts(upper, \"d\"), contacts(lower, \"d\"))"),
        "",
        "",
    );
    for (pdk, marked, hand_off) in cases {
        let source = |name: &str| if marked.contains(&name) { "s" } else { "vss" };
        let critical: &[&str] = if marked.is_empty() { &[] } else { &["s"] };
        // The rows, which the placement centres, as a marked device's own
        // source net places them, the upper drain `offset` right of the
        // lower one.
        let place = |label: &str, (a, b): (i64, i64)| {
            let devices = [
                ("MSA", "x", "vss", a),
                ("MSB", "x", "vss", b),
                ("MD1", "d", source("MD1"), 500),
                ("MD0", "d", source("MD0"), 500),
            ];
            let block = reaching::sourced_block(pdk, &devices, critical);
            let placed = reaching::placed(&tag(label), pdk, &text, &block);
            let [upper] = &contacts(&placed.rows, "upper", "d")[..] else {
                panic!("{label}: one upper drain");
            };
            let [lower] = &contacts(&placed.rows, "lower", "d")[..] else {
                panic!("{label}: one lower drain");
            };
            let (upper, lower) = (upper.clone(), lower.clone());
            let apart = left(&upper.1) - left(&lower.1);
            (placed, upper, lower, apart)
        };
        let (.., even) = place(&format!("{pdk} drains even, marked {marked:?}"), (500, 500));
        for offset in [hand_off - 5, hand_off] {
            let label = format!("{pdk} drains {offset} nm, marked {marked:?}");
            let (placed, upper, lower, apart) = place(&label, spacers(offset - even, true));
            assert_eq!(apart, offset, "{label}");
            let mark = |name: &str| {
                placed
                    .rows
                    .rows
                    .as_option()
                    .into_iter()
                    .flat_map(|r| &r.rows)
                    .flat_map(|r| &r.contacts)
                    .any(|c| c.name == name && c.matched)
            };
            assert_eq!(
                (mark(&upper.0), mark(&lower.0)),
                (marked.contains(&"MD1"), marked.contains(&"MD0")),
                "{label}: the marks"
            );
            let found = expanded(&label, &placed);
            if offset < hand_off {
                let joint = joint_of("t.d", "d", &lower.0, &upper.0);
                reaches(
                    &label,
                    placed,
                    found,
                    &joint,
                    &lower.1,
                    &upper.1,
                    true,
                    !marked.is_empty(),
                );
            } else {
                a_via_each(&label, placed, found, "t.d", &upper, &lower)
                    .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
            }
        }
    }
}

#[test]
fn unmarked_straps_520_nm_apart_draw_on_one_via_where_two_failed() {
    // gf180mcuD's unmarked straps at what two vias need, 520 nm, on the
    // latch's wire, which has a stop besides the two joins: before step 5
    // they took a via each, which the lowering refused, the upper strap's
    // via pad facing the lower row's strap metal across a gap that nothing
    // fills; now the second pass takes them, the upper strap, the wire's
    // last stop, reaching the lower one's via, and one stack draws.
    let label = "gf180mcuD 520 nm, unmarked";
    let case = Case::latch("gf180mcuD", 520, true, &[]);
    let (placed, upper, lower) = case.placed(label);
    let before = reaching::expanded_before(&placed, &lower.0, -1000)
        .unwrap_or_else(|said| panic!("{label}: before: {said}"));
    let said = a_via_each(label, placed, before, "t.g", &upper, &lower)
        .err()
        .unwrap_or_else(|| panic!("{label}: two vias drawn, where they failed before"));
    refused_on_m1(label, &said, "0.222");
    let (placed, upper, lower) = case.placed(&format!("{label} after"));
    let joint = joint("t.g", &lower.0, &upper.0);
    let found = expanded(label, &placed);
    reaches(
        label, placed, found, &joint, &lower.1, &upper.1, true, false,
    );
    // The scan's own wire, of the two joins alone, which kept a via each
    // that the lowering refused: now taken too, its run from the kept via
    // to the lower strap's stop and a tail past it, drawn on one stack.
    let label = "gf180mcuD 520 nm, the two joins alone";
    let case = Case {
        columns: String::new(),
        wire: "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"))".to_string(),
        ..Case::latch("gf180mcuD", 520, true, &[])
    };
    let (placed, upper, lower) = case.placed(label);
    one_stack(label, placed, &upper, &lower, false, false, Pin::None)
        .unwrap_or_else(|why| panic!("{label}: {why}"));
}

/// That `said`, a lowering's refusal of two vias of "g", is of metal 1 of
/// "g" facing metal 1 of "g" `gap` um apart, under m1's space: one strap's
/// via and the other row's strap, which no figure of the vias gives.
fn refused_on_m1(label: &str, said: &str, gap: &str) {
    let space = if said.contains("m1's space of 0.23 um") {
        "0.23"
    } else {
        "0.14"
    };
    assert!(
        said.contains("(m1, g)")
            && said.contains(&format!("{gap} um apart, under m1's space of {space} um")),
        "{label}: refused otherwise: {said}"
    );
}

#[test]
fn a_pinned_wire_at_520_nm_draws_on_one_via_where_two_failed() {
    // gf180mcuD's unmarked straps 520 nm apart on the latch's wire with `pin =
    // True`, which two vias failed on, the lowering refusing them on m1: the
    // second pass takes them, the pin or no, and one stack draws.
    let label = "gf180mcuD 520 nm, the latch's wire pinned";
    let case = Case {
        columns: "                c := column(\"g\", to = \"top\"),\n".to_string(),
        wire: "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), pin = True)".to_string(),
        ..Case::latch("gf180mcuD", 520, true, &[])
    };
    let (placed, upper, lower) = case.placed(&format!("{label} before"));
    let before = reaching::expanded_before(&placed, &lower.0, -1000).unwrap();
    let said = a_via_each(label, placed, before, "t.g", &upper, &lower)
        .err()
        .unwrap_or_else(|| panic!("{label}: two vias drawn, where they failed before"));
    refused_on_m1(label, &said, "0.222");
    let (placed, upper, lower) = case.placed(label);
    one_stack(label, placed, &upper, &lower, true, false, Pin::Whole)
        .unwrap_or_else(|why| panic!("{label}: {why}"));
}

#[test]
fn a_mark_and_a_statement_on_the_two_straps_draw_on_one_stack() {
    // On gf180mcuD the lower strap marked, nearer the column, and a
    // `no_end_pads` that names the upper one, the wire's last stop, which
    // asked for both straps' vias before and kept a via each, which the
    // lowering refused at 610 and 640 nm, the lower strap's matched pad
    // facing the upper row's strap metal on m1 0.19 and 0.22 um apart. The
    // stops alone choose: the upper strap reaches the marked one's via,
    // which the statement names, and one stack draws.
    for (offset, gap) in [(610, "0.19"), (640, "0.22")] {
        let label =
            format!("gf180mcuD {offset} nm, the lower strap marked and the upper one named");
        let case = Case {
            wire: "wire(\"g\", c, u_g := gate(upper, \"g\"), gate(lower, \"g\"))".to_string(),
            statements: "        no_end_pads(layers = [\"m1\"], at = [u_g], why = \"a test\"),\n",
            ..Case::latch("gf180mcuD", offset, true, &["MG0"])
        };
        let (placed, upper, lower) = case.placed(&format!("{label} before"));
        let before = reaching::expanded_before(&placed, &lower.0, -1000)
            .unwrap_or_else(|said| panic!("{label}: before: {said}"));
        let said = a_via_each(&label, placed, before, "t.g", &upper, &lower)
            .err()
            .unwrap_or_else(|| panic!("{label}: two vias drawn"));
        refused_on_m1(&label, &said, gap);
        let (placed, upper, lower) = case.placed(&label);
        let joint = joint("t.g", &lower.0, &upper.0);
        let found = expanded(&label, &placed);
        assert_eq!(
            found.statements.len(),
            1,
            "{label}: the statement, of the shared via"
        );
        reaches(
            &label, placed, found, &joint, &lower.1, &upper.1, true, true,
        );
    }
}

#[test]
fn straps_that_failed_with_two_vias_past_the_figures_draw_on_one_on_gf180mcud() {
    shortfalls(&[
        ("gf180mcuD", &["MG1"], 610, false, "0.19"),
        ("gf180mcuD", &["MG1"], 640, false, "0.22"),
        ("gf180mcuD", &["MG0"], 610, true, "0.19"),
        ("gf180mcuD", &["MG0"], 640, true, "0.22"),
    ]);
}

#[test]
fn straps_that_failed_with_two_vias_past_the_figures_draw_on_one_on_sky130a() {
    shortfalls(&[
        ("sky130A", &["MG1"], 400, true, "0.125"),
        ("sky130A", &["MG1"], 410, false, "0.135"),
        ("sky130A", &["MG0"], 400, false, "0.125"),
        ("sky130A", &["MG0"], 410, true, "0.135"),
    ]);
}

/// The pairs that failed with two vias past what two vias need, on what no
/// figure of the vias gives, of `cases`, each its PDK, the devices marked,
/// the offset, whether the upper strap is on the right and the m1 gap of the
/// refusal: on gf180mcuD one strap marked from 610 to 640 nm, the marked one
/// nearer the column, so that its matched pad faces the other row's strap;
/// on sky130A one marked at 400 and 410 nm, either. Before step 5, a via
/// each, which the lowering refuses, one strap's via facing the other row's
/// strap metal on m1 under m1's space, with no fill between; after it, one
/// stack, the strap nearer the column keeping the via, as the farther one
/// is the wire's last stop: on gf180mcuD the marked one.
fn shortfalls(cases: &[(&str, &[&str], i64, bool, &str)]) {
    for &(pdk, critical, offset, upper_right, gap) in cases {
        let label = format!("{pdk} {offset} nm, marked {critical:?}, upper right {upper_right}");
        let case = Case::latch(pdk, offset, upper_right, critical);
        let (placed, upper, lower) = case.placed(&format!("{label} before"));
        // The strap nearer the column, which moves away from the other.
        let nearer = if upper_right { &lower.0 } else { &upper.0 };
        let before = reaching::expanded_before(&placed, nearer, -1000)
            .unwrap_or_else(|said| panic!("{label}: before: {said}"));
        let said = a_via_each(&label, placed, before, "t.g", &upper, &lower)
            .err()
            .unwrap_or_else(|| panic!("{label}: two vias drawn, where they failed before"));
        refused_on_m1(&label, &said, gap);
        let (placed, upper, lower) = case.placed(&label);
        // The strap nearer the column, the left one, keeps the via.
        let upper_keeps = !upper_right;
        let (keeping, reaching) = if upper_keeps {
            (&upper, &lower)
        } else {
            (&lower, &upper)
        };
        let joint = joint("t.g", &keeping.0, &reaching.0);
        let found = expanded(&label, &placed);
        reaches(
            &label,
            placed,
            found,
            &joint,
            &keeping.1,
            &reaching.1,
            true,
            true,
        );
    }
}

/// The rectangles of `lowered`'s pins of `net` on `layer`.
fn pins(lowered: &LoweredFixture, net: &str, layer: &str) -> Vec<R> {
    lowered
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == net && p.layer == layer)
        .map(|p| {
            let r = p.rect.as_option().cloned().unwrap_or_default();
            (r.x0, r.y0, r.x1, r.y1)
        })
        .collect()
}

/// The places of `lowered`'s vias `vias`, by name.
fn at(lowered: &LoweredFixture, via: &str) -> (i64, i64) {
    lowered.points()[via]
}

#[test]
fn a_wire_of_the_two_joins_alone_draws_on_one_stack_with_its_pin_in_the_margin() {
    // A wire of the two joins alone kept a via each in the margin, as one
    // via left it no run. Its run is now from the kept via to the reaching
    // strap's stop and on to a tail past it: at 600 nm on gf180mcuD it draws
    // on one stack, the lower strap reaching the upper one's via, and its
    // `pin = True` exports the run as drawn, over the kept via and past the
    // reaching strap's stop.
    let label = "gf180mcuD 600 nm, the two joins alone, pinned";
    let case = Case {
        columns: String::new(),
        wire: "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), pin = True)".to_string(),
        ..Case::latch("gf180mcuD", 600, true, &[])
    };
    let (placed, upper, lower) = case.placed(label);
    let lowered = one_stack(label, placed, &upper, &lower, false, false, Pin::WholeAlone)
        .unwrap_or_else(|why| panic!("{label}: {why}"));
    let [pin] = pins(&lowered, "g", "m2")[..] else {
        panic!("{label}: one pin of g on m2");
    };
    let stop = format!("t.g/{}.stop", lower.0);
    for node in [format!("t.g/{}.via", upper.0), stop] {
        let (x, y) = at(&lowered, &node);
        assert!(
            pin.0 < x && x < pin.2 && pin.1 < y && y < pin.3,
            "{label}: the pin {pin:?} over {node} at ({x}, {y})"
        );
    }
}

/// The pin of "g" that a case's wire or column exports, by its contract
/// (stick_format.md, "Edges and pins").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pin {
    /// None: the cell exports no pin of "g".
    None,
    /// The wire's `pin = True`: its whole run on m2.
    Whole,
    /// The `pin = True` of a wire of the two joins alone: its run on m2,
    /// from the kept via past the reaching join's stop to the tail.
    WholeAlone,
    /// The wire's pin at the left edge: the piece on m2 from the edge to its
    /// first stop.
    LeftEdge,
    /// The wire's `pin = [c, d]`: its piece on m2 from `c`'s station to
    /// `d`'s.
    Between,
    /// The column's `pin = True` to the top edge: the column on m3 from its
    /// station on the wire to the edge.
    ColumnTop,
    /// The column's pin at the bottom edge: the column on m3 from the edge
    /// to its station on the wire.
    ColumnBottom,
}

/// The rectangle of `lowered`'s drawn routing on `layer` that the
/// straight run whose name starts with `owner` draws, one shape for the
/// run: the routing as solved, not the pins that it exports.
fn run_shape(label: &str, lowered: &LoweredFixture, owner: &str, layer: &str, net: &str) -> R {
    let runs: Vec<&str> = lowered
        .drawn
        .runs
        .iter()
        .map(|r| r.name.as_str())
        .filter(|name| name.starts_with(owner))
        .collect();
    let shapes: Vec<R> = lowered
        .drawn
        .shapes
        .iter()
        .filter(|o| runs.contains(&o.owner.as_str()))
        .filter_map(|o| o.shape.as_option())
        .filter(|shape| shape.layer == layer && shape.net == net)
        .map(joints::rect_of)
        .collect();
    let [shape] = shapes[..] else {
        panic!("{label}: one run of g on {layer} after {owner}, {shapes:?} of {runs:?}");
    };
    shape
}

/// That `lowered` exports the pin of "g" that `pin` says, by its contract,
/// the rectangle that the solved routing gives, held in all four
/// coordinates: one pin, or none where `pin` is [`Pin::None`]. Each is
/// computed from what the lowering drew of the routing, its runs' shapes
/// and its nodes' points, never from the exported pin: the wire's `pin =
/// True`, its run on m2 as drawn; its pin at the left edge, from the
/// boundary node there, the cell's edge as the lowering solved it, less
/// half the run's drawn width, to its first stop, the node at the other end
/// of its piece from the edge, and half that width past it, across the run;
/// its `pin = [c, d]`, from `c`'s station to `d`'s, each half the run's
/// drawn width beyond, across the run; and the column's pin, across its
/// station at the column's drawn width, from the station, half that width
/// past it, to its boundary node at the edge, half that width past it.
fn assert_pin(label: &str, lowered: &LoweredFixture, pin: Pin, net: &str) {
    let pins: Vec<(String, R)> = lowered
        .drawing
        .cell
        .pins
        .iter()
        .filter(|p| p.net == net)
        .map(|p| {
            let r = p.rect.as_option().cloned().unwrap_or_default();
            (p.layer.clone(), (r.x0, r.y0, r.x1, r.y1))
        })
        .collect();
    if pin == Pin::None {
        assert!(pins.is_empty(), "{label}: no pin of {net}, {pins:?}");
        return;
    }
    let points = lowered.points();
    let at = |name: &str| -> (i64, i64) {
        *points
            .get(name)
            .unwrap_or_else(|| panic!("{label}: no point {name}"))
    };
    let (layer, wanted) = match pin {
        Pin::ColumnTop | Pin::ColumnBottom => {
            let (edge, owner) = if pin == Pin::ColumnTop {
                ("c.top", "c/t-")
            } else {
                ("c.bottom", "c/bottom-")
            };
            let column = run_shape(label, lowered, owner, "m3", net);
            let h = (column.2 - column.0) / 2;
            let ((x, y), (_, boundary)) = (at("c@t"), at(edge));
            let wanted = if pin == Pin::ColumnTop {
                (x - h, y - h, x + h, boundary + h)
            } else {
                (x - h, boundary - h, x + h, y + h)
            };
            assert_eq!(column, wanted, "{label}: the column's run as drawn");
            ("m3", wanted)
        }
        _ => {
            let owner = match pin {
                Pin::LeftEdge => format!("t.{net}/left-"),
                Pin::WholeAlone => format!("t.{net}/"),
                _ => format!("t.{net}/c-"),
            };
            let run = run_shape(label, lowered, &owner, "m2", net);
            let h = (run.3 - run.1) / 2;
            let wanted = match pin {
                Pin::Whole | Pin::WholeAlone => run,
                Pin::LeftEdge => {
                    // The node at the other end of the piece from the edge.
                    let piece = lowered
                        .graph
                        .segments
                        .iter()
                        .find(|s| s.name.starts_with(&format!("t.{net}/left-")))
                        .unwrap_or_else(|| panic!("{label}: no piece from the left edge"));
                    let first = if piece.start == format!("t.{net}.left") {
                        &piece.end
                    } else {
                        &piece.start
                    };
                    (
                        at(&format!("t.{net}.left")).0 - h,
                        run.1,
                        at(first).0 + h,
                        run.3,
                    )
                }
                _ => (at("c@t").0 - h, run.1, at("d@t").0 + h, run.3),
            };
            ("m2", wanted)
        }
    };
    let [(drawn_layer, r)] = &pins[..] else {
        panic!("{label}: one pin of g, {pins:?}");
    };
    assert_eq!(drawn_layer, layer, "{label}: the pin's layer");
    assert_eq!(
        *r, wanted,
        "{label}: the pin, against the routing as solved"
    );
}

/// That `placed`, a pair of the wire on `t` of "g", expands to one turn and
/// draws on one stack, held to the joint's checks, its wire's run on m2
/// checked to its columns where `column`, the matched enclosure where
/// `marked`, and exports `pin` by its contract: the join that the turn
/// names reaches the other's via. Or why not, as a panic's words where a
/// check panics.
fn one_stack(
    label: &str,
    placed: PlacedFixture,
    upper: &(String, Shape),
    lower: &(String, Shape),
    column: bool,
    marked: bool,
    pin: Pin,
) -> Result<LoweredFixture, String> {
    one_stack_of(label, placed, upper, lower, "g", column, marked, pin)
}

/// [`one_stack`] of the wire on `t` of `net`.
#[allow(clippy::too_many_arguments)]
fn one_stack_of(
    label: &str,
    placed: PlacedFixture,
    upper: &(String, Shape),
    lower: &(String, Shape),
    net: &str,
    column: bool,
    marked: bool,
    pin: Pin,
) -> Result<LoweredFixture, String> {
    let found = reaching::expanded(&placed).map_err(|said| format!("refused: {said}"))?;
    let turns = turns(&found);
    let [turn] = &turns[..] else {
        return Err(format!("turns {turns:?}, records {}", found.apart.len()));
    };
    let (keeping, reaching) = if turn.contains(&format!("/{}.turn", upper.0)) {
        (lower, upper)
    } else {
        (upper, lower)
    };
    let joint = joint_of(&format!("t.{net}"), net, &keeping.0, &reaching.0);
    let lowered = reaching::lowered(placed, found)
        .map_err(|e| format!("refused: {}", e.refusal.failure.said()))?;
    let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let stacks = assert_joint(
            label,
            &lowered,
            &joint,
            &keeping.1,
            &reaching.1,
            column,
            marked,
        );
        assert_eq!(stacks.keys().collect::<Vec<_>>(), [&joint.via], "{label}");
        assert_pin(label, &lowered, pin, net);
    }));
    match checked {
        Ok(()) => Ok(lowered),
        Err(why) => Err(why
            .downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| "a check failed".to_string())),
    }
}

/// The forms of the latch's wire and its column that the margin's tests
/// draw, each its words, the column, the wire, whether the wire's run has a
/// column to check, and the pin that it exports: with no pin; the wire's
/// `pin = True`; the wire's pin at the left edge; the wire's `pin = [c, d]`,
/// `d` beyond the rows' right end, as the strap on the right stands next to
/// it; the column's `pin = True` to the top edge; and its pin at the bottom
/// edge.
fn forms() -> Vec<(&'static str, String, &'static str, bool, Pin)> {
    let bare = "                c := column(\"g\", to = \"top\"),\n".to_string();
    vec![
        ("no pin", bare.clone(), LATCH, true, Pin::None),
        (
            "the wire's pin = True",
            bare.clone(),
            "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), pin = True)",
            true,
            Pin::Whole,
        ),
        (
            "the wire's pin at the left edge",
            String::new(),
            "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), to = [\"left\"], pin = \"left\")",
            false,
            Pin::LeftEdge,
        ),
        (
            "the wire's pin = [c, d]",
            format!(
                "{bare}                right_end(upper, lower, ground),\n                d := \
                 column(\"g\", to = \"top\"),\n"
            ),
            "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d, pin = [c, d])",
            true,
            Pin::Between,
        ),
        (
            "the column's pin = True",
            column("g"),
            LATCH,
            true,
            Pin::ColumnTop,
        ),
        (
            "the column's pin at the bottom edge",
            "                c := column(\"g\", to = \"bottom\", pin = \"bottom\"),\n".to_string(),
            LATCH,
            true,
            Pin::ColumnBottom,
        ),
    ]
}

#[test]
fn every_pin_form_draws_on_one_stack_in_the_margin_on_gf180mcud() {
    pin_forms("gf180mcuD", 600);
}

#[test]
fn every_pin_form_draws_on_one_stack_in_the_margin_on_sky130a() {
    pin_forms("sky130A", 450);
}

/// The second and third findings, as the user decided on 2026-12-07: a
/// pair in the margin, on `pdk` `offset` apart, is taken whatever its wire
/// or its columns export, and draws on one stack; the pins stand where the
/// lowering puts the track, which may differ from where two vias put it.
/// Each form, either strap on the right, unmarked, held to the joint's
/// checks.
fn pin_forms(pdk: &str, offset: i64) {
    {
        for (form, columns, wire, column, pin) in forms() {
            for upper_right in [true, false] {
                let label = format!("{pdk} {offset} nm, {form}, upper right {upper_right}");
                let case = Case {
                    columns: columns.clone(),
                    wire: wire.to_string(),
                    ..Case::latch(pdk, offset, upper_right, &[])
                };
                let (placed, upper, lower) = case.placed(&label);
                one_stack(&label, placed, &upper, &lower, column, false, pin)
                    .unwrap_or_else(|why| panic!("{label}: {why}"));
            }
        }
    }
}

/// The markings of the margin's sweep on `pdk`, each the devices marked and
/// the figure and the hand-off that it gives under a wire on m2: neither,
/// the upper strap's alone, the lower one's alone and both.
fn markings(pdk: &str) -> Vec<(&'static [&'static str], i64, i64)> {
    if pdk == "gf180mcuD" {
        vec![
            (&[], 520, 750),
            (&["MG1"], 610, 840),
            (&["MG0"], 610, 840),
            (&["MG0", "MG1"], 730, 960),
        ]
    } else {
        vec![
            (&[], 400, 540),
            (&["MG1"], 400, 540),
            (&["MG0"], 400, 540),
            (&["MG0", "MG1"], 400, 540),
        ]
    }
}

/// Which pass of the rule a sweep takes: the first, from 10 nm to the last
/// 10 nm point under what two vias need, or the second, from that figure to
/// the last under the hand-off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pass {
    First,
    Second,
}

impl Pass {
    /// Every 10 nm of the pass, under the figure `figure` and the hand-off
    /// `hand_off` of a marking.
    fn every_10_nm(self, figure: i64, hand_off: i64) -> Vec<i64> {
        match self {
            Pass::First => (10..figure).step_by(10).collect(),
            Pass::Second => (figure..hand_off).step_by(10).collect(),
        }
    }

    /// The sample of the pass: its first point and its last.
    fn sampled(self, figure: i64, hand_off: i64) -> Vec<i64> {
        let all = self.every_10_nm(figure, hand_off);
        vec![all[0], all[all.len() - 1]]
    }
}

/// A form of the gate straps' sweep: its words, columns, wire and
/// statements, whether its run has a column to check, its pin, and the
/// width that a statement gives its run on m2, which the sweep measures.
struct SweepForm {
    form: &'static str,
    columns: String,
    wire: String,
    statements: &'static str,
    column: bool,
    pin: Pin,
    width: Option<i64>,
}

/// The forms of the gate straps' sweep: the margin's six of the latch's
/// wire and its column ([`forms`]), and a wire of the two joins alone,
/// plain, with `pin = True` and with a `width` of its net of 400 nm.
fn sweep_forms() -> Vec<SweepForm> {
    let alone = "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\")";
    let mut found: Vec<SweepForm> = forms()
        .into_iter()
        .map(|(form, columns, wire, column, pin)| SweepForm {
            form,
            columns,
            wire: wire.to_string(),
            statements: "",
            column,
            pin,
            width: None,
        })
        .collect();
    found.push(SweepForm {
        form: "two alone",
        columns: String::new(),
        wire: format!("{alone})"),
        statements: "",
        column: false,
        pin: Pin::None,
        width: None,
    });
    found.push(SweepForm {
        form: "two alone, pin = True",
        columns: String::new(),
        wire: format!("{alone}, pin = True)"),
        statements: "",
        column: false,
        pin: Pin::WholeAlone,
        width: None,
    });
    found.push(SweepForm {
        form: "two alone, width 400",
        columns: String::new(),
        wire: format!("{alone})"),
        statements: "        width([\"g\"], 400),\n",
        column: false,
        pin: Pin::None,
        width: Some(400),
    });
    found
}

/// That the run on m2 of the wire on `t` of "g" that `lowered` drew is
/// `width` across the track: its one shape as tall as that, as the track
/// runs across. Or why not.
fn run_width(label: &str, lowered: &LoweredFixture, width: i64) -> Result<(), String> {
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_shape(label, lowered, "t.g/", "m2", "g")
    }))
    .map_err(|why| {
        why.downcast_ref::<String>()
            .cloned()
            .unwrap_or_else(|| format!("{label}: no run on m2"))
    })?;
    let across = run.3 - run.1;
    if across == width {
        Ok(())
    } else {
        Err(format!(
            "the run on m2 {across} nm across the track, not {width}: {run:?}"
        ))
    }
}

/// The gate straps that `pass` takes on `pdk`, at the offsets that `at`
/// gives of a marking's figure and hand-off, by each marking of `marks`, by
/// its index among [`markings`], either strap on the right, of each form of
/// [`sweep_forms`] that `pick` picks by its index and the placement's,
/// counted from 0: each draws on one stack, passes the joint's checks,
/// exports its pin by its contract and draws its run as wide as its
/// `width` states. A panic that lists every case that doesn't; the count
/// of the cases drawn.
fn sweep(
    pdk: &str,
    pass: Pass,
    marks: &[usize],
    at: impl Fn(Pass, i64, i64) -> Vec<i64>,
    pick: impl Fn(usize, usize) -> bool,
) -> usize {
    let mut drawn = 0;
    let mut failed: Vec<String> = Vec::new();
    let mut k = 0;
    for (m, (critical, figure, hand_off)) in markings(pdk).into_iter().enumerate() {
        if !marks.contains(&m) {
            continue;
        }
        for offset in at(pass, figure, hand_off) {
            for upper_right in [true, false] {
                k += 1;
                for (f, form) in sweep_forms().into_iter().enumerate() {
                    if !pick(f, k - 1) {
                        continue;
                    }
                    let label = format!(
                        "{pdk} {offset} nm, marked {critical:?}, upper right {upper_right}, {}",
                        form.form
                    );
                    let case = Case {
                        columns: form.columns,
                        wire: form.wire,
                        statements: form.statements,
                        ..Case::latch(pdk, offset, upper_right, critical)
                    };
                    let (placed, upper, lower) = case.placed(&label);
                    let marked = !critical.is_empty();
                    let checked = one_stack(
                        &label,
                        placed,
                        &upper,
                        &lower,
                        form.column,
                        marked,
                        form.pin,
                    )
                    .and_then(|lowered| match form.width {
                        Some(width) => run_width(&label, &lowered, width),
                        None => Ok(()),
                    });
                    match checked {
                        Ok(()) => drawn += 1,
                        Err(why) => {
                            failed.push(format!("{label}: {}", why.lines().next().unwrap_or("")))
                        }
                    }
                }
            }
        }
    }
    eprintln!("{pdk} {pass:?}: {drawn} cases of gate straps drawn on one stack");
    assert!(drawn + failed.len() > 0, "{pdk}: no case");
    assert!(
        failed.is_empty(),
        "{} of {} cases failed:\n{}",
        failed.len(),
        drawn + failed.len(),
        failed.join("\n")
    );
    drawn
}

/// The forms of the drains' sweep: the latch's wire of two rows' drains of
/// "d" with its column, plain, with `pin = True` and with the column's pin
/// at the bottom edge; and the two joins alone, plain and with `pin =
/// True`.
fn drain_forms() -> Vec<(&'static str, String, String, bool, Pin)> {
    let bare = "                c := column(\"d\", to = \"top\"),\n".to_string();
    let latch = "wire(\"d\", c, contacts(upper, \"d\"), contacts(lower, \"d\")";
    let alone = "wire(\"d\", contacts(upper, \"d\"), contacts(lower, \"d\")";
    vec![
        ("no pin", bare.clone(), format!("{latch})"), true, Pin::None),
        (
            "the wire's pin = True",
            bare,
            format!("{latch}, pin = True)"),
            true,
            Pin::Whole,
        ),
        (
            "the column's pin at the bottom edge",
            "                c := column(\"d\", to = \"bottom\", pin = \"bottom\"),\n".to_string(),
            format!("{latch})"),
            true,
            Pin::ColumnBottom,
        ),
        (
            "two alone",
            String::new(),
            format!("{alone})"),
            false,
            Pin::None,
        ),
        (
            "two alone, pin = True",
            String::new(),
            format!("{alone}, pin = True)"),
            false,
            Pin::WholeAlone,
        ),
    ]
}

/// The drains' case of the columns `columns` and the wire `wire` on `pdk`,
/// the devices of `marked` marked by their sources on "s", stated
/// resistance-critical, with the spacers `(a, b)`: placed, the upper drain
/// and the lower one, and how far right of the lower the upper stands.
fn drains_placed(
    label: &str,
    pdk: &str,
    marked: &[&str],
    columns: &str,
    wire: &str,
    (a, b): (i64, i64),
) -> (PlacedFixture, (String, Shape), (String, Shape), i64) {
    let text = drains_diagram("MSA MD1", "MSB MD0", columns, &track(wire), "", "");
    let source = |name: &str| if marked.contains(&name) { "s" } else { "vss" };
    let critical: &[&str] = if marked.is_empty() { &[] } else { &["s"] };
    let devices = [
        ("MSA", "x", "vss", a),
        ("MSB", "x", "vss", b),
        ("MD1", "d", source("MD1"), 500),
        ("MD0", "d", source("MD0"), 500),
    ];
    let block = reaching::sourced_block(pdk, &devices, critical);
    let placed = reaching::placed(&tag(label), pdk, &text, &block);
    let upper = contacts(&placed.rows, "upper", "d")[0].clone();
    let lower = contacts(&placed.rows, "lower", "d")[0].clone();
    let apart = left(&upper.1) - left(&lower.1);
    (placed, upper, lower, apart)
}

/// The drains that `pass` takes on `pdk`, as [`sweep`] takes gate straps:
/// each marking of `marks` of the drains' devices, by their sources, as
/// [`markings`] marks the straps, at the offsets that `at` gives, either
/// drain on the right, of each form of [`drain_forms`] that `pick` picks.
fn drains_sweep(
    pdk: &str,
    pass: Pass,
    marks: &[usize],
    at: impl Fn(Pass, i64, i64) -> Vec<i64>,
    pick: impl Fn(usize, usize) -> bool,
) -> usize {
    let devices: [&[&str]; 4] = [&[], &["MD1"], &["MD0"], &["MD0", "MD1"]];
    let mut drawn = 0;
    let mut failed: Vec<String> = Vec::new();
    let mut k = 0;
    for (m, (marked, (_, figure, hand_off))) in devices.into_iter().zip(markings(pdk)).enumerate() {
        if !marks.contains(&m) {
            continue;
        }
        let forms = drain_forms();
        // How far apart the rows place the drains with the spacers alike, of
        // each form, once the form has a case.
        let mut evens: Vec<Option<i64>> = vec![None; forms.len()];
        for offset in at(pass, figure, hand_off) {
            for upper_right in [true, false] {
                // The placement's index, of the marking, the offset and the
                // side, whatever the form, so that a sample in turn takes
                // each form.
                k += 1;
                for (f, (form, columns, wire, column, pin)) in forms.iter().enumerate() {
                    if !pick(f, k - 1) {
                        continue;
                    }
                    let even = *evens[f].get_or_insert_with(|| {
                        let label = format!("{pdk} drains even, marked {marked:?}, {form}");
                        drains_placed(&label, pdk, marked, columns, wire, (500, 500)).3
                    });
                    let label = format!(
                        "{pdk} drains {offset} nm, marked {marked:?}, upper right {upper_right}, \
                         {form}"
                    );
                    let wanted = if upper_right { offset } else { -offset };
                    let delta = wanted - even;
                    let (placed, upper, lower, apart) = drains_placed(
                        &label,
                        pdk,
                        marked,
                        columns,
                        wire,
                        spacers(delta.abs(), delta >= 0),
                    );
                    assert_eq!(apart, wanted, "{label}: the drains as placed");
                    match one_stack_of(
                        &label,
                        placed,
                        &upper,
                        &lower,
                        "d",
                        *column,
                        !marked.is_empty(),
                        *pin,
                    ) {
                        Ok(_) => drawn += 1,
                        Err(why) => {
                            failed.push(format!("{label}: {}", why.lines().next().unwrap_or("")))
                        }
                    }
                }
            }
        }
    }
    eprintln!("{pdk} {pass:?}: {drawn} cases of drains drawn on one stack");
    assert!(drawn + failed.len() > 0, "{pdk}: no case");
    assert!(
        failed.is_empty(),
        "{} of {} cases failed:\n{}",
        failed.len(),
        drawn + failed.len(),
        failed.join("\n")
    );
    drawn
}

/// Every case of a sweep.
fn all(_: usize, _: usize) -> bool {
    true
}

/// A sweep's sample of its forms: each placement of one form in turn.
fn in_turn(forms: usize) -> impl Fn(usize, usize) -> bool {
    move |f, k| f == k % forms
}

/// Every marking of a sweep, by its index among [`markings`].
const EVERY_MARKING: &[usize] = &[0, 1, 2, 3];

/// The ignored tests of the sweeps every 10 nm, each of one pass, one PDK,
/// gate straps or drains and one marking, by its index among [`markings`],
/// each run by hand by a target of its own (BUILD.bazel).
macro_rules! every_10_nm {
    ($($name:ident: $sweep:ident($pdk:literal, $pass:ident, $mark:literal);)*) => {
        $(
            #[test]
            #[ignore = "a sweep every 10 nm, run by hand (BUILD.bazel)"]
            fn $name() {
                $sweep($pdk, Pass::$pass, &[$mark], Pass::every_10_nm, all);
            }
        )*
    };
}

every_10_nm! {
    every_10_nm_first_pass_gate_straps_gf180mcud_0: sweep("gf180mcuD", First, 0);
    every_10_nm_first_pass_gate_straps_gf180mcud_1: sweep("gf180mcuD", First, 1);
    every_10_nm_first_pass_gate_straps_gf180mcud_2: sweep("gf180mcuD", First, 2);
    every_10_nm_first_pass_gate_straps_gf180mcud_3: sweep("gf180mcuD", First, 3);
    every_10_nm_first_pass_drains_gf180mcud_0: drains_sweep("gf180mcuD", First, 0);
    every_10_nm_first_pass_drains_gf180mcud_1: drains_sweep("gf180mcuD", First, 1);
    every_10_nm_first_pass_drains_gf180mcud_2: drains_sweep("gf180mcuD", First, 2);
    every_10_nm_first_pass_drains_gf180mcud_3: drains_sweep("gf180mcuD", First, 3);
    every_10_nm_first_pass_gate_straps_sky130a_0: sweep("sky130A", First, 0);
    every_10_nm_first_pass_gate_straps_sky130a_1: sweep("sky130A", First, 1);
    every_10_nm_first_pass_gate_straps_sky130a_2: sweep("sky130A", First, 2);
    every_10_nm_first_pass_gate_straps_sky130a_3: sweep("sky130A", First, 3);
    every_10_nm_first_pass_drains_sky130a_0: drains_sweep("sky130A", First, 0);
    every_10_nm_first_pass_drains_sky130a_1: drains_sweep("sky130A", First, 1);
    every_10_nm_first_pass_drains_sky130a_2: drains_sweep("sky130A", First, 2);
    every_10_nm_first_pass_drains_sky130a_3: drains_sweep("sky130A", First, 3);
    every_10_nm_margin_gate_straps_gf180mcud_0: sweep("gf180mcuD", Second, 0);
    every_10_nm_margin_gate_straps_gf180mcud_1: sweep("gf180mcuD", Second, 1);
    every_10_nm_margin_gate_straps_gf180mcud_2: sweep("gf180mcuD", Second, 2);
    every_10_nm_margin_gate_straps_gf180mcud_3: sweep("gf180mcuD", Second, 3);
    every_10_nm_margin_drains_gf180mcud_0: drains_sweep("gf180mcuD", Second, 0);
    every_10_nm_margin_drains_gf180mcud_1: drains_sweep("gf180mcuD", Second, 1);
    every_10_nm_margin_drains_gf180mcud_2: drains_sweep("gf180mcuD", Second, 2);
    every_10_nm_margin_drains_gf180mcud_3: drains_sweep("gf180mcuD", Second, 3);
    every_10_nm_margin_gate_straps_sky130a_0: sweep("sky130A", Second, 0);
    every_10_nm_margin_gate_straps_sky130a_1: sweep("sky130A", Second, 1);
    every_10_nm_margin_gate_straps_sky130a_2: sweep("sky130A", Second, 2);
    every_10_nm_margin_gate_straps_sky130a_3: sweep("sky130A", Second, 3);
    every_10_nm_margin_drains_sky130a_0: drains_sweep("sky130A", Second, 0);
    every_10_nm_margin_drains_sky130a_1: drains_sweep("sky130A", Second, 1);
    every_10_nm_margin_drains_sky130a_2: drains_sweep("sky130A", Second, 2);
    every_10_nm_margin_drains_sky130a_3: drains_sweep("sky130A", Second, 3);
}

#[test]
fn the_first_pass_draws_on_one_stack_sampled_gf180mcud() {
    // The sweep's sample: each marking at the pass's first and last point,
    // either side on the right, each placement of one form in turn: 16
    // placements of gate straps, each of the nine forms once or twice.
    sweep(
        "gf180mcuD",
        Pass::First,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(9),
    );
}

#[test]
fn the_first_pass_draws_drains_on_one_stack_sampled_gf180mcud() {
    // The drains' sample, as the gate straps': 16 placements, each of the
    // five forms three or four times.
    drains_sweep(
        "gf180mcuD",
        Pass::First,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(5),
    );
}

#[test]
fn the_first_pass_draws_on_one_stack_sampled_sky130a() {
    sweep(
        "sky130A",
        Pass::First,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(9),
    );
}

#[test]
fn the_first_pass_draws_drains_on_one_stack_sampled_sky130a() {
    drains_sweep(
        "sky130A",
        Pass::First,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(5),
    );
}

#[test]
fn the_margin_draws_on_one_stack_sampled_gf180mcud() {
    sweep(
        "gf180mcuD",
        Pass::Second,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(9),
    );
}

#[test]
fn the_margin_draws_drains_on_one_stack_sampled_gf180mcud() {
    drains_sweep(
        "gf180mcuD",
        Pass::Second,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(5),
    );
}

#[test]
fn the_margin_draws_on_one_stack_sampled_sky130a() {
    sweep(
        "sky130A",
        Pass::Second,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(9),
    );
}

#[test]
fn the_margin_draws_drains_on_one_stack_sampled_sky130a() {
    drains_sweep(
        "sky130A",
        Pass::Second,
        EVERY_MARKING,
        Pass::sampled,
        in_turn(5),
    );
}

#[test]
fn a_column_against_the_rows_end_stands_beyond_the_reaching_strap() {
    // A column after the pair, the upper strap left of the lower one and the
    // wire's first stop, which reaches the lower one's via. The column
    // stands between the lower strap and the rows' right end, 0.09 um at the
    // most past the strap on gf180mcuD, where step 3's order beyond the turn
    // of a reaching lower strap would keep it 0.31 um beyond, which the rows'
    // end doesn't leave, and the lowering refused it: the run's stops hold it
    // beyond the strap as its via did. It draws before and after, the column
    // where it stood, and the run ends past the upper strap at a tail, to
    // the left.
    for pdk in PDKS {
        let offset = if pdk == "gf180mcuD" { 600 } else { 450 };
        let label = format!("{pdk} {offset} nm, a column after the pair");
        let case = Case {
            wire: "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), c)".to_string(),
            ..Case::latch(pdk, offset, false, &[])
        };
        let (placed, upper, lower) = case.placed(&format!("{label} before"));
        let before = reaching::expanded_before(&placed, &lower.0, 1000).unwrap();
        let drawn = a_via_each(&label, placed, before, "t.g", &upper, &lower)
            .unwrap_or_else(|said| panic!("{label}: refused before: {said}"));
        let (was, _) = at(&drawn, "c@t");
        let (placed, upper, lower) = case.placed(&label);
        let joint = joint("t.g", &lower.0, &upper.0);
        let found = expanded(&label, &placed);
        let lowered = reaches(
            &label, placed, found, &joint, &lower.1, &upper.1, true, false,
        );
        let (x, _) = at(&lowered, "c@t");
        assert_eq!(
            x, was,
            "{label}: the column's place across before and after"
        );
    }
}

#[test]
fn a_marked_strap_beside_a_neighbouring_wire_draws_on_one_stack_in_the_margin() {
    // Step 5's fourth finding: one strap marked, and a neighbouring wire of
    // "nb" on the same track, from MSC's strap right of the lower strap to
    // its column. At 700 nm on gf180mcuD, past the 610 nm of one marked and
    // under the 840 nm of the hand-off, the stops alone choose: the lower
    // strap, the wire's last stop, reaches the upper one's via, whichever is
    // marked, and the kept via takes the matched enclosure, 500 nm across on
    // m1 and m2, where either is. Each draws, as it drew before with a via
    // each.
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\")), wire(\"nb\", gate(lower, \
                \"nb\"), n)";
    // The column of "nb" beyond the rows' right end, as MSC's strap stands
    // near it.
    let columns = format!(
        "{}                right_end(upper, lower, ground),\n                n := column(\"nb\", \
         to = \"top\"),\n",
        column("g")
    );
    for critical in [&["MG1"][..], &["MG0"][..]] {
        let label = format!("gf180mcuD 700 nm, marked {critical:?}, beside a wire of nb");
        // The rows, which the placement centres, MSC beside MG0 alone: the
        // lower strap's place with the spacers even, which the spacers then
        // move to 700 nm right of the upper one.
        let case = |offset: i64, (a, b): (i64, i64)| Case {
            lower: "MSB MG0 MSC",
            columns: columns.clone(),
            wire: wire.to_string(),
            devices: vec![
                ("MSA", "bias", a),
                ("MSB", "bias", b),
                ("MG1", "g", 500),
                ("MG0", "g", 500),
                ("MSC", "nb", 500),
            ],
            ..Case::latch("gf180mcuD", offset, false, critical)
        };
        let even = {
            let probe = case(0, (500, 500));
            let text = diagram(
                probe.upper,
                probe.lower,
                &probe.columns,
                &track(&probe.wire),
                "",
                "",
            );
            let block = reaching::block(probe.pdk, &probe.devices, probe.critical, &[]);
            let placed =
                reaching::placed(&tag(&format!("{label} even")), "gf180mcuD", &text, &block);
            left(&straps(&placed.rows, "lower")[0].1) - left(&straps(&placed.rows, "upper")[0].1)
        };
        let case = case(700, spacers(700 - even, false));
        let (placed, upper, lower) = case.placed(&format!("{label} before"));
        let before = reaching::expanded_before(&placed, &upper.0, -1000).unwrap();
        a_via_each(&label, placed, before, "t.g", &upper, &lower)
            .unwrap_or_else(|said| panic!("{label}: refused before: {said}"));
        let (placed, upper, lower) = case.placed(&label);
        let (keeping, reaching) = (&upper, &lower);
        let joint = joint("t.g", &keeping.0, &reaching.0);
        let found = expanded(&label, &placed);
        reaches(
            &label,
            placed,
            found,
            &joint,
            &keeping.1,
            &reaching.1,
            true,
            true,
        );
    }
}

#[test]
fn a_statement_that_names_either_strap_names_the_shared_via_in_the_margin() {
    // Step 5's fifth finding: a `no_end_pads` whose `at` names a join by its
    // label named that join's own via before. Now it names the shared via,
    // whichever join it names: with the lower strap's join named, the upper
    // one, the wire's last stop, reaches the lower one's via, which the
    // statement names as before; with each strap's join named by a
    // statement of its own, which kept a via each, the two share that via
    // too, both statements naming it; on both PDKs, drawn.
    for pdk in PDKS {
        let offset = if pdk == "gf180mcuD" { 600 } else { 450 };
        let label = format!("{pdk} {offset} nm, the lower strap's join named");
        let case = Case {
            wire: "wire(\"g\", c, gate(upper, \"g\"), l_g := gate(lower, \"g\"))".to_string(),
            statements: "        no_end_pads(layers = [\"m1\"], at = [l_g], why = \"a test\"),\n",
            ..Case::latch(pdk, offset, true, &[])
        };
        let (placed, upper, lower) = case.placed(&label);
        let found = expanded(&label, &placed);
        let before = reaching::expanded_before(&placed, &lower.0, -1000).unwrap();
        assert_eq!(found.statements, before.statements, "{label}");
        let joint = joint("t.g", &lower.0, &upper.0);
        reaches(
            &label, placed, found, &joint, &lower.1, &upper.1, true, false,
        );
        let label = format!("{pdk} {offset} nm, each strap's join named");
        let case = Case {
            wire: "wire(\"g\", c, u_g := gate(upper, \"g\"), l_g := gate(lower, \"g\"))"
                .to_string(),
            statements: "        no_end_pads(layers = [\"m1\"], at = [u_g], why = \"a test\"),\n        \
                         no_end_pads(layers = [\"m1\"], at = [l_g], why = \"a test\"),\n",
            ..Case::latch(pdk, offset, true, &[])
        };
        let (placed, upper, lower) = case.placed(&label);
        let found = expanded(&label, &placed);
        let kept = format!("t.g/{}.via", lower.0);
        let named: Vec<Vec<String>> = found
            .statements
            .iter()
            .filter_map(|s| match &s.kind {
                Some(statements_rust_proto::ledare::statement::Kind::NoEndPads(r)) => {
                    Some(r.at.clone())
                }
                _ => None,
            })
            .collect();
        assert_eq!(named, [vec![kept.clone()], vec![kept]], "{label}");
        reaches(
            &label, placed, found, &joint, &lower.1, &upper.1, true, false,
        );
    }
}

/// Of four g devices, two rows with halves, mirrored about their axis: the
/// upper row's `MG1 MSA | MSB MG2` over the lower one's `MG0 MSC | MSD
/// MG3`, each half placed from the axis out, MSC and MSD `offset` the
/// longer, so that each lower strap stands outside the upper one of its
/// half, `offset` from it; and the pairs that the rows' mirror declares
/// symmetric.
fn halves(offset: i64) -> (Vec<Device>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            ("MSA", "bias", 500),
            ("MSB", "bias", 500),
            ("MSC", "bias", 500 + offset),
            ("MSD", "bias", 500 + offset),
            ("MG1", "g", 500),
            ("MG2", "g", 500),
            ("MG0", "g", 500),
            ("MG3", "g", 500),
        ],
        vec![
            ("MG1", "MG2"),
            ("MG0", "MG3"),
            ("MSA", "MSB"),
            ("MSC", "MSD"),
        ],
    )
}

#[test]
fn symmetry_statements_take_pairs_of_the_margin_whose_images_reach_the_same_way() {
    // A `mirror_x` of two halves' pairs 600 nm apart on gf180mcuD, each
    // half's lower strap the wire's first or last stop, which reaches the
    // upper one's via: each image reaches as its pair does, both taken, the
    // turns each other's images, and the tails past them too, of a net
    // named "turn", which the nodes' names hold before their own `.turn`
    // and `.tail`. And a pair whose image isn't one, the upper strap on the
    // axis and the lower one 600 nm right of it with none at its mirror
    // place: in the band the statement refuses it (reaching_tests.rs); in
    // the margin it keeps a via each, as before, which the expansion makes
    // by running again without it, and draws; without the statement it is
    // taken.
    let pdk = "gf180mcuD";
    let label = "gf180mcuD 600 nm, mirror_x of two halves";
    let wire = "wire(\"turn\", gate(left(upper), \"turn\"), gate(left(lower), \"turn\"), c, \
                gate(right(upper), \"turn\"), gate(right(lower), \"turn\"))";
    let (devices, pairs) = halves(600);
    let devices: Vec<Device> = devices
        .into_iter()
        .map(|(name, gate, length)| (name, if gate == "g" { "turn" } else { gate }, length))
        .collect();
    let text = diagram(
        "MG1 MSA | MSB MG2",
        "MG0 MSC | MSD MG3",
        &column("turn"),
        &track(wire),
        "                mirror_x(columns = {c: c}),\n",
        "",
    );
    let block = reaching::block(pdk, &devices, &[], &pairs);
    let placed = reaching::placed(&tag(label), pdk, &text, &block);
    let upper = reaching::straps_of(&placed.rows, "upper", "turn");
    let lower = reaching::straps_of(&placed.rows, "lower", "turn");
    assert_eq!(left(&upper[0].1) - left(&lower[0].1), 600, "{label}");
    let left_joint = joint_of("t.turn", "turn", &upper[0].0, &lower[0].0);
    let right_joint = joint_of("t.turn", "turn", &upper[1].0, &lower[1].0);
    let found = expanded(label, &placed);
    let paired: Vec<(String, String)> = found
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| &c.pairs)
        .map(|p| (p.first.clone(), p.second.clone()))
        .collect();
    let tail = |k: usize| format!("t.turn/{}.tail", lower[k].0);
    assert!(
        paired.contains(&(tail(0), tail(1))) || paired.contains(&(tail(1), tail(0))),
        "{label}: the tails paired, {paired:?}"
    );
    assert_eq!(
        turns(&found),
        [left_joint.turn.clone(), right_joint.turn.clone()],
        "{label}"
    );
    let lowered = lowered(label, placed, found);
    for (joint, k) in [(&left_joint, 0), (&right_joint, 1)] {
        assert_joint(
            label,
            &lowered,
            joint,
            &upper[k].1,
            &lower[k].1,
            true,
            false,
        );
    }
    let devices = [
        ("MSA", "bias", 500),
        ("MSB", "bias", 500),
        ("MSC", "bias", 1700),
        ("MSD", "bias", 500),
        ("MG1", "g", 500),
        ("MG0", "g", 500),
    ];
    let columns = format!(
        "{}                d := column(\"g\", to = \"top\"),\n",
        column("g")
    );
    let wire = "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d)";
    for (symmetry, taken) in [
        ("", true),
        ("                mirror_x(columns = {c: d}),\n", false),
    ] {
        let label = format!(
            "gf180mcuD 600 nm, the upper strap on the axis, mirror_x {}",
            !taken
        );
        let text = diagram(
            "MSA MG1 MSB",
            "MSC MG0 MSD",
            &columns,
            &track(wire),
            symmetry,
            "",
        );
        let block = reaching::block(pdk, &devices, &[], &[]);
        let placed = reaching::placed(&tag(&label), pdk, &text, &block);
        let upper = straps(&placed.rows, "upper")[0].clone();
        let lower = straps(&placed.rows, "lower")[0].clone();
        let (ru, rl) = (joints::rect_of(&upper.1), joints::rect_of(&lower.1));
        assert_eq!((ru.0 + ru.2, rl.0 - ru.0), (0, 600), "{label}");
        let found = expanded(&label, &placed);
        if taken {
            let joint = joint("t.g", &upper.0, &lower.0);
            reaches(
                &label, placed, found, &joint, &upper.1, &lower.1, true, false,
            );
        } else {
            a_via_each(&label, placed, found, "t.g", &upper, &lower)
                .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
        }
    }
}

/// The mandatory DRC violations of the cell that `lowered` drew, before
/// `finish`, as the repository's decks find them (joints_tests.rs'
/// `violations`).
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    let report = drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ));
    report.violations
}

/// That `lowered`'s run of the wire on `t` of `net` ends past `reaching`,
/// the reaching join, the wire's end: its tail stands at least a grid step
/// beyond the join's stop, on the side away from the kept via, `kept`.
fn assert_past(label: &str, lowered: &LoweredFixture, net: &str, reaching: &str, kept: &str) {
    let points = lowered.points();
    let at = |node: &str| -> i64 {
        points
            .get(node)
            .unwrap_or_else(|| panic!("{label}: no point {node}"))
            .0
    };
    let stop = at(&format!("t.{net}/{reaching}.stop"));
    let tail = at(&format!("t.{net}/{reaching}.tail"));
    let via = at(&format!("t.{net}/{kept}.via"));
    let away = (tail - stop).signum();
    assert!(
        away != 0 && away != (via - stop).signum(),
        "{label}: the tail at {tail}, the stop at {stop}, the kept via at {via}"
    );
}

#[test]
fn short_wires_of_the_two_joins_alone_draw_past_the_reaching_strap() {
    // gf180mcuD's wires of the two joins alone at short offsets, which the
    // lowering refused on its own run rules where the run stopped at the
    // reaching strap's stop: unmarked, plain and pinned, from 10 to 180 nm,
    // as the run from the kept via to the stop lacked m2's least area, and
    // pinned with either strap marked from 10 to 90 nm, as the pin lacked
    // the least length that holds a parent's via2 pad. The run now ends past
    // the reaching strap, the lower one, at a tail, as long as those need:
    // each draws on one stack, its pin by its contract, and its cell has no
    // violation of the mandatory DRC before `finish`.
    let alone = "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\")";
    let plain = format!("{alone})");
    let pinned = format!("{alone}, pin = True)");
    let cases: [(&[&str], i64, &str, Pin); 8] = [
        (&[], 10, &plain, Pin::None),
        (&[], 10, &pinned, Pin::WholeAlone),
        (&[], 100, &pinned, Pin::WholeAlone),
        (&[], 180, &plain, Pin::None),
        (&["MG1"], 10, &pinned, Pin::WholeAlone),
        (&["MG0"], 50, &pinned, Pin::WholeAlone),
        (&["MG0", "MG1"], 90, &pinned, Pin::WholeAlone),
        (&["MG0", "MG1"], 10, &plain, Pin::None),
    ];
    let mut k = 0;
    for (critical, offset, wire, pin) in cases {
        for upper_right in [true, false] {
            k += 1;
            let label = format!(
                "gf180mcuD {offset} nm, marked {critical:?}, upper right {upper_right}, {wire}"
            );
            let case = Case {
                columns: String::new(),
                wire: wire.to_string(),
                ..Case::latch("gf180mcuD", offset, upper_right, critical)
            };
            let (placed, upper, lower) = case.placed(&label);
            let lowered = one_stack(
                &label,
                placed,
                &upper,
                &lower,
                false,
                !critical.is_empty(),
                pin,
            )
            .unwrap_or_else(|why| panic!("{label}: {why}"));
            assert_past(&label, &lowered, "g", &lower.0, &upper.0);
            assert_eq!(
                violations(&lowered, &format!("short_run_{k}")),
                0,
                "{label}"
            );
        }
    }
}

#[test]
fn short_wires_of_two_drains_alone_draw_past_the_reaching_drain() {
    // The same of two rows' drains on gf180mcuD, a wire of the two alone:
    // unmarked at 10 and 180 nm, plain and pinned, and pinned with either
    // drain's device marked at 10 and 90 nm. Each draws on one stack past
    // the reaching drain, the lower one.
    let alone = "wire(\"d\", contacts(upper, \"d\"), contacts(lower, \"d\")";
    let plain = format!("{alone})");
    let pinned = format!("{alone}, pin = True)");
    let cases: [(&[&str], i64, &str, Pin); 6] = [
        (&[], 10, &plain, Pin::None),
        (&[], 180, &pinned, Pin::WholeAlone),
        (&["MD1"], 10, &pinned, Pin::WholeAlone),
        (&["MD0"], 90, &pinned, Pin::WholeAlone),
        (&["MD0", "MD1"], 10, &pinned, Pin::WholeAlone),
        (&["MD0", "MD1"], 90, &plain, Pin::None),
    ];
    for (marked, offset, wire, pin) in cases {
        let (.., even) = drains_placed(
            &format!("gf180mcuD drains even, marked {marked:?}, {wire}"),
            "gf180mcuD",
            marked,
            "",
            wire,
            (500, 500),
        );
        for upper_right in [true, false] {
            let label = format!(
                "gf180mcuD drains {offset} nm, marked {marked:?}, upper right {upper_right}, \
                 {wire}"
            );
            let wanted = if upper_right { offset } else { -offset };
            let delta = wanted - even;
            let (placed, upper, lower, apart) = drains_placed(
                &label,
                "gf180mcuD",
                marked,
                "",
                wire,
                spacers(delta.abs(), delta >= 0),
            );
            assert_eq!(apart, wanted, "{label}: the drains as placed");
            let lowered = one_stack_of(
                &label,
                placed,
                &upper,
                &lower,
                "d",
                false,
                !marked.is_empty(),
                pin,
            )
            .unwrap_or_else(|why| panic!("{label}: {why}"));
            assert_past(&label, &lowered, "d", &lower.0, &upper.0);
        }
    }
}
