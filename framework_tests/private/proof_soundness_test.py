# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The separation proof's soundness on the blocks' layouts drawn from a stick
diagram or procedural script (decisions/routing.md, "The separation proof holds
whatever the solve prefers, ..."): every layout that a block's layout
(ledare/layout/references.py) draws under the order completion's rule, from the
block's parameters on each PDK and, given changes, from each size variant that
they make of them, draws and finishes with the solve's preferences perturbed.
It compares nothing with a golden file: the perturbation moves layouts, which
may draw otherwise, but none that the proof accepts may fail `finish`. A layout
that the perturbation fails is drawn again under the rule, and fails the test
where that draws.

It asks more than the proof's soundness: that the perturbed layout draws at
all, its passes neither lacking a separation (`Unproven`) nor finding no
solution, as well as that `finish` accepts it. Its message tells the two apart:
`finish`'s refusal is a hole in the proof, the fills or the completion, which
let the solve reach what doesn't finish; the passes' refusal is a layout that
draws only by today's preferences. And as `finish` reads no width, the test
holds the metal that each lowering draws to its layer's least width, along x
and y, as the union of its net's metal on the layer holds it
(`connectivity.narrow`); and as it reads no array of cuts, the cuts that each
lowering draws to the PDK's arrays' space, where the decks would read them,
with those drawn before it, in an array that those alone don't make so (the
test-only Rust array reader); and as it reads no space between two nets' metal,
to the space at which the layout draws two nets' metal apart from another
net's, the least, the wide metal's and the relaxed space where no
`allow_min_space` statement covers the two (`connectivity.unspaced`): a perturbed
layout with narrower or nearer metal or such cuts fails the test whatever
today's rule draws.

    proof_soundness_test --layout=<stick:... or script:...>
                         --parameters-file=<pdk>=<rlocation> ...
                         [--changes=<change> ...] [@<rlocation>]

The arguments are a size-variant golden test's (`layout_golden_test`'s
`<name>_arguments`, whose golden file, source and target it doesn't read), or
the same flags given in the BUILD file for a block whose size variants no
golden test draws, or, for such a block drawn from its stick diagram, written
by the golden test's rule of the block (`rules_for_tests.golden_arguments`),
which gives its diagram's reference. Bazel shards draw disjoint round-robin
subsets of the layouts, as the golden tests' do.

