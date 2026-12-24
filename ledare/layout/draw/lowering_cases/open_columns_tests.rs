// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the wires and the straps that a diagram gives a column whose side
//! of their contacts is open (stick_format.md, "Where the joins stand";
//! stick/expansion/run/open.rs), and of a strap whose rail is written last,
//! after a group: the expansion's fixtures of each that can be drawn, placed on
//! real rows on both PDKs, expanded, lowered through production `draw_lowering`
//! and finished, whose connectivity finds no open and no short, and those of
//! rows alone checked by DRC. The run of each ends at its outermost via, or no
//! farther past it than its layer's least area asks, where nothing holds its end,
//! and two columns of one stand in the order of `columns`.

use std::collections::BTreeSet;
use std::ffi::OsStr;

use expansion_cases::{LoweredFixture, PDKS};
use graph_rust_proto::ledare::routing::node;

/// The fixtures whose cells' own layouts aren't in the library that the DRC
/// would read, so that `finish` alone checks them.
const CELLS: [&str; 3] = ["open_cells", "open_strap_rail", "strap_rail_last"];

/// The fixtures whose wire on `t_tail` lists `x` and `y`, which `columns` writes
/// in that order.
const ORDERED: [&str; 3] = [
    "open_beside_among",
    "open_layers_among",
    "open_layers_plain",
];

/// The fixtures, each with whether its rows are mirrored.
const FIXTURES: [(&str, bool); 16] = [
    ("open_beside_among", false),
    ("open_beside_known", false),
    ("open_cells", false),
    ("open_contacts", false),
    ("open_exported", false),
    ("open_frames", false),
    ("open_free_ends", true),
    ("open_gates_mirrored", true),
    ("open_groups", false),
    ("open_layers_among", false),
    ("open_layers_plain", false),
    ("open_parts", true),
    ("open_strap", false),
    ("open_strap_rail", false),
    ("open_to_edges", false),
    ("strap_rail_last", false),
];

/// The DRC's count of violations of the mandatory rules in `lowered`, finished.
fn violations(lowered: &LoweredFixture, name: &str) -> i64 {
    let tech = &lowered.inputs.tech;
    let library = cell_rust_proto::ledare::Library {
        cells: vec![draw_finishing::cell_message(name, &lowered.drawing.cell)],
        top: name.into(),
        pdk: tech.pdk().name.clone(),
        ..Default::default()
    };
    drc_cases::mandatory(drc_cases::violations(
        tech,
        &library,
        name,
        &drc_cases::program(),
        &drc_cases::outputs(&tech.pdk().name),
    ))
    .violations
}

/// `lowered` finished as the drawing step finishes it, whose connectivity finds
/// no open and no short. The fixtures' block has ports that these diagrams pin
/// nowhere, which `finish` refuses alone.
fn finished(label: &str, lowered: &mut LoweredFixture) {
    let name = format!("{label}.stk");
    let said = draw_lowering::Said {
        block: "fixture",
        name: &name,
        path: OsStr::new(&name),
        script: false,
    };
    draw_lowering::applied::said(
        &mut lowered.drawing,
        &lowered.inputs,
        &lowered.expanded,
        &said,
    )
    .unwrap_or_else(|r| panic!("{label}: said: {}", r.failure.said()));
    let (checked, failure) = draw_finishing::checked(&mut lowered.drawing, &mut lowered.inputs);
    if let Some(failure) = failure {
        panic!("{label}: finish failed: {}", failure.said());
    }
    if let Some(refusal) = &checked.refusal {
        let words = refusal.to_lowercase();
        assert!(
            !words.contains("short") && !words.contains("open"),
            "{label}: finish found the routing's nets apart or joined: {refusal}"
        );
    }
}

/// A free end of a run that nothing holds: its name, its layer, its x, and the
/// vias on the run, each with its x, left to right.
struct Open<'l> {
    name: &'l str,
    layer: &'l str,
    x: i64,
    vias: Vec<(i64, &'l str)>,
}

