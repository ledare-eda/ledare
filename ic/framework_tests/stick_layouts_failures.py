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

# The contradictions that 2e's correspondences bring, as the diagrams state
# them and stick_format.md's "Symmetry" resolves them.
_FOLDED_CASCODE = (
    "ConstraintError: contradictory geometry constraints: these 5 "
    "can't all hold, as they add up to 0 >= 1.18 um:\n"
    "  inp_step/t_inp_inn-ic3: up alignment: inp_step@ic3.x = "
    "inp_step@t_inp_inn.x\n"
    "  order completed: ic3.inn/inn_pin-right left of "
    "inp_step/t_inp_inn-ic3: ic3.inn/inn_pin-right left of "
    "inp_step/t_inp_inn-ic3 on m2, 0.31 um apart on m2 by Ledare's "
    "relaxed space, which least_spaces(...) would let stand at the "
    "least: inp_step@t_inp_inn.x >= ic3.inn.right.x + 0.59 um\n"
    "  order completed: inp_step/t_inp_inn-ic3 left of "
    "t_inp_inn.inn/left-inn_right: inp_step/t_inp_inn-ic3 left of "
    "t_inp_inn.inn/left-inn_right on m2, 0.31 um apart on m2 by "
    "Ledare's relaxed space, which least_spaces(...) would let stand "
    "at the least: t_inp_inn.inn.left.x >= inp_step@t_inp_inn.x + "
    "0.59 um\n"
    '  mirror_x(nets = {"f1": "f2", "p1": "p2", "inp": "inn", "x": '
    '"out"}, columns = {bnc_left: bnc_right, bp_left: bp_right, '
    "bpc_left: bpc_right, f2_left: f1_right, f1_left: f2_right, "
    "inp_left: inn_right, p1_left: p2_right, tail_left: tail_right, "
    "p2_left: p1_right, inn_pin: inp_pin, vss_left: vss_right, x: "
    "out, vdd_left: vdd_right, ibias_left: ibias_right}): mirror_x "
    "inp_step@t_inp_inn, t_inp_inn.inn.left about mirror.p1.sd.1, "
    "mirror.p2.sd.8 (x): inp_step@t_inp_inn.x + t_inp_inn.inn.left.x "
    "= 0 um\n"
    '  mirror_x(nets = {"f1": "f2", "p1": "p2", "inp": "inn", "x": '
    '"out"}, columns = {bnc_left: bnc_right, bp_left: bp_right, '
    "bpc_left: bpc_right, f2_left: f1_right, f1_left: f2_right, "
    "inp_left: inn_right, p1_left: p2_right, tail_left: tail_right, "
    "p2_left: p1_right, inn_pin: inp_pin, vss_left: vss_right, x: "
    "out, vdd_left: vdd_right, ibias_left: ibias_right}): mirror_x "
    "inp_step@ic3, ic3.inn.right about mirror.p1.sd.1, "
    "mirror.p2.sd.8 (x): inp_step@ic3.x + ic3.inn.right.x = 0 um"
)

_MILLER_OTA = (
    "ConstraintError: contradictory geometry constraints, whatever "
    "the gaps between the rows and the frames, every row's order and "
    "x within its frame kept: these 6 can't all hold, as they add up "
    "to 0 >= 1.18 um:\n"
    "  order completed: t_inp_inn_2.inp/inp_left-right left of "
    "inn_step/t0-t_inp_inn_2: t_inp_inn_2.inp/inp_left-right left of "
    "inn_step/t0-t_inp_inn_2 on m2, 0.31 um apart on m2 by Ledare's "
    "relaxed space, which least_spaces(...) would let stand at the "
    "least: inn_step@t0.x >= t_inp_inn_2.inp.right.x + 0.59 um\n"
    '  core.mirror_x(nets = {"inn": "inp"}, columns = {vss_left: '
    "vss_right, vdd_left: vdd_right, inn_left: inp_right, inp_left: "
    "inn_right, tail_left: tail_right, ibias: ibias}): mirror_x "
    "inn_step@t0, t0.inp.left about tail.ibias.sd.1, tail.ibias.sd.1 "
    "(x): inn_step@t0.x + t0.inp.left.x = 0 um\n"
    '  core.half_turn(nets = {"inn": "inp"}, columns = {inn_left: '
    "inp_right, inp_left: inn_right, inn_step: inp_step, ibias: "
    "ibias}, within = [t3, t0]): half_turn t3.inn.right, t0.inp.left "
    "about tail.ibias.sd.1, tail.ibias.sd.1 (x): t3.inn.right.x + "
    "t0.inp.left.x = 0 um\n"
    "  order completed: t3.inn/inn_left-right left of "
    "inp_step/t_inp_inn-t3: t3.inn/inn_left-right left of "
    "inp_step/t_inp_inn-t3 on m2, 0.31 um apart on m2 by Ledare's "
    "relaxed space, which least_spaces(...) would let stand at the "
    "least: inp_step@t_inp_inn.x >= t3.inn.right.x + 0.59 um\n"
    '  core.mirror_x(nets = {"inn": "inp"}, columns = {vss_left: '
    "vss_right, vdd_left: vdd_right, inn_left: inp_right, inp_left: "
    "inn_right, tail_left: tail_right, ibias: ibias}): mirror_x "
    "inp_step@t_inp_inn, t_inp_inn.inn.left about tail.ibias.sd.1, "
    "tail.ibias.sd.1 (x): inp_step@t_inp_inn.x + "
    "t_inp_inn.inn.left.x = 0 um\n"
    '  core.half_turn(nets = {"inn": "inp"}, columns = {inn_left: '
    "inp_right, inp_left: inn_right, inn_step: inp_step, ibias: "
    "ibias}, within = [t3, t0]): half_turn t_inp_inn.inn.left, "
    "t_inp_inn_2.inp.right about tail.ibias.sd.1, tail.ibias.sd.1 "
    "(x): t_inp_inn.inn.left.x + t_inp_inn_2.inp.right.x = 0 um"
)

