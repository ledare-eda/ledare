"""Bias headroom diagnostics for the resistor-load preamplifier."""

from __future__ import annotations

from dataclasses import dataclass, replace

import numpy as np

from ic.blocks.preamp.preamp_bench import PreampBench
from ic.ledare.sim.simulator import Op
from ic.ledare.spec.bench import MeasurementData, Simulation, measurement


@dataclass(frozen=True)
class Recovery:
    output: float
    nodes: dict[str, tuple[float, float]]


class ResistorPreampBench(PreampBench):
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
