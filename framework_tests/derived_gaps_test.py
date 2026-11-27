"""Rows with derived gaps draw the cells that they draw stated.

A layout's gaps between its native rows that it leaves to the lowering
(`auto`, `at_least`) widen to the room that its routing needs, the
lowering's solve deciding them with its vias' cuts, so that the layout
draws what its gaps draw stated, and what they and its vias' cuts draw
stated as chosen (decisions/routing.md, "A gap between native
rows is pinned, or at least a value, ...", "The lowering makes room for a
second cut at every via ..."). This test holds the blocks' layouts whose
rows' gaps derive to it (`LAYOUTS`): it draws each from its parameters
library's parameters, as the layout action does, a block that draws from
its stick diagram from the diagram that its arguments give, and a block
that draws from its procedural layout from the script that they give, in
the test's process as a tool draws it, by the build's steps, the drawing
program's drawing among them (ledare/layout/stick/diagram.py's
`DiagramLayout`, procedural/script_layout.py's `ScriptLayout`); then
again with the gaps that the first drawing's lowering stood the rows at
pinned in the rows' declarations (ledare/layout/routing/derived_gaps.py,
`pinned_declarations`), and again with the rooms of its vias' cuts and
its open orders and sides stated too as its lowering reported them
pinned (`chosen`, routing/pins.py's `pinning`: `two_cuts`, and
`single_cuts` at the vias that the solve took one cut at, but at those
that the block states itself, `order`, and `side`), and with those rooms
alone stated, the gaps and the orders left to the lowering, each by the
same steps with the program's data edited between them
(stick/edited_steps.py and procedural/edited_steps.py,
`drawn_with_test_edits`, which places a script's rows again from the
host's declarations); and compares the cells, byte for byte as the action
writes them, the gaps where each placed the rows, and the orders that the
lowerings took. And it holds the lowering of
the first drawing to the wire length and the bounded edges' reach that its
decide pass reached at its own point, but for the layouts that
`LEVELS_UNLIKE` lists, which it holds to the list both ways, and each
node to that pass's point, with no exception, as the program writes what
its lowering drew (`--drawn`, `DrawnLayout.lowered`). No layout here has
subcells, whose lowerings the program writes nothing of beside the
block's, and the edited drawings refuse them.

It and the cases' derived_gaps_test, on Ledare's cases on Stick,
complement each other, and `//ledare/...` doesn't run this one: an
order that the lowering kept from nearer rows moved a frames case's cells
where no block's cells moved, though it added orders to the low-offset
OTA's on sky130A, which this test compares; and one kept differently moved
the current DAC's cells on sky130A where no fixture's moved.

    derived_gaps_test [--diagram=<package>:<rlocation>:<rlocation> ...]
        [--script=<package>:<name>:<rlocation>:<rlocation> ...]
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --script-layout=<rlocation>
        --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import importlib
import sys
import unittest
from dataclasses import dataclass, replace
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout.procedural import edited_steps as script_edits
from ledare.layout.procedural import script_layout
from ledare.layout.routing.derived_gaps import (
    Drawing,
    chosen,
    compared,
    levels_unlike,
    orders_taken,
    pinned_declarations,
    pinned_gaps,
    points_decided,
    points_unlike,
    ways_taken,
)
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.stick import diagram
from ledare.layout.stick import edited_steps as diagram_edits
from ledare.layout.stick.edited_steps import TestEdits
from ledare.pdk import pdk as pdk_lib
from tools.python import sharded_unittest


@dataclass(frozen=True)
class Target:
    """A block's or a variant's layout on a PDK: its name, its block's
    schematic generator (module:function) and its parameters library
    (module), and where it draws from its stick diagram, the package whose
    diagram the test's arguments give (`diagram`), or where it draws from
    its procedural layout, the name of the block whose script they give
    (`script`)."""

    name: str
    pdk: str
    generator: str
    parameters: str
    diagram: str = ""
    script: str = ""


def _layouts(
    package: str, generator: str, *names: str, pdks: tuple[str, ...] = ()
) -> list[Target]:
    found = pdks or ("gf180mcuD", "sky130A")
    return [
        Target(
            name,
            pdk,
            f"blocks.{generator}",
            f"blocks.{package}.{name}_parameters",
        )
        for name in names
        for pdk in found
    ]


def _diagrams(package: str, *names: str, pdks: tuple[str, ...] = ()) -> list[Target]:
    """`_layouts`'s, of a block that draws from its stick diagram, whose
    schematic generator is blocks.<package>.<package>'s <package>."""
    return [
        replace(t, diagram=package)
        for t in _layouts(package, f"{package}.{package}:{package}", *names, pdks=pdks)
    ]


