# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Pins the lowering's choices of a block's stick diagram: the main of a
block's `<block>_stick_pin`, which `ledare_block` makes for a block drawn
from its diagram (stick_format.md, "Pinning the lowering's choices").

    bazel run //blocks/<block>:<block>_stick_pin -- --pdk=<pdk>
        [--when=<switch>] [--limits=WORK,CONFLICTS,BUDGET]

It takes the pins under the switch (`pinned` where `--when` gives none)
out of the diagram in the source tree (`stick_pin strip`, which refuses a
switch that is false in the variant drawn), draws the rest free in the
block's own variant on the PDK at raised limits (`--limits`, by default
`RAISED`), writes the rooms of vias' cuts and the gaps that the lowering
chose back as pins under the switch (`stick_pin pin`), and draws the
pinned text at the build's limits, which must draw the same cell. It
prints what it pinned and what it left to the lowering, and why, and the
CP-SAT work of the free lowering and of the pinned one, and writes the
pinned text into the diagram, canonically formatted, only where that
cell is the same and the diagram is still the text that it read: exit 0
where it wrote it, 1 where it didn't, 2 where its arguments don't read or
it isn't run by `bazel run`, before it reads or writes anything, and of a
block of another module's repository, whose sources aren't in the
workspace that `bazel run` runs in.

Its own arguments, which the macro gives it in a file of arguments before
the user's, each file by its path in the runfiles:

    --layout=<stick:...>        the diagram's reference, which draws it
                                in this process (references.py)
    --parameters-file=<pdk>=<rlocation> ...
    --pdk-manifest=<pdk>=<rlocation> ...
    --child-layout=<path>|<reference> ...
                                of a parent, the layouts of its children,
                                which draw the cells that it places
    --source=<path>             the diagram, from the workspace's root
    --repository=<name>         of a block of another module, its
                                repository's canonical name
    --stick-pin=<rlocation>     the steps on the text (stick_pin.rs)
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
import tempfile
from collections import Counter
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare.layout import cell_pb2, child_cells, references
from ledare.layout.child_cells import ChildCells
from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering.results import Limits, Work
from ledare.layout.stick import diagram as stick_diagram
from ledare.layout.stick.pin import pin_report_pb2
from ledare.pdk import pdk as pdk_lib

# The limits at which the free lowering draws where `--limits` gives none:
# the track search's for its freed draws' example (docs/internal/layout.md,
# "Searching for a better track order"), far above a build's, so that a
# diagram near a build's limits draws free, and a run's result is never a
# build's.
RAISED = Limits(1000.0, 10_000_000, 11_000.0)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _limits(given: str) -> Limits:
    """`--limits`, as a tool's (`diagram_drawer.given_limits`)."""
    try:
        return diagram_drawer.given_limits(given)
    except ValueError as error:
        raise argparse.ArgumentTypeError(str(error)) from error


def parser() -> argparse.ArgumentParser:
    """The arguments, the macro's and the user's."""
    found = argparse.ArgumentParser(
        prog="stick_pin",
        description="Pins the rooms of vias' cuts and the gaps that a free "
        "lowering of the block's stick diagram chose, under a switch.",
        allow_abbrev=False,
    )
    found.add_argument("--layout", required=True)
    found.add_argument("--parameters-file", action="append", default=[])
    found.add_argument("--pdk-manifest", action="append", default=[])
    found.add_argument("--child-layout", action="append", default=[])
    found.add_argument("--source", required=True)
    found.add_argument("--repository", default="")
    found.add_argument("--stick-pin", required=True)
    found.add_argument(
        "--pdk", help="the PDK whose variant draws; the block's one where it has one"
    )
    found.add_argument(
        "--when",
        default="pinned",
        help="the switch that the pins are written under (default: pinned)",
    )
    found.add_argument(
        "--limits",
        type=_limits,
        default=RAISED,
        help="the free lowering's limits, WORK,CONFLICTS,BUDGET (default: "
        f"{RAISED.work:g},{RAISED.conflicts},{RAISED.budget:g})",
    )
    return found


