// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use circuit_rust_proto::ledare::{
    Device, Intent, PdkResistor, SymmetryPair, device, intent, module,
};
use placement_rust_proto::ledare::rows::{RowImage, stated_gap, value};

use crate::testing::{BOUND, ROWS, error, inputs, program, units_inputs};
use crate::{describe, run};

/// The two frames that the tests place: the pair over its ground rail,
/// left, and the loads under their supply rail, right.
const FRAMES: &str = "pair = row(\"pair\", \"M1 M2\", sd = \"up\"); \
                      ground = rail(\"ground\", net(\"vss\")); \
                      left = frame(\"left\", [pair, ground])\n\
                      top = rail(\"top\", net(\"vdd\")); \
                      loads = row(\"loads\", \"M3 M4\", sd = \"down\"); \
                      right = frame(\"right\", [top, loads])\n";

/// The error of `body`, after the frames that the tests declare, without
/// its place.
fn refusal(body: &str) -> String {
    let shown = error(&program(&format!("{FRAMES}{body}\n")));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn frames_are_declared_side_by_side_as_sticks_front_end_writes_them() {
    let text = program(&format!(
        "{FRAMES}place_rows([left, right], gaps = [least_gap(left, right, 400)], align \
         = \"bottom\")\n"
    ));
    let outputs = run(&inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let declared = &outputs.declarations;
    let frames: Vec<(&str, usize)> = (declared.frames.iter())
        .map(|f| (f.name.as_str(), f.rows.len()))
        .collect();
    assert_eq!(frames, [("left", 2), ("right", 2)]);
    let [gap] = &declared.gaps[..] else {
        panic!("{:?}", declared.gaps);
    };
    assert_eq!(gap.gap, Some(stated_gap::Gap::AtLeast(400)));
    // Its source, the script's file and the line of its word's call, as a
    // diagram's gap statement's.
    assert_eq!(gap.source, "test.stk.star:4");
    assert_eq!(
        declared.align.as_option().and_then(|a| a.value.clone()),
        Some(value::Value::Str("bottom".into()))
    );
    // Each row in its frame, as placed.
    let placed: Vec<(&str, &str)> = (outputs.rows.rows.iter())
        .map(|r| (r.name.as_str(), r.frame.as_str()))
        .collect();
    assert_eq!(
        placed,
        [
            ("pair", "left"),
            ("ground", "left"),
            ("top", "right"),
            ("loads", "right")
        ]
    );
    // Each frame's name and place, without tracks and columns.
    let index: Vec<(&str, &str, bool)> = (outputs.expanded.frames.iter())
        .map(|f| {
            (
                f.name.as_str(),
                f.label.as_str(),
                f.tracks.is_empty() && f.columns.is_empty(),
            )
        })
        .collect();
    assert_eq!(index, [("left", "left", true), ("right", "right", true)]);
    let at = u32::try_from(text.find("frame(\"right\"").expect("in the text")).expect("small");
    assert_eq!(outputs.expanded.frames[1].start, at);
}

#[test]
fn frames_align_at_rows_rails() {
    let text = program(&format!(
        "{FRAMES}place_rows([left, right], align = (ground, top))\n"
    ));
    let outputs = run(&inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let align = (outputs.declarations.align.as_option()).and_then(|a| a.value.clone());
    let Some(value::Value::Tuple(names)) = align else {
        panic!("{align:?}");
    };
    let names: Vec<Option<value::Value>> = names.items.iter().map(|v| v.value.clone()).collect();
    assert_eq!(
        names,
        [
            Some(value::Value::Str("ground".into())),
            Some(value::Value::Str("top".into()))
        ]
    );
    // No gaps stated between the frames, none written.
    assert!(outputs.declarations.gaps.is_empty());
}

#[test]
fn frames_refuse_their_arguments_in_their_words() {
    for (body, message) in [
        (
            "place_rows([left])",
            "`rows` holds one frame, `left`: a layout of one frame is its rows, which \
             `place_rows` takes as a list, and frames stand two or more side by side",
        ),
        (
            "place_rows([left, right, left], align = \"top\")",
            "`rows` holds the frame `left` twice",
        ),
        (
            "place_rows([left, rail(\"more\", net(\"vss\"))], align = \"top\")",
            "`rows` holds rows and frames: a list of rows, each of `row(...)`, `rail(...)`, \
             `resistors(...)`, `capacitors(...)`, `capacitor_units(...)`, `diodes(...)`, `cell(...)` or `cells(...)`, or a \
             list of frames, each of \
             `frame(...)`, as a frame's rows stand in it, beside the other frames",
        ),
        (
            "place_rows([left, 1], align = \"top\")",
            "`rows` holds an int: a list of rows, each of `row(...)`, `rail(...)`, \
             `resistors(...)`, `capacitors(...)`, `capacitor_units(...)`, `diodes(...)`, `cell(...)` or `cells(...)`, or a \
             list of frames, each of \
             `frame(...)`",
        ),
        (
            "place_rows([left, right])",
            "`place_rows` takes `align = ` of frames, which is left out: \"top\", \"bottom\", \
             or a tuple of rows, one of each frame, left to right, standing level at each \
             row's rail, single-subcell horizontal axis, or self-image middle, as frames side by \
             side stand level",
        ),
        (
            "place_rows([left, right], align = 1)",
            "`align` is an int: \"top\", \"bottom\", or a tuple of rows, one of each \
             frame, left to right, standing level at each row's rail, single-subcell horizontal \
             axis, or self-image middle",
        ),
        (
            "place_rows([left, right], gaps = [least_gap(pair, ground, 10)], align = \
             \"top\")",
            "`least_gap` is between the rows `pair` and `ground`, and stands among the gaps between \
             frames",
        ),
        (
            "frame(\"left\", [row(\"tail\", \"M0\", sd = \"up\")])",
            "the frame `left` is declared twice, first at line 2",
        ),
        (
            "frame(\"other\", [row(\"tail\", \"M0\", sd = \"up\")])\n\
             frame(\"third\", [row(\"tail2\", \"M0\", sd = \"up\"), rail(\"ground2\", net(\"vss\"))])\n\
             frame(\"fourth\", [rail(\"ground3\", net(\"vss\"))], gaps = 1)",
            "`gaps` is an int: a list of gaps, each of `least_gap(...)` or `exact_gap(...)`",
        ),
    ] {
        assert_eq!(refusal(body), message, "{body}");
    }
}

#[test]
fn a_frame_refuses_what_its_rows_cant_be() {
    for (body, message) in [
        (
            "frame(\"empty\", [])",
            "frame('empty'): a frame holds one row or more",
        ),
        (
            "frame(\"9th\", [row(\"tail\", \"M0\", sd = \"up\")])",
            "frame('9th'): a frame's name is a letter or _, then letters, digits or _",
        ),
        (
            "t = row(\"tail\", \"M0\", sd = \"up\")\nframe(\"other\", [t, t])",
            "`rows` holds the row `tail` twice",
        ),
        (
            "frame(\"other\", [row(\"tail\", \"M0\", sd = \"up\")])\n\
             frame(\"third\", [row(\"tail\", \"M0\", sd = \"up\")])",
            "the row `tail` is declared twice, first at line 4",
        ),
    ] {
        assert_eq!(refusal(body), message, "{body}");
    }
    // A row in two frames, and one of a frame given to `place_rows` alone.
    let shown = error(&program(
        "t = row(\"tail\", \"M0\", sd = \"up\")\nframe(\"a\", [t])\nframe(\"b\", [t])\n",
    ));
    assert!(
        shown.ends_with(
            "`rows` holds the row `tail`, which the frame `a` holds already, at line 3: a row \
             stands in one frame"
        ),
        "{shown}"
    );
    let shown = error(&program(
        "t = row(\"tail\", \"M0\", sd = \"up\")\nframe(\"a\", [t])\nplace_rows([t])\n",
    ));
    assert!(
        shown.ends_with(
            "`rows` holds the row `tail`, which the frame `a` holds, at line 3: a frame's rows \
             stand in its frame, which `place_rows` takes with the frames beside it"
        ),
        "{shown}"
    );
    let shown = error(&program(
        "place_rows([row(\"tail\", \"M0\", sd = \"up\")], align = \"top\")\n",
    ));
    assert!(
        shown.ends_with(
            "`align` is given for rows: frames side by side stand aligned, and one frame of rows \
             has none to stand level with"
        ),
        "{shown}"
    );
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\nframe(\"a\", [])\n"
    )));
    assert!(
        shown.ends_with(
            "`frame` declares a frame of rows, but the rows were placed at line 2: declare it \
             before `place_rows`"
        ),
        "{shown}"
    );
}

#[test]
fn the_checks_after_the_run_refuse_a_frame_unplaced_and_frames_mirrored_fill() {
    let text = program(&format!(
        "{FRAMES}frame(\"spare\", [row(\"tail\", \"M0\", sd = \"up\")])\n\
         place_rows([left, right], align = \"bottom\")\nmirrored_fill()\n"
    ));
    let errors = run(&inputs(&text)).expect_err("refused");
    let messages: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the frame `spare` is in no `place_rows([...])`: a frame states nothing until \
             `place_rows` takes it with the frames beside it",
            "`mirrored_fill()` is stated of frames side by side: fill mirroring across the \
             middle row is asked of one frame of rows; a frame among several asks for its own \
             strip's fill mirrored top to bottom, `frame(..., mirrored_fill = True, axis = ...)`",
        ]
    );
}

