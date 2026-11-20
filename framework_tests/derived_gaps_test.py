"""Rows with derived gaps draw the cells that they draw stated.

A layout's gaps between its native rows that it leaves to the lowering
(`auto`, `at_least`) widen to the room that its routing needs, the
lowering's solve deciding them with its vias' cuts, so that the layout
draws what its gaps draw stated, and what they and its vias' cuts draw
stated as chosen (decisions/authored_routing.md, "A gap between native
rows is pinned, or at least a value, ...", "The lowering makes room for a
second cut at every via ..."). This test holds the blocks' layouts whose
rows' gaps derive to it (`LAYOUTS`): it draws each from its parameters
library's parameters, as the layout action does, a block that draws from
its stick diagram from the diagram that its arguments give, in the test's
process as a tool draws it (ledare/layout/stick/diagram.py,
`DiagramLayout`), whose rows the framework places by the same
`place_rows` or `place_frames`, and a block that draws from its
procedural layout from the host's outputs at the parameters, on rows that
the test places by `place_rows` as the drawing step does (`_Script`),
then again with the gaps
that the first draw derived pinned in its `place_rows` or `place_frames`
(derived_gaps.py in ledare/layout/routing/pictures), where its
lowerings reported that they stood the rows, and again with the rooms of
its vias' cuts and its open orders stated too as its lowerings reported
them pinned (`chosen`, routing/pins.py's `pinning`: `two_cuts`, and
`single_cuts` at the vias that the solve took one cut at, but at those
that the block states itself, and `order`), and with those rooms alone
stated, the gaps and the orders left to the lowering, and compares the
cells,
byte for byte as the action writes them, the gaps where each placed the
rows, and the orders that `draw` completed. The folded cascode's layout,
which states its rooms, is drawn open against them in a shard of its own.

It and that package's derived_gaps_test, on Ledare's picture fixtures,
complement each other, and `//ledare/...` doesn't run this one: an
order that `draw` kept from nearer rows moved a frames fixture's cells
where no block's cells moved, though it added orders to the low-offset
OTA's on sky130A, which this test compares; and one kept differently moved
the current DAC's cells on sky130A where no fixture's moved.

    derived_gaps_test [--diagram=<package>:<rlocation>:<rlocation> ...]
        [--script=<package>:<name>:<rlocation>:<rlocation> ...]
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --script-layout=<rlocation>
"""

from __future__ import annotations

import argparse
import importlib
import sys
import unittest
from dataclasses import dataclass, replace
from pathlib import Path
from unittest import mock

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.layout.layout import Layout, LayoutGenerator, TwoCuts
from ledare.layout.procedural import script_layout
from ledare.layout.routing.pictures.derived_gaps import (
    chosen,
    compared,
    orders_taken,
    pinned_gaps,
    stated,
    ways_taken,
)
from ledare.layout.stick import diagram
from ledare.layout.techniques import SingleCuts
from ledare.pdk import pdk as pdk_lib
from tools.python import sharded_unittest


