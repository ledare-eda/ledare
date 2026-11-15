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
    "With every statement stated, its `clear`, its `width` and its via's "
    "`cuts` among them, the solve of the fewest single cuts lowers, and the "
    "solve of the wire length after it runs out of the work limit, as without "
    "them: a limit of the lowering's, which completes more orders than it can "
    'within it (stick_blocks.md, "Open questions", "A diagram that the '
    "solve can't lower within its work limit\")."
)

_MILLER_OTA = (
    "Unproven: strap.vss.ground-ground2/ground2 (m1, vss) and "
    "ground/right_end-vss_right (m1, vss) lack a proven separation, as shapes "
    "of one net that the routing doesn't join on m1; add a spatial order "
    "between the relevant segments, junctions or placed objects, or change "
    "the explicit path. No detour was chosen. (2 more pairs lack one too)"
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
        "With its `allow_unrelated_conductors` stated, the columns over the "
        "matched gates no longer contradict the groups' NO_UNRELATED_CONDUCTORS, "
        "as they did without it, but the metric solve, with the places over the "
        "gates open to them, runs past its budget: a limit of the lowering's.",
    ),
    ("miller_ota", "gf180mcuD"): Failure(
        "miller_ota",
        "lowering",
        _MILLER_OTA,
        "With every statement stated, the proof finds vss's m1 unjoined where "
        "`ground`'s metal, taken on beyond its right end to `vss_right`, meets "
        "`ground2`'s rail in the frame beside it, which the strap between them "
        "stands level with it. Nothing written binds the two, of one net in two "
        'frames, and stick_format.md\'s "What the order binds" leaves such a '
        "pair to the lowering, which keeps apart what the rules require and "
        "orders what nothing binds; it orders neither way here: a limit of the "
        "lowering's completion, not of the diagram.",
    ),
}
