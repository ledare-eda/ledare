"""A three-bit coarse current trim DAC with a specified current receiver.

The application updates its code at 1 MS/s and reads the differential
current 500 ns after its complementary input edges finish. Endpoint gain
and offset may be calibrated; DNL and INL leave room for mismatch and die
gradients. Its complementary controls are supplied by the parent. See
README.md for the budgets and the limits of this receiver model.
"""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.current_dac.current_dac_bench import CurrentDacBench, TransferCurve
from ic.blocks.current_dac.current_dac_pb2 import CurrentDacParameters
from ic.ledare.parameters_pb2 import NoRequirements
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, pvt, sweep
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    gradient_sensitivities,
    spec,
)

_MAX_SYSTEMATIC_LSB = 0.05
_MAX_MATCHING_3SIGMA_LSB = 0.25
_GRADIENT_SHARE = 0.1
_SAMPLES = 100

# Separate absolute checks prevent endpoint normalization from concealing
# a weak current source or an incorrectly scaled array. Three percent
# gain and 0.15 LSB of offset can be removed by the parent's endpoint trim.
_MAX_GAIN_ERROR = 0.03
_MAX_OFFSET_LSB = 0.15
_CURRENT_TOLERANCE = 0.1
_MAX_CURRENT_A = 49.5e-6
_SOURCE_HEADROOM_V = 0.4
# Selected cells, 4058 um^2 on GF180MCU and 3412 um^2 on SKY130,
# rounded up to whole square micrometres, with a quarter more. No parent
# supplies a floorplan; this is a regression ceiling, not an area budget
# inferred from a converter (see ic/blocks/README.md, Area and power).
_MAX_AREA_M2 = {"gf180mcuD": 1.25 * 4058e-12, "sky130A": 1.25 * 3412e-12}

# The receiver keeps both outputs in this range. Each boundary and the
# centre get the entire code transfer, rather than only the endpoints.
_OUTPUT_CASES = (
    (0.35, 0.35, 0.0),
    (0.5, 0.5, 0.0),
    (0.65, 0.65, 0.0),
    (0.35, 0.65, 0.0),
    (0.65, 0.35, 0.0),
    # The dynamic receiver's code-dependent DC drops must not be fitted
    # away by comparing each transient only to its own loaded DC point.
    (0.5, 0.5, 100.0),
)

# A 1 MS/s code period leaves 500 ns after the input edges for recovery.
# The current must then stay in band for the remaining observation window.
# Each output sees 100 ohms to an ideal half-supply source, a defined input
# impedance with at most 4 mV of nominal DC drop. This measures the DAC's
# recovery under that load; it does not establish a TIA's bandwidth or
# closed-loop response. Control-drive energy is bounded separately below.
_RECEIVER_RESISTANCE_OHMS = 100.0
_SETTLING_S = 500e-9
_OBSERVE_S = 600e-9
_DYNAMIC_ERROR_LSB = 0.05
_TRANSITIONS = ((0, 7), (7, 0), (3, 4), (4, 3))

# An update's digital drive may cost at most one extra 5 uA reference leg
# over the 1 us period: 9 pJ at 1.8 V, 16.5 pJ at 3.3 V. This is a chosen
# fixed example budget, including vdd's dummy-switch gate; it does not
# scale with a variant's bias or the PVT supply. DC current is separate.
_MAX_DRIVE_ENERGY_J = {"sky130A": 9e-12, "gf180mcuD": 16.5e-12}


