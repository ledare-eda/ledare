"""Specification of the mirror bank as the bias of several blocks from one
reference current (see README.md). Its limits follow from that use; as the
unit sources of a current-steering DAC, the bank would need limits that
this doesn't check, such as the outputs' errors relative to each other
(DNL and INL) and the allowed disturbance at its sampling time. The
nominal output-step test bounds regressions in that disturbance, with
limits from the present layout rather than from a DAC."""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.mirror_bank.mirror_bank import OUTPUTS
from ic.blocks.mirror_bank.mirror_bank_bench import MirrorBankBench
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParameters
from ic.ledare.parameters_pb2 import NoRequirements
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
    spec,
)

# The outputs' nominal voltage, as a fraction of the supply: the middle of
# the range below.
_NOMINAL_OUTPUT = 0.5

# Each output's current, with the outputs at their nominal voltage, is
# within this fraction of its weight times the reference current: the
# band's 3 % below, less a percent for the rest of the outputs' range.
_RATIO_TOLERANCE = 0.02

# Over the range of voltages its load puts it at, each output sinks within
# this fraction of its weight times the reference current. The blocks it
# biases take their bias current into an NMOS diode, which a sink can't
# feed, so a parent turns each sink into a source with a PMOS mirror, whose
# diode-connected input is the output's load and puts it a source-gate
# voltage below the supply. The low end, 0.2 of the supply, leaves that
# diode 1.30 V on sky130A at 0.9 of its 1.8 V supply: at fs and -40 C, an
# 8 um long one at 2.5 uA (a unit's current), in two fingers, needs 1.50 V
# if it is 4 um wide and 1.29 V if it is 32 um wide, so it needs a W/L of
# about 4 per 2.5 uA (2.5 in fingers of 2 um, which sky130A's models make
# stronger). The high end is above where a long diode puts the output, and
# near where a short one does at its lowest threshold (0.84 of the supply,
# at sf, 125 C and 1.1 of the supply). The same fractions on both PDKs; on
# gf180mcuD they leave the loads more room. See README.md.
_BAND = 0.03
_LOWEST_OUTPUT = 0.2
_HIGHEST_OUTPUT = 0.8

# Whatever feeds the reference current into `ibias`, a PMOS current source
# from the supply, needs this much across it, in volts: `ibias` is at least
# this far below the supply.
_SOURCE_HEADROOM_V = 0.4

# The 3-sigma error of each output's ratio from mismatch, as a fraction of
# its weight: as much as the band leaves the ratio, so that the bank's
# error is at most 6 %. The blocks it biases give no tolerance on their
# bias current: the preamplifier's 10 % and the OTA's 20 % on their supply
# currents are with an ideal bias, and they use up to 2.1 % and 9.8 % of
# them themselves. Against what that leaves, with the parent's PMOS
# mirror's spread too, the budget is tight for the preamplifier (see
# README.md). The spread grows as the units' overdrive falls: at -40 C it
# is up to 5 % larger at the fast NMOS corners than at tt on sky130A (3 % on
# gf180mcuD), so the samples are at tt at three temperatures, and at ff and
# fs at -40 C. A standard deviation from 100 samples is known to about 7 %.
_MAX_RATIO_3SIGMA = 0.03
_SAMPLES = 100

# The error of each output's ratio that each of the gradients across the
# die that the specs assume (ic/blocks/process.py) may cause, as a fraction
# of its weight: a tenth of the budget for the error from mismatch, as the
# low-offset OTA's spec gives its offset's. A gradient's error adds to the
# random error at each place on the die, which test_matching still bounds
# by the whole budget, so that at worst, both gradients in their worst
# directions add a fifth to it. At 10 mV/mm and 1 %/mm, the limits are
# 0.0003 per V/m of threshold gradient (300 um/V, 0.03 % per mV/mm) and
# 0.003 per %/mm of current factor (0.3 % per %/mm).
_GRADIENT_SHARE = 0.1
_MATCHING_CONDITIONS = corners("tt") * temperatures(-40, 27, 125) + corners(
    "ff", "fs"
) * temperatures(-40)

