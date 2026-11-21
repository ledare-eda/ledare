"""Tests generate.py, a block's layout action, and the checks that read
what it writes rather than drawing the layout again: that it writes the
golden test's Drawing of the layout as the golden test would draw it, the
cells and the circuit; that the golden test's entry read from those files
is the one that it would draw, and the matching test's report from the
cells the one from the drawn cell; and that a layout that can't be drawn
fails the action, saying whose. A parent in Python places the cells given
to it, and fails without them, naming the instance. Of Ledare's shared
chain, a parent drawn from its stick diagram, the same: what its build's
draw step wrote (layout/stick/stick_layout.py, which writes as
`generate.write` does) and how it placed its children's cells, against the
diagram drawn here."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path
from typing import cast
from unittest import mock

from google.protobuf.message import Message

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import (
    block_golden,
    cell_pb2,
    generate,
    golden,
    golden_pb2,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import Drawer
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import (
    Layout,
    LayoutError,
    LayoutGenerator,
    layout,
    row,
    tap,
)
from ledare.layout.routing import graph_texts
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import moderate_match
from ledare.schematic.schematic import Netlist, generator, ground, inp, out, supply
from ledare.signoff.matching import matching, matching_report_pb2
from ledare.tests.chain_fixture import testing
from ledare.tests.chain_fixture.chain_fixture_pb2 import (
    ChainParameters,
    StageParameters,
)

_PDKS = ("gf180mcuD", "sky130A")
_PORTS = [inp("a"), out("y"), supply("vdd"), ground("vss")]


@generator(parameters=units_pb2.Length, ports=_PORTS)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    core = pdk.device_class("core")
    width, length = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * width, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=width, l=length), d="y", g="a", s="vss", b="vss")


@layout(schematic=inverter)
def inverter_layout(p: units_pb2.Length, layout: Layout) -> None:
    draw_inverter(layout)


@generator(
    parameters=units_pb2.Length,
    ports=[inp("inp"), inp("inn"), out("outn"), out("outp"), ground("vss")],
)
def pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A pair, M1 and M2, of one finger `p` wide each, a group at
    moderate, sharing their source."""
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.length_nm(p), l=500)
    for name, d, g in (("M1", "outn", "inp"), ("M2", "outp", "inn")):
        netlist.add(name, nmos, d=d, g=g, s="vss", b="vss")
    netlist.add_intents(*moderate_match(("M1", "M2")))


# The gates' and the drains' pins on m2 to the left and right edges, and
# the sources strapped to the tap's rail, the first strap vss's pin
# (testdata/generate_pair.txtpb).
PAIR = Path(__file__).parent / "testdata" / "generate_pair.txtpb"


@layout(schematic=pair)
def pair_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The pair side by side in one row, above its tap, routed from
    `PAIR`."""
    layout.place_rows(row("M1 M2", name="pair", sd="down"), tap("vss", name="ground"))
    graph_texts.drawn(layout, PAIR)


@layout(schematic=inverter)
def broken_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter without the tap of its NMOS's bulk, which `place_rows`
    refuses."""
    layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
    )


