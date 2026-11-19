"""Tests of the StrongARM bench's offset from the regeneration's start
(`StrongArmBench.regeneration_offset`), which the spec's gradient test
measures, on the schematic of the parameter files at tt, 27 C, the nominal
supply and the common mode of that test: that it is zero without mismatch,
that with an offset at the inputs millivolts from zero it is that offset,
and that under gradients across the die it is where the decisions change,
within a microvolt, where the spec's step search finds 2 mV; and that the
bench makes clkb as late as it is told, and counts clkb's charge in a
decision's energy."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace

import numpy as np

from blocks.strongarm import strongarm_parameters, strongarm_spec
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import (
    StrongArmBench,
    _decision_bracket,
    _refined_bracket,
    offset_bracket,
)
from blocks.strongarm.strongarm_layout import strongarm_layout
from blocks.strongarm.strongarm_pb2 import Cycle
from blocks.strongarm.strongarm_spec import StrongArmSpec
from ledare.circuit import circuit_pb2
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block
from ledare.sim import rawfile
from ledare.sim.gradient import Gradient, Parameter, Polarity
from ledare.sim.simulator import Result
from ledare.spec import runner
from ledare.spec.bench import use
from ledare.spec.conditions import Condition, nominal
from ledare.spec.preparation import prepare
from ledare.spec.spec import (
    CURRENT_FACTOR_GRADIENT,
    THRESHOLD_GRADIENT,
    record,
)
from tools.python import sharded_unittest

_PDKS = strongarm_parameters.PROCESSES

# The inputs, from the offset found, of the cycles that show where the
# decisions change, after one that starts from the initial operating
# point. A cycle less than a microvolt from where they change may not be
# decided within the evaluation phase, so the decisions must change within
# a microvolt of the offset found; a figure per unit of gradient, from the
# offsets at plus and minus the gradient, is then within 0.1 um (a uV per
# mV/mm) of the decisions' for the threshold, 2 % of the plain pair's NMOS
# figure on sky130A, and within 1 uV per %/mm for the current factor.
_AROUND = (-2e-6, -1e-6, -0.5e-6, 0.5e-6, 1e-6, 2e-6)
_UNDECIDED_WITHIN = 1e-6

# Under the NMOS threshold gradient that `per_gradient` applies, either
# way, the offset found is at least this far from zero: the input pair's
# centroids are 4.64 um apart (sky130A) and 6.12 um (gf180mcuD), which
# alone move it by 46 and 61 uV, and the bench finds 47 and 63 uV; so a
# gradient that moved nothing would fail, rather than pass with the
# decisions changing at zero.
_SHIFTED_AT_LEAST = 20e-6

# A source in series with the gate of the input pair's inp half, either
# way, which puts the offset 5 mV from zero, as far as the spec allows the
# mean offset over Monte Carlo samples to be, past the millivolt that the
# cycles a step apart reach about their middle.
_GATE_SOURCE = 5e-3


def _spec(pdk_name: str) -> tuple[StrongArmSpec, Condition]:
    """The spec of the parameter files' schematic, with its fingers'
    places, and the nominal condition."""
    params = strongarm_parameters.parameters(pdk_name)
    pdk = pdk_lib.load(pdk_name)
    block = strongarm(params, pdk)
    cell = runner.drawn_cell(strongarm_layout, params, pdk)
    # Its places, for the gradients, and no estimate's units: its tests deal
    # no Monte Carlo sample.
    dut = runner.with_places(block, cell, block.package, pdk, estimated=())
    (condition,) = nominal.resolve(pdk)
    requirements = strongarm_parameters.requirements(pdk_name)
    return StrongArmSpec(dut, pdk, params, requirements=requirements), condition


def _common_mode(condition: Condition) -> float:
    return strongarm_spec._OFFSET_COMMON_MODE * condition.vdd


def _with_gate_source(dut: Block, volts: float) -> Block:
    """`dut` with a source of `volts` in series with the gate of M1, the
    inp half of its input pair, so that its offset is -`volts`, as a
    layout's asymmetry may leave one at the inputs, without the part in the
    latch that a gradient shifts too. Its module, which holds the source,
    is a testbench's, named apart from the block's, and without its
    symmetric pairs and groups, which the source breaks."""
    package = circuit_pb2.Package()
    package.CopyFrom(dut.package)
    module = next(m for m in package.modules if m.name == package.top)
    module.name = f"{module.name}_gate_source"
    package.top = module.name
    module.kind = circuit_pb2.Module.TESTBENCH
    del module.netlist.intents[:]
    (pair,) = (d for d in module.netlist.devices if d.name == "M1")
    if pair.mosfet.g != "inp":
        raise ValueError(f"M1's gate is {pair.mosfet.g}, not inp")
    pair.mosfet.g = "inp_gate"
    module.netlist.nets.append("inp_gate")
    source = parts.vsource(volts).device("VGATE", {"p": "inp_gate", "n": "inp"})
    module.netlist.devices.append(source)
    return Block(package)


def _around(bench: StrongArmBench) -> tuple[float, list[tuple[float, int]]]:
    """The offset from the regeneration's start, and the decisions of
    cycles at inputs about it, in one transient: (each input less the
    offset, its decision), from the lowest up."""
    common_mode = _common_mode(bench.condition)
    found = prepare(
        use(bench, StrongArmBench.regeneration_offset.call(common_mode))
    ).regeneration_offset(common_mode)
    found = value_in(found, "V")
    inputs = [found + d for d in _AROUND]
    measured = prepare(
        use(bench, StrongArmBench.cycles.call([inputs[0], *inputs], common_mode))
    ).cycles([inputs[0], *inputs], common_mode)
    cycles = measured.cycles[1:]
    return found, [
        (value_in(c.input_difference, "V") - found, c.decision) for c in cycles
    ]


def _gradients(
    parameter: Parameter, polarities: tuple[Polarity, ...], size: float
) -> list[Gradient]:
    """Each polarity's gradient along x, either way."""
    return [
        Gradient(parameter, polarity, 1.0, 0.0, sign * size)
        for polarity in polarities
        for sign in (1.0, -1.0)
    ]


