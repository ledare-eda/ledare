// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A row of capacitor units in a script: its word and what it refuses,
//! `exclude_fill` of its rows, the count and the centroids that the rows
//! taken hold, and the feet: a via on one, an access or a collector of one,
//! refused at its call, and each stub that leaves one, to a via or to a
//! point that a via stands at, held by an order off its row's bound or
//! refused after the run, saying which of what the order must hold it
//! misses.

use crate::testing::{program, units_outcome};

/// The outcome of `body`, the program's, with the units' inputs.
fn outcome(body: &str) -> String {
    units_outcome(&program(body))
}

/// The first line of the outcome of `body`: an error's place and message.
fn error(body: &str) -> String {
    outcome(body).lines().next().unwrap_or_default().to_string()
}

/// A row of CU's and CV's units, legs down, placed alone, and the
/// route points of CU's feet, `cu`, left to right.
const UNITS: &str = "units = capacitor_units(\"units\", \"CU CV CU CV\", legs = \"down\"); \
place_rows([units])\n\
                     cu = contacts(units, net(\"inp\"))";

/// [`UNITS`] with CU's feet left by stubs down to vias, a track on m5
/// between them and a shield on m1 alone, `order` stating what holds them.
fn stubs(order: &str) -> String {
    format!(
        "{UNITS}\n\
         v0 = via(\"v0\", bottom = \"m4\", top = \"m5\")\n\
         v1 = via(\"v1\", bottom = \"m4\", top = \"m5\")\n\
         segment(\"stub0\", cu[0], v0, layer = \"m4\", direction = \"down\")\n\
         segment(\"stub1\", cu[1], v1, layer = \"m4\", direction = \"down\")\n\
         track = segment(\"track\", v0, v1, layer = \"m5\", direction = \"right\")\n\
         shield = segment(\"shield\", junction(\"shield.a\", layer = \"m1\"), \
         junction(\"shield.b\", layer = \"m1\"), layer = \"m1\", direction = \"right\")\n\
         {order}"
    )
}

#[test]
fn a_row_of_units_is_declared_by_its_word() {
    let found =
        outcome("place_rows([capacitor_units(\"units\", \"CU CV CU CV\", legs = \"down\")])");
    assert!(
        found.contains(
            "capacitor_units('CU CV CU CV', name='units', legs='down') at test.stk.star:"
        ),
        "{found}"
    );
    for (body, words) in [
        (
            "capacitor_units(\"u\", \"CU CU\")",
            "`capacitor_units` takes `legs = `, which is left out",
        ),
        (
            "capacitor_units(\"u\", \"CU CU\", legs = \"left\")",
            "capacitor_units('CU CU', name='u', legs='left'): legs is 'left'; its units' legs \
             leave them \"down\" or \"up\", towards a channel",
        ),
        (
            "capacitor_units(\"u\", \"CU CU | CV\", legs = \"up\")",
            "it has 2 places left of the axis and 1 right of it",
        ),
        (
            "capacitor_units(\"u\", \"CU - | CV CV\", legs = \"up\")",
            "stands opposite an empty place",
        ),
        (
            "capacitor_units(\"u\", \"CU | CV\", legs = \"up\", turned = {part(\"CU\"): 90})",
            "turns CU a quarter, but not CV, its mirror image",
        ),
        (
            "capacitor_units(\"u\", \"CU CU\", legs = \"up\", turned = {part(\"CV\"): 90})",
            "turns CV, which it doesn't name",
        ),
        (
            "capacitor_units(\"u\", \"CU CU\", legs = \"up\", other = 1)",
            "`capacitor_units` takes no `other`",
        ),
    ] {
        let found = error(body);
        assert!(found.contains(words), "{body}: {found}");
    }
}

