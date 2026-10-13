"""Specification of the voltage divider."""

from __future__ import annotations

from ic.blocks.voltage_divider.voltage_divider_bench import VoltageDividerBench
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParams
from ic.ledare import units
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import Spec, expect, spec


class VoltageDividerSpec(Spec):
    @spec(corners() * temperatures(-40, 27, 125))
    def test_ratio(self, condition: Condition) -> None:
        assert isinstance(self.params, VoltageDividerParams)
        p = self.params
        measured = VoltageDividerBench(self.dut, condition).measure()
        target = p.bottom_units / (p.top_units + p.bottom_units)
        expect(measured.ratio, "ratio").within_relative(target, 0.001)

    @spec()
    def test_resistance(self, condition: Condition) -> None:
        """The total resistance is close to the estimate from the PDK's sheet
        and end resistance, at the nominal condition."""
        assert isinstance(self.params, VoltageDividerParams)
        p = self.params
        resistor = self.pdk.resistor_class("poly_high").descriptor
        width = resistor.fixed_width_nm or resistor.min_width_nm
        squares = units.length_nm(p.unit_length) / width
        unit = resistor.sheet_resistance.ohms * squares + resistor.end_resistance.ohms
        estimate = unit * (p.top_units + p.bottom_units)
        measured = VoltageDividerBench(self.dut, condition).measure()
        expect(measured.total_resistance, "total_resistance", "ohm").within_relative(
            estimate, 0.1
        )
