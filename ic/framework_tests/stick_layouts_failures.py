"""The variants that the stick diagrams' harness (stick_layouts.py) draws
and that don't pass whole, each with the stage where it fails, what it
fails with there, what its graph was lowered without, and why
(proposals/stick_blocks.md, "The harness"). stick_layouts_check_test holds
each variant to it, strict both ways, so that a regression within a
failing variant shows; 2d to 2f empty it, 2e and 2f each removing its
kind of what the harness leaves out (stick_layouts.LEFT_OUT) from what the
entries were lowered without, as 2d removed the orders."""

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
    what steps 2e and 2f draw that its diagram holds, which the expansion
    left out (stick_layouts.LEFT_OUT); `why` says why it fails, or what
    passing so leaves unproven."""

    block: str
    stage: str | None
    fails_with: str
    lowered_without: tuple[str, ...]
    why: str


# The solve's work limit, which the lowering reaches where it completes
# more orders than it can within it.
_WORK_LIMIT = (
    "WorkLimit: the metric solve of the fewest single cuts reached its work "
    "limit, 10 of CP-SAT's deterministic units: it proves nothing of the "
    "layouts that the routing states; state some of the lowering's open choices"
)

# The same limit, reached in the solve of the wire length, after the
# fewest single cuts'.
_WIRE_LIMIT = (
    "WorkLimit: the metric solve of the wire length reached its work limit, "
    "10 of CP-SAT's deterministic units: it proves nothing of the layouts that "
    "the routing states; state some of the lowering's open choices"
)

_OPEN = (
    "The lowering completes every order that the diagram leaves open "
    '(proposals/lowering.md, "The orders\' completion"), which the written '
    "order narrows, as 2d states it, and the correspondences once 2e states "
    "them; with the written order alone, its solve still runs out of its "
    "work limit, where the block's picture, which binds more, lowers. If 2e "
    "doesn't bring it within the limit, the diagram states the orders that it "
    'needs (stick_blocks.md, "Open questions", "A diagram that the solve '
    "can't lower within its work limit\")."
)

_OPEN_LATER = (
    "With the written order stated (2d), the solve of the fewest single cuts "
    "lowers, and the solve of the wire length after it runs out of the work "
    "limit; the correspondences, which 2e states, narrow it further. If they "
    "don't bring it within the limit, the diagram states the orders that it "
    'needs (stick_blocks.md, "Open questions", "A diagram that the solve '
    "can't lower within its work limit\")."
)


def _free_end(junction: str) -> str:
    return (
        f"LayoutError: {junction}: a reaching junction needs a counterpart in "
        "a correspondence, which holds it"
    )


_FREE_END = (
    "Its diagram has a free end, `end()`, which lowers only where a "
    'correspondence holds it, which 2e states (stick_blocks.md, "Contacts").'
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
        ("symmetry", "statements"),
        _OPEN_LATER,
    ),
    ("current_dac", "sky130A"): Failure(
        "current_dac",
        "lowering",
        _WIRE_LIMIT,
        ("symmetry", "statements", "cuts"),
        _OPEN_LATER,
    ),
    ("folded_cascode", "gf180mcuD"): Failure(
        "folded_cascode",
        "lowering",
        _free_end("pc3.p2.right"),
        ("symmetry", "statements", "cuts"),
        _FREE_END,
    ),
    ("miller_ota", "gf180mcuD"): Failure(
        "miller_ota",
        "lowering",
        _free_end("t3.inn.right"),
        ("symmetry", "statements"),
        _FREE_END,
    ),
    **{
        ("mirror_bank", pdk): Failure(
            "mirror_bank",
            None,
            "",
            ("symmetry", "statements"),
            "It passes `finish`, DRC and LVS, with the written order stated "
            "(2d), but with its symmetry statements left out, which 2e "
            "states, and its `shield`, `spacing` and `least_spaces`, which "
            "2f states: nothing holds its matched halves as images of each "
            "other, nor ibias shielded and spaced from the outputs.",
        )
        for pdk in ("gf180mcuD", "sky130A")
    },
    ("strongarm", "gf180mcuD"): Failure(
        "strongarm",
        "lowering",
        STRONGARM_TRUNKS,
        ("symmetry", "statements"),
        "With the written order stated (2d), the solve lowers, but the proof "
        "finds m1d_trunk's and m1d_land's m3, one net's, unjoined where the "
        "wire on t_M1_d_M10_d joins both: the contacts that they land among, "
        "pair's and pmos's, stand them at most 0.47 um apart, under m3's "
        "least space and width, so no order can keep them apart, and the "
        "lowering doesn't take them as one conductor there (an order between "
        "their runs, which the text binds at that line alone, was "
        "contradictory).",
    ),
    ("strongarm", "sky130A"): Failure(
        "strongarm",
        "lowering",
        _WORK_LIMIT,
        ("symmetry", "statements"),
        _OPEN,
    ),
    **{
        ("strongarm_four_tracks", pdk): Failure(
            "strongarm",
            "lowering",
            _free_end("high.outp.right"),
            ("symmetry", "statements"),
            _FREE_END,
        )
        for pdk in ("gf180mcuD", "sky130A")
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