_MIRROR_BANK = (
    "ConstraintError: contradictory geometry constraints: these 5 "
    "can't all hold, as they add up to 0 >= 34.08 um:\n"
    "  r2.outa.sd.2: native m1 pin window lower x: r2.outa.sd.2.x >= "
    "17.04 um\n"
    "  t_outb_outa_r2.outa/r2.outa.sd.2.escape: up alignment: "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via.x = r2.outa.sd.2.x\n"
    "  mirror_y(): mirror_y t_outa_outb_r3.outa/r3.outa.sd.2.via, "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via alike in x: "
    "t_outa_outb_r3.outa/r3.outa.sd.2.via.x = "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via.x\n"
    "  t_outa_outb_r3.outa/r3.outa.sd.2.escape: down alignment: "
    "r3.outa.sd.2.x = t_outa_outb_r3.outa/r3.outa.sd.2.via.x\n"
    "  r3.outa.sd.2: native m1 pin window upper x: r3.outa.sd.2.x <= "
    "-17.04 um"
)

_MIRROR_BANK_SKY130A = (
    "ConstraintError: contradictory geometry constraints: these 5 "
    "can't all hold, as they add up to 0 >= 33.12 um:\n"
    "  r2.outa.sd.2: native m1 pin window lower x: r2.outa.sd.2.x >= "
    "16.56 um\n"
    "  t_outb_outa_r2.outa/r2.outa.sd.2.escape: up alignment: "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via.x = r2.outa.sd.2.x\n"
    "  mirror_y(): mirror_y t_outa_outb_r3.outa/r3.outa.sd.2.via, "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via alike in x: "
    "t_outa_outb_r3.outa/r3.outa.sd.2.via.x = "
    "t_outb_outa_r2.outa/r2.outa.sd.2.via.x\n"
    "  t_outa_outb_r3.outa/r3.outa.sd.2.escape: down alignment: "
    "r3.outa.sd.2.x = t_outa_outb_r3.outa/r3.outa.sd.2.via.x\n"
    "  r3.outa.sd.2: native m1 pin window upper x: r3.outa.sd.2.x <= "
    "-16.56 um"
)

_MIRROR_BANK_CASE = (
    "`mirror_y()` makes `r3`'s contacts of \"outa\" the image of `r2`'s, "
    "but the rows place M1, whose drains they are, left of the axis in `r3` "
    "(`M1 M1 M0 | M0 M2 M2`) and right of it in `r2` (`M2 M2 M0 | M0 M1 "
    "M1`), where `mirror_y` keeps x."
)

_SET_ELSEWHERE = (
    "Its symmetry statement makes a set of contacts the image of a set that "
    'the rows place elsewhere, as stick_format.md\'s "Symmetry" takes a '
    "set's image by its row or half and its net, whatever its pattern: "
    "{case} The correspondence holds the two at mirror places, which the "
    "contacts can't stand at, and the lowering refuses it. The diagram needs "
    "a statement that doesn't pair them, or the format a set's image by where "
    "its pattern places its devices, which an MR after 2e decides."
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
        "Its `mirror_x` doesn't pair the step columns `inp_step` and "
        "`inn_step`, which its `half_turn` of the input channel pairs, so "
        "each step's join is the image of a free end, which the format puts "
        "at the column's mirror place, against the order that `ic3` and "
        "`t_inp_inn` write between the step and the other net's wire. The "
        "diagram needs its `mirror_x` to pair the steps, as the StrongARM's "
        "four-track variant's does. (With 2e on 2c alone, its lowering ran "
        "30 minutes in the single-cut pass's discovery; with 2d's orders it "
        "finishes.)",
    ),
    ("miller_ota", "gf180mcuD"): Failure(
        "miller_ota",
        "lowering",
        _MILLER_OTA,
        ("statements",),
        _SET_ELSEWHERE.format(
            case='`t_x_load` takes the whole of `load`\'s contacts of "x", '
            "which `mirror_x` makes their own image, reversed, but `load`'s "
            "pattern, `M3 M4 | M3 M4`, repeats its left half rather than "
            'mirroring it, so its contacts of "x" don\'t stand about the '
            "axis."
        ),
    ),
    ("mirror_bank", "gf180mcuD"): Failure(
        "mirror_bank",
        "lowering",
        _MIRROR_BANK,
        ("statements",),
        _SET_ELSEWHERE.format(case=_MIRROR_BANK_CASE),
    ),
    ("mirror_bank", "sky130A"): Failure(
        "mirror_bank",
        "lowering",
        _MIRROR_BANK_SKY130A,
        ("statements",),
        _SET_ELSEWHERE.format(case=_MIRROR_BANK_CASE),
    ),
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