The perturbation: the completion's rule, the IR's, which offers every relation
of every pair that the proof lacks an order between and prefers none, with each
pair's relations reversed (`PERTURBED`), so that every choice's tie takes them
the other way round: left to right before by line, and of each, the later of
the two in the graph's order left of or above the earlier first. The test
injects it via a `RUNFILES_DIR` stand-in for `lower`
(`ledare/layout/routing/lowering/lower_stand_in.py`) that rewrites
`Request.completion` and records every `(LoweringRequest, Result)` pair across
the block and its subcells.
"""

from __future__ import annotations

import argparse
import copy
import functools
import sys
import tempfile
from collections.abc import Callable, Iterator, Sequence
from dataclasses import dataclass, replace
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare.layout import (
    block_golden,
    cell_pb2,
    connectivity,
    references,
    statements_messages,
)
from ledare.layout.cell import Shape
from ledare.layout.child_cells import Drawer
from ledare.layout.draw_failure_pb2 import DrawFailure
from ledare.layout.drawers.diagram_drawer import DiagramLayout, DrawingRefused
from ledare.layout.drawers.script_drawer import ScriptLayout
from ledare.layout.geometry import Rect
from ledare.layout.routing.lowering import lower_stand_in, lowering_pb2
from ledare.layout.routing.lowering.array_conformance import read_arrays
from ledare.layout.statements import AllowMinSpace
from ledare.layout.stick.diagram import DiagramError
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from third_party.python.shard import Shard

# The solve's preferences perturbed: each choice's tie takes the relations
# that the completion's rule offers the other way round.
PERTURBED: lower_stand_in.CompletionName = "reversed"


def layouts(
    generator: Drawer,
    params: dict[str, Message],
    changes: Sequence[str],
    pdks: dict[str, pdk_lib.Pdk] | None = None,
) -> Iterator[tuple[str, Callable[[], Message], pdk_lib.Pdk]]:
    """The layouts that the test draws, by name, each with what makes its
    parameters and its PDK: the block's on each PDK, named after the PDK,
    and each size variant that ``changes`` make of them, named as the size
    variants' golden test names it (`block_golden.variants`)."""
    for pdk_name, p in params.items():
        pdk = (
            pdks[pdk_name] if pdks and pdk_name in pdks else pdk_testing.load(pdk_name)
        )
        yield pdk.name, functools.partial(copy.deepcopy, p), pdk
        for variant, make in block_golden.variants(p, pdk.grid_nm, changes):
            yield f"{pdk.name} {variant}", make, pdk


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# What keeps a layout from drawing and finishing: `finish`'s refusal, a hole
# in the proof, the fills or the completion; or the passes', before it. And
# what `finish` doesn't read: metal that a lowering draws narrower than its
# layer's least width, or nearer another net's than the layout draws them,
# and cuts that it draws in an array under its space.
_FINISH = "finish refuses it, a hole in the proof, the fills or the completion"
_PASSES = "the lowering's passes refuse it"
_NARROW = "a lowering draws metal under its layer's least width, which DRC refuses"
_UNSPACED = (
    "a lowering draws metal nearer another net's than the layout draws two "
    "nets' metal apart, which DRC or G13's check refuses"
)
_ARRAYS = "a lowering draws cuts in an array under its space, which DRC refuses"