def _scripts(package: str, *names: str, schematic: str) -> list[Target]:
    """`_layouts`'s, of a block that draws from its procedural layout, of
    the schematic generator blocks.<package>.<schematic>'s <schematic>."""
    return [
        replace(t, script=t.name)
        for t in _layouts(package, f"{package}.{schematic}:{schematic}", *names)
    ]


# Every block's and variant's layout whose rows' gaps derive: the blocks
# that draw from their stick diagrams, the current DAC, the current mirror,
# the double tail, the folded cascode, the inverter, the Miller OTA, the
# mirror bank, the OTA, the low-offset OTA, the power switch, the
# preamplifier, the resistor-load preamplifier and the StrongARM
# (`_diagrams`), the folded cascode in a group of its own, as its draws take
# a group's time, inverter_x3 among the inverter's, the buffer's: their
# rows' declarations hold the gaps that `pinned_declarations` pins, and the
# test's arguments in BUILD.bazel give their diagrams; and the double tail's
# procedural layout (`_scripts`), whose script the arguments give, its
# host's declarations pinned alike. The
# buffer's and the
# DAC comparator's own cells place their children's cells and no rows of
# their own, which inverter_x3's and the StrongARM's entries cover. A new
# block's layout of such rows goes here, in a group: each group is a class,
# which the test's shards deal one each, and they are balanced by the draws'
# times (BUILD.bazel).
LAYOUTS: dict[str, list[Target]] = {
    "A": [
        *_diagrams("current_dac", "current_dac", pdks=("gf180mcuD",)),
        *_diagrams("preamp", "preamp", pdks=("gf180mcuD",)),
        *_diagrams("power_switch", "power_switch"),
        *_diagrams("inverter", "inverter"),
        *(
            replace(t, diagram="inverter")
            for t in _layouts("buffer", "inverter.inverter:inverter", "inverter_x3")
        ),
    ],
    "B": [
        *(
            replace(t, diagram="ota_low_offset")
            for t in _layouts("ota", "ota.ota:ota", "ota_low_offset")
        ),
        *_diagrams("miller_ota", "miller_ota", pdks=("sky130A",)),
        *_diagrams("double_tail", "double_tail"),
    ],
    "C": [
        *_diagrams("current_dac", "current_dac", pdks=("sky130A",)),
        *_diagrams("miller_ota", "miller_ota", pdks=("gf180mcuD",)),
        *_diagrams("mirror_bank", "mirror_bank", pdks=("sky130A",)),
        *_diagrams("ota", "ota", "ota_fast"),
    ],
    "D": [
        *_diagrams("resistor_preamp", "resistor_preamp", pdks=("sky130A",)),
        *_diagrams("mirror_bank", "mirror_bank", pdks=("gf180mcuD",)),
        *_diagrams("strongarm", "strongarm", "strongarm_four_tracks"),
        *_scripts("double_tail", "double_tail_procedural", schematic="double_tail"),
        *_diagrams(
            "current_mirror",
            "current_mirror",
            "current_mirror_length0p9",
            "current_mirror_length1p1",
            "current_mirror_ratio1",
            "current_mirror_width3p6",
            "current_mirror_width4p4",
        ),
    ],
    "E": [*_diagrams("folded_cascode", "folded_cascode", pdks=("gf180mcuD",))],
}

# The layouts that draw other cells at their gaps stated than at their
# derived ones, each with why and how its cells differ, which the test
# holds them to, so that an entry goes once its layout draws the same.
UNLIKE: dict[tuple[str, str], tuple[str, str]] = {}


