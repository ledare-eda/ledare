// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::testing::{BOUND, ROWS, error, program};

/// The error of `routing`, on the rows that every test places, with the
/// pair's outn contact reached up on m2 by `n`; without its place.
fn refusal(routing: &str) -> String {
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         [outn] = contacts(pair, net(\"outn\"))\n\
         [outp] = contacts(pair, net(\"outp\"))\n\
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
             segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\", min_width = 600)\n\
             via(\"lift\", bottom = \"m2\", top = \"m3\", on = (n.landing, p.landing))"
        ),
        "lift: lands on a track of m2 from n.via to p.via, but no straight run of m2 joins them, \
         which the lowering refuses: join `n.via` and `p.via` by segments on m2 of one width, \
         right or left, end to end"
    );
    // A width statement of the net that sizes both alike makes them one run.
    let shown = error(&program(&format!(
        "{BOUND}; place_rows({ROWS})\n\
         [outn] = contacts(pair, net(\"outn\"))\n\
         [g] = gate(loads, net(\"outn\"))\n\
         n = access(\"n\", outn, layer = \"m2\", side = \"up\")\n\
         p = access(\"p\", g, layer = \"m2\", side = \"down\")\n\
         j = junction(\"j\", layer = \"m2\")\n\
         segment(\"w\", n.landing, j, layer = \"m2\", direction = \"right\")\n\
         segment(\"x\", j, p.landing, layer = \"m2\", direction = \"right\", min_width = 600)\n\
         min_width([net(\"outn\")], 400, layers = [\"m2\"])\n\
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
                  `loads.outn.sd.2` lands on: two route points share a landing where they face each \
                  other, as Stick's expansion shares the upper one's via, a row's contact or gate \
                  strap escaping down and the one of the same kind and net of the row below \
                  escaping up, their windows overlapping across x; ";
    // The loads' and the pair's outn contacts, `lo` and `po`, which face
    // each other, the loads' escaping down to `down`.
    let down = "lo = contacts(loads, net(\"outn\"))[0]\n\
                po = contacts(pair, net(\"outn\"))[0]\n\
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
            "[g] = gate(loads, net(\"outn\"))\naccess(\"up\", g, side = \"up\", landing = down.landing)",
            "`loads.outn.gate.0` is a gate strap and `loads.outn.sd.2` a contact",
        ),
        (
            "t = route_point(\"t\", source = \"ground.rail\")\n\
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
        "`landing` is the via `down.via`, which 2 accesses land on already: two route points that \
         face each other share a landing, as Stick's expansion shares one"
    );
}

/// The rows of `reach.stk.star`, the fixture's own, whose pair's devices are
/// written the other way round, so that the pair's contact of outn stands
/// across from the loads'.
const CROSSED: &str = "top = rail(\"top\", net(\"vdd\")); \
     loads = row(\"loads\", \"M3 M4\", sd = \"down\"); \
     pair = row(\"pair\", \"M2 M1\", sd = \"up\"); \
     tail = row(\"tail\", \"M0\", sd = \"up\"); \
     ground = rail(\"ground\", net(\"vss\"))";

/// What `routing` gives on `rows`, with the loads' contact of outn, `lo`,
/// and the pair's, `po`, the loads' escaping down to `kept`: its outputs
/// described, or its first error without its place. `OUTP` makes the
/// pair's contact of outp, `outp`, which a routing that names it begins
/// with.
const OUTP: &str = "[outp] = contacts(pair, net(\"outp\"))\n";

fn reached(rows: &str, routing: &str) -> String {
    let shown = crate::testing::outcome(&program(&format!(
        "{rows}; place_rows({ROWS})\n\
         [lo] = contacts(loads, net(\"outn\"))\n\
         [po] = contacts(pair, net(\"outn\"))\n\
         kept = access(\"kept\", lo, layer = \"m2\", side = \"down\")\n\
         {routing}\n"
    )));
    if shown.starts_with("declarations:") {
        return shown;
    }
    let first = shown.lines().next().unwrap_or_default().to_string();
    first
        .split_once(": ")
        .map_or(first.clone(), |(_, message)| message.to_string())
}

#[test]
fn a_reach_writes_its_turn_its_escape_its_piece_towards_the_via_and_its_copper_group() {
    let shown = reached(
        CROSSED,
        "r = reach(\"r\", po, landing = kept.landing, side = \"up\")",
    );
    for line in [
        "junction r.turn on m1\n",
        "r.escape on m1: pair.outn.sd.2 up to r.turn",
        "r.piece on m1: r.turn left to kept.via",
        // The lower route point reaches up and left: the catalogue's
        // `reach_upper_left`'s group.
        "r.group of \"outn\" on m1: [kept.escape, r.escape, r.piece, kept.via], covered at \
         r.turn from kept.via's left to r.escape's right, kept.via's bottom to r.escape's top, \
         area of [r.piece] waived",
    ] {
        assert!(shown.contains(line), "{line}:\n{shown}");
    }
    // Its parts' provenance says what each is.
    for said in [
        "the junction `r.turn` on m1, the turn of the reach `r`, whose cover joins",
        "the copper group `r.group` of the reach `r` on m1, `kept.escape`, `r.escape`, \
         `r.piece`, `kept.via` as one conductor",
    ] {
        assert!(shown.contains(said), "{said}:\n{shown}");
    }
}

#[test]
fn a_reach_is_refused_where_its_landing_or_its_terminals_dont_make_a_joint() {
    let faces = "the reach `r` lands on the via `kept.via`, which the access `kept` of \
                 `loads.outn.sd.2` lands on: a route point reaches another's via where the two face \
                 each other, a row's contact or gate strap escaping down and the one of the same \
                 kind and net of the row below escaping up; ";
    for (rows, routing, refused) in [
        (
            BOUND,
            "reach(\"r\", po, landing = kept.landing, side = \"up\")",
            "the windows of `pair.outn.sd.2` and `loads.outn.sd.2` stand at one x, so the reach \
             `r` has no way along the track: two route points whose windows overlap share their via \
             by `access(..., landing = ...)`"
                .to_string(),
        ),
        (
            CROSSED,
            "reach(\"r\", po, landing = kept.landing, side = \"down\")",
            format!("{faces}both escape down"),
        ),
        (
            CROSSED,
            "reach(\"r\", outp, landing = kept.landing, side = \"up\")",
            format!("{faces}`pair.outp.sd.3` is on \"outp\" and `loads.outn.sd.2` on \"outn\""),
        ),
        (
            CROSSED,
            "v = via(\"v\", bottom = \"m1\", top = \"m2\")\n\
             reach(\"r\", po, landing = v, side = \"up\")",
            "`landing` is the via `v`, which 0 accesses land on: a reach lands on the via of the \
             one access of the route point that it faces"
                .to_string(),
        ),
        (
            CROSSED,
            "v = via(\"v\", bottom = \"m2\", top = \"m3\")\n\
             reach(\"r\", po, landing = v, side = \"up\")",
            "`landing` is the via `v`, m2 to m3, and the route point `pair.outn.sd.2` is on m1: a \
             reach's escape and piece run on its route point's metal to its landing, a via from \
             that metal"
                .to_string(),
        ),
        (
            CROSSED,
            "v = via(\"v\", bottom = \"m1\", top = \"m2\", at = junction(\"j\", layer = \"m1\"))\n\
             reach(\"r\", po, landing = v, side = \"up\")",
            "`landing` is the via `v`, which stands at a node or on a track: a reach lands on an \
             access's own via, at its route point's escape's end"
                .to_string(),
        ),
        // On the fixtures' rows, where the two contacts of outn share a
        // landing.
        (
            BOUND,
            "access(\"twice\", po, side = \"up\", landing = kept.landing)\n\
             reach(\"r\", outp, landing = kept.landing, side = \"up\")",
            "`landing` is the via `kept.via`, which 2 accesses land on: a reach lands on the via \
             of the one access of the route point that it faces"
                .to_string(),
        ),
        (
            CROSSED,
            "reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
             reach(\"again\", outp, landing = kept.landing, side = \"up\")",
            "`landing` is the via `kept.via`, which the reach `r` lands on already: a reach's \
             joint takes the access that its via lands and the reach alone"
                .to_string(),
        ),
        (
            CROSSED,
            "reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
             access(\"onto\", outp, side = \"up\", landing = kept.landing)",
            "`landing` is the via `kept.via`, which the reach `r` lands on: a reach's joint takes \
             the access that its via lands and the reach alone"
                .to_string(),
        ),
    ] {
        let routing = if routing.contains("outp") {
            format!("{OUTP}{routing}")
        } else {
            routing.to_string()
        };
        assert_eq!(reached(rows, &routing), refused, "{routing}");
    }
}

#[test]
fn an_image_of_a_reach_is_a_reach_whose_copper_group_is_reflected() {
    let shown = reached(
        CROSSED,
        &format!(
            "{OUTP}r = reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
         [lp] = contacts(loads, net(\"outp\"))\n\
         image(\"side\", [kept, r], kind = \"mirror_x\", attach = {{lo: lp, po: outp}}, \
         about = (lo, lp))"
        ),
    );
    for line in [
        "junction side.r.turn on m1\n",
        "side.r.piece on m1: side.r.turn right to side.kept.via",
        // Mirrored across x, the reach turns right: `reach_upper_right`'s.
        "side.r.group of \"outp\" on m1: [side.kept.escape, side.r.escape, side.r.piece, \
         side.kept.via], covered at side.r.turn from side.r.escape's left to side.kept.via's \
         right, side.kept.via's bottom to side.r.escape's top, area of [side.r.piece] waived",
    ] {
        assert!(shown.contains(line), "{line}:\n{shown}");
    }
}

/// `CROSSED` with each row's contacts escaping as `loads` and `pair` say,
/// "up" or "down".
fn escaping(loads: &str, pair: &str) -> String {
    format!(
        "top = rail(\"top\", net(\"vdd\")); \
         loads = row(\"loads\", \"M3 M4\", sd = \"{loads}\"); \
         pair = row(\"pair\", \"M2 M1\", sd = \"{pair}\"); \
         tail = row(\"tail\", \"M0\", sd = \"up\"); \
         ground = rail(\"ground\", net(\"vss\"))"
    )
}

#[test]
fn a_reach_is_refused_where_an_escape_leaves_its_contact_against_its_native_escape() {
    let why = ": a reach's joint takes two escapes, each leaving its contact the way that its \
               native escape does";
    // The loads' contact escaping down to `kept`, the pair's up to it, as
    // the two face each other: against the rows where the rows place their
    // native escapes the other way.
    for (rows, refused) in [
        (
            escaping("up", "down"),
            format!(
                "the reach `r` leaves `pair.outn.sd.2` up, whose native escape the rows place \
                 down{why}"
            ),
        ),
        (
            escaping("up", "up"),
            format!(
                "the access `kept` leaves `loads.outn.sd.2` down, whose native escape the rows \
                 place up{why}"
            ),
        ),
    ] {
        assert_eq!(
            reached(
                &rows,
                "reach(\"r\", po, landing = kept.landing, side = \"up\")"
            ),
            refused,
            "{rows}"
        );
    }
}

#[test]
fn an_image_of_part_of_a_reach_is_refused_however_its_parts_are_named() {
    let whole = ": an image copies a reach whole, the reach, its turn, its escape, its piece, the \
                 via that the piece reaches and the access that lands on it, whose copper group \
                 the lowering takes as one conductor";
    for (things, attach, lacking) in [
        // The reach without the access whose via it reaches.
        (
            "[r]",
            "{po: outp}",
            "the reach `r` without the access `kept`, the segment `kept.escape`",
        ),
        // A part of it by a component's handle: the piece holds the turn and
        // the via, and neither the reach, its escape nor the access.
        (
            "[r.piece]",
            "{}",
            "the junction `r.turn` of the reach `r` without the reach `r`, the segment \
             `r.escape`, the access `kept`, the segment `kept.escape`",
        ),
    ] {
        assert_eq!(
            reached(
                CROSSED,
                &format!(
                    "{OUTP}r = reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
                     [lp] = contacts(loads, net(\"outp\"))\n\
                     image(\"side\", {things}, kind = \"mirror_x\", attach = {attach}, \
                     about = (lo, lp))"
                )
            ),
            format!("`things` holds {lacking}{whole}"),
            "{things}"
        );
    }
}

#[test]
fn an_image_of_a_reach_is_refused_where_destination_escapes_break_reach_rules() {
    use crate::testing::{rendered, two_pair_inputs};

    // 1. Attached to a non-row route point (a rail) instead of a row contact or
    // gate strap.
    assert_eq!(
        reached(
            CROSSED,
            "r = reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
             [lp] = contacts(loads, net(\"outp\"))\n\
             gnd = route_point(\"gnd\", source = \"ground.rail\")\n\
             image(\"side\", [kept, r], kind = \"mirror_x\", attach = {lo: lp, po: gnd}, \
             about = (lo, lp))"
        ),
        "the reach `side.r` lands on the via `side.kept.via`, which the access `side.kept` of \
         `loads.outp.sd.3` lands on: a route point reaches another's via where the two face each \
         other, a row's contact or gate strap escaping down and the one of the same kind and net \
         of the row below escaping up; `gnd` and `loads.outp.sd.3` aren't both a row's contacts \
         or gate straps"
    );

    // 2. mirror_y onto rows where the transformed down-escaping reach does
    // not stand above the up-escaping access.
    assert_eq!(
        reached(
            CROSSED,
            &format!(
                "{OUTP}r = reach(\"r\", po, landing = kept.landing, side = \"up\")\n\
                 [lp] = contacts(loads, net(\"outp\"))\n\
                 image(\"flip\", [kept, r], kind = \"mirror_y\", attach = {{lo: lp, po: outp}}, \
                 about = (lo, lp))"
            )
        ),
        "the reach `flip.r` lands on the via `flip.kept.via`, which the access `flip.kept` of \
         `loads.outp.sd.3` lands on: a route point reaches another's via where the two face each \
         other, a row's contact or gate strap escaping down and the one of the same kind and net \
         of the row below escaping up; the one that escapes down doesn't stand above the one that \
         escapes up"
    );

    // 3. mirror_y onto rows whose native escape direction (`Contact.up`)
    // disagrees with the copied reach's or copied kept access's transformed
    // escape side.
    let why = ": a reach's joint takes two escapes, each leaving its contact the way that its \
               native escape does";
    for (bot_upper_sd, bot_lower_sd, expected) in [
        (
            "up",
            "up",
            format!(
                "the reach `flip.r` leaves `bot_upper.outn2.sd.2` down, whose native escape the \
                 rows place up{why}"
            ),
        ),
        (
            "down",
            "down",
            format!(
                "the access `flip.kept` leaves `bot_lower.outn2.sd.2` up, whose native escape the \
                 rows place down{why}"
            ),
        ),
    ] {
        let script = program(&format!(
            "top_upper = row(\"top_upper\", \"M3 M4\", sd = \"down\"); \
             top_lower = row(\"top_lower\", \"M2 M1\", sd = \"up\"); \
             bot_upper = row(\"bot_upper\", \"M6 M5\", sd = {bot_upper_sd:?}); \
             bot_lower = row(\"bot_lower\", \"M7 M8\", sd = {bot_lower_sd:?}); \
             place_rows([rail(\"top\", net(\"vdd\")), \
             top_upper, \
             top_lower, \
             rail(\"mid_vss\", net(\"vss\")), \
             rail(\"mid_vdd\", net(\"vdd\")), \
             bot_upper, \
             bot_lower, \
             rail(\"ground\", net(\"vss\"))])\n\
             [tu] = contacts(top_upper, net(\"outn\"))\n\
             [tl] = contacts(top_lower, net(\"outn\"))\n\
             [bu] = contacts(bot_upper, net(\"outn2\"))\n\
             [bl] = contacts(bot_lower, net(\"outn2\"))\n\
             kept = access(\"kept\", tu, layer = \"m2\", side = \"down\")\n\
             r = reach(\"r\", tl, landing = kept.landing, side = \"up\")\n\
             image(\"flip\", [kept, r], kind = \"mirror_y\", attach = {{tu: bl, tl: bu}}, \
             about = (tu, bl))\n"
        ));
        let shown = rendered(&script, &two_pair_inputs(&script));
        let first = shown.lines().next().unwrap_or_default();
        let message = first.split_once(": ").map_or(first, |(_, m)| m);
        assert_eq!(message, expected, "sd=({bot_upper_sd}, {bot_lower_sd})");
    }
}
