"""The variants that the stick diagrams' harness (stick_layouts.py) draws
and that don't pass whole, each with the stage where it fails, what it
fails with there, what its graph was lowered without, and why
(proposals/stick_blocks.md, "The harness"). stick_layouts_check_test holds
each variant to it, strict both ways, so that a regression within a
failing variant shows; 2d to 2f empty it, each removing its kind of what
the harness leaves out (stick_layouts.LEFT_OUT) from what the entries
were lowered without."""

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
    what steps 2d to 2f draw that its diagram holds, which the expansion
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

_OPEN = (
    "The lowering completes every order that the diagram leaves open "
    '(proposals/lowering.md, "The orders\' completion"), which the written '
    "order narrows once 2d states it, and the correspondences once 2e states "
    "them; without either, its solve runs out of its work limit, where the "
    "block's picture, which binds more, lowers. If 2d and 2e don't bring it "
    "within the limit, the diagram states the orders that it needs "
    '(stick_blocks.md, "Open questions", "A diagram that the solve can\'t '
    'lower within its work limit").'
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

# By the variant's name and its PDK.
FAILURES: dict[tuple[str, str], Failure] = {
    **{
        ("buck_stage", pdk): Failure(
            "buck_stage",
            "lowering",
            "OutOfBudget: the metric solve exceeded its budget of 110 of "
            "CP-SAT's deterministic units",
            ("statements",),
            "The lowering completes every order that the diagram leaves open, "
            "which the written order narrows once 2d states it; its diagram "
            "holds no symmetry statement. Without the orders, the solve runs "
            "out of its budget, where the block's picture lowers. If 2d "
            "doesn't bring it within the budget, the diagram states the "
            'orders that it needs (stick_blocks.md, "Open questions", "A '
            "diagram that the solve can't lower within its work limit\").",
        )
        for pdk in ("gf180mcuD", "sky130A")
    },
    ("current_dac", "gf180mcuD"): Failure(
        "current_dac",
        "lowering",
        _WORK_LIMIT,
        ("symmetry", "statements"),
        _OPEN,
    ),
    ("current_dac", "sky130A"): Failure(
        "current_dac",
        "lowering",
        _WORK_LIMIT,
        ("symmetry", "statements", "cuts"),
        _OPEN,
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
            "lowering",
            _WORK_LIMIT,
            ("symmetry", "statements"),
            _OPEN,
        )
        for pdk in ("gf180mcuD", "sky130A")
    },
    **{
        ("strongarm", pdk): Failure(
            "strongarm",
            "lowering",
            _WORK_LIMIT,
            ("symmetry", "statements"),
            _OPEN,
        )
        for pdk in ("gf180mcuD", "sky130A")
    },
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