# The layouts whose drawings stand at another wire length or bounded edges'
# reach than their decide passes reached at their own points, by layout and
# PDK, each lowering's two differences in nm, the drawing's less the decide
# pass's, in the order lowered (`levels_unlike`), which the test holds them
# to both ways: an entry goes once its layout's passes agree, and a layout
# whose passes come to differ is listed. None is: the draw pass holds the
# bounds that the decide pass read before its solve, a landing's by native
# metal and a via's rooms of its end pads, where reading them again on the
# rows as placed drew shorter wires than the decide passes proved least:
# the landings' bounds in the current DAC on gf180mcuD and inverter_x3 and
# the procedural double tail on sky130A, by 60, 75 and 150 nm, and the
# rooms in the folded cascode, by 13,145 nm
# (docs/proposals/done/lowering_objective.md, "What the passes disagree on",
# step 2).
LEVELS_UNLIKE: dict[tuple[str, str], tuple[tuple[int, int], ...]] = {}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Diagrams:
    """From the test's arguments: each block's stick diagram and the
    descriptor set of its code's protos, by package, and Stick's programs
    and the drawing program; and each block's procedural layout and its
    code's descriptor set, by the block's name and with its package, and
    the host."""

    files: dict[str, tuple[Path, Path]] = {}
    programs: diagram.Programs
    scripts: dict[str, tuple[str, Path, Path]] = {}
    host: Path


Drawer = diagram.DiagramLayout | script_layout.ScriptLayout


def _edited(
    drawer: Drawer, params: Message, pdk: pdk_lib.Pdk, edits: TestEdits
) -> diagram.DrawnLayout:
    """``drawer``'s layout drawn by the build's steps with ``edits`` of the
    program's data between them (`drawn_with_test_edits`)."""
    if isinstance(drawer, script_layout.ScriptLayout):
        return script_edits.drawn_with_test_edits(drawer, params, pdk, edits)
    return diagram_edits.drawn_with_test_edits(drawer, params, pdk, edits)


def _drawing(drawn: diagram.DrawnLayout) -> Drawing:
    """``drawn`` as `compared` reads it: its cells, the rows that it drew
    on and what its lowering chose."""
    return Drawing(drawn.library, drawn.native_rows, (drawn.lowered.choices,))


def _drawer(target: Target) -> Drawer:
    """What draws ``target``: its diagram or its procedural layout, drawn in
    the test's process as a tool draws it, by the drawing program. No
    block's layout is Python's since the resistor-load preamplifier's port,
    the last picture's (proposals/done/stick_blocks.md, step 5)."""
    if target.script:
        package, file, descriptors = _Diagrams.scripts[target.script]
        processes = importlib.import_module(target.parameters).PROCESSES
        return script_layout.ScriptLayout(
            diagram.schematic_generator(target.generator),
            diagram.Diagram(
                file,
                descriptors,
                tuple(processes),
                f"//blocks/{package}:{target.script}",
                script=True,
            ),
            _Diagrams.host,
            draw_program=_Diagrams.programs.draw,
        )
    assert target.diagram, f"{target.name}: no diagram or script draws it"
    file, descriptors = _Diagrams.files[target.diagram]
    processes = importlib.import_module(target.parameters).PROCESSES
    return diagram.DiagramLayout(
        diagram.schematic_generator(target.generator),
        diagram.Diagram(
            file,
            descriptors,
            tuple(processes),
            f"//blocks/{target.diagram}:{target.name}",
        ),
        _Diagrams.programs,
    )


