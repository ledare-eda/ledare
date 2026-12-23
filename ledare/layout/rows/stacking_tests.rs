// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows placed one above the other ([`native_offsets`]), and their
//! implants and wells ([`edged`], [`wells`]), on
//! rows made for each test; the gap between diffusions that the rows'
//! heads ask ([`active_gap`]), and the words where no rows are stacked.
//! That placed rows hold the clearance of gate contacts and the implants'
//! enclosures, through the whole placement, is rows/native_test.py's.

use super::*;
use crate::fixtures::{PDKS, r, row, tech, varied, with_layer};

thread_local! {
    /// How many pairs of rows `cells_gap` has read on this thread, which
    /// a test reads around a stacking.
    pub(super) static CELLS_GAPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many pairs of rows `cells_gap` reads as `run` runs.
fn cells_gaps<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = CELLS_GAPS.with(std::cell::Cell::get);
    let found = run();
    (found, CELLS_GAPS.with(std::cell::Cell::get) - before)
}

/// A row of `kind` made for a test: its diffusion at `active`, and
/// `shapes`; its extent as far as they reach, but where `bottom` or `top`
/// says otherwise.
fn at(
    kind: &str,
    active: Rect,
    shapes: Vec<Shape>,
    bottom: Option<i64>,
    top: Option<i64>,
) -> mos::Row {
    let mut found = row(kind, active, shapes);
    found.bottom = bottom.unwrap_or(found.bottom);
    found.top = top.unwrap_or(found.top);
    found
}

/// A row of `kind` whose shapes are its diffusion's alone, made for a
/// test.
fn bare(kind: &str, active: Rect) -> mos::Row {
    row(kind, active, Vec::new())
}

fn stacked(rows: &[mos::Row]) -> Vec<Stacked> {
    rows.iter().cloned().map(Stacked::Row).collect()
}

/// The offsets that [`native_offsets`] gives `built`, with no gap asked
/// for between them.
fn stack(tech: &Tech, built: &[mos::Row]) -> Vec<i64> {
    let gaps = vec![0; built.len() - 1];
    native_offsets(tech, LeastRows::default(), &stacked(built), &gaps).unwrap()
}

/// Contacts inside one head's poly, in the given order.
fn head(contacts: &[Rect]) -> Vec<Shape> {
    let poly = Rect::bounding(contacts.iter().copied())
        .unwrap()
        .grown(50, 50)
        .unwrap();
    let mut shapes = vec![Shape::new("poly", poly, "")];
    shapes.extend(contacts.iter().map(|&c| Shape::new("contact", c, "")));
    shapes
}

/// How far row i's diffusion is above row i - 1's, once placed.
fn diffusion_gap(built: &[mos::Row], offsets: &[i64], i: usize) -> i64 {
    let (below, above) = (&built[i - 1], &built[i]);
    offsets[i] + above.active.y0 - offsets[i - 1] - below.active.y1
}

fn enclosure(tech: &Tech, layer: &str, other: &str) -> i64 {
    tech.enclosure(layer, other).unwrap().sides
}

/// An NMOS row whose diffusion is 1 um tall, with poly `past` it above,
/// and `below` it below (as far as above unless given).
fn gates(past: i64, below: Option<i64>) -> mos::Row {
    let below = below.unwrap_or(past);
    let poly = Shape::new("poly", r(-100, -below, 100, 1000 + past), "");
    row("nmos", r(-500, 0, 500, 1000), vec![poly])
}

/// How far the "nplus" implant of `gates(past)` must reach past its
/// diffusion, for each `past`. On GF180MCU, the other implant keeps off a
/// gate's poly for 0.32 um from the diffusion (NP.12, PP.12): the implant
/// reaches as far along the poly as that, or if the poly ends nearer, a
/// grid step past its end, to keep the other implant clear of it; always
/// at least as far as it encloses the diffusion. SKY130 has no such rule.
fn reaches(tech: &Tech) -> [(i64, i64); 3] {
    let rule = tech.pdk().layout.mos.implant_gate_poly_nm;
    let enclosure = enclosure(tech, "nplus", "diff");
    if rule == 0 {
        return [(100, enclosure), (300, enclosure), (500, enclosure)];
    }
    // On GF180MCU, 100 nm of poly is within the enclosure, 300 nm within
    // the rule, and 500 nm past it.
    [(100, enclosure), (300, 300 + tech.grid()), (500, rule)]
}

fn reach(tech: &Tech, past: i64) -> i64 {
    reaches(tech)
        .iter()
        .find(|(p, _)| *p == past)
        .expect("a reach of the poly")
        .1
}

/// Two wells' rows, each a PMOS row and its tap, apart, and an NMOS row
/// between them, wider than both.
fn two_wells() -> Vec<mos::Row> {
    vec![
        bare("ntap", r(-4000, 0, 1000, 300)),
        bare("pmos", r(-1000, 1000, 1000, 2000)),
        bare("ptap", r(0, 3000, 1000, 3300)),
        bare("nmos", r(-3000, 4000, 2000, 5000)),
        bare("pmos", r(-500, 6000, 500, 7000)),
        bare("ntap", r(0, 8000, 1000, 8300)),
    ]
}

/// sky130A with p+ implant kept `clearance` nm off poly contacts, or none
/// where 0.
fn cleared(clearance: i64) -> Tech {
    varied("sky130A", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .mos
            .get_or_insert_default()
            .poly_contact_to_pplus_nm = clearance;
    })
}

/// The implants and wells over `placed`, with no ring.
fn drawn(tech: &Tech, placed: &[mos::Row]) -> Result<Vec<Shape>> {
    Ok(edged(tech, &stacked(placed), &[], &[])?
        .into_iter()
        .map(|(shape, _)| shape)
        .collect())
}

/// The rectangles of `shapes` on `layer`, in their order.
fn on(shapes: &[Shape], layer: &str) -> Vec<Rect> {
    shapes
        .iter()
        .filter(|s| s.layer == layer)
        .map(|s| s.rect)
        .collect()
}

#[test]
fn gate_contacts_keep_clear_of_a_neighbouring_rows_pplus() {
    // A head facing another row keeps its contacts clear of the other
    // row's enclosed diffusion, whether both implants are p+ or not, and
    // whether the head faces up or down. P-diffusion has no contact-tap
    // spacing rule; at 160 nm, the clearance and enclosure together exceed
    // that rule at taps too.
    for clearance in [110, 160] {
        let tech = cleared(clearance);
        for kind in ["nmos", "pmos"] {
            for other in ["ptap", "pmos"] {
                for up in [false, true] {
                    let contact = if up {
                        r(-85, 2000, 85, 2170)
                    } else {
                        r(-85, -1170, 85, -1000)
                    };
                    let active = r(-500, 0, 500, 1000);
                    let heads = row(kind, active, head(&[contact]));
                    let layer = if other == "ptap" { "tap" } else { "diff" };
                    let neighbour = row(other, active, vec![Shape::new(layer, active, "")]);
                    let built = if up {
                        vec![heads, neighbour]
                    } else {
                        vec![neighbour, heads]
                    };
                    let offsets = stack(&tech, &built);
                    assert_eq!(
                        diffusion_gap(&built, &offsets, 1),
                        1170 + clearance + enclosure(&tech, "pplus", layer),
                        "{clearance} {kind} {other} {up}"
                    );
                }
            }
        }
    }
}

#[test]
fn gate_contacts_need_no_extra_space_from_nplus() {
    // Only p+ implant keeps off poly contacts: an n+ neighbour's diffusion
    // needs the same gap with and without the rule.
    let tech = tech("sky130A");
    let without = cleared(0);
    let active = r(-500, 0, 500, 1000);
    for kind in ["nmos", "pmos"] {
        for other in ["nmos", "ntap"] {
            for up in [false, true] {
                let contact = if up {
                    r(-85, 2000, 85, 2170)
                } else {
                    r(-85, -1170, 85, -1000)
                };
                let heads = row(kind, active, head(&[contact]));
                let neighbour = bare(other, active);
                let (a, b) = if up {
                    (&heads, &neighbour)
                } else {
                    (&neighbour, &heads)
                };
                assert_eq!(
                    active_gap(&tech, a, b),
                    active_gap(&without, a, b),
                    "{kind} {other} {up}"
                );
            }
        }
    }
}

#[test]
fn poly_contacts_overlap_poly_whatever_the_active_bounds() {
    // A contact without poly is ignored even outside the active bounds;
    // one on poly is selected even within those bounds.
    let on_poly = r(-85, 600, 85, 770);
    let mut shapes = head(&[on_poly]);
    shapes.extend([
        Shape::new("contact", r(-85, 2000, 85, 2170), ""),
        Shape::new("contact", r(135, 600, 305, 770), ""),
        Shape::new("mcon", on_poly, ""),
    ]);
    let found = row("nmos", r(-500, 0, 500, 1000), shapes);
    assert_eq!(poly_contacts(&found), [on_poly]);
}

#[test]
fn rows_are_on_the_grid_no_nearer_than_they_may_be() {
    // A row whose extent ends off the grid, with a gap asked for above it:
    // the row above is on the grid, rounded away from it.
    for name in PDKS {
        let tech = tech(name);
        // A gap that the rules between the rows ask for less than.
        let asked = 1000;
        let active = r(-500, 0, 500, 1000);
        let below = at("nmos", active, Vec::new(), None, Some(1203));
        let above = at("nmos", active, Vec::new(), Some(-400), None);
        let built = [below, above];
        let offsets =
            native_offsets(&tech, LeastRows::default(), &stacked(&built), &[asked]).unwrap();
        assert_eq!(offsets[1] % tech.grid(), 0, "{name}");
        let gap = offsets[1] + built[1].bottom - built[0].top;
        assert!(gap >= asked, "{name}");
        assert!(gap < asked + tech.grid(), "{name}");
    }
}

#[test]
fn a_gap_or_a_row_that_would_move_rows_beyond_the_reach_is_refused() {
    let words = |what: &str, value: i128| {
        Error::Rows(format!(
            "{what} would stand {value} nm from the origin, beyond the {REACH} nm that the \
             placement moves a row or a frame: a gap, a rail or the rows ask for more than any \
             layout reaches"
        ))
    };
    for name in PDKS {
        let tech = tech(name);
        let active = r(-500, 0, 500, 1000);
        let built = stacked(&[bare("ptap", active), bare("ptap", active)]);
        // A gap that would pass 64 bits in its sum, as a script may state:
        // refused, where the crate's overflow checks panicked.
        let found = native_offsets(&tech, LeastRows::default(), &built, &[i64::MAX]);
        let Err(Error::Rows(refused)) = &found else {
            panic!("{name}: a gap of i64::MAX is refused, not {found:?}");
        };
        assert!(
            refused.starts_with("a row would stand "),
            "{name}: {refused}"
        );
        // Within the reach a row stands; past it, it is refused.
        assert!(native_offsets(&tech, LeastRows::default(), &built, &[REACH / 2]).is_ok());
        assert!(native_offsets(&tech, LeastRows::default(), &built, &[REACH]).is_err());
        // A row whose own top passes the reach, as a rail stated too tall.
        let tall = at("ptap", active, Vec::new(), None, Some(REACH + 1));
        assert_eq!(
            native_offsets(&tech, LeastRows::default(), &stacked(&[tall]), &[]),
            Err(words("a row's top", i128::from(REACH) + 1)),
            "{name}"
        );
    }
}

#[test]
fn rows_keep_the_space_of_a_layer_wherever_their_shapes_are_across() {
    // The highest "m1" of the row below is far left of the lowest of the
    // row above, which are neither row's first: they keep the drawn space
    // of "m1" all the same (`Tech::drawn_space`), and no more.
    for name in PDKS {
        let tech = tech(name);
        let active = r(-500, 0, 500, 300);
        let below = row(
            "nmos",
            active,
            vec![
                Shape::new("m1", r(0, 200, 200, 600), ""),
                Shape::new("m1", r(-3000, 300, -2800, 1000), ""),
            ],
        );
        let above = row(
            "nmos",
            active,
            vec![
                Shape::new("m1", r(0, 400, 200, 900), ""),
                Shape::new("m1", r(3000, 50, 3200, 500), ""),
            ],
        );
        let offsets = stack(&tech, &[below, above]);
        assert_eq!(
            offsets[1] + 50 - 1000,
            tech.drawn_space("m1", None, LeastRows::default()).unwrap(),
            "{name}"
        );
    }
}

#[test]
fn rows_keep_the_rules_between_layers_either_way_round() {
    // A rule between two layers holds whichever is in the row below, at its
    // drawn space (`Tech::drawn_space`), though the PDK gives it one way
    // round; shapes of a cut layer keep the cut's space; layers with no
    // rule between them may meet.
    for name in PDKS {
        let tech = tech(name);
        let poly_diff = tech
            .drawn_space("poly", Some("diff"), LeastRows::default())
            .unwrap();
        let cases = [
            ("poly", "diff", poly_diff),
            ("diff", "poly", poly_diff),
            ("contact", "contact", tech.cut("contact").unwrap().space_nm),
            ("m1", "poly", 0),
        ];
        for (low, high, space) in cases {
            let active = r(-500, 0, 500, 300);
            let below = row(
                "nmos",
                active,
                vec![Shape::new(low, r(-100, 300, 100, 500), "")],
            );
            let above = row(
                "nmos",
                active,
                vec![Shape::new(high, r(-100, -200, 100, 0), "")],
            );
            let offsets = stack(&tech, &[below, above]);
            assert_eq!(offsets[1] - 200 - 500, space, "{name} {low} {high}");
        }
    }
}

#[test]
fn diffusion_of_other_implants_or_wells_keeps_apart_for_both() {
    // Rows of different implants keep their diffusion apart by both
    // implants' enclosures of it, and rows in a well and out of one by the
    // well's enclosure of the diffusion in it and its space from the
    // diffusion outside, whichever needs more (the implants on GF180MCU's
    // taps, the well on SKY130's); rows of one implant in one well, or
    // both outside wells, may meet.
    for name in PDKS {
        let tech = tech(name);
        // The implants' and the well's enclosures of diffusion and taps,
        // and the well's space from them.
        let e = |layer: &str, a: &str| enclosure(&tech, layer, a);
        let space = |a: &str| tech.space("nwell", Some(a)).unwrap();
        let cases = [
            ("nmos", "nmos", 0),
            ("pmos", "pmos", 0),
            ("nmos", "ptap", e("nplus", "diff") + e("pplus", "tap")),
            ("ptap", "nmos", e("pplus", "tap") + e("nplus", "diff")),
            ("pmos", "ntap", e("pplus", "diff") + e("nplus", "tap")),
            ("ptap", "pmos", e("nwell", "diff") + space("tap")),
            ("pmos", "ptap", e("nwell", "diff") + space("tap")),
            ("nmos", "ntap", e("nwell", "tap") + space("diff")),
            (
                "nmos",
                "pmos",
                (e("nplus", "diff") + e("pplus", "diff")).max(e("nwell", "diff") + space("diff")),
            ),
            (
                "ntap",
                "ptap",
                (e("nplus", "tap") + e("pplus", "tap")).max(e("nwell", "tap") + space("tap")),
            ),
        ];
        for (low, high, gap) in cases {
            let built = [
                bare(low, r(-500, 0, 500, 1000)),
                bare(high, r(-500, 0, 500, 1000)),
            ];
            let offsets = stack(&tech, &built);
            assert_eq!(
                diffusion_gap(&built, &offsets, 1),
                gap,
                "{name} {low} {high}"
            );
        }
    }
}

#[test]
fn rows_keep_their_implants_reach_along_the_gates_poly() {
    // A transistor row's implant reaches along its gates' poly (see
    // `reaches`) above and below its diffusion, and a tap row's other
    // implant keeps clear of it. The transistor row's extent is its
    // diffusion's, so that only the implants keep the rows apart.
    for name in PDKS {
        let tech = tech(name);
        for (past, reach) in reaches(&tech) {
            let mut gates = gates(past, None);
            (gates.bottom, gates.top) = (0, 1000);
            let taps = bare("ptap", r(-500, 0, 500, 300));
            for built in [[gates.clone(), taps.clone()], [taps.clone(), gates.clone()]] {
                let offsets = stack(&tech, &built);
                assert_eq!(
                    diffusion_gap(&built, &offsets, 1),
                    reach + enclosure(&tech, "pplus", "tap"),
                    "{name} {past}"
                );
            }
        }
    }
}

#[test]
fn a_tap_row_keeps_clear_of_the_implants_reach_on_its_side() {
    // A transistor row whose poly reaches 500 nm past its diffusion above
    // it and 100 nm below: a tap row above it keeps clear of how far its
    // implant reaches above, and one below it, of how far it reaches below
    // (on GF180MCU, the rule and the enclosure).
    for name in PDKS {
        let tech = tech(name);
        let mut gates = gates(500, Some(100));
        (gates.bottom, gates.top) = (0, 1000);
        let taps = bare("ptap", r(-500, 0, 500, 300));
        let tap = enclosure(&tech, "pplus", "tap");
        for (built, gap) in [
            ([gates.clone(), taps.clone()], reach(&tech, 500) + tap),
            ([taps.clone(), gates.clone()], reach(&tech, 100) + tap),
        ] {
            let offsets = stack(&tech, &built);
            assert_eq!(diffusion_gap(&built, &offsets, 1), gap, "{name}");
        }
    }
}

