// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the rule's second pass on real rows (reaching.rs;
//! proposals/shared_via_any_offset.md, step 5): two rows' gate straps, or
//! contacts, past what two vias need and under the hand-off, the escapes'
//! metal's space more, which drew with a via each before the step, joined
//! on one via, each diagram placed, expanded and lowered, and held to
//! joints.rs' checks where it reaches. What the expansion made before the
//! step is the same diagram's graph with the reaching join moved past the
//! hand-off in a copy of the rows (`reaching::expanded_before`), lowered
//! on the rows as placed. The grid points on each side of each hand-off,
//! of gate straps and of contacts; gf180mcuD's unmarked straps 520 nm
//! apart, which failed with two vias and draw with one; the five things
//! that taking such a pair would change, each drawn before and after; and
//! the symmetry statements whose images don't reach the same way, a wire
//! that exports a pin and a mark and a statement that ask for both straps,
//! which leave a pair of the margin a via each. The expansion's own tests hold
//! the rest on moved straps (stick/expansion's margin_tests.rs).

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
    // last stop, which keeps its via. The last grid point under the
    // hand-off reaches, in the second pass, drawn as one stack; the
    // hand-off takes a via each, as before, drawn as two. gf180mcuD's
    // hand-off is 750 nm with neither strap marked, 840 nm with the keeping
    // one alone and 960 nm with both; sky130A's 540 nm by any marking, as
    // its figure is of li, and its reaching strap alone marked reaches, as
    // the kept via takes nothing of its mark.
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
        let joint = joint("t.g", &upper.0, &lower.0);
        let found = expanded(&label, &placed);
        reaches(
            &label,
            placed,
            found,
            &joint,
            &upper.1,
            &lower.1,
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
    // wire's last stop, which keeps its via, and which no intent excepts:
    // unmarked on both PDKs, and on gf180mcuD the keeping drain's device
    // marked alone and both, by their sources on "s", stated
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
                let joint = joint_of("t.d", "d", &upper.0, &lower.0);
                reaches(
                    &label,
                    placed,
                    found,
                    &joint,
                    &upper.1,
                    &lower.1,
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
    // latch's wire, which has a stop besides the two joins: before the step
    // they took a via each, which the lowering refused, the upper strap's
    // via pad facing the lower row's strap metal across a gap that nothing
    // fills; now the second pass takes them, and one stack draws.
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
    let joint = joint("t.g", &upper.0, &lower.0);
    let found = expanded(label, &placed);
    reaches(
        label, placed, found, &joint, &upper.1, &lower.1, true, false,
    );
    // The scan's own wire, of the two joins alone, keeps a via each, which
    // the lowering refuses, as before.
    let label = "gf180mcuD 520 nm, the two joins alone";
    let case = Case {
        columns: String::new(),
        wire: "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"))".to_string(),
        ..Case::latch("gf180mcuD", 520, true, &[])
    };
    let (placed, upper, lower) = case.placed(label);
    let found = expanded(label, &placed);
    let said = a_via_each(label, placed, found, "t.g", &upper, &lower)
        .err()
        .unwrap_or_else(|| panic!("{label}: drawn, where it failed before"));
    refused_on_m1(label, &said, "0.222");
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
fn a_pinned_wire_keeps_two_vias_that_fail_where_one_would_draw() {
    // The residue of the rule for a wire that exports a pin: gf180mcuD's
    // unmarked straps 520 nm apart on the latch's wire with `pin = True`
    // keep a via each, which the lowering refuses, as before the step,
    // where the same wire without its pin draws on one via
    // (`unmarked_straps_520_nm_apart_draw_on_one_via_where_two_failed`).
    let label = "gf180mcuD 520 nm, the latch's wire pinned";
    let case = Case {
        wire: "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), pin = True)".to_string(),
        ..Case::latch("gf180mcuD", 520, true, &[])
    };
    let (placed, upper, lower) = case.placed(label);
    let found = expanded(label, &placed);
    let said = a_via_each(label, placed, found, "t.g", &upper, &lower)
        .err()
        .unwrap_or_else(|| panic!("{label}: two vias drawn"));
    refused_on_m1(label, &said, "0.222");
}