/// A frame that states `mirrored_fill = True` asks for its strip's fill
/// mirrored top to bottom (`Expanded.frame_fills`), about the rail that
/// `axis` names, or a correspondence that it names, or, without it, its
/// `images`; a frame that doesn't asks nothing; and `Expanded.top_to_bottom`
/// stays unset of frames side by side.
#[test]
fn a_frames_mirrored_fill_names_its_axis_heights_source() {
    let text = program(
        "pair = row(\"pair\", \"M1 M2\", sd = \"up\"); \
         left = frame(\"left\", [pair, rail(\"ground\", \
         net(\"vss\"))], mirrored_fill = True, axis = \"mirrored\")\n\
         top = rail(\"top\", net(\"vdd\")); \
         right = frame(\"right\", [top, row(\"loads\", \"M3 M4\", sd = \
         \"down\")], mirrored_fill = True, axis = top)\n\
         place_rows([left, right], align = \"bottom\")\n\
         [outn] = contacts(pair, net(\"outn\"))\n\
         [outp] = contacts(pair, net(\"outp\"))\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
         j = junction(\"j\", layer = \"m2\")\n\
         segment(\"w\", n.landing, j, layer = \"m2\", direction = \"right\")\n\
         segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\")\n\
         correspondence(\"mirrored\", [(n.landing, p.landing), (j, j)], kind = \"mirror_y\", \
         about = (outn, outn))\n",
    );
    let outputs = run(&inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!outputs.expanded.top_to_bottom);
    let fills: Vec<(&str, Vec<&str>, &str, bool)> = (outputs.expanded.frame_fills.iter())
        .map(|fill| {
            let [axis] = &fill.top_to_bottom[..] else {
                panic!("{fill:?}");
            };
            (
                fill.frame.as_str(),
                axis.rails.iter().map(String::as_str).collect(),
                axis.correspondence.as_str(),
                fill.left_to_right,
            )
        })
        .collect();
    assert_eq!(
        fills,
        [
            ("left", vec![], "mirrored", false),
            ("right", vec!["top"], "", false)
        ]
    );
    assert_eq!(
        outputs.expanded.frame_fills[0].top_to_bottom[0].statement,
        "the frame `left`'s `mirrored_fill`"
    );
    let at = u32::try_from(text.find("frame(\"left\"").expect("in the text")).expect("small");
    assert_eq!(outputs.expanded.frame_fills[0].top_to_bottom[0].start, at);
}

/// A frame's `mirrored_fill` without `axis` takes its `images`, each pair
/// by its rows' names; a frame without it asks nothing.
#[test]
fn a_frames_mirrored_fill_takes_its_images() {
    let framed = program(
        "mos = frame(\"mos\", [row(\"pair\", \"M1 M2\", sd = \"up\"), rail(\"ground\", net(\"vss\"))])\n\
         upper = capacitor_units(\"upper\", \"CU CV\", legs = \"up\"); \
         lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); \
         caps = frame(\"caps\", [\n\
             upper,\n\
             lower,\n\
         ], images = [(lower, upper)], mirrored_fill = True)\n\
         place_rows([mos, caps], align = \"bottom\")\n",
    );
    let outputs = run(&symmetric_units_inputs(&framed)).unwrap_or_else(|e| panic!("{e:?}"));
    let [mos, caps] = &outputs.expanded.frame_fills[..] else {
        panic!("{:?}", outputs.expanded.frame_fills);
    };
    assert_eq!(mos.frame, "mos");
    assert!(mos.top_to_bottom.is_empty() && !mos.left_to_right);
    let [axis] = &caps.top_to_bottom[..] else {
        panic!("{caps:?}");
    };
    let images: Vec<(&str, &str)> = (axis.images.iter())
        .map(|pair| (pair.upper.as_str(), pair.lower.as_str()))
        .collect();
    assert_eq!(images, [("upper", "lower")]);
    assert!(axis.rails.is_empty() && axis.correspondence.is_empty());

    // An explicit `axis` alongside `images` keeps BOTH sources so drawing
    // checks that they agree on one height instead of suppressing `images`.
    let both = program(
        "mos = frame(\"mos\", [row(\"pair\", \"M1 M2\", sd = \"up\"), rail(\"ground\", net(\"vss\"))])\n\
         upper = capacitor_units(\"upper\", \"CU CV\", legs = \"up\"); \
         lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); \
         mid = rail(\"mid\", net(\"vss\")); caps = frame(\"caps\", [\n\
             upper,\n\
             mid,\n\
             lower,\n\
         ], images = [(lower, upper)], mirrored_fill = True, axis = mid)\n\
         place_rows([mos, caps], align = \"bottom\")\n",
    );
    let both_outputs = run(&symmetric_units_inputs(&both)).unwrap_or_else(|e| panic!("{e:?}"));
    let [_, caps_both] = &both_outputs.expanded.frame_fills[..] else {
        panic!("{:?}", both_outputs.expanded.frame_fills);
    };
    let [both_axis] = &caps_both.top_to_bottom[..] else {
        panic!("{caps_both:?}");
    };
    assert_eq!(both_axis.rails, ["mid"]);
    let both_images: Vec<(&str, &str)> = (both_axis.images.iter())
        .map(|pair| (pair.upper.as_str(), pair.lower.as_str()))
        .collect();
    assert_eq!(both_images, [("upper", "lower")]);
}

/// A frame's `mirrored_fill` and `axis` are refused at its call where
/// nothing would establish the height, where `axis` is given alone or is a row
/// of the frame that is no rail, and where they aren't what they should be; and after the run where `axis` names no `mirror_y` that the
/// script made.
#[test]
fn a_frames_mirrored_fill_refuses_what_establishes_no_height() {
    let rows = "tail = row(\"tail\", \"M0\", sd = \"up\"); tie = rail(\"tie\", net(\"vss\"))";
    for (body, message) in [
        (
            format!("{rows}\nframe(\"other\", [tail, tie], mirrored_fill = True)"),
            "`mirrored_fill = True` is given with neither `axis` nor `images`, so nothing \
             establishes the height about which the frame's fill is mirrored: name a rail of the \
             frame on its axis, or a `mirror_y` correspondence, as `axis`, or pair its rows of a \
             capacitor or of resistors as `images`, whose midpoints give it"
                .to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail, tie], axis = tie)"),
            "`axis` names `tie`, but `mirrored_fill` isn't True: `axis` names the source of the \
             axis height about which `mirrored_fill = True` mirrors the frame's fill"
                .to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail, tie], mirrored_fill = True, axis = tail)"),
            "`axis` names `tail`, a row of transistors of the frame, not a rail or a row of \
             cells: the frame's fill is mirrored about the centre of a rail, about a `mirror_y` \
             correspondence's centre, or about the axis of a subcell that is its own image top \
             to bottom"
                .to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail, tie], mirrored_fill = 1, axis = tie)"),
            "`mirrored_fill` is an int: True asks for the frame's fill mirrored top to bottom \
             about its axis height, False or leaving it out doesn't"
                .to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail, tie], mirrored_fill = True, axis = \"tie\")"),
            "`axis` is the str \"tie\", a row's name: pass the row itself, the value that the call \
             which names it gave, as a str names a `mirror_y` correspondence"
                .to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail], mirrored_fill = True, axis = tie)"),
            "`axis` is the row `tie`, which is no row of the frame".to_string(),
        ),
        (
            format!("{rows}\nframe(\"other\", [tail, tie], mirrored_fill = True, axis = 1)"),
            "`axis` is an int: a rail of the frame, a `mirror_y` correspondence's name, or a row \
             of cells whose subcell is its own image top to bottom, \
             whose height the frame's fill is mirrored about"
                .to_string(),
        ),
    ] {
        assert_eq!(refusal(&body), message, "{body}");
    }
    let text = program(&format!(
        "{FRAMES}other = frame(\"other\", [row(\"tail\", \"M0\", sd = \"up\"), rail(\"tie\", \
         net(\"vss\"))], mirrored_fill = True, axis = \"nowhere\")\nplace_rows([left, right, other], \
         align = \"bottom\")\n"
    ));
    let errors = run(&inputs(&text)).expect_err("refused");
    let messages: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "the frame `other`'s `axis` names `nowhere`, which is neither a row of the frame nor a \
          correspondence that pairs nodes: name a rail of the frame on its axis, or a \
          `mirror_y` correspondence"
        ]
    );
}

