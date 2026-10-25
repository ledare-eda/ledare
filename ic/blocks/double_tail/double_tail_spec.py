"""Specification of the double-tail comparator, as the comparator of the
SAR ADC that the StrongARM (ic/blocks/strongarm) is specified for."""

from __future__ import annotations

import numpy as np

from ic.blocks import process
from ic.blocks.double_tail.double_tail_bench import DoubleTailBench
from ic.blocks.double_tail.double_tail_pb2 import (
    DoubleTailParameters,
    DoubleTailRequirements,
)
from ic.ledare import units
from ic.ledare.spec.bench import BenchUse, use
from ic.ledare.spec.conditions import (
    Condition,
    corners,
    supplies,
    sweep,
    temperatures,
)
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    MonteCarlo,
    Spec,
    expect,
    expect_true,
    gradient_sensitivity,
    spec,
)

# The StrongARM's clock period, and its longest allowed decision time for a
# 5 mV input, per PDK.
_CLOCK_PERIOD_S = {"sky130A": 2e-9, "gf180mcuD": 5e-9}
_MAX_DECISION_TIME_S = {"sky130A": 500e-12, "gf180mcuD": 1.5e-9}

# The capacitance of the DAC's top plate that each input is: the capacitor
# array of ic/blocks/cdac, 5 bits (32 units) of 20 fF units on sky130A, of
# 54.5 fF units on gf180mcuD, as its schematic has them.
_DAC_FARADS = {"sky130A": 640e-15, "gf180mcuD": 1.74e-12}

# The smallest input the SAR needs resolved, as the StrongARM's spec has it.
_INPUT = 5e-3

# The kickback until the latch commits moves the input the comparator
# decides on: at most a fifth of the smallest input, so that a 5 mV input
# still has 4 mV when it is decided. What it kicks back after that can't
# change the decision, and comes back as the comparator resets; what
# doesn't come back by the next rising edge, the residual, is an error in
# the next decision's input, and has the same limit.
_MAX_KICKBACK = _INPUT / 5

# The outputs reset to ground, and fn and fp to the supply, within this
# fraction of the supply.
_RESET_FRACTION = 0.05

# How much later than clk's rising edge clkb may fall, as a fraction of the
# clock period: half a clock edge, 20 ps on sky130A and 50 ps on gf180mcuD,
# which the clock generator has to meet. Later, fn and fp can both be below
# the switches' threshold before the latch's tail turns on, and the latch
# then starts from nearly equal outputs, where the switches' gates have
# coupled the wrong sign: after layout, a whole clock edge late (40 ps,
# 100 ps) loses decisions at the conditions where fn and fp fall fastest
# against the latch (see README.md).
_CLKB_LATE_FRACTION = 0.01

# The StrongARM's conditions (every corner, -40 and 125 C, common modes of
# 0.5 and 0.8 of the supply), at 0.9, 1.0 and 1.1 of the nominal supply
# rather than only at it: the double tail is meant to work at a lower supply.
_DECISION_CONDITIONS = (
    corners()
    * temperatures(-40, 125)
    * supplies(0.9, 1.0, 1.1)
    * sweep("common_mode", 0.5, 0.8)
)

# The StrongARM's offset limits, on the difference between the inputs at
# clk's rising edge (the bench measures it: the inputs' own capacitance
# takes a share of each of the DAC's steps).
_MAX_OFFSET_3SIGMA = 30e-3
_MAX_MEAN_OFFSET = 5e-3
# Without mismatch, the layout's asymmetry: the schematic is symmetric, and
# reads zero to within the measurement's step, about 0.2 mV.
_MAX_SYSTEMATIC_OFFSET = 1e-3

# The common mode at which test_offset and test_gradient measure the
# offset, as a fraction of the supply.
_OFFSET_COMMON_MODE = 0.6

# The offset that each of the gradients across the die that the specs
# assume (ic/blocks/process.py) may cause: a tenth of the budget for the
# offset from mismatch, as the low-offset OTA's and the StrongARM's specs
# give it. A gradient's offset adds to the random offset at each place on
# the die, which test_offset still bounds by the whole budget, so that at
# worst, both gradients in their worst directions add a fifth to it. At
# 10 mV/mm and 1 %/mm, the limits are 300 um (a uV of offset per mV/mm)
# and 3 mV per %/mm, on both PDKs.
_GRADIENT_SHARE = 0.1

# The energy that a decision may take from the supply and the clocks'
# drivers, in joules. The converter's READMEs give its clock, but no budget
# for its power. The limit is the most that a decision took when the limit
# was set, over the decision test's conditions, after layout, 1.01 pJ on
# sky130A (at sf, 125 C, 1.1 of the supply and a common mode of half of
# it) and 2.95 pJ on gf180mcuD (at ff, 125 C, 1.1 of the supply and 0.8 of
# it), with a quarter more: a variant that decides sooner from a larger
# latch pays for its charge (see parameters/sky130A.textproto).
_MAX_ENERGY_J = {"sky130A": 1.25 * 1.01e-12, "gf180mcuD": 1.25 * 2.95e-12}

