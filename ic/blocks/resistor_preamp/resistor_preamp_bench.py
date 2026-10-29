"""Bias headroom diagnostics for the resistor-load preamplifier, and its
testbench with the inputs held apart, a DC state."""

from __future__ import annotations

from dataclasses import dataclass, replace

import numpy as np

from ic.blocks.preamp.preamp_bench import PreampBench
from ic.ledare.circuit import circuit_pb2
from ic.ledare.schematic import parts
from ic.ledare.schematic.schematic import GROUND, Block, Netlist, ground
from ic.ledare.sim.simulator import Op
from ic.ledare.spec.bench import MeasurementData, Simulation, measurement


@dataclass(frozen=True)
class Recovery:
    output: float
    nodes: dict[str, tuple[float, float]]


class ResistorPreampBench(PreampBench):
    def held_apart(self, difference: float) -> Block:
        """The testbench with the inputs held `difference` apart at DC,
        inp - inn, about the common mode, as a SAR holds them off balance
        for as long as its residue is large: the testbench of the
        preamplifier's bench, its sources' DC values moved."""
        cm = self.common_mode
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add(
            "DUT",
            self.dut,
            inp="inp",
            inn="inn",
            outp="outp",
            outn="outn",
            ibias="ibias",
            vdd="vdd",
            vss=GROUND,
        )
        netlist.add("VDD", parts.vsource(self.condition.vdd), p="vdd", n=GROUND)
        netlist.add("IBIAS", parts.isource(self.bias_current), p="vdd", n="ibias")
        netlist.add("VINP", parts.vsource(cm + difference / 2), p="inp", n=GROUND)
        netlist.add("VINN", parts.vsource(cm - difference / 2), p="inn", n=GROUND)
        netlist.add("CLP", parts.capacitor(self.load_farads), a="outp", b=GROUND)
        netlist.add("CLN", parts.capacitor(self.load_farads), a="outn", b=GROUND)
        return netlist.build("testbench", [ground(GROUND)])

    def _prepare_headroom(self) -> Simulation:
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=(Op(),),
            probes=["DUT.tail", "DUT.ref"],
        )

    @measurement(prepare=_prepare_headroom)
    def headroom(self, data: MeasurementData) -> dict[str, float]:
        op = data.sessions[0][0]
        return {
            "ibias": op.scalar_v("ibias"),
            "tail": op.scalar_v("tail", inside=["DUT"]),
            "ref": op.scalar_v("ref", inside=["DUT"]),
        }

    def _prepare_checked_recovery(
        self, period_s: float, large: float, small: float
    ) -> Simulation:
        return replace(
            self._prepare_recovery(period_s, large, small),
            probes=["DUT.tail", "DUT.ref"],
        )

    @measurement(prepare=_prepare_checked_recovery)
    def checked_recovery(
        self, data: MeasurementData, period_s: float, large: float, small: float
    ) -> Recovery:
        result = data.sessions[0][0]
        nodes = {
            "ibias": np.real(result.v("ibias")),
            "tail": np.real(result.v("tail", inside=["DUT"])),
            "ref": np.real(result.v("ref", inside=["DUT"])),
        }
        return Recovery(
            output=PreampBench.recovery.read(self, data, period_s, large, small),
            nodes={
                name: (float(np.min(values)), float(np.max(values)))
                for name, values in nodes.items()
            },
        )