/// `units_inputs` with `CU` and `CV` declared a symmetric pair in the
/// schematic, so that `place_rows` accepts rows that picture `(CU, CV)`.
fn symmetric_units_inputs(text: &str) -> crate::Inputs {
    let base = units_inputs(text);
    let mut package = base.package().clone();
    let fixture = package
        .modules
        .iter_mut()
        .find(|m| m.name == "fixture")
        .expect("fixture module");
    if let Some(module::Body::Netlist(netlist)) = &mut fixture.body {
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "CU".into(),
                b: "CV".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    crate::Inputs::new(
        crate::testing::NAME,
        text.to_string(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("inputs")
    .without_port_pin_check()
}

#[test]
fn images_writes_row_images_on_place_rows_and_frame() {
    // One frame via `place_rows`: `"mirror_y"` (default, reversed names
    // normalised to upper-first) and `"half_turn"` on two rows of units.
    let mirror = program(
        "upper = capacitor_units(\"upper\", \"CU CV\", legs = \"up\"); \
         lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); place_rows([\n\
             upper,\n\
             lower,\n\
         ], images = [(lower, upper)])\n",
    );
    let outputs = run(&symmetric_units_inputs(&mirror)).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        outputs.declarations.frames[0].images,
        vec![RowImage {
            a: 0,
            b: 1,
            across: false,
            ..Default::default()
        }]
    );
    let text = describe(&outputs, crate::testing::NAME, &mirror);
    assert!(
        text.contains("    images (upper, lower, mirror_y)\n"),
        "{text}"
    );

    // Under `half_turn`, place 0 of upper pairs with place 1 of lower:
    // `"CU CV"` over `"CU CV"` pairs CU with CV.
    let half = program(
        "upper = capacitor_units(\"upper\", \"CU CV\", legs = \"up\"); \
         lower = capacitor_units(\"lower\", \"CU CV\", legs = \"down\"); place_rows([\n\
             upper,\n\
             lower,\n\
         ], images = [(upper, lower, \"half_turn\")])\n",
    );
    let outputs = run(&symmetric_units_inputs(&half)).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        outputs.declarations.frames[0].images,
        vec![RowImage {
            a: 0,
            b: 1,
            across: true,
            ..Default::default()
        }]
    );
    let text = describe(&outputs, crate::testing::NAME, &half);
    assert!(
        text.contains("    images (upper, lower, half_turn)\n"),
        "{text}"
    );

    // Same legs are refused by placement's mirror check.
    let same_legs = program(
        "upper = capacitor_units(\"upper\", \"CU CV\", legs = \"down\"); \
         lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); place_rows([\n\
             upper,\n\
             lower,\n\
         ], images = [(upper, lower)])\n",
    );
    let errors = run(&symmetric_units_inputs(&same_legs)).expect_err("same legs refused");
    assert!(
        errors[0].message.contains("legs leave on opposite sides"),
        "{errors:?}"
    );

    // Side-by-side frames: `images` lives on the frame that holds the rows.
    let framed = program(
        "mos = frame(\"mos\", [row(\"pair\", \"M1 M2\", sd = \"up\"), rail(\"ground\", net(\"vss\"))])\n\
         upper = capacitor_units(\"upper\", \"CU CV\", legs = \"up\"); \
         lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); \
         caps = frame(\"caps\", [\n\
             upper,\n\
             lower,\n\
         ], images = [(upper, lower, \"mirror_y\")])\n\
         place_rows([mos, caps], align = \"bottom\")\n",
    );
    let outputs = run(&symmetric_units_inputs(&framed)).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(outputs.declarations.frames[0].images.is_empty());
    assert_eq!(
        outputs.declarations.frames[1].images,
        vec![RowImage {
            a: 0,
            b: 1,
            across: false,
            ..Default::default()
        }]
    );
}

#[test]
fn images_refuses_bad_arguments_kinds_and_duplicates() {
    let caps_body = |extra: &str| {
        program(&format!(
            "u = capacitor_units(\"upper\", \"CU\", legs = \"up\")\n\
             m = capacitor_units(\"mid\", \"CL CL\", legs = \"up\")\n\
             l = capacitor_units(\"lower\", \"CV\", legs = \"down\")\n\
             t = rail(\"tie\", net(\"vss\"))\n\
             {extra}\n"
        ))
    };
    let refuse = |extra: &str| {
        let text = caps_body(extra);
        let errors = run(&symmetric_units_inputs(&text)).expect_err(extra);
        errors[0].message.clone()
    };
    for (extra, expected) in [
        (
            "f1 = frame(\"f1\", [capacitor_units(\"u2\", \"CU CU\", legs = \"up\")])\n\
             f2 = frame(\"f2\", [capacitor_units(\"l2\", \"CV CV\", legs = \"down\")])\n\
             place_rows([f1, f2], align = \"bottom\")",
            "CU and CV stand in different frames: put CU and CV in one row with an axis (`|`), \
             their units opposite each other, or put their rows in one frame and pair those two \
             different rows with `images` on `frame` or single-frame `place_rows`",
        ),
        (
            "place_rows([u, l], images = 1)",
            "`images` is an int: a list of pairs of rows of a capacitor, of capacitor units or of \
             resistors",
        ),
        (
            "place_rows([u, l], images = [\"u\"])",
            "`images` holds a str: a list of pairs",
        ),
        (
            "place_rows([u, l], images = [(\"u\",)])",
            "`images` holds a tuple: a list of pairs",
        ),
        (
            "place_rows([u, l], images = [(u, l, \"mirror_x\")])",
            "`images` holds kind \"mirror_x\": `images` pairs rows top to bottom",
        ),
        (
            "place_rows([u, l], images = [(u, l, \"spin\")])",
            "`images` holds kind \"spin\": a pair's kind is \"mirror_y\" or \"half_turn\"",
        ),
        (
            "place_rows([u, l], images = [(u, m)])",
            "`images` names `mid`, which is no row of `place_rows`' list",
        ),
        (
            "place_rows([u, t, l], images = [(u, t)])",
            "`images` names `tie`, a row of taps, not a row of a capacitor, of capacitor units or \
             of resistors",
        ),
        (
            "place_rows([u, l], images = [(u, l), (l, u)])",
            "`images` pairs `upper` and `lower` twice",
        ),
        (
            "place_rows([u, l], images = [(u, l), (u, l, \"half_turn\")])",
            "`images` pairs `upper` and `lower` twice",
        ),
        (
            "place_rows([m], images = [(m, m), (m, m)])",
            "`images` names `mid` twice",
        ),
        (
            "place_rows([u, m, l], images = [(u, l), (u, m)])",
            "`images` pairs `upper` with `mid`, and paired it with `lower` already",
        ),
        (
            "f1 = frame(\"f1\", [u, l], images = [(u, m)])",
            "`images` names `mid`, which is no row of the frame `f1`'s list",
        ),
        (
            "f1 = frame(\"f1\", [u, l])\n\
             f2 = frame(\"f2\", [t])\n\
             place_rows([f1, f2], align = \"bottom\", images = [(u, l)])",
            "`images` is given for frames: each frame's `images` pair rows of that frame",
        ),
    ] {
        let got = refuse(extra);
        assert!(got.contains(expected), "{extra}: got {got:?}");
    }
}

/// The fixtures' inputs with two symmetric resistors RA (vdd..outn) and RB
/// (vdd..outp) added, declared a symmetric pair.
fn symmetric_resistor_inputs(text: &str) -> crate::Inputs {
    let mut package = crate::testing::package();
    let fixture = package
        .modules
        .iter_mut()
        .find(|m| m.name == "fixture")
        .expect("fixture module");
    if let Some(module::Body::Netlist(netlist)) = &mut fixture.body {
        let template = netlist
            .devices
            .iter()
            .find_map(|d| match &d.kind {
                Some(device::Kind::PdkResistor(r)) if d.name == "R0" => Some(r.as_ref().clone()),
                _ => None,
            })
            .expect("R0");
        for (name, b) in [("RA", "outn"), ("RB", "outp")] {
            netlist.devices.push(Device {
                name: name.into(),
                kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                    a: "vdd".into(),
                    b: b.into(),
                    ..template.clone()
                }))),
                ..Default::default()
            });
        }
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                a: "RA".into(),
                b: "RB".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    crate::Inputs::new(
        crate::testing::NAME,
        text.to_string(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("inputs")
    .without_port_pin_check()
}

#[test]
fn images_pairs_resistor_rows_and_refuses_bad_resistor_pairs() {
    // Single-frame mirror_y and half_turn resistor pairs, and multi-frame
    // `mirrored_fill = True` taking resistor `images` for `AxisHeight.images`.
    let mirror = program(
        "upper = resistors(\"upper\", \"RA\", tap = \"down\"); \
         lower = resistors(\"lower\", \"RB\", tap = \"up\", turned = [part(\"RB\")]); place_rows([\n\
             upper,\n\
             lower,\n\
         ], images = [(lower, upper)])\n",
    );
    let outputs = run(&symmetric_resistor_inputs(&mirror)).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        outputs.declarations.frames[0].images,
        vec![RowImage {
            a: 0,
            b: 1,
            across: false,
            ..Default::default()
        }]
    );

    let half = program(
        "upper = resistors(\"upper\", \"RA\", tap = \"down\", turned = {part(\"RA\"): 90}); \
         lower = resistors(\"lower\", \"RB\", tap = \"up\", turned = {part(\"RB\"): 270}); \
         place_rows([\n\
             upper,\n\
             lower,\n\
         ], images = [(upper, lower, \"half_turn\")])\n",
    );
    let outputs = run(&symmetric_resistor_inputs(&half)).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        outputs.declarations.frames[0].images,
        vec![RowImage {
            a: 0,
            b: 1,
            across: true,
            ..Default::default()
        }]
    );

    let framed = program(
        "mos = frame(\"mos\", [row(\"pair\", \"M1 M2\", sd = \"up\"), rail(\"ground\", net(\"vss\"))])\n\
         upper = resistors(\"upper\", \"RA\", tap = \"down\"); \
         lower = resistors(\"lower\", \"RB\", tap = \"up\", turned = [part(\"RB\")]); \
         res = frame(\"res\", [\n\
             upper,\n\
             lower,\n\
         ], images = [(upper, lower)], mirrored_fill = True)\n\
         place_rows([mos, res], align = \"bottom\")\n",
    );
    let outputs = run(&symmetric_resistor_inputs(&framed)).unwrap_or_else(|e| panic!("{e:?}"));
    let [_, res_fill] = &outputs.expanded.frame_fills[..] else {
        panic!("{:?}", outputs.expanded.frame_fills);
    };
    assert_eq!(res_fill.frame, "res");
    let images: Vec<(&str, &str)> = res_fill.top_to_bottom[0]
        .images
        .iter()
        .map(|p| (p.upper.as_str(), p.lower.as_str()))
        .collect();
    assert_eq!(images, [("upper", "lower")]);

    // Refusals: self-image, same tap side, `|` paired top to bottom,
    // resistor paired with capacitor.
    for (body, expected) in [
        (
            "r = resistors(\"r\", \"RA\", tap = \"down\"); place_rows([r], images = [(r, r)])\n",
            "`images` pairs `r` with itself, but a row of resistors' tap stands on one side",
        ),
        (
            "u = resistors(\"u\", \"RA\", tap = \"down\"); \
             l = resistors(\"l\", \"RB\", tap = \"down\", turned = [part(\"RB\")]); place_rows([\n\
                 u,\n\
                 l,\n\
             ], images = [(u, l)])\n",
            "`images` pairs `u` and `l`, whose taps both stand down: write `tap = \"up\"` on `l` \
             (taps inward) or on `u` (taps outward)",
        ),
        (
            "u = resistors(\"u\", \"RA | RB\", tap = \"down\"); \
             l = resistors(\"l\", \"R0 R1\", tap = \"up\"); place_rows([\n\
                 u,\n\
                 l,\n\
             ], images = [(u, l)])\n",
            "`images` pairs `u`, a row of resistors with an axis (`|`), top to bottom",
        ),
        (
            "u = resistors(\"u\", \"RA\", tap = \"down\"); \
             c = capacitors(\"c\", \"C0\", contacts = \"left\"); place_rows([\n\
                 u,\n\
                 c,\n\
             ], images = [(u, c)])\n",
            "`images` pairs `u` (a row of resistors) with `c` (a row of a capacitor)",
        ),
    ] {
        let text = program(body);
        let errors = run(&symmetric_resistor_inputs(&text)).expect_err(body);
        assert!(
            errors[0].message.contains(expected),
            "{body}: got {:?}",
            errors[0].message
        );
    }
}

