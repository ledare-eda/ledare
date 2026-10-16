"""The golden test of a block's layout, `<block>_layout_golden`, which
`ledare_block` makes: what the layout generator draws from the block's
parameters on each PDK, and from variants of their sizes (see golden.py).

    block_golden --layout=module:generator --params=<pdk>=<rlocation> ...
                 --golden=<rlocation> --source=<path> --target=<label>
                 [--update] [--dump=<dir>]

Each variant changes one `ledare.MosfetSize` field of the parameters (also
in nested messages and repeated fields, but not in maps) in one of these
ways, and is named after the field and the change, e.g. "sky130A latch_n
fingers+1":

* `fingers+1`: one more finger, as wide as the others;
* `fingers*2`: twice the fingers, each half as wide;
* `width*3/2` and `width*2/3`: the fingers 3/2 and 2/3 as wide, as many;
* `length*2`: twice the length;
* `multiplier*2`: twice the multiplier.

Widths are rounded down to the PDK's grid. Fingers and multipliers change
how many fingers the rows draw, and with their parity which way finger
groups are flipped to share diffusion; lengths change the gates' pitch;
both move columns and change the channels' tracks. Widths change the rows'
heights, and some give fingers an odd number of steps of the PDKs' 5 nm
grid, which no block's own sizes do. (Sizes seldom change which way the
rows are turned, which follows the rows that the block writes; the rows
engine's random pictures cover that.) A variant that can't be drawn (say, fingers that
can't be split evenly between a device's places) is pinned by its error.
Blocks without MosfetSize fields have no variants: a `ledare.Length` or a
number may be a width, a spacing or a ratio, which a change made without
knowing the block can't tell apart.
"""

from __future__ import annotations

import copy
import functools
import importlib
import sys
from collections.abc import Callable, Iterator
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import parameters, units
from ic.ledare.layout import golden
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


def variants(params: Message, grid: int) -> Iterator[tuple[str, Callable[[], Message]]]:
    """The variants of `params` on a PDK whose grid is `grid` nm, by name
    ("<path> <change>"), each made when it is called."""
    for k, (path, _) in enumerate(sizes(params)):
        for name, change in CHANGES.items():
            yield f"{path} {name}", functools.partial(_varied, params, k, change, grid)


def _entry(
    name: str, generator: LayoutGenerator[Message], params: Message, pdk: pdk_lib.Pdk
) -> golden.Entry:
    try:
        layout = generator.draw(params, pdk)
    except ValueError as error:
        return golden.failed(name, error)
    drawing = golden.cell_drawing(layout.cell, layout.drawn, layout.describe())
    return golden.drawn(name, drawing)


def entries(
    generator: LayoutGenerator[Message], params: dict[str, Message]
) -> Iterator[golden.Entry]:
    """What `generator` draws on each PDK from its `params`, by the PDK's
    name, and from their variants."""
    for pdk_name, p in params.items():
        pdk = pdk_lib.load(pdk_name)
        yield _entry(pdk.name, generator, p, pdk)
        for variant, make in variants(p, pdk.grid_nm):
            name = f"{pdk.name} {variant}"
            try:
                varied = make()
            except ValueError as error:
                yield golden.failed(name, error)
                continue
            yield _entry(name, generator, varied, pdk)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def main() -> None:
    p = golden.parser()
    p.add_argument("--layout", required=True, help="module:generator")
    p.add_argument("--params", action="append", default=[], help="pdk=rlocation")
    args = p.parse_args()
    module, _, attribute = args.layout.partition(":")
    generator = getattr(importlib.import_module(module), attribute)
    if not isinstance(generator, LayoutGenerator):
        raise TypeError(f"{args.layout} is not a layout generator")
    params: dict[str, Message] = {}
    for arg in args.params:
        name, _, rlocation = arg.partition("=")
        params[name] = parameters.parse(
            _runfile(rlocation).read_text(), generator.schematic.params_type, rlocation
        )
    sys.exit(golden.run(args, entries(generator, params)))


if __name__ == "__main__":
    main()
