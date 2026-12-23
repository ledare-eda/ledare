// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use graph_rust_proto::ledare::routing::correspondence;

use crate::run;
use crate::testing::{BOUND, ROWS, dac_inputs, error, inputs, program};

/// The error of `routing`, after the rows that every test places, the
/// pair's input gates, `inp` and `inn`, a junction `j`, two vias `a` and
/// `b`, a stub between them and a boundary at each side edge, without its
/// place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n[inp] = gate(pair, net(\"inp\"))\n[inn] = gate(pair, net(\"inn\"))\n\
         j = junction(\"j\", layer = \"m3\")\n\
         a = via(\"a\", bottom = \"m2\", top = \"m3\")\n\
         b = via(\"b\", bottom = \"m2\", top = \"m3\")\n\
         stub = segment(\"stub\", a, b, layer = \"m3\", direction = \"right\")\n\
         left = boundary(\"left\", layer = \"m3\", side = \"left\")\n\
         right = boundary(\"right\", layer = \"m3\", side = \"right\")\n\
         {routing}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_correspondence_refuses_its_arguments_in_its_words() {
    for (routing, message) in [
        (
            "correspondence(\"c\", [(a, b)], kind = \"turn\", about = (inp, inn))",
            "`kind` is \"turn\": \"mirror_x\", \"mirror_y\" or \"half_turn\", Stick's words for \
             symmetry",
        ),
        (
            "correspondence(\"c\", (a, b), kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` is a tuple: a list of pairs, each a tuple of two nodes that are images, a \
             node and itself for one on the centre, each a node of the graph, a route point, a \
             junction, a via or a boundary",
        ),
        (
            "correspondence(\"c\", [a], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` holds a via: a list of pairs, each a tuple of two nodes that are images, a \
             node and itself for one on the centre, each a node of the graph, a route point, a \
             junction, a via or a boundary",
        ),
        (
            "correspondence(\"c\", [(a, stub)], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` is the segment `stub`: a list of pairs, each a tuple of two nodes that are \
             images, a node and itself for one on the centre, each a node of the graph, a \
             route point, a junction, a via or a boundary",
        ),
        (
            "correspondence(\"c\", [(left, j)], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` pairs `left` and `j`: a boundary's image under mirror_x is a boundary, at \
             the edge that it mirrors to",
        ),
        (
            "correspondence(\"c\", [(left, left)], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` pairs the boundaries `left`, at the left edge, and `left`, at the left \
             edge: a boundary's image under mirror_x is at the right edge",
        ),
        (
            "correspondence(\"c\", [(a, b), (b, a)], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` pairs `b` and `a` twice",
        ),
        (
            "correspondence(\"c\", [(a, b)], kind = \"mirror_x\")",
            "`correspondence` takes `about = `, which is left out: two route points, a tuple, the \
             centre of whose windows the pairs are images about, one route point twice for its \
             own centre",
        ),
        (
            "correspondence(\"c\", [(a, b)], kind = \"mirror_x\", about = inp)",
            "`about` is a route point: two route points, a tuple, the centre of whose windows the \
             pairs are images about, one route point twice for its own centre",
        ),
        (
            "correspondence(\"c\", [(a, b)], kind = \"mirror_x\", about = (a, inn))",
            "`about` is the via `a`: a route point, of `route_point(...)`, `contacts(...)` or \
             `gate(...)`",
        ),
        (
            "correspondence(\"c\", [(a, b)], kind = \"mirror_y\", about = (inp, inn), free = \
             [\"x\"])",
            "`free` holds \"x\": mirror_y doesn't reflect x, so it has no centre on that axis",
        ),
        (
            "correspondence(\"c\", [], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` holds none, and `unpaired` none: a correspondence pairs nodes, or lists \
             the cells' pins that it gives no image, or both",
        ),
        (
            "correspondence(\"c\", [(a, b)], kind = \"mirror_x\", about = (inp, inn), unpaired \
             = [inp])",
            "`unpaired` holds the route point `pair.inp.gate.1`, at the rows' pin \
             `pair.inp.gate.1`, which is no cell's pin: a list of route points at rows of cells' \
             pins, each of `contacts(...)` or `route_point(...)`, that the correspondence compares \
             and gives no image, as the rows place a row's own contacts, which pair with \
             nothing",
        ),
        (
            "correspondence(\"stub\", [(a, b)], kind = \"mirror_x\", about = (inp, inn))",
            "the name `stub` is given twice, first at line 8",
        ),
    ] {
        assert_eq!(refusal(routing), message, "{routing}");
    }
}