#[test]
fn the_rows_taken_hold_each_capacitors_units_and_their_centroids() {
    // CU's two units and CV's one: CV has two.
    let found = error("place_rows([capacitor_units(\"u\", \"CU CV CU\", legs = \"down\")])");
    assert!(
        found.contains("place_rows draws 1 unit of CV in rows u, but the schematic's CV has 2"),
        "{found}"
    );
    // CU and CV, a common centroid, each alike in each row across a gap that
    // the lowering derives; CU in the upper row and CV in both, which is
    // refused there and taken where the gap is pinned; and each in a row of
    // its own, whose centroids are apart whatever the gap, taken.
    let alike = "upper = capacitor_units(\"upper\", \"CU CV\", legs = \"down\"); \
    lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\"); place_rows([upper, \
                 lower])";
    assert!(
        !outcome(alike).contains("unequal shares"),
        "{}",
        outcome(alike)
    );
    // With an axis too: both halves count toward each capacitor's units and
    // centroids; CU and CV aren't declared symmetric in `units_inputs`, so
    // `CU | CV` is refused as an undeclared symmetry, while `CL | CL`
    // (self-imaged on `bias` and `tail`) places with both halves counted.
    let axis = "upper = capacitor_units(\"upper\", \"CU | CV\", legs = \"up\"); \
    lower = capacitor_units(\"lower\", \"CV | CU\", legs = \"down\"); place_rows([upper, \
                lower])";
    let axis_found = outcome(axis);
    assert!(
        axis_found.contains("the rows mirror CU+CV, which is a symmetry of the circuit"),
        "{axis_found}"
    );
    let self_axis = "place_rows([capacitor_units(\"caps\", \"CL | CL\", legs = \"down\")])";
    let self_found = outcome(self_axis);
    assert!(
        self_found.contains("capacitor_units('CL | CL', name='caps', legs='down')"),
        "{self_found}"
    );
    let shared = "upper = capacitor_units(\"upper\", \"CU CU CV\", legs = \"down\"); \
    lower = capacitor_units(\"lower\", \"CV\", legs = \"down\"); place_rows([upper, \
                  lower]{gaps})";
    let found = outcome(&shared.replace("{gaps}", ""));
    assert!(
        found.contains("CU+CV stand in rows `upper` to `lower` in unequal shares"),
        "{found}"
    );
    let pinned = shared.replace("{gaps}", ", gaps = [exact_gap(upper, lower, 6000)]");
    assert!(
        !outcome(&pinned).contains("unequal shares"),
        "{}",
        outcome(&pinned)
    );
    let split = "place_rows([capacitor_units(\"upper\", \"CU CU\", legs = \"down\"), \
                 capacitor_units(\"lower\", \"CV CV\", legs = \"down\")])";
    let taken = outcome(split);
    assert!(taken.starts_with("declarations:"), "{taken}");
}

#[test]
fn exclude_fill_names_passive_rows_and_may_split_a_capacitor_across_statements() {
    let rows = "upper = capacitor_units(\"upper\", \"CU CV\", legs = \"down\")\n\
                lower = capacitor_units(\"lower\", \"CV CU\", legs = \"down\")\n";
    let found = outcome(&format!(
        "{rows}exclude_fill(upper, lower, why = \"the units' own, merged\")\n\
         place_rows([upper, lower])"
    ));
    assert!(found.contains("fill group rows upper, lower"), "{found}");
    assert!(
        found.contains("rows upper, lower: the units' own, merged"),
        "{found}"
    );
    // One row of a capacitor may be excluded alone, or its rows split across
    // several statements: each row is named by its row name, not its devices.
    let single = outcome(&format!(
        "{rows}exclude_fill(upper, why = \"upper half alone\")\n\
         place_rows([upper, lower])"
    ));
    assert!(single.contains("fill group rows upper"), "{single}");
    assert!(single.contains("rows upper: upper half alone"), "{single}");
    let split = outcome(&format!(
        "{rows}exclude_fill(upper, why = \"upper half\")\n\
         exclude_fill(lower, why = \"lower half\")\n\
         place_rows([upper, lower])"
    ));
    assert!(split.contains("fill group rows upper\n"), "{split}");
    assert!(split.contains("fill group rows lower\n"), "{split}");
    // A statement naming a passive row spans from its first row to its last;
    // where another statement's passive row stands between them in the frame's
    // stack, the host refuses at the spanning statement, naming both.
    let interleaved = error(
        "r0 = capacitor_units(\"r0\", \"CU\", legs = \"down\")\n\
         r1 = capacitor_units(\"r1\", \"CV\", legs = \"down\")\n\
         r2 = capacitor_units(\"r2\", \"CU CV\", legs = \"down\")\n\
         exclude_fill(r0, r2, why = \"outer\")\n\
         exclude_fill(r1, why = \"middle\")\n\
         place_rows([r0, r1, r2])",
    );
    assert!(
        interleaved.contains("this `exclude_fill` (`r0`, `r2`) spans `r1`")
            && interleaved.contains("`exclude_fill` (`r1`) at line"),
        "{interleaved}"
    );
    // A passive row that no statement names between two rows of one statement
    // is covered as today (like a rail between two rows of a capacitor).
    let unnamed_middle = outcome(
        "r0 = capacitor_units(\"r0\", \"CU\", legs = \"down\")\n\
         r1 = capacitor_units(\"r1\", \"CV\", legs = \"down\")\n\
         r2 = capacitor_units(\"r2\", \"CU CV\", legs = \"down\")\n\
         exclude_fill(r0, r2, why = \"outer\")\n\
         place_rows([r0, r1, r2], gaps = [exact_gap(r0, r1, 5000), exact_gap(r1, r2, 5000)])",
    );
    assert!(
        unnamed_middle.contains("fill group rows r0, r2"),
        "{unnamed_middle}"
    );
    let found = error(
        "exclude_fill(\"units\", why = \"before\")\n\
         capacitor_units(\"units\", \"CU CV CU CV\", legs = \"down\")",
    );
    assert!(
        found.contains("`row 1` is the str \"units\": a row of cells or a passive row"),
        "{found}"
    );
}

