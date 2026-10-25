"""Golden tests of what a layout generator draws (see golden.py): a
block's own, `<block>_layout_golden`, which `ledare_block` makes, of the
layout from the block's parameters on each PDK; and ic/framework_tests's
size variants, of the layout from variants of those parameters' sizes.
`layout_golden_test` in ic/ledare/ledare.bzl makes both.

    block_golden --layout=module:generator
                 --parameters-file=<pdk>=<rlocation> ...
                 --golden=<rlocation> --source=<path> --target=<label>
                 [--changes=<change> ...] [--update] [--dump=<dir>]
                 [@<rlocation>]

The test gets its arguments in a file, one a line, named by its path in
the runfiles (`@`), which `layout_golden_test` writes from the block's
LedareBlockInfo, or from the layout and parameter files that it is given.

Without `--changes`, the test draws the layout from the parameters on each
PDK. With them, it draws instead the variants that those changes make of
the parameters' `ledare.MosfetSize` fields (also in nested messages and
repeated fields, but not in maps): each variant changes one field in one
of these ways, and is named after the field and the change, e.g. "sky130A
latch_n fingers+1":

* `fingers+1`: one more finger, as wide as the others;
* `fingers*2`: twice the fingers, each half as wide;
* `width*3/2` and `width*2/3`: the fingers 3/2 and 2/3 as wide, as many;
* `length*2`: twice the length;
* `multiplier*2`: twice the multiplier.

Widths are rounded down to the PDK's grid. Fingers and multipliers change
how many fingers the rows draw and how many contacts each net has, and
with their parity which way finger groups are flipped to share diffusion;
lengths change the gates' pitch; widths change the rows' heights, and
some give fingers an odd number of steps of the PDKs' 5 nm grid. A variant
that can't be drawn (say, fingers that can't be split evenly between a
device's places) is pinned by its error. Parameters without MosfetSize
fields have no variants: a `ledare.Length` or a number may be a width, a
spacing or a ratio, which a change made without knowing the block can't
tell apart. A test given changes for such parameters fails, as it would
pin nothing. Which changes ic/framework_tests draws, and why, is in "The
picture layouts' size variants are Ledare's tests, of three changes" in
ic/ledare/docs/decisions/layout_library.md.

The test also recognises the MOSFET fingers in each layout it draws (see
fingers.py), the cells of the blocks it places included, and fails if
they aren't the schematic's: a channel that is no finger of one device, or
a device with other than its fingers times its multiplier. So the
recognition that the checks of matching rely on is tried on every block's
layout, and on the picture layouts' size variants. `--update` writes the
golden file all the same, and names those layouts without failing, so that
golden_update goes on to the other files; the test fails until their
fingers are the schematic's.

Bazel shards draw disjoint round-robin subsets of the ordered entries,
selecting callbacks before making parameters or drawing layouts. `bazel run`
has no shard coordinates, so `--update` and `--dump` still draw every entry.
"""

from __future__ import annotations

import copy
import functools
import importlib
import sys
from collections.abc import Callable, Iterator, Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters, units
from ic.ledare.layout import fingers, golden
from ic.ledare.layout.layout import LayoutGenerator
from ic.ledare.parameters_pb2 import MosfetSize
from ic.ledare.pdk import pdk as pdk_lib


def _finger(size: MosfetSize) -> int:
    return units.length_nm(size.w) // size.fingers


def _fingers_plus_one(size: MosfetSize, grid: int) -> None:
    finger = _finger(size)
    size.fingers += 1
    size.w.nm = finger * size.fingers


def _fingers_twice(size: MosfetSize, grid: int) -> None:
    finger = _finger(size) // 2 // grid * grid
    size.fingers *= 2
    size.w.nm = finger * size.fingers


def _width_by(numerator: int, denominator: int) -> Callable[[MosfetSize, int], None]:
    def change(size: MosfetSize, grid: int) -> None:
        finger = _finger(size) * numerator // denominator // grid * grid
        size.w.nm = finger * size.fingers

    return change


def _length_twice(size: MosfetSize, grid: int) -> None:
    size.l.nm = units.length_nm(size.l) * 2


def _multiplier_twice(size: MosfetSize, grid: int) -> None:
    size.multiplier *= 2


# The changes to a size, by name: each changes `size` on a PDK whose grid
# is `grid` nm.
CHANGES: dict[str, Callable[[MosfetSize, int], None]] = {
    "fingers+1": _fingers_plus_one,
    "fingers*2": _fingers_twice,
    "width*3/2": _width_by(3, 2),
    "width*2/3": _width_by(2, 3),
    "length*2": _length_twice,
    "multiplier*2": _multiplier_twice,
}


def sizes(message: Message, prefix: str = "") -> Iterator[tuple[str, MosfetSize]]:
    """The MosfetSize fields set in `message` and in the messages in it, by
    path ("input", "stage.load", "pairs[1]", "stages[0].load"); not those
    in maps, whose entries have no order."""
    for field, value in message.ListFields():
        kind = field.message_type
        repeated = field.is_repeated
        if kind is None or (repeated and kind.GetOptions().map_entry):
            continue
        size = kind.full_name == "ledare.MosfetSize"
        values = list(value) if repeated else [value]
        for index, item in enumerate(values):
            path = prefix + field.name + (f"[{index}]" if repeated else "")
            if size:
                yield path, item
            else:
                yield from sizes(item, path + ".")