class _Case(unittest.TestCase):
    def check(self, around: list[tuple[float, int]], **case: object) -> None:
        """That the cycles a microvolt or more below the offset found
        decide -1 and those above it +1, and the cycles nearer it either
        that way or not at all."""
        with self.subTest(**case):
            for difference, decision in around:
                allowed = {-1, 0} if difference < 0 else {1, 0}
                if abs(difference) >= _UNDECIDED_WITHIN:
                    allowed.discard(0)
                self.assertIn(decision, allowed, around)

    def check_gradients(
        self, gradients: list[Gradient]
    ) -> dict[tuple[str, Gradient], float]:
        """`check` under each of `gradients`, on each PDK. Returns the
        offsets found, by PDK and gradient."""
        found: dict[tuple[str, Gradient], float] = {}
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            conditions = [replace(condition, gradient=g) for g in gradients]
            results = map_conditions(lambda c: _around(spec._bench(c)), conditions)
            for gradient, (offset, around) in zip(gradients, results):
                found[(pdk, gradient)] = offset
                self.check(around, pdk=pdk, gradient=gradient.describe(), found=offset)
        return found


class ClkbTest(unittest.TestCase):
    """The late-clkb test's bench makes clkb late, and a cycle's energy
    counts the charge that clkb's source drives into the circuit, on
    neither of which any other test depends: without them,
    test_late_clkb would decide with clkb on time, and the energy would
    leave out the dummy switches' gates."""

    def _bench(self, delay: float) -> StrongArmBench:
        pdk = pdk_lib.load("sky130A")
        requirements = strongarm_parameters.requirements(pdk.name)
        (condition,) = nominal.resolve(pdk)
        return StrongArmBench(
            strongarm(strongarm_parameters.parameters(pdk.name), pdk),
            condition,
            value_in(requirements.clock_period, "s"),
            load_farads=value_in(requirements.load, "F"),
            clkb_delay_s=delay,
        )

    def test_clkb_s_edges_are_as_late_as_the_bench_says(self) -> None:
        for delay in (0.0, 10e-12):
            with self.subTest(delay=delay):
                module = self._bench(delay).testbench([5e-3, -5e-3], 0.9).module
                pulses = {
                    d.name: d.voltage_source.value.pulse
                    for d in module.netlist.devices
                    if d.name in ("VCLK", "VCLKB")
                }
                clk, clkb = pulses["VCLK"], pulses["VCLKB"]
                self.assertAlmostEqual(clkb.delay_s - clk.delay_s, delay, delta=1e-15)
                # Its complement: high while clk is low, the same edges.
                self.assertEqual((clkb.initial, clkb.pulsed), (clk.pulsed, clk.initial))
                self.assertEqual(
                    (clkb.rise_s, clkb.fall_s, clkb.width_s, clkb.period_s),
                    (clk.rise_s, clk.fall_s, clk.width_s, clk.period_s),
                )

    def test_the_energy_counts_clkb_s_charge(self) -> None:
        # A cycle in which clkb's source alone drives 1 uA into the
        # circuit, and nothing else draws a current: its energy is that
        # charge at the supply.
        bench = self._bench(0.0)
        period, vdd = bench.period, bench.condition.vdd
        t = np.linspace(0.0, 2 * period, 2001)
        zero = np.zeros_like(t)
        driven = {"VDD": zero, "VCLK": zero, "VCLKB": -1e-6 + zero}
        vectors: dict[str, np.ndarray] = {
            "time": t,
            "v(outp)": vdd + zero,
            "v(outn)": zero,
            **{f"i(v{name.lower()})": i for name, i in driven.items()},
        }
        plot = rawfile.Plot("transient", vectors, list(vectors))
        result = Result(bench.transient(2), plot)
        rising = [period / 2, 3 * period / 2]
        cycles = bench._cycles(result, rising, [5e-3, 5e-3])
        for cycle in cycles:
            self.assertAlmostEqual(
                value_in(cycle.energy, "J"), vdd * 1e-6 * period, delta=1e-20
            )


