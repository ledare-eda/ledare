// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of widths_test.py's requests (rows_cases'
//! `widths`): what it refuses of a width, in whole words; no array of the
//! width's at a via's terminal, an array above it; and one statement
//! sizing a net that two lowerings draw, each on its own metal, which the
//! check of the whole cell finds sized.

use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::owned;
use rows_cases::widths::{
    Shared, no_width_sizes, odd_steps, other_width, shared, sized, sized_twice, stated_otherwise,
    under_least, unknown_net,
};
use statements::{Stated, Widened};
use techniques::stated_metal::Metal;

use super::refusal;

/// For m1, the contacts' stubs and straps and the rails, a cut, and a layer
/// that isn't one of the PDK's metals: each refused, naming the width, its
/// statement, its net and the layer.
#[test]
fn a_layer_that_no_width_sizes_is_refused() {
    let found: Vec<(&str, (Kind, String))> = no_width_sizes()
        .into_iter()
        .map(|(layer, request)| (layer, refusal(request)))
        .collect();
    assert_eq!(
        found,
        vec![
            (
                "m1",
                (
                    Kind::REQUEST,
                    "width w: min_width(\"out\", 2400, layers=\"m1\"): m1 is no layer that a width \
                    sizes: its wires are the contacts' stubs and straps, which keep their least, \
                    and a rail's height is place_rows's rail_widths"
                        .to_string()
                )
            ),
            (
                "via2",
                (
                    Kind::REQUEST,
                    "width w: min_width(\"out\", 2400, layers=\"via2\"): via2 is a cut, not a metal; \
                    a width sizes m2, m3, m4, m5"
                        .to_string()
                )
            ),
            (
                "m9",
                (
                    Kind::REQUEST,
                    "width w: min_width(\"out\", 2400, layers=\"m9\"): m9 is no metal of gf180mcuD; \
                    a width sizes m2, m3, m4, m5"
                        .to_string()
                )
            ),
        ]
    );
}

#[test]
fn a_width_stated_otherwise_to_the_layout() {
    assert_eq!(
        refusal(stated_otherwise()),
        (
            Kind::REQUEST,
            "width w: min_width(\"out\", 2400): out is already 1 um wide (min_width(\"out\", 1000)): a \
            net's wires are one width"
                .to_string()
        )
    );
}

#[test]
fn a_width_under_a_layers_least() {
    assert_eq!(
        refusal(under_least()),
        (
            Kind::REQUEST,
            "width w: run0 on m3 would be 0.2 um wide, under m3's least width, 0.28 um".to_string()
        )
    );
}

#[test]
fn an_odd_number_of_grid_steps() {
    assert_eq!(
        refusal(odd_steps()),
        (
            Kind::REQUEST,
            "width w: 2.405 um is an odd number of gf180mcuD's 5 nm grid steps, which a wire \
            centred on its points can't be"
                .to_string()
        )
    );
}

#[test]
fn a_segment_of_another_width() {
    assert_eq!(
        refusal(other_width()),
        (
            Kind::REQUEST,
            "width w: run0 is 1 um wide by its own width, not 2.4 um: a net's wires are one width"
                .to_string()
        )
    );
}

#[test]
fn a_net_sized_twice_or_unknown() {
    assert_eq!(
        [refusal(sized_twice()), refusal(unknown_net())],
        [
            (
                Kind::REQUEST,
                "width b: out is sized by a too: a net's wires are one width".to_string()
            ),
            (
                Kind::REQUEST,
                "width a: nothing is no net of the graph, its pins or what is drawn before it"
                    .to_string()
            )
        ]
    );
}

/// A via at a terminal that isn't a rail, whose metal isn't the routing's:
/// at the terminal's layer, no array of the width's but the room of two
/// cuts that the solve chooses there, as at any via of the lowering's,
/// around which the realization adds none (cuts.rs's `contact_cuts`); an
/// array above it, where only stated widths meet.
#[test]
fn a_via_at_a_terminal_has_no_widths_array_there() {
    let (mut placed, request) = sized();
    let result = result_of(&first(request));
    placed.apply(&result);
    let cuts: Vec<&str> = owned(drawn(&result), "v0")
        .iter()
        .map(|s| s.layer.as_str())
        .collect();
    assert_eq!(cuts.iter().filter(|&&l| l == "via1").count(), 2);
    assert_eq!(cuts.iter().filter(|&&l| l == "via2").count(), 16);
}

/// How the cell's shapes break `stated`, as the check of the whole cell
/// finds it (stated_metal.rs's `narrow_wires`; draw/finishing_techniques.rs's
/// `widened`, of this one statement): the shapes of the layers that it
/// sizes and of the cuts that join them read.
fn narrow_wires(shared: &Shared, stated: &Widened) -> Vec<String> {
    let tech = &shared.placed.inputs.tech;
    let sized = statements::sized_layers(tech, stated);
    let read = |layer: &str| {
        sized.iter().any(|l| l == layer)
            || (tech.is_cut(layer)
                && tech
                    .connects(layer)
                    .ok()
                    .is_some_and(|joined| joined.iter().any(|l| sized.iter().any(|s| s == l))))
    };
    let shapes: Vec<Metal<'_>> = shared
        .placed
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| read(&s.layer))
        .map(|s| Metal {
            layer: &s.layer,
            rect: rows_cases::rect_of(s),
            net: &s.net,
            relaxed_strip: s.relaxed_strip,
            layer_read: true,
            net_read: true,
        })
        .collect();
    let words = Stated::Widened(stated.clone()).to_string();
    techniques::stated_metal::narrow_wires(
        tech,
        &shapes,
        std::slice::from_ref(stated),
        &mut |_| Ok::<(), String>(()),
        &mut |_| Ok(words.clone()),
    )
    .expect("the check reads the cell")
}

/// One statement sizes a net that two lowerings draw, one on m2 and the
/// other on m3: neither refuses the layer that it doesn't draw, and the
/// check of the whole cell finds both sized; with one lowering alone, it
/// finds m3 unsized. The first's run leaves its pad away from the second's
/// via, whose m2 pad the proof holds apart from the net's metal that the
/// routing doesn't join there.
#[test]
fn two_lowerings_of_a_net_share_its_width() {
    let mut shared = shared();
    let stated = statements::widened(&["out".into()], 2400, &["m2".into(), "m3".into()]);
    let result = result_of(&first(shared.request(0)));
    shared.placed.apply(&result);
    assert_eq!(
        narrow_wires(&shared, &stated),
        vec![
            "min_width(\"out\", 2400, layers=(\"m2\", \"m3\")): out has no metal on m3 to size"
                .to_string()
        ]
    );
    let result = result_of(&first(shared.request(1)));
    shared.placed.apply(&result);
    assert_eq!(narrow_wires(&shared, &stated), Vec::<String>::new());
}
