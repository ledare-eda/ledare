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
(`requirements/<pdk>.textproto`), whose comments say where each comes
from."""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.mirror_bank.mirror_bank import OUTPUTS
from ic.blocks.mirror_bank.mirror_bank_bench import MirrorBankBench
from ic.blocks.mirror_bank.mirror_bank_pb2 import (
    MirrorBankParameters,
    MirrorBankRequirements,
)
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import Condition, corners, pvt, sweep, temperatures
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
# die that the specs assume (ic/blocks/process.py) may cause, as a fraction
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
        middle = (
            required.lowest_output_per_supply + required.highest_output_per_supply
        ) / 2
        return middle * condition.vdd

    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """Wiring from outputs that may step together into the common bias."""
        expect(
            sum(abs(c) for c in self.coupling("ibias").values()),
            "ibias_coupling",
            "F",
        ).at_most(self.requirements.max_ibias_coupling.farads)

    def _bench(self, condition: Condition) -> MirrorBankBench:
        return MirrorBankBench(
            self.dut, condition, self.parameters.reference_current.amperes
        )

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

    @spec(pvt, benches=(_ratios_bench,))
    def test_ratios(self, condition: Condition, bench: MirrorBankBench) -> None:
        """Each output's current over the reference current, with the
        outputs at their nominal voltage; the input's voltage; and the
        current that the bank takes, the reference's and the outputs'."""
        required = self.requirements
        reference = self.parameters.reference_current.amperes
        point = bench.operating_point(self._nominal_output(condition))
        for net, weight in OUTPUTS.values():
            expect(point.currents[net] / reference, f"ratio_{net}").within_relative(
                weight, required.max_ratio_error
            )
        expect(point.input_voltage, "input_voltage", "V").at_most(
            condition.vdd - required.min_source_headroom.volts
        )
        total = reference + sum(point.currents.values())
        expect(total, "current_budget", "A").at_most(required.max_current.amperes)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            self.requirements.max_area.square_meters
        )

    def _output_step_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        direction = condition["step_direction"]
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

    @spec(sweep("step_direction", -1, 1), benches=(_output_step_bench,))
    def test_output_step(self, condition: Condition, bench: MirrorBankBench) -> None:
        """A 1 V step on outd in 1 ns, either way about the outputs' nominal
        voltage, with the other outputs held there, at tt and 27 C. The kick on
        ibias, the other outputs' errors 20 ns later and their recovery
        within 1 % and 0.2 % have regression ceilings, not DAC budgets.
        See README.md, Output steps, for their baselines and headroom."""
        direction = condition["step_direction"]
        level = self._nominal_output(condition)
        response = bench.output_step(
            output="outd",
            before_v=level - direction * 0.5,
            after_v=level + direction * 0.5,
            rise_s=1e-9,
            observe_s=400e-9,
            held_v=level,
        )
        required = self.requirements
        expect(response.bias_kick_v, "step_ibias_kick", "V").at_most(
            required.max_step_kick.volts
        )
        for output in ("outa", "outb", "outc"):
            expect(
                abs(response.current_error(output, 20e-9)), f"step_error_20ns_{output}"
            ).at_most(required.max_step_error_20ns)
            expect(
                response.settling_s(output, 0.01), f"step_settling_1pct_{output}", "s"
            ).at_most(required.max_step_settling_1pct.seconds)
            expect(
                response.settling_s(output, 0.002),
                f"step_settling_0p2pct_{output}",
                "s",
            ).at_most(required.max_step_settling_0p2pct.seconds)

    def _output_range_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        highest_supply = max(c.vdd for c in pvt.resolve(self.pdk))
        return use(
            self._bench(condition), MirrorBankBench.output_curve.call(highest_supply)
        )

    @spec(pvt, benches=(_output_range_bench,))
    def test_output_range(self, condition: Condition, bench: MirrorBankBench) -> None:
        """The output voltages between which each output sinks within the
        band of its nominal current: the lowest is its compliance, and the
        highest says whether its output impedance is high enough."""
        # The bank has no supply pin, so its currents don't depend on the
        # supply: every condition's sweep is simulated to the highest
        # supply, so that the three supplies of a corner and temperature
        # share one simulation.
        highest_supply = max(c.vdd for c in pvt.resolve(self.pdk))
        curve = bench.output_curve(highest_supply)
        required = self.requirements
        reference = self.parameters.reference_current.amperes
        for net, weight in OUTPUTS.values():
            low, high = curve.span(net, weight * reference, required.max_output_error)
            expect(low, f"compliance_{net}", "V").at_most(
                required.lowest_output_per_supply * condition.vdd
            )
            expect(high, f"highest_{net}", "V").at_least(
                required.highest_output_per_supply * condition.vdd
            )

    def measure_currents(
        self, condition: Condition, bench: MirrorBankBench
    ) -> dict[str, float]:
        return bench.operating_point(self._nominal_output(condition)).currents

    @spec(_MATCHING_CONDITIONS, benches=(MonteCarlo(_ratios_bench, _SAMPLES),))
    def test_matching(
        self, condition: Condition, values: BenchSamples[MirrorBankBench]
    ) -> None:
        """The spread of each output's ratio from mismatch, over Monte Carlo
        samples at each condition, with the outputs at their nominal
        voltage."""
        reference = self.parameters.reference_current.amperes
        samples = [self.measure_currents(bench.condition, bench) for bench in values]
        for net, weight in OUTPUTS.values():
            ratios = np.array([s[net] for s in samples]) / reference
            three_sigma = 3 * sigma(ratios) / weight
            expect(three_sigma, f"ratio_3sigma_{net}").at_most(
                self.requirements.max_ratio_3sigma
            )

    def measure_gradient(
        self, condition: Condition, bench: MirrorBankBench
    ) -> dict[str, float]:
        reference = self.parameters.reference_current.amperes
        currents = bench.operating_point(self._nominal_output(condition)).currents
        return {
            net: currents[net] / (weight * reference)
            for net, weight in OUTPUTS.values()
        }

    @spec(benches=(Gradients(_ratios_bench),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[MirrorBankBench]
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
        budget = _GRADIENT_SHARE * self.requirements.max_ratio_3sigma
        threshold = budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        current_factor = (
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
        gradients = gradient_sensitivities(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        for net, _ in OUTPUTS.values():
            gradient = gradients[net]
            expect(
                gradient.threshold.worst, f"ratio_per_threshold_gradient_{net}", "m/V"
            ).at_most(threshold)
            expect(
                gradient.current_factor.worst,
                f"ratio_per_current_factor_gradient_{net}",
                "/(%/mm)",
            ).at_most(current_factor)
