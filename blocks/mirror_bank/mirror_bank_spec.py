"""Specification of the mirror bank as the bias of several blocks from one
reference current (see README.md). Its limits follow from that use; as the
unit sources of a current-steering DAC, the bank would need limits that
this doesn't check, such as the outputs' errors relative to each other
(DNL and INL) and the allowed disturbance at its sampling time. The
nominal output-step test bounds regressions in that disturbance, with
limits from the present layout rather than from a DAC.

What that use requires, the range of the outputs' voltages and the limits
on the ratios, their spread, the input's headroom, the current, the area,
the output step and the coupling, are the requirements
(`requirements/<pdk>.txtpb`), whose comments say where each comes
from."""

from __future__ import annotations

from blocks import process
from blocks.mirror_bank.mirror_bank import OUTPUTS
from blocks.mirror_bank.mirror_bank_bench import (
    MirrorBankBench,
    OperatingPoint,
    OutputCurve,
    OutputStep,
)
from blocks.mirror_bank.mirror_bank_pb2 import (
    MirrorBankParameters,
    MirrorBankRequirements,
)
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic.schematic import Block
from ledare.spec.bench import BenchUse, use
from ledare.spec.conditions import Condition, corners, pvt, sweep, temperatures
from ledare.spec.spec import (
    Gradients,
    MonteCarlo,
    Samples,
    Spec,
    each,
    expect,
    gradient_sensitivities,
    operating_point,
    sigma,
    spec,
)

# The spread of the ratios grows as the units' overdrive falls: at -40 C
# it is up to 5 % larger at the fast NMOS corners than at tt on sky130A (3 %
# on gf180mcuD), so the samples are at tt at three temperatures, and at ff
# and fs at -40 C. A standard deviation from 100 samples is known to about
# 7 %.
_SAMPLES = 100
_MATCHING_CONDITIONS = corners("tt") * temperatures(-40, 27, 125) + corners(
    "ff", "fs"
) * temperatures(-40)

# The error of each output's ratio that each of the gradients across the
# die that the specs assume (blocks/process.py) may cause, as a fraction
# of its weight: a tenth of the budget for the error from mismatch, the
# share that every spec gives a gradient. A gradient's error adds to the
# random error at each place on the die, which test_matching still bounds
# by the whole budget, so that at worst, both gradients in their worst
# directions add a fifth to it.
_GRADIENT_SHARE = 0.1


