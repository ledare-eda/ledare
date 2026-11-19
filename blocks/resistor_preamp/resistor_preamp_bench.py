"""Bias headroom diagnostics for the resistor-load preamplifier.

The bench is the preamplifier's (blocks/preamp/preamp_bench.py), whose
fixtures, preparations and readers stand apart (decisions/specs.md, "A
bench holds its fixtures, its preparations and its readers apart, ..."),
and so do its own: its preparations probe the preamplifier's fixtures'
`tail` and `ref`, and its readers, their `self` an `object`, read their
parameters and their data alone, the checked recovery the preamplifier's
recovery through the reading that the two share, `recovery_difference`.
"""

from __future__ import annotations

from dataclasses import replace

import numpy as np

from blocks.preamp.preamp_bench import PreampBench, recovery_difference
from blocks.resistor_preamp.resistor_preamp_pb2 import (
    Headroom,
    Recovery,
    VoltageRange,
)
from ledare.quantity.quantity import Quantity
from ledare.sim.simulator import Op
from ledare.spec.bench import MeasurementData, Simulation, measurement


class ResistorPreampBench(PreampBench):
    def _prepare_headroom(self) -> Simulation:
        return Simulation(
            bench=self.testbench(),
            condition=self.condition,
            analyses=(Op(),),
            probes=["DUT.tail", "DUT.ref"],
        )

    @measurement(prepare=_prepare_headroom, result=Headroom)
    def headroom(self: object, data: MeasurementData) -> Headroom:
        op = data.sessions[0][0]
        return Headroom(
            voltages={
                "ibias": Quantity(value=op.scalar_v("ibias"), unit="V"),
                "tail": Quantity(value=op.scalar_v("tail", inside=["DUT"]), unit="V"),
                "ref": Quantity(value=op.scalar_v("ref", inside=["DUT"]), unit="V"),
            }
        )

    def _prepare_checked_recovery(
        self, period_s: float, large: float, small: float
    ) -> Simulation:
        return replace(
            self._prepare_recovery(period_s, large, small),
            probes=["DUT.tail", "DUT.ref"],
        )

    @measurement(prepare=_prepare_checked_recovery, result=Recovery)
    def checked_recovery(
        self: object, data: MeasurementData, period_s: float, large: float, small: float
    ) -> Recovery:
        result = data.sessions[0][0]
        nodes = {
            "ibias": np.real(result.v("ibias")),
            "tail": np.real(result.v("tail", inside=["DUT"])),
            "ref": np.real(result.v("ref", inside=["DUT"])),
        }
        return Recovery(
            output=recovery_difference(data, period_s, large, small),
            nodes={
                name: VoltageRange(
                    low=Quantity(value=float(np.min(values)), unit="V"),
                    high=Quantity(value=float(np.max(values)), unit="V"),
                )
                for name, values in nodes.items()
            },
        )
