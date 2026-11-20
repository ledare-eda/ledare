//! The rows placed one above the other ([`native_offsets`]), and their
//! implants and wells ([`edged`], [`wells`]), on
//! rows made for each test; the gap between diffusions that the rows'
//! heads ask ([`active_gap`]), and the words where no rows are stacked.
//! That placed rows hold the clearance of gate contacts and the implants'
//! enclosures, through the whole placement, is rows/native_test.py's.

use super::*;
use crate::fixtures::{PDKS, r, row, tech, varied};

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
    let refused = Err(Error::value(
        "one gap is required between each pair of native rows",
    ));
    assert_eq!(least_apart(&tech, LeastRows::default(), &[]), refused);
    assert_eq!(
        native_offsets(&tech, LeastRows::default(), &[], &[]),
        refused
    );
    let one = [Stacked::Row(bare("nmos", r(0, 0, 1000, 1000)))];
    assert_eq!(
        least_apart(&tech, LeastRows::default(), &one),
        Ok(Vec::new())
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