# The comparator stands where the StrongARM does, on the capacitor array's
# top edge, in its column (ic/blocks/strongarm/strongarm_spec.py), so it is
# no wider than the column (its requirements' max_width, from
# ic/blocks/cdac/requirements/sar_adc.bzl: 37.575 um on sky130A, 57.58 um on
# gf180mcuD), which the array's spec holds the array to at least. No
# floorplan gives the comparator more room than that. The
# limit on its area is its cell's area when the limit was set, 10.77 x
# 20.69 um on sky130A and 12.34 x 21.93 um on gf180mcuD, with a quarter
# more: a search pays for the area that it adds, and a change of the rows
# engine that makes cells a little larger passes.
_MAX_AREA_M2 = {"sky130A": 1.25 * 223e-12, "gf180mcuD": 1.25 * 271e-12}

# Coupling into the input difference, weighted by swing before the latch
# commits: each output moves half the 0.1 VDD differential swing, the
# integrating nodes half of 45 mV, and clocks the supply. The fixed charge
# ceilings are the adopted layout's weighted coupling with a quarter more;
# README.md records the measured baselines. They are regression limits,
# not a new allocation of the kickback budget.
_MAX_INPUT_COUPLING_C = {"gf180mcuD": 0.077e-15, "sky130A": 0.118e-15}


