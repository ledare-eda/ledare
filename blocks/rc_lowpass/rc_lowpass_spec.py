"""Specification of the RC low-pass filter.

What a use requires, the limits on the cutoff's error, the capacitance
and the area, are the requirements (`requirements/<pdk>.txtpb`),
whose comments say where each comes from.
"""

from __future__ import annotations

from blocks.rc_lowpass.rc_lowpass_bench import RcLowpassBench
from blocks.rc_lowpass.rc_lowpass_pb2 import (
    RcLowpassParameters,
    RcLowpassRequirements,
)
from ledare import units
from ledare.quantity import quantity
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, temperatures
from ledare.spec.spec import Spec, expect, spec


class RcLowpassSpec(
    Spec[RcLowpassParameters, RcLowpassRequirements],
    no_operating_point="a resistor into an unloaded capacitor: no DC current",
    no_activity="its current is its driver's signal",
):
    def _bench(self, condition: Condition) -> RcLowpassBench:
        return RcLowpassBench(self.dut, condition)

    def _cutoff_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = self.parameters.target_cutoff.hertz
        return use(
            self._bench(condition),
            RcLowpassBench.cutoff_frequency.call(target / 100, target * 100),
        )

    def _gain_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = self.parameters.target_cutoff.hertz
        return use(
            self._bench(condition), RcLowpassBench.passband_gain_db.call(target / 100)
        )

    def _capacitance_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = self.parameters.target_cutoff.hertz
        return use(
            self._bench(condition), RcLowpassBench.input_capacitance.call(target / 100)
        )

    @spec(
        corners() * temperatures(-40, 27, 125),
        cutoff=_cutoff_bench,
        gain=_gain_bench,
        capacitance=_capacitance_bench,
    )
    def test_cutoff(
        self, condition: Condition, cutoff: float, gain: float, capacitance: float
    ) -> None:
        required = self.requirements
        target = self.parameters.target_cutoff.hertz
        expect(cutoff, "cutoff", "Hz").within_relative(
            target, required.max_cutoff_error
        )
        # A check of the circuit, not a requirement: unloaded, a first-order
        # low-pass passes a hundredth of its cutoff at 0 dB (less 0.0004 dB),
        # so a gain further from it says that something else divides the
        # signal.
        expect(gain, "passband_gain", "dB").within(0, 0.05)
        # The capacitor's plates alone, at the PDK's density, without their
        # edges or the wiring: a floor that checks the measurement (its
        # sign, its frequency).
        expect(capacitance, "capacitance", "F").at_least(self._plates_farads())
        expect(capacitance, "capacitance_budget", "F").at_most(
            required.max_capacitance.farads
        )

    def _plates_farads(self) -> float:
        """The capacitance of the capacitor's plates' area, at the density
        that the PDK gives its MIM capacitors."""
        density = quantity.value_in(
            self.pdk.capacitor_class("mim").descriptor.density, "fF/um^2"
        )
        width_um = units.length_nm(self.parameters.c_width) / 1000
        length_um = units.length_nm(self.parameters.c_length) / 1000
        return density * width_um * length_um * 1e-15

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )
