"""The library's RegenerationOffset on the double tail, which the spec's
gradient test measures, run as its program on the bench's fixture, of the
schematic of the parameter files at tt, 27 C, the nominal supply and the
common mode of that test: the offset from the regeneration's start is zero
without mismatch, the offset of a source at an input millivolts from zero,
and under gradients across the die where the decisions change,
ComparatorCycles' of cycles about it, in the inputs' difference at clk's
rising edge, within a microvolt, where the spec's step search finds 0.2 mV
at best."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace

from google.protobuf.message import Message

from blocks.double_tail import double_tail_parameters, double_tail_spec
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_bench import DoubleTailBench
from blocks.double_tail.double_tail_layout import double_tail_layout
from blocks.double_tail.double_tail_spec import DoubleTailSpec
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
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source
from ledare.spec.spec import CURRENT_FACTOR_GRADIENT, THRESHOLD_GRADIENT
from tools.python import sharded_unittest

_PDKS = double_tail_parameters.PROCESSES

# The inputs' differences at clk's rising edge, from the offset found, that
# the cycles that show where the decisions change aim for, after one that
# starts from the initial operating point. What each cycle gets is the
# DAC's share of its sources' step, and what the cycle before left on the
# DAC's top plates, a few microvolts, so the test reads it at the edge. A
# cycle less than a microvolt from where they change may not be decided
# within the evaluation phase, so the decisions must change within a
# microvolt of the offset found; a figure per unit of gradient, from the
# offsets at plus and minus the gradient, is then within 0.1 um (a uV per
# mV/mm) of the decisions' for the threshold, 2.6 % of the plain pair's
# NMOS figure on sky130A, and within 1 uV per %/mm for the current factor.
_AROUND = (-8e-6, -4e-6, -2e-6, -1e-6, -0.5e-6, 0.5e-6, 1e-6, 2e-6, 4e-6, 8e-6)
_WITHIN = 0.5e-6
_UNDECIDED_WITHIN = 1e-6

# Under the NMOS threshold gradient that `per_gradient` applies, either
# way, the offset found is at least this far from zero: the input pair's
# centroids are 3.92 um apart (sky130A) and 6.96 um (gf180mcuD), which
# alone move it by 39 and 70 uV, and the bench finds 39 and 64 uV; so a
# gradient that moved nothing would fail, rather than pass with the
# decisions changing at zero.
_SHIFTED_AT_LEAST = 20e-6

# A source in series with the gate of the input pair's inp half, either
# way, which puts the offset 5 mV from zero, five times the spec's limit
# on the offset without mismatch, past the millivolt that the cycles a
# step apart reach about their middle.
_GATE_SOURCE = 5e-3


def _spec(pdk_name: str) -> tuple[DoubleTailSpec, Condition]:
    """The spec of the parameter files' schematic, with its fingers'
    places, and the nominal condition."""
    params = double_tail_parameters.parameters(pdk_name)
    pdk = pdk_lib.load(pdk_name)
    block = double_tail(params, pdk)
    cell = runner.drawn_cell(double_tail_layout, params, pdk)
    # Its places, for the gradients, and no estimate's units: its tests deal
    # no Monte Carlo sample.
    dut = runner.with_places(block, cell, block.package, pdk, estimated=())
    (condition,) = nominal.resolve(pdk)
    requirements = double_tail_parameters.requirements(pdk_name)
    return DoubleTailSpec(dut, pdk, params, requirements=requirements), condition


def _common_mode(condition: Condition) -> float:
    return double_tail_spec._OFFSET_COMMON_MODE * condition.vdd


def _with_gate_source(dut: Block, volts: float) -> Block:
    """`dut` with a source of `volts` in series with the gate of M1, the
    inp half of its input pair, so that its offset is -`volts`, as a
    layout's asymmetry may leave one at the inputs, without the part in the
    latches that a gradient shifts too. Its module, which holds the source,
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


def _bound(parameters: Message) -> Message:
    """`parameters` with the roles that every type binds of the bench's
    fixture: the sources at the DAC's bottom plates, the inputs, its top
    plates, the outputs, the supply and the clock."""
    roles: dict[str, Message] = {
        "positive_source": Source(name="VINP"),
        "negative_source": Source(name="VINN"),
        "positive_input": Net(name="inp"),
        "negative_input": Net(name="inn"),
        "positive_output": Net(name="outp"),
        "negative_output": Net(name="outn"),
        "supply": Source(name="VDD"),
        "clock": Source(name="VCLK"),
    }
    for name, role in roles.items():
        getattr(parameters, name).CopyFrom(role)
    return parameters


def _measured_on(
    bench: DoubleTailBench, kind: str, parameters: Message
) -> protocol_pb2.Packed:
    """`kind`'s instance of `parameters` on the bench's fixture at the
    test's common mode, at the bench's condition, its gradient too."""
    return measured(
        kind,
        parameters,
        bench.testbench([0.0], _common_mode(bench.condition)),
        bench.condition.pdk,
        bench.condition,
    )


