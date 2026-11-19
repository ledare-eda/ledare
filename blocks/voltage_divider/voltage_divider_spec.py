"""Specification of the voltage divider.

What a use requires, the limits on the ratio's error and its spread, the
current and the area, are the requirements (`requirements/<pdk>.txtpb`),
whose comments say where each comes from.
"""

from __future__ import annotations

from blocks.voltage_divider.voltage_divider_bench import VoltageDividerBench
from blocks.voltage_divider.voltage_divider_pb2 import (
    DividerMeasurement,
    VoltageDividerParameters,
    VoltageDividerRequirements,
)
from ledare import units
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, temperatures
from ledare.spec.spec import (
    RESISTOR_SIZE,
    MonteCarlo,
    Samples,
    Spec,
    expect,
    operating_point,
    sigma,
    spec,
)

# How many Monte Carlo samples test_ratio_spread takes: eight of each
# PDK's sessions, at which the 95 % upper bound of a standard deviation is
# 1.17 times its estimate.
_SAMPLES = 64


class VoltageDividerSpec(
    Spec[VoltageDividerParameters, VoltageDividerRequirements],
    no_activity=(
        "biased at DC: resistors across the supply, whose DC state carries "
        "their current"
    ),
):
    def _bench(self, condition: Condition) -> VoltageDividerBench:
        return VoltageDividerBench(self.dut, condition)

    def _measured(self, condition: Condition) -> BenchUse[VoltageDividerBench]:
        """The divider's figures across the supply, which the bench binds."""
        bench = self._bench(condition)
        return use(bench, bench.measure())

    @operating_point(typical=True)
    def across_supply(self, condition: Condition) -> Block:
        """The divider across the supply, as test_ratio and test_current
        simulate it: its current flows through every resistor."""
        return self._bench(condition).testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        measured=_measured,
    )
    def test_ratio(self, condition: Condition, measured: DividerMeasurement) -> None:
        p = self.parameters
        target = p.bottom_units / (p.top_units + p.bottom_units)
        expect(measured.ratio, "ratio").within_relative(
            Quantity(value=target, unit="1"),
            value_in(self.requirements.max_ratio_error, "1"),
        )

    @spec(measured=MonteCarlo(_measured, _SAMPLES))
    def test_ratio_spread(
        self, condition: Condition, measured: Samples[DividerMeasurement]
    ) -> None:
        """The ratio's 3-sigma spread from its units' mismatch, relative
        to its target, over Monte Carlo samples at the nominal condition:
        the spread that its resistors' mismatch gives what its use
        requires, so it holds a PDK's guideline on resistors' size
        (`RESISTOR_SIZE`), which the sign-off table rates by it."""
        p = self.parameters
        target = p.bottom_units / (p.top_units + p.bottom_units)
        ratios = [sample.ratio for sample in measured]
        expect(3 * sigma(ratios) / target, "ratio_3sigma", holds=RESISTOR_SIZE).at_most(
            self.requirements.max_ratio_3sigma
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        measured=_measured,
    )
    def test_current(self, condition: Condition, measured: DividerMeasurement) -> None:
        """The current that the divider draws from its input, the supply."""
        expect(measured.current, "current_budget").at_most(
            self.requirements.max_current
        )

    @spec(measured=_measured)
    def test_resistance(
        self, condition: Condition, measured: DividerMeasurement
    ) -> None:
        """The total resistance is close to the estimate from the PDK's sheet
        and end resistance, at the nominal condition: a check of the
        circuit against the PDK's descriptor, not what a use requires."""
        p = self.parameters
        resistor = self.pdk.resistor_class("poly_high").descriptor
        width = resistor.fixed_width_nm or resistor.min_width_nm
        squares = units.length_nm(p.unit_length) / width
        sheet = value_in(resistor.sheet_resistance, "ohm/sq")
        unit = sheet * squares + value_in(resistor.end_resistance, "ohm")
        estimate = unit * (p.top_units + p.bottom_units)
        expect(measured.total_resistance, "total_resistance").within_relative(
            Quantity(value=estimate, unit="ohm"), 0.1
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = self.layout_size().area
        expect(area, "area").at_most(self.requirements.max_area)