# The bank has no supply: what it costs is the current that its parent's
# supply feeds it, the reference current and every output's, which the
# blocks that it biases draw. The limit is the 45 uA that the parameter
# file chose (5 uA of reference, 2.5 uA a unit, for an overdrive of about
# 0.2 V, and eight times that in the outputs), within 10 %, as the OTAs'
# 30 uA is held to 33 uA: a variant with more reference current, whose
# units match better, pays for its current.
_MAX_CURRENT = 1.1 * 45e-6

# No use gives the bank room: its units are long for matching, and a
# dummy finger ends each of its six rows. The limit is its cell's area
# when the limit was set, 66.74 x 26.84 um on sky130A and 68.98 x 31.41 um
# on gf180mcuD, with a quarter more: a search pays for the area that it
# adds, and a change of the rows engine that makes cells a little larger
# passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 1792e-12, "gf180mcuD": 1.25 * 2167e-12}

# Nominal transient regression ceilings, not a DAC's sampling budget:
# the worst of both directions and all three unaffected outputs in the
# unshielded layout when the limits were set, with about a quarter more,
# rounded outwards. README.md,
# Output steps, records the baselines and time-step refinement. These
# limits stay fixed when parameters or techniques change, so a sweep
# sees what they cost or save. Only the nominal condition is characterised.
_MAX_STEP_KICK_V = {"gf180mcuD": 9e-3, "sky130A": 8e-3}
_MAX_STEP_ERROR_20NS = {"gf180mcuD": 0.036, "sky130A": 0.056}
_MAX_STEP_SETTLING_1PCT_S = {"gf180mcuD": 100e-9, "sky130A": 155e-9}
_MAX_STEP_SETTLING_0P2PCT_S = {"gf180mcuD": 210e-9, "sky130A": 295e-9}

# Sum of output-to-bias wiring capacitance at the unshielded baseline, with
# about a quarter more. A regression ceiling, not a DAC budget.
_MAX_IBIAS_COUPLING_F = {"gf180mcuD": 13.8e-15, "sky130A": 24.1e-15}


