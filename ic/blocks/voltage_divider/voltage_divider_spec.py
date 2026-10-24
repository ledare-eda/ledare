"""Specification of the voltage divider."""

from __future__ import annotations

from ic.blocks.voltage_divider.voltage_divider_bench import VoltageDividerBench
from ic.blocks.voltage_divider.voltage_divider_pb2 import VoltageDividerParameters
from ic.ledare import units
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

# No use gives the divider a budget: it draws its input's voltage over its
# resistance from what drives `vin`, the supply in the bench. The limit is
# the most that it drew when the limit was set, over corners and
# temperatures, before and after layout, 99.6 uA on sky130A (at -40 C,
# where its 18.1 kOhm is lowest) and 224 uA on gf180mcuD (at 125 C,
# 14.7 kOhm), with a quarter more: a variant of shorter units, which take
# less area, pays for their current.
_MAX_CURRENT = {"sky130A": 1.25 * 99.6e-6, "gf180mcuD": 1.25 * 224e-6}

# No use gives the divider room. The limit is its cell's area when the
# limit was set, 5.32 x 10.29 um on sky130A and 6.84 x 7.84 um on
# gf180mcuD, with a quarter more: a search pays for the area that it adds,
# and a change of the layout that makes the cell a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 54.7e-12, "gf180mcuD": 1.25 * 53.6e-12}


class VoltageDividerSpec(Spec[VoltageDividerParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> VoltageDividerBench:
        return VoltageDividerBench(self.dut, condition)

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, VoltageDividerBench.measure.call()),),
    )
    def test_ratio(self, condition: Condition, bench: VoltageDividerBench) -> None:
        p = self.parameters
        measured = bench.measure()
        target = p.bottom_units / (p.top_units + p.bottom_units)
        expect(measured.ratio, "ratio").within_relative(target, 0.001)

    @spec(
        corners() * temperatures(-40, 27, 125),
        benches=((_bench, VoltageDividerBench.measure.call()),),
    )
    def test_current(self, condition: Condition, bench: VoltageDividerBench) -> None:
        """The current that the divider draws from its input, the supply."""
        measured = bench.measure()
        expect(measured.current, "current_budget", "A").at_most(
            _MAX_CURRENT[self.pdk.name]
        )

    @spec(benches=((_bench, VoltageDividerBench.measure.call()),))
    def test_resistance(self, condition: Condition, bench: VoltageDividerBench) -> None:
        """The total resistance is close to the estimate from the PDK's sheet
        and end resistance, at the nominal condition."""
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
            _MAX_AREA_M2[self.pdk.name]
        )
