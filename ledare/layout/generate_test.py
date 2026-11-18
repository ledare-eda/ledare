"""Tests generate.py, a block's layout action, and the checks that read
what it writes rather than drawing the layout again: that it writes the
golden test's Drawing of the layout as the golden test would draw it, the
cells and the circuit; that the golden test's entry read from those files
is the one that it would draw, and the matching test's report from the
cells the one from the drawn cell; and that a layout that can't be drawn
fails the action, saying whose."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from pathlib import Path
from typing import cast
from unittest import mock

from google.protobuf.message import Message

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import (
    block_golden,
    cell_pb2,
    child_cells,
    generate,
    golden,
    golden_pb2,
)
from ledare.layout.cell import from_library
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import (
    Layout,
    LayoutError,
    LayoutGenerator,
    layout,
    row,
    tap,
)
from ledare.layout.routing.pictures import draw, expand, parse
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import moderate_match
from ledare.schematic.schematic import Netlist, generator, ground, inp, out, supply
from ledare.signoff.matching import matching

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
# the sources strapped to the tap's rail, the first strap vss's pin.
PAIR = """
        ←━@inp━━━• inp.g↑    inn.g↑ •━━━@inn━━→
pair     [  vss.sd↓ @vss                    ]  # M1 M2
        ←━@outn━━• outn.sd↓ outp.sd↓ •━━@outp━→