class DerivedGapsTest(unittest.TestCase):
    """A group of layouts, each drawn at its derived gaps and at them
    stated."""

    group: str

    def test_draw_the_cells_that_their_gaps_draw_stated(self) -> None:
        for target in LAYOUTS[self.group]:
            with self.subTest(layout=target.name, pdk=target.pdk):
                self._check(target)

    def _check(self, target: Target) -> None:
        drawer = _drawer(target)
        pdk = pdk_lib.load(target.pdk)
        params = importlib.import_module(target.parameters).parameters(target.pdk)
        derived = drawer.drawn(params, pdk)
        drawn = (derived.lowered,)
        # The lowering draws at its decide pass's wire length and bounded
        # edges' reach, but for the layouts that `LEVELS_UNLIKE` lists, each
        # with its differences; and the decide pass of a layout whose rows'
        # gaps derive solves.
        self.assertTrue(
            any(d.decided is not None for d in drawn),
            f"{target.name}: no decide pass solved",
        )
        self.assertEqual(
            levels_unlike(drawn),
            LEVELS_UNLIKE.get((target.name, target.pdk), ()),
            f"{target.name} on {target.pdk}: its drawings' wire length and "
            "bounded edges less its decide passes', where they differ: update "
            "LEVELS_UNLIKE",
        )
        # And draws each node at its decide pass's point, with no exception
        # (docs/proposals/done/lowering_objective.md, "The invariant").
        self.assertGreater(points_decided(drawn), 0, target.name)
        self.assertEqual(
            points_unlike(drawn),
            (),
            f"{target.name} on {target.pdk}: nodes drawn elsewhere than at "
            "their decide passes' points",
        )
        native = derived.native_rows
        pins = chosen((derived.lowered.choices,))
        derived_gaps = pinned_gaps(pins, native)
        self.assertTrue(
            derived_gaps.free,
            f"{target.name} pins every gap between its rows: take it out of LAYOUTS",
        )

        def pinned_rows(declared: Declarations) -> Declarations:
            return pinned_declarations(declared, derived_gaps)

        pinned = _edited(drawer, params, pdk, TestEdits(declarations=pinned_rows))
        result = compared(_drawing(derived), _drawing(pinned), pdk.name)
        # The gaps as stated stand where the derived ones did.
        self.assertEqual(result.stated_gaps, replace(derived_gaps, free=False))
        self.assertTrue(result.same_orders, "the solve took other orders")
        expected = UNLIKE.get((target.name, target.pdk))
        if expected is None:
            self.assertTrue(
                result.same_cells,
                f"{target.name} draws other cells at its derived gaps than at "
                f"those gaps stated, {derived_gaps}: {result.unlike}",
            )
        else:
            self.assertFalse(
                result.same_cells,
                f"{target.name} draws the same cells at its gaps stated now: "
                "take it out of UNLIKE",
            )
            # The cell's name holds its circuit's hash.
            self.assertEqual(
                result.unlike,
                expected[1].replace(f"{target.name}_<hash>", derived.cell.name),
            )
            return
        # And with the rooms of the vias' cuts that the solve chose stated
        # too, each group's whole, and the open orders and sides that it
        # took, as reported (`chosen`): every open choice of the lowering's
        # as full auto chose it, which draws the same cell
        # (proposals/done/lowering.md, "The lockfile", the invariant), the sides
        # among them, which the decide pass decides once
        # (docs/proposals/done/lowering_objective.md, step 3).
        fixed = _edited(
            drawer,
            params,
            pdk,
            TestEdits(declarations=pinned_rows, statements=pins.statements),
        )
        result = compared(_drawing(derived), _drawing(fixed), pdk.name)
        self.assertTrue(
            result.same_cells,
            f"{target.name} draws other cells with its gaps and its vias' cuts "
            f"stated as chosen, {derived_gaps}: {result.unlike}",
        )
        self.assertEqual(
            ways_taken((fixed.lowered.choices,)), ways_taken((derived.lowered.choices,))
        )
        # And with those rooms stated alone, the gaps and the orders left to
        # the lowering, as a block that pins its rooms does: the same cell,
        # by the same orders.
        alone = _edited(drawer, params, pdk, TestEdits(statements=pins.rooms))
        result = compared(_drawing(derived), _drawing(alone), pdk.name)
        self.assertTrue(
            result.same_cells,
            f"{target.name} draws other cells with its vias' cuts alone stated "
            f"as chosen: {result.unlike}",
        )
        self.assertEqual(
            orders_taken((alone.lowered.choices,)),
            orders_taken((derived.lowered.choices,)),
        )


class LevelsUnlikeTest(unittest.TestCase):
    def test_each_listed_layout_is_drawn(self) -> None:
        # So that an entry of a layout that `LAYOUTS` no longer draws
        # shows, as no group's test reads it.
        drawn = {(t.name, t.pdk) for targets in LAYOUTS.values() for t in targets}
        self.assertLessEqual(set(LEVELS_UNLIKE), drawn)


for _group in LAYOUTS:
    globals()[f"DerivedGaps{_group}"] = type(
        f"DerivedGaps{_group}", (DerivedGapsTest,), {"group": _group}
    )
del DerivedGapsTest


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument(
        "--diagram",
        action="append",
        default=[],
        help="<package>:<diagram rlocation>:<code descriptors rlocation>",
    )
    p.add_argument(
        "--script",
        action="append",
        default=[],
        help="<package>:<block>:<script rlocation>:<code descriptors rlocation>",
    )
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--script-layout", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    for given in args.diagram:
        package, file, descriptors = given.split(":")
        _Diagrams.files[package] = (_runfile(file), _runfile(descriptors))
    for given in args.script:
        package, name, file, descriptors = given.split(":")
        _Diagrams.scripts[name] = (package, _runfile(file), _runfile(descriptors))
    _Diagrams.host = _runfile(args.script_layout)
    _Diagrams.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    sharded_unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