#[test]
fn a_mark_and_a_statement_that_ask_for_both_straps_keep_a_via_each() {
    // The residue of the rule for the join that keeps the via: on gf180mcuD
    // the lower strap marked, nearer the column, and a `no_end_pads` that
    // names the upper one, the wire's last stop. The mark asks for the lower
    // strap's via, the statement for the upper one's, so the pair keeps a via
    // each, as before the step, and the lowering refuses it at 610 and 640
    // nm, as before, the lower strap's matched pad facing the upper row's
    // strap metal on m1 0.19 and 0.22 um apart, under m1's space of 0.23 um.
    for (offset, gap) in [(610, "0.19"), (640, "0.22")] {
        let label =
            format!("gf180mcuD {offset} nm, the lower strap marked and the upper one named");
        let case = Case {
            wire: "wire(\"g\", c, u_g := gate(upper, \"g\"), gate(lower, \"g\"))".to_string(),
            statements: "        no_end_pads(layers = [\"m1\"], at = [u_g], why = \"a test\"),\n",
            ..Case::latch("gf180mcuD", offset, true, &["MG0"])
        };
        let (placed, upper, lower) = case.placed(&label);
        let found = expanded(&label, &placed);
        let said = a_via_each(&label, placed, found, "t.g", &upper, &lower)
            .err()
            .unwrap_or_else(|| panic!("{label}: two vias drawn"));
        refused_on_m1(&label, &said, gap);
    }
}

