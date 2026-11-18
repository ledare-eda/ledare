"""A three-bit coarse current trim DAC with a specified current receiver.

The application updates its code at 1 MS/s and reads the differential
current 500 ns after its complementary input edges finish. Endpoint gain
and offset may be calibrated; DNL and INL leave room for mismatch and die
gradients. Its complementary controls are supplied by the parent. See
README.md for the budgets and the limits of this receiver model.

What a use requires, the receiver's range and resistance and the limits
on the linearity, the gain and offset, the mismatch, the current and its
headroom, the updates' settling and drive energy and the area, are the
requirements (`requirements/<pdk>.txtpb`), whose comments say where
each comes from.
"""

from __future__ import annotations

from blocks import process
from blocks.current_dac.current_dac_bench import (
    CodeTransition,
    CurrentDacBench,
    TransferCurve,
)
from blocks.current_dac.current_dac_pb2 import (
    CurrentDacParameters,
    CurrentDacRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, pvt, sweep
from ledare.spec.spec import (
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    each,
    every,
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


def _in_lsb(errors: dict[str, float]) -> dict[str, Quantity]:
    """The bench's signed DNL and INL, numbers in differential LSB
    (`TransferCurve.linearity`), as quantities."""
    return {name: Quantity(value=error, unit="LSB") for name, error in errors.items()}


class CurrentDacSpec(
    Spec[CurrentDacParameters, CurrentDacRequirements],
    no_activity=(
        "steered DC: nothing in it switches between code updates, and its "
        "DC states carry each code's currents"
    ),
):
    def _bench(self, condition: Condition) -> CurrentDacBench:
        return CurrentDacBench(self.dut, condition, self._reference())

    def _reference(self) -> float:
        """The reference current, in amperes."""
        return value_in(self.parameters.reference_current, "A")

    def _levels(self, condition: Condition) -> dict[str, float]:
        """The lowest, the middle and the highest of the voltages at which
        the receiver holds the outputs, in volts."""
        required = self.requirements
        lowest = value_in(required.lowest_output_per_supply, "1")
        highest = value_in(required.highest_output_per_supply, "1")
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
        expect(each(_in_lsb(curve.linearity())), "{}").within(
            Quantity(value=0, unit=required.max_systematic_error.unit),
            required.max_systematic_error,
        )
        expect(Quantity(value=curve.gain_error, unit="1"), "gain_error").within(
            Quantity(value=0, unit=required.max_gain_error.unit),
            required.max_gain_error,
        )
        expect(Quantity(value=curve.offset_lsb, unit="LSB"), "offset").within(
            Quantity(value=0, unit=required.max_offset.unit),
            required.max_offset,
        )

    def _output_case(self, condition: Condition) -> tuple[float, float, float]:
        """The voltages at which test_transfer's case holds outp and outn,
        and the resistance through which it holds them, 0 for a clamp."""
        positive, negative, loaded = _OUTPUT_CASES[
            int(value_in(condition["output_case"], "1"))
        ]
        levels = self._levels(condition)
        resistance = (
            value_in(self.requirements.receiver_resistance, "ohm") if loaded else 0.0
        )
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
        pvt
        * sweep(
            "output_case",
            *(Quantity(value=k, unit="1") for k in range(len(_OUTPUT_CASES))),
        ),
        curve=_transfer_bench,
    )
    def test_transfer(self, condition: Condition, curve: TransferCurve) -> None:
        """PVT linearity, absolute gain and offset, and every code's current.

        The fixed current ceiling prevents a variant improving matching
        simply by raising its reference without paying for that current.
        """
        self._check_linearity(curve)
        required = self.requirements
        expected = Quantity(value=9 * self._reference(), unit="A")
        currents = [Quantity(value=float(i), unit="A") for i in curve.current_budget_a]
        expect(every(currents), "current_budget").at_most(required.max_current)
        expect(each(currents), "current_code{}").within_relative(
            expected, _CURRENT_TOLERANCE
        )
        highest = condition.vdd - value_in(required.min_source_headroom, "V")
        expect(
            each([Quantity(value=float(v), unit="V") for v in curve.input_voltage_v]),
            "input_voltage_code{}",
        ).at_most(Quantity(value=highest, unit="V"))

    @spec()
    def test_area(self, condition: Condition) -> None:
        """A fixed area ceiling makes a sweep pay for larger matching units."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)

    def _middle_transfer_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        """The transfer with both outputs clamped at the middle of the
        receiver's range."""
        return use(
            self._bench(condition),
            CurrentDacBench.transfer.call(self._middle(condition)),
        )

    @spec(curves=MonteCarlo(_middle_transfer_bench, _SAMPLES))
    def test_matching(
        self, condition: Condition, curves: Samples[TransferCurve]
    ) -> None:
        """Worst per-code 3-sigma spread at nominal PVT, from 100 samples.

        This is a standard deviation for each signed DNL or INL entry,
        not a yield claim on the maximum error across an entire transfer.
        Systematic error is checked independently by test_transfer.
        """
        # Each sample's signed errors, never an absolute maximum.
        samples = [_in_lsb(curve.linearity()) for curve in curves]
        spreads = {
            name: 3 * sigma([sample[name] for sample in samples]) for name in samples[0]
        }
        expect(each(spreads), "{}_3sigma").at_most(
            self.requirements.max_matching_3sigma
        )

    @spec(curves=Gradients(_middle_transfer_bench))
    def test_gradient(
        self, condition: Condition, curves: Samples[TransferCurve]
    ) -> None:
        """Each gradient's worst direction consumes at most a tenth of the
        mismatch budget.

        Central finite differences are taken on each signed code error
        before reducing the directions. A maximum absolute DNL or INL
        before differentiation would hide odd response at a centroid.
        The gradients assumed by process.py are not PDK guarantees.
        """
        budget = _GRADIENT_SHARE * value_in(
            self.requirements.max_matching_3sigma, "LSB"
        )
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        factor = budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        gradients = gradient_sensitivities(
            [_in_lsb(curve.linearity()) for curve in curves]
        )
        # The sensitivities are in LSB/(V/m) and LSB/(%/mm); the first is
        # held in LSB*m/V, its unit as the threshold's budget is computed.
        expect(
            each({name: g.threshold.worst for name, g in gradients.items()}),
            "{}_per_threshold_gradient",
        ).at_most(Quantity(value=threshold, unit="LSB*m/V"))
        expect(
            each({name: g.current_factor.worst for name, g in gradients.items()}),
            "{}_per_current_factor_gradient",
        ).at_most(Quantity(value=factor, unit="LSB/(%/mm)"))

    def _code_transition_bench(self, condition: Condition) -> BenchUse[CurrentDacBench]:
        before, after = _TRANSITIONS[int(value_in(condition["transition"], "1"))]
        required = self.requirements
        return use(
            self._bench(condition),
            CurrentDacBench.transition.call(
                before,
                after,
                rise_s=1e-09,
                observe_s=_OBSERVATION_PER_SETTLING
                * value_in(required.max_settling_time, "s"),
                output_voltage=self._middle(condition),
                receiver_resistance_ohms=value_in(required.receiver_resistance, "ohm"),
            ),
        )

    @spec(
        pvt
        * sweep(
            "transition",
            *(Quantity(value=k, unit="1") for k in range(len(_TRANSITIONS))),
        ),
        response=_code_transition_bench,
    )
    def test_code_transition(
        self, condition: Condition, response: CodeTransition
    ) -> None:
        """Full-scale and major-carry updates into the receiver's resistance,
        to the middle of its range.

        Both digital polarities ramp in 1 ns with zero relative skew.
        Timing skew can be characterized with the bench's skew_s argument;
        this spec assumes the parent supplies the stated complementary edges.
        """
        required = self.requirements
        settling = value_in(required.max_settling_time, "s")
        band = value_in(required.max_sampled_error, "LSB")
        error = Quantity(value=abs(response.error_lsb(settling)), unit="LSB")
        expect(error, "sampled_error").at_most(required.max_sampled_error)
        expect(Quantity(value=response.settling_s(band), unit="s"), "settling").at_most(
            required.max_settling_time
        )
        energy = Quantity(value=response.drive_energy_j, unit="J")
        expect(energy, "drive_energy").at_least(Quantity(value=0, unit="J"))
        expect(energy, "drive_energy_budget").at_most(required.max_drive_energy)