#[test]
fn multi_frame_narrow_fingers_report_both_frames_in_procedural_layout() {
    use circuit_rust_proto::ledare::device;

    use crate::Inputs;
    use crate::testing::{NAME, package, parameters, pdk, rendered};

    let with_widths = |w1: i64, w3: i64| {
        let mut circuit = package();
        for m in &mut circuit.modules {
            let Some(module::Body::Netlist(ref mut body)) = m.body else {
                continue;
            };
            for d in &mut body.devices {
                if let Some(device::Kind::Mosfet(ref mut mos)) = d.kind {
                    if d.name == "M1" {
                        mos.finger_width_nm = w1;
                    } else if d.name == "M3" {
                        mos.finger_width_nm = w3;
                    }
                }
            }
        }
        circuit
    };
    let text = program(&format!(
        "{FRAMES}place_rows([left, right], align = \"top\")\n"
    ));

    // Flared narrow widths (220 nm, 250 nm) place cleanly across both frames.
    let flared = Inputs::new(
        NAME,
        text.clone(),
        parameters(),
        with_widths(220, 250),
        pdk(),
    )
    .expect("inputs")
    .without_port_pin_check();
    assert!(
        run(&flared).is_ok(),
        "expected 220 nm and 250 nm to flare cleanly in multi-frame procedural layout"
    );

    // Widths below minimum diffusion width (220 nm on gf180mcuD) report
    // structured per-frame diagnostics across both frames.
    let given = Inputs::new(
        NAME,
        text.clone(),
        parameters(),
        with_widths(200, 215),
        pdk(),
    )
    .expect("inputs")
    .without_port_pin_check();
    let shown = rendered(&text, &given);
    assert!(
        !shown.contains("a fault of Ledare's"),
        "expected structured multi-frame width diagnostics, got:\n{shown}"
    );
    assert!(
        shown.contains(
            "M1 has fingers 200 nm wide, narrower than minimum diffusion width on gf180mcuD \
             (at least 220 nm); widen its fingers to at least 220 nm"
        ),
        "missing M1 diagnostic:\n{shown}"
    );
    assert!(
        shown.contains(
            "M3 has fingers 215 nm wide, narrower than minimum diffusion width on gf180mcuD \
             (at least 220 nm); widen its fingers to at least 220 nm"
        ),
        "missing M3 diagnostic:\n{shown}"
    );
    assert!(
        shown.contains("Rows of frame('left', ...):")
            && shown.contains("Rows of frame('right', ...):"),
        "missing per-frame row listings:\n{shown}"
    );
}

