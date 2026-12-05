# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""That a real block's Monte Carlo samples deal the same units before and
after layout (ledare/toolbox/ngspice/compile/mismatch.rs): the identities that the
deck compiler's netlist of the schematic deals, by the devices' paths of
instances, are those that the units of its drawn fingers have
(`places.units`), by the paths
that the drawn cell names them by, so that a sample before and after
layout shares its values. The buffer places the inverters as blocks, drawn
from the inverter's stick diagram, and the preamplifier draws its devices
of several fingers as quads, from its stick diagram, which the test's
arguments give, a block's each.

    mismatch_units_test
        --diagram=inverter:<diagram rlocation>:<descriptors rlocation>
        --diagram=preamp:<diagram rlocation>:<descriptors rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation> --draw=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path

from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.buffer.buffer_pb2 import BufferParameters
from blocks.preamp.preamp_pb2 import PreampParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import child_cells, places
from ledare.layout.child_cells import Drawer
from ledare.layout.drawers import diagram_drawer
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.schematic.schematic import Netlist, ground
from ledare.toolbox.ngspice.compile import netlister_testing

BUFFER = block_lib.load("//blocks/buffer:buffer")
PREAMP = block_lib.load("//blocks/preamp:preamp")
buffer = BUFFER.generator
inverter = block_lib.load("//blocks/inverter:inverter").generator
preamp = PREAMP.generator

_PDK = "gf180mcuD"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the buffer, the inverter and the preamplifier from their
    diagrams, from the test's arguments."""

    buffer: diagram_drawer.DiagramLayout
    inverter: diagram_drawer.DiagramLayout
    preamp: diagram_drawer.DiagramLayout


def _identities(
    layout: diagram_drawer.DiagramLayout,
    p: Message,
    children: Sequence[Drawer] = (),
) -> tuple[set[str], set[str]]:
    """The unit identities that the schematic's netlist deals, and those of
    the drawn cell's fingers, of the block under test as DUT, the blocks
    that it places drawn first by `children`."""
    pdk = pdk_testing.load(_PDK)
    schematic = layout.schematic(p, pdk)
    bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
    grounds = {
        port.name
        for port in schematic.module.ports
        if port.role == circuit_pb2.Port.GROUND
    }
    bench.add(
        "DUT",
        schematic,
        **{
            port.name: "gnd" if port.name in grounds else port.name
            for port in schematic.module.ports
        },
    )
    before = {
        unit
        for draw in netlister_testing.dealt(
            bench.build("units", [ground("gnd")]).package, pdk
        )
        for unit in draw
    }
    cell = child_cells.draw(layout, p, pdk, children).cell
    fingers = places.drawn(cell, schematic.package)
    parameters = {
        c.cell: [*c.parameters, *([c.added.parameter] if c.HasField("added") else [])]
        for c in pdk_lib.simulation_of(pdk).mismatch_cells
    }
    after = {
        # A unit's identity, as mismatch.rs's `unit` names it: the device's
        # path of instances, its index and the parameter.
        f"DUT/{u.device}#{u.index}:{parameter}"
        for u in places.units(
            external_spice.parse(
                "none", ".subckt none\n.ends\n", external_spice.vocabulary(None)
            ),
            schematic.package,
            pdk,
            fingers,
        )
        for parameter in parameters[u.cell]
    }
    return before, after


class MismatchUnitsTest(unittest.TestCase):
    def _check(self, before: set[str], after: set[str]) -> None:
        self.assertGreater(len(before), 0)
        self.assertEqual(before, after)

    def test_the_buffers_inverters(self) -> None:
        self._check(
            *_identities(
                _Files.buffer,
                BUFFER.parameters(_PDK, BufferParameters),
                [_Files.inverter],
            )
        )

    def test_the_preamplifiers_quads(self) -> None:
        self._check(
            *_identities(_Files.preamp, PREAMP.parameters(_PDK, PreampParameters))
        )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--diagram",
        action="append",
        required=True,
        help="<block>:<diagram rlocation>:<code descriptors rlocation>",
    )
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--draw", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    diagrams = dict(
        (block, (path, descriptors))
        for block, path, descriptors in (given.split(":") for given in args.diagram)
    )
    programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    path, descriptors = diagrams["buffer"]
    _Files.buffer = diagram_drawer.DiagramLayout(
        buffer,
        diagram.Diagram(
            _runfile(path),
            _runfile(descriptors),
            ("gf180mcuD", "sky130A"),
            "//blocks/buffer:buffer",
        ),
        programs,
    )
    path, descriptors = diagrams["inverter"]
    _Files.inverter = diagram_drawer.DiagramLayout(
        inverter,
        diagram.Diagram(
            _runfile(path),
            _runfile(descriptors),
            ("gf180mcuD", "sky130A"),
            "//blocks/inverter:inverter",
        ),
        programs,
    )
    path, descriptors = diagrams["preamp"]
    _Files.preamp = diagram_drawer.DiagramLayout(
        preamp,
        diagram.Diagram(
            _runfile(path),
            _runfile(descriptors),
            (_PDK,),
            "//blocks/preamp:preamp",
        ),
        programs,
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
