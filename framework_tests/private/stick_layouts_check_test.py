# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Each of a block's declared variants on a PDK drawn once from its stick
diagram by the harness (stick_layouts.py; proposals/done/stick_blocks.md, "The
harness"), through the placement, the expansion, the lowering and
`finish`, its cell checked by DRC and LVS, and the cells that it lowered
held to a golden:

- **The list.** Each variant passes, or fails at the stage and with
  exactly what the failure list pins (stick_layouts_failures.py). The test
  is strict both ways: a
  listed variant that passes, fails at another stage or with anything
  else, and an entry of the block on the PDK for a variant that the test
  doesn't draw, fail it.
- **The decided point.** Each variant whose lowering's decide pass solved
  draws each node at that pass's point (`points_unlike`,
  docs/proposals/done/lowering_objective.md, "The invariant"), with no list of
  exceptions, whether or not its rows' gaps derive: the buck stage's and
  the voltage divider's among them, which derived_gaps_test doesn't draw.
- **The golden.** Each variant that the drawing program draws, its cell
  finished, is an entry, `<variant> <pdk>`, of the test's golden file
  (golden/stick_<block>_<pdk>_layouts.txtpb), the Drawing that the program
  wrote of it, as the size variants' goldens pin the picture layouts, so
  that a change that moves its cell shows in review; the fingers of each
  cell are held to the schematic's, as block_golden holds them; and the
  entries and the cells whose fingers aren't are handed to
  golden/block_golden.rs, which compares them with the golden file or writes
  it (block_golden.py's `handed_over`). A variant that the program
  refuses, at the lowering or at `finish`, has no cell, as the program
  writes none of a refused layout, and the list pins it.

With `--update`, run by `bazel run`, the test draws each variant and
writes its golden file, and checks neither the list nor DRC nor LVS;
`bazel run //ledare/layout:golden_update` finds it by its tag,
`layout_golden`, as it finds the others.

**A change that is meant to change what a variant draws:**

1. Run the block's check tests, `bazel test
   //framework_tests/private:stick_<block>_check_test_<pdk>`. Each variant that
   differs from the list is printed with its stage and what it fails with,
   and how to change its entry.
2. Edit the variant's entry in stick_layouts_failures.py by hand to what
   the test printed, with why, add one, or remove it where the variant
   passes.
3. Write the golden files, `bazel run //ledare/layout:golden_update --
   //framework_tests/...`, which writes these and the expansions'
   (stick_expansions_golden_test.py), or one test's with `bazel run
   //framework_tests/private:stick_<block>_check_test_<pdk> -- --update`.

Its arguments are block_golden.py's `parser`'s (`--golden`, `--source`,
`--target`, `--update`, `--dump`); `--stick_expand`, `--pdk-descriptors`, `--draw`,
`--magic` and `--netgen`, the programs and what they read; `--diagram=` the block's
diagram (`stick_layouts.Diagram`) and `--variant=` each variant
(`stick_layouts.Variant`), by their rlocation paths, the block's and the
PDK's. It isn't sharded, as its golden holds only the variants that
lower; its log gives each variant's time at each stage."""

from __future__ import annotations

import os
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

from python.runfiles import runfiles

from framework_tests.private import stick_layouts
from framework_tests.private.stick_layouts_failures import FAILURES
from ledare.layout import block_golden, fingers
from ledare.layout.routing.derived_gaps import points_unlike
from ledare.layout.routing.lowering.results import Drawn
from ledare.pdk import testing as pdk_testing

# What the test says where a variant differs from the list, which a change
# that is meant to change it edits by hand.
_UNLISTED = (
    "the list doesn't name it, but it fails: add its entry to "
    "stick_layouts_failures.py, with why"
)
_LISTED = (
    "where the change is meant, edit its entry in stick_layouts_failures.py "
    "to what it draws, with why, or remove it where it passes"
)


def _runfile(rlocation: str) -> str:
    files = runfiles.Create()
    assert files is not None
    found = files.Rlocation(rlocation)
    assert found is not None, rlocation
    return found


def _said(found: tuple[str | None, str]) -> str:
    stage, failure = found
    return f"  stage: {stage!r}\n  fails_with: {failure!r}\n"


def listed(outcome: stick_layouts.Outcome) -> str:
    """What is wrong of `outcome` against the list, "" for nothing."""
    variant = outcome.variant
    entry = FAILURES.get(variant.key)
    found = (outcome.stage, outcome.failure)
    if entry is None:
        if outcome.stage is None:
            return ""
        return f"{variant.label}: {_UNLISTED}. It draws:\n{_said(found)}"
    pinned = (entry.stage, entry.fails_with)
    if found == pinned:
        return ""
    return (
        f"{variant.label}: {_LISTED}. It draws:\n{_said(found)}"
        f"where the list pins:\n{_said(pinned)}"
    )


def decided(variant: stick_layouts.Variant, drawn: Drawn) -> str:
    """What is wrong of `drawn`, what `variant` lowered, against its decide
    pass's point, "" for nothing: each node drawn elsewhere than that pass
    put it, where it solved (`points_unlike`)."""
    unlike = points_unlike([drawn])
    if not unlike:
        return ""
    return (
        f"{variant.label}: nodes drawn elsewhere than at its decide pass's "
        f"point, each by where it drew and where the pass put it: {unlike}\n"
    )


def stale(variants: Sequence[stick_layouts.Variant]) -> str:
    """The list's entries of the variants' block on their PDK that name no
    variant of them, "" for none."""
    drawn = {v.key for v in variants}
    blocks = {v.block for v in variants}
    pdks = {v.pdk for v in variants}
    found = sorted(
        key
        for key, entry in FAILURES.items()
        if entry.block in blocks and key[1] in pdks and key not in drawn
    )
    if not found:
        return ""
    return f"entries of variants that the test doesn't draw: {found}\n"


def main(argv: Sequence[str]) -> int:
    parser = block_golden.parser()
    for flag in (
        "--stick_expand",
        "--pdk-descriptors",
        "--draw",
        "--magic",
        "--netgen",
    ):
        parser.add_argument(flag, required=True)
    parser.add_argument("--diagram", required=True)
    parser.add_argument("--variant", action="append", default=[])
    args = parser.parse_args(argv)
    programs = stick_layouts.Programs(
        _runfile(args.stick_expand), _runfile(args.pdk_descriptors), _runfile(args.draw)
    )
    diagram = stick_layouts.Diagram.parse(args.diagram).located(_runfile)
    variants = [
        stick_layouts.Variant.parse(given).located(_runfile) for given in args.variant
    ]
    outputs = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    wrong: list[str] = [] if args.update else [stale(variants)]
    entries: list[block_golden.Entry] = []
    unrecognised: list[str] = []
    outcomes: list[stick_layouts.Outcome] = []
    for variant in variants:
        outcome = stick_layouts.draw(variant, diagram, programs)
        outcomes.append(outcome)
        if outcome.lowered is not None and not args.update:
            wrong.append(decided(variant, outcome.lowered))
        layout = outcome.layout
        if outcome.drawn and layout is not None:
            name = f"{variant.name} {variant.pdk}"
            if outcome.stage is None:
                try:
                    fingers.fingers(
                        layout.cell,
                        layout.schematic.package,
                        pdk_testing.load(variant.pdk).descriptor.layout,
                    )
                except fingers.FingerError as error:
                    unrecognised.append(f"{name}: {error}")
            entries.append(block_golden.drawn(name, layout.drawing))
        if args.update:
            continue
        if outcome.stage is None:
            outcome = stick_layouts.check(
                outcome,
                outputs / f"{variant.name}_{variant.pdk}",
                Path(_runfile(args.magic)),
                Path(_runfile(args.netgen)),
            )
        wrong.append(listed(outcome))
    print(stick_layouts.stage_times(outcomes), end="")
    status = block_golden.handed_over(args, entries, unrecognised)
    said = "".join(wrong)
    if said:
        print(f"The variants against the list (stick_layouts_failures.py):\n{said}")
        return 1
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
