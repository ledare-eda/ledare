# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The comparators' types on the StrongARM's bench: the library's
RegenerationOffset, which the spec's gradient test measures, and its own
DecisionThreshold, each its spec's call (bench_calls.py), run alone on the
schematic of the parameter files, with its fingers' places in the cell that
its layout action drew from its stick diagram, at tt, 27 C,
the nominal supply and the common mode of that test. The offset from the
regeneration's start is zero without mismatch, the offset of a source at an
input millivolts from zero, and under gradients across the die where the
decisions change, ComparatorCycles' of the decisions' call about it, within
a microvolt, where the spec's step search finds 2 mV; and the threshold's
bracket holds zero, and the known offset of a source at an input."""

from __future__ import annotations

import os
import unittest
from collections.abc import Sequence
from dataclasses import replace

from python.runfiles import runfiles

from blocks.strongarm import bench_calls
from blocks.strongarm.measurements.decision_threshold import DecisionThreshold
from blocks.strongarm.measurements.decision_threshold_pb2 import DecisionThresholdResult
from blocks.strongarm.strongarm_pb2 import StrongArmParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.parallel import map_conditions
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block
from ledare.sim.gradient import Gradient, Parameter, Polarity
from ledare.spec import data_run, data_spec
from ledare.spec.conditions import Condition, nominal
from ledare.spec.dut import block as dut_block
from ledare.spec.measurements.library.comparator_cycles import ComparatorCycles
from ledare.spec.measurements.library.comparator_cycles_pb2 import (
    ComparatorCycle,
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.library.regeneration_offset import RegenerationOffset
from ledare.spec.measurements.library.regeneration_offset_pb2 import (
    RegenerationOffsetResult,
)
from ledare.spec.spec import CURRENT_FACTOR_GRADIENT, THRESHOLD_GRADIENT
from third_party.python import sharded_unittest

STRONGARM = block_lib.load("//blocks/strongarm:strongarm")
strongarm = STRONGARM.generator

_PDKS = STRONGARM.processes


def _cells(pdk_name: str) -> cell_pb2.Library:
    """The cells that the block's layout action drew on `pdk_name`, from
    the runfile that the test's environment names (`CELLS_<pdk>`)."""
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(os.environ[f"CELLS_{pdk_name}"])
    assert path is not None
    with open(path, "rb") as f:
        return cell_pb2.Library.FromString(f.read())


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


class _Comparator:
    """The comparator of the parameter files on a PDK, its schematic with
    its fingers' places, for the gradients, or with a source of
    `gate_source` volts at its inp half's gate, as its spec's tests call its
    bench's instances, and the nominal condition."""

    def __init__(self, pdk_name: str, gate_source: float | None = None) -> None:
        self.pdk = pdk_testing.load(pdk_name)
        params = STRONGARM.parameters(pdk_name, StrongArmParameters)
        block = strongarm(params, self.pdk)
        if gate_source is None:
            self.block = bench_calls.under_test(
                params,
                self.pdk,
                block,
                places=dut_block.read_cell(_cells(pdk_name)),
            )
        else:
            self.block = bench_calls.under_test(
                params, self.pdk, _with_gate_source(block, gate_source)
            )
        self.found = data_spec.found_of(bench_calls.SPEC)
        (self.condition,) = nominal.resolve(self.pdk)

    def regeneration(self, condition: Condition) -> float:
        """The offset from the regeneration's start at `condition`, as the
        gradient test measures it."""
        requests = bench_calls.call(self.found, self.block, "test_gradient", condition)
        found = data_run.measured(
            RegenerationOffset, requests, self.pdk, RegenerationOffsetResult
        )
        return value_in(found.offset, "V")

    def cycles(
        self, condition: Condition, differences: Sequence[float]
    ) -> list[ComparatorCycle]:
        """The decisions' cycles at `differences`, at `condition` and the
        gradient test's common mode, half the supply."""
        requests = bench_calls.call(
            self.found, self.block, "test_decisions", _at_common_mode(condition, 0.5)
        )
        parameters = data_run.parameters_of(requests, ComparatorCyclesParameters)
        del parameters.differences[:]
        parameters.differences.extend(Quantity(value=d, unit="V") for d in differences)
        found = data_run.measured(
            ComparatorCycles,
            data_run.with_parameters(requests, parameters),
            self.pdk,
            ComparatorCyclesResult,
        )
        return list(found.cycles)

    def threshold(self, common_mode: float) -> DecisionThresholdResult:
        """The decision threshold at the nominal condition and `common_mode`
        of the supply, as the systematic offset's test measures it."""
        requests = bench_calls.call(
            self.found,
            self.block,
            "test_systematic_offset",
            _at_common_mode(self.condition, common_mode),
        )
        return data_run.measured(
            DecisionThreshold, requests, self.pdk, DecisionThresholdResult
        )