class MirrorBankSpec(Spec[MirrorBankParameters, NoRequirements]):
    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """Wiring from outputs that may step together into the common bias."""
        expect(
            sum(abs(c) for c in self.coupling("ibias").values()),
            "ibias_coupling",
            "F",
        ).at_most(_MAX_IBIAS_COUPLING_F[self.pdk.name])

    def _bench(self, condition: Condition) -> MirrorBankBench:
        return MirrorBankBench(
            self.dut, condition, self.parameters.reference_current.amperes
        )

    def operating_point(self, condition: Condition) -> Block:
        """The reference current in and the outputs at half the supply, as
        test_ratios and test_matching simulate the bank: where the
        symmetry test compares the drops in the bank's wiring."""
        return self._bench(condition).testbench(_NOMINAL_OUTPUT * condition.vdd)

    def _ratios_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        return use(
            self._bench(condition),
            MirrorBankBench.operating_point.call(_NOMINAL_OUTPUT * condition.vdd),
        )

    @spec(pvt, benches=(_ratios_bench,))
    def test_ratios(self, condition: Condition, bench: MirrorBankBench) -> None:
        """Each output's current over the reference current, with the
        outputs at half the supply; the input's voltage; and the current
        that the bank takes, the reference's and the outputs'."""
        reference = self.parameters.reference_current.amperes
        point = bench.operating_point(_NOMINAL_OUTPUT * condition.vdd)
        for net, weight in OUTPUTS.values():
            expect(point.currents[net] / reference, f"ratio_{net}").within_relative(
                weight, _RATIO_TOLERANCE
            )
        expect(point.input_voltage, "input_voltage", "V").at_most(
            condition.vdd - _SOURCE_HEADROOM_V
        )
        total = reference + sum(point.currents.values())
        expect(total, "current_budget", "A").at_most(_MAX_CURRENT)

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The area of the layout that the layout generator draws."""
        expect(self.layout_size().area, "area", "m^2").at_most(
            _MAX_AREA_M2[self.pdk.name]
        )

    def _output_step_bench(self, condition: Condition) -> BenchUse[MirrorBankBench]:
        direction = condition["step_direction"]
        level = _NOMINAL_OUTPUT * condition.vdd
        return use(
            self._bench(condition),
            MirrorBankBench.output_step.call(
                output="outd",
                before_v=level - direction * 0.5,
                after_v=level + direction * 0.5,
                rise_s=1e-09,
                observe_s=4e-07,
            ),
        )

    @spec(sweep("step_direction", -1, 1), benches=(_output_step_bench,))
    def test_output_step(self, condition: Condition, bench: MirrorBankBench) -> None:
        """A 1 V step on outd in 1 ns, either way about half the supply,
        with the other outputs held there, at tt and 27 C. The kick on
        ibias, the other outputs' errors 20 ns later and their recovery
        within 1 % and 0.2 % have regression ceilings, not DAC budgets.
        See README.md, Output steps, for their baselines and headroom."""
        direction = condition["step_direction"]
        level = _NOMINAL_OUTPUT * condition.vdd
        response = bench.output_step(
            output="outd",
            before_v=level - direction * 0.5,
            after_v=level + direction * 0.5,
            rise_s=1e-9,
            observe_s=400e-9,
        )
        expect(response.bias_kick_v, "step_ibias_kick", "V").at_most(
            _MAX_STEP_KICK_V[self.pdk.name]
        )
        for output in ("outa", "outb", "outc"):
            expect(
                abs(response.current_error(output, 20e-9)), f"step_error_20ns_{output}"
            ).at_most(_MAX_STEP_ERROR_20NS[self.pdk.name])
            expect(
                response.settling_s(output, 0.01), f"step_settling_1pct_{output}", "s"
            ).at_most(_MAX_STEP_SETTLING_1PCT_S[self.pdk.name])
            expect(
                response.settling_s(output, 0.002),
                f"step_settling_0p2pct_{output}",
                "s",
            ).at_most(_MAX_STEP_SETTLING_0P2PCT_S[self.pdk.name])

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
        reference = self.parameters.reference_current.amperes
        for net, weight in OUTPUTS.values():
            low, high = curve.span(net, weight * reference, _BAND)
            expect(low, f"compliance_{net}", "V").at_most(
                _LOWEST_OUTPUT * condition.vdd
            )
            expect(high, f"highest_{net}", "V").at_least(
                _HIGHEST_OUTPUT * condition.vdd
            )

    def measure_currents(
        self, condition: Condition, bench: MirrorBankBench
    ) -> dict[str, float]:
        return bench.operating_point(_NOMINAL_OUTPUT * condition.vdd).currents

    @spec(_MATCHING_CONDITIONS, benches=(MonteCarlo(_ratios_bench, _SAMPLES),))
    def test_matching(
        self, condition: Condition, values: BenchSamples[MirrorBankBench]
    ) -> None:
        """The spread of each output's ratio from mismatch, over Monte Carlo
        samples at each condition, with the outputs at half the supply."""
        reference = self.parameters.reference_current.amperes
        samples = [self.measure_currents(bench.condition, bench) for bench in values]
        for net, weight in OUTPUTS.values():
            ratios = np.array([s[net] for s in samples]) / reference
            three_sigma = 3 * float(np.std(ratios, ddof=1)) / weight
            expect(three_sigma, f"ratio_3sigma_{net}").at_most(_MAX_RATIO_3SIGMA)

    def measure_gradient(
        self, condition: Condition, bench: MirrorBankBench
    ) -> dict[str, float]:
        reference = self.parameters.reference_current.amperes
        currents = bench.operating_point(_NOMINAL_OUTPUT * condition.vdd).currents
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
        the bank has no PMOS), with the outputs at half the supply: what
        the common-centroid array cancels, which Monte Carlo mismatch
        doesn't model. After layout, the array gives at most 0.027 ppm of
        a ratio's weight per mV/mm (um/V) and 0.061 ppm per %/mm; with each
        transistor's units together, 155 ppm per mV/mm on sky130A and 110
        on gf180mcuD, half and a third of the limit, and 171 ppm per %/mm
        (see README.md, "Gradients")."""
        budget = _GRADIENT_SHARE * _MAX_RATIO_3SIGMA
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
