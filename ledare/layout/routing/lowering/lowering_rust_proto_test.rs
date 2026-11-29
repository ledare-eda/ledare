// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That lowering_rust_proto decodes testdata/drawing.txtpb, a drawing request
//! with its first request and its decision, which Python encoded in the
//! build, and encodes it back to the same bytes.

use buffa::Message;
use circuit_rust_proto::ledare::port;
use lowering_rust_proto::ledare::lowering::{Drawing, cut_choice, request};

const DRAWING: &[u8] = include_bytes!(env!("DRAWING"));

fn drawing() -> Drawing {
    Drawing::decode_from_slice(DRAWING).expect("the drawing decodes")
}

#[test]
fn decodes_the_first_request() {
    let drawing = drawing();
    let first = drawing.first.as_option().expect("the first request is set");
    assert_eq!(
        first.completion.as_known(),
        Some(request::Completion::REVERSED)
    );
    assert!(first.widen);
    let circuit = first.circuit.as_option().expect("the circuit is set");
    assert_eq!(circuit.edges[1].port, "b");
    assert_eq!(circuit.edges[1].edge.as_known(), Some(port::Edge::RIGHT));
    let placed = first.placed.as_option().expect("the placed is set");
    let abutting: Vec<_> = placed.abutting.iter().map(|e| e.as_known()).collect();
    assert_eq!(abutting, [Some(port::Edge::TOP), Some(port::Edge::LEFT)]);
    assert_eq!(placed.pin_positions[0].port, "b");
    assert!(placed.native_rows.as_option().is_some());
    assert_eq!(first.stated.len(), 2);
    assert_eq!(first.pins[1].name, "pb");
    let objects = first.objects.as_option().expect("the objects are set");
    assert_eq!(objects.objects[1].spaces[0].nm, 230);
}

#[test]
fn decodes_the_decision() {
    let drawing = drawing();
    let decision = drawing.decision.as_option().expect("the decision is set");
    let rows: Vec<(&str, i64)> = decision
        .row_offsets
        .iter()
        .map(|o| (o.row.as_str(), o.offset))
        .collect();
    assert_eq!(rows, [("upper", 1520)]);
    // Of no frame, as the rows stand in none.
    assert!(decision.frame_offsets.is_empty());
    assert_eq!(decision.gaps, [1400, 0]);
    let clusters = decision.clusters.as_option().expect("the clusters are set");
    assert_eq!(clusters.gaps[0].past, 405);
    assert_eq!(
        clusters.before[0].holders,
        ["existing geometry", "row.upper"]
    );
    let band = decision.crossings[1]
        .band
        .as_option()
        .expect("the band is set");
    assert_eq!((band.y0, band.y1), (0, 280));
    let (v, u) = (&decision.choices[0], &decision.choices[1]);
    assert_eq!(v.axis.as_deref(), Some("x"));
    assert_eq!(v.line, None);
    assert_eq!(u.axis, None);
    assert_eq!(u.line.as_deref(), Some("y"));
    assert_eq!(
        v.options[1].ways[0].way.as_known(),
        Some(cut_choice::Way::ONE_CUT)
    );
    let passes = &decision
        .discovery
        .as_option()
        .expect("the discovery is set")
        .passes;
    let found: Vec<(bool, bool)> = passes
        .iter()
        .map(|f| {
            (
                f.clusters.as_option().is_some(),
                f.candidates.as_option().is_some(),
            )
        })
        .collect();
    assert_eq!(found, [(false, true), (true, true), (false, false)]);
}

#[test]
fn encodes_the_same_bytes() {
    assert_eq!(drawing().encode_to_vec(), DRAWING);
}