/// The free ends of `lowered`'s runs that nothing holds: no symmetry statement's
/// image, and no contact of a pair that the run ends at.
fn open_ends(lowered: &LoweredFixture) -> Vec<Open<'_>> {
    let at = lowered.points();
    let mut found = Vec::new();
    for n in &lowered.graph.nodes {
        let Some(node::Kind::Junction(end)) = &n.kind else {
            continue;
        };
        let free = [".left", ".right"]
            .iter()
            .any(|side| end.name.ends_with(side));
        let held =
            (lowered.graph.distances.iter()).any(|d| d.first == end.name || d.second == end.name);
        if end.reaching || !free || held {
            continue;
        }
        // The nodes of the run, by its pieces, and the vias that land on it.
        let mut run = BTreeSet::from([end.name.as_str()]);
        loop {
            let before = run.len();
            for s in lowered
                .graph
                .segments
                .iter()
                .filter(|s| s.layer == end.layer)
            {
                if run.contains(s.start.as_str()) || run.contains(s.end.as_str()) {
                    run.extend([s.start.as_str(), s.end.as_str()]);
                }
            }
            if run.len() == before {
                break;
            }
        }
        let mut vias: Vec<(i64, &str)> = (lowered.graph.nodes.iter())
            .filter_map(|n| match &n.kind {
                Some(node::Kind::Via(via)) => Some(via),
                _ => None,
            })
            .filter(|via| {
                let on = via.on.as_option().map(|on| on.first.as_str());
                run.contains(via.name.as_str()) || on.is_some_and(|on| run.contains(on))
            })
            .map(|via| (at[via.name.as_str()].0, via.name.as_str()))
            .collect();
        vias.sort_unstable();
        found.push(Open {
            name: &end.name,
            layer: &end.layer,
            x: at[end.name.as_str()].0,
            vias,
        });
    }
    found
}

/// How far across a run an end pad of one cut reaches on gf180mcuD, the one PDK
/// whose guideline asks for them.
const END_PAD: i64 = 460;

/// What is wrong with an open end of `lowered`, in words: that it stands farther
/// past the outermost via of its run than the least area of its layer asks of the
/// whole run; or that the via's room, where the PDK's guideline asks one, is less
/// than the end pad that G13 draws at the end of a line, as the run ends at the
/// via (lowering's graph_footprints/end_rooms.rs, `open_end`).
fn wrong(lowered: &LoweredFixture) -> Vec<String> {
    let pdk = lowered.inputs.tech.pdk();
    let mut found = Vec::new();
    for Open {
        name,
        layer,
        x,
        vias,
    } in open_ends(lowered)
    {
        let (least, most) = (vias[0].0, vias[vias.len() - 1].0);
        let on = pdk
            .layout
            .layers
            .iter()
            .find(|l| l.name == layer)
            .expect("the layer");
        let area = on.min_area_nm2 / on.min_width_nm.max(1) + 1;
        let slack = (area - (most - least)).max(2 * pdk.grid_nm);
        if x < least - slack || x > most + slack {
            found.push(format!("{name} at {x}, its vias from {least} to {most}"));
        }
        let outermost = if name.ends_with(".left") {
            vias[0]
        } else {
            vias[vias.len() - 1]
        }
        .1;
        for room in lowered
            .drawn
            .end_rooms
            .iter()
            .filter(|r| r.owner == outermost)
        {
            let shape = room.shape.as_option().expect("a shape");
            let across = shape.rect.as_option().map_or(0, |r| r.y1 - r.y0);
            if shape.layer == layer && across < END_PAD {
                found.push(format!(
                    "{outermost}'s room at {name} is {across} nm across"
                ));
            }
        }
    }
    found
}

#[test]
fn a_column_with_an_open_side_draws_on_both_pdks() {
    let mut failed = Vec::new();
    for (fixture, mirrored) in FIXTURES {
        for pdk in PDKS {
            let label = format!("{fixture}_{pdk}");
            let mut lowered = match LoweredFixture::lower(fixture, pdk, mirrored) {
                Ok(lowered) => lowered,
                Err(e) => {
                    failed.push(format!("{label}: {}", e.refusal.failure.said()));
                    continue;
                }
            };
            failed.extend(
                wrong(&lowered)
                    .iter()
                    .map(|said| format!("{label}: {said}")),
            );
            if ORDERED.contains(&fixture) {
                let at = lowered.points();
                let (x, y) = (at["x@t_tail"].0, at["y@t_tail"].0);
                if x >= y {
                    failed.push(format!("{label}: `x` at {x} isn't left of `y` at {y}"));
                }
            }
            finished(&label, &mut lowered);
            if CELLS.contains(&fixture) {
                continue;
            }
            let found = violations(&lowered, &label);
            if found != 0 {
                failed.push(format!("{label}: {found} DRC violations"));
            }
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}
