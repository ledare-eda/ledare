"""Specification of the voltage divider.

What a use requires, the limits on the ratio's error, the current and the
area, are the requirements (`requirements/<pdk>.textproto`), whose
comments say where each comes from.
"""

from __future__ import annotations

from ic.blocks.voltage_divider.voltage_divider_bench import VoltageDividerBench
from ic.blocks.voltage_divider.voltage_divider_pb2 import (
    VoltageDividerParameters,
    VoltageDividerRequirements,
)
from ic.ledare import units
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import Spec, expect, operating_point, spec


class VoltageDividerSpec(
    Spec[VoltageDividerParameters, VoltageDividerRequirements],
    no_activity=(
        "biased at DC: resistors across the supply, whose DC state carries "
        "their current"
    ),
):
    def _bench(self, condition: Condition) -> VoltageDividerBench:
        return VoltageDividerBench(self.dut, condition)

    @operating_point(typical=True)
    def across_supply(self, condition: Condition) -> Block:
        """The divider across the supply, as test_ratio and test_current
        simulate it: its current flows through every resistor."""
        return self._bench(condition).testbench()

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, VoltageDividerBench.measure.call()),),
    )
    def test_ratio(self, condition: Condition, bench: VoltageDividerBench) -> None:
        p = self.parameters
        measured = bench.measure()
        target = p.bottom_units / (p.top_units + p.bottom_units)
        expect(measured.ratio, "ratio").within_relative(
            target, self.requirements.max_ratio_error
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, VoltageDividerBench.measure.call()),),
    )
    def test_current(self, condition: Condition, bench: VoltageDividerBench) -> None:
        """The current that the divider draws from its input, the supply."""
        measured = bench.measure()
        expect(measured.current, "current_budget", "A").at_most(
            self.requirements.max_current.amperes
        )

    @spec(benches=((_bench, VoltageDividerBench.measure.call()),))
    def test_resistance(self, condition: Condition, bench: VoltageDividerBench) -> None:
        """The total resistance is close to the estimate from the PDK's sheet
        and end resistance, at the nominal condition: a check of the
        circuit against the PDK's descriptor, not what a use requires."""
        p = self.parameters
        resistor = self.pdk.resistor_class("poly_high").descriptor
        width = resistor.fixed_width_nm or resistor.min_width_nm
        squares = units.length_nm(p.unit_length) / width
        unit = resistor.sheet_resistance.ohms * squares + resistor.end_resistance.ohms
        estimate = unit * (p.top_units + p.bottom_units)
        measured = bench.measure()
        expect(measured.total_resistance, "total_resistance", "ohm").within_relative(
            estimate, 0.1
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