def _at_common_mode(condition: Condition, fraction: float) -> Condition:
    """`condition` at a common mode of `fraction` of the supply, the spec's
    own dimension."""
    return replace(condition, values=(("common_mode", fraction, "1"),))


def _around(
    comparator: _Comparator, condition: Condition
) -> tuple[float, list[tuple[float, int]]]:
    """The offset from the regeneration's start at `condition`, and the
    decisions of cycles at inputs about it, in one transient: (each one's
    inputs' difference at the clock's edge less the offset, its decision),
    from the lowest up."""
    offset = comparator.regeneration(condition)
    inputs = [offset + d for d in _AROUND]
    cycles = comparator.cycles(condition, [inputs[0], *inputs])[1:]
    return offset, [
        (value_in(c.input_at_edge, "V") - offset, c.decision) for c in cycles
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
            comparator = _Comparator(pdk)
            conditions = [replace(comparator.condition, gradient=g) for g in gradients]
            results = map_conditions(lambda c: _around(comparator, c), conditions)
            for gradient, (offset, around) in zip(gradients, results):
                found[(pdk, gradient)] = offset
                self.check(around, pdk=pdk, gradient=gradient.describe(), found=offset)
        return found


class OffsetTest(_Case):
    def test_the_symmetric_schematic_has_none(self) -> None:
        for pdk in _PDKS:
            comparator = _Comparator(pdk)
            offset = comparator.regeneration(comparator.condition)
            with self.subTest(pdk=pdk, offset=offset):
                self.assertLess(abs(offset), 0.1e-6)

    def test_millivolts_from_zero_it_is_where_the_decisions_change(self) -> None:
        """With a source at an input's gate that puts the offset 5 mV from
        zero, either way: it is that source's, within 0.2 uV, and the
        decisions change within a microvolt of it."""
        for pdk in _PDKS:
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            comparators = [_Comparator(pdk, gate_source=v) for v in sources]
            results = map_conditions(lambda c: _around(c, c.condition), comparators)
            for volts, (offset, around) in zip(sources, results):
                self.check(around, pdk=pdk, gate_source=volts, found=offset)
                with self.subTest(pdk=pdk, gate_source=volts, found=offset):
                    self.assertAlmostEqual(offset, -volts, delta=0.2e-6)


class DecisionThresholdTest(unittest.TestCase):
    def test_symmetric_schematic_brackets_zero_at_both_common_modes(self) -> None:
        for pdk in _PDKS:
            comparator = _Comparator(pdk)
            results = map_conditions(comparator.threshold, (0.5, 0.8))
            for common, bracket in zip((0.5, 0.8), results, strict=True):
                with self.subTest(pdk=pdk, common_mode=common):
                    # Numerical input/source round-off is below the 0.2 uV
                    # reference tolerance used by the injected-offset test.
                    self.assertLessEqual(value_in(bracket.lower, "V"), 0.2e-6)
                    self.assertGreaterEqual(value_in(bracket.upper, "V"), -0.2e-6)
                    self.assertLessEqual(value_in(bracket.half_width, "V"), 125e-6)

    def test_known_input_offsets_are_inside_the_brackets(self) -> None:
        for pdk in _PDKS:
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            comparators = [_Comparator(pdk, gate_source=v) for v in sources]
            found = map_conditions(lambda c: c.threshold(0.5), comparators)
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
