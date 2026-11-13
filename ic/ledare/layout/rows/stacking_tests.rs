//! What stacking_test.py, which tests the stacking through stacking.py,
//! doesn't reach: the gap between diffusions that the rows' heads ask
//! (`active_gap`), which it once called by its private name, and the
//! words where no rows are stacked.

use super::*;
use crate::fixtures::{r, row, varied};

/// Contacts inside one head's poly.
fn head(contact: Rect) -> Vec<Shape> {
    vec![
        Shape::new("poly", contact.grown(50, 50).unwrap(), ""),
        Shape::new("contact", contact, ""),
    ]
}

#[test]
fn gate_contacts_need_no_extra_space_from_nplus() {
    // Only p+ implant keeps off poly contacts: an n+ neighbour's diffusion
    // needs the same gap with and without the rule.
    let tech = varied("sky130A", |_| {});
    let without = varied("sky130A", |pdk| {
        pdk.layout
            .get_or_insert_default()
            .mos
            .get_or_insert_default()
            .poly_contact_to_pplus_nm = 0;
    });
    let active = r(-500, 0, 500, 1000);
    for kind in ["nmos", "pmos"] {
        for other in ["nmos", "ntap"] {
            for up in [false, true] {
                let contact = if up {
                    r(-85, 2000, 85, 2170)
                } else {
                    r(-85, -1170, 85, -1000)
                };
                let heads = row(kind, active, head(contact));
                let neighbour = row(other, active, Vec::new());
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
fn no_rows_need_a_gap_none_has() {
    // Python's `(0,) * (len(built) - 1)` for no rows is no gap, which
    // native_offsets refuses.
    let tech = varied("sky130A", |_| {});
    let refused = Err(Error::value(
        "one gap is required between each pair of native rows",
    ));
    assert_eq!(least_apart(&tech, LeastRows::default(), &[]), refused);
    assert_eq!(
        native_offsets(&tech, LeastRows::default(), &[], &[]),
        refused
    );
    let one = [Stacked::Row(row("nmos", r(0, 0, 1000, 1000), Vec::new()))];
    assert_eq!(
        least_apart(&tech, LeastRows::default(), &one),
        Ok(Vec::new())
    );
}
