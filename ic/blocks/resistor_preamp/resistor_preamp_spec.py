"""The SKY130 preamplifier driving the StrongARM's input load."""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.preamp.preamp_bench import PreampBench
from ic.blocks.resistor_preamp.resistor_preamp_bench import ResistorPreampBench
from ic.blocks.resistor_preamp.resistor_preamp_pb2 import (
    ResistorPreampParameters,
    ResistorPreampRequirements,
)
from ic.ledare import units
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, pvt, temperatures
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    gradient_sensitivity,
    spec,
)

# Same interface and behavioral budgets as the existing preamp's SKY130
# specification: 2 ns StrongARM clock, 50 fF per output, 10 dB gain,
# 15 mV input-referred offset at three sigma, and recovery from a SAR step.
_PERIOD = 2e-9
_LOAD = 50e-15
_OFFSET = 15e-3
# Provisional exploration ceiling, not an allocated ADC power budget.
_MAX_CURRENT = 500e-6
_MAX_AREA = 1000e-12


class ResistorPreampSpec(Spec[ResistorPreampParameters, ResistorPreampRequirements]):
    def _bench(self, condition: Condition) -> ResistorPreampBench:
        return ResistorPreampBench(
            self.dut,
            condition,
            self.parameters.bias_current.amperes,
            condition.vdd / 2,
            _LOAD,
        )

    def operating_point(self, condition: Condition) -> Block:
        return self._bench(condition).testbench()

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_frequency_response(self, condition: Condition, bench: PreampBench) -> None:
        measured = bench.measure()
        expect(measured.gain_db, "gain", "dB").at_least(10)
        expect(measured.bandwidth_hz, "bandwidth", "Hz").at_least(
            4.6 / (np.pi * _PERIOD)
        )

    @spec(pvt, benches=((_bench, PreampBench.measure.call()),))
    def test_operating_point(self, condition: Condition, bench: PreampBench) -> None:
        measured = bench.measure()
        expect(measured.output_common_mode, "output_common_mode", "V").between(
            0.5 * condition.vdd,
            0.8 * condition.vdd,
        )
        expect(measured.supply_current, "supply_current", "A").within_relative(
            self.parameters.bias_current.amperes * (1 + self.parameters.tail_ratio),
            0.1,
        )
        expect(measured.supply_current, "supply_current_budget", "A").at_most(
            _MAX_CURRENT
        )
        expect(measured.offset, "systematic_offset", "V").within(0, 1e-3)

    def _recovery(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.checked_recovery.call(
                _PERIOD,
                condition.vdd / 2,
                5e-3,
                self.parameters.replica_bias,
            ),
        )

    @spec(pvt, benches=(_recovery,))
    def test_recovery(self, condition: Condition, bench: ResistorPreampBench) -> None:
        result = bench.checked_recovery(
            _PERIOD, condition.vdd / 2, 5e-3, self.parameters.replica_bias
        )
        expect(result.output, "output_after_large_input", "V").at_least(5e-3)
        for name, (low, high) in result.nodes.items():
            expect(low, name + "_recovery_min", "V").at_least(0)
            expect(high, name + "_recovery_max", "V").at_most(condition.vdd)

    def _offset(self, condition: Condition) -> BenchUse[PreampBench]:
        return use(self._bench(condition), PreampBench.offset.call())

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=(MonteCarlo(_offset, samples=50),),
    )
    def test_offset(
        self, condition: Condition, samples: BenchSamples[PreampBench]
    ) -> None:
        values = np.array([bench.offset() for bench in samples])
        expect(3 * float(np.std(values, ddof=1)), "offset_3sigma", "V").at_most(_OFFSET)
        expect(abs(float(np.mean(values))), "offset_mean", "V").at_most(3e-3)

    @spec(benches=(Gradients((_bench, PreampBench.offset.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[PreampBench]
    ) -> None:
        sensitivity = gradient_sensitivity([bench.offset() for bench in values])
        expect(
            sensitivity.threshold.worst, "offset_per_threshold_gradient", "m"
        ).at_most(
            0.1 * _OFFSET / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name],
        )
        expect(
            sensitivity.current_factor.worst,
            "offset_per_current_factor_gradient",
            "V/(%/mm)",
        ).at_most(
            0.1
            * _OFFSET
            / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name],
        )

    def _headroom(self, condition: Condition) -> BenchUse[ResistorPreampBench]:
        return use(
            self._bench(condition),
            ResistorPreampBench.headroom.call(self.parameters.replica_bias),
        )

    @spec(pvt, benches=(_headroom,))
    def test_bias_headroom(
        self, condition: Condition, bench: ResistorPreampBench
    ) -> None:
        for name, voltage in bench.headroom(self.parameters.replica_bias).items():
            expect(voltage, name + "_voltage", "V").between(0, condition.vdd)

    @spec()
    def test_area(self, condition: Condition) -> None:
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(_MAX_AREA)
