# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A drawer's command lines in a tool's process held to the build's: a
layout drawn by its drawer (drawers/diagram_drawer.py's `DiagramLayout`,
drawers/script_drawer.py's `ScriptLayout`), its drawing program a
stand-in that records each line that it is given and runs the program on
it, at the parameters, on the PDK and with the children's cells that the
build's own line gives, each line then held to the build's drawing's of
the same subcell or of the block, which the layout's drawing lines hold
(ledare/layout/draw/drawing_lines.py, `lines_of`): the same words in the
same order, but for the files that they name, which each draws in a
directory of its own; and the block's cells that the drawer drew held to
the build's, byte for byte, and the cell that it gives (`__call__`) the
build's cells. So the line that a drawer writes in Python can't drift from
layout.bzl's (proposals/done/layout_in_rust.md, step 7c-1). And no line of the
build's, the block's own drawing's or a subcell's of any level, gives the
drawing program its flags of the lowering's limits, which a tool or a test
gives it (drawers/diagram_drawer.py's `limit_words`), so that a build's
lowering is at a build's limits (decisions/routing.md, "Budget the metric
solve's work in CP-SAT's deterministic time and its conflicts, ..."), nor
its failure's record (`--failure`), which a caller in a tool's or a test's
process asks for, so that a build writes nothing of a refused layout, where
`finish` refuses it, that the record's caller has written, nor the request
that placed its rows again (`--placed-again`), which such a caller places
again.

    drawer_lines <the layout's drawing_lines manifest> \\
        <its layout_reference> <its cells>
"""

from __future__ import annotations

import dataclasses
import shlex
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import cell_pb2, physical_interface_pb2, references
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.draw import drawing_lines
from ledare.layout.drawers.diagram_drawer import DiagramLayout, limit_words
from ledare.layout.drawers.script_drawer import ScriptLayout
from ledare.layout.routing.lowering.results import Limits
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2

# The test's arguments: the layout's drawing lines' manifest, its reference's
# file and the cells that its layout action drew, each an rlocation path.
_ARGUMENTS: list[str] = []


# The flags whose values name files, by their names, held without them:
# the variant's files, the diagram or the script, what the steps before the
# drawing wrote, and what the drawing writes. Any other flag is held with
# its value, whatever it holds (Sol's re-check of commit d5eedcf6d).
_FILES = frozenset(
    {
        "--descriptors",
        "--pdk-descriptors",
        "--parameters-text",
        "--parameters",
        "--circuit-in",
        "--images",
        "--pdk-descriptor",
        "--schematic-bindings",
        "--diagram",
        "--script",
        "--part",
        "--declarations",
        "--statements",
        "--rows",
        "--expanded",
        "--subcells",
        "--subcell-cells",
        "--subcell-bindings",
        "--gds",
        "--cells",
        "--drawing",
        "--drawing-bindings",
        "--drawn-circuit",
        "--circuit",
        "--choices",
        "--drawn",
        "--lowered-rows",
    }
)

# The in-process caller's own flags, where the program writes its failure
# (draw_failure.proto) and the request that placed its rows again, which no
# build's line holds.
_OWN = ("--failure", "--placed-again")


def normal(line: list[str]) -> list[str]:
    """`line`'s words but for the files that they name: a flag of a file's
    by its name alone (`_FILES`), a child's cells by the child's target, a
    callee's by its def's name, its part's directory's; the in-process
    caller's own flag left out; and every other word as it is, a flag's
    value held whatever it holds (commit d5eedcf6d, and its
    re-check)."""
    found = []
    for word in line:
        flag, equals, value = word.partition("=")
        if flag in _OWN:
            continue
        if flag == "--child-cells" and equals:
            found.append(f"{flag}={value.rpartition('|')[0]}")
        elif flag == "--child-binding" and equals:
            if value.startswith("checked|"):
                parts = value.split("|", 4)
                if len(parts) == 5:
                    found.append(
                        f"{flag}=checked|{parts[1]}|<interface>|<identity>|{parts[4]}"
                    )
                else:
                    found.append(word)
            else:
                found.append(word)
        elif flag == "--callee" and equals:
            found.append(f"{flag}={Path(value.partition('|')[0]).parent.name}")
        elif flag == "--callee-bindings" and equals:
            found.append(f"{flag}={value.partition('=')[0]}")
        elif equals and flag in _FILES:
            found.append(flag)
        else:
            found.append(word)
    return found


def keyed(lines: list[list[str]]) -> dict[str, list[str]]:
    """Each of `lines` by what it draws: a subcell's by its def's name, its
    part's directory's (`--part`), and the block's own by "" (none)."""
    found: dict[str, list[str]] = {}
    for line in lines:
        part = [w.removeprefix("--part=") for w in line if w.startswith("--part=")]
        found[Path(part[0]).parent.name if part else ""] = normal(line)
    return found


def recorder(program: str, directory: Path) -> Path:
    """A stand-in for the drawing program, in `directory`, that writes each
    line that it is given into `directory`'s `lines`, a word a line, a file
    a run, numbered in their order, runs `program` on it, and copies the
    cells that the run wrote (`--cells`) into `directory`'s `cells`, under
    the run's number, exiting as the program exits where it fails. The
    number is read by the shell's arithmetic, as BSD's `wc`, macOS's, pads
    its count with spaces, which would name the file " 0" and not "0"."""
    lines, cells = directory / "lines", directory / "cells"
    lines.mkdir()
    cells.mkdir()
    stand_in = directory / "draw"
    stand_in.write_text(
        "#!/bin/sh\n"
        f"n=$(($(ls {shlex.quote(str(lines))} | wc -l)))\n"
        f"printf '%s\\n' \"$@\" > {shlex.quote(str(lines))}/$n\n"
        f'{shlex.quote(program)} "$@" || exit $?\n'
        'for word in "$@"; do\n'
        '  case "$word" in --cells=*) '
        f'cp "${{word#--cells=}}" {shlex.quote(str(cells))}/$n;; esac\n'
        "done\n"
    )
    stand_in.chmod(0o755)
    return stand_in


def children_given(line: list[str]) -> ChildCells:
    """The children's cells that the build's line, `line`, gives, a
    `--child-cells` each, "<target>|<cells>": each child's Library by its
    module, from "<target>'s layout", as a row of cells finds it
    (`ChildCell.of_library`), cut at the last `|`, as the programs cut it.
    Refused as stick_layout.py's `children_of` refused them, and the drawing
    program refuses them (draw_inputs.rs, `children_of`): a ValueError for
    an argument of no target or no path, and for cells that hold a
    subcell's cell, which a child's own layout flattens (Sol's review of
    Commit 6597fdc5c)."""
    bindings: list[
        tuple[
            str | None,
            str,
            physical_interface_pb2.PhysicalInterface | None,
            physical_interface_pb2.ExpectedInterfaceIdentity | None,
        ]
    ] = []
    for word in line:
        if not word.startswith("--child-binding="):
            continue
        given = word.removeprefix("--child-binding=")
        if given.startswith("legacy|"):
            parts = given.split("|", 2)
            if len(parts) == 3 and parts[2]:
                bindings.append((parts[1] or None, parts[2], None, None))
                continue
        elif given.startswith("checked|"):
            parts = given.split("|", 4)
            if len(parts) == 5 and parts[2] and parts[3] and parts[4]:
                bindings.append(
                    (
                        parts[1] or None,
                        parts[4],
                        physical_interface_pb2.PhysicalInterface.FromString(
                            Path(parts[2]).read_bytes()
                        ),
                        physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
                            Path(parts[3]).read_bytes()
                        ),
                    )
                )
                continue
        raise ValueError(
            f"--child-binding={given}: give legacy|<field>|<target_label> or "
            "checked|<field>|<interface>|<expected_identity>|<target_label>"
        )
    found = []
    cell_index = 0
    for word in line:
        if not word.startswith("--child-cells="):
            continue
        given = word.removeprefix("--child-cells=")
        target, bar, path = given.rpartition("|")
        if not bar or not target or not path:
            raise ValueError(
                f"--child-cells={given}: give a child's target and its cells, "
                "<target>|<path>"
            )
        library = cell_pb2.Library.FromString(Path(path).read_bytes())
        held = [
            c.name
            for c in library.cells
            if c.HasField("geometry") and c.geometry.subcell
        ]
        if held:
            raise ValueError(
                f"--child-cells={given}: its cells hold a subcell's cell, "
                f"{', '.join(held)}, which a child's own layout flattens: give the "
                "cells that the child's layout drew"
            )
        field_name: str | None = None
        target_label: str | None = None
        iface: physical_interface_pb2.PhysicalInterface | None = None
        expected: physical_interface_pb2.ExpectedInterfaceIdentity | None = None
        if cell_index < len(bindings):
            field_name, target_label, iface, expected = bindings[cell_index]
        cell_index += 1
        found.append(
            ChildCell.of_library(
                library,
                f"{target}'s layout",
                field=field_name,
                target_label=target_label,
                physical_interface=iface,
                expected_identity=expected,
            )
        )
    if bindings and len(bindings) != cell_index:
        raise ValueError(
            f"--child-binding count ({len(bindings)}) does not match "
            f"--child-cells count ({cell_index})"
        )
    return ChildCells(found)


# The drawing program's flags of the lowering's limits, each of those that a
# drawer gives it (`limit_words`, the workers where not one).
_LIMITS = tuple(w.partition("=")[0] for w in limit_words(Limits(1.0, 1, 1.0, 2)))


class DrawerLinesTest(unittest.TestCase):
    def test_no_drawing_of_the_build_is_given_a_tools_own_flags(self) -> None:
        # Every line of the layout's drawings, the block's own and each
        # subcell's of each level, as its actions ran them: none names one
        # of the flags of the lowering's limits, nor the failure's record,
        # as `--name` or `--name=value`.
        found = runfiles.Create()
        assert found is not None
        manifest = Path(found.Rlocation(_ARGUMENTS[0]) or _ARGUMENTS[0])
        built = drawing_lines.lines_of(manifest, found)
        self.assertEqual(len(_LIMITS), 4)
        # The block's own line at least; each subcell's of a layout that has
        # subcells, as cut_nested's and drawn_nested's have.
        self.assertTrue(built and built[0], "the block's own drawing's line")
        for line in built:
            given = [w for w in line if w.partition("=")[0] in (*_LIMITS, _OWN)]
            self.assertEqual(given, [], line)

    def test_each_drawing_is_given_the_builds_line(self) -> None:
        found = runfiles.Create()
        assert found is not None
        manifest, given, cells = (Path(found.Rlocation(a) or a) for a in _ARGUMENTS)
        built = drawing_lines.lines_of(manifest, found)
        block = built[0]
        (reference,) = [
            w.removeprefix("--layout=")
            for w in given.read_text().splitlines()
            if w.startswith("--layout=")
        ]

        def locate(path: str) -> Path:
            located = found.Rlocation(path)
            assert located is not None, path
            return Path(located)

        layout = references.resolve(reference, locate)
        (pdk_name,) = [
            w.removeprefix("--pdk=") for w in block if w.startswith("--pdk=")
        ]
        (pdk_descriptor,) = [
            w.removeprefix("--pdk-descriptor=")
            for w in block
            if w.startswith("--pdk-descriptor=")
        ]
        pdk = pdk_lib.Pdk(pdk_pb2.Pdk.FromString(Path(pdk_descriptor).read_bytes()))
        (parameters_file,) = [
            w.removeprefix("--parameters=")
            for w in block
            if w.startswith("--parameters=")
        ]
        parameters = layout.schematic.parameters_type.FromString(
            Path(parameters_file).read_bytes()
        )
        children = children_given(block)
        with tempfile.TemporaryDirectory() as directory:
            work = Path(directory)
            if isinstance(layout, DiagramLayout):
                assert layout.programs.draw is not None
                stand_in = recorder(str(layout.programs.draw), work)
                drawer = dataclasses.replace(
                    layout, programs=dataclasses.replace(layout.programs, draw=stand_in)
                )
            else:
                assert isinstance(layout, ScriptLayout)
                assert layout.draw_program is not None
                stand_in = recorder(str(layout.draw_program), work)
                drawer = dataclasses.replace(layout, draw_program=stand_in)
            given = drawer(parameters, pdk, children)
            runs = range(len(list((work / "lines").iterdir())))
            recorded = [
                (work / "lines" / str(n)).read_text().splitlines() for n in runs
            ]
            # The block's own drawing, the last.
            drawn = (work / "cells" / str(runs[-1])).read_bytes()
        self.assertEqual(len(built), len(recorded))
        self.assertEqual(keyed(built), keyed(recorded))
        built_cells = cells.read_bytes()
        self.assertTrue(
            drawn == built_cells, "the block's cells differ from the build's"
        )
        # And the cell that the drawer gives, of those cells (Sol's review of
        # Commit d5eedcf6d).
        self.assertEqual(
            given.library(pdk_name), cell_pb2.Library.FromString(built_cells)
        )


if __name__ == "__main__":
    _ARGUMENTS[:] = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
