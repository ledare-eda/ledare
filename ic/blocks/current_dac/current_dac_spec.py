"""A three-bit coarse current trim DAC with a specified current receiver.

The application updates its code at 1 MS/s and reads the differential
current 500 ns after its complementary input edges finish. Endpoint gain
and offset may be calibrated; DNL and INL leave room for mismatch and die
gradients. Its complementary controls are supplied by the parent. See
README.md for the budgets and the limits of this receiver model.

What a use requires, the receiver's range and resistance and the limits
on the linearity, the gain and offset, the mismatch, the current and its
headroom, the updates' settling and drive energy and the area, are the
requirements (`requirements/<pdk>.textproto`), whose comments say where
each comes from.
"""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.current_dac.current_dac_bench import CurrentDacBench, TransferCurve
from ic.blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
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
    operating_point,
    sigma,
    spec,
)

# The change that each gradient across the die may cause: a tenth of the
# budget for mismatch, the share that every spec gives a gradient.
_GRADIENT_SHARE = 0.1
_SAMPLES = 100

# Each code's current is within this fraction of nine reference currents,
# the parameters' design current: a check that the array draws what its
# reference sets, as the OTA's of its supply current against its bias; the
# requirements' fixed ceiling bounds what it costs.
_CURRENT_TOLERANCE = 0.1

# The static tests' cases: where the receiver holds each output, at the
# lowest, the middle or the highest of its range, and whether through its
# resistance rather than an ideal clamp. Each boundary and the centre get
# the entire code transfer, rather than only the endpoints.
_OUTPUT_CASES = (
    ("lowest", "lowest", False),
    ("middle", "middle", False),
    ("highest", "highest", False),
    ("lowest", "highest", False),
    ("highest", "lowest", False),
    # The dynamic receiver's code-dependent DC drops must not be fitted
    # away by comparing each transient only to its own loaded DC point.
    ("middle", "middle", True),
)

# The updates observe the current after the input edges for a fifth longer
# than the requirements' settling time, after which it must stay in band:
# 600 ns, for 500 ns of settling.
_OBSERVATION_PER_SETTLING = 1.2
_TRANSITIONS = ((0, 7), (7, 0), (3, 4), (4, 3))


