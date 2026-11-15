"""The variants that the stick diagrams' harness (stick_layouts.py) draws
and that don't pass whole, each with the stage where it fails, what it
fails with there, what its graph was lowered without, and why
(proposals/stick_blocks.md, "The harness"). stick_layouts_check_test holds
each variant to it, strict both ways, so that a regression within a
failing variant shows; 2d to 2f empty it, 2f removing its kinds of what
the harness leaves out (stick_layouts.LEFT_OUT) from what the entries were
lowered without, as 2d removed the orders and 2e the symmetry statements."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Failure:
    """A variant of `block` that fails at `stage` (stick_layouts.STAGES)
    with `fails_with`: the expansion's diagnostics or the error's text as
    the harness gives them (`stick_layouts.Outcome.failure`), DRC's
    violations by rule with their counts, or LVS's mismatches; or that
    passes every stage, `stage` None and `fails_with` empty, with its graph
    lowered without part of its diagram. `lowered_without` are the kinds of
    what step 2f draws that its diagram holds, which the expansion
    left out (stick_layouts.LEFT_OUT); `why` says why it fails, or what
    passing so leaves unproven."""

    block: str
    stage: str | None
    fails_with: str
    lowered_without: tuple[str, ...]
    why: str


# The solve's work limit, which the lowering reaches where it completes more
# orders than it can within it, in the solve of the wire length, after the
# fewest single cuts'.
_WIRE_LIMIT = (
    "WorkLimit: the metric solve of the wire length reached its work limit, "
    "10 of CP-SAT's deterministic units: it proves nothing of the layouts that "
    "the routing states; state some of the lowering's open choices"
)

_OPEN_LATER = (
    "With the written order (2d) and the correspondences (2e) stated, the "
    "solve of the fewest single cuts lowers, and the solve of the wire length "
    "after it runs out of the work limit. If 2f's statements don't bring it "
    "within the limit, the diagram states the orders that it needs "
    '(stick_blocks.md, "Open questions", "A diagram that the solve can\'t '
    'lower within its work limit").'
)

# What the folded cascode's and the Miller OTA's lowerings give.
_FOLDED_CASCODE = (
    "ConstraintError: contradictory geometry constraints: these 38 "
    "can't all hold, whichever of its options each choice among them "
    "takes:\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M2's gate at x = -2.98 "
    "to -2.42 um: $crossing.1142 <= -2.85 um\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M2's gate at x = -2.98 "
    "to -2.42 um: $crossing.1142 >= x.bottom.x + 0.14 um (option 1)\n"
    "  x/bottom-t_x_out_ncas: up alignment: x@t_x_out_ncas.x = "
    "x.bottom.x\n"
    '  mirror_x(nets = {"f1": "f2", "p1": "p2", "inp": "inn", "x": '
    '"out"}, columns = {bnc_left: bnc_right, bp_left: bp_right, '
    "bpc_left: bpc_right, f2_left: f1_right, f1_left: f2_right, "
    "inp_left: inn_right, p1_left: p2_right, tail_left: tail_right, "
    "p2_left: p1_right, inn_pin: inp_pin, vss_left: vss_right, x: "
    "out, vdd_left: vdd_right, ibias_left: ibias_right, inp_step: "
    "inn_step, f1_step: f2_step, p2_step: p1_step}): mirror_x "
    "x@t_x_out_ncas, out@t_x_out_ncas about mirror.p1.sd.1, "
    "mirror.p2.sd.8 (x): x@t_x_out_ncas.x + out@t_x_out_ncas.x = 0 "
    "um\n"
    "  out/t_x_out_ncas-casx: up alignment: out@casx.x = "
    "out@t_x_out_ncas.x\n"
    "  left_of(out, vss_right): out/casx-top left of "
    "vss_right/vss_mid-top on m3, 0.31 um apart on m3 by Ledare's "
    "relaxed space, which least_spaces(...) would let stand at the "
    "least: vss_right@vss_mid.x >= out@casx.x + 0.59 um\n"
    "  vss_right/vss_sink-vss_mid: up alignment: vss_right@vss_mid.x "
    "= vss_right@vss_sink.x\n"
    "  vss_right/sink2s-vss_sink: up alignment: vss_right@vss_sink.x "
    "= vss_right@sink2s.x\n"
    "  vss_right/vss_tail-sink2s: up alignment: vss_right@sink2s.x = "
    "vss_right@vss_tail.x\n"
    "  vss_right/bottom-vss_tail: up alignment: vss_right@vss_tail.x "
    "= vss_right.bottom.x\n"
    "  vss_right/bottom-vss_tail (m3, vss) left of M9's gate at x = "
    "2.42 to 2.98 um: $crossing.2248 >= vss_right.bottom.x + 0.14 um "
    "(option 1)\n"
    "  vss_right/bottom-vss_tail (m3, vss) left of M9's gate at x = "
    "2.42 to 2.98 um: $crossing.2248 <= 2.46 um\n"
    '  mirror_x(nets = {"f1": "f2", "p1": "p2", "inp": "inn", "x": '
    '"out"}, columns = {bnc_left: bnc_right, bp_left: bp_right, '
    "bpc_left: bpc_right, f2_left: f1_right, f1_left: f2_right, "
    "inp_left: inn_right, p1_left: p2_right, tail_left: tail_right, "
    "p2_left: p1_right, inn_pin: inp_pin, vss_left: vss_right, x: "
    "out, vdd_left: vdd_right, ibias_left: ibias_right, inp_step: "
    "inn_step, f1_step: f2_step, p2_step: p1_step}): mirror_x "
    "vss_left@vss_mid, vss_right@vss_mid about mirror.p1.sd.1, "
    "mirror.p2.sd.8 (x): vss_left@vss_mid.x + vss_right@vss_mid.x = "
    "0 um\n"
    "  left_of(inn_pin, vss_left): inn_pin/t_inp_inn_quad1-top left "
    "of vss_left/vss_mid-top on m3, 0.31 um apart on m3 by Ledare's "
    "relaxed space, which least_spaces(...) would let stand at the "
    "least: vss_left@vss_mid.x >= inn_pin@t_inp_inn_quad1.x + 0.59 "
    "um\n"
    "  inn_pin/t_inn_inp_quad2-t_inp_inn_quad1: up alignment: "
    "inn_pin@t_inp_inn_quad1.x = inn_pin@t_inn_inp_quad2.x\n"
    "  inn_pin/ic3-t_inn_inp_quad2: up alignment: "
    "inn_pin@t_inn_inp_quad2.x = inn_pin@ic3.x\n"
    '  half_turn(nets = {"inp": "inn"}, columns = {inp_left: '
    "inn_right, inn_pin: inp_pin, inn_step: inp_step}, within = "
    "[ic3, ic0]): half_turn inn_pin@ic3, inp_pin@ic0 about "
    "mirror.vdd.sd.9, mirror.vdd.sd.17 (x): inn_pin@ic3.x + "
    "inp_pin@ic0.x = 0 um\n"
    "  inp_pin/bottom-ic0: up alignment: inp_pin@ic0.x = "
    "inp_pin.bottom.x\n"
    "  inp_pin/bottom-ic0 (m3, inp) left of M9's gate at x = 3.5 to "
    "4.06 um: $crossing.2426 >= inp_pin.bottom.x + 0.14 um (option "
    "1)\n"
    "  inp_pin/bottom-ic0 (m3, inp) left of M9's gate at x = 3.5 to "
    "4.06 um: $crossing.2426 <= 3.54 um\n"
    "  x/bottom-t_x_out_ncas (m3, x) right of M2's gate at x = -2.98 "
    "to -2.42 um: x.bottom.x >= $crossing.1143 + 0.14 um (option 2)\n"
    "  x/bottom-t_x_out_ncas (m3, x) right of M2's gate at x = -2.98 "
    "to -2.42 um: $crossing.1143 >= -2.55 um\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M2's gate at x = -1.9 "
    "to -1.34 um: $crossing.1144 >= x.bottom.x + 0.14 um (option 2)\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M2's gate at x = -1.9 "
    "to -1.34 um: $crossing.1144 <= -1.77 um\n"
    "  no unrelated conductors over M1/M2: x/bottom-t_x_out_ncas "
    "(m3, x), across the gates of M1 and M2 from y = 16.975 to "
    "20.975 um, beside them or between two where it fits (23 of its "
    "25 places ruled out by the others as the rows stand): one of "
    "its options 1 to 2 holds\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M4's gate at x = -2.78 "
    "to -1.78 um: $crossing.1240 >= x.bottom.x + 0.14 um (option 1)\n"
    "  x/bottom-t_x_out_ncas (m3, x) left of M4's gate at x = -2.78 "
    "to -1.78 um: $crossing.1240 <= -2.54 um\n"
    "  x/bottom-t_x_out_ncas (m3, x) right of M4's gate at x = -2.78 "
    "to -1.78 um: x.bottom.x >= $crossing.1241 + 0.14 um (option 2)\n"
    "  x/bottom-t_x_out_ncas (m3, x) right of M4's gate at x = -2.78 "
    "to -1.78 um: $crossing.1241 >= -2.02 um\n"
    "  no unrelated conductors over M3/M4: x/bottom-t_x_out_ncas "
    "(m3, x), across the gates of M3 and M4 from y = 27.5 to 31.5 "
    "um, beside them or between two where it fits (23 of its 25 "
    "places ruled out by the others as the rows stand): one of its "
    "options 1 to 2 holds\n"
    "  vss_right/bottom-vss_tail (m3, vss) left of M9's gate at x = "
    "3.5 to 4.06 um: $crossing.2250 >= vss_right.bottom.x + 0.14 um "
    "(option 2)\n"
    "  vss_right/bottom-vss_tail (m3, vss) left of M9's gate at x = "
    "3.5 to 4.06 um: $crossing.2250 <= 3.54 um\n"
    "  vss_right/bottom-vss_tail (m3, vss) right of M9's gate at x = "
    "3.5 to 4.06 um: vss_right.bottom.x >= $crossing.2251 + 0.14 um "
    "(option 3)\n"
    "  vss_right/bottom-vss_tail (m3, vss) right of M9's gate at x = "
    "3.5 to 4.06 um: $crossing.2251 >= 4.02 um\n"
    "  no unrelated conductors over M10/M9: "
    "vss_right/bottom-vss_tail (m3, vss), across the gates of M9 and "
    "M10 from y = 51.035 to 59.035 um, beside them or between two "
    "where it fits (14 of its 17 places ruled out by the others as "
    "the rows stand): one of its options 1 to 3 holds\n"
    "  inp_pin/bottom-ic0 (m3, inp) left of M9's gate at x = 4.58 to "
    "5.14 um: $crossing.2428 >= inp_pin.bottom.x + 0.14 um (option "
    "2)\n"
    "  inp_pin/bottom-ic0 (m3, inp) left of M9's gate at x = 4.58 to "
    "5.14 um: $crossing.2428 <= 4.62 um\n"
    "  no unrelated conductors over M10/M9: inp_pin/bottom-ic0 (m3, "
    "inp), across the gates of M9 and M10 from y = 51.035 to 59.035 "
    "um, beside them or between two where it fits (15 of its 17 "
    "places ruled out by the others as the rows stand): one of its "
    "options 1 to 2 holds"
)

_MILLER_OTA = (
    "Unproven: ground/right_end-vss_right (m1, vss) and "
    "strap.vss.ground-ground2/ground2 (m1, vss) lack a proven "
    "separation, as shapes of one net that the routing doesn't join "
    "on m1; add a spatial order between the relevant segments, "
    "junctions or placed objects, or change the explicit path. No "
    "detour was chosen. (2 more pairs lack one too)"
)

_STATEMENTS_LEFT_OUT = (
    "It passes `finish`, DRC and LVS, but with its `width` statement left out, "
    "which 2f puts into the graph and states on the layout, so that the "
    "lowering draws the wires as wide as it says and `finish` checks them in "
    "the drawn cell."
)

_CUTS_LEFT_OUT = (
    'It passes `finish`, DRC and LVS, but with its via\'s `cuts = "one"` left '
    "out, which 2f draws: the lowering chose the via's cuts as it would with "
    "none stated."
)

# What `finish` gives of the buck stage on gf180mcuD, whose rows lowered
# without its widths stand MP within 15 um of MN.
BUCK_LATCHUP = (
    "LayoutError: buck_stage_3da97a3f5304:\n"
    "  the diffusion on lx, vdd from (-37.135, 15.91) to (37.135, "
    "20.91) um, within 15 um of a marked NMOS's diffusion, is 4.21944"
    " um at its furthest point from the contacts of its n-well's "
    "nearest tap, where GF180MCU design manual, the I/O latch-up "
    "rules (IO.1 to IO.4) ask at most 2 um: draw its row between two "
    "tap rows of its n-well's taps, a tap on each side of its "
    "fingers, or its fingers narrower\n"
    "\n"
    "Rows:\n"
    "Native rows (top to bottom):\n"
    'tap("vdd", name="vdd_upper"): active y = 31.535 to 31.895 um\n'
    'row("MP", sd="down", butted=True, name="upper"): active y = '
    "25.22 to 30.22 um; furthest point (-29.6101, 27.388) um, tap "
    "distance 4.219 um, limit 20 um, held by tap rows mid and "
    "vdd_upper\n"
    'tap("vdd", name="mid", rail_width=2500): active y = 22.885 to '
    "23.245 um\n"
    'row("MP", sd="up", butted=True, name="lower"): active y = 15.91 '
    "to 20.91 um; furthest point (-29.6101, 18.742) um, tap distance "
    "4.219 um, limit 20 um, held by tap rows vdd_lower and mid\n"
    'tap("vdd", name="vdd_lower"): active y = 14.235 to 14.595 um\n'
    'tap("vdd", name="outer_top", ring="outer_top", '
    'around="ringtop"): active y = 11.945 to 13.945 um\n'
    'tap("vss", name="ringtop", rail_width=2500, contact_rows=4, '
    'ring="ringtop"): active y = 9.645 to 11.505 um\n'
    'row("MN", sd="up", butted=True, name="nrow"): active y = 4.42 to'
    " 8.42 um; furthest point (-23.4998, 6.39656) um, tap distance "
    "3.322 um, limit 20 um, held by tap rows ringbot and ringtop\n"
    'tap("vss", name="ringbot", contact_rows=2, ring="ringtop"): '
    "active y = 2.32 to 3.15 um\n"
    'tap("vdd", name="outer_bot", ring="outer_top", '
    'around="ringtop"): active y = 0 to 2 um\n'
    "gaps (nm): (835, 685, 685, 835, 280, 120, 685, 800, 320), stated"
    " as (auto, auto, auto, auto, auto, auto, auto, auto, auto)\n"
    "rail widths (nm): {'mid': 2500, 'ringtop': 2500}"
)

# What the lowering gives of the StrongARM on gf180mcuD.
STRONGARM_TRUNKS = (
    "Unproven: m1d_trunk/t_M1_d_M10_d_pair-t_M1_d_M10_d_latch (m3, "
    "M1.d) and m1d_land/t_M1_d_M10_d-t_M1_d_outn_outp_M10_d_pmos (m3,"
    " M1.d) lack a proven separation, as shapes of one net that the "
    "routing doesn't join on m3; add a spatial order between the "
    "relevant segments, junctions or placed objects, or change the "
    "explicit path. No detour was chosen. (9 more pairs lack one too)"
)

# By the variant's name and its PDK.
FAILURES: dict[tuple[str, str], Failure] = {
    ("buck_stage", "gf180mcuD"): Failure(
        "buck_stage",
        "finish",
        BUCK_LATCHUP,
        ("statements",),
        "With the written order stated (2d), it lowers, but its widths are "
        "left out, which 2f states: the lower row of MP stands 7.5 um from "
        "MN's marked diffusion, within the 15 um of IO.1 (b), so that "
        "IO.1 to IO.4 hold its diffusion within 2 um of its n-well's taps. "
        "The block's picture keeps the rows past 15 um apart by its wide "
        "wires, `lx_width` 8 um and `wire_width` 4 um on gf180mcuD, which "
        "the diagram's `width` statements state too.",
    ),
    ("buck_stage", "sky130A"): Failure(
        "buck_stage",
        None,
        "",
        ("statements",),
        "It passes `finish`, DRC and LVS, but with its three `width` "
        "statements left out, which 2f puts into the graph and states on "
        "the layout, so that the lowering draws the supplies' and lx's "
        "wires as wide as they say and `finish` checks them in the drawn "
        "cell.",
    ),
    ("current_dac", "gf180mcuD"): Failure(
        "current_dac",
        "lowering",
        _WIRE_LIMIT,
        ("statements",),
        _OPEN_LATER,
    ),
    ("current_dac", "sky130A"): Failure(
        "current_dac",
        "lowering",
        _WIRE_LIMIT,
        ("statements", "cuts"),
        _OPEN_LATER,
    ),
    ("folded_cascode", "gf180mcuD"): Failure(
        "folded_cascode",
        "lowering",
        _FOLDED_CASCODE,
        ("statements", "cuts"),
        "With the written order (2d) and the correspondences (2e) stated, its "
        "columns over the matched gates, x's and out's, the inputs' and "
        "vss's, can't all keep off M1 and M2's, M3 and M4's and M9 and M10's "
        "gates, as the lowering holds the groups' NO_UNRELATED_CONDUCTORS, "
        "where the diagram's `allow_unrelated_conductors` of each, left out "
        "until 2f states it, allows them. (Its `mirror_x` pairs the "
        "channels' steps, as its half turns do, since a step that it didn't "
        "pair took a free end's place against the written order.)",
    ),
    ("miller_ota", "gf180mcuD"): Failure(
        "miller_ota",
        "lowering",
        _MILLER_OTA,
        ("statements",),
        "With the written order (2d) and the correspondences (2e) stated, the "
        "solve lowers, but the proof finds vss's m1 at `ground`'s right end "
        "and the strap to `ground2`, one net's, unjoined. (Its `core.mirror_x` "
        "pairs the channel's steps, as its `half_turn` does, since a step "
        "that it didn't pair took a free end's place against the written "
        "order; and each contact's image is the one at its mirror place, so "
        '`load`\'s contacts of "x", whose pattern `M3 M4 | M3 M4` repeats '
        "rather than mirrors, pair with none.)",
    ),
    **{
        ("mirror_bank", pdk): Failure(
            "mirror_bank",
            None,
            "",
            ("statements",),
            "It passes `finish`, DRC and LVS, with the written order (2d) and "
            "the correspondences (2e) stated, each contact paired with the one "
            "at its mirror place, so that `r3`'s and `r2`'s contacts of "
            '"outa", which the rows place on opposite sides, pair with none; '
            "but with its `shield`, `spacing` and `least_spaces` left out, "
            "which 2f states: nothing holds ibias shielded and spaced from the "
            "outputs.",
        )
        for pdk in ("gf180mcuD", "sky130A")
    },
    **{
        (name, "gf180mcuD"): Failure(
            "strongarm",
            "lowering",
            STRONGARM_TRUNKS,
            ("statements",),
            "With the written order (2d) and the correspondences (2e) stated, "
            "the solve lowers, but the proof finds m1d_trunk's and "
            "m1d_land's m3, one net's, unjoined where the wire on "
            "t_M1_d_M10_d joins both: the contacts that they land among, "
            "pair's and pmos's, stand them at most 0.47 um apart, under m3's "
            "least space and width, so no order can keep them apart, and the "
            "lowering doesn't take them as one conductor there (an order "
            "between their runs, which the text binds at that line alone, "
            "was contradictory). The four-track variant, its steps paired by "
            "its own `mirror_x`, fails so too.",
        )
        for name in ("strongarm", "strongarm_four_tracks")
    },
    **{
        (name, "sky130A"): Failure(
            "strongarm",
            None,
            "",
            ("statements",),
            "It passes `finish`, DRC and LVS, with the written order (2d) and "
            "the correspondences (2e) stated, but with its `single_cuts`, "
            "`abut` and `pins_at` left out, which 2f states.",
        )
        for name in ("strongarm", "strongarm_four_tracks")
    },
    **{
        (name, "gf180mcuD"): Failure(
            "voltage_divider", None, "", ("statements",), _STATEMENTS_LEFT_OUT
        )
        for name in (
            "voltage_divider",
            "voltage_divider_authored",
            "voltage_divider_units2_2",
            "voltage_divider_units2_2_authored",
        )
    },
    **{
        (name, "sky130A"): Failure(
            "voltage_divider", None, "", ("cuts",), _CUTS_LEFT_OUT
        )
        for name in ("voltage_divider", "voltage_divider_authored")
    },
}