# Variants whose stick diagram refuses the variant before `draw` runs (so a
# shard holding only these variants legitimately intercepts zero lowering
# requests). Keyed by `(block_label, variant_name)` to `(stage, diagnostics)`
# from the variant's expected `DiagramError`. Any shard that intercepts zero
# lowering requests must have `drawn > 0` and every layout matched here; any
# other zero-interception shard fails.
_EXPECTED_NO_LOWERING_DIAGRAM_ERRORS: dict[tuple[str, str], tuple[str, str]] = {
    (
        "//blocks/current_dac:current_dac",
        "gf180mcuD unit fingers*2",
    ): (
        "declarations",
        "current_dac.stk:170:13: this `require` fails, where p().unit.fingers = 4 "
        "and p().unit.multiplier = 1 and p().reference_units = 2: the current "
        "DAC's diagram is written for four reference fingers, one a place "
        "(in current_dac on gf180mcuD)\n"
        "            p().unit.fingers * p().unit.multiplier * p().reference_units == 4,\n"
        "            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    ),
    (
        "//blocks/current_dac:current_dac",
        "gf180mcuD steering fingers*2",
    ): (
        "declarations",
        "current_dac.stk:174:13: this `require` fails, where p().steering.fingers = 4 "
        "and p().steering.multiplier = 1: the current DAC's diagram is written for "
        "two fingers of each LSB switch, one a place (in current_dac on gf180mcuD)\n"
        "            p().steering.fingers * p().steering.multiplier == 2,\n"
        "            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    ),
    (
        "//blocks/current_dac:current_dac",
        "sky130A unit fingers+1",
    ): (
        "declarations",
        "current_dac.stk:170:13: this `require` fails, where p().unit.fingers = 3 "
        "and p().unit.multiplier = 1 and p().reference_units = 2: the current "
        "DAC's diagram is written for four reference fingers, one a place "
        "(in current_dac on sky130A)\n"
        "            p().unit.fingers * p().unit.multiplier * p().reference_units == 4,\n"
        "            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    ),
    (
        "//blocks/current_dac:current_dac",
        "sky130A steering fingers+1",
    ): (
        "declarations",
        "current_dac.stk:174:13: this `require` fails, where p().steering.fingers = 3 "
        "and p().steering.multiplier = 1: the current DAC's diagram is written for "
        "two fingers of each LSB switch, one a place (in current_dac on sky130A)\n"
        "            p().steering.fingers * p().steering.multiplier == 2,\n"
        "            ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
    ),
}


@dataclass(frozen=True)
class _Outcome:
    """Result of drawing one layout through the stand-in: any draw/finish
    refusal, any post-lowering DRC finding across every recorded `Drawn`
    (even when a later subcell or parent refused), how many lowering requests
    the stand-in intercepted, and the caught refusal exception."""

    refusal: str
    drc: str
    intercepted: int
    exception: Exception | None = None


def _block_label(generator: Drawer) -> str:
    if isinstance(generator, DiagramLayout):
        return generator.diagram.block
    if isinstance(generator, ScriptLayout):
        return generator.script.block
    raise TypeError(f"unsupported drawer {type(generator).__name__}")


def _shape_of(message: cell_pb2.Shape) -> Shape:
    return Shape(
        message.layer,
        Rect.of(message.rect),
        message.net,
        message.source,
        message.relaxed_strip,
    )


def _least_of(
    request: lowering_pb2.Request,
) -> Callable[[str, str, str], bool]:
    """Whether an `allow_min_space` statement of ``request`` lets two nets stand at
    the least on a layer."""
    statements: list[AllowMinSpace] = []
    for stated in request.stated:
        if stated.HasField("allow_min_space"):
            decoded = statements_messages.statement_of_message(stated)
            if isinstance(decoded, AllowMinSpace):
                statements.append(decoded)
    return lambda a, b, layer: any(s.covers(a, b, layer) for s in statements)


def _request_completion(request: lowering_pb2.LoweringRequest) -> int:
    which = request.WhichOneof("request")
    if which == "first":
        return request.first.completion
    if which == "drawing":
        return request.drawing.first.completion
    if which == "room":
        return request.room.request.completion
    if which == "needed_room":
        return request.needed_room.completion
    return lowering_pb2.Request.COMPLETION_UNSPECIFIED


def _with_stand_in(generator: Drawer, work: Path, files: Path) -> Drawer:
    """Returns a drawer copy whose `draw` binary runs through a shell wrapper
    pointing `RUNFILES_DIR` at `files`, leaving this process's runfiles intact
    for schematics, front ends, and `read_arrays`."""
    wrapper = work / "draw_with_stand_in"
    if isinstance(generator, DiagramLayout):
        if generator.programs.draw is None:
            raise ValueError(f"{generator.name}: has no drawing program")
        wrapped = lower_stand_in.wrap_draw(
            wrapper, draw_bin=generator.programs.draw, files=files
        )
        return replace(generator, programs=replace(generator.programs, draw=wrapped))
    if isinstance(generator, ScriptLayout):
        if generator.draw_program is None:
            raise ValueError(f"{generator.name}: has no drawing program")
        wrapped = lower_stand_in.wrap_draw(
            wrapper, draw_bin=generator.draw_program, files=files
        )
        return replace(generator, draw_program=wrapped)
    raise TypeError(f"unsupported drawer {type(generator).__name__}")


def _run_layout(
    generator: Drawer,
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    *,
    completion: lower_stand_in.CompletionName | None = None,
) -> _Outcome:
    """Draws ``make``'s parameters on ``pdk`` through ``generator`` with the
    `lower` stand-in installed. Always validates every intercepted request's
    completion (when ``completion == 'reversed'``) and runs
    `connectivity.narrow`, `connectivity.unspaced`, and `read_arrays` over
    every recorded `Drawn` result, even when a later step or parent refuses."""
    refusal = ""
    caught: Exception | None = None
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        files = work / "runfiles"
        record_dir = work / "recorded"
        lower_stand_in.proxy(files, record_dir, completion=completion)
        wrapped = _with_stand_in(generator, work, files)
        try:
            wrapped.draw(make(), pdk)
        except DrawingRefused as error:
            caught = error
            by = _FINISH if error.stage == DrawFailure.FINISH else _PASSES
            kind = error.refusal_class or (
                type(error.lowering).__name__
                if error.lowering is not None
                else "LayoutError"
            )
            refusal = f"{by}: {kind}: {error}"
        except ValueError as error:
            caught = error
            refusal = f"{_PASSES}: {type(error).__name__}: {error}"

        requests = lower_stand_in.recorded_requests(record_dir)
        if completion == "reversed":
            if not refusal and not requests:
                raise AssertionError(
                    "stand-in intercepted no lowering requests for a drawn layout"
                )
            for req in requests:
                got = _request_completion(req)
                if got != lowering_pb2.Request.REVERSED:
                    raise AssertionError(
                        f"stand-in expected REVERSED completion, recorded {got}"
                    )
        drawn_pairs = lower_stand_in.recorded_drawn(record_dir)

    tech = Tech(pdk)
    narrow: list[str] = []
    unspaced: list[str] = []
    arrays: list[str] = []
    for request, result in drawn_pairs:
        which = request.WhichOneof("request")
        if which == "first":
            base_req = request.first
            previous = tuple(_shape_of(s) for s in request.first.placed.shapes)
        elif which == "drawing":
            base_req = request.drawing.first
            previous = tuple(_shape_of(s) for s in request.drawing.shapes)
        else:
            raise AssertionError(f"unexpected drawn request kind {which!r}")
        if base_req.rules.name != pdk.name:
            raise AssertionError(
                f"recorded request PDK {base_req.rules.name!r} != {pdk.name!r}"
            )
        routed = tuple(_shape_of(owned.shape) for owned in result.drawn.shapes)
        combined = (*previous, *routed)
        narrow.extend(
            problem.message for problem in connectivity.narrow(routed, combined, tech)
        )
        unspaced.extend(
            problem.message
            for problem in connectivity.unspaced(
                routed, combined, tech, _least_of(base_req)
            )
        )
        arrays.extend(
            read_arrays(
                pdk.descriptor,
                [s for s in routed if tech.is_cut(s.layer)],
                [s for s in previous if tech.is_cut(s.layer)],
            ).problems
        )
    drc = ""
    if narrow:
        drc = f"{_NARROW}: {'; '.join(narrow)}"
    elif unspaced:
        drc = f"{_UNSPACED}: {'; '.join(unspaced)}"
    elif arrays:
        drc = f"{_ARRAYS}: {'; '.join(arrays)}"
    return _Outcome(
        refusal=refusal,
        drc=drc,
        intercepted=len(requests),
        exception=caught,
    )


def unsound(
    generator: Drawer,
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    perturbed: lower_stand_in.CompletionName = PERTURBED,
) -> tuple[str, _Outcome]:
    """Why the layout fails the test, or nothing, with the perturbed run's
    `_Outcome`:
    - any draw/finish refusal under ``perturbed`` counts whenever ``RULE``
      draws and finishes cleanly (`not baseline.refusal`), whatever DRC
      findings ``RULE`` may have;
    - any narrow-metal, unspaced-metal, or cut-array finding in any recorded
      `Drawn` under ``perturbed`` (including a subcell before a parent refusal)
      always counts, whatever ``RULE`` draws or refuses."""
    outcome = _run_layout(generator, make, pdk, completion=perturbed)
    if outcome.refusal:
        baseline = _run_layout(generator, make, pdk, completion=None)
        if not baseline.refusal:
            return outcome.refusal, outcome
    if outcome.drc:
        return outcome.drc, outcome
    return "", outcome


def _check_zero_interceptions(
    block: str, outcomes: Sequence[tuple[str, _Outcome]]
) -> None:
    """Fails a shard that intercepted zero lowering requests unless every
    layout in the shard is explicitly listed in
    `_EXPECTED_NO_LOWERING_DIAGRAM_ERRORS` and raised that exact
    `DiagramError`."""
    if not outcomes:
        raise AssertionError(
            f"{block}: shard selected no layouts and intercepted 0 lowering requests"
        )
    for name, outcome in outcomes:
        expected = _EXPECTED_NO_LOWERING_DIAGRAM_ERRORS.get((block, name))
        if expected is None:
            raise AssertionError(
                f"{block} {name}: shard intercepted 0 lowering requests and is "
                "not an expected pre-draw DiagramError"
            )
        expected_stage, expected_diagnostics = expected
        caught = outcome.exception
        if (
            not isinstance(caught, DiagramError)
            or caught.stage != expected_stage
            or caught.diagnostics.rstrip() != expected_diagnostics
        ):
            raise AssertionError(
                f"{block} {name}: expected DiagramError({expected_stage!r}) with "
                f"{expected_diagnostics!r}, got {caught!r}"
            )


def main(argv: Sequence[str]) -> int:
    p = argparse.ArgumentParser()
    p.add_argument(
        "--layout",
        required=True,
        help="the layout's reference, a diagram's stick:... or a script's script:...",
    )
    p.add_argument(
        "--parameters-file",
        action="append",
        default=[],
        dest="parameters_files",
        help="pdk=rlocation",
    )
    p.add_argument(
        "--pdk-manifest",
        action="append",
        default=[],
        dest="pdk_manifests",
        help="pdk=rlocation",
    )
    p.add_argument(
        "--changes",
        action="append",
        default=[],
        choices=list(block_golden.CHANGES),
        help="draw the size variants that this change makes too",
    )
    # A size-variant golden test's, which this test doesn't read.
    for flag in ("--golden", "--source", "--target", "--spdx-header"):
        p.add_argument(flag, default="", help="a golden test's, unread")
    args = arguments.parse(p, argv)
    generator = references.resolve(args.layout, _runfile)
    params: dict[str, Message] = {}
    for arg in args.parameters_files:
        name, _, rlocation = arg.partition("=")
        params[name] = parameters.read_binary(
            _runfile(rlocation),
            generator.schematic.parameters_type,
            rlocation,
        )
    loaded_pdks: dict[str, pdk_lib.Pdk] = {}
    for arg in args.pdk_manifests:
        name, _, rlocation = arg.partition("=")
        loaded_pdks[name] = pdk_lib.from_manifest(_runfile(rlocation))
    shard = Shard.from_env()
    failed: list[str] = []
    outcomes: list[tuple[str, _Outcome]] = []
    intercepted = 0
    for name, make, pdk in shard.select(
        layouts(generator, params, args.changes, loaded_pdks)
    ):
        why, outcome = unsound(generator, make, pdk)
        outcomes.append((name, outcome))
        intercepted += outcome.intercepted
        if why:
            failed.append(f"{name}: {why}")
    print(
        f"{len(outcomes)} layouts drawn with the completion perturbed "
        f"({intercepted} lowering requests rewritten to REVERSED)"
    )
    if failed:
        holes = sum(f": {_FINISH}: " in failure for failure in failed)
        narrow = sum(f": {_NARROW}: " in failure for failure in failed)
        near = sum(f": {_UNSPACED}: " in failure for failure in failed)
        arrays = sum(f": {_ARRAYS}: " in failure for failure in failed)
        print(
            f"{len(failed)} fail with the completion perturbed: "
            f"{narrow} draw metal under a layer's least width, {near} nearer "
            f"another net's than the layout draws them and {arrays} cuts in an "
            "array under its space; of those that "
            "draw under the completion's rule but not with it perturbed, "
            f"{holes} are refused by finish, which the proof, the fills or the "
            "completion let the solve reach, and "
            f"{len(failed) - holes - narrow - near - arrays} by the lowering's "
            "passes:"
        )
        for failure in failed:
            print(f"  {failure}")
        return 1
    if intercepted == 0:
        _check_zero_interceptions(_block_label(generator), outcomes)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