class DoubleTailSpec(Spec[DoubleTailParameters, DoubleTailRequirements]):
    @spec()
    def test_coupling(self, condition: Condition) -> None:
        """Aggressor wiring's charge into each input's differential signal."""
        for net in ("inp", "inn"):
            contributions = self.coupling(net)
            swings = {
                "outp": condition.vdd * 0.05,
                "outn": condition.vdd * 0.05,
                "fn": 0.0225,
                "fp": 0.0225,
                "clk": condition.vdd,
                "clkb": condition.vdd,
            }
            charge = sum(
                abs(c) * swings[aggressor] for aggressor, c in contributions.items()
            )
            expect(charge, f"{net}_coupling", "C").at_most(
                _MAX_INPUT_COUPLING_C[self.pdk.name]
            )

    def _bench(
        self, condition: Condition, clkb_delay_s: float = 0.0
    ) -> DoubleTailBench:
        return DoubleTailBench(
            self.dut,
            condition,
            _CLOCK_PERIOD_S[self.pdk.name],
            _DAC_FARADS[self.pdk.name],
            clkb_delay_s=clkb_delay_s,
        )

    def _decisions_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, -_INPUT, _INPUT, _INPUT]
        return use(
            self._bench(condition), DoubleTailBench.cycles.call(sequence, common_mode)
        )

    @spec(_DECISION_CONDITIONS, benches=(_decisions_bench,))
    def test_decisions(self, condition: Condition, bench: DoubleTailBench) -> None:
        """Small inputs of either sign are resolved within the time limit,
        moving the inputs little, and the outputs and the input stage reset
        in between. Each sign follows each sign once, and the residual is
        measured where an input repeats. And the energy that a decision
        takes."""
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, -_INPUT, _INPUT, _INPUT]
        cycles = bench.cycles(sequence, common_mode)
        expect_true(
            all(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions",
        )
        expect(max(c.decision_time for c in cycles), "decision_time", "s").at_most(
            _MAX_DECISION_TIME_S[self.pdk.name]
        )
        expect(max(c.kickback for c in cycles), "kickback", "V").at_most(_MAX_KICKBACK)
        residuals = [abs(c.residual) for c in cycles if c.residual is not None]
        expect(max(residuals), "residual", "V").at_most(_MAX_KICKBACK)
        # The first cycle starts from the initial operating point.
        vdd = condition.vdd
        expect(max(c.reset_level for c in cycles[1:]), "reset_level", "V").at_most(
            _RESET_FRACTION * vdd
        )
        expect(
            min(c.precharge_level for c in cycles[1:]), "precharge_level", "V"
        ).at_least((1 - _RESET_FRACTION) * vdd)
        # Each decision pulls an output up from ground, where the reset left
        # it, its load's C V from the supply, and the comparator's own nodes
        # besides: so a decision takes more than the load's C V^2, a floor
        # that checks the measurement's sign (a window that misses a phase
        # can still clear it: the load's is less than a tenth of a
        # decision's energy).
        energies = [c.energy for c in cycles[1:]]
        expect(min(energies), "energy", "J").at_least(bench.load * vdd**2)
        expect(max(energies), "energy_budget", "J").at_most(
            _MAX_ENERGY_J[self.pdk.name]
        )

    @spec()
    def test_area(self, condition: Condition) -> None:
        """The width and area of the layout that the layout generator
        draws."""
        size = self.layout_size()
        expect(size.width, "width", "m").at_most(
            units.length_m(self.requirements.max_width)
        )
        expect(size.area, "area", "m^2").at_most(_MAX_AREA_M2[self.pdk.name])

    def _late_clkb_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        common_mode = condition["common_mode"] * condition.vdd
        delay = _CLKB_LATE_FRACTION * _CLOCK_PERIOD_S[self.pdk.name]
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        return use(
            self._bench(condition, delay),
            DoubleTailBench.cycles.call(sequence, common_mode),
        )

    @spec(_DECISION_CONDITIONS, benches=(_late_clkb_bench,))
    def test_late_clkb(self, condition: Condition, bench: DoubleTailBench) -> None:
        """With clkb as late as the clock generator may make it, inputs of
        either sign in turn are still decided correctly. (The decisions take
        longer, where the margin is smallest by more than clkb is late; the
        time limit is for the clocks' nominal timing.)"""
        common_mode = condition["common_mode"] * condition.vdd
        sequence = [_INPUT, -_INPUT, _INPUT, -_INPUT]
        cycles = bench.cycles(sequence, common_mode)
        expect_true(
            all(c.decision == (1 if c.input_difference > 0 else -1) for c in cycles),
            "correct_decisions_late_clkb",
        )

    def _systematic_offset_bench(
        self, condition: Condition
    ) -> BenchUse[DoubleTailBench]:
        common_mode = condition["common_mode"] * condition.vdd
        return use(
            self._bench(condition),
            DoubleTailBench.offset.call(common_mode, span=0.006, steps=60),
        )

    @spec(sweep("common_mode", 0.5, 0.8), benches=(_systematic_offset_bench,))
    def test_systematic_offset(
        self, condition: Condition, bench: DoubleTailBench
    ) -> None:
        """Without mismatch, the offset that the layout's asymmetry gives
        (the schematic is symmetric)."""
        common_mode = condition["common_mode"] * condition.vdd
        offset = bench.offset(common_mode, span=6e-3, steps=60)
        expect(offset, "systematic_offset", "V").within(0, _MAX_SYSTEMATIC_OFFSET)

    def _offset_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        return use(
            self._bench(condition),
            DoubleTailBench.offset.call(
                _OFFSET_COMMON_MODE * condition.vdd, span=0.06, steps=60
            ),
        )

    @spec(benches=(MonteCarlo(_offset_bench, samples=30),))
    def test_offset(
        self, condition: Condition, samples: BenchSamples[DoubleTailBench]
    ) -> None:
        """Input-referred offset from device mismatch, over Monte Carlo
        samples at the nominal condition and a common mode of 0.6 of the
        supply, where the StrongARM's spec measured it when these sizes were
        chosen; it now measures it at half the supply (see README.md)."""

        offsets = np.array(
            [
                bench.offset(
                    _OFFSET_COMMON_MODE * bench.condition.vdd, span=0.06, steps=60
                )
                for bench in samples
            ]
        )
        expect(3 * float(np.std(offsets, ddof=1)), "offset_3sigma", "V").at_most(
            _MAX_OFFSET_3SIGMA
        )
        expect(abs(float(np.mean(offsets))), "offset_mean", "V").at_most(
            _MAX_MEAN_OFFSET
        )

    def _gradient_bench(self, condition: Condition) -> BenchUse[DoubleTailBench]:
        return use(
            self._bench(condition),
            DoubleTailBench.regeneration_offset.call(
                _OFFSET_COMMON_MODE * condition.vdd
            ),
        )

    def measure_gradient(self, condition: Condition, bench: DoubleTailBench) -> float:
        return bench.regeneration_offset(_OFFSET_COMMON_MODE * condition.vdd)

    @spec(benches=(Gradients(_gradient_bench),))
    def test_gradient(
        self, condition: Condition, values: BenchSamples[DoubleTailBench]
    ) -> None:
        """Offset per unit of a linear gradient across the die, of threshold
        and of current factor, worst over its direction, NMOS and PMOS each
        with its own (see `per_gradient`), at the common mode of test_offset:
        what a cross-coupled quad of the input pair cancels, which Monte
        Carlo mismatch doesn't model. The offset is the inputs' difference
        at clk's rising edge, found from the regeneration's start, which
        resolves what a step search over decisions can't, within about
        10 mV of zero, past the 1 mV that test_systematic_offset allows
        and the 3 mV that a gradient at the limit adds; further, it is an
        error rather than a figure (`regeneration_offset`). After layout,
        the plain pair gives 6.9 um and 9.6 uV per %/mm on gf180mcuD, 4.1
        um and 1.2 uV per %/mm on sky130A, a fortieth of the limits or
        less; the quad that the rows engine's layout drew, since removed,
        cancelled the pair's part of the threshold's figure but not the
        latch's and the switches' (1.3 to 1.5 um on gf180mcuD, 0.23 to 0.26
        um on sky130A), and of the current factor's nothing on gf180mcuD
        (11.5 to 12.4 uV per %/mm) and little on sky130A (see README.md,
        "Gradients" and "Plain pair or quad")."""
        gradient = gradient_sensitivity(
            [self.measure_gradient(bench.condition, bench) for bench in values]
        )
        budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA
        expect(gradient.threshold.worst, "offset_per_threshold_gradient", "m").at_most(
            budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name]
        )
        expect(
            gradient.current_factor.worst,
            "offset_per_current_factor_gradient",
            "V/(%/mm)",
        ).at_most(
            budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name]
        )