class CurrentDacSpec(Spec[CurrentDacParameters, NoRequirements]):
    def _bench(self, condition: Condition) -> CurrentDacBench:
        return CurrentDacBench(
            self.dut, condition, self.parameters.reference_current.amperes
        )

    def operating_point(self, condition: Condition) -> Block:
        """Midcode with both outputs held at half the supply.

        This is the loading used by the matching and nominal-gradient
        measurements, and by the extracted wiring-drop calibration.
        """
        return self._bench(condition).testbench(4, condition.vdd / 2)

    def _check_linearity(self, curve: TransferCurve) -> None:
        for name, value in curve.linearity().items():
            expect(value, name, "LSB").within(0, _MAX_SYSTEMATIC_LSB)
        expect(curve.gain_error, "gain_error").within(0, _MAX_GAIN_ERROR)
        expect(curve.offset_lsb, "offset", "LSB").within(0, _MAX_OFFSET_LSB)

    def _transfer_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        positive, negative, resistance = _OUTPUT_CASES[int(condition["output_case"])]
        return use(
            self._bench(condition),
            CurrentDacBench.transfer.call(
                positive * condition.vdd,
                output_negative_voltage=negative * condition.vdd,
                receiver_resistance_ohms=resistance,
            ),
        )

    @spec(
        pvt * sweep("output_case", *range(len(_OUTPUT_CASES))),
        benches=(_transfer_bench,),
    )
    def test_transfer(self, condition: Condition, bench: CurrentDacBench) -> None:
        """PVT linearity, absolute gain and offset, and every code's current.

        The fixed current ceiling prevents a variant improving matching
        simply by raising its reference without paying for that current.
        """
        positive, negative, resistance = _OUTPUT_CASES[int(condition["output_case"])]
        curve = bench.transfer(
            positive * condition.vdd,
            output_negative_voltage=negative * condition.vdd,
            receiver_resistance_ohms=resistance,
        )
        self._check_linearity(curve)
        expected = 9 * self.parameters.reference_current.amperes
        expect(float(np.max(curve.current_budget_a)), "current_budget", "A").at_most(
            _MAX_CURRENT_A
        )
        for code, current in enumerate(curve.current_budget_a):
            expect(float(current), f"current_code{code}", "A").within_relative(
                expected, _CURRENT_TOLERANCE
            )
            expect(
                float(curve.input_voltage_v[code]), f"input_voltage_code{code}", "V"
            ).at_most(condition.vdd - _SOURCE_HEADROOM_V)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """A fixed area ceiling makes a sweep pay for larger matching units."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )

    def measure_linearity(
        self, condition: Condition, bench: CurrentDacBench
    ) -> dict[str, float]:
        """Signed errors for one array realization, never an absolute maximum."""
        return bench.transfer().linearity()

    @spec(benches=(MonteCarlo((_bench, CurrentDacBench.transfer.call()), _SAMPLES),))
    def test_matching(
        self, condition: Condition, values: BenchSamples[CurrentDacBench]
    ) -> None:
        """Worst per-code 3-sigma spread at nominal PVT, from 100 samples.

        This is a standard deviation for each signed DNL or INL entry,
        not a yield claim on the maximum error across an entire transfer.
        Systematic error is checked independently by test_transfer.
        """
        samples = [self.measure_linearity(bench.condition, bench) for bench in values]
        for name in samples[0]:
            spread = 3 * float(np.std([sample[name] for sample in samples], ddof=1))
            expect(spread, f"{name}_3sigma", "LSB").at_most(_MAX_MATCHING_3SIGMA_LSB)

    @spec(benches=(Gradients((_bench, CurrentDacBench.transfer.call())),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[CurrentDacBench]
    ) -> None:
        """Each gradient's worst direction consumes at most 0.025 LSB.

        Central finite differences are taken on each signed code error
        before reducing the directions. A maximum absolute DNL or INL
        before differentiation would hide odd response at a centroid.
        The gradients assumed by process.py are not PDK guarantees.
        """
        budget = _GRADIENT_SHARE * _MAX_MATCHING_3SIGMA_LSB
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        factor = budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        for name, gradient in gradient_sensitivities(
            [self.measure_linearity(bench.condition, bench) for bench in values]
        ).items():
            expect(
                gradient.threshold.worst,
                f"{name}_per_threshold_gradient",
                "LSB*m/V",
            ).at_most(threshold)
            expect(
                gradient.current_factor.worst,
                f"{name}_per_current_factor_gradient",
                "LSB/(%/mm)",
            ).at_most(factor)

    def _code_transition_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        before, after = _TRANSITIONS[int(condition["transition"])]
        return use(
            self._bench(condition),
            CurrentDacBench.transition.call(
                before,
                after,
                rise_s=1e-09,
                observe_s=_OBSERVE_S,
                receiver_resistance_ohms=_RECEIVER_RESISTANCE_OHMS,
            ),
        )

    @spec(
        pvt * sweep("transition", *range(len(_TRANSITIONS))),
        benches=(_code_transition_bench,),
    )
    def test_code_transition(
        self, condition: Condition, bench: CurrentDacBench
    ) -> None:
        """Full-scale and major-carry updates into the 100-ohm receiver.

        Both digital polarities ramp in 1 ns with zero relative skew.
        Timing skew can be characterized with the bench's skew_s argument;
        this spec assumes the parent supplies the stated complementary edges.
        """
        before, after = _TRANSITIONS[int(condition["transition"])]
        response = bench.transition(
            before,
            after,
            rise_s=1e-9,
            observe_s=_OBSERVE_S,
            receiver_resistance_ohms=_RECEIVER_RESISTANCE_OHMS,
        )
        expect(abs(response.error_lsb(_SETTLING_S)), "sampled_error", "LSB").at_most(
            _DYNAMIC_ERROR_LSB
        )
        expect(response.settling_s(_DYNAMIC_ERROR_LSB), "settling", "s").at_most(
            _SETTLING_S
        )
        expect(response.drive_energy_j, "drive_energy", "J").at_least(0)
        expect(response.drive_energy_j, "drive_energy_budget", "J").at_most(
            _MAX_DRIVE_ENERGY_J[self.pdk.name]
        )
