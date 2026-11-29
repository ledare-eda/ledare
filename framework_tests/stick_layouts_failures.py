# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The variants that the stick diagrams' harness (stick_layouts.py) draws
and that fail, each with the stage where it fails, what it fails with
there, and why (proposals/done/stick_blocks.md, "The harness").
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


# By the variant's name and its PDK. Empty since a frame's tracks keep their
# written order strictly (decisions/routing.md, "A diagram's orders
# narrow the lowering's choices and never keep a layout legal, ..."): every
# variant passes `finish`, DRC and LVS, and step 2 is done
# (proposals/done/stick_blocks.md). A variant that fails again is listed here,
# with its reason, until its fix lands.
FAILURES: dict[tuple[str, str], Failure] = {}