/// The script whose subcell `tail()` draws M0 over its tap, exporting what
/// crosses its cut, and states `holds` after its rows, which the block's
/// own layout places among its other rows.
fn tail_stating(holds: &str) -> String {
    format!(
        r#"def tail():
    """M0 over its tap."""
    tail = row("tail", "M0", sd = "up"); ground = rail("ground", net("vss")); place_rows([tail, ground])
    {holds}
    return interface(exports = [
        expose(net("bias"), gate(tail, net("bias"))[0]),
        expose(net("tail"), contacts(tail, net("tail"))[0]),
        expose(net("vss"), route_point("ground_pin", source = "ground.rail")),
    ])

def layout():
    """The block's rows, the tail's subcell among them."""
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), row("pair", "M1 M2", sd = "up"), cell("tails", subcell(tail)), resistors("bias", "R0 R1 R2", tap = "down"), capacitors("cap", "C0", contacts = "left")])
"#
    )
}

/// What the run of `tail_stating(holds)`'s subcell gives, as its plan finds
/// its part.
fn tail_run(holds: &str) -> Result<crate::Outputs, Vec<procedural_host::Diagnostic>> {
    let text = tail_stating(holds);
    let found = crate::plan::plan(&inputs(&text)).unwrap_or_else(|e| panic!("{e:?}"));
    let (_, part) = &found.subcells[0];
    run(&inputs(&text).of_subcell(part.clone()))
}