def _varied(
    params: Message, k: int, change: Callable[[MosfetSize, int], None], grid: int
) -> Message:
    """`params` with its `k`th size changed by `change` on a `grid` nm
    grid."""
    varied = copy.deepcopy(params)
    change(list(sizes(varied))[k][1], grid)
    return varied


def variants(
    parameters: Message, grid: int, changes: Sequence[str] = tuple(CHANGES)
) -> Iterator[tuple[str, Callable[[], Message]]]:
    """The variants that `changes`, names in CHANGES, make of `parameters` on a
    PDK whose grid is `grid` nm, by name ("<path> <change>"), each made when
    it is called: for each size in turn, each change in CHANGES's order."""
    unknown = sorted(set(changes) - set(CHANGES))
    if unknown:
        raise ValueError(f"no such change: {', '.join(unknown)}")
    for k, (path, _) in enumerate(sizes(parameters)):
        for name, change in CHANGES.items():
            if name in changes:
                yield (
                    f"{path} {name}",
                    functools.partial(_varied, parameters, k, change, grid),
                )


def _entry(
    name: str,
    generator: LayoutGenerator[Message],
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    unrecognised: list[str],
) -> golden.Entry:
    try:
        layout = generator.draw(make(), pdk)
    except ValueError as error:
        return golden.failed(name, error)
    try:
        fingers.fingers(layout.cell, layout.schematic.package)
    except fingers.FingerError as error:
        unrecognised.append(f"{name}: {error}")
    drawing = golden.cell_drawing(layout.cell, layout.drawn, layout.describe())
    return golden.drawn(name, drawing)


def entries(
    generator: LayoutGenerator[Message],
    parameters: dict[str, Message],
    unrecognised: list[str] | None = None,
    *,
    changes: Sequence[str] = (),
    shard: golden.Shard = golden.Shard(),
) -> Iterator[golden.Entry]:
    """What `generator` draws on each PDK from its `parameters`, by the PDK's
    name; or, given `changes` (names in CHANGES), from the variants that
    they make of the parameters' sizes instead, by the PDK's name and the
    variant's; parameters without sizes for `changes` to vary are an error.
    The fingers of a layout that aren't the schematic's go into
    `unrecognised`, by entry (see fingers.py). Only entries assigned to
    `shard` are made and drawn."""
    found = [] if unrecognised is None else unrecognised
    pending: list[Callable[[], golden.Entry]] = []
    for pdk_name, p in parameters.items():
        if changes and not any(True for _ in sizes(p)):
            # A test of size variants that has none would pin nothing, and
            # pass whatever the layout drew.
            raise ValueError(
                f"{pdk_name}'s parameters have no ledare.MosfetSize field for "
                f"the changes ({', '.join(changes)}) to vary"
            )
        pdk = pdk_lib.load(pdk_name)
        if not changes:
            pending.append(
                functools.partial(
                    _entry,
                    pdk.name,
                    generator,
                    functools.partial(copy.deepcopy, p),
                    pdk,
                    found,
                )
            )
        for variant, make in variants(p, pdk.grid_nm, changes) if changes else ():
            name = f"{pdk.name} {variant}"
            pending.append(functools.partial(_entry, name, generator, make, pdk, found))
    for make_entry in shard.select(pending):
        yield make_entry()


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def main(argv: Sequence[str]) -> None:
    p = golden.parser()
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
        choices=list(CHANGES),
        help="draw the variants that this change makes of the parameters' "
        "sizes, in place of the parameters; repeat it for more",
    )
    # A file of arguments, one a line, named by its path in the runfiles:
    # the test gets all of its own so (`layout_golden_test` in
    # ic/ledare/ledare.bzl), and `bazel run` adds `--update` or `--dump`.
    args = arguments.parse(p, argv)
    shard = golden.Shard.from_env()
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
    unrecognised: list[str] = []
    drawn = entries(generator, params, unrecognised, changes=args.changes, shard=shard)
    status = golden.run(args, drawn, shard=shard)
    sys.exit(report(status, unrecognised, args.update))


def report(status: int, unrecognised: Sequence[str], update: bool) -> int:
    """The test's exit status, from `golden.run`'s `status` and the
    layouts whose fingers aren't the schematic's (`unrecognised`), which it
    prints. They fail the test; with `--update`, which has written the
    golden file all the same (or said why it can't), they don't, so that
    golden_update goes on to the other blocks' files."""
    if not unrecognised:
        return status
    print(f"The fingers of {len(unrecognised)} layouts aren't the schematic's:")
    for problem in unrecognised:
        print(problem)
    if update:
        print("The test fails until they are.")
        return status
    return status or 1


if __name__ == "__main__":
    main(sys.argv[1:])
