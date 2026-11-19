"""Measurements of a binary-weighted capacitor array.

A bit's weight is the fraction of a step on its bottom plate that reaches
the floating top plate: C_k / (C_total + C_parasitic), where C_total is the
array's capacitance and C_parasitic the top plate's to everything else.
Measuring the divider directly takes a simulation per bit. By reciprocity
it is also the ratio of the currents into bottom plate k and into the top
plate when the top plate is driven and every bottom plate is held at AC
ground, which one AC simulation gives for every bit, with the same Monte
Carlo values for all of them.

The bench holds its fixture, its preparation and its reader apart
(decisions/specs.md, "A bench holds its fixtures, its preparations and its
readers apart, ..."): `testbench` builds the array from the bench's
configuration, the DUT, and from its own argument, the bottom plates;
`_prepare_weights` names it and its AC analysis; and `_weights` reads its
parameter and its data alone, its `self` an `object`, so that ty refuses
any reading of the bench. The bottom plates, which the fixture holds and
the reader reads, are a parameter that the bench's configuration fixes:
`weights`, the call that a spec declares, binds them from the DUT's pins,
the array's ports but `top` and `vss`, in their order, LSB first, then the
dummy's (cdac.star), and the preparation gives them the fixture.
"""

from __future__ import annotations

import numpy as np

from blocks.cdac.cdac_pb2 import Weights
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac
from ledare.spec.bench import (
    Bench,
    MeasurementCall,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition

# Far below where the plates' series resistance matters.
_FREQUENCY_HZ = 1e6


class CdacBench(Bench):
    def __init__(self, dut: Block, condition: Condition) -> None:
        self.dut = dut
        self.condition = condition

    def testbench(self, plates: tuple[str, ...]) -> Block:
        """The array whose bottom plates are `plates`, its top plate driven
        by a source of 0 V and 1 V of AC, each bottom plate held at AC
        ground by a source of its own, of 0 V."""
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        nets = {pin: GROUND if pin == "vss" else pin for pin in self.dut.pins}
        netlist.place("DUT", self.dut, nets)
        netlist.add("VTOP", parts.vsource(0, ac=1), p="top", n=GROUND)
        for net in plates:
            netlist.add(f"V{net.upper()}", parts.vsource(0), p=net, n=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_weights(self, plates: tuple[str, ...]) -> Simulation:
        """The array whose bottom plates are `plates` at one frequency, far
        below where its plates' resistance matters."""
        return Simulation(
            bench=self.testbench(plates),
            condition=self.condition,
            analyses=[Ac(_FREQUENCY_HZ, _FREQUENCY_HZ, 1)],
        )

    @measurement(prepare=_prepare_weights, result=Weights)
    def _weights(
        self: object, data: MeasurementData, plates: tuple[str, ...]
    ) -> Weights:
        """The weights of the array's bits, whose bottom plates are
        `plates`, LSB first, then the dummy's, from the currents into the
        bottom plates with the top plate driven."""
        (result,) = data.sessions[0]
        omega = 2 * np.pi * _FREQUENCY_HZ
        # ngspice's currents flow from the circuit into a source's p: VTOP's
        # is the current into the top plate, negated, and a bottom plate's
        # source's is the current out of the plate.
        top = -complex(np.asarray(result.i("VTOP"))[0])
        into = {
            net: complex(np.asarray(result.i(f"V{net.upper()}"))[0]) for net in plates
        }
        weights = {net: (current / top).real for net, current in into.items()}
        array = sum(current.imag for current in into.values()) / omega
        parasitic = top.imag / omega - array
        *bit_weights, dummy = (weights[net] for net in plates)
        dnl, inl = _nonlinearity(bit_weights)
        return Weights(
            bits=bit_weights,
            dummy=dummy,
            array=Quantity(value=array, unit="F"),
            parasitic=Quantity(value=parasitic, unit="F"),
            gain=Quantity(value=sum(bit_weights) + dummy, unit="V/V"),
            capacitance=Quantity(value=array + parasitic, unit="F"),
            dnl=_lsb(dnl),
            dnl_magnitude=_lsb(np.abs(dnl)),
            inl=_lsb(inl),
            inl_magnitude=_lsb(np.abs(inl)),
        )

    def weights(self) -> MeasurementCall[CdacBench, Weights]:
        """`_weights` of the DUT's bottom plates, which the bench binds from
        its pins: the call that a spec declares."""
        plates = tuple(pin for pin in self.dut.pins if pin not in ("top", "vss"))
        return CdacBench._weights.call(plates=plates)


def _nonlinearity(bits: list[float]) -> tuple[np.ndarray, np.ndarray]:
    """The DNL of each code from the first and the INL of each code, in
    LSB, of an array whose bits weigh `bits`, LSB first: each step's
    difference from the average step, and each level's from the line
    through the first and last codes' levels."""
    codes = np.arange(2 ** len(bits))
    on = (codes[:, None] >> np.arange(len(bits))) & 1
    # The top plate's step for each code, in units of a step on the
    # bottom plates.
    levels = on @ np.array(bits)
    steps = np.diff(levels)
    lsb = (levels[-1] - levels[0]) / (len(levels) - 1)
    return steps / steps.mean() - 1, (levels - levels[0]) / lsb - np.arange(len(levels))


def _lsb(values: np.ndarray) -> list[Quantity]:
    """`values`, numbers in LSB, as quantities."""
    return [Quantity(value=float(v), unit="LSB") for v in values]