/// A subcell's script of one frame's `mirrored_fill(axis = ...)` names what
/// establishes the height about which it is its own image, as a frame's
/// `axis` does, which the host writes for the subcell's drawing to record
/// (`Expanded.top_to_bottom_axes`): a rail; without `axis`, nothing; and
/// it is held to the rows once the script has run. The block's own layout
/// of one frame mirrors its fill about its drawn box's middle row, which
/// reads no source, and refuses `axis`, as Stick refuses a `mirror_y`'s.
#[test]
fn a_scripts_mirrored_fill_names_its_axis_as_a_frames_does() {
    let axes = |holds: &str| {
        tail_run(holds)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .expanded
            .top_to_bottom_axes
    };
    let [named] = &axes("mirrored_fill(axis = ground)")[..] else {
        panic!("one axis");
    };
    assert_eq!(named.statement, "`mirrored_fill`");
    assert_eq!(named.rails, ["ground"]);
    assert!(named.correspondence.is_empty() && named.cells.is_empty());
    let [bare] = &axes("mirrored_fill()")[..] else {
        panic!("one axis");
    };
    assert!(bare.rails.is_empty() && bare.correspondence.is_empty() && bare.cells.is_empty());
    assert!(axes("pass").is_empty());
    for (holds, message) in [
        (
            "mirrored_fill(axis = tail)",
            "`axis` names `tail`, a row of transistors of the frame, not a rail or a row of \
             cells: the frame's fill is mirrored about the centre of a rail, about a `mirror_y` \
             correspondence's centre, or about the axis of a subcell that is its own image top \
             to bottom",
        ),
        (
            "mirrored_fill(axis = \"nowhere\")",
            "`mirrored_fill`'s `axis` names `nowhere`, which is neither a row of the frame nor a \
             correspondence that pairs nodes: name a rail of the frame on its axis, or a \
             `mirror_y` correspondence",
        ),
    ] {
        let errors = tail_run(holds).expect_err("refused");
        let messages: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(messages, [message], "{holds}");
    }
    // The block's own layout of one frame: its `mirrored_fill()` alone, or
    // refused with `axis`, which it would drop.
    let own = |holds: &str| {
        run(&inputs(&program(&format!(
            "{BOUND}; rows = place_rows({ROWS})\n{holds}\n"
        ))))
    };
    assert!(own("mirrored_fill()").is_ok());
    let errors = own("mirrored_fill(axis = ground)").expect_err("refused");
    let messages: Vec<&str> = errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "`mirrored_fill`'s `axis`, `ground`, gives no height here: the block's own layout of \
             one frame mirrors its fill about its drawn box's middle row, which reads no source; \
             `axis` states the height about which a subcell's own layout is its own image, which \
             its cell records for a frame of its placer that relies on it: drop it here"
        ]
    );
}

