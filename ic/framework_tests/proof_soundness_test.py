"""The separation proof's soundness on the blocks' picture layouts
(decisions/authored_routing.md, "The separation proof holds whatever the
solve prefers, ..."): every layout that a block's layout generator draws
under the order completion's rule, from the block's parameters on each PDK
and, given changes, from each size variant that they make of them, draws
and finishes with the solve's preferences perturbed. It compares nothing
with a golden file: the perturbation moves layouts, which may draw
otherwise, but none that the proof accepts may fail `Layout.finish`, which
a layout generator's `draw` calls. A layout that the perturbation fails is
drawn again under the rule, and fails the test where that draws.

It asks more than the proof's soundness: that the perturbed layout draws
at all, its passes neither lacking a separation (`Unproven`) nor finding
no solution, as well as that `finish` accepts it. Its message tells the
two apart: `finish`'s refusal is a hole in the proof, the fills or the
completion, which let the solve reach what doesn't finish; the passes'
refusal is a layout that draws only by today's preferences. And as
`finish` reads no width, the test holds the metal that each lowering
draws to its layer's least width, along x and y, as the union of its
net's metal on the layer holds it (`connectivity.narrow`); and as it reads
no array of cuts, the cuts that each lowering draws to the PDK's arrays'
space, where the decks would read them, with those drawn before it, in an
array that those alone don't make so (`array_rule.unspaced_arrays`); and
as it reads no space between two nets' metal, to the space at which the
layout draws two nets' metal apart from another net's, the least, the wide
metal's and the relaxed space where no `least_spaces` statement covers the
two (`connectivity.unspaced`): a perturbed layout with narrower or nearer
metal or such cuts fails the test whatever today's rule draws.

    proof_soundness_test --layout=module:generator
                         --parameters-file=<pdk>=<rlocation> ...
                         [--changes=<change> ...] [@<rlocation>]

The arguments are a size-variant golden test's (`layout_golden_test`'s
`<name>_arguments`, whose golden file, source and target it doesn't
read), or the same flags given in the BUILD file for a block whose size
variants no golden test draws. Bazel shards draw disjoint round-robin
subsets of the layouts, as the golden tests' do.

The perturbation, while the completion offers the relations that the
picture draws: every relation of every pair that the proof lacks an order
between, by line and left to right, each way round, none counted, whatever
the picture draws (`PERTURBED`). Once the completion's own rule offers
every relation, none preferred, the perturbation is that rule with its
tie-break's order reversed or shuffled: an `offered` that returns
`open_orders.COMPLETION.offered`'s options in another order.
"""

from __future__ import annotations

import argparse
import copy
import functools
import importlib
import sys
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare.layout import block_golden, connectivity, golden
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.layout import Layout, LayoutError, LayoutGenerator, Routed
from ic.ledare.layout.routing.lowering import array_rule, open_orders
from ic.ledare.layout.routing.orders import SpatialOrder
from ic.ledare.layout.statements import LeastSpaces
from ic.ledare.pdk import pdk as pdk_lib


def _every_relation(
    drawn: tuple[SpatialOrder, ...], first: str, second: str
) -> tuple[SpatialOrder, ...]:
    """Every relation of ``first`` and ``second``: by line and left to
    right, each way round, whatever the picture draws (``drawn``)."""
    return tuple(
        SpatialOrder(direction, items, f"open: {items[0]} {word} {items[1]}")
        for direction, word in (
            ("bottom_to_top", "below"),
            ("left_to_right", "left of"),
        )
        for items in ((first, second), (second, first))
    )


def _none(order: SpatialOrder) -> int:
    """No relation counts: none is preferred."""
    return 0


# The solve's preferences perturbed: every relation of every pair offered,
# none preferred, the tie taking them as offered.
PERTURBED = open_orders.Completion(_every_relation, _none)


def layouts(
    generator: LayoutGenerator[Message],
    params: dict[str, Message],
    changes: Sequence[str],
) -> Iterator[tuple[str, Callable[[], Message], pdk_lib.Pdk]]:
    """The layouts that the test draws, by name, each with what makes its
    parameters and its PDK: the block's on each PDK, named after the PDK,
    and each size variant that ``changes`` make of them, named as the size
    variants' golden test names it (`block_golden.variants`)."""
    for pdk_name, p in params.items():
        pdk = pdk_lib.load(pdk_name)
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
_DRC = (_NARROW, _UNSPACED, _ARRAYS)