class CurrentDacSpec(
    Spec[CurrentDacParameters, CurrentDacRequirements],
    no_activity=(
        "steered DC: nothing in it switches between code updates, and its "
        "DC states carry each code's currents"
    ),
):
    def _bench(self, condition: Condition) -> CurrentDacBench:
        return CurrentDacBench(
            self.dut, condition, self.parameters.reference_current.amperes
        )

    def _levels(self, condition: Condition) -> dict[str, float]:
        """The lowest, the middle and the highest of the voltages at which
        the receiver holds the outputs, in volts."""
        required = self.requirements
        lowest = required.lowest_output_per_supply
        highest = required.highest_output_per_supply
        return {
            "lowest": lowest * condition.vdd,
            "middle": (lowest + highest) / 2 * condition.vdd,
            "highest": highest * condition.vdd,
        }

    def _middle(self, condition: Condition) -> float:
        """The middle of the receiver's range, where it holds both outputs
        for the operating point, the mismatch, the gradients and the
        updates."""
        return self._levels(condition)["middle"]

    @operating_point(typical=True)
    def midcode(self, condition: Condition) -> Block:
        """Midcode with both outputs held at the middle of the receiver's
        range.

        This is the loading used by the matching and nominal-gradient
        measurements, and by the extracted wiring-drop calibration.
        """
        return self._bench(condition).testbench(4, self._middle(condition))

    @operating_point()
    def full_scale_outp(self, condition: Condition) -> Block:
        """Code 7, both outputs at the middle of the receiver's range:
        every unit's current through outp, but the dummy LSB's, which
        always flows through outn; outp's largest current."""
        return self._bench(condition).testbench(7, self._middle(condition))

    @operating_point()
    def full_scale_outn(self, condition: Condition) -> Block:
        """Code 0, both outputs at the middle of the receiver's range:
        every unit's current through outn, its largest."""
        return self._bench(condition).testbench(0, self._middle(condition))

    def _check_linearity(self, curve: TransferCurve) -> None:
        required = self.requirements
        for name, value in curve.linearity().items():
            expect(value, name, "LSB").within(0, required.max_systematic_error_lsb)
        expect(curve.gain_error, "gain_error").within(0, required.max_gain_error)
        expect(curve.offset_lsb, "offset", "LSB").within(0, required.max_offset_lsb)

    def _output_case(self, condition: Condition) -> tuple[float, float, float]:
        """The voltages at which test_transfer's case holds outp and outn,
        and the resistance through which it holds them, 0 for a clamp."""
        positive, negative, loaded = _OUTPUT_CASES[int(condition["output_case"])]
        levels = self._levels(condition)
        resistance = self.requirements.receiver_resistance.ohms if loaded else 0.0
        return levels[positive], levels[negative], resistance

    def _transfer_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        positive, negative, resistance = self._output_case(condition)
        return use(
            self._bench(condition),
            CurrentDacBench.transfer.call(
                positive,
                output_negative_voltage=negative,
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
        positive, negative, resistance = self._output_case(condition)
        curve = bench.transfer(
            positive,
            output_negative_voltage=negative,
            receiver_resistance_ohms=resistance,
        )
        self._check_linearity(curve)
        required = self.requirements
        expected = 9 * self.parameters.reference_current.amperes
        expect(float(np.max(curve.current_budget_a)), "current_budget", "A").at_most(
            required.max_current.amperes
        )
        for code, current in enumerate(curve.current_budget_a):
            expect(float(current), f"current_code{code}", "A").within_relative(
                expected, _CURRENT_TOLERANCE
            )
            expect(
                float(curve.input_voltage_v[code]), f"input_voltage_code{code}", "V"
            ).at_most(condition.vdd - required.min_source_headroom.volts)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """A fixed area ceiling makes a sweep pay for larger matching units."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def _middle_transfer_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        """The transfer with both outputs clamped at the middle of the
        receiver's range."""
        return use(
            self._bench(condition),
            CurrentDacBench.transfer.call(self._middle(condition)),
        )

    def measure_linearity(
        self, condition: Condition, bench: CurrentDacBench
    ) -> dict[str, float]:
        """Signed errors for one array realization, never an absolute maximum."""
        return bench.transfer(self._middle(condition)).linearity()

    @spec(benches=(MonteCarlo(_middle_transfer_bench, _SAMPLES),))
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
            spread = 3 * sigma([sample[name] for sample in samples])
            expect(spread, f"{name}_3sigma", "LSB").at_most(
                self.requirements.max_matching_3sigma_lsb
            )

    @spec(benches=(Gradients(_middle_transfer_bench),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[CurrentDacBench]
    ) -> None:
        """Each gradient's worst direction consumes at most a tenth of the
        mismatch budget.

        Central finite differences are taken on each signed code error
        before reducing the directions. A maximum absolute DNL or INL
        before differentiation would hide odd response at a centroid.
        The gradients assumed by process.py are not PDK guarantees.
        """
        budget = _GRADIENT_SHARE * self.requirements.max_matching_3sigma_lsb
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
        required = self.requirements
        return use(
            self._bench(condition),
            CurrentDacBench.transition.call(
                before,
                after,
                rise_s=1e-09,
                observe_s=_OBSERVATION_PER_SETTLING
                * required.max_settling_time.seconds,
                output_voltage=self._middle(condition),
                receiver_resistance_ohms=required.receiver_resistance.ohms,
            ),
        )

    @spec(
        pvt * sweep("transition", *range(len(_TRANSITIONS))),
        benches=(_code_transition_bench,),
    )
    def test_code_transition(
        self, condition: Condition, bench: CurrentDacBench
    ) -> None:
        """Full-scale and major-carry updates into the receiver's resistance,
        to the middle of its range.

        Both digital polarities ramp in 1 ns with zero relative skew.
        Timing skew can be characterized with the bench's skew_s argument;
        this spec assumes the parent supplies the stated complementary edges.
        """
        before, after = _TRANSITIONS[int(condition["transition"])]
        required = self.requirements
        settling = required.max_settling_time.seconds
        response = bench.transition(
            before,
            after,
            rise_s=1e-9,
            observe_s=_OBSERVATION_PER_SETTLING * settling,
            output_voltage=self._middle(condition),
            receiver_resistance_ohms=required.receiver_resistance.ohms,
        )
        band = required.max_sampled_error_lsb
        expect(abs(response.error_lsb(settling)), "sampled_error", "LSB").at_most(band)
        expect(response.settling_s(band), "settling", "s").at_most(settling)
        expect(response.drive_energy_j, "drive_energy", "J").at_least(0)
        expect(response.drive_energy_j, "drive_energy_budget", "J").at_most(
            required.max_drive_energy.joules
        )
