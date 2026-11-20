"""The variants that the stick diagrams' harness (stick_layouts.py) draws
and that fail, each with the stage where it fails, what it fails with
there, and why (proposals/stick_blocks.md, "The harness").
stick_layouts_check_test holds each variant to it, strict both ways, so
that a regression within a failing variant shows."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class Failure:
    """A variant of `block` that fails at `stage` (stick_layouts.STAGES)
    with `fails_with`: the expansion's diagnostics or the error's text as
    the harness gives them (`stick_layouts.Outcome.failure`), DRC's
    violations by rule with their counts, or LVS's mismatches; `why` says
    why it fails."""

    block: str
    stage: str
    fails_with: str
    why: str


# Why the power switch's variants fail: its picture's layout draws a tap
# beside its picture that its diagram can't say.
_NO_SUBSTRATE_TAP = (
    "The diagram draws no substrate tap, so `vss`, a port that no "
    'device\'s pin is on (`ground("vss", no_connect = True)`), has no '
    "pin: the picture's layout draws a substrate tap left of the rows "
    "after its routing (`layout.substrate_tap`), as `vss`'s pin, which a "
    "diagram can't say. A rail of `vss` is refused by the rows' placement, "
    "as `vss` is the bulk of no transistor in the rows, and a ring of "
    "`vss`'s taps, which may be on no transistor's bulk, needs a ring of "
    "`vdd`'s inside it, 638.5 against 481 um^2 on gf180mcuD "
    "(proposals/stick_blocks.md, Decided, 7: a block that needs direct "
    "drawing beside its diagram stays on its Python until Stick can say "
    "it)."
)

# By the variant's name and its PDK. Every one of !481's seven diagrams'
# variants passes `finish`, DRC and LVS since a frame's tracks keep their
# written order strictly (decisions/authored_routing.md, "A diagram's orders
# narrow the lowering's choices and never keep a layout legal, ..."), and
# step 2 is done (proposals/stick_blocks.md). A variant that fails is listed
# here, with its reason, until its fix lands.
FAILURES: dict[tuple[str, str], Failure] = {
    ("power_switch", "gf180mcuD"): Failure(
        "power_switch",
        "finish",
        (
            "LayoutError: power_switch_10f705a8c8af:\n"
            "  port vss has no pin\n"
            "\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            'tap("vdd", name="vdd_upper"): active y = 18.12 to 18.48 um\n'
            'row("MP", sd="down", name="upper"): active y = 11.805 to 16.805 um; furthest point (-10.175, 13.7679) um, tap distance 4.427 um, limit 20 um, held by tap rows mid and vdd_upper\n'
            'tap("vdd", name="mid", rail_width=1500): active y = 9.06 to 9.42 um\n'
            'row("MP", sd="up", name="lower"): active y = 1.675 to 6.675 um; furthest point (-10.175, 4.71211) um, tap distance 4.427 um, limit 20 um, held by tap rows vdd_lower and mid\n'
            'tap("vdd", name="vdd_lower"): active y = 0 to 0.36 um\n'
            "gaps (nm): (835, 1595, 1595, 835), stated as (auto, auto, auto, auto)\n"
            "rail widths (nm): {'mid': 1500}"
        ),
        _NO_SUBSTRATE_TAP,
    ),
    ("power_switch", "sky130A"): Failure(
        "power_switch",
        "finish",
        (
            "LayoutError: power_switch_ad235529d328:\n"
            "  port vss has no pin\n"
            "\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            'tap("vdd", name="vdd_upper"): active y = 16.88 to 17.05 um\n'
            'row("MP", sd="down", name="upper"): active y = 11.08 to 16.08 um; furthest point (-13.9216, 12.745) um, tap distance 4.146 um, limit 6 um, held by tap rows mid and vdd_upper\n'
            'tap("vdd", name="mid", rail_width=1500): active y = 8.44 to 8.61 um\n'
            'row("MP", sd="up", name="lower"): active y = 0.97 to 5.97 um; furthest point (-13.9216, 4.30496) um, tap distance 4.146 um, limit 6 um, held by tap rows vdd_lower and mid\n'
            'tap("vdd", name="vdd_lower"): active y = 0 to 0.17 um\n'
            "gaps (nm): (270, 1675, 1675, 270), stated as (auto, auto, auto, auto)\n"
            "rail widths (nm): {'mid': 1500}"
        ),
        _NO_SUBSTRATE_TAP,
    ),
}