def _regeneration_offset(bench: DoubleTailBench) -> float:
    """The spec's offset from the regeneration's start: 10 mV, then 1 mV
    either way, centred within 50 uV, three times at most, read at a
    twentieth of the supply, each stage after a cycle at its middle,
    where the DAC's top plates start."""
    parameters = RegenerationOffsetParameters(
        span=Quantity(value=10e-3, unit="V"),
        step=Quantity(value=1e-3, unit="V"),
        centred=Quantity(value=50e-6, unit="V"),
        centrings=3,
        fraction=Quantity(value=0.05, unit="1"),
        warm_up=0,
    )
    found = _measured_on(bench, "regeneration_offset", _bound(parameters))
    return value_in(unpack(found, RegenerationOffsetResult).offset, "V")


def _cycles(
    bench: DoubleTailBench, differences: Sequence[float]
) -> list[ComparatorCycle]:
    """The cycles at `differences`, its latches' nodes saved."""
    parameters = ComparatorCyclesParameters(
        other_clocks=[Source(name="VCLKB")],
        precharged=[Probe(name="DUT.fn"), Probe(name="DUT.fp")],
        differences=[Quantity(value=d, unit="V") for d in differences],
        commit_fraction=Quantity(value=0.1, unit="1"),
    )
    found = _measured_on(bench, "comparator_cycles", _bound(parameters))
    return list(unpack(found, ComparatorCyclesResult).cycles)


def _share(bench: DoubleTailBench) -> float:
    """How much of the sources' difference reaches the inputs' difference
    at clk's rising edge, as the inputs' own capacitance shares the DAC's
    steps: from two cycles at 1 mV and two at -1 mV."""
    cycles = _cycles(bench, [0.001, 0.001, -0.001, -0.001])
    at_edges = [value_in(c.input_at_edge, "V") for c in cycles]
    return (at_edges[1] - at_edges[3]) / 2e-3


def _around(
    bench: DoubleTailBench, share: float
) -> tuple[float, list[tuple[float, int]]]:
    """The offset from the regeneration's start, and the decisions of
    cycles about it, in one transient: (each one's inputs' difference at
    clk's rising edge less the offset, its decision), from the lowest up."""
    found = _regeneration_offset(bench)
    # The first cycle starts from the initial operating point, where the
    # DAC's top plates are at the sources; the steps after it reach them
    # in the DAC's share.
    first = found + _AROUND[0]
    sources = [first + (d - _AROUND[0]) / share for d in _AROUND]
    cycles = _cycles(bench, [first, *sources])[1:]
    return found, [(value_in(c.input_at_edge, "V") - found, c.decision) for c in cycles]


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
        """That the cycles whose inputs' difference at clk's rising edge is
        a microvolt or more below the offset found decide -1, and those
        above it +1, those half a microvolt or more from it either that way
        or not at all; and that at least two on each side are half a
        microvolt or more from it, so that the test shows where they
        change."""
        with self.subTest(**case):
            below = [d for d, _ in around if d <= -_WITHIN]
            above = [d for d, _ in around if d >= _WITHIN]
            self.assertGreaterEqual(len(below), 2, around)
            self.assertGreaterEqual(len(above), 2, around)
            for difference, decision in around:
                if abs(difference) < _WITHIN:
                    continue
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
            share = _share(spec._bench(condition))
            conditions = [replace(condition, gradient=g) for g in gradients]
            results = map_conditions(
                lambda c: _around(spec._bench(c), share), conditions
            )
            for gradient, (offset, around) in zip(gradients, results):
                found[(pdk, gradient)] = offset
                self.check(around, pdk=pdk, gradient=gradient.describe(), found=offset)
        return found


class OffsetTest(_Case):
    def test_the_symmetric_schematic_has_none(self) -> None:
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            offset = _regeneration_offset(spec._bench(condition))
            with self.subTest(pdk=pdk, offset=offset):
                self.assertLess(abs(offset), 0.1e-6)

    def test_millivolts_from_zero_it_is_where_the_decisions_change(self) -> None:
        """With a source at an input's gate that puts the offset 5 mV from
        zero, either way: it is that source's, within 0.2 uV, and the
        decisions change within a microvolt of it."""
        for pdk in _PDKS:
            spec, condition = _spec(pdk)
            share = _share(spec._bench(condition))
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            benches = [
                DoubleTailSpec(
                    _with_gate_source(spec.dut, v),
                    spec.pdk,
                    spec.parameters,
                    requirements=spec.requirements,
                )._bench(condition)
                for v in sources
            ]
            results = map_conditions(lambda bench: _around(bench, share), benches)
            for volts, (offset, around) in zip(sources, results):
                self.check(around, pdk=pdk, gate_source=volts, found=offset)
                with self.subTest(pdk=pdk, gate_source=volts, found=offset):
                    self.assertAlmostEqual(offset, -volts, delta=0.2e-6)


class ThresholdGradientTest(_Case):
    def test_it_is_where_the_decisions_change(self) -> None:
        """Each polarity's threshold gradient along x, either way, which
        moves the offset by up to 64 uV: and under the NMOS's, by at least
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
        1 %/mm, which moves the schematic's offset by up to 4.7 uV
        (gf180mcuD) and 0.6 uV (sky130A)."""
        self.check_gradients(
            _gradients("current_factor", ("nmos", "pmos"), CURRENT_FACTOR_GRADIENT)
        )


if __name__ == "__main__":
    sharded_unittest.main()