#[test]
fn a_new_well_keeps_the_space_of_wells_from_the_last_one_below() {
    // Between thin NMOS rows, each PMOS row's well keeps the space of wells
    // from the last well below it, though they could be on one net; a well
    // far enough above the last needs nothing more, and a row in the well
    // of the row below starts no new well.
    for name in PDKS {
        let tech = tech(name);
        let reach = enclosure(&tech, "nwell", "diff");
        let wells = tech.space("nwell", None).unwrap();
        let thin = bare("nmos", r(-500, 0, 500, 300));
        let pmos = bare("pmos", r(-500, 0, 500, 1000));
        let built = [
            pmos.clone(),
            thin.clone(),
            pmos.clone(),
            thin.clone(),
            pmos.clone(),
        ];
        let offsets = stack(&tech, &built);
        let spans: Vec<(i64, i64)> = [0, 2, 4]
            .iter()
            .map(|&i| (offsets[i] - reach, offsets[i] + 1000 + reach))
            .collect();
        for pair in spans.windows(2) {
            assert_eq!(pair[1].0 - pair[0].1, wells, "{name}");
        }
        // A tall NMOS row is enough: the PMOS row above it is as near as
        // their implants and the well's edge allow.
        let tall = bare("nmos", r(-500, 0, 500, 3000));
        let built = [pmos.clone(), tall, pmos.clone()];
        let offsets = stack(&tech, &built);
        let plain = stack(&tech, &built[1..]);
        assert_eq!(
            diffusion_gap(&built, &offsets, 2),
            diffusion_gap(&built[1..], &plain, 1),
            "{name}"
        );
        // The well tap starts a well; the PMOS row above it is in it.
        let ntap = bare("ntap", r(-500, 0, 500, 300));
        let built = [pmos.clone(), thin, ntap, pmos];
        let offsets = stack(&tech, &built);
        assert_eq!(
            offsets[2] - enclosure(&tech, "nwell", "tap") - (1000 + reach),
            wells,
            "{name}"
        );
        assert_eq!(
            diffusion_gap(&built, &offsets, 3),
            enclosure(&tech, "nplus", "tap") + enclosure(&tech, "pplus", "diff"),
            "{name}"
        );
    }
}

#[test]
fn no_rows_need_a_gap_none_has() {
    // Python's `(0,) * (len(built) - 1)` for no rows is no gap, which
    // native_offsets refuses.
    let tech = tech("sky130A");
    let refused = Error::value("one gap is required between each pair of native rows");
    assert_eq!(
        least_apart(&tech, LeastRows::default(), &[], &[], &[], &[], &[]),
        Err(refused.clone())
    );
    assert_eq!(
        native_offsets(&tech, LeastRows::default(), &[], &[]),
        Err(refused)
    );
    let one = [Stacked::Row(bare("nmos", r(0, 0, 1000, 1000)))];
    assert_eq!(
        least_apart(&tech, LeastRows::default(), &one, &[0], &[], &[], &[]),
        Ok((Vec::new(), Vec::new()))
    );
}

#[test]
fn clearance_that_leaves_a_cut_below_implant_space_is_refused() {
    // 170 nm contacts and 100 nm clearances leave 370 nm, below p+
    // implant's 380 nm space; 105 nm clearances just meet it.
    let placed = [row(
        "pmos",
        r(-1000, 0, 1000, 1000),
        head(&[r(-85, -405, 85, -235)]),
    )];
    assert_eq!(
        drawn(&cleared(100), &placed),
        Err(Error::tech(
            "sky130A's poly_contact_to_pplus_nm of 100 nm leaves a cut 370 nm tall, below p+ \
             implant's 380 nm space"
        ))
    );
    assert!(!drawn(&cleared(105), &placed).unwrap().is_empty());
}

#[test]
fn cutting_must_leave_each_rows_required_enclosure() {
    // A cut that leaves no margin, too little, or no band containing the
    // diffusion is a placement error, on either side of a row.
    let tech = tech("sky130A");
    for margin in [-10, 0, 120, 125] {
        for up in [false, true] {
            let contact = if up {
                r(-85, 1110 + margin, 85, 1280 + margin)
            } else {
                r(-85, -280 - margin, 85, -110 - margin)
            };
            let placed = [row("pmos", r(-1000, 0, 1000, 1000), head(&[contact]))];
            let found = drawn(&tech, &placed);
            if margin < 125 {
                assert_eq!(
                    found,
                    Err(Error::Assertion(format!(
                        "p+ implant does not enclose pmos diffusion {} by 125 nm",
                        placed[0].active
                    ))),
                    "{margin} {up}"
                );
            } else {
                assert!(!found.unwrap().is_empty(), "{margin} {up}");
            }
        }
    }
}

#[test]
fn facing_heads_leave_no_implant_in_a_diffusionless_sliver() {
    // Two PMOS rows' heads face into one p+ run. A 260 nm sliver between
    // their clearances has no diffusion and must be dropped.
    let placed = [
        row(
            "pmos",
            r(-1000, 0, 1000, 1000),
            head(&[r(-85, 1400, 85, 1570)]),
        ),
        row(
            "pmos",
            r(-1000, 3000, 1000, 4000),
            head(&[r(-85, 2050, 85, 2220)]),
        ),
    ];
    let shapes = drawn(&tech("sky130A"), &placed).unwrap();
    assert_eq!(
        on(&shapes, "pplus"),
        [r(-1125, -125, 1125, 1290), r(-1125, 2330, 1125, 4125)]
    );
}

#[test]
fn two_contact_rows_are_cut_in_geometric_order() {
    // A head has two rows of contacts, listed highest first. Their
    // overlapping clearances make one 730 nm gap between p+ bands.
    let placed = [
        row(
            "pmos",
            r(-1000, 0, 1000, 1000),
            head(&[r(-85, 1740, 85, 1910), r(-85, 1400, 85, 1570)]),
        ),
        bare("pmos", r(-1000, 3000, 1000, 4000)),
    ];
    let shapes = drawn(&tech("sky130A"), &placed).unwrap();
    assert_eq!(
        on(&shapes, "pplus"),
        [r(-1125, -125, 1125, 1290), r(-1125, 2020, 1125, 4125)]
    );
}

#[test]
fn pplus_bands_keep_clear_of_own_and_neighbouring_gate_contacts() {
    // A p+ run of taps and two PMOS rows has heads within it and NMOS heads
    // reaching into it at both ends. No band without diffusion survives,
    // even where a head leaves a narrow scrap.
    let placed = [
        row(
            "nmos",
            r(-1000, 0, 1000, 1000),
            head(&[r(-85, 1400, 85, 1570)]),
        ),
        bare("ptap", r(-1000, 2000, 1000, 2300)),
        row(
            "pmos",
            r(-1000, 4000, 1000, 5000),
            head(&[r(-85, 3595, 85, 3765)]),
        ),
        row(
            "pmos",
            r(-1000, 7000, 1000, 8000),
            head(&[r(-85, 6595, 85, 6765)]),
        ),
        row(
            "nmos",
            r(-1000, 10000, 1000, 11000),
            head(&[r(-85, 8500, 85, 8670)]),
        ),
    ];
    let tech = tech("sky130A");
    let bands = on(&drawn(&tech, &placed).unwrap(), "pplus");
    assert_eq!(
        bands,
        [
            r(-1125, 1680, 1125, 3485),
            r(-1125, 3875, 1125, 6485),
            r(-1125, 6875, 1125, 8390),
        ]
    );
    for row in &placed[1..4] {
        let grown = row.active.grown(125, 125).unwrap();
        assert!(bands.iter().any(|b| b.contains(&grown)));
    }
    for pair in bands.windows(2) {
        assert!(pair[1].y0 - pair[0].y1 >= tech.space("pplus", None).unwrap());
    }
    // A descriptor without the rule keeps the original rectangle.
    assert_eq!(
        on(&drawn(&cleared(0), &placed).unwrap(), "pplus"),
        [r(-1125, 1500, 1125, 9000)]
    );
}

#[test]
fn a_run_of_rows_of_one_implant_is_under_one_implant() {
    // Two NMOS rows of different widths, outside wells: one "nplus" shape
    // over both, past the diffusion of either by its enclosure, and no
    // well.
    for name in PDKS {
        let tech = tech(name);
        let placed = [
            bare("nmos", r(-1000, 0, 1000, 1000)),
            bare("nmos", r(-2000, 2000, 500, 3000)),
        ];
        let e = enclosure(&tech, "nplus", "diff");
        assert_eq!(
            drawn(&tech, &placed).unwrap(),
            [Shape::new(
                "nplus",
                r(-2000, 0, 1000, 3000).grown(e, e).unwrap(),
                ""
            )],
            "{name}"
        );
    }
}

#[test]
fn a_runs_implant_reaches_across_as_far_as_any_of_its_rows_needs() {
    // A well tap below an NMOS row, and a substrate tap below a PMOS row:
    // each implant reaches across all the rows' diffusion, past it by the
    // larger of its enclosures of the run's taps and transistors (on
    // GF180MCU, the transistors', though the taps are first).
    for name in PDKS {
        let tech = tech(name);
        let placed = [
            bare("ntap", r(0, 0, 1000, 300)),
            bare("nmos", r(-2000, 1000, 1000, 2000)),
            bare("ptap", r(0, 3000, 1000, 3300)),
            bare("pmos", r(-1000, 4000, 1500, 5000)),
        ];
        let shapes = drawn(&tech, &placed).unwrap();
        for layer in ["nplus", "pplus"] {
            let e = enclosure(&tech, layer, "tap").max(enclosure(&tech, layer, "diff"));
            let [implant] = on(&shapes, layer)[..] else {
                panic!("{name}: one {layer} shape");
            };
            assert_eq!(
                (implant.x0, implant.x1),
                (-2000 - e, 1500 + e),
                "{name} {layer}"
            );
        }
    }
}

#[test]
fn a_transistor_rows_implant_reaches_along_its_gates_poly() {
    // A row alone: its implant reaches past its diffusion as far as
    // `reaches` says, above and below, and across it by its enclosure.
    for name in PDKS {
        let tech = tech(name);
        let e = enclosure(&tech, "nplus", "diff");
        for (past, reach) in reaches(&tech) {
            let gates = gates(past, None);
            let a = gates.active;
            assert_eq!(
                drawn(&tech, &[gates]).unwrap(),
                [Shape::new(
                    "nplus",
                    r(a.x0 - e, a.y0 - reach, a.x1 + e, a.y1 + reach),
                    ""
                )],
                "{name} {past}"
            );
        }
    }
}

#[test]
fn the_implants_of_neighbouring_runs_meet_halfway() {
    // NMOS rows below and above two rows of substrate taps: three implants,
    // each across all the rows' diffusion and past it by its own
    // enclosure, the taps' meeting the transistors' halfway between the
    // edges each must reach. (The rows are where those are on the grid.)
    for name in PDKS {
        let tech = tech(name);
        let placed = [
            bare("nmos", r(-1000, 0, 1000, 1000)),
            bare("ptap", r(0, 2000, 1000, 2300)),
            bare("ptap", r(0, 2600, 1000, 2900)),
            bare("nmos", r(-2000, 4000, 500, 5000)),
        ];
        let n = enclosure(&tech, "nplus", "diff");
        let p = enclosure(&tech, "pplus", "tap");
        let low = (1000 + n + 2000 - p).div_euclid(2);
        let high = (2900 + p + 4000 - n).div_euclid(2);
        assert_eq!((low % tech.grid(), high % tech.grid()), (0, 0), "{name}");
        assert_eq!(
            drawn(&tech, &placed).unwrap(),
            [
                Shape::new("nplus", r(-2000 - n, -n, 1000 + n, low), ""),
                Shape::new("pplus", r(-2000 - p, low, 1000 + p, high), ""),
                Shape::new("nplus", r(-2000 - n, high, 1000 + n, 5000 + n), ""),
            ],
            "{name}"
        );
    }
}

/// A gap between a substrate tap row 300 nm tall and an NMOS row that
/// leaves their implants' edges an odd number of grid steps apart, so that
/// halfway between them is half a step off the grid.
fn half_step_gap(tech: &Tech) -> i64 {
    let (n, p) = (
        enclosure(tech, "nplus", "diff"),
        enclosure(tech, "pplus", "tap"),
    );
    let steps = |gap: i64| (300 + p + 300 + gap - n) / tech.grid();
    let gap = n + p + 100;
    if steps(gap) % 2 == 0 {
        gap + tech.grid()
    } else {
        gap
    }
}

/// That every implant of `shapes` has its reflection about `twice_axis / 2`
/// among them.
fn assert_implants_mirrored(shapes: &[Shape], twice_axis: i64, what: &str) {
    let implants: Vec<(&str, Rect)> = shapes
        .iter()
        .filter(|s| matches!(s.layer.as_str(), "nplus" | "pplus"))
        .map(|s| (s.layer.as_str(), s.rect))
        .collect();
    assert!(!implants.is_empty(), "{what}");
    for &(layer, rect) in &implants {
        let image = r(rect.x0, twice_axis - rect.y1, rect.x1, twice_axis - rect.y0);
        assert!(
            implants.contains(&(layer, image)),
            "{what}: {layer} {rect} has no image {image} in {implants:?}"
        );
    }
}

#[test]
fn the_nplus_implant_takes_a_half_step_seam() {
    // Halfway between a tap row's p+ and an NMOS row's n+ is half a grid
    // step off: the seam rounds toward the p+, below or above.
    for name in PDKS {
        let tech = tech(name);
        let (n, p, gap) = (
            enclosure(&tech, "nplus", "diff"),
            enclosure(&tech, "pplus", "tap"),
            half_step_gap(&tech),
        );
        let grid = tech.grid();
        // Twice halfway, an odd number of grid steps.
        let twice = 300 + p + 300 + gap - n;
        assert_ne!(twice / grid % 2, 0, "{name}");
        let above = drawn(
            &tech,
            &[
                bare("ptap", r(-1000, 0, 1000, 300)),
                bare("nmos", r(-1000, 300 + gap, 1000, 1300 + gap)),
            ],
        )
        .unwrap();
        assert_eq!(on(&above, "nplus")[0].y0, (twice - grid) / 2, "{name}");
        let below = drawn(
            &tech,
            &[
                bare("nmos", r(-1000, 0, 1000, 1000)),
                bare("ptap", r(-1000, 1000 + gap, 1000, 1300 + gap)),
            ],
        )
        .unwrap();
        let twice = 1000 + n + 1000 + gap - p;
        assert_eq!(on(&below, "nplus")[0].y1, (twice + grid) / 2, "{name}");
    }
}

#[test]
fn a_stack_that_is_its_own_image_top_to_bottom_has_implants_that_are_too() {
    for name in PDKS {
        let tech = tech(name);
        let gap = half_step_gap(&tech);

        // Four rows, about an axis on the grid.
        let n0 = 300 + gap;
        let n1 = n0 + 1600;
        let t1 = n1 + 1000 + gap;
        let four = [
            bare("ptap", r(-1000, 0, 1000, 300)),
            bare("nmos", r(-1000, n0, 1000, n0 + 1000)),
            bare("nmos", r(-1000, n1, 1000, n1 + 1000)),
            bare("ptap", r(-1000, t1, 1000, t1 + 300)),
        ];
        assert_implants_mirrored(&drawn(&tech, &four).unwrap(), t1 + 300, name);

        // Three rows, about an axis half a step off the grid.
        let tall = 300 + tech.grid();
        let t0 = 1000 + gap;
        let n2 = t0 + tall + gap;
        let three = [
            bare("nmos", r(-1000, 0, 1000, 1000)),
            bare("ptap", r(-1000, t0, 1000, t0 + tall)),
            bare("nmos", r(-1000, n2, 1000, n2 + 1000)),
        ];
        assert_ne!((n2 + 1000) / tech.grid() % 2, 0, "{name}");
        assert_implants_mirrored(&drawn(&tech, &three).unwrap(), n2 + 1000, name);

        // Split by a passive row in the middle, whose two segments' seams
        // are each other's images.
        let mid = n0 + 1500;
        let n3 = mid + 1500;
        let t3 = n3 + 1000 + gap;
        let passive = Drawing {
            shapes: vec![Shape::new("m2", r(-1000, mid, 1000, mid + 1000), "")],
            terminals: Vec::new(),
            turnable: false,
            clearance: 0,
            sized: Vec::new(),
            units: Vec::new(),
        };
        let split = vec![
            Stacked::Row(bare("ptap", r(-1000, 0, 1000, 300))),
            Stacked::Row(bare("nmos", r(-1000, n0, 1000, n0 + 1000))),
            Stacked::Drawing(passive),
            Stacked::Row(bare("nmos", r(-1000, n3, 1000, n3 + 1000))),
            Stacked::Row(bare("ptap", r(-1000, t3, 1000, t3 + 300))),
        ];
        let shapes: Vec<Shape> = edged(&tech, &split, &[], &[])
            .unwrap()
            .into_iter()
            .map(|(shape, _)| shape)
            .collect();
        assert_implants_mirrored(&shapes, t3 + 300, name);
    }
}