def _error(
    generator: LayoutGenerator[Message], make: Callable[[], Message], pdk: pdk_lib.Pdk
) -> str:
    """What keeps ``generator`` from drawing the layout of ``make``'s
    parameters on ``pdk`` and finishing it, or nothing where it draws:
    whether `Layout.finish` refuses it, of the layout or of a child that it
    draws, or its passes do before it, and the error; or, where it draws,
    whether a lowering that it applies, of the layout or of a child, draws
    metal that the union of its net's metal holds narrower than its
    layer's least width (`connectivity.narrow`), or nearer another net's
    metal than the layout draws two nets' metal apart, where no
    `least_spaces` statement of the layout's lets them stand at the least
    (`connectivity.unspaced`), or cuts that the PDK's decks would read, with
    those drawn before it, in an array under its space that those alone
    don't make so (`array_rule.unspaced_arrays`)."""
    finish, apply = Layout.finish, Layout.apply
    refused: list[LayoutError] = []
    lowered: list[Routed] = []

    def finishing(layout: Layout) -> Cell:
        try:
            return finish(layout)
        except LayoutError as error:
            refused.append(error)
            raise

    def applying(layout: Layout, routed: Routed) -> None:
        lowered.append(routed)
        apply(layout, routed)

    try:
        with (
            mock.patch.object(Layout, "finish", finishing),
            mock.patch.object(Layout, "apply", applying),
        ):
            generator.draw(make(), pdk)
    except ValueError as error:
        by = _FINISH if any(error is r for r in refused) else _PASSES
        return f"{by}: {type(error).__name__}: {error}"
    narrow = [
        problem.message
        for routed in lowered
        for problem in connectivity.narrow(
            routed.shapes,
            (*routed.snapshot.shapes, *routed.shapes),
            routed.snapshot.tech,
        )
    ]
    if narrow:
        return f"{_NARROW}: {'; '.join(narrow)}"
    unspaced = [
        problem.message
        for routed in lowered
        for problem in connectivity.unspaced(
            routed.shapes,
            (*routed.snapshot.shapes, *routed.shapes),
            routed.snapshot.tech,
            _least(routed),
        )
    ]
    if unspaced:
        return f"{_UNSPACED}: {'; '.join(unspaced)}"
    arrays = [
        problem
        for routed in lowered
        for tech in (routed.snapshot.tech,)
        for problem in array_rule.unspaced_arrays(
            tech,
            [s for s in routed.shapes if tech.is_cut(s.layer)],
            [s for s in routed.snapshot.shapes if tech.is_cut(s.layer)],
        )
    ]
    if arrays:
        return f"{_ARRAYS}: {'; '.join(arrays)}"
    return ""


def _least(routed: Routed) -> Callable[[str, str, str], bool]:
    """Whether a `least_spaces` statement of the layout that ``routed``
    was lowered on lets two nets stand at the least on a layer."""
    statements = [s for s in routed.snapshot.stated if isinstance(s, LeastSpaces)]
    return lambda a, b, layer: any(s.covers(a, b, layer) for s in statements)


def unsound(
    generator: LayoutGenerator[Message],
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    perturbed: open_orders.Completion = PERTURBED,
) -> str:
    """Why the layout fails the test, or nothing: what keeps it from
    drawing and finishing under ``perturbed``, where it draws under the
    completion's rule; or metal narrower than its layer's least width, or
    nearer another net's than the layout draws them, or cuts in an array
    under its space, that a lowering draws under ``perturbed``, whatever the
    rule draws."""
    with mock.patch.object(open_orders, "COMPLETION", perturbed):
        error = _error(generator, make, pdk)
    if not error or (not error.startswith(_DRC) and _error(generator, make, pdk)):
        return ""
    return error


def main(argv: Sequence[str]) -> int:
    p = argparse.ArgumentParser()
    p.add_argument("--layout", required=True, help="module:generator")
    p.add_argument(
        "--parameters-file",
        action="append",
        default=[],
        dest="parameters_files",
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
    for flag in ("--golden", "--source", "--target"):
        p.add_argument(flag, default="", help="a golden test's, unread")
    args = arguments.parse(p, argv)
    module, _, attribute = args.layout.partition(":")
    generator = getattr(importlib.import_module(module), attribute)
    if not isinstance(generator, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    params: dict[str, Message] = {}
    for arg in args.parameters_files:
        name, _, rlocation = arg.partition("=")
        params[name] = parameters.parse(
            _runfile(rlocation).read_text(),
            generator.schematic.parameters_type,
            rlocation,
        )
    shard = golden.Shard.from_env()
    failed: list[str] = []
    drawn = 0
    for name, make, pdk in shard.select(layouts(generator, params, args.changes)):
        why = unsound(generator, make, pdk)
        drawn += 1
        if why:
            failed.append(f"{name}: {why}")
    print(f"{drawn} layouts drawn with the completion perturbed")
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
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