#[test]
fn a_via_an_access_or_a_collector_on_a_foot_is_refused_at_its_call() {
    for (word, call) in [
        (
            "via",
            "via(\"v\", bottom = \"m4\", top = \"m5\", at = cu[0])",
        ),
        (
            "access",
            "access(\"a\", cu[0], layer = \"m5\", side = \"down\")",
        ),
        (
            "collect",
            "collect(\"c\", cu, layer = \"m5\", side = \"down\")",
        ),
    ] {
        let found = error(&format!("{UNITS}\n{call}"));
        assert!(
            found.contains(&format!(
                "`{word}` stands a via's pad on `units.CU.b.0`, the foot of a unit of `units`"
            )),
            "{word}: {found}"
        );
    }
}

#[test]
fn a_stub_from_a_foot_is_held_by_an_order_off_the_rows_bound() {
    // Held: by the via, or by a segment that the via stands on, next to
    // the bound, a shield beyond them.
    for order in [
        "top_to_bottom(bound(units), v0)\ntop_to_bottom(bound(units), v1)",
        "top_to_bottom(bound(units), track)",
        "top_to_bottom(bound(units), track, layers = [\"m4\", \"m5\"])",
        "top_to_bottom(bound(units), track, shield, layers = [\"m1\", \"m4\"])",
    ] {
        let found = outcome(&stubs(order));
        assert!(!found.contains("nothing holds"), "{order}: {found}");
    }
    // Missed: no order, a reversed one, one across, one of the tracks'
    // metal alone, one of their own shapes, and one that stands a shield on
    // m1 alone between the bound and the track, which the lowering holds
    // apart from each on m1 alone, and v1 beyond v0.
    for (order, words) in [
        (
            "",
            "no order names the row's bound, `row.units`, and the via or a segment that it \
             stands on",
        ),
        (
            "top_to_bottom(track, bound(units))",
            "the order `top_to_bottom(track, row.units)` puts `track` above the bound, where \
             the row's legs leave it down",
        ),
        (
            "left_to_right(bound(units), track)",
            "the order `left_to_right(row.units, track)` orders them left to right",
        ),
        (
            "top_to_bottom(bound(units), track, layers = [\"m5\"])",
            "holds them on m5 alone, not on m4, the bottom plates' metal",
        ),
        (
            "top_to_bottom(bound(units), track, own = True)",
            "is of its things' own shapes (`own = True`), which leaves their pads out",
        ),
        (
            "top_to_bottom(bound(units), shield, track, layers = [\"m1\", \"m4\"])",
            "puts `shield` between the bound and `track`, and an order holds apart only the \
             things next to each other in it, each two on the metal that both stand on, which \
             may leave out m4",
        ),
    ] {
        let found = error(&stubs(order));
        assert!(
            found.contains("the stub `stub0` leaves `units.CU.b.0`, the foot of a unit of `units`"),
            "{order}: {found}"
        );
        assert!(found.contains(words), "{order}: {found}");
        assert!(
            found.contains("state `top_to_bottom(bound(units), v0)`"),
            "{order}: {found}"
        );
    }
    let found = error(&stubs("top_to_bottom(bound(units), v0, v1)"));
    assert!(
        found.contains(
            "the stub `stub1` leaves `units.CU.b.1`, the foot of a unit of `units`, to the via \
             `v1`, which nothing holds off its own plate: the order \
             `top_to_bottom(row.units, v0, v1)` puts `v0` between the bound and `v1`"
        ),
        "{found}"
    );
}