#[test]
fn a_well_covers_each_run_of_rows_in_one_from_edge_to_edge() {
    // Two wells, each a PMOS row and its tap, apart: an "nwell" over each,
    // from its first row's diffusion to its last's, past each by its
    // enclosure, and across all the rows' diffusion, from the bottom row's
    // left edge to the right edge of an NMOS row outside the wells, past
    // it by the most any row in a well needs.
    for name in PDKS {
        let tech = tech(name);
        let diff = enclosure(&tech, "nwell", "diff");
        let tap = enclosure(&tech, "nwell", "tap");
        let reach = diff.max(tap);
        let shapes = drawn(&tech, &two_wells()).unwrap();
        let wells: Vec<&Shape> = shapes.iter().filter(|s| s.layer == "nwell").collect();
        assert_eq!(
            wells,
            [
                &Shape::new(
                    "nwell",
                    r(-4000 - reach, -tap, 2000 + reach, 2000 + diff),
                    ""
                ),
                &Shape::new(
                    "nwell",
                    r(-4000 - reach, 6000 - diff, 2000 + reach, 8300 + tap),
                    ""
                ),
            ],
            "{name}"
        );
    }
}

#[test]
fn the_wells_alone_are_those_drawn_with_the_implants() {
    // The wells that `wells` draws without the implants, each with its
    // edges, are those that `edged` draws with them: of two wells' rows and
    // an NMOS row between them.
    for name in PDKS {
        let tech = tech(name);
        let placed = stacked(&two_wells());
        let edged = edged(&tech, &placed, &[], &[]).unwrap();
        let wells = wells(&tech, &placed).unwrap();
        assert_eq!(wells.len(), 2, "{name}");
        let drawn: Vec<Edged> = edged
            .into_iter()
            .filter(|(s, _)| s.layer == "nwell")
            .collect();
        assert_eq!(wells, drawn, "{name}");
    }
}

// The columns' taps, left and right, each 300 nm wide, of a ring 6 um wide
// from 0 to 4.3 um (`ring`) and of a ring around it 10 um wide from -2 um
// to 6.3 um (`around`).
const INNER: (Rect, Rect) = (
    Rect {
        x0: -3000,
        y0: 0,
        x1: -2700,
        y1: 4300,
    },
    Rect {
        x0: 2700,
        y0: 0,
        x1: 3000,
        y1: 4300,
    },
);
const OUTER: (Rect, Rect) = (
    Rect {
        x0: -5000,
        y0: -2000,
        x1: -4700,
        y1: 6300,
    },
    Rect {
        x0: 4700,
        y0: -2000,
        x1: 5000,
        y1: 6300,
    },
);

/// A ring of `kind`'s taps 6 um wide around a row of `inside`.
fn ring(kind: &str, inside: &str) -> Vec<mos::Row> {
    vec![
        bare(kind, r(-3000, 0, 3000, 300)),
        bare(inside, r(-1000, 1500, 1000, 2500)),
        bare(kind, r(-3000, 4000, 3000, 4300)),
    ]
}

/// `ring`'s rows in a ring of `kind`'s taps 10 um wide around it.
fn around(kind: &str, ring: Vec<mos::Row>) -> Vec<mos::Row> {
    let mut rows = vec![bare(kind, r(-5000, -2000, 5000, -1700))];
    rows.extend(ring);
    rows.push(bare(kind, r(-5000, 6000, 5000, 6300)));
    rows
}

/// A shape with its bottom and top edges, each edge's row the row that it
/// names, by its data, as stacking.py's `Edge` held it.
type Resolved = (Shape, ((mos::Row, i64), (mos::Row, i64)));

/// `edged`'s shapes of `placed` with these rings, each edge's row given
/// as the row that sets it.
fn resolved(
    tech: &Tech,
    placed: &[mos::Row],
    columns: &[RingColumns],
    seconds: &[Second],
) -> Vec<Resolved> {
    let setter = |edge: Edge| -> (mos::Row, i64) {
        let row = match edge.row {
            Setter::Placed(i) => &placed[i],
            Setter::Column(k, 0) => &columns[k].rows.0,
            Setter::Column(k, _) => &columns[k].rows.1,
            Setter::Second(k, 0) => &seconds[k].taps.0,
            Setter::Second(k, _) => &seconds[k].taps.1,
        };
        (row.clone(), edge.y)
    };
    edged(tech, &stacked(placed), columns, seconds)
        .unwrap()
        .into_iter()
        .map(|(s, (low, high))| (s, (setter(low), setter(high))))
        .collect()
}

/// The n-wells of `resolved`.
fn nwells(found: Vec<Resolved>) -> Vec<Resolved> {
    found
        .into_iter()
        .filter(|(s, _)| s.layer == "nwell")
        .collect()
}

fn edge(row: &mos::Row, y: i64) -> (mos::Row, i64) {
    (row.clone(), y)
}

/// The tap distance's drawing of `placed` (`taps::drawing`) reads `wells`,
/// the n-wells of `edged` with no ring.
fn assert_drawn_alone(tech: &Tech, placed: &[mos::Row], wells: &[Rect]) {
    let found = crate::taps::drawing(tech, &stacked(placed)).unwrap().wells;
    assert_eq!(found, wells);
    assert_eq!(found, on(&drawn(tech, placed).unwrap(), "nwell"));
}

// `edged` draws its wells from `wells`, then the rings': each well and
// each edge's row is written here from the rules, and the tap distance's
// drawing (`taps::drawing`), which reads no ring's wells, reads the wells
// alone, as it reads the n-wells of `edged` with no ring.

#[test]
fn a_guard_rings_columns_leave_its_well_as_it_was() {
    // A ring of a well's taps around a PMOS row: one well from the bottom
    // tap row's diffusion to the top's, past each by the tap's enclosure,
    // each edge by that row, and across the rows past them by the most
    // that a row needs; the columns' implant, of their taps' height grown
    // by its enclosure, from the bottom tap row to the top.
    for name in PDKS {
        let tech = tech(name);
        let placed = ring("ntap", "pmos");
        let (low, high) = (&placed[0], &placed[2]);
        let tap = enclosure(&tech, "nwell", "tap");
        let reach = enclosure(&tech, "nwell", "diff").max(tap);
        let columns = [RingColumns {
            taps: INNER,
            layer: "nplus".to_string(),
            meeting: (-2500, 2500),
            rows: (low.clone(), high.clone()),
        }];
        let well = r(-3000 - reach, -tap, 3000 + reach, 4300 + tap);
        let edges = (edge(low, -tap), edge(high, 4300 + tap));
        let drawn = resolved(&tech, &placed, &columns, &[]);
        assert_eq!(
            nwells(drawn.clone()),
            [(Shape::new("nwell", well, ""), edges)],
            "{name}"
        );
        let n = enclosure(&tech, "nplus", "tap");
        let span = (edge(low, -n), edge(high, 4300 + n));
        for rect in [
            r(-3000 - n, -n, -2500, 4300 + n),
            r(2500, -n, 3000 + n, 4300 + n),
        ] {
            assert!(
                drawn.contains(&(Shape::new("nplus", rect, ""), span.clone())),
                "{name} {rect}"
            );
        }
        assert_drawn_alone(&tech, &placed, &[well]);
    }
}

#[test]
fn a_substrate_ring_stops_the_well_inside_at_the_inner_columns() {
    // A ring of the substrate's taps around a ring of a well's taps around
    // a PMOS row: the well, which would stand across all the rows, stands
    // past the inner ring's taps by the tap's enclosure alone, its edges by
    // the inner ring's tap rows.
    for name in PDKS {
        let tech = tech(name);
        let placed = around("ptap", ring("ntap", "pmos"));
        let (outer_low, low, high, outer_high) = (&placed[0], &placed[1], &placed[3], &placed[4]);
        let tap = enclosure(&tech, "nwell", "tap");
        let reach = enclosure(&tech, "nwell", "diff").max(tap);
        let seconds = [Second {
            kind: "ptap".to_string(),
            columns: OUTER,
            taps: (outer_low.clone(), outer_high.clone()),
            inner: r(-3000, 0, 3000, 4300),
        }];
        let edges = (edge(low, -tap), edge(high, 4300 + tap));
        let stopped = r(-3000 - tap, -tap, 3000 + tap, 4300 + tap);
        assert_eq!(
            nwells(resolved(&tech, &placed, &[], &seconds)),
            [(Shape::new("nwell", stopped, ""), edges.clone())],
            "{name}"
        );
        let across = r(-5000 - reach, -tap, 5000 + reach, 4300 + tap);
        let alone: Vec<Resolved> = wells(&tech, &stacked(&placed))
            .unwrap()
            .into_iter()
            .map(|(s, (a, b))| {
                let row = |e: Edge| match e.row {
                    Setter::Placed(i) => edge(&placed[i], e.y),
                    setter => panic!("{name}: a well's edge by {setter:?}"),
                };
                (s, (row(a), row(b)))
            })
            .collect();
        assert_eq!(alone, [(Shape::new("nwell", across, ""), edges)], "{name}");
        assert_drawn_alone(&tech, &placed, &[across]);
    }
}

#[test]
fn a_well_ring_around_a_substrate_ring_draws_an_annulus() {
    // A ring of a well's taps around a ring of the substrate's taps around
    // an NMOS row, on each PDK whose deck allows a hole in an n-well (no
    // `nwell_hole_rule`; elsewhere the rows refuse the ring): a well over
    // each of its tap rows, as without the ring, and an annulus, each side
    // its tap grown by the tap's enclosure, outwards to the well's least
    // width, each edge by the tap row that it stands from.
    let mut drew = 0;
    for name in PDKS {
        let tech = tech(name);
        if !tech.pdk().layout.nwell_hole_rule.is_empty() {
            continue;
        }
        drew += 1;
        let placed = around("ntap", ring("ptap", "nmos"));
        let (low, high) = (&placed[0], &placed[4]);
        let tap = enclosure(&tech, "nwell", "tap");
        let seconds = [Second {
            kind: "ntap".to_string(),
            columns: OUTER,
            taps: (low.clone(), high.clone()),
            inner: r(-3000, 0, 3000, 4300),
        }];
        let side = tech.width("nwell").unwrap().max(300 + 2 * tap);
        let (x0, x1) = (-4700 + tap - side, 4700 - tap + side);
        let (y0, y1) = (-1700 + tap - side, 6000 - tap + side);
        let over_low = r(-5000 - tap, -2000 - tap, 5000 + tap, -1700 + tap);
        let over_high = r(-5000 - tap, 6000 - tap, 5000 + tap, 6300 + tap);
        let well = |rect: Rect, a: (mos::Row, i64), b: (mos::Row, i64)| {
            (Shape::new("nwell", rect, ""), (a, b))
        };
        assert_eq!(
            nwells(resolved(&tech, &placed, &[], &seconds)),
            [
                well(over_low, edge(low, -2000 - tap), edge(low, -1700 + tap)),
                well(over_high, edge(high, 6000 - tap), edge(high, 6300 + tap)),
                well(r(x0, y0, -4700 + tap, y1), edge(low, y0), edge(high, y1)),
                well(r(4700 - tap, y0, x1, y1), edge(low, y0), edge(high, y1)),
                well(
                    r(x0, y0, x1, -1700 + tap),
                    edge(low, y0),
                    edge(low, -1700 + tap)
                ),
                well(
                    r(x0, 6000 - tap, x1, y1),
                    edge(high, 6000 - tap),
                    edge(high, y1)
                ),
            ],
            "{name}"
        );
        assert_drawn_alone(&tech, &placed, &[over_low, over_high]);
    }
    assert!(drew > 0);
}

/// A row of cells made for a test: its shapes, its box, and of its shapes
/// by index the meets that join them, as (shape, meet).
fn cells(shapes: Vec<Shape>, bbox: Rect, joins: &[(usize, usize)]) -> Stacked {
    let mut joined: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for &(shape, meet) in joins {
        joined.entry(shape).or_default().insert(meet);
    }
    Stacked::Cells(Cells {
        shapes,
        bbox,
        joins: joined,
        fills: BTreeMap::new(),
        boxes: vec![CellBox {
            bbox,
            top: false,
            bottom: false,
            shapes: Vec::new(),
        }],
    })
}

#[test]
fn rows_of_cells_stack_by_their_shapes_where_they_face_but_a_meets_pins_join() {
    for pdk in PDKS {
        let tech = tech(pdk);
        // m3's space across a seam, whatever the shapes' widths: sky130A's
        // m3.3c, 400 nm, and on gf180mcuD the relaxed space at which the
        // layout draws m3, 310, past Mn.2b's 300.
        let space = seams::space(&tech, LeastRows::default(), "m3", "m3", &["m3"].into())
            .expect("m3's space");
        assert_eq!(space, if pdk == "sky130A" { 400 } else { 310 }, "{pdk}");
        // A row of cells with m3 at its top on the left, and one with m3 at
        // its bottom, at `x0`, each 1 um tall.
        let lower = |joins: &[(usize, usize)]| {
            cells(
                vec![Shape::new("m3", r(0, 700, 300, 1000), "p")],
                r(0, 0, 2000, 1000),
                joins,
            )
        };
        let upper = |x0: i64, joins: &[(usize, usize)]| {
            cells(
                vec![Shape::new("m3", r(x0, 0, x0 + 300, 300), "p")],
                r(0, 0, 2000, 1000),
                joins,
            )
        };
        let offsets = |a: Stacked, b: Stacked| {
            native_offsets(&tech, LeastRows::default(), &[a, b], &[0]).expect("placed")
        };
        // Apart across, they don't face: the upper stands on the lower.
        assert_eq!(offsets(lower(&[]), upper(1500, &[])), [0, 1000], "{pdk}");
        // Facing, m3's space apart.
        assert_eq!(
            offsets(lower(&[]), upper(0, &[])),
            [0, 1000 + space],
            "{pdk}"
        );
        // A meet's pins join, and the rows stand edge to edge; the pins of
        // two meets don't.
        assert_eq!(
            offsets(lower(&[(0, 4)]), upper(0, &[(0, 4)])),
            [0, 1000],
            "{pdk}"
        );
        assert_eq!(
            offsets(lower(&[(0, 4)]), upper(0, &[(0, 5)])),
            [0, 1000 + space],
            "{pdk}"
        );
        // Passive rows' drawings of those shapes stand apart by each layer's
        // extremes, wherever the shapes are across.
        let drawing = |rect: Rect| {
            Stacked::Drawing(Drawing {
                shapes: vec![Shape::new("m3", rect, "p")],
                terminals: Vec::new(),
                turnable: false,
                clearance: 0,
                sized: Vec::new(),
                units: Vec::new(),
            })
        };
        let found = offsets(
            drawing(r(0, 700, 300, 1000)),
            drawing(r(1500, 0, 1800, 300)),
        );
        assert!(found[1] > 1000, "{pdk} {found:?}");
    }
}

#[test]
fn a_capacitor_keeps_its_space_on_its_plate_s_layer_a_resistor_on_every_layer() {
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = tech.pdk().layout.capacitors[0].clone();
        // A MIM capacitor's drawing: a top plate 2 um square, 0.6 um inside
        // its bottom plate, which is its box; its clearance the plate's
        // space from other metal of its layer.
        let capacitor = Stacked::Drawing(Drawing {
            shapes: vec![
                Shape::new(&rules.bottom, r(-1600, 0, 1600, 3200), "b"),
                Shape::new(&rules.plate, r(-1000, 600, 1000, 2600), "a"),
            ],
            terminals: Vec::new(),
            turnable: true,
            clearance: rules.space_nm,
            sized: Vec::new(),
            units: Vec::new(),
        });
        // A resistor's of a marker alone, which every layer keeps its
        // clearance from.
        let resistor = Stacked::Drawing(Drawing {
            shapes: vec![Shape::new("m1", r(-1600, 0, 1600, 3200), "")],
            terminals: Vec::new(),
            turnable: true,
            clearance: 700,
            sized: Vec::new(),
            units: Vec::new(),
        });
        // An NMOS row whose extent ends at its diffusion, its gate's poly
        // 0.8 um past it either way, and `more` beside them.
        let nmos = |more: Vec<Shape>| {
            let mut shapes = vec![
                Shape::new("diff", r(-500, 0, 500, 1000), ""),
                Shape::new("poly", r(-100, -800, 100, 1800), ""),
            ];
            shapes.extend(more);
            Stacked::Row(at(
                "nmos",
                r(-500, 0, 500, 1000),
                shapes,
                Some(0),
                Some(1000),
            ))
        };
        let offsets = |built: &[Stacked]| {
            native_offsets(&tech, LeastRows::default(), built, &[0]).expect("placed")
        };
        // Over the row, the capacitor keeps no space from the layers that
        // its own doesn't face; on sky130A, whose top plate mustn't straddle
        // diffusion or poly (capm.10), the poly ends where the plate starts,
        // 0.6 um into its box.
        let clear = if rules.no_straddle.is_empty() { 0 } else { 200 };
        assert_eq!(
            offsets(&[nmos(Vec::new()), capacitor.clone()]),
            [0, 1000 + clear],
            "{pdk}"
        );
        // Under it, alike.
        assert_eq!(
            offsets(&[capacitor.clone(), nmos(Vec::new())]),
            [0, 3200 + clear],
            "{pdk}"
        );
        // Metal of the bottom plate's layer keeps the plate's space from the
        // capacitor's box.
        let metal = Shape::new(&rules.bottom, r(-500, 200, 500, 900), "x");
        assert_eq!(
            offsets(&[nmos(vec![metal]), capacitor.clone()]),
            [0, 900 + rules.space_nm],
            "{pdk}"
        );
        // A resistor keeps its clearance from the row's every shape, its
        // poly 0.8 um past its extent.
        assert_eq!(
            offsets(&[nmos(Vec::new()), resistor]),
            [0, 1800 + 700],
            "{pdk}"
        );
    }
}

