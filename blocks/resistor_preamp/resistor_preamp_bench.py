"""Bias headroom diagnostics for the resistor-load preamplifier."""

from __future__ import annotations

from dataclasses import replace

import numpy as np

from blocks.preamp.preamp_bench import PreampBench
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
    def headroom(self, data: MeasurementData) -> Headroom:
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
                name: VoltageRange(
                    low=Quantity(value=float(np.min(values)), unit="V"),
                    high=Quantity(value=float(np.max(values)), unit="V"),
                )
                for name, values in nodes.items()
            },
        )