#[test]
fn a_correspondence_pairs_existing_nodes_a_node_with_itself_among_them() {
    // The pair's shared tail contact's via, on the axis, its own image, as
    // Stick's `gates_facing_mirrored` pairs its shared via, about one
    // route point twice; and two vias of the outputs, each the other's image.
    let text = program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         [outn] = contacts(pair, net(\"outn\"))\n\
         [outp] = contacts(pair, net(\"outp\"))\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
         j = junction(\"j\", layer = \"m2\")\n\
         segment(\"w\", n.landing, j, layer = \"m2\", direction = \"right\")\n\
         segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\")\n\
         correspondence(\"outputs\", [(n.landing, p.landing), (j, j)], kind = \"mirror_x\", \
         about = (outn, outp), free = [\"x\"])\n"
    ));
    let outputs = run(&inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let graph = outputs.expanded.graph.as_option().expect("a graph");
    let [found] = &graph.correspondences[..] else {
        panic!("{:?}", graph.correspondences);
    };
    assert_eq!(found.name, "outputs");
    let pairs: Vec<(&str, &str)> = (found.pairs.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert_eq!(pairs, [("n.via", "p.via"), ("j", "j")]);
    let about = found.about.as_option().expect("about");
    assert_eq!(
        (about.first.as_str(), about.second.as_str()),
        ("pair.outn.sd.2", "pair.outp.sd.3")
    );
    assert_eq!(
        found.transform.as_known(),
        Some(correspondence::Transform::MIRROR_X)
    );
    assert_eq!(found.free.len(), 1);
    let origin = (outputs.expanded.provenance.iter())
        .find(|o| o.name == "outputs")
        .expect("its provenance");
    assert_eq!(
        origin.what,
        "the correspondence `outputs`, mirror_x of 2 pairs"
    );
    assert!(outputs.expanded.unpaired.is_empty());
}

#[test]
fn a_correspondence_lists_a_cells_pin_without_an_image() {
    // The comparator's pins of topp and topn, each landed on, and of topn,
    // which a second correspondence lists as having no image, as Stick's expansion lists a row of cells'
    // pin that a statement compares and finds no image of; and a
    // correspondence of no pairs, which writes its unpaired pins alone.
    let text = program(
        "comparator = cell(\"comparator\", part(\"XC\")); place_rows([comparator])\n\
         [p] = contacts(comparator, net(\"topp\"))\n\
         [n] = contacts(comparator, net(\"topn\"))\n\
         lp = land(\"lp\", p, top = \"m4\")\n\
         ln = land(\"ln\", n, top = \"m4\")\n\
         correspondence(\"tops\", [(lp, ln)], kind = \"mirror_x\", about = (p, n), unpaired = \
         [])\n\
         correspondence(\"alone\", [], kind = \"mirror_x\", unpaired = [n])\n",
    );
    let outputs = run(&dac_inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let graph = outputs.expanded.graph.as_option().expect("a graph");
    assert_eq!(
        (graph.correspondences.iter())
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["tops"]
    );
    let [unpaired] = &outputs.expanded.unpaired[..] else {
        panic!("{:?}", outputs.expanded.unpaired);
    };
    assert_eq!(unpaired.contact, "comparator.XC.inn");
    assert_eq!(unpaired.statement, "alone");
    assert_eq!(unpaired.pin, "XC's pin inn, of \"topn\", in `comparator`");
    // Taken at the call that made its route point, and its statement's call.
    let at = |needle: &str| u32::try_from(text.find(needle).expect("in the text")).expect("small");
    assert_eq!(unpaired.start, at("contacts(comparator, net(\"topn\"))"));
    assert_eq!(unpaired.statement_start, at("correspondence(\"alone\""));
}

#[test]
fn a_correspondence_of_no_pairs_takes_no_centre() {
    for (routing, message) in [
        (
            "correspondence(\"alone\", [], kind = \"mirror_x\", about = (p, p), unpaired = [p])",
            "`about` is given, and `pairs` holds none: a correspondence of no pairs has no \
             centre, as it writes the unpaired pins alone",
        ),
        (
            "correspondence(\"alone\", [], kind = \"mirror_x\", free = [\"x\"], unpaired = [p])",
            "`free` is given, and `pairs` holds none: a correspondence of no pairs has no centre \
             to free",
        ),
        (
            "correspondence(\"alone\", [], kind = \"mirror_x\", unpaired = [p, p])",
            "`unpaired` holds the route point `comparator.XC.inp` twice",
        ),
        (
            "lp = land(\"lp\", p, top = \"m4\")\n\
             correspondence(\"c\", [(lp, lp), (p, p)], kind = \"mirror_x\", about = (p, p), \
             unpaired = [p])",
            "`unpaired` holds the route point `comparator.XC.inp`, which `pairs` pairs",
        ),
    ] {
        let text = program(&format!(
            "comparator = cell(\"comparator\", part(\"XC\")); \
             place_rows([comparator])\n[p] = contacts(comparator, \
             net(\"topp\"))\n{routing}\n"
        ));
        let shown = match run(&dac_inputs(&text)) {
            Ok(_) => String::new(),
            Err(errors) => errors[0].message.clone(),
        };
        assert_eq!(shown, message, "{routing}");
    }
}

#[test]
fn a_correspondence_pairs_terminals_only_at_their_mirror_places() {
    // As the reviewer's off_axis: a gate strap of a frame paired with itself
    // about a strap of another frame, which the rows place off that
    // centre; and two route points of rows of unlike heights paired across x.
    let frames = "pair = row(\"pair\", \"M1 M2\", sd = \"up\"); \
    left = frame(\"left\", [pair, rail(\"ground\", \
                  net(\"vss\"))])\n\
                  loads = row(\"loads\", \"M3 M4\", sd = \
                  \"down\"); right = frame(\"right\", [rail(\"top\", net(\"vdd\")), loads])\n\
                  place_rows([left, right], align = \"bottom\")\n\
                  [inp] = gate(pair, net(\"inp\"))\n\
                  [inn] = gate(pair, net(\"inn\"))\n\
                  [g] = gate(loads, net(\"outn\"))\n";
    for (routing, words) in [
        (
            "correspondence(\"c\", [(g, g)], kind = \"mirror_x\", about = (inp, inp))",
            "`pairs` pairs the route points `loads.outn.gate.0`, at ",
        ),
        (
            "correspondence(\"c\", [(g, inn)], kind = \"mirror_x\", about = (inp, inn))",
            "`pairs` pairs the route points `loads.outn.gate.0`, at ",
        ),
        (
            "correspondence(\"c\", [(g, g)], kind = \"mirror_x\", about = (inp, g))",
            "`about` is `pair.inp.gate.1`, at ",
        ),
    ] {
        let shown = error(&program(&format!("{frames}{routing}\n")));
        assert!(shown.contains(words), "{routing}\n{shown}");
    }
    // Free across x, its centre where the pairs put it, the strap may be its
    // own image.
    let shown = error(&program(&format!(
        "{frames}correspondence(\"c\", [(g, g)], kind = \"mirror_x\", about = (inp, inp), free = \
         [\"x\"])\n"
    )));
    assert!(!shown.contains("`pairs` pairs"), "{shown}");
}

#[test]
fn correspondence_records_cell_pin_pairs_from_terminals_and_vias_not_about() {
    // Direct cell route points, vias chained through `via.at` to a cell route point,
    // and `about` alone (which must NOT record a pair).
    let text = program(
        "comparator = cell(\"comparator\", part(\"XC\")); \
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = \
         [part(\"XP\")]); place_rows([comparator, arrays])\n\
         [inp] = contacts(comparator, net(\"topp\"))\n\
         [inn] = contacts(comparator, net(\"topn\"))\n\
         [vssp, vssn] = contacts(arrays, net(\"vss\"))\n\
         lp = land(\"lp\", inp, top = \"m4\")\n\
         ln = land(\"ln\", inn, top = \"m4\")\n\
         vp = land(\"vp\", vssp, top = \"m2\")\n\
         vn = land(\"vn\", vssn, top = \"m2\")\n\
         # Pair via-on-pin (lp, ln) and direct route points (vssp, vssn), with `about` only on (inp, inn) in a second correspondence.\n\
         correspondence(\"via_pair\", [(lp, ln)], kind = \"mirror_x\", about = (inp, inn))\n\
         correspondence(\"direct_pair\", [(vssp, vssn)], kind = \"mirror_x\", about = (inp, inn))\n\
         j1 = junction(\"j1\", layer = \"m4\")\n\
         j2 = junction(\"j2\", layer = \"m4\")\n\
         segment(\"s1\", lp, j1, layer = \"m4\", direction = \"up\")\n\
         segment(\"s2\", ln, j2, layer = \"m4\", direction = \"up\")\n\
         segment(\"s3\", vp, junction(\"j3\", layer = \"m2\"), layer = \"m2\", direction = \"down\")\n\
         segment(\"s4\", vn, junction(\"j4\", layer = \"m2\"), layer = \"m2\", direction = \"down\")\n\
         correspondence(\"about_only\", [(j1, j2)], kind = \"mirror_x\", about = (inp, inn))\n",
    );
    let outputs = run(&dac_inputs(&text)).expect("correspondences expand cleanly");
    let got: Vec<(&str, Vec<(&str, &str)>)> = outputs
        .expanded
        .cell_pin_pairs
        .iter()
        .map(|g| {
            (
                g.name.as_str(),
                g.pins
                    .iter()
                    .map(|p| (p.first.as_str(), p.second.as_str()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("via_pair", vec![("comparator.XC.inp", "comparator.XC.inn")]),
            ("direct_pair", vec![("arrays.XP.vss", "arrays.XN.vss")]),
        ],
        "`about_only` must NOT record (inp, inn) from `about`"
    );
}