#[test]
fn beside_another_frame_a_capacitor_keeps_its_space_on_its_plate_s_layer_alone() {
    // Frames side by side keep a passive row's clearance as the rows above
    // and below it do: a capacitor's from the other frame's shapes on its
    // bottom plate's layer, its top plate kept from the layers that it
    // mustn't straddle by its projection; a resistor's from every shape.
    use placed::facing::{Frame, Row, clearance};
    fn shape<'a>(layer: &'a str, rect: Rect) -> spacing::Shape<'a> {
        spacing::Shape {
            layer,
            rect,
            net: "",
        }
    }
    fn frame<'a>(
        name: &'a str,
        envelope: Rect,
        clearance: i64,
        shapes: Vec<spacing::Shape<'a>>,
    ) -> Frame<'a> {
        Frame {
            rows: vec![Row {
                name,
                offset: 0,
                envelope,
                clearance,
                cells: false,
            }],
            owners: vec![Some(name); shapes.len()],
            edges: vec![None; shapes.len()],
            shapes,
            groups: Vec::new(),
            device_class: None,
            mixed: None,
        }
    }
    // Left of x = 0, a frame of an NMOS row whose diffusion ends 0.5 um
    // left of it, and `more`.
    fn nmos(more: Vec<spacing::Shape<'_>>) -> Frame<'_> {
        let mut shapes = vec![shape("diff", r(-1500, 0, -500, 1000))];
        shapes.extend(more);
        frame("nmos", r(-1500, 0, -500, 1000), 0, shapes)
    }
    for pdk in PDKS {
        let tech = tech(pdk);
        let rules = tech.pdk().layout.capacitors[0].clone();
        // Right of it, a MIM capacitor's frame: its bottom plate from x = 0,
        // 3.2 um square, which is its box, its top plate 0.6 um inside it.
        let capacitor = frame(
            "cc",
            r(0, 0, 3200, 3200),
            rules.space_nm,
            vec![
                shape(&rules.bottom, r(0, 0, 3200, 3200)),
                shape(&rules.plate, r(600, 600, 2600, 2600)),
            ],
        );
        // Or a resistor's, of a marker alone, its clearance 0.7 um.
        let resistor = frame(
            "rz",
            r(0, 0, 3200, 3200),
            700,
            vec![shape("m1", r(0, 0, 3200, 3200))],
        );
        let need = |left: &Frame<'_>, right: &Frame<'_>| {
            clearance(
                &tech,
                LeastRows::default(),
                std::slice::from_ref(left),
                right,
            )
            .expect("the frames' clearance")
        };
        // The diffusion, 0.5 um from the capacitor's box, keeps no space
        // from it, but the resistor's clearance.
        assert_eq!(need(&nmos(Vec::new()), &capacitor), 0, "{pdk}");
        assert_eq!(need(&nmos(Vec::new()), &resistor), 200, "{pdk}");
        // Metal of the bottom plate's layer keeps the plate's space.
        let metal = shape(&rules.bottom, r(-1200, 200, -500, 900));
        assert_eq!(
            need(&nmos(vec![metal]), &capacitor),
            rules.space_nm - 500,
            "{pdk}"
        );
        // The capacitor's space holds alike with the frames the other way
        // round: the capacitor left, a frame right of it.
        let metal = shape(&rules.bottom, r(3700, 200, 4400, 900));
        assert_eq!(
            need(
                &capacitor,
                &frame("nmos", r(3700, 0, 4700, 1000), 0, vec![metal])
            ),
            rules.space_nm - 500,
            "{pdk}"
        );
        // Poly under the top plate's edge: on sky130A, whose top plate
        // mustn't straddle poly (capm.10), the frames stand apart until it
        // ends where the plate starts; on gf180mcuD it may.
        let poly = shape("poly", r(-1000, 1000, 1000, 1500));
        let straddles = if rules.no_straddle.iter().any(|l| l == "poly") {
            400
        } else {
            0
        };
        assert_eq!(need(&nmos(vec![poly]), &capacitor), straddles, "{pdk}");
    }
}

#[test]
fn a_rows_implant_and_well_stay_out_of_a_row_of_cells_box() {
    for pdk in PDKS {
        let tech = tech(pdk);
        // A PMOS row below a row of cells of one shape far across: its well
        // and its implant reach past its envelope, which keeps them out.
        let pmos = bare("pmos", r(0, 0, 1000, 500));
        let reach = enclosure(&tech, "nwell", "diff").max(implant_reach(&tech, &pmos).unwrap().1);
        let above = cells(
            vec![Shape::new("m3", r(5000, 0, 5300, 300), "p")],
            r(4000, 0, 6000, 1000),
            &[],
        );
        let found = native_offsets(
            &tech,
            LeastRows::default(),
            &[Stacked::Row(pmos.clone()), above],
            &[0],
        )
        .expect("placed");
        assert_eq!(
            found[1],
            tech.snap_up(pmos.active.y1 + reach).unwrap(),
            "{pdk}"
        );
    }
}

#[test]
fn facing_cuts_keep_an_array_s_reach_across_a_row_of_cells_seam() {
    // GF180MCU holds an array's vias further apart (V*.2b): two rows of
    // cells, each with via2 at the edge that faces the other, `wide` by
    // `tall` cuts at the ordinary space, stand more than the reach at which
    // its decks join two cuts into one cluster apart, by a grid step,
    // whether or not those that face would make an array, as a lowering
    // may widen the seam and so widen a cluster into one. Cells side by
    // side, which nothing widens, keep the ordinary space where they
    // wouldn't (instances_tests.rs).
    let tech = tech("gf180mcuD");
    let cut = tech.cut("via2").expect("via2").clone();
    assert!(cut.array_space_nm > 0 && cut.array_reach_nm > 0);
    let (size, space) = (cut.size_nm, cut.space_nm);
    let pitch = size + space;
    let block = |wide: i64, tall: i64, top: bool| -> Stacked {
        let mut vias = Vec::new();
        for i in 0..wide {
            for j in 0..tall {
                let y0 = if top {
                    2000 - size - j * pitch
                } else {
                    j * pitch
                };
                vias.push(Shape::new(
                    "via2",
                    r(i * pitch, y0, i * pitch + size, y0 + size),
                    "n",
                ));
            }
        }
        cells(vias, r(0, 0, 4000, 2000), &[])
    };
    let apart = |wide: i64, tall: i64| {
        let found = native_offsets(
            &tech,
            LeastRows::default(),
            &[block(wide, tall, true), block(wide, tall, false)],
            &[0],
        )
        .expect("placed");
        found[1] - 2000
    };
    // The decks join two vias into one cluster where, each grown by 0.20 um,
    // they touch (third_party/drc/gf180mcuD/sections/cuts.drc, `missed_via_array_space`):
    // 400 nm apart or nearer, which the descriptor gives as the reach. So the
    // rows stand a grid step past it, 405 nm, where via2's own space is 260.
    assert_eq!((cut.array_reach_nm, tech.grid(), space), (400, 5, 260));
    assert_eq!(apart(4, 4), 405);
    assert_eq!(apart(1, 2), 405);
}

#[test]
fn rows_one_above_the_other_keep_the_seam_s_spaces_where_they_face() {
    // Each gap between the facing shapes as the decks ask it, which the
    // rules' readings per shape (`spacing`) fall short of.
    let least = LeastRows::default();
    let gap_of = |tech: &Tech, built: &[Stacked], below: Rect, above: Rect| -> i64 {
        let found = native_offsets(tech, least, built, &[0; 2][..built.len() - 1]).expect("placed");
        let n = built.len();
        (found[n - 1] + above.y0) - (found[n - 2] + below.y1)
    };
    // sky130A: a MIM capacitor's bottom plate, split, its strip beside the
    // plate under no top plate, at the row's top, under another cell's m3
    // pad: the decks measure the bottom plate merged, 1.2 um from other
    // metal3 (capm.2b), where `spacing` gives the strip m3's own space.
    let sky = tech("sky130A");
    let strip = r(0, 4000, 4000, 4400);
    let pad = r(1000, 0, 1300, 300);
    let mim = cells(
        vec![
            Shape::new("m3", r(0, 0, 4000, 4000), "bottom"),
            Shape::new("capm", r(500, 500, 3500, 3500), "top"),
            Shape::new("m3", strip, "bottom"),
        ],
        r(0, 0, 4000, 4400),
        &[],
    );
    let above = cells(vec![Shape::new("m3", pad, "n")], r(0, 0, 4000, 1000), &[]);
    assert_eq!(gap_of(&sky, &[mim, above.clone()], strip, pad), 1200);
    // sky130A: a cell's poly contact over a tap row's p+ implant, as
    // `edged` draws it across the frame's wider row: 0.11 um apart (licon.9,
    // which the descriptor's rules lack), not merely out of the cells' box.
    let wide = bare("nmos", r(-5000, 0, 5000, 500));
    let tap = bare("ptap", r(-300, 0, 300, 300));
    let contact = r(3000, 0, 3170, 170);
    let licon = cells(
        vec![Shape::new("contact", contact, "n")],
        r(2000, 0, 4000, 1000),
        &[],
    );
    let built = [Stacked::Row(wide), Stacked::Row(tap.clone()), licon];
    let across = Across::of(&sky, &built).expect("rows").expect("their span");
    let band = drawn_reach(&sky, &tap, &across)
        .expect("drawn")
        .into_iter()
        .find(|s| s.layer == "pplus")
        .expect("its implant")
        .rect;
    assert!(band.x0 < contact.x0 && contact.x1 < band.x1);
    let found = native_offsets(&sky, least, &built, &[0, 0]).expect("placed");
    assert_eq!((found[2] + contact.y0) - (found[1] + band.y1), 110);
    // gf180mcuD: a 12 um MetalTop plate whose 1 um stub reaches its row's
    // edge, under or over another cell's pad: MT.2b's 0.6 um, as wide metal,
    // either way, where `spacing` sizes the stub as narrow metal.
    let gf = tech("gf180mcuD");
    let m5 = |rects: &[Rect], bbox: Rect| -> Stacked {
        cells(
            rects
                .iter()
                .map(|&rect| Shape::new("m5", rect, "n"))
                .collect(),
            bbox,
            &[],
        )
    };
    let (stub, pad) = (r(5500, 12000, 6500, 13000), r(5750, 0, 6250, 500));
    let plate = m5(&[r(0, 0, 12000, 12000), stub], r(0, 0, 12000, 13000));
    let over = m5(&[pad], r(0, 0, 12000, 1000));
    assert_eq!(gap_of(&gf, &[plate, over], stub, pad), 600);
    let (pad, stub) = (r(5750, 500, 6250, 1000), r(5500, 0, 6500, 1000));
    let under = m5(&[pad], r(0, 0, 12000, 1000));
    let plate = m5(&[stub, r(0, 1000, 12000, 13000)], r(0, 0, 12000, 13000));
    assert_eq!(gap_of(&gf, &[under, plate], pad, stub), 600);
    // sky130A: an m3 plate exactly 3 um square, which Magic's deck holds
    // wide (m3.3d: 0.4 um from other metal3, magic_metal.drc), under a pad.
    let (plate, pad) = (r(0, 0, 3000, 3000), r(1350, 0, 1650, 300));
    let below = cells(vec![Shape::new("m3", plate, "n")], plate, &[]);
    let above = cells(vec![Shape::new("m3", pad, "n")], r(0, 0, 3000, 1000), &[]);
    assert_eq!(gap_of(&sky, &[below, above], plate, pad), 400);
}

#[test]
fn a_meets_pins_join_on_one_layer_and_keep_the_rules_between_two() {
    // sky130A: a meet's pins of both rows on m3 and on capm, each layer's
    // edge to edge with the other row's, and each row's m3 beside its capm,
    // 300 nm across from the other row's: the parts of one layer join, but
    // an m3 part and the other row's capm part keep capm.11's 0.5 um, a rule
    // between the two layers, which the meet's exemption doesn't lift.
    let sky = tech("sky130A");
    let least = LeastRows::default();
    let row = |y0: i64| {
        cells(
            vec![
                Shape::new("m3", r(0, y0, 300, y0 + 300), "n"),
                Shape::new("capm", r(600, y0, 900, y0 + 300), "n"),
            ],
            r(0, 0, 2000, 1000),
            &[(0, 0), (1, 0)],
        )
    };
    let found = native_offsets(&sky, least, &[row(700), row(0)], &[0]).expect("placed");
    assert_eq!(
        seams::space(&sky, least, "m3", "capm", &["m3", "capm"].into()),
        Ok(500)
    );
    assert_eq!(found, [0, 1000 + 500]);
    // Each layer alone, the pins join edge to edge.
    let one = |layer: &str, y0: i64| {
        cells(
            vec![Shape::new(layer, r(0, y0, 300, y0 + 300), "n")],
            r(0, 0, 2000, 1000),
            &[(0, 0)],
        )
    };
    assert_eq!(
        native_offsets(&sky, least, &[one("capm", 700), one("capm", 0)], &[0]),
        Ok(vec![0, 1000])
    );
}

#[test]
fn rows_of_transistors_alone_read_no_implants_enclosures_of_taps_they_don_t_draw() {
    // A descriptor without n+ implant's enclosure of a tap: two NMOS rows
    // stack, as neither draws a tap; only a row of cells, which faces the
    // frame's implants as drawn, past every enclosure (`Across`), reads it.
    let tech = varied("sky130A", |pdk| {
        for rule in pdk
            .layout
            .get_or_insert_default()
            .rules
            .iter_mut()
            .filter(|r| r.layer == "nplus" && r.other == "tap")
        {
            rule.enclosure_nm = None;
        }
    });
    assert!(tech.enclosure("nplus", "tap").is_err());
    let rows = [
        bare("nmos", r(0, 0, 1000, 500)),
        bare("nmos", r(0, 0, 1000, 500)),
    ];
    assert!(native_offsets(&tech, LeastRows::default(), &stacked(&rows), &[0]).is_ok());
    let mut built = stacked(&rows);
    built.push(cells(
        vec![Shape::new("m3", r(0, 0, 300, 300), "n")],
        r(0, 0, 1000, 1000),
        &[],
    ));
    assert!(native_offsets(&tech, LeastRows::default(), &built, &[0, 0]).is_err());
}

/// [`native_offsets_abutting`]'s placement of `built`, the backstop over
/// its final geometry holding where it places them (`native::meets::joined`):
/// no metal that joins across its seams, every cell of its rows of cells
/// where it stands, asks more than its cells' own pieces of it.
fn abutted_rows(
    tech: &Tech,
    least: LeastRows,
    built: &[Stacked],
    gaps: &[i64],
    pinned: &[bool],
) -> Result<(Vec<i64>, Vec<bool>)> {
    let found = native_offsets_abutting(tech, least, built, gaps, pinned, &[])?;
    let mut cells: Vec<Vec<Shape>> = Vec::new();
    for (row, &dy) in built.iter().zip(&found.0) {
        if let Stacked::Cells(c) = row {
            cells.extend(c.raised(dy).boxes.into_iter().map(|b| b.shapes));
        }
    }
    let cells: Vec<&[Shape]> = cells.iter().map(Vec::as_slice).collect();
    assert_eq!(joined_more(tech, least, &cells), Ok(None));
    Ok(found)
}

/// A row of cells of `shapes` and of cells of `boxes`, each its box and
/// whether it abuts at its top and its bottom, each cell's shapes those
/// within its box.
fn abutting(shapes: Vec<Shape>, boxes: &[(Rect, bool, bool)]) -> Stacked {
    let bbox = Rect::bounding(boxes.iter().map(|b| b.0)).expect("a box");
    let boxes = boxes
        .iter()
        .map(|&(bbox, top, bottom)| CellBox {
            bbox,
            top,
            bottom,
            shapes: shapes
                .iter()
                .filter(|s| bbox.contains(&s.rect))
                .cloned()
                .collect(),
        })
        .collect();
    Stacked::Cells(Cells {
        shapes,
        bbox,
        joins: BTreeMap::new(),
        fills: BTreeMap::new(),
        boxes,
    })
}