class OffsetTest(_Case):
    def test_the_symmetric_schematic_has_none(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            offset = prepare(
                use(
                    spec._bench(condition),
                    StrongArmBench.regeneration_offset.call(_common_mode(condition)),
                )
            ).regeneration_offset(_common_mode(condition))
            with self.subTest(pdk=pdk, offset=offset):
                self.assertLess(abs(value_in(offset, "V")), 0.1e-6)

    def test_millivolts_from_zero_it_is_where_the_decisions_change(self) -> None:
        """With a source at an input's gate that puts the offset 5 mV from
        zero, either way: it is that source's, within 0.2 uV, and the
        decisions change within a microvolt of it."""
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            bench = spec._bench(condition)
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            benches = [
                StrongArmBench(
                    _with_gate_source(spec.dut, v), condition, bench.period, bench.load
                )
                for v in sources
            ]
            results = map_conditions(_around, benches)
            for volts, (offset, around) in zip(sources, results):
                self.check(around, pdk=pdk, gate_source=volts, found=offset)
                with self.subTest(pdk=pdk, gate_source=volts, found=offset):
                    self.assertAlmostEqual(offset, -volts, delta=0.2e-6)


class DecisionBracketTest(unittest.TestCase):
    @staticmethod
    def cycles(values: Sequence[tuple[float, int]]) -> list[Cycle]:
        return [
            Cycle(
                input_difference=Quantity(value=v, unit="V"),
                decision=decision,
                decision_time=Quantity(value=0.0, unit="s"),
                reset_level=Quantity(value=1.0, unit="V"),
                energy=Quantity(value=0.0, unit="J"),
            )
            for v, decision in values
        ]

    def test_undecided_cycles_widen_the_reported_bracket(self) -> None:
        found = _decision_bracket(
            self.cycles(
                [
                    (-2e-3, -1),
                    (-1e-3, -1),
                    (0.0, 0),
                    (0.5e-3, 0),
                    (1e-3, 1),
                    (2e-3, 1),
                ]
            )
        )
        self.assertEqual(found, offset_bracket(-1e-3, 1e-3, 2))
        self.assertEqual(value_in(found.midpoint, "V"), 0.0)
        self.assertEqual(value_in(found.half_width, "V"), 1e-3)

    def test_invalid_scans_do_not_produce_a_scalar_offset(self) -> None:
        cases = [
            ([], "no resolved"),
            ([(-1.0, 0), (1.0, 0)], "no resolved"),
            ([(-1.0, 1), (1.0, 1)], "no resolved"),
            ([(-1.0, -1), (0.0, 1), (1.0, -1)], "nonmonotonic"),
            ([(1.0, -1), (0.0, 1)], "strictly increasing"),
            ([(0.0, -1), (0.0, 1)], "strictly increasing"),
            ([(-1.0, -1), (float("nan"), 1)], "finite"),
            ([(-1.0, -1), (1.0, 2)], "invalid threshold decision"),
        ]
        for values, message in cases:
            with self.subTest(values=values):
                with self.assertRaisesRegex(ValueError, message):
                    _decision_bracket(self.cycles(values))

    def test_edge_scans_refine_each_end_where_they_agree(self) -> None:
        """A fine bracket of 0 to 300 uV, 3 undecided cycles inside, and the
        scans about its ends, at 6.25 uV from a fine step below an end to
        one above: the last negative of the lower scan raises the lower
        end, the first positive of the upper scan lowers the upper end."""
        fine = offset_bracket(0.0, 300e-6, 3)
        lower = self.cycles(
            [(-25e-6, -1), (-12.5e-6, -1), (0.0, -1), (6.25e-6, -1), (12.5e-6, 0)]
        )
        upper = self.cycles([(281.25e-6, 0), (287.5e-6, 1), (300e-6, 1), (325e-6, 1)])
        self.assertEqual(
            _refined_bracket(fine, lower, upper), offset_bracket(6.25e-6, 287.5e-6, 3)
        )
        undecided = self.cycles([(0.0, 0), (6.25e-6, 0), (12.5e-6, 0)])
        self.assertEqual(_refined_bracket(fine, undecided, undecided), fine)

    def test_contradicting_edge_scans_refine_nothing(self) -> None:
        """Of the bracket of 0 to 300 uV: a lower scan that decides positive
        at 6.25 uV and negative at 12.5 and 18.75 uV, out of order, keeps
        the lower end, as does one with a positive at or below it, and an
        upper scan with a negative at or above the upper end keeps that;
        where the two scans contradict each other, a negative of one at or
        above a positive of the other, both ends stay the fine scan's."""
        fine = offset_bracket(0.0, 300e-6, 3)
        agreeing_upper = self.cycles([(287.5e-6, 0), (293.75e-6, 1)])
        cases = [
            (
                self.cycles([(6.25e-6, 1), (12.5e-6, -1), (18.75e-6, -1)]),
                agreeing_upper,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                self.cycles([(-6.25e-6, 1), (6.25e-6, 1), (12.5e-6, 1)]),
                agreeing_upper,
                offset_bracket(0.0, 293.75e-6, 3),
            ),
            (
                self.cycles([(0.0, -1), (6.25e-6, -1)]),
                self.cycles([(293.75e-6, 1), (306.25e-6, -1)]),
                offset_bracket(6.25e-6, 300e-6, 3),
            ),
            (
                self.cycles([(0.0, -1), (6.25e-6, -1), (18.75e-6, -1)]),
                self.cycles([(12.5e-6, 1), (300e-6, 1)]),
                fine,
            ),
        ]
        narrow = offset_bracket(0.0, 25e-6, 0)
        cases.append(
            (
                self.cycles([(12.5e-6, -1), (18.75e-6, -1)]),
                self.cycles([(6.25e-6, 1), (12.5e-6, 1)]),
                narrow,
            )
        )
        for lower, upper, expected in cases:
            bracket = narrow if expected is narrow else fine
            with self.subTest(lower=lower, upper=upper):
                self.assertEqual(_refined_bracket(bracket, lower, upper), expected)

    def test_spec_uses_both_endpoints_and_reports_lost_precision(self) -> None:
        spec, condition = _spec("gf180mcuD")
        condition = replace(condition, values=(("common_mode", 0.5, "1"),))
        cases = [
            (offset_bracket(1.35e-3, 1.45e-3), []),
            # Midpoint 1.45 mV is inside 1.5 mV, but the bracket is not.
            (offset_bracket(1.35e-3, 1.55e-3), ["threshold_upper"]),
            # A midpoint of zero does not hide a wide metastable gap.
            (offset_bracket(-0.2e-3, 0.2e-3), ["threshold_half_width"]),
        ]
        for bracket, failed in cases:
            with self.subTest(bracket=bracket):
                recording = record("test_systematic_offset", condition)
                spec.test_systematic_offset(condition, bracket)
                self.assertEqual(
                    [m.label for m in recording.measurements if not m.passed], failed
                )


class DecisionThresholdTest(unittest.TestCase):
    def test_symmetric_schematic_brackets_zero_at_both_common_modes(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            bench = spec._bench(condition)
            results = map_conditions(
                lambda common: prepare(
                    use(
                        bench,
                        StrongArmBench.decision_threshold.call(common * condition.vdd),
                    )
                ).decision_threshold(common * condition.vdd),
                (0.5, 0.8),
            )
            for common, bracket in zip((0.5, 0.8), results, strict=True):
                with self.subTest(pdk=pdk, common_mode=common):
                    # Numerical input/source round-off is below the 0.2 uV
                    # reference tolerance used by the injected-offset test.
                    self.assertLessEqual(value_in(bracket.lower, "V"), 0.2e-6)
                    self.assertGreaterEqual(value_in(bracket.upper, "V"), -0.2e-6)
                    self.assertLessEqual(value_in(bracket.half_width, "V"), 125e-6)

    def test_known_input_offsets_are_inside_the_brackets(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            bench = spec._bench(condition)
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            benches = [
                StrongArmBench(
                    _with_gate_source(spec.dut, volts),
                    condition,
                    bench.period,
                    bench.load,
                )
                for volts in sources
            ]
            found = map_conditions(
                lambda bench: prepare(
                    use(
                        bench,
                        StrongArmBench.decision_threshold.call(_common_mode(condition)),
                    )
                ).decision_threshold(_common_mode(condition)),
                benches,
            )
            for volts, bracket in zip(sources, found, strict=True):
                with self.subTest(pdk=pdk, source=volts):
                    self.assertLessEqual(value_in(bracket.lower, "V"), -volts + 0.2e-6)
                    self.assertGreaterEqual(
                        value_in(bracket.upper, "V"), -volts - 0.2e-6
                    )
                    self.assertLessEqual(value_in(bracket.half_width, "V"), 125e-6)


class ThresholdGradientTest(_Case):
    def test_it_is_where_the_decisions_change(self) -> None:
        """Each polarity's threshold gradient along x, either way, which
        moves the offset by up to 63 uV: and under the NMOS's, by at least
        _SHIFTED_AT_LEAST, of the opposite sign either way."""
        found = self.check_gradients(
            _gradients("threshold", ("nmos", "pmos"), THRESHOLD_GRADIENT)
        )
        for pdk in _PDKS:
            rise, fall = (
                found[(pdk, g)]
                for g in _gradients("threshold", ("nmos",), THRESHOLD_GRADIENT)
            )
            with self.subTest(pdk=pdk, rise=rise, fall=fall):
                self.assertGreaterEqual(min(abs(rise), abs(fall)), _SHIFTED_AT_LEAST)
                self.assertLess(rise * fall, 0)


class CurrentFactorGradientTest(_Case):
    def test_it_is_where_the_decisions_change(self) -> None:
        """Each polarity's current-factor gradient along x, either way, of
        1 %/mm, which moves the schematic's offset by up to 6.9 uV
        (gf180mcuD) and 1.4 uV (sky130A)."""
        self.check_gradients(
            _gradients("current_factor", ("nmos", "pmos"), CURRENT_FACTOR_GRADIENT)
        )


if __name__ == "__main__":
    sharded_unittest.main()