#[test]
fn straps_that_failed_with_two_vias_past_the_figures_draw_on_one() {
    // The pairs that failed with two vias past what two vias need, on what
    // no figure of the vias gives: on gf180mcuD one strap marked from 610 to
    // 640 nm, the marked one nearer the column, so that its matched pad
    // faces the other row's strap; on sky130A one marked at 400 and 410 nm,
    // either. Before the step, a via each, which the lowering refuses, one
    // strap's via facing the other row's strap metal on m1 under m1's space,
    // with no fill between; after it, one stack.
    let cases: [(&str, &[&str], i64, bool, &str); 8] = [
        ("gf180mcuD", &["MG1"], 610, false, "0.19"),
        ("gf180mcuD", &["MG1"], 640, false, "0.22"),
        ("gf180mcuD", &["MG0"], 610, true, "0.19"),
        ("gf180mcuD", &["MG0"], 640, true, "0.22"),
        ("sky130A", &["MG1"], 400, true, "0.125"),
        ("sky130A", &["MG1"], 410, false, "0.135"),
        ("sky130A", &["MG0"], 400, false, "0.125"),
        ("sky130A", &["MG0"], 410, true, "0.135"),
    ];
    for (pdk, critical, offset, upper_right, gap) in cases {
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
        // On gf180mcuD the marked strap keeps its via; on sky130A, whose
        // figure widens neither via's metal, the wire's last stop, the right
        // one.
        let upper_keeps = if pdk == "gf180mcuD" {
            critical == ["MG1"]
        } else {
            upper_right
        };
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
fn a_wire_of_the_two_joins_alone_keeps_a_via_each_with_its_pin_in_the_margin() {
    // The first finding: once the two are one via a wire of the two joins
    // alone has no run, which its `pin = True` exports. At 600 nm on
    // gf180mcuD, in the margin, the expansion makes what it made before, a
    // via each, and the pin is the run from one via to the other, as
    // before.
    let label = "gf180mcuD 600 nm, the two joins alone, pinned";
    let case = Case {
        columns: String::new(),
        wire: "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), pin = True)".to_string(),
        ..Case::latch("gf180mcuD", 600, true, &[])
    };
    let (placed, upper, lower) = case.placed(label);
    let found = expanded(label, &placed);
    let before = reaching::expanded_before(&placed, &lower.0, -1000).unwrap();
    assert_eq!(found.graph, before.graph, "{label}: the graph before");
    let lowered = a_via_each(label, placed, found, "t.g", &upper, &lower)
        .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    let [pin] = pins(&lowered, "g", "m2")[..] else {
        panic!("{label}: one pin of g on m2");
    };
    for via in [&upper.0, &lower.0] {
        let (x, y) = at(&lowered, &format!("t.g/{via}.via"));
        assert!(
            pin.0 < x && x < pin.2 && pin.1 < y && y < pin.3,
            "{label}: the pin {pin:?} over {via}'s via at ({x}, {y})"
        );
    }
}

#[test]
fn a_wire_that_exports_a_pin_keeps_a_via_each_and_its_pin_on_gf180mcud() {
    pinned_wires("gf180mcuD", 600);
}

#[test]
fn a_wire_that_exports_a_pin_keeps_a_via_each_and_its_pin_on_sky130a() {
    pinned_wires("sky130A", 450);
}

/// A pair in the margin on `pdk`, `offset` apart, of a wire that exports a
/// pin, by each form.
fn pinned_wires(pdk: &str, offset: i64) {
    // The second and third findings: a pin at an edge, the piece from the
    // edge to the first stop; `pin = True`, the whole run; and `pin = [a,
    // b]`, the run between two columns, each of which a parent lands on as
    // drawn. The expansion holds a run's stops across and the lowering
    // chooses its height, which one stack for two moved: at 450 nm on
    // sky130A the edge's pin from y 2100 to 2465 nm, and `pin = True` with
    // the lower strap right of the upper one down by 430 nm on gf180mcuD at
    // 600 nm and by 250 nm on sky130A at 450 nm, each clear of the
    // rectangle that it was. So a pair of the second pass on a wire that
    // exports a pin keeps a via each: by each form, each strap on the right,
    // on both PDKs, the graph is as before the step, two stacks are drawn,
    // and the exported rectangle is the same in all four coordinates.
    let columns = format!(
        "{}                d := column(\"g\", to = \"top\"),\n",
        column("g")
    );
    let forms = [
        (
            "the left edge",
            String::new(),
            "wire(\"g\", gate(upper, \"g\"), gate(lower, \"g\"), to = [\"left\"], pin = \"left\")",
        ),
        (
            "pin = True",
            column("g"),
            "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), pin = True)",
        ),
        (
            "pin = [c, d]",
            columns,
            "wire(\"g\", c, gate(upper, \"g\"), gate(lower, \"g\"), d, pin = [c, d])",
        ),
    ];
    {
        for (form, columns, wire) in &forms {
            for upper_right in [true, false] {
                let label = format!("{pdk} {offset} nm, {form}, upper right {upper_right}");
                let case = Case {
                    columns: columns.clone(),
                    wire: wire.to_string(),
                    ..Case::latch(pdk, offset, upper_right, &[])
                };
                let (placed, upper, lower) = case.placed(&format!("{label} before"));
                // The strap on the left, which moves away from the other.
                let (moved, away) = if upper_right {
                    (&lower.0, -1000)
                } else {
                    (&upper.0, -1000)
                };
                let before = reaching::expanded_before(&placed, moved, away).unwrap();
                let drawn = a_via_each(&label, placed, before.clone(), "t.g", &upper, &lower)
                    .unwrap_or_else(|said| panic!("{label}: refused before: {said}"));
                let was = pins(&drawn, "g", "m2");
                let (placed, upper, lower) = case.placed(&label);
                let found = expanded(&label, &placed);
                assert_eq!(found.graph, before.graph, "{label}: the graph before");
                let lowered = a_via_each(&label, placed, found, "t.g", &upper, &lower)
                    .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
                let pin = pins(&lowered, "g", "m2");
                assert_eq!(pin.len(), 1, "{label}: one pin of g on m2, {pin:?}");
                assert_eq!(pin, was, "{label}: the pin before and after");
                eprintln!("{label}: the pin {pin:?}, before {was:?}");
            }
        }
    }
}

#[test]
fn a_column_against_the_rows_end_stands_beyond_the_reaching_strap() {
    // The run keeps the reaching strap's stop, a junction that its turn
    // holds across, in place of an order of the turn's: a column after the
    // pair, the upper strap left of the lower one and the wire's first stop,
    // which keeps the via. The column stands between the lower strap and the
    // rows' right end, 0.09 um at the most past the strap on gf180mcuD: the
    // run's stop at the lower strap holds it beyond as the strap's via did,
    // where an order beyond the turn, as the first pass writes, would keep it
    // 0.31 um beyond, which the rows' end doesn't leave, and the lowering
    // refused it. It draws before and after, the column where it stood.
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
        let joint = joint("t.g", &upper.0, &lower.0);
        let found = expanded(&label, &placed);
        let lowered = reaches(
            &label, placed, found, &joint, &upper.1, &lower.1, true, false,
        );
        let (x, _) = at(&lowered, "c@t");
        assert_eq!(
            x, was,
            "{label}: the column's place across before and after"
        );
    }
}

#[test]
fn a_marked_strap_keeps_its_via_beside_a_neighbouring_wire_in_the_margin() {
    // The fourth finding: one strap marked, and a neighbouring wire of "nb"
    // on the same track, from MSC's strap right of the lower strap to its
    // column. At 700 nm on gf180mcuD, past the 610 nm of one marked and
    // under the 840 nm of the hand-off, the kept via, were it the unmarked
    // strap's, would take the matched enclosure, 500 nm across on m1 and
    // m2, beside the neighbour's via, which cleared that strap's own pad. So
    // the marked strap keeps its via, a matched device's as it was: the
    // upper one, left, which the stops would have reach, its run's stop at
    // the lower one a junction; or the lower one, the wire's last stop. Each
    // draws, as it drew before with a via each.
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
        let (keeping, reaching) = if critical == ["MG1"] {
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

#[test]
fn a_strap_that_a_statement_names_keeps_its_via_in_the_margin() {
    // The fifth finding: a `no_end_pads` whose `at` names the lower strap's
    // join by its label, which the stops would have reach the upper one's
    // via, the wire's last stop: it named the lower strap's own via before.
    // In the margin the lower strap keeps its via, which the statement names
    // as before, and the upper one reaches it, the run's stop there a
    // junction; on both PDKs, drawn. Named by statements of their own, the
    // two keep a via each, as before.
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
        let before = reaching::expanded_before(&placed, &lower.0, -1000).unwrap();
        assert_eq!(found.graph, before.graph, "{label}: the graph before");
        a_via_each(&label, placed, found, "t.g", &upper, &lower)
            .unwrap_or_else(|said| panic!("{label}: refused: {said}"));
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
    // half's lower strap the wire's first or last stop: each image reaches
    // as its pair does, both taken, the turns each other's images. And a
    // pair whose image isn't one, the upper strap on the axis and the lower
    // one 600 nm right of it with none at its mirror place: in the band the
    // statement refuses it (reaching_tests.rs); in the margin it keeps a
    // via each, as before, which the expansion makes by running again
    // without it, and draws; without the statement it is taken.
    let pdk = "gf180mcuD";
    let label = "gf180mcuD 600 nm, mirror_x of two halves";
    let wire = "wire(\"g\", gate(left(upper), \"g\"), gate(left(lower), \"g\"), c, \
                gate(right(upper), \"g\"), gate(right(lower), \"g\"))";
    let (devices, pairs) = halves(600);
    let text = diagram(
        "MG1 MSA | MSB MG2",
        "MG0 MSC | MSD MG3",
        &column("g"),
        &track(wire),
        "                mirror_x(columns = {c: c}),\n",
        "",
    );
    let block = reaching::block(pdk, &devices, &[], &pairs);
    let placed = reaching::placed(&tag(label), pdk, &text, &block);
    let upper = straps(&placed.rows, "upper");
    let lower = straps(&placed.rows, "lower");
    assert_eq!(left(&upper[0].1) - left(&lower[0].1), 600, "{label}");
    let left_joint = joint("t.g", &lower[0].0, &upper[0].0);
    let right_joint = joint("t.g", &lower[1].0, &upper[1].0);
    let found = expanded(label, &placed);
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
            &lower[k].1,
            &upper[k].1,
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