#[test]
fn rows_of_cells_that_abut_where_they_face_stand_edge_to_edge_across_a_pinned_gap() {
    // sky130A: a row of cells with m3 at its top, and one above with m3 at
    // its bottom, facing it, 400 nm apart by the seam's table where they
    // don't abut.
    let sky = tech("sky130A");
    let least = LeastRows::default();
    let cell = r(0, 0, 2000, 1000);
    let lower = |boxes: &[(Rect, bool, bool)]| {
        abutting(vec![Shape::new("m3", r(0, 700, 300, 1000), "n")], boxes)
    };
    let upper = |boxes: &[(Rect, bool, bool)]| {
        abutting(vec![Shape::new("m3", r(0, 0, 300, 300), "n")], boxes)
    };
    let place = |built: &[Stacked], pinned: &[bool]| {
        abutted_rows(&sky, least, built, &vec![0; built.len() - 1], pinned).expect("placed")
    };
    let both = [lower(&[(cell, true, false)]), upper(&[(cell, false, true)])];
    // Pinned at 0, they abut, edge to edge.
    assert_eq!(place(&both, &[true]), (vec![0, 1000], vec![true]));
    // Across a gap that a lowering may widen, the rules: the promise holds
    // edge to edge alone.
    assert_eq!(place(&both, &[false]), (vec![0, 1400], vec![false]));
    assert_eq!(native_offsets(&sky, least, &both, &[0]), Ok(vec![0, 1400]));
    // Where one of the two doesn't abut there, the rules.
    let one = [
        lower(&[(cell, false, false)]),
        upper(&[(cell, false, true)]),
    ];
    assert_eq!(place(&one, &[true]).0, [0, 1400]);
    // A cell of the lower row far across, past every rule's space, doesn't
    // face the upper row, whatever it states; one within reach whose top
    // stands below its row's, short of the upper, keeps the rules.
    let far = [
        lower(&[(cell, true, false), (r(9000, 0, 11000, 1000), false, false)]),
        upper(&[(cell, false, true)]),
    ];
    assert_eq!(place(&far, &[true]).0, [0, 1000]);
    let short = [
        lower(&[(cell, true, false), (r(2100, 0, 3000, 600), true, false)]),
        upper(&[(r(0, 0, 3000, 1000), false, true)]),
    ];
    assert_eq!(place(&short, &[true]).0, [0, 1400]);
    // A row below the lower one, its m3 at its top, keeps its rules from
    // the upper, which stands 100 nm above it edge to edge with the thin
    // row between: the rules then, for both.
    let thin = r(0, 0, 2000, 100);
    let three = [
        lower(&[(cell, false, false)]),
        abutting(Vec::new(), &[(thin, true, false)]),
        upper(&[(cell, false, true)]),
    ];
    let (offsets, abutted) = place(&three, &[false, true]);
    assert_eq!(abutted, [false, false]);
    assert!(offsets[2] - 1000 >= 400, "{offsets:?}");
    // What the lowering keeps of each gap: an abutting one as placed.
    let (offsets, abutted) = place(&both, &[true]);
    assert_eq!(
        least_apart(&sky, least, &both, &offsets, &abutted, &[], &[]),
        Ok((vec![1000], Vec::new()))
    );
    assert_eq!(
        least_apart(&sky, least, &both, &offsets, &[false], &[], &[]),
        Ok((vec![1400], Vec::new()))
    );
}

#[test]
fn a_cell_within_the_cuts_reach_that_doesnt_abut_keeps_rows_of_cells_apart() {
    // gf180mcuD: a lower row of a cell that abuts at its top, flush under
    // the upper row's cell, which abuts at its bottom, and of a cell that
    // doesn't abut, 370 nm across from the upper cell: past the seam's
    // table's 360 for via2, but within the 405 that via2 cuts keep across a
    // seam between rows, as its cut stands 390 nm across from the upper
    // cell's. So the rows don't abut, and the cuts stand 405 nm apart up.
    // The upper cell's cut stands 50 nm within its edge, so that the seam's
    // own check finds nothing of it to fault: the cuts' reach alone parts
    // the rows.
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let via2 = gf.cut("via2").expect("via2").clone();
    assert_eq!((via2.array_space_nm, via2.array_reach_nm), (360, 400));
    assert_eq!(
        seams::reach(
            &gf,
            least,
            &[Shape::new("via2", r(0, 0, 260, 260), "n")],
            &[Shape::new("via2", r(0, 0, 260, 260), "n")]
        ),
        Ok(360)
    );
    let lower = abutting(
        vec![Shape::new("via2", r(2390, 740, 2650, 1000), "n")],
        &[
            (r(0, 0, 2000, 1000), true, false),
            (r(2370, 0, 4000, 1000), false, false),
        ],
    );
    let upper = abutting(
        vec![Shape::new("via2", r(1740, 50, 2000, 310), "n")],
        &[(r(0, 0, 2000, 1000), false, true)],
    );
    let (offsets, abutted) =
        abutted_rows(&gf, least, &[lower, upper], &[0], &[true]).expect("placed");
    assert_eq!(abutted, [false]);
    assert_eq!(offsets, [0, 1000 + 405 - 50]);
}

#[test]
fn each_facing_pair_of_cells_holds_its_own_seam() {
    // sky130A: a lower row of two cells, each abutting at its top, under one
    // upper cell abutting at its bottom, whose m1 rail of n spans both. The
    // first lower cell's rail meets it; the second has none at its top, and
    // its m1 of m stands 400 nm within its edge, under the upper rail, past
    // m1's 280 across a seam, which nothing else asks more of. One pair's
    // match doesn't excuse the other's: the upper rail meets nothing of the
    // second cell where it faces it. The rules.
    let sky = tech("sky130A");
    let least = LeastRows::default();
    let lower = |second: Vec<Shape>| {
        let mut shapes = vec![Shape::new("m1", r(0, 700, 2000, 1000), "n")];
        shapes.extend(second);
        abutting(
            shapes,
            &[
                (r(0, 0, 2000, 1000), true, false),
                (r(2000, 0, 4000, 1000), true, false),
            ],
        )
    };
    let upper = abutting(
        vec![Shape::new("m1", r(0, 0, 4000, 300), "n")],
        &[(r(0, 0, 4000, 1000), false, true)],
    );
    let place = |lower: Stacked| {
        abutted_rows(&sky, least, &[lower, upper.clone()], &[0], &[true]).expect("placed")
    };
    let inset = vec![Shape::new("m1", r(2500, 300, 3500, 600), "m")];
    assert_eq!(
        seams::space(&sky, least, "m1", "m1", &["m1"].into()),
        Ok(280)
    );
    assert_eq!(place(lower(inset)).1, [false]);
    // Where the second cell's rail meets the upper's too, each pair holds.
    let rail = vec![Shape::new("m1", r(2000, 700, 4000, 1000), "n")];
    assert_eq!(place(lower(rail)), (vec![0, 1000], vec![true]));
}

#[test]
fn rows_of_cells_abut_only_where_no_array_forms_through_every_row_below() {
    // gf180mcuD: rows of one cell each, 600 nm tall, abutting at its top and
    // its bottom, of four via2 cuts in a row, 340 nm apart and 170 nm within
    // the cell's top and bottom, so that rows edge to edge stand their cuts
    // 340 nm apart up too, under the 360 that via2's arrays keep. Two rows,
    // or three, make no array, and abut; a fourth makes a 4 by 4 array with
    // the three below it, though with its neighbour alone it makes eight
    // cuts: it keeps the rules, its cuts past the cuts' reach between rows,
    // 405 nm, from the third's.
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let via2 = gf.cut("via2").expect("via2").clone();
    assert_eq!(
        (via2.size_nm, via2.array_space_nm, via2.array_reach_nm),
        (260, 360, 400)
    );
    let row = || {
        abutting(
            (0..4)
                .map(|k| Shape::new("via2", r(100 + k * 600, 170, 360 + k * 600, 430), "n"))
                .collect(),
            &[(r(0, 0, 2400, 600), true, true)],
        )
    };
    let place = |count: usize| {
        let rows: Vec<Stacked> = (0..count).map(|_| row()).collect();
        let pinned = vec![true; count - 1];
        abutted_rows(&gf, least, &rows, &vec![0; count - 1], &pinned).expect("placed")
    };
    assert_eq!(place(3), (vec![0, 600, 1200], vec![true, true]));
    let (offsets, abutted) = place(4);
    assert_eq!(abutted, [true, true, false]);
    assert_eq!(offsets[..3], [0, 600, 1200]);
    assert_eq!(offsets[3] + 170 - (1200 + 430), 405);
}

#[test]
fn rows_of_cells_abut_only_where_their_joined_metal_asks_no_more_than_their_cells_held_it_to() {
    // gf180mcuD's m5, wide from 10 um both ways: rows of one cell each,
    // 11 um across and 3.5 um tall, abutting at its top and its bottom, an
    // m5 plate filling it. Two rows join their plates 7 um tall, narrow, and
    // abut; a third would join the three 10.5 um tall, wide metal, which no
    // cell of theirs held its metal to: it keeps the rules, the seam's
    // 600 nm for m5.
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let space = m5_at_a_seam(&gf);
    let row = || {
        abutting(
            vec![Shape::new("m5", r(0, 0, 11000, 3500), "n")],
            &[(r(0, 0, 11000, 3500), true, true)],
        )
    };
    let place = |count: usize| {
        let rows: Vec<Stacked> = (0..count).map(|_| row()).collect();
        let pinned = vec![true; count - 1];
        abutted_rows(&gf, least, &rows, &vec![0; count - 1], &pinned).expect("placed")
    };
    assert_eq!(place(2), (vec![0, 3500], vec![true]));
    assert_eq!(place(3), (vec![0, 3500, 7000 + space], vec![true, false]));
}

#[test]
fn rows_of_cells_of_an_exclude_fill_group_keep_no_fill_markers_space() {
    // gf180mcuD: two rows of one cell each under NDMY, 20 um from another's
    // (DE.4), stacked: of no group they keep it; their cells of one
    // `exclude_fill` group (`Cells::fills`), as a group may hold rows' cells
    // one above the other, they keep none, only m1's between their m1.
    let gf = tech("gf180mcuD");
    let least = LeastRows::default();
    let row = |group: Option<usize>| {
        let mut found = abutting(
            vec![
                Shape::new("ndmy", r(0, 0, 2000, 1000), ""),
                Shape::new("m1", r(500, 300, 1500, 700), "n"),
            ],
            &[(r(0, 0, 2000, 1000), false, false)],
        );
        if let (Stacked::Cells(c), Some(group)) = (&mut found, group) {
            c.fills.insert(0, group);
        }
        found
    };
    let place = |a: Option<usize>, b: Option<usize>| {
        abutted_rows(&gf, least, &[row(a), row(b)], &[0], &[false])
            .expect("placed")
            .0
    };
    assert_eq!(place(None, None), [0, 1000 + 20000]);
    assert_eq!(place(Some(0), Some(1)), [0, 1000 + 20000]);
    let grouped = place(Some(0), Some(0));
    assert!(grouped[1] < 1000 + 1000, "{grouped:?}");
}

/// The space that gf180mcuD's m5 keeps across a seam between two cells'
/// shapes, whatever their widths: MT.2b's 0.600 um for wide metal
/// (third_party/drc/gf180mcuD/sections/metal.drc), more than MT.2a's 0.460.
fn m5_at_a_seam(tech: &Tech) -> i64 {
    let space =
        seams::space(tech, LeastRows::default(), "m5", "m5", &["m5"].into()).expect("m5's space");
    assert_eq!(space, 600);
    space
}

#[test]
fn a_row_of_cells_keeps_the_rules_from_rows_below_its_neighbour() {
    // Three gf180mcuD rows of cells 440 nm tall: m5 in one place across in
    // the first and the third, and far across in the middle. Each gap 0
    // would leave the first's and the third's m5 440 nm apart, under the
    // 600 nm that m5 keeps across a seam (MT.2b, `seams`).
    let tech = tech("gf180mcuD");
    let space = m5_at_a_seam(&tech);
    let row = |x0: i64| {
        cells(
            vec![Shape::new("m5", r(x0, 0, x0 + 500, 440), "n")],
            r(0, 0, 6000, 440),
            &[],
        )
    };
    let found = native_offsets(
        &tech,
        LeastRows::default(),
        &[row(0), row(5000), row(0)],
        &[0, 0],
    )
    .expect("placed");
    assert_eq!(found[1], 440);
    assert_eq!(found[2], tech.snap_up(440 + space).unwrap());
}

#[test]
fn bounds_beyond_neighbours_hold_where_the_lowering_moves_the_rows() {
    // The three gf180mcuD rows of cells above, 440 nm tall, m5 in one place
    // across in the first and the third, the middle 160 nm above the first
    // as stated, and the third on the middle, its gap pinned at 0 as a meet
    // pins it: the m5 then stands 600 nm apart, as m5 keeps across a seam,
    // which holds. Folded into one gap, the bound would charge the pinned
    // gap, with no gap asked for: the third 600 nm above the middle, 160
    // more than its height, which the lowering's discovery then holds
    // against the pin (row_places_tests.rs's
    // `each_gaps_least_as_placed_holds_a_pinned_gap_and_every_sum_of_gaps`).
    let tech = tech("gf180mcuD");
    let least_rows = LeastRows::default();
    let space = m5_at_a_seam(&tech);
    let row = |x0: i64| {
        cells(
            vec![Shape::new("m5", r(x0, 0, x0 + 500, 440), "n")],
            r(0, 0, 6000, 440),
            &[],
        )
    };
    let built = [row(0), row(5000), row(0)];
    assert!(beyond_neighbours(&built));
    let placed = native_offsets(&tech, least_rows, &built, &[160, 0]).expect("placed");
    assert_eq!(placed, [0, 600, 1040]);
    let folded = native_offsets(&tech, least_rows, &built, &[0, 0]).expect("placed");
    assert_eq!(folded, [0, 440, 1040]);
    // The least of each gap is as placed: the pinned gap's is its own, and
    // every sum of them holds the bound.
    let (least, bounds) =
        least_apart(&tech, least_rows, &built, &placed, &[], &[], &[]).expect("the least");
    assert_eq!(least, [600, 440]);
    // A row of cells' bounds are the gaps as placed, none given whole.
    assert_eq!(bounds, []);
    assert!(least[0] + least[1] - 440 >= space);
    // Placed again at the least, the narrowest that a lowering's pass may
    // choose, the rows stand where those gaps put them, no row moved up
    // past its gap, and the bound holds; wider gaps only part them more.
    let gaps: Vec<i64> = least.iter().map(|l| l - 440).collect();
    assert_eq!(
        native_offsets(&tech, least_rows, &built, &gaps),
        Ok(placed.clone())
    );
    let wider = native_offsets(&tech, least_rows, &built, &[160, 35]).expect("placed");
    assert_eq!(wider, [0, 600, 1075]);
    // Two rows, or rows of no cells, keep their least with no gap asked
    // for, whatever their places.
    assert!(!beyond_neighbours(&built[..2]));
    assert_eq!(
        least_apart(&tech, least_rows, &built[..2], &[0, 700], &[], &[], &[]),
        Ok((vec![440], Vec::new()))
    );
}

/// A MIM capacitor's drawing on `tech`, as the device library draws one
/// but for its cuts: its bottom plate 3.2 um square from y = 0, which is
/// its box, under the PDK's fill exclusion where it draws one (gf180mcuD's
/// NDMY, as over every bottom plate), and a top plate 2 um square 0.6 um
/// inside it; its clearance the plate's space from other metal of its
/// layer.
fn mim(tech: &Tech) -> Stacked {
    let rules = &tech.pdk().layout.capacitors[0];
    let bottom = r(-1600, 0, 1600, 3200);
    let mut shapes = vec![
        Shape::new(&rules.bottom, bottom, "b"),
        Shape::new(&rules.plate, r(-1000, 600, 1000, 2600), "a"),
    ];
    let fill = &tech.pdk().layout.fill_exclusion;
    if !fill.is_empty() {
        shapes.push(Shape::new(fill, bottom, ""));
    }
    Stacked::Drawing(Drawing {
        shapes,
        terminals: Vec::new(),
        turnable: true,
        clearance: rules.space_nm,
        sized: Vec::new(),
        units: Vec::new(),
    })
}

/// A resistor's drawing, of poly 0.4 um tall alone, which every shape of
/// another row keeps its clearance, 0.7 um, from.
fn thin_resistor() -> Stacked {
    Stacked::Drawing(Drawing {
        shapes: vec![Shape::new("poly", r(-1600, 0, 1600, 400), "")],
        terminals: Vec::new(),
        turnable: true,
        clearance: 700,
        sized: Vec::new(),
        units: Vec::new(),
    })
}

/// A substrate tie `height` nm tall, its diffusion's: a row of taps of no
/// shape of its own, its p+ implant reaching past it, which shares no layer
/// and no rule with a MIM capacitor's.
fn tie(height: i64) -> Stacked {
    Stacked::Row(bare("ptap", r(-2000, 0, 2000, height)))
}

/// How far apart two of [`mim`]'s bottom plates stand on `tech`, one above
/// the other: the plate's space from other metal of its layer, and where
/// the PDK draws a fill exclusion over each and no `exclude_fill` names
/// both (`merged`), the exclusion's space (gf180mcuD's DE.4, 20 um).
fn plates_apart(tech: &Tech, merged: bool) -> i64 {
    let rules = &tech.pdk().layout.capacitors[0];
    let fill = &tech.pdk().layout.fill_exclusion;
    if merged || fill.is_empty() {
        return rules.space_nm;
    }
    rules
        .space_nm
        .max(tech.space(fill, None).expect("the fill exclusion's space"))
}

/// `built` placed bottom up with `gaps`, each row's `exclude_fill` group
/// `groups`.
fn grouped(tech: &Tech, built: &[Stacked], gaps: &[i64], groups: &[Option<usize>]) -> Vec<i64> {
    native_offsets_abutting(tech, LeastRows::default(), built, gaps, &[], groups)
        .expect("placed")
        .0
}

/// The gaps between `offsets`, bottom up.
fn apart(offsets: &[i64]) -> Vec<i64> {
    offsets.windows(2).map(|w| w[1] - w[0]).collect()
}

