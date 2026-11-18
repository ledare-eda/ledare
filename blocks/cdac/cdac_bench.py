"""Measurements of a binary-weighted capacitor array.

A bit's weight is the fraction of a step on its bottom plate that reaches
the floating top plate: C_k / (C_total + C_parasitic), where C_total is the
array's capacitance and C_parasitic the top plate's to everything else.
Measuring the divider directly takes a simulation per bit. By reciprocity
it is also the ratio of the currents into bottom plate k and into the top
plate when the top plate is driven and every bottom plate is held at AC
ground, which one AC simulation gives for every bit, with the same Monte
Carlo values for all of them.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np

from blocks.cdac.cdac import bottom_plates
from ledare.circuit import circuit_pb2
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ledare.sim.simulator import Ac
from ledare.spec.bench import (
    UNDECLARED,
    Bench,
    MeasurementData,
    Simulation,
    measurement,
)
from ledare.spec.conditions import Condition

# Far below where the plates' series resistance matters.
_FREQUENCY_HZ = 1e6


@dataclass(frozen=True)
class Weights:
    """The weights of an array's bits, and what they make of it as a DAC."""

    # Each bit's weight, LSB first, and the dummy LSB's.
    bits: tuple[float, ...]
    dummy: float
    # The top plate's capacitance to the bottom plates, and to everything
    # else (ground), in farads.
    array: Quantity
    parasitic: Quantity

    @property
    def gain(self) -> Quantity:
        """The fraction of a step on every bottom plate that reaches the top
        plate: 1 without parasitic capacitance."""
        return Quantity(value=sum(self.bits) + self.dummy, unit="V/V")

    def levels(self) -> np.ndarray:
        """The top plate's step for each code, in units of a step on the
        bottom plates."""
        codes = np.arange(2 ** len(self.bits))
        on = (codes[:, None] >> np.arange(len(self.bits))) & 1
        return on @ np.array(self.bits)

    def _dnl(self) -> np.ndarray:
        """The differential nonlinearity of each code from the first, in
        LSB: each step's difference from the average step."""
        steps = np.diff(self.levels())
        return steps / steps.mean() - 1

    def _inl(self) -> np.ndarray:
        """The integral nonlinearity of each code, in LSB: the difference
        from the line through the first and last codes' levels."""
        levels = self.levels()
        lsb = (levels[-1] - levels[0]) / (len(levels) - 1)
        return (levels - levels[0]) / lsb - np.arange(len(levels))

    @property
    def capacitance(self) -> Quantity:
        """The total load on the top plate, including its parasitic."""
        return Quantity(
            value=value_in(self.array, "F") + value_in(self.parasitic, "F"), unit="F"
        )

    @property
    def dnl(self) -> tuple[Quantity, ...]:
        """Each code's DNL, in LSB."""
        return tuple(Quantity(value=float(v), unit="LSB") for v in self._dnl())

    @property
    def dnl_magnitude(self) -> tuple[Quantity, ...]:
        """Each code's DNL magnitude, in LSB."""
        return tuple(Quantity(value=float(v), unit="LSB") for v in np.abs(self._dnl()))

    @property
    def inl(self) -> tuple[Quantity, ...]:
        """Each code's INL, in LSB."""
        return tuple(Quantity(value=float(v), unit="LSB") for v in self._inl())

    @property
    def inl_magnitude(self) -> tuple[Quantity, ...]:
        """Each code's INL magnitude, in LSB."""
        return tuple(Quantity(value=float(v), unit="LSB") for v in np.abs(self._inl()))


class CdacBench(Bench):
    def __init__(self, dut: Block, condition: Condition, bits: int) -> None:
        self.dut = dut
        self.condition = condition
        self.bits = bits

    def _prepare_weights(self) -> Simulation:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        nets = {pin: GROUND if pin == "vss" else pin for pin in self.dut.pins}
        netlist.place("DUT", self.dut, nets)
        netlist.add("VTOP", parts.vsource(0, ac=1), p="top", n=GROUND)
        bottoms = bottom_plates(self.bits)
        for net in bottoms:
            netlist.add(f"V{net.upper()}", parts.vsource(0), p=net, n=GROUND)
        bench = netlist.build("testbench", [ground(GROUND)])
        return Simulation(
            bench=bench,
            condition=self.condition,
            analyses=[Ac(_FREQUENCY_HZ, _FREQUENCY_HZ, 1)],
        )

    @measurement(prepare=_prepare_weights, result=UNDECLARED)
    def weights(self, data: MeasurementData) -> Weights:
        """The bits' weights, from the currents into the bottom plates with
        the top plate driven."""
        bottoms = bottom_plates(self.bits)
        (result,) = data.sessions[0]
        omega = 2 * np.pi * _FREQUENCY_HZ
        # ngspice's currents flow from the circuit into a source's p: VTOP's
        # is the current into the top plate, negated, and a bottom plate's
        # source's is the current out of the plate.
        top = -complex(np.asarray(result.i("VTOP"))[0])
        into = {
            net: complex(np.asarray(result.i(f"V{net.upper()}"))[0]) for net in bottoms
        }
        weights = {net: (current / top).real for net, current in into.items()}
        array = sum(current.imag for current in into.values()) / omega
        return Weights(
            bits=tuple(weights[net] for net in bottoms[:-1]),
            dummy=weights["bd"],
            array=Quantity(value=array, unit="F"),
            parasitic=Quantity(value=top.imag / omega - array, unit="F"),
        )
