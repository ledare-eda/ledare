# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The size variants' golden tests (golden.proto), which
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
the layouts whose fingers aren't the schematic's (golden/golden.rs's `run`).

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
docs/internal/decisions/layout_library.md.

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
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, parameters, units
from ledare import runfiles as ledare_runfiles
from ledare.layout import child_cells, fingers, golden_pb2, references
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.golden import drawn_entries_pb2
from ledare.parameters_pb2 import MosfetSize
from ledare.pdk import pdk as pdk_lib
from third_party.python.shard import Shard


@dataclass(frozen=True)
class Entry:
    """What a test drew for one entry, by name: a Drawing, or the error
    that kept it from being drawn, as it hands them to golden/block_golden.rs
    (drawn_entries.proto's `DrawnEntry`)."""

    name: str
    drawing: golden_pb2.Drawing | None = None
    error: str = ""


def drawn(name: str, drawing: golden_pb2.Drawing) -> Entry:
    return Entry(name, drawing=drawing)


# A source location in an error's text, `strongarm_layout.py:128:`.
_SOURCE_LINE = re.compile(r"(\b[\w.-]+\.py):\d+\b")

# A diagnostic of a schematic's front end, a drawn schematic's (`.schi`) or
# a script's (`.schi.star`), as `file_format::render` writes it: the file's path,
# line and column, the message, which may hold lines of its own (a `why` of
# paragraphs, a `fail` of several lines), then the line of the file and
# carets under what it names. Each `called here` of a script's function is
# one too. The message is its fewest lines that a line of the file and a
# line of carets follow, none of them the place of a diagnostic.
_RENDERED = re.compile(
    r"(\b[\w.-]+\.(?:schi|star)):\d+:\d+:"
    r"([^\n]*(?:\n(?![\w./-]+\.(?:schi|star):\d+:\d+:)[^\n]*)*?)"
    r"\n[^\n]*\n *\^+(?=\n|$)"
)
# A place in such a file that no line and carets follow, its line and
# column, or its line alone, as a script's row's source
# (`x.stk.star:35`), which the rows' errors name.
_PLACE = re.compile(r"(\b[\w.-]+\.(?:schi|star)):\d+(?::\d+)?\b")


def failed(name: str, error: Exception) -> Entry:
    """An entry that can't be drawn, with the error's type and text. A
    source location in the text keeps its file but not its line, so that
    editing a block's source above it doesn't change the golden: a Python
    file's line, and a schematic file's or a script's line and column, with
    the line of the file and the carets that its front end prints under
    them, or its line alone, as a script's row's source; its messages,
    every line of each, and the values in them stay."""
    text = _SOURCE_LINE.sub(r"\1", f"{type(error).__name__}: {error}")
    text = _PLACE.sub(r"\1", _RENDERED.sub(r"\1:\2", text))
    return Entry(name, error=text)


class _Repository(argparse.Action):
    """`--repository`, of another module's block: given once, as the macro
    gives it, and not empty, so that a later one can't name none and let
    `--update` write the workspace's file, as golden/block_golden.rs reads
    it."""

    def __call__(
        self,
        parser: argparse.ArgumentParser,
        namespace: argparse.Namespace,
        values: str | Sequence[Any] | None,
        option_string: str | None = None,
    ) -> None:
        if getattr(namespace, self.dest):
            parser.error("--repository is given twice")
        if not values:
            parser.error(
                "--repository is empty: it names the repository of another "
                "module's block, which --update refuses"
            )
        setattr(namespace, self.dest, values)


def other_repository(args: argparse.Namespace) -> str | None:
    """Why `--update` of another module's golden file is refused, or None.

    It writes `--source` into the workspace that `bazel run` runs in, the
    main repository's, where that module's sources aren't, in golden.rs's
    words (`other_repository`)."""
    if not (args.update and args.repository):
        return None
    return (
        f"--update writes {args.source} into the workspace that bazel run runs "
        f"in, but {args.target} is of another module, @@{args.repository}, whose "
        "sources aren't there: update its golden file in that module's own "
        "workspace"
    )


def parser() -> argparse.ArgumentParser:
    """The arguments every golden test that draws in its process takes,
    which `handed_over` hands golden/block_golden.rs; a test adds its own."""
    p = argparse.ArgumentParser(allow_abbrev=False)
    p.add_argument("--golden", default="", help="the golden file's rlocation")
    p.add_argument("--source", required=True, help="its path in the workspace")
    p.add_argument("--target", required=True, help="the test's label")
    p.add_argument(
        "--repository",
        action=_Repository,
        default="",
        help="of another module's block, its repository, which --update refuses",
    )
    p.add_argument("--spdx-header", default="", help="the SPDX notice's rlocation")
    p.add_argument(
        "--update",
        action="store_true",
        help="write the golden file into the source tree (with bazel run)",
    )
    p.add_argument(
        "--written",
        default="",
        help="a file to append the path of the golden file --update wrote to",
    )
    p.add_argument("--dump", default="", help="a directory for the Drawings")
    return p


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


def _params_equal(a: Any, b: Any) -> bool:
    if isinstance(a, Message) and isinstance(b, Message):
        return a.DESCRIPTOR is b.DESCRIPTOR and a.SerializeToString(
            deterministic=True
        ) == b.SerializeToString(deterministic=True)
    return bool(a == b)


def _strip_changed_contracts(
    children: Sequence[ChildLayout],
    base_params: Any,
    varied_params: Any,
) -> tuple[ChildLayout, ...]:
    """Keep published child contracts on children whose parameter submessages
    are unchanged by a size variant, stripping contracts only on subtrees
    whose parameters were mutated."""
    result: list[ChildLayout] = []
    for child in children:
        base_sub = (
            getattr(base_params, child.field, None) if base_params is not None else None
        )
        varied_sub = (
            getattr(varied_params, child.field, None)
            if varied_params is not None
            else None
        )
        if (
            base_sub is not None
            and varied_sub is not None
            and _params_equal(base_sub, varied_sub)
        ):
            result.append(child)
        else:
            result.append(
                replace(
                    child,
                    children=_strip_changed_contracts(
                        child.children, base_sub, varied_sub
                    ),
                    physical_interface=None,
                    expected_identity=None,
                )
            )
    return tuple(result)


def _entry(
    name: str,
    generator: Drawer,
    make: Callable[[], Message],
    pdk: pdk_lib.Pdk,
    unrecognised: list[str],
    children: Sequence[ChildLayout],
    variant: bool = False,
    base_parameters: Message | None = None,
) -> Entry:
    """The entry `name` of what `generator` draws from the parameters that
    `make` makes on `pdk`: its drawing, or the error that kept it from
    being drawn, without its rows' listing if it is a size `variant`."""
    try:
        params = make()
        effective_children = (
            _strip_changed_contracts(children, base_parameters, params)
            if variant and base_parameters is not None and children
            else children
        )
        # A parent's children drawn first; a block without any draws alone.
        layout = (
            child_cells.draw(generator, params, pdk, effective_children)
            if effective_children
            else generator.draw(params, pdk)
        )
    except ValueError as error:
        refused = failed(name, error)
        if variant:
            return Entry(name, error=without_listing(refused.error))
        return refused
    try:
        fingers.fingers(layout.cell, layout.schematic.package, pdk.descriptor.layout)
    except fingers.FingerError as error:
        unrecognised.append(f"{name}: {error}")
    return drawn(name, layout.drawing)


def entries(
    generator: Drawer,
    parameters: dict[str, Message],
    unrecognised: list[str] | None = None,
    *,
    pdks: Mapping[str, pdk_lib.Pdk],
    changes: Sequence[str] = (),
    shard: Shard = Shard(),
    children: Sequence[ChildLayout] | Mapping[str, Sequence[ChildLayout]] = (),
) -> Iterator[Entry]:
    """What `generator` draws on each PDK from its `parameters`, by the PDK's
    name; or, given `changes` (names in CHANGES), from the variants that
    they make of the parameters' sizes instead, by the PDK's name and the
    variant's; parameters without sizes for `changes` to vary are an error.
    The blocks that a layout places are drawn first, by `children`, the
    layouts of the children that the block's target declares, and theirs
    (child_cells.drawn), either shared across processes or keyed by PDK name.
    The fingers of a layout that aren't the schematic's go into
    `unrecognised`, by entry (see fingers.py). Only entries assigned to
    `shard` are made and drawn."""
    found = [] if unrecognised is None else unrecognised
    pending: list[Callable[[], Entry]] = []
    for pdk_name, p in parameters.items():
        if changes and not any(True for _ in sizes(p)):
            # A test of size variants that has none would pin nothing, and
            # pass whatever the layout drew.
            raise ValueError(
                f"{pdk_name}'s parameters have no ledare.MosfetSize field for "
                f"the changes ({', '.join(changes)}) to vary"
            )
        if pdk_name not in pdks:
            raise KeyError(
                f"no PDK loaded for {pdk_name!r}; pass --pdk-manifest={pdk_name}=<rlocation>"
            )
        pdk = pdks[pdk_name]
        pdk_children = (
            children.get(pdk_name, ()) if isinstance(children, Mapping) else children
        )
        if not changes:
            pending.append(
                functools.partial(
                    _entry,
                    pdk.name,
                    generator,
                    functools.partial(copy.deepcopy, p),
                    pdk,
                    found,
                    pdk_children,
                )
            )
        for variant, make in variants(p, pdk.grid_nm, changes) if changes else ():
            name = f"{pdk.name} {variant}"
            pending.append(
                functools.partial(
                    _entry,
                    name,
                    generator,
                    make,
                    pdk,
                    found,
                    pdk_children,
                    variant=True,
                    base_parameters=p,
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
_RUNNER = ledare_runfiles.own_path("ledare/layout/golden/block_golden")


def handed_over(
    args: argparse.Namespace,
    made: Iterable[Entry],
    unrecognised: list[str],
    *,
    shard: Shard = Shard(),
) -> int:
    """The test's exit status: the entries `made`, drawn here, those of
    `shard`, and the layouts whose fingers that drawing found aren't the
    schematic's, `unrecognised`, handed to golden/block_golden.rs
    (`--entries`), which compares them with the golden file, or writes it
    with `--update` (golden/golden.rs's `run`), with `args`' golden flags, and
    prints its words. A sharded `--update`, and one of another module's
    golden file (`--repository`), which isn't in the workspace that `bazel
    run` runs in, are refused before any entry is drawn, status 2, in the
    words of golden.rs's `run`, which refuses them too."""
    refused = other_repository(args)
    if refused is not None:
        print(refused)
        return 2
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
                *([f"--repository={args.repository}"] if args.repository else []),
                *([f"--spdx-header={args.spdx_header}"] if args.spdx_header else []),
                *(["--update"] if args.update else []),
                f"--written={args.written}",
                f"--dump={args.dump}",
                f"--entries={handed}",
            ],
            check=False,
        )
    return ran.returncode


def main(argv: Sequence[str]) -> None:
    p = parser()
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
    p.add_argument(
        "--child-target",
        action="append",
        default=[],
        dest="child_targets",
        help="<path>|<canonical target label>, the target label of a declared child",
    )
    p.add_argument(
        "--child-contract",
        action="append",
        default=[],
        dest="child_contracts",
        help="<path>|<pdk>|<interface rlocation>|<identity rlocation>, published "
        "checked physical interface and producer expectation for a declared child",
    )
    # A file of arguments, one a line, named by its path in the runfiles:
    # the test gets all of its own so (`layout_golden_test` in
    # ledare/ledare.bzl), and `bazel run` adds `--update` or `--dump`.
    args = arguments.parse(p, argv)
    # Another module's golden file isn't in the workspace that `bazel run`
    # runs in: refused before its layout is resolved or anything is read.
    refused = other_repository(args)
    if refused is not None:
        print(refused)
        sys.exit(2)
    shard = Shard.from_env()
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
    loaded_pdks: dict[str, pdk_lib.Pdk] = {}
    for arg in args.pdk_manifests:
        name, _, rlocation = arg.partition("=")
        loaded_pdks[name] = pdk_lib.from_manifest(_runfile(rlocation))
    resolve = references.resolver(_runfile)
    children_by_pdk = {
        pdk_name: child_cells.child_layouts(
            args.child_layouts,
            resolve,
            targets=args.child_targets,
            contracts=args.child_contracts,
            pdk=pdk_name,
            locate=_runfile,
        )
        for pdk_name in params
    }
    drawn = entries(
        generator,
        params,
        unrecognised,
        pdks=loaded_pdks,
        changes=args.changes,
        shard=shard,
        children=children_by_pdk,
    )
    sys.exit(handed_over(args, drawn, unrecognised, shard=shard))


if __name__ == "__main__":
    main(sys.argv[1:])