#[test]
fn two_capacitors_keep_their_rules_across_a_thin_row_between_them() {
    // Two MIM capacitors one above the other, a substrate tie 0.3 um tall
    // between them, which shares no layer and no rule with them, as
    // proposals/done/capacitor_pairs.md's pair stands about a rail on its
    // frame's axis:
    // its neighbours' gaps alone left them as near each other as its height
    // (0.38 um on gf180mcuD, 0.32 um on sky130A, as Stick draws them), under
    // the plates' 1.2 um (MIMTM.1; capm.2a, capm.2b and m3.3cd) and, on
    // gf180mcuD, the 20 um between their NDMY (DE.4). The upper keeps from
    // the lower what it keeps from a neighbour: the plates' space, and the
    // fill exclusion's but where one `exclude_fill` names both.
    for pdk in PDKS {
        let tech = tech(pdk);
        let built = [mim(&tech), tie(300), mim(&tech)];
        let near = |groups: &[Option<usize>]| {
            let found = grouped(&tech, &built, &[0, 0], groups);
            // The tie stands on the lower capacitor as it does alone.
            assert_eq!(
                found[1],
                grouped(&tech, &built[..2], &[0], &groups[..2])[1],
                "{pdk}"
            );
            // Its neighbour's gap alone would leave the upper nearer.
            let neighbour = found[1] + grouped(&tech, &built[1..], &[0], &groups[1..])[1];
            assert!(neighbour - 3200 < 1000, "{pdk}: {neighbour}");
            found[2] - 3200
        };
        assert_eq!(
            near(&[None, None, None]),
            plates_apart(&tech, false),
            "{pdk}"
        );
        // Of one `exclude_fill`, merged, the plates' space alone.
        assert_eq!(
            near(&[Some(0), None, Some(0)]),
            plates_apart(&tech, true),
            "{pdk}"
        );
        // Of two, apart.
        assert_eq!(
            near(&[Some(0), None, Some(1)]),
            plates_apart(&tech, false),
            "{pdk}"
        );
    }
}

#[test]
fn a_bound_beyond_a_passive_rows_neighbour_is_given_whole_with_the_neighbours_leasts() {
    // The two capacitors across the tie above, of one `exclude_fill` where
    // the PDK draws a fill exclusion. The bound between them, which no
    // neighbour's gap holds, bounds the sum of the two gaps: with no gap
    // asked for, the stacking folds it into the upper gap; with the lower
    // gap stated 2 um wide the upper stands on the tie, which holds it.
    // Either way each least is as the neighbours alone place the rows, the
    // tie on the lower capacitor and the upper on the tie, and the bound is
    // given whole, between the two capacitors' offsets, which the lowering
    // keeps, so that the gaps may trade where their sum holds it: no gap
    // takes the whole bound where a statement holds two gaps equal.
    for pdk in PDKS {
        let tech = tech(pdk);
        let least_rows = LeastRows::default();
        let built = [mim(&tech), tie(300), mim(&tech)];
        let groups = [Some(0), None, Some(0)];
        assert!(!beyond_neighbours(&built));
        let folded = grouped(&tech, &built, &[0, 0], &groups);
        let placed = grouped(&tech, &built, &[2000, 0], &groups);
        // The upper on the tie, as it stands on it alone.
        assert_eq!(
            placed[2] - placed[1],
            grouped(&tech, &built[1..], &[0], &groups[1..])[1],
            "{pdk}"
        );
        let alone = vec![
            grouped(&tech, &built[..2], &[0], &groups[..2])[1],
            grouped(&tech, &built[1..], &[0], &groups[1..])[1],
        ];
        // The bound: the lower capacitor's top, 3.2 um, and the plates'
        // space, the upper's bottom at 0, on the grid, as folded.
        let bound = Bound {
            lower: 0,
            upper: 2,
            least: folded[2],
        };
        assert_eq!(folded[2] - 3200, plates_apart(&tech, true), "{pdk}");
        assert!(alone[0] + alone[1] < bound.least, "{pdk}: {alone:?}");
        for at in [&placed, &folded] {
            assert_eq!(
                least_apart(&tech, least_rows, &built, at, &[], &groups, &[]),
                Ok((alone.clone(), vec![bound])),
                "{pdk}"
            );
        }
        // Every bound that the passive rows keep beyond their neighbours,
        // whatever their places, which `least_apart` gives where the leasts
        // don't hold it.
        assert_eq!(
            passive_bounds(&tech, &built, &groups),
            Ok(vec![bound]),
            "{pdk}"
        );
        // Placed again at gaps that split the bound between the two, the
        // narrowest that a lowering's pass may choose under a statement
        // that holds them equal, the rows stand where those gaps put them,
        // and the bound holds: it raises no row.
        let half = (bound.least - 3200 - 300) / 2;
        let split = tech.snap_up(half).expect("on the grid");
        let again = grouped(&tech, &built, &[split, split], &groups);
        assert_eq!(again, [0, 3200 + split, 3500 + 2 * split], "{pdk}");
        assert!(again[2] >= bound.least, "{pdk}");
        // A tie taller than the plates' space holds the bound by the
        // neighbours' gaps alone, wherever the gaps widen: each least is
        // then as with no gap asked for, as before, and no bound is given.
        let tall = [mim(&tech), tie(3000), mim(&tech)];
        let least_alone = apart(&grouped(&tech, &tall, &[0, 0], &groups));
        let placed = grouped(&tech, &tall, &[500, 0], &groups);
        assert_ne!(apart(&placed), least_alone, "{pdk}");
        assert_eq!(
            least_apart(&tech, least_rows, &tall, &placed, &[], &groups, &[]),
            Ok((least_alone, Vec::new())),
            "{pdk}"
        );
    }
}

#[test]
fn a_bound_that_the_grid_already_holds_raises_no_row() {
    // Two capacitors of one `exclude_fill` across a tie a nm short of their
    // plates' space: the neighbours' gaps alone stand the upper capacitor
    // that far above the lower, the bound asks the plates' space, and the
    // grid's step puts the row there either way. The bound raises no row,
    // so each least is as with no gap asked for, as before, not the gaps
    // as placed, with the lower gap stated 2 um wide.
    for pdk in PDKS {
        let tech = tech(pdk);
        let space = plates_apart(&tech, true);
        assert_eq!(tech.snap_up(3200 + space - 1), Ok(3200 + space), "{pdk}");
        let built = [mim(&tech), tie(space - 1), mim(&tech)];
        let groups = [Some(0), None, Some(0)];
        let alone = grouped(&tech, &built, &[0, 0], &groups);
        assert_eq!(alone[2] - 3200, space, "{pdk}");
        let placed = grouped(&tech, &built, &[2000, 0], &groups);
        assert_ne!(apart(&placed), apart(&alone), "{pdk}");
        assert_eq!(
            least_apart(
                &tech,
                LeastRows::default(),
                &built,
                &placed,
                &[],
                &groups,
                &[]
            ),
            Ok((apart(&alone), Vec::new())),
            "{pdk}"
        );
    }
}

#[test]
fn a_resistor_keeps_its_clearance_from_a_capacitor_across_a_tie_by_the_tie_alone() {
    // A row of resistors keeps its clearance from every shape of the tie
    // beside it, so a capacitor beyond the tie, either way round, stands
    // further from it than the resistor's clearance and the rules between
    // the two ask: the bound beyond the neighbour holds by the neighbours'
    // gaps, raises nothing, and each least is as with no gap asked for.
    for pdk in PDKS {
        let tech = tech(pdk);
        for built in [
            [thin_resistor(), tie(300), mim(&tech)],
            [mim(&tech), tie(300), thin_resistor()],
        ] {
            let found = grouped(&tech, &built, &[0, 0], &[]);
            assert_eq!(
                found[2] - found[1],
                grouped(&tech, &built[1..], &[0], &[])[1],
                "{pdk}"
            );
            let placed = grouped(&tech, &built, &[1000, 0], &[]);
            assert_ne!(apart(&placed), apart(&found), "{pdk}");
            assert_eq!(
                least_apart(&tech, LeastRows::default(), &built, &placed, &[], &[], &[]),
                Ok((apart(&found), Vec::new())),
                "{pdk}"
            );
        }
    }
}

#[test]
fn three_passive_rows_keep_a_fill_exclusions_space_across_the_middle() {
    // Two capacitors with a thin row of resistors between them: the
    // resistor's clearance holds them 1.8 um apart, more than their plates'
    // space, but on gf180mcuD less than the 20 um between their NDMY, which
    // they keep unless one `exclude_fill` names both, as across a tie.
    for pdk in PDKS {
        let tech = tech(pdk);
        let built = [mim(&tech), thin_resistor(), mim(&tech)];
        let neighbours = |groups: &[Option<usize>]| {
            let lower = grouped(&tech, &built[..2], &[0], &groups[..2])[1];
            lower + grouped(&tech, &built[1..], &[0], &groups[1..])[1]
        };
        for (groups, merged) in [
            ([None, None, None], false),
            ([Some(0), None, Some(0)], true),
        ] {
            let found = grouped(&tech, &built, &[0, 0], &groups);
            let held = neighbours(&groups);
            assert_eq!(held - 3200, 400 + 2 * 700, "{pdk}");
            // The lower gap stated 1 um wide, more than the resistor's
            // clearance asks: where the bound raised the upper capacitor,
            // each least as the neighbours alone place the rows and the
            // bound given whole; else each as with no gap asked for.
            let placed = grouped(&tech, &built, &[1000, 0], &groups);
            assert_ne!(apart(&placed), apart(&found), "{pdk}");
            let least = least_apart(
                &tech,
                LeastRows::default(),
                &built,
                &placed,
                &[],
                &groups,
                &[],
            );
            if plates_apart(&tech, merged) > held - 3200 {
                assert_eq!(found[2] - 3200, plates_apart(&tech, merged), "{pdk}");
                let alone = vec![
                    grouped(&tech, &built[..2], &[0], &groups[..2])[1],
                    grouped(&tech, &built[1..], &[0], &groups[1..])[1],
                ];
                let bound = Bound {
                    lower: 0,
                    upper: 2,
                    least: found[2],
                };
                assert_eq!(least, Ok((alone, vec![bound])), "{pdk}");
            } else {
                assert_eq!(found[2], held, "{pdk}");
                assert_eq!(least, Ok((apart(&found), Vec::new())), "{pdk}");
            }
        }
    }
}

#[test]
fn a_row_of_cells_keeps_the_rules_from_the_wells_and_implants_as_drawn() {
    // A narrow PMOS row ends a run of a wider one, and a row of cells above
    // it has an n-well near its bottom that faces only the wider row's
    // width: the well drawn across both rows faces it, not the narrow
    // row's own.
    for pdk in PDKS {
        let tech = tech(pdk);
        let wide = bare("pmos", r(-2000, 0, 2000, 500));
        let narrow = bare("pmos", r(-200, 0, 200, 500));
        let well = cells(
            vec![Shape::new("nwell", r(1500, 0, 1900, 300), "")],
            r(-2000, 0, 2000, 1000),
            &[],
        );
        let built = [Stacked::Row(wide), Stacked::Row(narrow.clone()), well];
        let found = native_offsets(&tech, LeastRows::default(), &built, &[0, 0]).expect("placed");
        let reach = enclosure(&tech, "nwell", "diff");
        let drawn_top = found[1] + narrow.active.y1 + reach;
        let space = tech.space("nwell", None).expect("the wells' space");
        assert!(found[2] - drawn_top >= space, "{pdk} {found:?}");
    }
}

#[test]
fn rows_of_cells_keep_every_cut_layer_clear_of_an_array_where_they_stand() {
    // Two gf180mcuD rows of cells with via2 and via3 at the edges that face
    // each other: a 4 by 4 via2 array a side, and via3 2 by 4 a side 15 nm
    // further from the seam, which make an array across it. Placed, no cut
    // layer asks for more where the rows stand, each checked again after
    // the others moved them.
    let tech = tech("gf180mcuD");
    let via2 = tech.cut("via2").expect("via2").clone();
    let via3 = tech.cut("via3").expect("via3").clone();
    let block = |cut: &Cut, wide: i64, tall: i64, top: bool, inset: i64, x: i64| {
        let pitch = cut.size_nm + cut.space_nm;
        let mut vias = Vec::new();
        for i in 0..wide {
            for j in 0..tall {
                let y0 = if top {
                    3000 - inset - cut.size_nm - j * pitch
                } else {
                    inset + j * pitch
                };
                vias.push(Shape::new(
                    &cut.name,
                    r(
                        x + i * pitch,
                        y0,
                        x + i * pitch + cut.size_nm,
                        y0 + cut.size_nm,
                    ),
                    "n",
                ));
            }
        }
        vias
    };
    let row = |top: bool| {
        let mut shapes = block(&via2, 4, 4, top, 0, 0);
        shapes.extend(block(&via3, 2, 4, top, 15, 4000));
        cells(shapes, r(0, 0, 6000, 3000), &[])
    };
    let (below, above) = (row(true), row(false));
    let found = native_offsets(
        &tech,
        LeastRows::default(),
        &[below.clone(), above.clone()],
        &[0],
    )
    .expect("placed");
    let shapes = |c: &Stacked, dy: i64| match c {
        Stacked::Cells(c) => c.raised(dy).shapes,
        _ => unreachable!(),
    };
    assert_eq!(
        array_pass(
            &tech,
            &shapes(&below, 0),
            &shapes(&above, found[1]),
            true,
            false
        )
        .expect("a pass"),
        0
    );
    // The via2 array, nearest the seam, keeps the decks' reach by a grid
    // step, 405 nm (cuts.drc's `missed_via_array_space` grows each via by
    // 0.20 um); the via3 cuts, 30 nm further apart, keep it then too.
    assert_eq!((via2.array_reach_nm, via3.array_reach_nm), (400, 400));
    assert_eq!(found[1] - 3000, 405, "{found:?}");
}

#[test]
fn a_piece_of_metal_is_wide_by_its_box_corner_to_corner_too() {
    // sky130A's m3 is wide from 3.000 um, inclusive, as the DRC package's
    // own deck holds it at sign-off (magic_metal.drc), and its descriptor
    // gives; gf180mcuD's m5 from 10.005 um, past its "wider than 10 um".
    let sky = tech("sky130A");
    let m3 = sky.layer("m3").expect("m3");
    assert_eq!((m3.wide_width_nm, m3.wide_space_nm), (3000, 400));
    assert_eq!(wide_from(&sky, "m3"), Ok(Some(3000)));
    assert_eq!(wide_from(&tech("gf180mcuD"), "m5"), Ok(Some(10005)));
    assert_eq!(wide_from(&sky, "li"), Ok(None));
    assert_eq!(wide_from(&sky, "via3"), Ok(None));
    let of = |shapes: &[(&str, Rect)]| {
        let shapes: Vec<Shape> = shapes
            .iter()
            .map(|(layer, rect)| Shape::new(layer, *rect, "n"))
            .collect();
        wide_metal(&sky, &shapes).expect("pieces")
    };
    // A plate exactly 3 um square, its stub and a pad apart: the plate and
    // its stub are wide metal, the pad isn't.
    let plate = [
        ("m3", r(0, 0, 3000, 3000)),
        ("m3", r(3000, 1000, 4000, 1300)),
        ("m3", r(5000, 0, 5300, 300)),
    ];
    assert_eq!(of(&plate), [400, 400, 0]);
    // Two grid steps under: narrow.
    assert_eq!(of(&[("m3", r(0, 0, 2990, 3000))]), [0]);
    // An L of narrow wires whose box spans 3 um both ways is taken for wide
    // metal, more than the decks ask; joined at a corner too.
    let l = [("m3", r(0, 0, 300, 3000)), ("m3", r(300, 3000, 3000, 3300))];
    assert_eq!(of(&l), [400, 400]);
    // Apart, each piece is narrow; on m2, each is m2's.
    let apart = [("m3", r(0, 0, 300, 3000)), ("m3", r(305, 3000, 3000, 3300))];
    assert_eq!(of(&apart), [0, 0]);
    let m2 = [("m2", r(0, 0, 3000, 3000))];
    assert_eq!(of(&m2), [280]);
    // Pieces: three joined through the middle one, one apart.
    let rects = [
        r(0, 0, 10, 10),
        r(10, 5, 20, 15),
        r(20, 15, 30, 30),
        r(31, 0, 40, 10),
    ];
    let found = pieces(&rects);
    assert!(found[0] == found[1] && found[1] == found[2] && found[3] != found[0]);
}

/// A row's implant and well as far as they reach past its diffusion
/// ([`reaching`]), at the 64-bit edges: each edge exactly at the edge
/// drawn, and a nanometre past it refused as past 64 bits, the implant's
/// below and above an NMOS's diffusion, and the well's beside a PMOS's,
/// where the crate's overflow checks panicked: rows that the rows step,
/// within `REACH`, doesn't give, its refusals held for any caller.
#[test]
fn a_row_reaching_past_64_bits_is_refused() {
    for name in PDKS {
        let tech = tech(name);
        let at = |kind: &str, active: Rect| reaching(&tech, &row(kind, active, Vec::new()));
        let nmos = row("nmos", r(0, 0, 1000, 1000), Vec::new());
        let (below, above) = implant_reach(&tech, &nmos).unwrap();
        let past = Err(Error::past_64_bits());
        let low = i64::MIN + below;
        assert!(at("nmos", r(0, low, 1000, low + 1000)).is_ok(), "{name}");
        assert_eq!(at("nmos", r(0, low - 1, 1000, low + 1000)), past, "{name}");
        let high = i64::MAX - above;
        assert!(at("nmos", r(0, high - 1000, 1000, high)).is_ok(), "{name}");
        assert_eq!(
            at("nmos", r(0, high - 1000, 1000, high + 1)),
            past,
            "{name}"
        );
        let reach = well_reach(&tech, &nmos).unwrap();
        let left = i64::MIN + reach;
        assert!(at("pmos", r(left, 0, left + 1000, 1000)).is_ok(), "{name}");
        assert_eq!(
            at("pmos", r(left - 1, 0, left + 1000, 1000)),
            past,
            "{name}"
        );
    }
}

