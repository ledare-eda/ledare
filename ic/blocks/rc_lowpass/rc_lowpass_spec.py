"""Specification of the RC low-pass filter."""

from __future__ import annotations

from ic.blocks.rc_lowpass.rc_lowpass_bench import RcLowpassBench
from ic.blocks.rc_lowpass.rc_lowpass_pb2 import RcLowpassParameters
from ic.ledare import units
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, temperatures
from ic.ledare.spec.spec import Spec, expect, spec

# The filter is passive: what it costs what drives it is the capacitance
# that the driver charges every time it moves the input, C V^2 for a swing
# of V. No use gives it a budget. The limit is the most that it had when
# the limit was set, after layout, 858 fF on sky130A and 826 fF on
# gf180mcuD, with a quarter more: at a given cutoff, a variant of a larger
# capacitor and a shorter resistor pays for its capacitance.
_MAX_CAPACITANCE_F = {"sky130A": 1.25 * 858e-15, "gf180mcuD": 1.25 * 826e-15}

# No use gives the filter room. The limit is its cell's area when the
# limit was set, 27.53 x 25.29 um on sky130A and 28.26 x 21.20 um on
# gf180mcuD, with a quarter more: a search pays for the area that it adds,
# and a change of the layout that makes the cell a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 696e-12, "gf180mcuD": 1.25 * 599e-12}


class RcLowpassSpec(Spec[RcLowpassParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> RcLowpassBench:
        return RcLowpassBench(self.dut, condition)

    def _cutoff_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = self.parameters.target_cutoff.hertz
        return use(
            self._bench(condition),
            RcLowpassBench.cutoff_frequency.call(target / 100, target * 100),
            RcLowpassBench.passband_gain_db.call(target / 100),
            RcLowpassBench.input_capacitance.call(target / 100),
        )

    @spec(corners() * temperatures(-40, 27, 125), benches=(_cutoff_bench,))
    def test_cutoff(self, condition: Condition, bench: RcLowpassBench) -> None:
        target = self.parameters.target_cutoff.hertz
        cutoff = bench.cutoff_frequency(target / 100, target * 100)
        expect(cutoff, "cutoff", "Hz").within_relative(target, 0.15)
        gain = bench.passband_gain_db(target / 100)
        expect(gain, "passband_gain", "dB").within(0, 0.05)
        capacitance = bench.input_capacitance(target / 100)
        # The capacitor's plates alone, at the PDK's density, without their
        # edges or the wiring: a floor that checks the measurement (its
        # sign, its frequency).
        expect(capacitance, "capacitance", "F").at_least(self._plates_farads())
        expect(capacitance, "capacitance_budget", "F").at_most(
            _MAX_CAPACITANCE_F[self.pdk.name]
        )

    def _plates_farads(self) -> float:
        """The capacitance of the capacitor's plates' area, at the density
        that the PDK gives its MIM capacitors."""
        density = self.pdk.capacitor_class("mim").descriptor.density_ff_per_um2
        width_um = units.length_nm(self.parameters.c_width) / 1000
        length_um = units.length_nm(self.parameters.c_length) / 1000
        return density * width_um * length_um * 1e-15

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )
