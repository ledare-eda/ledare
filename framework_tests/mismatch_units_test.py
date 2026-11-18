"""That a real block's Monte Carlo samples deal the same units before and
after layout (ledare/sim/mismatch.py): the identities that the
schematic's netlist deals, by the devices' paths of instances, are those
that the units of its drawn fingers have (`places.units`), by the paths
that the drawn cell names them by, so that a sample before and after
layout shares its values. The buffer places the inverters as blocks, and
the preamplifier draws its devices of several fingers as quads."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from typing import Any, TypeVar

from google.protobuf.message import Message

from blocks.buffer import buffer_parameters
from blocks.buffer.buffer_layout import buffer_layout
from blocks.inverter.inverter_layout import inverter_layout
from blocks.preamp import preamp_parameters
from blocks.preamp.preamp_layout import preamp_layout
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import child_cells, places
from ledare.layout.layout import LayoutGenerator
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground
from ledare.sim import mismatch, netlister
from ledare.sim.mismatch import Dealer

_PDK = "gf180mcuD"

P = TypeVar("P", bound=Message)


def _identities(
    layout: LayoutGenerator[P], p: P, children: Sequence[LayoutGenerator[Any]] = ()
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
        self._check(*_identities(preamp_layout, preamp_parameters.parameters(_PDK)))


if __name__ == "__main__":
    unittest.main()
