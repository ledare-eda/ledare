"""The size variants' golden tests (see golden.py), which
`layout_golden_test` in ledare/ledare.bzl makes: of the layout from a
block's parameters on each PDK, or from variants of those parameters'
sizes, drawn in the test's process. A block's own golden test,
`<block>_layout_golden`, which reads what its layout actions drew and draws
nothing, is a Rust program's, golden/block_golden.rs.

    block_golden --layout=<stick:... or script:...>
                 --parameters-file=<pdk>=<rlocation> ...
                 --golden=<rlocation> --source=<path> --target=<label>
                 [--changes=<change> ...]
                 [--child-layout=<path>|<stick:... or script:...> ...]
                 [--update] [--dump=<dir>] [@<rlocation>]

The test gets its arguments in a file, one a line, named by its path in
the runfiles (`@`), which a rule of ledare/ledare.bzl writes from the
block's LedareBlockInfo.

The test draws its entries and recognises their fingers (below), and
hands what it drew to golden/block_golden.rs (`--entries`,
golden/drawn_entries.proto), which compares them with the golden file or
writes it with `--update`, writes their Drawings with `--dump`, and reports
the layouts whose fingers aren't the schematic's, as golden.py's `run` did.

Given a layout's reference, a stick diagram's, `stick:...`, or a
procedural layout's, `script:...`, as the build writes it
(ledare/layout/references.py), the test draws, in its process, the layout
from the parameters on each PDK. With `--changes`, it draws instead the
variants that those changes make of the parameters' `ledare.MosfetSize`
fields (also in nested messages and repeated fields, but not in maps):
each variant changes one field in one of these ways, and is named after
the field and the change, e.g. "sky130A latch_n fingers+1":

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
device's places) is pinned by its error without the listing of the rows
that ends it (`without_listing`): what can't hold. That text is what the
test prints of the entry when it differs, and what the golden file that
it writes to its outputs holds. The listing is what the diagram declares,
the same in every entry that holds it, which a change of the listing's
wording would otherwise move in each. An error of the parameters
themselves, drawn without changes, is pinned whole.
Parameters without MosfetSize fields have no variants: a `ledare.Length` or a number may be a width, a
spacing or a ratio, which a change made without knowing the block can't
tell apart. A test given changes for such parameters fails, as it would
pin nothing. Which changes framework_tests draws, and why, is in "The
picture layouts' size variants are Ledare's tests, of three changes" in
docs/decisions/layout_library.md.

A parent's layout places the cells of the blocks that it places, given as
data (child_cells.py). The test draws them first, in its process, as a
sweep does, each with the layout of the child of the block's target that
lays it out, which `--child-layout` names, as the target declares its
children and theirs: a variant's sizes in a child's field place the child
at parameters that no target draws.

The test also recognises the MOSFET fingers in each layout it draws
(see fingers.py), the cells of the blocks it places included, and
fails if
they aren't the schematic's: a channel that is no finger of one device, or
a device with other than its fingers times its multiplier. So the
recognition that the checks of matching rely on is tried on every block's
layout, and on the picture layouts' size variants. `--update` writes the
golden file all the same, and names those layouts without failing, so that
golden_update goes on to the other files; the test fails until their
fingers are the schematic's.

Bazel shards draw disjoint round-robin subsets of the ordered entries,
selecting callbacks before making parameters or drawing layouts.
`bazel run` has no shard coordinates, so `--update` and `--dump` still draw
every entry.
"""

from __future__ import annotations

import argparse
import copy
import functools
import os
import re
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterable, Iterator, Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters, units
from ledare.layout import child_cells, fingers, references
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.golden import drawn_entries_pb2, golden
from ledare.parameters_pb2 import MosfetSize
from ledare.pdk import pdk as pdk_lib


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


# The listing of the rows that ends a placement's error: after a blank
# line, a line "Rows:" (`Layout.finish`, rows/messages.rs's `rendered`) or
# "Rows of frame('core', ...):", the frame's name as Python's repr writes
# it (`rendered`), and the rows to the end. No other heading is one.
_LISTING = re.compile(
    r"\n\nRows(?: of frame\((?:'(?:[^'\\\n]|\\.)*'|\"(?:[^\"\\\n]|\\.)*\"), \.\.\.\))?:"
    r"\n.*\Z",
    re.DOTALL,
)


def without_listing(text: str) -> str:
    """An error's `text` without the listing of the rows that ends it, as
    a placement's error ends: what can't hold. A blank line elsewhere, as
    between a `fail`'s paragraphs, keeps what follows it, and a text
    without the listing is kept whole."""
    return _LISTING.sub("", text, count=1)


def _entry(
    name: str,
    generator: Drawer,
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    unrecognised: list[str],
    children: Sequence[ChildLayout],
    variant: bool = False,
) -> golden.Entry:
    """The entry `name` of what `generator` draws from the parameters that
    `make` makes on `pdk`: its drawing, or the error that kept it from
    being drawn, without its rows' listing if it is a size `variant`."""
    try:
        params = make()
        # A parent's children drawn first; a block without any draws alone.
        layout = (
            child_cells.draw(generator, params, pdk, children)
            if children
            else generator.draw(params, pdk)
        )
    except ValueError as error:
        failed = golden.failed(name, error)
        if variant:
            return golden.Entry(name, error=without_listing(failed.error))
        return failed
    try:
        fingers.fingers(layout.cell, layout.schematic.package)
    except fingers.FingerError as error:
        unrecognised.append(f"{name}: {error}")
    return golden.drawn(name, layout.drawing)