@dataclass(frozen=True)
class Target:
    """A block's or a variant's layout on a PDK: its name, its layout
    generator (module:attribute) and its parameters library (module); or,
    where it draws from its stick diagram, its block's schematic generator
    (module:function) and the package whose diagram the test's arguments
    give (`diagram`); or, where it draws from its procedural layout, its
    schematic generator and the name of the block whose script they give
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


_STRONGARM = "strongarm.strongarm_layout:strongarm_layout"
_DOUBLE_TAIL = "double_tail.double_tail_layout:double_tail_layout"

# Every block's and variant's layout whose rows' gaps derive, but the folded
# cascode's, whose open draw against its pinned one is a shard of its own
# (`DerivedGapsFoldedCascode`): drawn four times, as these are, it would take
# a group's time twice over. The blocks that draw from their stick diagrams,
# the current DAC, the current mirror, the inverter, the mirror bank, the
# OTA, the power switch and the preamplifier, are here too (`_diagrams`),
# inverter_x3 among the inverter's, the buffer's: their
# rows are placed by `place_rows`, as a Python layout's are, which `stated`
# pins the gaps in, and the test's arguments in BUILD.bazel give their
# diagrams; and the double tail's procedural layout (`_scripts`), whose
# script the arguments give, its rows placed alike (`_Script`). The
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
        *_layouts(
            "ota", "ota.ota_low_offset_layout:ota_low_offset_layout", "ota_low_offset"
        ),
        *_layouts(
            "miller_ota",
            "miller_ota.miller_ota_layout:miller_ota_layout",
            "miller_ota",
            pdks=("sky130A",),
        ),
        *_layouts("double_tail", _DOUBLE_TAIL, "double_tail"),
    ],
    "C": [
        *_diagrams("current_dac", "current_dac", pdks=("sky130A",)),
        *_layouts(
            "miller_ota",
            "miller_ota.miller_ota_layout:miller_ota_layout",
            "miller_ota",
            pdks=("gf180mcuD",),
        ),
        *_diagrams("mirror_bank", "mirror_bank", pdks=("sky130A",)),
        *_diagrams("ota", "ota", "ota_fast"),
    ],
    "D": [
        *_layouts(
            "resistor_preamp",
            "resistor_preamp.resistor_preamp_layout:resistor_preamp_layout",
            "resistor_preamp",
            pdks=("sky130A",),
        ),
        *_diagrams("mirror_bank", "mirror_bank", pdks=("gf180mcuD",)),
        *_layouts("strongarm", _STRONGARM, "strongarm", "strongarm_four_tracks"),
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
}

# The layouts that draw other cells at their gaps stated than at their
# derived ones, each with why and how its cells differ, which the test
# holds them to, so that an entry goes once its layout draws the same.
UNLIKE: dict[tuple[str, str], tuple[str, str]] = {}


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Diagrams:
    """From the test's arguments: each block's stick diagram and the
    descriptor set of its code's protos, by package, and Stick's
    programs; and each block's procedural layout and its code's descriptor
    set, by the block's name and with its package, and the host."""

    files: dict[str, tuple[Path, Path]] = {}
    programs: diagram.Programs
    scripts: dict[str, tuple[str, Path, Path]] = {}
    host: Path


@dataclass(frozen=True)
class _Script:
    """A block's procedural layout, drawn from what the host writes at the
    parameters, as `ScriptLayout` draws it, but on rows that the drawing
    step's placement places (`script_layout.placed`), by `place_rows`,
    which `stated` pins the gaps in, and that the test doesn't hold to the
    host's: the host places them at the gaps that the script gives, which
    `stated` can't reach. The graph is the host's of the rows at those
    gaps, which the double tail's script writes alike at any, as it reads
    where its rows stand across alone."""

    layout: script_layout.ScriptLayout

    def draw(self, params: Message, pdk: pdk_lib.Pdk) -> Layout:
        written = self.layout.written(params, pdk)
        layout = Layout(self.layout.schematic(params, pdk), pdk)
        native = script_layout.placed(
            layout,
            params,
            written.declarations,
            written.statements,
            self.layout.script.block,
        )
        diagram.draw(layout, params, native, written.expanded, self.layout.script)
        return layout


def _drawer(
    target: Target,
) -> LayoutGenerator[Message] | diagram.DiagramLayout | _Script:
    """What draws ``target``: its layout generator, or its diagram or its
    procedural layout, drawn in the test's process as a tool draws it."""
    if target.script:
        package, file, descriptors = _Diagrams.scripts[target.script]
        processes = importlib.import_module(target.parameters).PROCESSES
        return _Script(
            script_layout.ScriptLayout(
                diagram.schematic_generator(target.generator),
                diagram.Diagram(
                    file,
                    descriptors,
                    tuple(processes),
                    f"//blocks/{package}:{target.script}",
                    script=True,
                ),
                _Diagrams.host,
            )
        )
    if target.diagram:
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
    module, _, attribute = target.generator.partition(":")
    found = getattr(importlib.import_module(module), attribute)
    assert isinstance(found, LayoutGenerator)
    generator: LayoutGenerator[Message] = found
    return generator


