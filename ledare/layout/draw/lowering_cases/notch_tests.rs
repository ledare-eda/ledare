// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! notch_test.py's tests (notch.rs): the fill closes the notches beside the
//! m2 run between two near pads, and `finish` names the notches that
//! nothing fills.

use buffa::Message;
use geometry::{Rect, covered};
use lowering_cases::drawn;
use lowering_rust_proto::ledare::lowering;
use rows_cases::notch::{PDKS, finished, lowered};
use tech::Tech;

/// What a drawing drew on m2, each shape by its owner.
fn on_m2(result: &lowering::Result) -> Vec<(String, Rect)> {
    drawn(result)
        .shapes
        .iter()
        .filter(|o| o.shape.layer == "m2")
        .map(|o| {
            let r = o.shape.rect.as_option().cloned().unwrap_or_default();
            (o.owner.clone(), Rect::new(r.x0, r.y0, r.x1, r.y1))
        })
        .collect()
}

/// On gf180mcuD the via2s' m2 pads, 0.38 um wide, stand 0.18 um apart,
/// under m2's 0.28 um, over the via1's two cuts, and the run between them
/// is less tall than they are: the lowering fills the gap across their
/// height, and the cell finishes. On sky130A they stand further apart than
/// m2's space, and nothing is filled.
#[test]
fn the_fill_closes_the_notches_beside_the_run_between() {
    for (pdk, near) in PDKS.into_iter().zip([true, false]) {
        let tech = Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("rules");
        let mut case = lowered(pdk);
        let m2 = on_m2(&case.result);
        let one = |owner: &str| -> Rect {
            let found: Vec<Rect> = m2
                .iter()
                .filter(|(o, _)| o == owner)
                .map(|(_, r)| *r)
                .collect();
            let [r] = found[..] else {
                panic!("{pdk}: one m2 pad of {owner}: {found:?}");
            };
            r
        };
        let (left, right) = (one("left"), one("right"));
        let gap = right.x0 - left.x1;
        assert_eq!(
            gap < tech.space("m2", None).expect("m2's space"),
            near,
            "{pdk}: {gap}"
        );
        let fills: Vec<Rect> = m2
            .iter()
            .filter(|(o, _)| o.starts_with("$pad_join:"))
            .map(|(_, r)| *r)
            .collect();
        let result = case.result.clone();
        assert_eq!(
            finished(&mut case, &result),
            Ok(()),
            "{pdk}: the cell finishes"
        );
        if !near {
            assert!(fills.is_empty(), "{pdk}: {fills:?}");
            continue;
        }
        assert_eq!(gap, 180);
        // The via1's two cuts stand between the two pads' outer edges, where
        // the solve places them in their window.
        let cuts: Vec<Rect> = drawn(&case.result)
            .shapes
            .iter()
            .filter(|o| o.shape.layer == "via1")
            .map(|o| {
                let r = o.shape.rect.as_option().cloned().unwrap_or_default();
                Rect::new(r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        for cut in &cuts {
            assert!(left.x0 <= cut.x0 && cut.x1 <= right.x1, "{cut:?}");
        }
        let strip = Rect::new(
            left.x1,
            left.y0.max(right.y0),
            right.x0,
            left.y1.min(right.y1),
        );
        let others: Vec<Rect> = m2
            .iter()
            .filter(|(o, _)| !o.starts_with("$pad_join:"))
            .map(|(_, r)| *r)
            .collect();
        let held = covered(&strip, others.iter().map(|r| Ok::<Rect, ()>(*r))).expect("read");
        assert!(!held, "the strip isn't the pads' or the run's");
        // The strip between them alone: the gap between the via1's pad and
        // the right one, side by side on the run, is the run's metal's,
        // which takes no fill.
        assert_eq!(fills, vec![strip]);
    }
}

/// The drawing without its fills, as the layout applies it: finish fails
/// where the gap is open, as DRC's M2.2a would, in the Python's words
/// whole, read at the base.
#[test]
fn finish_names_the_notches_that_nothing_fills() {
    let mut case = lowered("gf180mcuD");
    let mut result = case.result.clone();
    let Some(lowering::__buffa::oneof::result::Result::Drawn(drawn)) = &mut result.result else {
        panic!("its first request draws: {result:?}");
    };
    let before = drawn.shapes.len();
    drawn.shapes.retain(|o| !o.owner.starts_with("$pad_join:"));
    assert!(drawn.shapes.len() < before, "the drawing's fills");
    let result = lowering::Result::decode_from_slice(&result.encode_to_vec()).expect("a result");
    let words = finished(&mut case, &result).expect_err("finish refuses the open notches");
    assert_eq!(
        words,
        "facing_pads_2bcbd6af5184:\n  n leaves a gap narrower than m2's space, 0.28 um: m2 \
         (-0.47, 8.22)-(-0.09, 9.02) um and m2 (0.09, 8.22)-(0.47, 9.02) um face each other \
         0.18 um apart, and the metal between them, (-0.09, 8.22)-(0.09, 9.02) um, isn't all \
         drawn, which DRC finds as a notch or a space\n\nRows:\nNative rows (top to bottom):\n\
         resistors('R0', name='r0', tap='down'): active y = -1.68 to 6.62 um\nminimum gaps (nm): ()"
    );
}
