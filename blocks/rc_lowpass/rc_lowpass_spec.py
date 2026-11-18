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
from ledare.quantity.quantity import Quantity, value_in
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
        target = value_in(self.parameters.target_cutoff, "Hz")
        return use(
            self._bench(condition),
            RcLowpassBench.cutoff_frequency.call(target / 100, target * 100),
        )

    def _gain_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = value_in(self.parameters.target_cutoff, "Hz")
        return use(
            self._bench(condition), RcLowpassBench.passband_gain_db.call(target / 100)
        )

    def _capacitance_bench(self, condition: Condition) -> BenchUse[RcLowpassBench]:
        target = value_in(self.parameters.target_cutoff, "Hz")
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
        expect(Quantity(value=cutoff, unit="Hz"), "cutoff").within_relative(
            self.parameters.target_cutoff, value_in(required.max_cutoff_error, "1")
        )
        # A check of the circuit, not a requirement: unloaded, a first-order
        # low-pass passes a hundredth of its cutoff at 0 dB (less 0.0004 dB),
        # so a gain further from it says that something else divides the
        # signal.
        expect(Quantity(value=gain, unit="dB"), "passband_gain").within(
            Quantity(value=0, unit="dB"), Quantity(value=0.05, unit="dB")
        )
        # The capacitor's plates alone, at the PDK's density, without their
        # edges or the wiring: a floor that checks the measurement (its
        # sign, its frequency).
        input_capacitance = Quantity(value=capacitance, unit="F")
        expect(input_capacitance, "capacitance").at_least(
            Quantity(value=self._plates_farads(), unit="F")
        )
        expect(input_capacitance, "capacitance_budget").at_most(
            required.max_capacitance
        )

    def _plates_farads(self) -> float:
        """The capacitance of the capacitor's plates' area, at the density
        that the PDK gives its MIM capacitors."""
        density = value_in(
            self.pdk.capacitor_class("mim").descriptor.density, "fF/um^2"
        )
        width_um = units.length_nm(self.parameters.c_width) / 1000
        length_um = units.length_nm(self.parameters.c_length) / 1000
        return density * width_um * length_um * 1e-15

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)