/// [`UNITS`] with CU's first foot left by a stub down to a junction, `j`,
/// on m4, and `at_j` there: its outcome refuses the second foot too, which
/// meets nothing.
fn to_junction(at_j: &str) -> String {
    format!(
        "{UNITS}\n\
         j = junction(\"j\", layer = \"m4\")\n\
         segment(\"stub\", cu[0], j, layer = \"m4\", direction = \"down\")\n\
         {at_j}"
    )
}

/// Asserts that `found`, [`to_junction`]'s outcome, holds its stub: the
/// run's checks ran, refusing the second foot, and refused no stub.
fn held(found: &str) {
    assert!(
        found.contains("the route point `units.CU.b.1` meets nothing of the graph"),
        "{found}"
    );
    assert!(
        !found.contains("which nothing holds off its own plate")
            && !found.contains("where no via stands with a pad"),
        "{found}"
    );
}

#[test]
fn a_stub_to_a_point_is_held_by_the_via_that_stands_there() {
    // A via at the stub's end, from the plates' metal up, and its track.
    let standing = "v = via(\"v\", bottom = \"m4\", top = \"m5\", at = j)\n\
                    track = segment(\"track\", v, junction(\"end\", layer = \"m5\"), \
                    layer = \"m5\", direction = \"right\")";
    let found = outcome(&to_junction(&format!(
        "{standing}\ntop_to_bottom(bound(units), track)"
    )));
    held(&found);
    let found = outcome(&to_junction(standing));
    assert!(
        found.contains(
            "the stub `stub` leaves `units.CU.b.0`, the foot of a unit of `units`, to the via \
             `v`, at the junction `j`, which nothing holds off its own plate: no order names the \
             row's bound"
        ),
        "{found}"
    );
    assert!(
        found.contains("state `top_to_bottom(bound(units), v)`"),
        "{found}"
    );
    // A stack from m3 to m5, which takes m4 within it, held by its own order.
    let found = outcome(&to_junction(
        "v = via(\"v\", bottom = \"m3\", top = \"m5\", at = j)\n\
         top_to_bottom(bound(units), v)",
    ));
    held(&found);
    // A segment that ends at the junction, whose footprint there holds the
    // via's pad: held by its order, and refused without one.
    let from_j = "v = via(\"v\", bottom = \"m4\", top = \"m5\", at = j)\n\
                  run = segment(\"run\", j, junction(\"end\", layer = \"m4\"), \
                  layer = \"m4\", direction = \"right\")";
    let found = outcome(&to_junction(&format!(
        "{from_j}\ntop_to_bottom(bound(units), run)"
    )));
    held(&found);
    let found = outcome(&to_junction(from_j));
    assert!(
        found.contains(
            "the stub `stub` leaves `units.CU.b.0`, the foot of a unit of `units`, to the via \
             `v`, at the junction `j`, which nothing holds off its own plate"
        ),
        "{found}"
    );
    // A bare junction, and one where a via stands off the plates' metal,
    // below it.
    for at_j in ["", "via(\"v\", bottom = \"m2\", top = \"m3\", at = j)"] {
        let found = outcome(&to_junction(at_j));
        assert!(
            found.contains(
                "the segment `stub` leaves `units.CU.b.0`, the foot of a unit of `units`, to the \
                 junction `j`, where no via stands with a pad on m4: a stub from a foot ends at a \
                 via, or at a point that one stands at"
            ),
            "{at_j}: {found}"
        );
    }
}
