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


# The solve's work limit, which the lowering reaches in the solve of the
# wire length, after the fewest single cuts'.
_WIRE_LIMIT = (
    "WorkLimit: the metric solve of the wire length reached its work limit, "
    "10 of CP-SAT's deterministic units: it proves nothing of the layouts that "
    "the routing states; state some of the lowering's open choices"
)

_CURRENT_DAC = (
    "Pairs of its tracks that the written order doesn't bind yet are left "
    "open: today's rule binds two tracks wherever their wires pass each other "
    "on one layer, but `resolve`'s `bound` (`Bound::Tracks`) takes only wires "
    "with columns at both ends, and the expansion doesn't judge the "
    "contact-ended ones on the placed rows, so the solve of the wire length "
    "stops at its work limit. With every pair of tracks bound and the tracks' "
    "orders against the straps on their bands' lines, a scratch probe lowered "
    "and finished it on both PDKs: the track rule's MR, to come. The straps' "
    "landings at their rails' ends, which wait for the IR's relation, would "
    "narrow its choices further, but aren't what it needs."
)

# By the variant's name and its PDK.
FAILURES: dict[tuple[str, str], Failure] = {
    ("current_dac", "gf180mcuD"): Failure(
        "current_dac", "lowering", _WIRE_LIMIT, _CURRENT_DAC
    ),
    ("current_dac", "sky130A"): Failure(
        "current_dac", "lowering", _WIRE_LIMIT, _CURRENT_DAC
    ),
    ("folded_cascode", "gf180mcuD"): Failure(
        "folded_cascode",
        "lowering",
        "OutOfBudget: the metric solve exceeded its budget of 110 of CP-SAT's "
        "deterministic units",
        "Its tracks leave 1,634 order choices open, most of them pairs of "
        "tracks whose wires don't pass each other, which today's rule leaves "
        "to the lowering, and the separation proof's minimizations spend the "
        "metric solve's budget. It lowers where the tracks keep the order of "
        "`rows`, as a scratch probe bound them: a change to Stick's "
        "conventions, which waits on the user's decision.",
    ),
}