#[test]
fn half_turn_images_refused_in_subcell_and_accepted_in_flat_mirrored_fill_frame() {
    // 1. In a subcell, `images = [(c1, c2, "half_turn")]` under
    //    `mirrored_fill()` is refused at `place_rows` (`half_turn` is not a
    //    horizontal reflection).
    let subcell_half_turn = r#"def caps():
    mirrored_fill()
    c1 = capacitor_units("c1", "CU", legs = "up"); c2 = capacitor_units("c2", "CV", legs = "down"); place_rows(
        [
            c1,
            c2,
        ],
        images = [(c1, c2, "half_turn")],
    )

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 | M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("c", subcell(caps)),
    ])
"#;
    let err = crate::plan::plan(&symmetric_units_inputs(subcell_half_turn).with_depth(1))
        .expect_err("half_turn images in a subcell must be refused");
    let joined: String = err
        .iter()
        .map(|d| d.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        joined.contains(
            "`images` makes `c1` and `c2` each other's images under `half_turn` in a subcell"
        ),
        "{joined}"
    );

    // 2. In a flat multi-frame block layout, `frame(..., images = [(_, _, "half_turn")],
    //    mirrored_fill = True)` without `axis` keeps its midpoint axis height
    //    source (`frame_fills[0].top_to_bottom[0].images`).
    let frame_half_turn = r#"def layout():
    c1 = capacitor_units("c1", "CU CU", legs = "up"); c2 = capacitor_units("c2", "CV CV", legs = "down"); left = frame(
        "left",
        [
            c1,
            c2,
        ],
        images = [(c1, c2, "half_turn")],
        gaps = [exact_gap(c1, c2, 1000)],
        mirrored_fill = True,
    )
    right = frame(
        "right",
        [
            rail("top", net("vdd")),
            row("loads", "M3 | M4", sd = "down"),
            row("pair", "M1 | M2", sd = "up"),
            row("tail", "M0", sd = "up"),
            rail("ground", net("vss")),
            resistors("bias", "R0 R1", tap = "down"),
            resistors("bias2", "R2", tap = "down"),
            capacitors("cap", "C0", contacts = "left"),
        ],
    )
    place_rows([left, right], align = "bottom")
"#;
    let outputs = run(&symmetric_units_inputs(frame_half_turn))
        .unwrap_or_else(|e| panic!("flat half_turn frame must succeed: {e:?}"));
    let [left_fill, _] = &outputs.expanded.frame_fills[..] else {
        panic!("{:?}", outputs.expanded.frame_fills);
    };
    assert_eq!(left_fill.frame, "left");
    let images: Vec<(&str, &str)> = left_fill.top_to_bottom[0]
        .images
        .iter()
        .map(|p| (p.upper.as_str(), p.lower.as_str()))
        .collect();
    assert_eq!(images, [("c1", "c2")]);
}
