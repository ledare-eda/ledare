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

from google.protobuf.message import Message

from ic.ledare import units, units_pb2
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import (
    block_golden,
    cell_pb2,
    generate,
    golden,
    golden_pb2,
    matching,
)
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.layout import (
    Layout,
    LayoutError,
    LayoutGenerator,
    layout,
    tap,
)
from ic.ledare.layout.rows.plan import stack
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import Symmetric, moderate_match
from ic.ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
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
    layout.rows(
        stack(
            "core",
            rows=(
                tap("vdd"),
                "MP",
                "MN",
                tap("vss"),
            ),
        )
    )


@generator(
    parameters=units_pb2.Length,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outn"),
        out("outp"),
        bias("bias"),
        ground("vss"),
    ],
)
def pair(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A differential pair, M1 and M2, of two fingers `p` wide each, a
    group at moderate, and its tail M0."""
    core = pdk.device_class("core")
    width = units.length_nm(p)
    for name, d, g in (("M1", "outn", "inp"), ("M2", "outp", "inn")):
        nmos = core.nmos(w=2 * width, l=500, fingers=2)
        netlist.add(name, nmos, d=d, g=g, s="tail", b="vss")
    netlist.add(
        "M0", core.nmos(w=4000, l=500, fingers=4), d="tail", g="bias", s="vss", b="vss"
    )
    netlist.add_intents(Symmetric(("M1", "M2")))
    netlist.add_intents(*moderate_match(("M1", "M2")))


@layout(schematic=pair)
def pair_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The pair in one row, ABBA, above its tail."""
    layout.rows(stack("core", rows=("M1 M2 M2 M1", "M0", tap("vss"))))


@generator(parameters=units_pb2.Length, ports=_PORTS)
def chain(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters in a chain, the first 1 um wide and the second `p`."""
    netlist.add("X1", inverter(units.um(1), pdk), a="a", y="mid", vdd="vdd", vss="vss")
    netlist.add("X2", inverter(p, pdk), a="mid", y="y", vdd="vdd", vss="vss")


@layout(schematic=chain)
def chain_layout(p: units_pb2.Length, layout: Layout) -> None:
    first = layout.instance("X1", inverter_layout)
    second = layout.instance("X2", inverter_layout)
    layout.side_by_side(first, second)
    for net in ("vss", "a", "mid", "y"):
        layout.connect(net)
    layout.connect("vdd", width=1000)


@layout(schematic=inverter)
def broken_layout(p: units_pb2.Length, layout: Layout) -> None:
    """The inverter without the tap of its NMOS's bulk, which `rows`
    refuses."""
    layout.rows(stack("core", rows=(tap("vdd"), "MP", "MN")))


def _generate(directory: Path, pdk: str, reference: str) -> dict[str, Path]:
    """Runs the layout action of `reference`, a layout generator in this
    module, at 2 um on `pdk`, writing into `directory`: the files that it
    writes, by flag."""
    (directory / "parameters.textproto").write_text("um: 2")
    outputs = {
        flag: directory / f"{pdk}_{flag}"
        for flag in ("gds", "cells", "drawing", "spice", "circuit")
    }
    generate.main(
        [
            f"--layout={__name__}:{reference}",
            f"--parameters-file={directory / 'parameters.textproto'}",
            f"--pdk={pdk}",
            "--block=//test:chain",
            *(f"--{flag}={path}" for flag, path in outputs.items()),
        ]
    )
    return outputs


class GenerateTest(unittest.TestCase):
    def test_what_the_checks_read_is_what_they_drew(self) -> None:
        """The layout action's Drawing is the golden test's of the layout
        drawn in process, and its cells and circuit the layout's, so that
        the checks that read them measure what they measured drawing it."""
        for pdk_name in _PDKS:
            with self.subTest(pdk=pdk_name), tempfile.TemporaryDirectory() as d:
                files = _generate(Path(d), pdk_name, "chain_layout")
                pdk = pdk_lib.load(pdk_name)
                drawn = chain_layout.draw(units.um(2), pdk)
                drawing = golden_pb2.Drawing.FromString(files["drawing"].read_bytes())
                self.assertEqual(
                    drawing,
                    golden.cell_drawing(drawn.cell, drawn.drawn, drawn.describe()),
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
            self.assertIn("nmos MN", description)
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
                    drawn = generator_.draw(units.um(2), pdk)
                    self.assertEqual(cell.fingerprint(), drawn.cell.fingerprint())
                    self.assertIs(schematic, drawn.schematic)
                    read = matching.report(
                        cell, schematic.package, pdk.name, {}, tested
                    )
                    self.assertEqual(
                        read,
                        matching.report(
                            drawn.cell, drawn.schematic.package, pdk.name, {}, tested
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
        drawn = chain_layout(units.um(2), pdk)
        self.assertEqual(read.name, drawn.name)
        self.assertEqual(read.bbox, drawn.bbox)
        self.assertEqual(set(read.cells()), set(drawn.cells()))

    def test_a_layout_that_cant_be_drawn_fails_the_action(self) -> None:
        """It says whose layout it is and what can't be built, before the
        error, whose traceback follows."""
        printed = io.StringIO()
        with (
            tempfile.TemporaryDirectory() as d,
            contextlib.redirect_stderr(printed),
            self.assertRaisesRegex(LayoutError, r'no `tap\("vss"\)` row reaches'),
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