def _by_pdk(given: Sequence[str]) -> dict[str, str]:
    """`<pdk>=<rlocation>` arguments, by their PDK."""
    found: dict[str, str] = {}
    for arg in given:
        pdk, _, rlocation = arg.partition("=")
        found[pdk] = rlocation
    return found


def work_words(work: Work) -> str:
    """The CP-SAT work of a lowering, in all and of its decide pass, in
    CP-SAT's units."""
    decide = sum(p.units for p in work.passes if p.pass_ == "decide")
    return f"{work.units:.2f} units in all, {decide:.2f} of them its decide pass's"


def unlike(a: cell_pb2.Library, b: cell_pb2.Library) -> str:
    """How two libraries differ, in a few words: the cells that only one
    has, and in each cell that both have, how many of its shapes, pins and
    placements only one has."""

    def shapes(cell: cell_pb2.Cell) -> Counter[bytes]:
        return Counter(
            s.SerializeToString(deterministic=True) for s in cell.geometry.shapes
        )

    said: list[str] = []
    by_name = {c.name: c for c in a.cells}, {c.name: c for c in b.cells}
    for name in sorted(by_name[0].keys() ^ by_name[1].keys()):
        said.append(
            f"the cell {name} only {'free' if name in by_name[0] else 'pinned'}"
        )
    for name in sorted(by_name[0].keys() & by_name[1].keys()):
        x, y = by_name[0][name], by_name[1][name]
        moved = sum(((shapes(x) - shapes(y)) + (shapes(y) - shapes(x))).values())
        if moved or x != y:
            said.append(f"the cell {name}, {moved} shapes only one of them draws")
    return "; ".join(said) or "nothing that this reads"


def _ran(argv: Sequence[str]) -> subprocess.CompletedProcess[str]:
    """A step of the text's, its output captured."""
    return subprocess.run(list(argv), capture_output=True, text=True, check=False)