class DerivedGapsTest(unittest.TestCase):
    """A group of layouts, each drawn at its derived gaps and at them
    stated."""

    group: str

    def test_draw_the_cells_that_their_gaps_draw_stated(self) -> None:
        for target in LAYOUTS[self.group]:
            with self.subTest(layout=target.name, pdk=target.pdk):
                self._check(target)

    def _check(self, target: Target) -> None:
        generator = _drawer(target)
        pdk = pdk_lib.load(target.pdk)
        params = importlib.import_module(target.parameters).parameters(target.pdk)
        derived = generator.draw(params, pdk)
        native = derived.native_rows
        assert native is not None, f"{target.name} places no native rows"
        pins = chosen(derived)
        derived_gaps = pinned_gaps(pins, native)
        self.assertTrue(
            derived_gaps.free,
            f"{target.name} pins every gap between its rows: take it out of LAYOUTS",
        )
        with stated(derived_gaps) as changed:
            pinned = generator.draw(params, pdk)
        self.assertEqual(len(changed), 1, changed)
        result = compared(derived, pinned, pdk.name)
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
        # too, each group's whole, and the open orders that it took, as
        # reported (`chosen`): every open choice of the lowering's as full
        # auto chose it, which draws the same cell (proposals/lowering.md,
        # "The lockfile", the invariant).
        with stated(derived_gaps, pins.statements) as changed:
            fixed = generator.draw(params, pdk)
        self.assertEqual(len(changed), 1, changed)
        result = compared(derived, fixed, pdk.name)
        self.assertTrue(
            result.same_cells,
            f"{target.name} draws other cells with its gaps and its vias' cuts "
            f"stated as chosen, {derived_gaps}: {result.unlike}",
        )
        self.assertEqual(ways_taken(fixed), ways_taken(derived))
        # And with those rooms stated alone, the gaps and the orders left to
        # the lowering, as a block that pins its rooms does: the same cell,
        # by the same orders.
        with stated(derived_gaps, pins.rooms, pin=False) as changed:
            alone = generator.draw(params, pdk)
        self.assertEqual(len(changed), 1, changed)
        result = compared(derived, alone, pdk.name)
        self.assertTrue(
            result.same_cells,
            f"{target.name} draws other cells with its vias' cuts alone stated "
            f"as chosen: {result.unlike}",
        )
        self.assertEqual(orders_taken(alone), orders_taken(derived))


class DerivedGapsFoldedCascode(unittest.TestCase):
    """The folded cascode's layout on gf180mcuD drawn open, its statements
    of rooms dropped, then with each via's room stated as that solve chose
    it: the same rooms, cell and orders, so that its pins are what the
    solve derives (proposals/lowering.md, "The lockfile", the invariant).
    The block states the rooms that its open solve chose before the rows'
    latch-up distance was a step of the solve's (`ALONG_X`, `ALONG_Y`),
    whose cell it keeps (its README, "Single cuts"). In a shard of its own,
    as its open draw takes as long as a group of the others (BUILD.bazel)."""

    def test_its_open_solve_draws_what_its_pins_draw(self) -> None:
        module = importlib.import_module("blocks.folded_cascode.folded_cascode_layout")
        params = importlib.import_module(
            "blocks.folded_cascode.folded_cascode_parameters"
        ).parameters("gf180mcuD")
        pdk = pdk_lib.load("gf180mcuD")
        rest = tuple(s for s in module.cut_statements() if not isinstance(s, TwoCuts))
        with mock.patch.object(module, "cut_statements", lambda: rest):
            opened = module.folded_cascode_layout.draw(params, pdk)
        # Each room as reported pinned (`chosen`), none of one cut.
        rooms = chosen(opened).rooms
        self.assertEqual([r for r in rooms if isinstance(r, SingleCuts)], [])
        with mock.patch.object(module, "cut_statements", lambda: (*rooms, *rest)):
            pinned = module.folded_cascode_layout.draw(params, pdk)
        result = compared(opened, pinned, pdk.name)
        self.assertTrue(result.same_cells, result.unlike)
        self.assertEqual(orders_taken(pinned), orders_taken(opened))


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
    )
    sharded_unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
