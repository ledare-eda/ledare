"""The comparators' types on the StrongARM: the library's
RegenerationOffset, which the spec's gradient test measures, and its own
DecisionThreshold, run as their programs on the bench's fixture, of the
schematic of the parameter files at tt, 27 C, the nominal supply and the
common mode of that test. The offset from the regeneration's start is zero
without mismatch, the offset of a source at an input millivolts from zero,
and under gradients across the die where the decisions change,
ComparatorCycles' of cycles about it, within a microvolt, where the spec's
step search finds 2 mV; and the threshold's bracket holds zero, and the
known offset of a source at an input."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace

from google.protobuf.message import Message

from blocks.strongarm import strongarm_parameters, strongarm_spec
from blocks.strongarm.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
)
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import StrongArmBench
from blocks.strongarm.strongarm_layout import strongarm_layout
from blocks.strongarm.strongarm_spec import StrongArmSpec
from ledare.circuit import circuit_pb2
from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.schematic import parts
from ledare.schematic.schematic import Block
from ledare.sim.gradient import Gradient, Parameter, Polarity
from ledare.spec import runner
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCycle,
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.measured import measured
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.regeneration_offset_pb2 import (
    RegenerationOffsetParameters,
    RegenerationOffsetResult,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.spec import CURRENT_FACTOR_GRADIENT, THRESHOLD_GRADIENT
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


_THRESHOLD = "_main/blocks/strongarm/decision_threshold_program"


def _sources() -> dict[str, Source]:
    """The fixture's sources that the types bind: the inputs', the
    supply and the clocks."""
    return {
        "positive_source": Source(name="VINP"),
        "negative_source": Source(name="VINN"),
        "supply": Source(name="VDD"),
        "clock": Source(name="VCLK"),
    }


def _nets() -> dict[str, Net]:
    """The fixture's nets that the types bind: the inputs and the
    outputs."""
    return {
        "positive_input": Net(name="inp"),
        "negative_input": Net(name="inn"),
        "positive_output": Net(name="outp"),
        "negative_output": Net(name="outn"),
    }


def _regeneration() -> RegenerationOffsetParameters:
    """The spec's offset from the regeneration's start: 10 mV, then 1 mV
    either way, centred within 50 uV, three times at most, read at a
    twentieth of the supply, each stage after a cycle at its highest
    input."""
    parameters = RegenerationOffsetParameters(
        span=Quantity(value=10e-3, unit="V"),
        step=Quantity(value=1e-3, unit="V"),
        centred=Quantity(value=50e-6, unit="V"),
        centrings=3,
        fraction=Quantity(value=0.05, unit="1"),
        warm_up=1,
    )
    for name, role in {**_sources(), **_nets()}.items():
        getattr(parameters, name).CopyFrom(role)
    return parameters


def _measured_on(
    bench: StrongArmBench, kind: str, parameters: Message, common_mode: float
) -> protocol_pb2.Packed:
    """`kind`'s instance of `parameters` on the bench's fixture at
    `common_mode`, at the bench's condition, its gradient too."""
    return measured(
        kind,
        parameters,
        bench.clocked_testbench([0.0], common_mode),
        bench.condition.pdk,
        bench.condition,
    )


def _cycles(
    bench: StrongArmBench, differences: Sequence[float]
) -> list[ComparatorCycle]:
    """The cycles at `differences` about the test's common mode."""
    parameters = ComparatorCyclesParameters(
        other_clocks=[Source(name="VCLKB")],
        differences=[Quantity(value=d, unit="V") for d in differences],
        commit_fraction=Quantity(value=0.1, unit="1"),
    )
    for name, role in {**_sources(), **_nets()}.items():
        getattr(parameters, name).CopyFrom(role)
    found = _measured_on(
        bench, "comparator_cycles", parameters, _common_mode(bench.condition)
    )
    return list(unpack(found, ComparatorCyclesResult).cycles)


def _around(bench: StrongArmBench) -> tuple[float, list[tuple[float, int]]]:
    """The offset from the regeneration's start, and the decisions of
    cycles at inputs about it, in one transient: (each one's inputs'
    difference at the clock's edge less the offset, its decision), from
    the lowest up."""
    found = _measured_on(
        bench, "regeneration_offset", _regeneration(), _common_mode(bench.condition)
    )
    offset = value_in(unpack(found, RegenerationOffsetResult).offset, "V")
    inputs = [offset + d for d in _AROUND]
    cycles = _cycles(bench, [inputs[0], *inputs])[1:]
    return offset, [
        (value_in(c.input_at_edge, "V") - offset, c.decision) for c in cycles
    ]


def _threshold(bench: StrongArmBench, common_mode: float) -> DecisionThresholdResult:
    """The decision threshold about `common_mode`."""
    parameters = DecisionThresholdParameters(
        positive_output=Net(name="outp"), negative_output=Net(name="outn")
    )
    for name, role in _sources().items():
        getattr(parameters, name).CopyFrom(role)
    found = _measured_on(bench, _THRESHOLD, parameters, common_mode)
    return unpack(found, DecisionThresholdResult)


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


class OffsetTest(_Case):
    def test_the_symmetric_schematic_has_none(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            found = _measured_on(
                spec._bench(condition),
                "regeneration_offset",
                _regeneration(),
                _common_mode(condition),
            )
            offset = unpack(found, RegenerationOffsetResult).offset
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


class DecisionThresholdTest(unittest.TestCase):
    def test_symmetric_schematic_brackets_zero_at_both_common_modes(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            bench = spec._bench(condition)
            results = map_conditions(
                lambda common: _threshold(bench, common * condition.vdd), (0.5, 0.8)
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
                lambda bench: _threshold(bench, _common_mode(condition)), benches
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