@generator(parameters=units_pb2.Length, ports=_PORTS)
def placed(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter `p` wide, placed by a parent."""
    netlist.add("X1", inverter(p, pdk), a="a", y="y", vdd="vdd", vss="vss")


@layout(schematic=placed)
def placed_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The cell that the inverter's own layout drew, given to the parent,
    placed by `Cell.place`, its pins the parent's."""
    x1 = layout.cell.place(
        "X1", layout.children.cell("X1", layout.schematic.instance("X1"), layout.pdk)
    )
    for pin in x1.pins():
        layout.add(pin.layer, pin.rect, pin.net)
        layout.pin(pin.net, pin.layer, pin.rect)


def _children(directory: Path, pdk: str) -> list[str]:
    """The arguments that give `placed_layout`'s action its child's cells,
    as the build gives a parent's: the inverter's at 2 um, drawn by its own
    layout here, as its own action would draw it, written into
    `directory` as `child_cells.binpb`."""
    parameters = directory / "child.txtpb"
    parameters.write_text("um: 2")
    cells = directory / "child_cells.binpb"
    cells.write_bytes(
        inverter_layout(units.um(2), pdk_lib.load(pdk))
        .library(pdk)
        .SerializeToString(deterministic=True)
    )
    return [
        f"--child=child|//test:inverter|{__name__}:inverter|{parameters}",
        f"--child-cells=child|{cells}",
    ]


def _generate(
    directory: Path, pdk: str, reference: str, children: Sequence[str] = ()
) -> dict[str, Path]:
    """Runs the layout action of `reference`, a layout generator in this
    module, at 2 um on `pdk`, writing into `directory`, given `children`,
    the arguments of a parent's children: the files that it writes, by
    flag."""
    (directory / "parameters.txtpb").write_text("um: 2")
    outputs = {
        flag: directory / f"{pdk}_{flag}"
        for flag in ("gds", "cells", "drawing", "spice", "circuit")
    }
    generate.main(
        [
            f"--layout={__name__}:{reference}",
            f"--parameters-file={directory / 'parameters.txtpb'}",
            f"--pdk={pdk}",
            "--block=//test:inverter",
            *(f"--{flag}={path}" for flag, path in outputs.items()),
            *children,
        ]
    )
    return outputs


def _library(path: Path) -> cell_pb2.Library:
    """The cells, a binary Library, at `path`."""
    return cell_pb2.Library.FromString(path.read_bytes())


class GenerateTest(unittest.TestCase):
    def _written(
        self, written: block_golden.Drawn, drawn: Layout, pdk: pdk_lib.Pdk
    ) -> golden_pb2.Drawing:
        """The Drawing `written`, which a layout action wrote with its cells
        and circuit, asserting that they are `drawn`'s."""
        drawing = golden_pb2.Drawing.FromString(written.drawing.read_bytes())
        self.assertEqual(
            drawing,
            golden.cell_drawing(
                drawn.cell, drawn.drawn, drawn.describe(), drawn.completed
            ),
        )
        self.assertEqual(_library(written.cells), drawn.cell.library(pdk.name))
        self.assertEqual(
            circuit_pb2.Package.FromString(written.circuit.read_bytes()),
            drawn.schematic.package,
        )
        return drawing

    def test_what_the_checks_read_is_what_they_drew(self) -> None:
        """A layout action's Drawing is the golden test's of the layout
        drawn in process, and its cells and circuit the layout's, so that
        the checks that read them measure what they measured drawing it:
        of the inverter, drawn by Python, its action run here; of the
        shared chain, a parent drawn from its stick diagram, its draw
        step's, as its build ran it."""
        for pdk_name in _PDKS:
            pdk = pdk_lib.load(pdk_name)
            with (
                self.subTest(pdk=pdk_name, block="inverter"),
                tempfile.TemporaryDirectory() as d,
            ):
                files = _generate(Path(d), pdk_name, "inverter_layout")
                self._written(
                    block_golden.Drawn(
                        pdk_name, files["drawing"], files["cells"], files["circuit"]
                    ),
                    inverter_layout.draw(units.um(2), pdk),
                    pdk,
                )
                self.assertTrue(files["gds"].stat().st_size)
            with self.subTest(pdk=pdk_name, block="chain"):
                built = testing.built("chain", pdk_name)
                drawing = self._written(
                    block_golden.Drawn(
                        pdk_name, built.drawing, built.cells, built.circuit
                    ),
                    testing.draw(pdk),
                    pdk,
                )
                # The rows' description and the devices drawn, which only a
                # layout being drawn knows, of the stages it places.
                self.assertTrue(drawing.cells)
                self.assertTrue(built.gds.stat().st_size)

    def test_the_drawing_has_the_orders_that_draw_completed(self) -> None:
        """The layout's (Layout.completed), which the inverter's own
        layout, drawing no picture, has none of: as if it had."""
        completed = mock.patch.object(
            Layout,
            "completed",
            new_callable=mock.PropertyMock,
            return_value=("b below a", "a left of b"),
        )
        with tempfile.TemporaryDirectory() as d, completed:
            files = _generate(Path(d), "sky130A", "inverter_layout")
            drawing = golden_pb2.Drawing.FromString(files["drawing"].read_bytes())
        self.assertEqual(list(drawing.completed), ["a left of b", "b below a"])

    def test_the_golden_entry_read_is_the_one_drawn(self) -> None:
        """A block's golden test reads its entries from its layout actions'
        files, and they are what it would draw: the same Drawing, so the
        same hashes, and no fingers unrecognised."""
        with tempfile.TemporaryDirectory() as d:
            drawn = []
            for pdk in _PDKS:
                files = _generate(Path(d), pdk, "inverter_layout")
                drawn.append(
                    block_golden.Drawn(
                        pdk, files["drawing"], files["cells"], files["circuit"]
                    )
                )
            unrecognised: list[str] = []
            read = list(block_golden.read(drawn, unrecognised))
            params: dict[str, Message] = {pdk: units.um(2) for pdk in _PDKS}
            entries = list(
                block_golden.entries(
                    cast(LayoutGenerator[Message], inverter_layout), params
                )
            )
            self.assertEqual([e.name for e in read], list(_PDKS))
            self.assertEqual(read, entries)
            self.assertEqual(
                [golden.golden(e) for e in read], [golden.golden(e) for e in entries]
            )
            description = read[0].drawing.description if read[0].drawing else ""
            self.assertIn('row("MN", sd="down", name="nmos")', description)
            self.assertEqual(unrecognised, [])
            # A shard reads its share only.
            self.assertEqual(
                list(block_golden.read(drawn, shard=golden.Shard(2, 1))), read[1:]
            )

    def test_the_matching_report_from_the_cells_read(self) -> None:
        """The matching test measures the cells that the layout action drew
        as it measures the cell drawn in process: a pair's group, its
        action run here, and the stages that the shared chain places, its
        build's, which it compares with the cells that their own tests
        check, the stages' built cells."""
        for pdk_name in _PDKS:
            pdk = pdk_lib.load(pdk_name)
            with (
                self.subTest(pdk=pdk_name, layout="pair_layout"),
                tempfile.TemporaryDirectory() as d,
            ):
                files = _generate(Path(d), pdk.name, "pair_layout")
                read = self._report(
                    pair_layout,
                    units.um(2),
                    pdk,
                    files["cells"],
                    pair_layout.draw(units.um(2), pdk),
                    units.um(3),
                )
                (group,) = read.groups
                self.assertTrue(group.rules)
            with self.subTest(pdk=pdk_name, layout="chain"):
                p = testing.parameters(pdk_name)
                self._report(
                    testing.chain_layout(),
                    p,
                    pdk,
                    testing.built("chain", pdk_name).cells,
                    testing.draw(pdk),
                    ChainParameters(
                        first=p.first, second=StageParameters(w=units.um(3))
                    ),
                    [
                        from_library(_library(testing.built(stage, pdk_name).cells))
                        for stage in ("stage", "stage_x2")
                    ],
                )

    def _report(
        self,
        generator_: Drawer,
        params: Message,
        pdk: pdk_lib.Pdk,
        cells: Path,
        drawn: Layout,
        other: Message,
        tested: list[Cell] | None = None,
    ) -> matching_report_pb2.MatchingReport:
        """The matching report of `cells`, which `generator_`'s action
        drew from `params`, asserting that it is the report of `drawn`, the
        same layout drawn here, and that the cells aren't of the module
        that `other`, other parameters, make."""
        cell, schematic = matching.layout_of(generator_, params, pdk, str(cells))
        self.assertEqual(cell.fingerprint(), drawn.cell.fingerprint())
        self.assertIs(schematic, drawn.schematic)
        read = matching.report(cell, schematic.package, pdk.name, tested or [])
        self.assertEqual(
            read,
            matching.report(
                drawn.cell, drawn.schematic.package, pdk.name, tested or []
            ),
        )
        # The cells of another module than the one that the layout
        # generator lays out from the parameters are an error.
        with self.assertRaisesRegex(
            ValueError, r"has the cells of \w+, not of the module that "
        ):
            matching.layout_of(generator_, other, pdk, str(cells))
        return read

    def test_cells_read_are_the_cells_drawn(self) -> None:
        """The shared chain's cells that its build wrote, read, are the
        cells that its diagram draws here."""
        pdk = pdk_lib.load("sky130A")
        read = from_library(_library(testing.built("chain", pdk.name).cells))
        drawn = testing.draw(pdk).cell
        self.assertEqual(read.name, drawn.name)
        self.assertEqual(read.bbox, drawn.bbox)
        self.assertEqual(set(read.cells()), set(drawn.cells()))

    def test_a_parent_places_the_cells_that_it_is_given(self) -> None:
        """A parent's action places its children as the cells given to it,
        those that their own actions drew, byte for byte: a Python layout's
        action, of a parent that places its child by `Cell.place`, run
        here, which fails without them, naming the instance; and the shared
        chain's draw step, its stages' cells as their builds wrote them,
        whose diagram, drawn here without them, is refused, naming their
        modules and what to pass."""
        pdk = pdk_lib.load("gf180mcuD")
        with tempfile.TemporaryDirectory() as d:
            directory = Path(d)
            files = _generate(
                directory, pdk.name, "placed_layout", _children(directory, pdk.name)
            )
            given = _library(directory / "child_cells.binpb")
            (cell,) = [c for c in _library(files["cells"]).cells if c.name == given.top]
            self.assertEqual(cell, given.cells[0])
            with (
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaisesRegex(
                    LayoutError, r"X1 \(inverter_\w+\) is a block of inverter's"
                ),
            ):
                _generate(directory, pdk.name, "placed_layout")
        library = _library(testing.built("chain", pdk.name).cells)
        for child in ("stage", "stage_x2"):
            given = _library(testing.built(child, pdk.name).cells)
            (cell,) = [c for c in library.cells if c.name == given.top]
            self.assertEqual(cell, given.cells[0])
        with self.assertRaisesRegex(
            LayoutError,
            r"chain_\w+ places stage_\w+, stage_\w+, whose cells .* pass `children`",
        ):
            testing.chain_layout().draw(testing.parameters(pdk.name), pdk)

    def test_a_layout_that_cant_be_drawn_fails_the_action(self) -> None:
        """It says whose layout it is and what can't be built, before the
        error, whose traceback follows."""
        printed = io.StringIO()
        with (
            tempfile.TemporaryDirectory() as d,
            contextlib.redirect_stderr(printed),
            self.assertRaisesRegex(LayoutError, r'no tap\("vss"\) row reaches'),
        ):
            _generate(Path(d), "gf180mcuD", "broken_layout")
        self.assertIn(
            "The layout of //test:inverter on gf180mcuD can't be drawn: building its "
            "schematic or drawing its layout failed (below). Nothing that reads "
            "the layout can be built until it can",
            printed.getvalue(),
        )


if __name__ == "__main__":
    unittest.main()
