"""That a real block's Monte Carlo samples deal the same units before and
after layout (ledare/sim/mismatch.py): the identities that the
schematic's netlist deals, by the devices' paths of instances, are those
that the units of its drawn fingers have (`places.units`), by the paths
that the drawn cell names them by, so that a sample before and after
layout shares its values. The buffer places the inverters as blocks, and
the preamplifier draws its devices of several fingers as quads, from its
stick diagram, which the test's arguments give.

    mismatch_units_test --diagram=<rlocation> --descriptors=<rlocation>
        --stick-declarations=<rlocation> --stick-expand=<rlocation>
        --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import sys
import unittest
from collections.abc import Sequence
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.buffer import buffer_parameters
from blocks.buffer.buffer_layout import buffer_layout
from blocks.inverter.inverter_layout import inverter_layout
from blocks.preamp import preamp_parameters
from blocks.preamp.preamp import preamp
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import child_cells, places
from ledare.layout.layout import LayoutGenerator
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground
from ledare.sim import mismatch, netlister
from ledare.sim.mismatch import Dealer

_PDK = "gf180mcuD"

P = TypeVar("P", bound=Message)


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """What draws the preamplifier from its diagram, from the test's
    arguments."""

    preamp: diagram.DiagramLayout


def _identities(
    layout: LayoutGenerator[P] | diagram.DiagramLayout,
    p: P,
    children: Sequence[LayoutGenerator[Any]] = (),
) -> tuple[set[str], set[str]]:
    """The unit identities that the schematic's netlist deals, and those of
    the drawn cell's fingers, of the block under test as DUT, the blocks
    that it places drawn first by `children`."""
    pdk = pdk_lib.load(_PDK)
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
    dealer = Dealer()
    netlister.circuit(
        bench.build("units", [ground("gnd")]).package, pdk.descriptor, dealer=dealer
    )
    before = {unit for draw in dealer.draws for unit in draw.units}
    cell = child_cells.draw(layout, p, pdk, children).cell
    fingers = places.drawn(cell, schematic.package)
    parameters = {
        c.cell: [*c.parameters, *([c.added.parameter] if c.HasField("added") else [])]
        for c in pdk.descriptor.simulation.mismatch_cells
    }
    after = {
        mismatch.unit(f"DUT/{u.device}", u.index, parameter)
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
                buffer_layout, buffer_parameters.parameters(_PDK), [inverter_layout]
            )
        )

    def test_the_preamplifiers_quads(self) -> None:
        self._check(*_identities(_Files.preamp, preamp_parameters.parameters(_PDK)))


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--diagram", required=True)
    parser.add_argument("--descriptors", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    args, rest = parser.parse_known_args(argv[1:])
    _Files.preamp = diagram.DiagramLayout(
        preamp,
        diagram.Diagram(
            _runfile(args.diagram),
            _runfile(args.descriptors),
            (_PDK,),
            "//blocks/preamp:preamp",
        ),
        diagram.Programs(
            _runfile(args.stick_declarations),
            _runfile(args.stick_expand),
            _runfile(args.pdk_descriptors),
        ),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
