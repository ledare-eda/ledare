// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{ROWS, error, program};

/// The error of `routing`, on the rows that every test places, with the
/// pair's outn contact reached up on m2 by `n`; without its place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "place_rows({ROWS})\n\
         [outn] = contacts(\"pair\", \"outn\")\n\
         [outp] = contacts(\"pair\", \"outp\")\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         {routing}\n"
    )));
    shown
        .split_once(": ")
        .map_or(shown.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_landing_between_two_vias_that_no_run_joins_is_refused() {
    // As the reviewer's no_track: two m2 vias, no wire between them.
    assert_eq!(
        refusal(
            "p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
             via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))"
        ),
        "lift: lands on a track of m2 from n.via to p.via, but no straight run of m2 joins them, \
         which the lowering refuses: join `n.via` and `p.via` by segments on m2 of one width, \
         right or left, end to end"
    );
    // A wire up across them is no run of the track.
    assert!(
        refusal(
            "p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
             segment(\"w\", n.landing, p.landing, layer = \"m2\", direction = \"up\")\n\
             via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))"
        )
        .starts_with("lift: lands on a track of m2"),
    );
}

#[test]
fn a_landing_between_vias_that_wires_of_two_widths_join_is_refused() {
    // As the lowering chains a run of one width alone: a wire of the least
    // width and one 600 nm wide, end to end, are two runs, neither of which
    // joins the two vias.
    assert_eq!(
        refusal(
            "p = access(\"p\", outp, layer = \"m2\", side = \"up\")\n\
             j = junction(\"j\", layer = \"m2\")\n\
             segment(\"w\", n.landing, j, layer = \"m2\", direction = \"right\")\n\
             segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\", width = 600)\n\
             via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))"
        ),
        "lift: lands on a track of m2 from n.via to p.via, but no straight run of m2 joins them, \
         which the lowering refuses: join `n.via` and `p.via` by segments on m2 of one width, \
         right or left, end to end"
    );
    // A width statement of the net that sizes both alike makes them one run.
    let shown = error(&program(&format!(
        "place_rows({ROWS})\n\
         [outn] = contacts(\"pair\", \"outn\")\n\
         [g] = gate(\"loads\", \"outn\")\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         p = access(\"p\", g, layer = \"m2\", side = \"down\")\n\
         j = junction(\"j\", layer = \"m2\")\n\
         segment(\"w\", n.landing, j, layer = \"m2\", direction = \"right\")\n\
         segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\", width = 600)\n\
         width([\"outn\"], 400, layers = [\"m2\"])\n\
         via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))\n"
    )));
    assert!(!shown.contains("lands on a track"), "{shown}");
}

#[test]
fn an_envelope_is_the_lowerings_to_hold_to_its_landings_track() {
    // As the reviewer found: a via landed on the landing's track of one via
    // shares its height in the lowering, which a check of the script's
    // runs alone would refuse; the host leaves an envelope to the lowering's
    // solve, which holds it.
    let shown = refusal(
        "lift = via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, n.landing))\n\
         segment(\"up\", lift, boundary(\"top_edge\", layer = \"m3\", side = \"top\"), layer = \
         \"m3\", direction = \"up\")\n\
         access(\"p\", outp, layer = \"m2\", side = \"up\", envelope = [lift])",
    );
    assert!(!shown.contains("envelope"), "{shown}");
}

#[test]
fn two_accesses_share_a_landing_only_where_they_face_each_other() {
    let shared = "the access `up` lands on the via `down.via`, which the access `down` of \
                  `loads.outn.sd.2` lands on: two terminals share a landing where they face each \
                  other, as Stick's expansion shares the upper one's via, a row's contact or gate \
                  strap escaping down and the one of the same kind and net of the row below \
                  escaping up, their windows overlapping across x; ";
    // The loads' and the pair's outn contacts, `lo` and `po`, which face
    // each other, the loads' escaping down to `down`.
    let down = "lo = contacts(\"loads\", \"outn\")[0]\n\
                po = contacts(\"pair\", \"outn\")[0]\n\
                down = access(\"down\", lo, layer = \"m2\", side = \"down\")\n";
    for (routing, why) in [
        // As the reviewer's bad_lane: both escape the same way.
        (
            "access(\"up\", po, side = \"down\", landing = down.landing)",
            "both escape down",
        ),
        (
            "access(\"up\", outp, side = \"up\", landing = down.landing)",
            "`pair.outp.sd.3` is on \"outp\" and `loads.outn.sd.2` on \"outn\"",
        ),
        (
            "[g] = gate(\"loads\", \"outn\")\naccess(\"up\", g, side = \"up\", landing = down.landing)",
            "`loads.outn.gate.0` is a gate strap and `loads.outn.sd.2` a contact",
        ),
        (
            "t = terminal(\"t\", source = \"ground.rail\")\n\
             access(\"up\", t, side = \"up\", landing = down.landing)",
            "`t` and `loads.outn.sd.2` aren't both a row's contacts or gate straps",
        ),
    ] {
        assert_eq!(
            refusal(&format!("{down}{routing}")),
            format!("{shared}{why}"),
            "{routing}"
        );
    }
    // A third access onto one landing.
    assert_eq!(
        refusal(&format!(
            "{down}access(\"up\", po, side = \"up\", landing = down.landing)\n\
             access(\"third\", outp, side = \"up\", landing = down.landing)"
        )),
        "`landing` is the via `down.via`, which 2 accesses land on already: two terminals that \
         face each other share a landing, as Stick's expansion shares one"
    );
}