class MirrorBankSpec(
    Spec[MirrorBankParameters, MirrorBankRequirements],
    no_activity=(
        "biased at DC: a bank of current mirrors, whose DC state carries their currents"
    ),
):
    def _nominal_output(self, condition: Condition) -> float:
        """The outputs' nominal voltage: the middle of the range that their
        loads put them at."""
        required = self.requirements
        lowest = value_in(required.lowest_output_per_supply, "1")
        highest = value_in(required.highest_output_per_supply, "1")
        return (lowest + highest) / 2 * condition.vdd

    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """Wiring from outputs that may step together into the common bias."""
        coupling = sum(abs(c) for c in self.coupling("ibias").values())
        expect(Quantity(value=coupling, unit="F"), "ibias_coupling").at_most(
            self.requirements.max_ibias_coupling
        )

    def _bench(self, condition: Condition) -> MirrorBankBench:
        return MirrorBankBench(self.dut, condition, self._reference())

    def _reference(self) -> float:
        """The reference current, in amperes."""
        return value_in(self.parameters.reference_current, "A")

    @operating_point(typical=True)
    def nominal_outputs(self, condition: Condition) -> Block:
        """The reference current in and the outputs at their nominal
        voltage, as test_ratios and test_matching simulate the bank: where
        the symmetry test compares the drops in the bank's wiring."""
        return self._bench(condition).testbench(self._nominal_output(condition))

    def _ratios_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        return use(
            self._bench(condition),
            MirrorBankBench.operating_point.call(self._nominal_output(condition)),
        )

    @spec(pvt, point=_ratios_bench)
    def test_ratios(self, condition: Condition, point: OperatingPoint) -> None:
        """Each output's current over the reference current, with the
        outputs at their nominal voltage; the input's voltage; and the
        current that the bank takes, the reference's and the outputs'."""
        required = self.requirements
        reference = self._reference()
        # Transfers of current, in A/A (proposals/done/units.md, "Levels").
        ratios = {
            net: Quantity(value=point.currents[net] / reference, unit="A/A")
            for net, _ in OUTPUTS.values()
        }
        weights = {
            net: Quantity(value=weight, unit="A/A") for net, weight in OUTPUTS.values()
        }
        expect(each(ratios), "ratio_{}").within_relative(
            weights, value_in(required.max_ratio_error, "1")
        )
        highest = condition.vdd - value_in(required.min_source_headroom, "V")
        expect(Quantity(value=point.input_voltage, unit="V"), "input_voltage").at_most(
            Quantity(value=highest, unit="V")
        )
        total = reference + sum(point.currents.values())
        expect(Quantity(value=total, unit="A"), "current_budget").at_most(
            required.max_current
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        area = Quantity(value=self.layout_size().area, unit="m^2")
        expect(area, "area").at_most(self.requirements.max_area)

    def _output_step_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        direction = value_in(condition["step_direction"], "1")
        level = self._nominal_output(condition)
        return use(
            self._bench(condition),
            MirrorBankBench.output_step.call(
                output="outd",
                before_v=level - direction * 0.5,
                after_v=level + direction * 0.5,
                rise_s=1e-09,
                observe_s=4e-07,
                held_v=level,
            ),
        )

    @spec(
        sweep(
            "step_direction",
            Quantity(value=-1, unit="1"),
            Quantity(value=1, unit="1"),
        ),
        response=_output_step_bench,
    )
    def test_output_step(self, condition: Condition, response: OutputStep) -> None:
        """A 1 V step on outd in 1 ns, either way about the outputs' nominal
        voltage, with the other outputs held there, at tt and 27 C. The kick on
        ibias, the other outputs' errors 20 ns later and their recovery
        within 1 % and 0.2 % have regression ceilings, not DAC budgets.
        See README.md, Output steps, for their baselines and headroom."""
        required = self.requirements
        kick = Quantity(value=response.bias_kick_v, unit="V")
        expect(kick, "step_ibias_kick").at_most(required.max_step_kick)
        others = ("outa", "outb", "outc")
        errors = {
            o: Quantity(value=abs(response.current_error(o, 20e-9)), unit="1")
            for o in others
        }
        expect(each(errors), "step_error_20ns_{}").at_most(required.max_step_error_20ns)
        expect(
            each(
                {
                    o: Quantity(value=response.settling_s(o, 0.01), unit="s")
                    for o in others
                }
            ),
            "step_settling_1pct_{}",
        ).at_most(required.max_step_settling_1pct)
        expect(
            each(
                {
                    o: Quantity(value=response.settling_s(o, 0.002), unit="s")
                    for o in others
                }
            ),
            "step_settling_0p2pct_{}",
        ).at_most(required.max_step_settling_0p2pct)

    def _output_range_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        highest_supply = max(c.vdd for c in pvt.resolve(self.pdk))
        return use(
            self._bench(condition), MirrorBankBench.output_curve.call(highest_supply)
        )

    @spec(pvt, curve=_output_range_bench)
    def test_output_range(self, condition: Condition, curve: OutputCurve) -> None:
        """The output voltages between which each output sinks within the
        band of its nominal current: the lowest is its compliance, and the
        highest says whether its output impedance is high enough."""
        # The bank has no supply pin, so its currents don't depend on the
        # supply: every condition's sweep is simulated to the highest
        # supply, so that the three supplies of a corner and temperature
        # share one simulation.
        required = self.requirements
        reference = self._reference()
        band = value_in(required.max_output_error, "1")
        spans = {
            net: curve.span(net, weight * reference, band)
            for net, weight in OUTPUTS.values()
        }
        lowest = value_in(required.lowest_output_per_supply, "1") * condition.vdd
        highest = value_in(required.highest_output_per_supply, "1") * condition.vdd
        expect(
            each(
                {net: Quantity(value=low, unit="V") for net, (low, _) in spans.items()}
            ),
            "compliance_{}",
        ).at_most(Quantity(value=lowest, unit="V"))
        expect(
            each(
                {
                    net: Quantity(value=high, unit="V")
                    for net, (_, high) in spans.items()
                }
            ),
            "highest_{}",
        ).at_least(Quantity(value=highest, unit="V"))

    @spec(_MATCHING_CONDITIONS, points=MonteCarlo(_ratios_bench, _SAMPLES))
    def test_matching(
        self, condition: Condition, points: Samples[OperatingPoint]
    ) -> None:
        """The spread of each output's ratio from mismatch, over Monte Carlo
        samples at each condition, with the outputs at their nominal
        voltage."""
        reference = self._reference()
        # Each spread as a fraction of its output's weight.
        spreads = {
            net: (
                3
                * sigma(
                    [
                        Quantity(value=point.currents[net] / reference, unit="A/A")
                        for point in points
                    ]
                )
                / Quantity(value=weight, unit="A/A")
            ).stated("1")
            for net, weight in OUTPUTS.values()
        }
        expect(each(spreads), "ratio_3sigma_{}").at_most(
            self.requirements.max_ratio_3sigma
        )

    @spec(points=Gradients(_ratios_bench))
    def test_gradient(
        self, condition: Condition, points: Samples[OperatingPoint]
    ) -> None:
        """Each output's error of its ratio, as a fraction of its weight, per
        unit of a linear gradient across the die, of threshold and of
        current factor, worst over its direction (see `per_gradients`;
        the bank has no PMOS), with the outputs at their nominal voltage: what
        the common-centroid array cancels, which Monte Carlo mismatch
        doesn't model. After layout, the array gives at most 0.027 ppm of
        a ratio's weight per mV/mm (um/V) and 0.061 ppm per %/mm; with each
        transistor's units together, 155 ppm per mV/mm on sky130A and 110
        on gf180mcuD, 0.44 and 0.31 of the limit, and 171 ppm per %/mm
        (see README.md, "Gradients")."""
        budget = _GRADIENT_SHARE * value_in(self.requirements.max_ratio_3sigma, "1")
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        current_factor = (
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
        reference = self._reference()
        gradients = gradient_sensitivities(
            [
                {
                    net: Quantity(
                        value=point.currents[net] / (weight * reference), unit="1"
                    )
                    for net, weight in OUTPUTS.values()
                }
                for point in points
            ]
        )
        # The sensitivities are in 1/(V/m) and 1/(%/mm), of a ratio's error
        # as a fraction of its weight; the first is held in m/V, as the
        # threshold's budget is computed.
        expect(
            each({net: g.threshold.worst for net, g in gradients.items()}),
            "ratio_per_threshold_gradient_{}",
        ).at_most(Quantity(value=threshold, unit="m/V"))
        expect(
            each({net: g.current_factor.worst for net, g in gradients.items()}),
            "ratio_per_current_factor_gradient_{}",
        ).at_most(Quantity(value=current_factor, unit="1/(%/mm)"))