def main(argv: Sequence[str]) -> int:
    try:
        args = arguments.parse(parser(), argv)
    except SystemExit as exit:
        return 2 if exit.code else 0
    if args.repository:
        print(
            f"stick_pin writes {args.source} in the workspace that `bazel run` runs "
            f"in, but this block is of another module, @@{args.repository}, whose "
            "sources aren't there: pin its diagram in that module's own workspace",
            file=sys.stderr,
        )
        return 2
    workspace = os.environ.get("BUILD_WORKSPACE_DIRECTORY")
    if workspace is None:
        print(
            "stick_pin writes the diagram in the source tree: run it with `bazel run`",
            file=sys.stderr,
        )
        return 2
    files = _by_pdk(args.parameters_file)
    pdk_name = args.pdk
    if pdk_name is None and len(files) == 1:
        pdk_name = next(iter(files))
    if pdk_name not in files:
        print(
            f"give --pdk=, one of the block's PDKs: {', '.join(sorted(files))}",
            file=sys.stderr,
        )
        return 2
    layout = references.resolve(args.layout, _runfile)
    if not isinstance(layout, diagram_drawer.DiagramLayout):
        print(f"{args.source} is no stick diagram", file=sys.stderr)
        return 2
    refused = references.refused(args.layout, layout.diagram.block, pdk_name)
    if refused is not None:
        print(refused, file=sys.stderr)
        return 2
    source = Path(workspace) / args.source
    text = source.read_text()
    params = parameters.read_file(
        _runfile(files[pdk_name]),
        layout.schematic.parameters_type,
        files[pdk_name],
    )
    pdk = pdk_lib.from_manifest(_runfile(_by_pdk(args.pdk_manifest)[pdk_name]))
    block = layout.schematic(params, pdk)
    children: ChildCells | None = None
    if args.child_layout:
        children = child_cells.drawn(
            block,
            pdk,
            child_cells.child_layouts(args.child_layout, references.resolver(_runfile)),
        )
    program = str(_runfile(args.stick_pin))
    switch = f"--switch={args.when}"
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        (work / "variant").mkdir()
        variant = stick_diagram.variant_files(
            block, pdk, params, work / "variant", layout.schematic.name
        )
        schema = [
            f"--descriptors={layout.diagram.descriptors}",
            f"--message={variant.message}",
            f"--pdks={','.join(layout.diagram.pdks)}",
            f"--pdk-descriptors={layout.programs.pdk_descriptors}",
            "--variant="
            + ":".join(
                str(f)
                for f in (
                    variant.name,
                    variant.pdk,
                    variant.parameters,
                    variant.circuit,
                    variant.images,
                    variant.descriptor,
                )
            ),
        ]
        stripped = work / "stripped" / source.name
        stripped.parent.mkdir()
        ran = _ran(
            [program, "strip", *schema, switch, f"--output={stripped}", str(source)]
        )
        sys.stdout.write(ran.stdout)
        if ran.returncode != 0:
            sys.stderr.write(ran.stderr)
            return 1 if ran.returncode == 1 else 2
        print(
            f"Drawing {layout.diagram.block} on {pdk_name} free, without the pins under "
            f"`{args.when}`, at the limits {args.limits.work:g},{args.limits.conflicts},"
            f"{args.limits.budget:g} ...",
            flush=True,
        )
        try:
            free = replace(
                layout, diagram=replace(layout.diagram, path=stripped)
            ).drawn(params, pdk, children, limits=args.limits)
        except ValueError as error:
            print(
                f"The free lowering fails, so nothing is pinned:\n{error}",
                file=sys.stderr,
            )
            return 1
        scopes = []
        for k, (chose, made) in enumerate(
            zip(free.choices, (*free.expansions, free.expanded), strict=True)
        ):
            chosen, expanded = work / f"choices_{k}.binpb", work / f"expanded_{k}.binpb"
            chosen.write_bytes(chose.SerializeToString())
            expanded.write_bytes(made.SerializeToString())
            scopes.append(f"--scope={chosen}:{expanded}")
        pinned = work / "pinned" / source.name
        pinned.parent.mkdir()
        report = work / "report.binpb"
        ran = _ran(
            [
                program,
                "pin",
                *schema,
                switch,
                f"--stripped={stripped}",
                *scopes,
                f"--output={pinned}",
                f"--report={report}",
                str(source),
            ]
        )
        sys.stdout.write(ran.stdout)
        if ran.returncode != 0:
            sys.stderr.write(ran.stderr)
            return 1 if ran.returncode == 1 else 2
        written = pin_report_pb2.PinReport.FromString(report.read_bytes())
        print(
            "Drawing the pinned diagram at the build's limits, to confirm that it draws "
            "the same cell ...",
            flush=True,
        )
        try:
            confirmed = replace(
                layout, diagram=replace(layout.diagram, path=pinned)
            ).drawn(params, pdk, children)
        except ValueError as error:
            print(
                f"The pinned diagram fails at the build's limits, so {args.source} is "
                f"left as it was:\n{error}",
                file=sys.stderr,
            )
            return 1
        print(f"Free, at the raised limits: {work_words(free.lowered.work)}.")
        print(f"Pinned, at the build's limits: {work_words(confirmed.lowered.work)}.")
        if free.choices[:-1]:
            print(
                "(The block's own lowering's work: each subcell's own lowering draws "
                "apart, and reports none.)"
            )
        same = free.library.SerializeToString(
            deterministic=True
        ) == confirmed.library.SerializeToString(deterministic=True)
        if not same:
            print(
                "The pinned diagram draws another cell than the free lowering, "
                f"{unlike(free.library, confirmed.library)}, so {args.source} is left "
                "as it was.",
                file=sys.stderr,
            )
            return 1
        print("The pinned diagram draws the same cell.")
        if source.read_text() != text:
            print(
                f"{args.source} changed since the run read it, so the pins, of the text "
                "that it read, aren't written: run again.",
                file=sys.stderr,
            )
            return 1
        new = pinned.read_text()
        if new == text:
            print(f"{args.source} holds these pins already.")
            return 0
        source.write_text(new)
        print(f"Wrote {args.source}: {len(written.pinned)} pins under `{args.when}`.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