/// The gaps of `stated`, by gap, bottom up, as the stacking takes them: each
/// one's length in nm, pinned or at least.
fn lengths(stated: &[Gap]) -> Vec<i64> {
    stated
        .iter()
        .map(|g| match g {
            Gap::Pinned(nm) | Gap::AtLeast(nm) => *nm,
        })
        .collect()
}

/// That the rows of `built` as placed at the gaps `stated` (by gap, bottom
/// up) are a point of every floor and bound that [`least_apart`] gives the
/// lowering of them, `groups` their `exclude_fill` groups, where a passive
/// row's bound beyond its neighbour raises a row with no gap stated: each
/// gap at least its least, and at least its stated length, and each bound
/// held; and what it gives. Where none raises a row, the leasts are as they
/// were before passive rows' bounds were the lowering's, as placement places
/// the rows with no gap stated, which this change leaves alone.
fn held_as_placed(
    tech: &Tech,
    built: &[Stacked],
    stated: &[Gap],
    groups: &[Option<usize>],
) -> (Vec<i64>, Vec<i64>, Vec<Bound>) {
    let placed = grouped(tech, built, &lengths(stated), groups);
    let (least, bounds) = least_apart(
        tech,
        LeastRows::default(),
        built,
        &placed,
        &[],
        groups,
        stated,
    )
    .expect("the least");
    let gaps = apart(&placed);
    let zeros = vec![0; gaps.len()];
    let raised = super::stacked(
        tech,
        LeastRows::default(),
        built,
        &zeros,
        &[],
        groups,
        true,
        true,
        None,
    )
    .expect("stacked")
    .beyond;
    if !raised {
        assert_eq!(bounds, [], "{stated:?}");
        return (placed, least, bounds);
    }
    for (k, (&gap, &least)) in gaps.iter().zip(&least).enumerate() {
        assert!(
            gap >= least,
            "gap {k}: {gap} below its least {least}: {gaps:?} {stated:?}"
        );
        if let Gap::AtLeast(nm) = stated[k] {
            let floor = top(of(&built[k])).unwrap() + nm - bottom(of(&built[k + 1])).unwrap();
            assert!(gap >= floor, "gap {k}: {gap} below its stated {floor}");
        }
    }
    for b in &bounds {
        assert!(
            placed[b.upper] - placed[b.lower] >= b.least,
            "{b:?}: {placed:?}"
        );
    }
    (placed, least, bounds)
}

/// A stack, its gaps as stated, by gap, bottom up, and its rows'
/// `exclude_fill` groups.
type Case = (Vec<Stacked>, Vec<Gap>, Vec<Option<usize>>);

#[test]
fn the_rows_as_placed_hold_every_floor_and_bound_that_the_lowering_takes() {
    // Stacks of passive rows, taps, rows in wells, stated gaps and pinned
    // ones: whatever the placement accepted, the floors and the bounds that
    // the lowering takes of it admit, so that a layout that draws where the
    // lowering keeps each gap as placed draws where it keeps the bounds.
    let pmos = |h: i64| Stacked::Row(bare("pmos", r(-2000, 0, 2000, h)));
    for pdk in PDKS {
        let tech = tech(pdk);
        let cases: Vec<Case> = vec![
            (
                vec![mim(&tech), tie(300), mim(&tech)],
                vec![Gap::AtLeast(0), Gap::AtLeast(0)],
                vec![Some(0), None, Some(0)],
            ),
            (
                vec![mim(&tech), tie(300), mim(&tech)],
                vec![Gap::AtLeast(2000), Gap::AtLeast(0)],
                vec![Some(0), None, Some(0)],
            ),
            (
                vec![mim(&tech), tie(300), mim(&tech)],
                vec![Gap::Pinned(0), Gap::AtLeast(300)],
                vec![],
            ),
            (
                vec![mim(&tech), tie(300), mim(&tech)],
                vec![Gap::Pinned(200), Gap::Pinned(200)],
                vec![Some(0), None, Some(0)],
            ),
            (
                vec![mim(&tech), thin_resistor(), mim(&tech)],
                vec![Gap::AtLeast(1000), Gap::AtLeast(0)],
                vec![],
            ),
            (
                vec![mim(&tech), pmos(1000), tie(300), pmos(1000), mim(&tech)],
                vec![Gap::AtLeast(0); 4],
                vec![],
            ),
            (
                vec![mim(&tech), pmos(1000), tie(300), pmos(1000), mim(&tech)],
                vec![
                    Gap::AtLeast(0),
                    Gap::AtLeast(5500),
                    Gap::Pinned(500),
                    Gap::AtLeast(0),
                ],
                vec![],
            ),
            (
                vec![mim(&tech), pmos(1000), tie(300), pmos(1000), mim(&tech)],
                vec![
                    Gap::Pinned(0),
                    Gap::AtLeast(2500),
                    Gap::AtLeast(0),
                    Gap::Pinned(0),
                ],
                vec![],
            ),
        ];
        for (built, stated, groups) in &cases {
            held_as_placed(&tech, built, stated, groups);
        }
    }
}

#[test]
fn a_well_folded_beyond_a_tie_keeps_each_gap_as_placed() {
    // The review's case: two rows in wells across a substrate tie, between
    // two capacitors, the gap below the tie stated 5.5 um and the one above
    // it pinned at 0.5 um. With no gap stated, the stacking keeps the upper
    // well its space from the lower's beyond the tie, which it folds into
    // the gap above the tie; as placed the stated gap below holds it. A least
    // of the gap above with the fold would ask the pinned gap for more than
    // it stands, which the lowering's discovery then held against the pin:
    // so each gap is as placed, and no bound is given, as before passive
    // rows' bounds were the lowering's.
    let tech = tech("gf180mcuD");
    let pmos = |h: i64| Stacked::Row(bare("pmos", r(-2000, 0, 2000, h)));
    let built = [mim(&tech), pmos(1000), tie(300), pmos(1000), mim(&tech)];
    let stated = [
        Gap::AtLeast(0),
        Gap::AtLeast(5500),
        Gap::Pinned(500),
        Gap::AtLeast(0),
    ];
    let gaps = vec![0; 4];
    let with_well = super::stacked(
        &tech,
        LeastRows::default(),
        &built,
        &gaps,
        &[],
        &[],
        false,
        true,
        None,
    )
    .expect("stacked");
    // The fold: the upper well raised above where the tie alone puts it.
    let tie_alone = grouped(&tech, &built[2..4], &[0], &[])[1];
    assert!(
        with_well.offsets[3] - with_well.offsets[2] > tie_alone,
        "{:?} {tie_alone}",
        with_well.offsets
    );
    let (placed, least, bounds) = held_as_placed(&tech, &built, &stated, &[]);
    assert_eq!(least, apart(&placed));
    assert_eq!(bounds, []);
}

#[test]
fn bounds_that_the_stated_gaps_hold_are_given_only_beside_one_that_they_dont() {
    // The two capacitors across the tie, the gap below the tie stated wide
    // enough that, with the gap above at its least, the plates stand their
    // space apart: the floors after the lowering's discovery hold the bound,
    // so none is given, and each gap's least is as placed, as before, which
    // the discovery, holding the leasts alone, keeps then too. With the gap
    // stated narrower, the bound is given, beside the neighbours' leasts.
    for pdk in PDKS {
        let tech = tech(pdk);
        let built = [mim(&tech), tie(300), mim(&tech)];
        let groups = [Some(0), None, Some(0)];
        let (placed, least, bounds) = held_as_placed(
            &tech,
            &built,
            &[Gap::AtLeast(2000), Gap::AtLeast(0)],
            &groups,
        );
        assert_eq!((least, bounds), (apart(&placed), Vec::new()), "{pdk}");
        let (placed, least, bounds) = held_as_placed(
            &tech,
            &built,
            &[Gap::AtLeast(100), Gap::AtLeast(0)],
            &groups,
        );
        assert_eq!(bounds.len(), 1, "{pdk}");
        assert_ne!(least, apart(&placed), "{pdk}");
        // Pinned, as placed: the free gap above may still narrow.
        let (_, _, bounds) =
            held_as_placed(&tech, &built, &[Gap::Pinned(100), Gap::AtLeast(0)], &groups);
        assert_eq!(bounds.len(), 1, "{pdk}");
        let (placed, least, bounds) =
            held_as_placed(&tech, &built, &[Gap::Pinned(100), Gap::Pinned(0)], &groups);
        assert_eq!((least, bounds), (apart(&placed), Vec::new()), "{pdk}");
        // Three capacitors, a tie between each two: the lower bound held by
        // the stated gap below its tie, the upper not. Both are given, as
        // the discovery holds the leasts alone, which hold neither; the
        // lowering gives the held one no level of its preference.
        let three = [mim(&tech), tie(300), mim(&tech), tie(300), mim(&tech)];
        let groups = [Some(0), None, Some(0), None, Some(0)];
        let stated = [
            Gap::AtLeast(2000),
            Gap::AtLeast(0),
            Gap::AtLeast(0),
            Gap::AtLeast(0),
        ];
        let (placed, least, bounds) = held_as_placed(&tech, &three, &stated, &groups);
        let spans: Vec<(usize, usize)> = bounds.iter().map(|b| (b.lower, b.upper)).collect();
        assert_eq!(spans, [(0, 2), (2, 4)], "{pdk}");
        assert_ne!(least, apart(&placed), "{pdk}");
    }
}

/// `built` stacked with `gaps` as [`native_offsets_abutting`] stacks them,
/// each row of cells reading only the rows below within the rules' reach
/// of it (`windowed`, [`Window`]) or every row below: the offsets, which
/// gaps abut, and whether a passive row's bound beyond its neighbour
/// raised a row.
fn stacked_reading(
    tech: &Tech,
    built: &[Stacked],
    gaps: &[i64],
    windowed: bool,
) -> Result<(Vec<i64>, Vec<bool>, bool)> {
    let found = super::stacked(
        tech,
        LeastRows::default(),
        built,
        gaps,
        &[],
        &[],
        true,
        windowed,
        None,
    )?;
    Ok((found.offsets, found.abutted, found.beyond))
}

#[test]
fn a_row_of_cells_reads_only_the_rows_below_within_the_rules_reach() {
    // Forty gf180mcuD rows of cells 2 um tall, m5 at the top and at the
    // bottom of each, in one place across: each stands m5's space across a
    // seam (MT.2b's 600 nm) above the last. Standing on its neighbour, a
    // row reads that neighbour alone; every row below it stands further
    // beneath than any rule of the frame reaches.
    let tech = tech("gf180mcuD");
    let space = m5_at_a_seam(&tech);
    let row = cells(
        vec![
            Shape::new("m5", r(0, 0, 500, 440), "n"),
            Shape::new("m5", r(0, 1560, 500, 2000), "n"),
        ],
        r(0, 0, 6000, 2000),
        &[],
    );
    let built = vec![row; 40];
    let gaps = vec![0; built.len() - 1];
    // Stacked, each row reads its neighbour alone, as the stacking reads
    // each neighbour before `faced`: none twice, where reading every row
    // below reads each pair.
    let (placed, read) = cells_gaps(|| {
        native_offsets_abutting(&tech, LeastRows::default(), &built, &gaps, &[], &[])
    });
    let (found, _) = placed.expect("placed");
    assert_eq!(read, 39);
    let (_, every) = cells_gaps(|| stacked_reading(&tech, &built, &gaps, false));
    assert_eq!(every, 39 + 39 * 40 / 2);
    let step = tech.snap_up(2000 + space).unwrap();
    let expected: Vec<i64> = (0..40).map(|i| i * step).collect();
    assert_eq!(found, expected);
    assert_eq!(
        stacked_reading(&tech, &built, &gaps, false),
        Ok((found.clone(), vec![false; 39], false))
    );
    let window = Window::of(&tech, LeastRows::default(), &built, None).expect("the window");
    assert_eq!(window.reach, space);
    let none: [usize; 0] = [];
    for i in 1..built.len() {
        let below = &found[..i];
        // Where `faced` is given it, its neighbour's rules already kept,
        // the row reads no row below; standing on its neighbour, it reads
        // that neighbour alone; and with no window, every row below.
        let read = |at: i64, window: Option<&Window>| read_below(&built, below, at, false, window);
        assert_eq!(read(found[i], Some(&window)), none, "row {i}");
        assert_eq!(read(found[i - 1] + 2000, Some(&window)), [i - 1], "row {i}");
        assert_eq!(read(found[i], None), (0..i).collect::<Vec<_>>(), "row {i}");
    }
}

#[test]
fn a_row_that_the_window_would_pass_over_is_read_where_its_sums_could_pass_the_reach() {
    // Three gf180mcuD rows of cells, the first's top 502 nm above -REACH in
    // its own coordinates and the third's bottom at 1000 in its: standing
    // the third on the first, as reading the two does, moves it past the
    // reach, which is refused, though the first stands far beneath it. The
    // window reads it, and the stack is refused as reading every row
    // refuses it.
    let tech = tech("gf180mcuD");
    let row = |y0: i64, y1: i64| {
        cells(
            vec![Shape::new("m5", r(0, y0, 500, y1), "n")],
            r(0, y0, 6000, y1),
            &[],
        )
    };
    let built = [row(-REACH + 2, -REACH + 502), row(0, 440), row(1000, 1440)];
    let all = stacked_reading(&tech, &built, &[5000, 1000], false);
    assert!(all.is_err(), "{all:?}");
    assert_eq!(stacked_reading(&tech, &built, &[5000, 1000], true), all);
}

#[test]
fn where_a_rule_that_the_window_reads_fails_every_row_is_read() {
    // gf180mcuD with no least space for m5: a single row of cells of m5
    // reads no rule between two rows, and stands; the window, which reads
    // the rules of every layer of the frame, fails, and the row stands as
    // reading every row stands it.
    let tech = with_layer("gf180mcuD", "m5", |layer| layer.min_space_nm = 0);
    let built = [cells(
        vec![Shape::new("m5", r(0, 0, 500, 440), "n")],
        r(0, 0, 6000, 440),
        &[],
    )];
    assert!(Window::of(&tech, LeastRows::default(), &built, None).is_err());
    let all = stacked_reading(&tech, &built, &[], false);
    assert_eq!(all, Ok((vec![0], Vec::new(), false)));
    assert_eq!(stacked_reading(&tech, &built, &[], true), all);
}

#[test]
fn a_row_of_cells_keeps_the_rules_from_a_row_below_across_a_thin_row_of_any_height() {
    // The three gf180mcuD rows of cells of
    // `a_row_of_cells_keeps_the_rules_from_rows_below_its_neighbour`, m5 in
    // one place across in the first and the third, the middle's m5 far
    // across and as tall as the middle: at every height of the middle, from
    // within m5's space to past it, the third keeps the space from the
    // first, and reads the first as reading every row does.
    let tech = tech("gf180mcuD");
    let space = m5_at_a_seam(&tech);
    let row = |x0: i64, tall: i64| {
        cells(
            vec![Shape::new("m5", r(x0, 0, x0 + 500, tall), "n")],
            r(0, 0, 6000, tall),
            &[],
        )
    };
    for tall in (5..=space + 100).step_by(5) {
        let built = [row(0, 440), row(5000, tall), row(0, 440)];
        let found = stacked_reading(&tech, &built, &[0, 0], true).expect("placed");
        assert_eq!(
            stacked_reading(&tech, &built, &[0, 0], false),
            Ok(found.clone()),
            "{tall}"
        );
        let offsets = found.0;
        assert!(
            offsets[2] - (offsets[0] + 440) >= space,
            "{tall} {offsets:?}"
        );
        assert_eq!(
            offsets[2],
            tech.snap_up(440 + tall.max(space)).unwrap(),
            "{tall}"
        );
    }
}

/// A deterministic stream of numbers, for stacks that a test generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }
}

#[test]
fn reading_only_the_rows_below_within_the_rules_reach_places_every_row_as_reading_all() {
    // Stacks of rows of cells of every height, thin ones among them, their
    // shapes on the PDK's metals and cuts anywhere across and up, ties and
    // passive rows between them, and gaps stated or not: each row stands
    // where reading every row below would put it.
    for pdk in PDKS {
        let tech = tech(pdk);
        let mut layers: Vec<String> = tech
            .pdk()
            .layout
            .layers
            .iter()
            .filter(|l| tech.is_metal(&l.name))
            .map(|l| l.name.clone())
            .collect();
        layers.extend(tech.pdk().layout.cuts.iter().map(|c| c.name.clone()));
        let mut stream = Stream(7);
        let (mut compared, mut passed) = (0, 0);
        for case in 0..150 {
            let count = 3 + stream.below(10);
            let mut built = Vec::new();
            for _ in 0..count {
                let built_row = match stream.below(12) {
                    0 => tie(5 * (20 + stream.below(200))),
                    1 => mim(&tech),
                    2 => thin_resistor(),
                    _ => {
                        let tall = 5 * (4 + stream.below(700));
                        let mut shapes = Vec::new();
                        for _ in 0..1 + stream.below(6) {
                            let layer = &layers[usize::try_from(
                                stream.below(i64::try_from(layers.len()).unwrap()),
                            )
                            .unwrap()];
                            let (wide, high) = match tech.cut(layer) {
                                Ok(cut) => (cut.size_nm, cut.size_nm),
                                Err(_) => {
                                    (5 * (40 + stream.below(400)), 5 * (20 + stream.below(200)))
                                }
                            };
                            let high = high.min(tall);
                            let x0 = 5 * stream.below(1000);
                            let y0 = match stream.below(3) {
                                0 => 0,
                                1 => tall - high,
                                _ => 5 * stream.below((tall - high) / 5 + 1),
                            };
                            shapes.push(Shape::new(layer, r(x0, y0, x0 + wide, y0 + high), "n"));
                        }
                        cells(shapes, r(0, 0, 8000, tall), &[])
                    }
                };
                built.push(built_row);
            }
            let gaps: Vec<i64> = (1..count)
                .map(|_| {
                    if stream.below(3) == 0 {
                        5 * stream.below(400)
                    } else {
                        0
                    }
                })
                .collect();
            let all = stacked_reading(&tech, &built, &gaps, false);
            let near = stacked_reading(&tech, &built, &gaps, true);
            assert_eq!(near, all, "{pdk} case {case}");
            compared += usize::from(all.is_ok());
            // The window stands, and passes over rows where the stack
            // stands, so that the comparison holds of it.
            let window = Window::of(&tech, LeastRows::default(), &built, None)
                .unwrap_or_else(|e| panic!("{pdk} case {case}: {e:?}"));
            if let Ok((found, _, _)) = &all {
                for i in 1..built.len() {
                    let read = |window| read_below(&built, &found[..i], found[i], false, window);
                    passed += read(None).len() - read(Some(&window)).len();
                }
            }
        }
        assert!(compared > 100, "{pdk}: {compared} stacks placed");
        assert!(passed > 100, "{pdk}: {passed} rows passed over");
    }
}

