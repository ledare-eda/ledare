"""Specification of the mirror bank as the bias of several blocks from one
reference current (see README.md). Its limits follow from that use; as the
unit sources of a current-steering DAC, the bank would need limits that
this doesn't check, such as the outputs' errors relative to each other
(DNL and INL) and how an output's step disturbs the others."""

from __future__ import annotations

import numpy as np

from ic.blocks.mirror_bank.mirror_bank import OUTPUTS
from ic.blocks.mirror_bank.mirror_bank_bench import MirrorBankBench
from ic.blocks.mirror_bank.mirror_bank_pb2 import MirrorBankParams
from ic.ledare.schematic.schematic import Block
from ic.ledare.spec.conditions import Condition, corners, pvt, temperatures
from ic.ledare.spec.spec import Spec, evaluate, expect, spec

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


class MirrorBankSpec(Spec[MirrorBankParams]):
    def _bench(self, condition: Condition) -> MirrorBankBench:
        return MirrorBankBench(
            self.dut, condition, self.params.reference_current.amperes
        )

    def operating_point(self, condition: Condition) -> Block:
        """The reference current in and the outputs at half the supply, as
        test_ratios and test_matching simulate the bank: where the
        symmetry test compares the drops in the bank's wiring."""
        return self._bench(condition).testbench(_NOMINAL_OUTPUT * condition.vdd)

    @spec(pvt)
    def test_ratios(self, condition: Condition) -> None:
        """Each output's current over the reference current, with the
        outputs at half the supply; the input's voltage; and the current
        that the bank takes, the reference's and the outputs'."""
        reference = self.params.reference_current.amperes
        point = self._bench(condition).operating_point(_NOMINAL_OUTPUT * condition.vdd)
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

    @spec(pvt)
    def test_output_range(self, condition: Condition) -> None:
        """The output voltages between which each output sinks within the
        band of its nominal current: the lowest is its compliance, and the
        highest says whether its output impedance is high enough."""
        # The bank has no supply pin, so its currents don't depend on the
        # supply: every condition's sweep is simulated to the highest
        # supply, so that the three supplies of a corner and temperature
        # share one simulation.
        highest_supply = max(c.vdd for c in pvt.resolve(self.pdk))
        curve = self._bench(condition).output_curve(highest_supply)
        reference = self.params.reference_current.amperes
        for net, weight in OUTPUTS.values():
            low, high = curve.span(net, weight * reference, _BAND)
            expect(low, f"compliance_{net}", "V").at_most(
                _LOWEST_OUTPUT * condition.vdd
            )
            expect(high, f"highest_{net}", "V").at_least(
                _HIGHEST_OUTPUT * condition.vdd
            )

    @spec(_MATCHING_CONDITIONS)
    def test_matching(self, condition: Condition) -> None:
        """The spread of each output's ratio from mismatch, over Monte Carlo
        samples at each condition, with the outputs at half the supply."""
        reference = self.params.reference_current.amperes
        nominal = _NOMINAL_OUTPUT * condition.vdd

        def currents(sample: Condition) -> dict[str, float]:
            return self._bench(sample).operating_point(nominal).currents

        samples = evaluate(currents, condition.monte_carlo(_SAMPLES))
        for net, weight in OUTPUTS.values():
            ratios = np.array([s[net] for s in samples]) / reference
            three_sigma = 3 * float(np.std(ratios, ddof=1)) / weight
            expect(three_sigma, f"ratio_3sigma_{net}").at_most(_MAX_RATIO_3SIGMA)