def entries(
    generator: Drawer,
    parameters: dict[str, Message],
    unrecognised: list[str] | None = None,
    *,
    changes: Sequence[str] = (),
    shard: golden.Shard = golden.Shard(),
    children: Sequence[ChildLayout] = (),
) -> Iterator[golden.Entry]:
    """What `generator` draws on each PDK from its `parameters`, by the PDK's
    name; or, given `changes` (names in CHANGES), from the variants that
    they make of the parameters' sizes instead, by the PDK's name and the
    variant's; parameters without sizes for `changes` to vary are an error.
    The blocks that a layout places are drawn first, by `children`, the
    layouts of the children that the block's target declares, and theirs
    (child_cells.drawn).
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
                    children,
                )
            )
        for variant, make in variants(p, pdk.grid_nm, changes) if changes else ():
            name = f"{pdk.name} {variant}"
            pending.append(
                functools.partial(
                    _entry, name, generator, make, pdk, found, children, variant=True
                )
            )
    for make_entry in shard.select(pending):
        yield make_entry()


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


# The runner that compares the entries with the golden file, in the runfiles.
_RUNNER = "_main/ledare/layout/golden/block_golden"


def handed_over(
    args: argparse.Namespace,
    made: Iterable[golden.Entry],
    unrecognised: list[str],
    *,
    shard: golden.Shard = golden.Shard(),
) -> int:
    """The test's exit status: the entries `made`, drawn here, those of
    `shard`, and the layouts whose fingers that drawing found aren't the
    schematic's, `unrecognised`, handed to golden/block_golden.rs
    (`--entries`), which compares them with the golden file, or writes it
    with `--update`, as golden.py's `run` did, with `args`' golden flags, and
    prints its words. A sharded `--update` is refused before any entry is
    drawn, status 2, as golden.py's `run` refused it before it drew."""
    if args.update and shard.count > 1:
        print(
            "--update needs every entry: run it unsharded, with bazel run "
            "--test_sharding_strategy=disabled"
        )
        return 2
    entries = list(made)
    message = drawn_entries_pb2.DrawnEntries(unrecognised=unrecognised)
    for entry in entries:
        if entry.drawing is not None:
            message.entries.add(name=entry.name, drawing=entry.drawing)
        else:
            message.entries.add(name=entry.name, error=entry.error)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TEST_TMPDIR")) as directory:
        handed = Path(directory) / "entries.binpb"
        handed.write_bytes(message.SerializeToString())
        sys.stdout.flush()
        ran = subprocess.run(
            [
                _runfile(_RUNNER),
                f"--golden={args.golden}",
                f"--source={args.source}",
                f"--target={args.target}",
                *(["--update"] if args.update else []),
                f"--written={args.written}",
                f"--dump={args.dump}",
                f"--entries={handed}",
            ],
            check=False,
        )
    return ran.returncode


def main(argv: Sequence[str]) -> None:
    p = golden.parser()
    p.add_argument(
        "--layout",
        help="the layout's reference, stick:... or script:..., which the test draws",
    )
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
    p.add_argument(
        "--child-layout",
        action="append",
        default=[],
        dest="child_layouts",
        help="<path>|<stick:... or script:...>, the layout of a child that the "
        "block's target declares, at any depth, which draws the blocks that it "
        "places",
    )
    # A file of arguments, one a line, named by its path in the runfiles:
    # the test gets all of its own so (`layout_golden_test` in
    # ledare/ledare.bzl), and `bazel run` adds `--update` or `--dump`.
    args = arguments.parse(p, argv)
    shard = golden.Shard.from_env()
    unrecognised: list[str] = []
    if not args.layout:
        p.error("give --layout")
    generator = references.resolve(args.layout, _runfile)
    params: dict[str, Message] = {}
    for arg in args.parameters_files:
        name, _, rlocation = arg.partition("=")
        params[name] = parameters.read_file(
            _runfile(rlocation),
            generator.schematic.parameters_type,
            rlocation,
        )
    drawn = entries(
        generator,
        params,
        unrecognised,
        changes=args.changes,
        shard=shard,
        children=child_cells.child_layouts(
            args.child_layouts, references.resolver(_runfile)
        ),
    )
    sys.exit(handed_over(args, drawn, unrecognised, shard=shard))


def report(status: int, unrecognised: Sequence[str], update: bool) -> int:
    """The test's exit status, from golden.py's `run`'s `status` and the
    layouts whose fingers aren't the schematic's (`unrecognised`), which it
    prints. They fail the test; with `--update`, which has written the
    golden file all the same (or said why it can't), they don't, so that
    golden_update goes on to the other blocks' files. golden/block_golden.rs
    reports the size variants' so; framework_tests' stick_layouts_check_test
    calls this until it hands its entries to that runner too
    (proposals/layout_in_rust.md, step 12c)."""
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