#[test]
fn a_rule_that_only_reading_a_far_row_fails_on_fails_as_reading_it() {
    // sky130A with an undeclared layer that its capacitor's top plate must
    // not straddle: reading two rows of top plates fails on its space,
    // whether or not they are neighbours, and three rows, the outer two of
    // plates, fail as reading every row fails.
    let tech = varied("sky130A", |pdk| {
        let layout = pdk.layout.get_or_insert_default();
        layout.capacitors[0]
            .no_straddle
            .push("undeclared".to_string());
    });
    let plate = tech.pdk().layout.capacitors[0].plate.clone();
    let row = |layer: &str| {
        cells(
            vec![Shape::new(layer, r(0, 0, 500, 1000), "n")],
            r(0, 0, 6000, 1000),
            &[],
        )
    };
    let built = [row(&plate), row("m5"), row(&plate)];
    let all = stacked_reading(&tech, &built, &[10_000, 10_000], false);
    assert!(all.is_err(), "{all:?}");
    assert_eq!(stacked_reading(&tech, &built, &[10_000, 10_000], true), all);
}

#[test]
fn a_cut_s_reach_past_64_bits_reads_every_row() {
    // gf180mcuD with via2's arrays' reach at the most of 64 bits: one row
    // of cells of via2 reads no pair, and stands, as reading every row
    // stands it; the window, which can't hold the reach, reads every row.
    let tech = varied("gf180mcuD", |pdk| {
        let layout = pdk.layout.get_or_insert_default();
        let cut = layout
            .cuts
            .iter_mut()
            .find(|c| c.name == "via2")
            .expect("via2");
        assert!(cut.array_space_nm > 0);
        cut.array_reach_nm = i64::MAX;
    });
    let built = [cells(
        vec![Shape::new("via2", r(0, 0, 260, 260), "n")],
        r(0, 0, 6000, 440),
        &[],
    )];
    assert!(Window::of(&tech, LeastRows::default(), &built, None).is_err());
    let all = stacked_reading(&tech, &built, &[], false);
    assert_eq!(all, Ok((vec![0], Vec::new(), false)));
    assert_eq!(stacked_reading(&tech, &built, &[], true), all);
}

#[test]
fn a_row_whose_shapes_reach_past_the_reach_is_read() {
    // gf180mcuD rows of cells of m5, the fourth reaching to 4500 nm short
    // of 64 bits in its own coordinates: reading it against the first
    // moves its shapes past 64 bits, which ends in a panic, the
    // crate's overflow checks on; the window reads it, as reading every
    // row does, and ends as that ends.
    let tech = tech("gf180mcuD");
    let row = |y0: i64, y1: i64| {
        cells(
            vec![Shape::new("m5", r(0, y0, 500, y1), "n")],
            r(0, y0, 6000, y1),
            &[],
        )
    };
    let built = [
        row(0, 440),
        row(10_000, 10_440),
        row(-440, 0),
        row(0, i64::MAX - 4500),
    ];
    let ends = |windowed: bool| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            stacked_reading(&tech, &built, &[0, 1000, 0], windowed)
        }))
        .map_err(|_| "a panic")
    };
    let all = ends(false);
    assert!(!matches!(all, Ok(Ok(_))), "{all:?}");
    assert_eq!(ends(true), all);
}

#[test]
fn a_row_past_the_reach_reads_every_row_before_the_window_reads_it() {
    // gf180mcuD: two rows of cells and an NMOS row whose diffusion ends at
    // the most of 64 bits, the first gap the placement's reach. Reading
    // every row refuses the gap before it reads the NMOS row, which the
    // window would read first, and panic on its implant; past the reach,
    // it reads every row, and the stack is refused alike.
    let tech = tech("gf180mcuD");
    let cell = || {
        cells(
            vec![Shape::new("m5", r(0, 0, 500, 440), "n")],
            r(0, 0, 6000, 440),
            &[],
        )
    };
    let nmos = Stacked::Row(bare("nmos", r(0, 0, i64::MAX, 500)));
    // The same where only a butted tap of the row reaches 64 bits, which
    // the implant drawn across it reads.
    let mut butted = bare("nmos", r(0, 0, 500, 500));
    butted.butts.push(r(500, 0, i64::MAX, 500));
    for last in [nmos, Stacked::Row(butted)] {
        let built = [cell(), cell(), last];
        let all = stacked_reading(&tech, &built, &[REACH, 0], false);
        assert!(all.is_err(), "{all:?}");
        assert_eq!(stacked_reading(&tech, &built, &[REACH, 0], true), all);
    }
}

#[test]
fn a_drawing_s_clearance_past_the_reach_reads_every_row() {
    // gf180mcuD: a row of cells of m5, an empty row of cells and a drawing
    // of m5 whose clearance is the least of 64 bits. Reading every row
    // reads the first against the drawing, whose clearance less a space
    // passes 64 bits and panics, the crate's overflow checks on; the
    // window, past the reach, reads every row, and ends alike.
    let tech = tech("gf180mcuD");
    let built = [
        cells(
            vec![Shape::new("m5", r(0, 0, 500, 300), "n")],
            r(0, 0, 6000, 440),
            &[],
        ),
        cells(Vec::new(), r(0, 0, 6000, 440), &[]),
        Stacked::Drawing(Drawing {
            shapes: vec![Shape::new("m5", r(0, 0, 500, 440), "n")],
            terminals: Vec::new(),
            turnable: false,
            clearance: i64::MIN,
            sized: Vec::new(),
            units: Vec::new(),
        }),
    ];
    let ends = |windowed: bool| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            stacked_reading(&tech, &built, &[10_000, 10_000], windowed)
        }))
        .map_err(|_| "a panic")
    };
    let all = ends(false);
    assert!(!matches!(all, Ok(Ok(_))), "{all:?}");
    assert_eq!(ends(true), all);
}

#[test]
fn rows_of_cells_above_a_tie_read_only_the_rows_below_within_the_rules_reach() {
    // A substrate tie under forty gf180mcuD rows of cells 2 um tall, m5 at
    // their tops and bottoms: the frame's rows of taps give its implant as
    // drawn across them (`Across`), and its rows of cells still read only
    // the rows near each, through the stacking's entry, standing where
    // reading every row stands them.
    let tech = tech("gf180mcuD");
    let row = cells(
        vec![
            Shape::new("m5", r(0, 0, 500, 440), "n"),
            Shape::new("m5", r(0, 1560, 500, 2000), "n"),
        ],
        r(0, 0, 6000, 2000),
        &[],
    );
    let mut built = vec![tie(500)];
    built.extend(vec![row; 40]);
    let gaps = vec![0; built.len() - 1];
    let (placed, read) = cells_gaps(|| {
        native_offsets_abutting(&tech, LeastRows::default(), &built, &gaps, &[], &[])
    });
    let (every, all) = cells_gaps(|| stacked_reading(&tech, &built, &gaps, false));
    assert_eq!(
        placed.map(|(offsets, _)| offsets),
        every.map(|(offsets, _, _)| offsets)
    );
    assert_eq!(all, 40 + 40 * 41 / 2);
    assert!(read <= 2 * 40, "{read} reads");
}

#[test]
fn beside_another_frame_a_row_of_cells_keeps_what_cells_side_by_side_keep() {
    // Frames side by side keep a row of cells' cells' shapes from the other
    // frame's as cells side by side and a row of cells stacked with other
    // rows keep theirs (placed::cell_rules): the seam's table between their
    // layers beyond the rules between any two shapes; two fill markers of
    // one `exclude_fill` group none; and a row's implant out of the cells'
    // box.
    use placed::facing::{Frame, Row, clearance};
    fn shape<'a>(layer: &'a str, rect: Rect) -> spacing::Shape<'a> {
        spacing::Shape {
            layer,
            rect,
            net: "",
        }
    }
    /// A frame of one row, `name`, a row of cells where `cells`, drawing
    /// `shapes`, each of the group of `groups`.
    fn frame<'a>(
        name: &'a str,
        cells: bool,
        envelope: Rect,
        shapes: Vec<spacing::Shape<'a>>,
        groups: Vec<Option<usize>>,
    ) -> Frame<'a> {
        Frame {
            rows: vec![Row {
                name,
                offset: 0,
                envelope,
                clearance: 0,
                cells,
            }],
            owners: vec![Some(name); shapes.len()],
            edges: vec![None; shapes.len()],
            shapes,
            groups,
            device_class: None,
            mixed: None,
        }
    }
    for pdk in PDKS {
        let tech = tech(pdk);
        let need = |left: &Frame<'_>, right: &Frame<'_>| {
            clearance(
                &tech,
                LeastRows::default(),
                std::slice::from_ref(left),
                right,
            )
            .expect("the rules")
        };
        // m1 left of x = 0 and m1 right of it, in a row of cells or not.
        let left = |cells: bool| {
            let box_ = r(-1000, 0, 0, 1000);
            frame("stages", cells, box_, vec![shape("m1", box_)], Vec::new())
        };
        let right = frame(
            "ground",
            false,
            r(0, 0, 1000, 1000),
            vec![shape("m1", r(0, 0, 1000, 1000))],
            Vec::new(),
        );
        let plain = need(&left(false), &right);
        let present: BTreeSet<&str> = ["m1"].into();
        let table = crate::seams::space(&tech, LeastRows::default(), "m1", "m1", &present)
            .expect("the table");
        assert_eq!(need(&left(true), &right), plain.max(table), "{pdk}");
        assert!(table > plain, "{pdk}: the table holds wide metal's space");
        // A tap row's n+ implant, which no row owns, 200 nm into the cells'
        // box, and no other shape near: kept out of it.
        let implant = Frame {
            rows: vec![Row {
                name: "ground",
                offset: 0,
                envelope: r(0, 0, 1000, 1000),
                clearance: 0,
                cells: false,
            }],
            shapes: vec![shape("nplus", r(-200, 0, 800, 1000))],
            owners: vec![None],
            edges: vec![Some((
                ("ground".to_string(), 0),
                ("ground".to_string(), 1000),
            ))],
            groups: Vec::new(),
            device_class: None,
            mixed: None,
        };
        let empty = frame("stages", true, r(-1000, 0, 0, 1000), Vec::new(), Vec::new());
        assert_eq!(need(&empty, &implant), 200, "{pdk}");
        // Two fill markers of cells, of one group or of two, keep the whole
        // space across frames, as a statement's members stand in one frame
        // (native/frames.rs's `one_frame_each`); two stated areas, which no
        // rule of their layer spaces, none.
        let Some((marker, stated, space)) = placed::cell_rules::fill_exclusion(&tech) else {
            continue;
        };
        let apart = |layer: &str, group: usize| {
            let a = frame(
                "stages",
                true,
                r(-1000, 0, 0, 1000),
                vec![shape(layer, r(-1000, 0, 0, 1000))],
                vec![Some(0)],
            );
            let b = frame(
                "arrays",
                true,
                r(0, 0, 1000, 1000),
                vec![shape(layer, r(0, 0, 1000, 1000))],
                vec![Some(group)],
            );
            need(&a, &b)
        };
        assert_eq!(
            (apart(marker, 0), apart(marker, 1)),
            (space, space),
            "{pdk}"
        );
        assert_eq!((apart(stated, 0), apart(stated, 1)), (0, 0), "{pdk}");
    }
}

#[test]
fn a_groups_areas_in_two_rows_keep_another_frames_fill_exclusion_across_whatever_their_heights() {
    // gf180mcuD: a frame's two rows of cells, each with a stated area of one
    // `exclude_fill` group, one 5 um square over a 40 um bar, over which the
    // group's statement draws one box, which grows up as a lowering raises
    // the square's row; another frame's marker 70 um below them, which faces
    // neither where they stand. It keeps the fill exclusion's space from the
    // band of the areas across alone, whatever the rows' heights, so the
    // placement stands it 20 um from the bar's end and the lowering keeps it
    // so (layout_library.md, "Frames side by side keep each `exclude_fill`'s
    // members in one frame, ..."); a group's areas in one row are no band.
    use placed::facing::{Frame, Row, clearance, facing};
    let tech = tech("gf180mcuD");
    let (marker, stated, space) =
        placed::cell_rules::fill_exclusion(&tech).expect("a fill exclusion");
    let (square, bar) = (r(0, 20_000, 5_000, 25_000), r(0, 0, 40_000, 5_000));
    let row = |name: &'static str, envelope: Rect| Row {
        name,
        offset: 0,
        envelope,
        clearance: 0,
        cells: true,
    };
    let left = |rows: [&'static str; 2]| Frame {
        rows: vec![row(rows[0], square), row(rows[1], bar)],
        shapes: vec![
            spacing::Shape {
                layer: stated,
                rect: square,
                net: "",
            },
            spacing::Shape {
                layer: stated,
                rect: bar,
                net: "",
            },
        ],
        owners: vec![Some(rows[0]), Some(rows[1])],
        edges: vec![None, None],
        groups: vec![Some(0), Some(0)],
        device_class: None,
        mixed: None,
    };
    let low = r(41_000, -75_000, 46_000, -70_000);
    let right = Frame {
        rows: vec![row("tie", low)],
        shapes: vec![spacing::Shape {
            layer: marker,
            rect: low,
            net: "",
        }],
        owners: vec![Some("tie")],
        edges: vec![None],
        groups: Vec::new(),
        device_class: None,
        mixed: None,
    };
    let two = [left(["upper", "lower"])];
    assert_eq!(
        clearance(&tech, LeastRows::default(), &two, &right),
        Ok(bar.x1 + space - low.x0)
    );
    let found = facing(&tech, LeastRows::default(), &two, &right, 0).expect("rules");
    let [pair] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(pair.across, "{pair:?}");
    assert_eq!((pair.left.x0, pair.left.x1, pair.space), (0, bar.x1, space));
    // The two areas in one row: its box moves with the row, no band.
    let one = [Frame {
        owners: vec![Some("upper"), Some("upper")],
        ..left(["upper", "upper"])
    }];
    assert_eq!(clearance(&tech, LeastRows::default(), &one, &right), Ok(0));
}

#[test]
fn beside_another_frame_the_seams_table_reads_the_layers_of_the_two_facing_rows() {
    // gf180mcuD's seam's table holds poly 600 nm from poly where either
    // side draws a resistor's marker (res_mk): a row of cells' poly 300 nm
    // left of another frame's row's keeps it where that row draws the
    // marker, 100 um above, as cells side by side and a row of cells and a
    // row stacked read the layers of the two that face; but not where
    // another row of the frame draws it, as far away.
    use placed::facing::{Frame, Row, clearance};
    let tech = tech("gf180mcuD");
    let shape = |layer: &'static str, rect: Rect| spacing::Shape {
        layer,
        rect,
        net: "",
    };
    let row = |name: &'static str, cells: bool, envelope: Rect| Row {
        name,
        offset: 0,
        envelope,
        clearance: 0,
        cells,
    };
    let poly = r(0, 0, 1000, 1000);
    let left = Frame {
        rows: vec![row("stages", true, poly)],
        shapes: vec![shape("poly", poly)],
        owners: vec![Some("stages")],
        edges: vec![None],
        groups: Vec::new(),
        device_class: None,
        mixed: None,
    };
    let (near, far) = (r(1300, 0, 2300, 1000), r(1300, 100_000, 2300, 101_000));
    // The marker of `owner`, a row of the right frame.
    let right = |owner: &'static str| Frame {
        rows: vec![
            row("loads", false, r(1300, 0, 2300, 101_000)),
            row("resistor", false, far),
        ],
        shapes: vec![shape("poly", near), shape("res_mk", far)],
        owners: vec![Some("loads"), Some(owner)],
        edges: vec![None, None],
        groups: Vec::new(),
        device_class: None,
        mixed: None,
    };
    let need = |right: &Frame<'_>| {
        clearance(
            &tech,
            LeastRows::default(),
            std::slice::from_ref(&left),
            right,
        )
        .expect("the rules")
    };
    assert_eq!(need(&right("loads")), 1000 + 600 - 1300);
    assert_eq!(need(&right("resistor")), 0);
}