ground   [────────────── vss ───────────────]
"""


@layout(schematic=pair)
def pair_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The pair side by side in one row, above its tap, routed from
    `PAIR`."""
    native = layout.place_rows(
        row("M1 M2", name="pair", sd="down"), tap("vss", name="ground")
    )
    draw(layout, expand(parse(PAIR), native, name="pair"), native)


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    netlist.add("X1", inverter(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    first = layout.instance("X1")
    second = layout.instance("X2")
    layout.side_by_side(first, second)
    layout.connect("vss")
    layout.connect("vdd", width=1000)
    for net in ("a", "mid", "y"):
        layout.connect(net)


@layout(schematic=inverter)
def broken_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter without the tap of its NMOS's bulk, which `place_rows`
    refuses."""
    layout.place_rows(
        tap("vdd", name="vdd"),
        row("MP", name="pmos", sd="up"),
        row("MN", name="nmos", sd="down"),
    )


def _children(directory: Path, pdk: str) -> list[str]:
    """The arguments that give the chain's layout action its children's
    cells, as the build gives a parent's: its inverters, 1 and 2 um wide,
    each drawn by its own layout here, as its own action would draw it."""
    arguments = []
    for field, um in (("first", 1), ("second", 2)):
        parameters = directory / f"{field}.txtpb"
        parameters.write_text(f"um: {um}")
        cells = directory / f"{field}_cells.binpb"
        cells.write_bytes(
            inverter_layout(units.um(um), pdk_lib.load(pdk))
            .library(pdk)
            .SerializeToString(deterministic=True)
        )
        arguments += [
            f"--child={field}|//test:{field}|{__name__}:inverter|{parameters}",
            f"--child-cells={field}|{cells}",
        ]
    return arguments


def _generate(
    directory: Path, pdk: str, reference: str, children: bool = True
) -> dict[str, Path]:
    """Runs the layout action of `reference`, a layout generator in this
    module, at 2 um on `pdk`, writing into `directory`: the files that it
    writes, by flag. The chain's is given its inverters' cells, unless
    `children` is false."""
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
            "--block=//test:chain",
            *(f"--{flag}={path}" for flag, path in outputs.items()),
            *(
                _children(directory, pdk)
                if children and reference == "chain_layout"
                else []
            ),
        ]
    )
    return outputs


def _chain(pdk: pdk_lib.Pdk) -> Layout:
    """The chain's layout at 2 um, drawn in process, its inverters drawn
    first by their own layout."""
    return child_cells.draw(chain_layout, units.um(2), pdk, [inverter_layout])


class GenerateTest(unittest.TestCase):
    def test_what_the_checks_read_is_what_they_drew(self) -> None:
        """The layout action's Drawing is the golden test's of the layout
        drawn in process, and its cells and circuit the layout's, so that
        the checks that read them measure what they measured drawing it."""
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name), tempfile.TemporaryDirectory() as d:
                files = _generate(Path(d), pdk_name, "chain_layout")
                pdk = pdk_lib.load(pdk_name)
                drawn = _chain(pdk)
                drawing = golden_pb2.Drawing.FromString(files["drawing"].read_bytes())
                self.assertEqual(
                    drawing,
                    golden.cell_drawing(
                        drawn.cell, drawn.drawn, drawn.describe(), drawn.completed
                    ),
                )
                # The rows' description and the devices drawn, which only a
                # layout being drawn knows, of the inverters it places.
                self.assertTrue(drawing.cells)
                library = cell_pb2.Library.FromString(files["cells"].read_bytes())
                self.assertEqual(library, drawn.cell.library(pdk.name))
                self.assertEqual(
                    circuit_pb2.Package.FromString(files["circuit"].read_bytes()),
                    drawn.schematic.package,
                )
                self.assertTrue(files["gds"].stat().st_size)

    def test_the_drawing_has_the_orders_that_draw_completed(self) -> None:
        """The layout's (Layout.completed), which the chain's own layout,
        drawing no picture, has none of: as if it had."""
        completed = mock.patch.object(
            Layout,
            "completed",
            new_callable=mock.PropertyMock,
            return_value=("b below a", "a left of b"),
        )
        with tempfile.TemporaryDirectory() as d, completed:
            files = _generate(Path(d), "sky130A", "chain_layout")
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
        as it measures the cell drawn in process: a pair's group, and the
        inverters that a chain places, which it compares with the cells
        that their own tests check."""
        for pdk_name in _PDKS:
            pdk = pdk_lib.load(pdk_name)
            for reference, generator_, tested in (
                ("pair_layout", pair_layout, []),
                ("chain_layout", chain_layout, [inverter_layout(units.um(1), pdk)]),
            ):
                with (
                    self.subTest(pdk=pdk_name, layout=reference),
                    tempfile.TemporaryDirectory() as d,
                ):
                    files = _generate(Path(d), pdk.name, reference)
                    cell, schematic = matching.layout_of(
                        generator_, units.um(2), pdk, str(files["cells"])
                    )
                    drawn = child_cells.draw(
                        generator_, units.um(2), pdk, [inverter_layout]
                    )
                    self.assertEqual(cell.fingerprint(), drawn.cell.fingerprint())
                    self.assertIs(schematic, drawn.schematic)
                    read = matching.report(cell, schematic.package, pdk.name, tested)
                    self.assertEqual(
                        read,
                        matching.report(
                            drawn.cell, drawn.schematic.package, pdk.name, tested
                        ),
                    )
                    if reference == "pair_layout":
                        (group,) = read.groups
                        self.assertTrue(group.rules)
                    # The cells of another module than the one that the
                    # layout generator lays out from the parameters are an
                    # error.
                    with self.assertRaisesRegex(
                        ValueError,
                        r"has the cells of \w+, not of the module that ",
                    ):
                        matching.layout_of(
                            generator_, units.um(3), pdk, str(files["cells"])
                        )

    def test_cells_read_are_the_cells_drawn(self) -> None:
        pdk = pdk_lib.load("sky130A")
        with tempfile.TemporaryDirectory() as d:
            files = _generate(Path(d), pdk.name, "chain_layout")
            read = from_library(
                cell_pb2.Library.FromString(files["cells"].read_bytes())
            )
        drawn = _chain(pdk).cell
        self.assertEqual(read.name, drawn.name)
        self.assertEqual(read.bbox, drawn.bbox)
        self.assertEqual(set(read.cells()), set(drawn.cells()))

    def test_a_parent_places_the_cells_that_it_is_given(self) -> None:
        """A parent's action places its children as the cells given to it,
        those that their own actions drew, byte for byte; without them, it
        fails, naming the instance."""
        pdk = pdk_lib.load("gf180mcuD")
        with tempfile.TemporaryDirectory() as d:
            files = _generate(Path(d), pdk.name, "chain_layout")
            library = cell_pb2.Library.FromString(files["cells"].read_bytes())
            for field in ("first", "second"):
                given = cell_pb2.Library.FromString(
                    (Path(d) / f"{field}_cells.binpb").read_bytes()
                )
                (cell,) = [c for c in library.cells if c.name == given.top]
                self.assertEqual(cell, given.cells[0])
            with (
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaisesRegex(
                    LayoutError, r"X1 \(inverter_\w+\) is a block of inverter's"
                ),
            ):
                _generate(Path(d), pdk.name, "chain_layout", children=False)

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
            "The layout of //test:chain on gf180mcuD can't be drawn: building its "
            "schematic or drawing its layout failed (below). Nothing that reads "
            "the layout can be built until it can",
            printed.getvalue(),
        )


if __name__ == "__main__":
    unittest.main()
