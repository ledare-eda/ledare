# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The library's RegenerationOffset on the double tail, which the spec's
gradient test measures, its spec's call (bench_calls.py), run alone on the
schematic of the parameter files, with its fingers' places, at tt, 27 C,
the nominal supply and the common mode of that test: the offset from the
regeneration's start is zero without mismatch, the offset of a source at
an input millivolts from zero, and under gradients across the die where
the decisions change, ComparatorCycles' of the decisions' call, on the
gradient test's fixture, of cycles about it, in the inputs' difference at
clk's rising edge, within a microvolt, where the spec's step search finds
0.2 mV at best."""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace
from pathlib import Path

from python.runfiles import runfiles

from blocks.double_tail import bench_calls
from blocks.double_tail.double_tail_pb2 import DoubleTailParameters
from ledare import block as block_lib
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.parallel import map_conditions
from ledare.pdk import simulation_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity, value_in
from ledare.runfiles import own_path
from ledare.schematic import parts
from ledare.schematic.schematic import Block
from ledare.sim.compile import compile_pb2
from ledare.sim.gradient import Gradient, Parameter, Polarity
from ledare.spec import data_run, data_spec
from ledare.spec.conditions import Condition, nominal
from ledare.spec.dut import block as dut_block
from ledare.spec.measurements import protocol_pb2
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
from ledare.spec.measurements.protocol import ProtocolError, pack
from ledare.spec.measurements.roles_pb2 import Probe
from ledare.spec.spec import CURRENT_FACTOR_GRADIENT, THRESHOLD_GRADIENT
from third_party.python import sharded_unittest

DOUBLE_TAIL = block_lib.load("//blocks/double_tail:double_tail")
double_tail = DOUBLE_TAIL.generator

_PDKS = DOUBLE_TAIL.processes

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


def _cells(pdk_name: str) -> cell_pb2.Library:
    """The cells that the block's layout action drew on `pdk_name`, whose
    fingers' places the gradients read."""
    path = own_path(f"blocks/double_tail/double_tail_{pdk_name}_cells.binpb")
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return cell_pb2.Library.FromString(Path(located).read_bytes())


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


class _Comparator:
    """The comparator of the parameter files on a PDK, its schematic with
    its fingers' places, for the gradients, or with a source of
    `gate_source` volts at its inp half's gate, as its spec's tests call its
    bench's instances, and the nominal condition."""

    def __init__(self, pdk_name: str, gate_source: float | None = None) -> None:
        self.pdk = pdk_testing.load(pdk_name)
        params = DOUBLE_TAIL.parameters(pdk_name, DoubleTailParameters)
        block = double_tail(params, self.pdk)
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
        """The decisions' cycles at `differences`, their latches' nodes
        saved, on the gradient test's fixture, at its common mode, at
        `condition`."""
        decisions = bench_calls.call(
            self.found,
            self.block,
            "test_decisions",
            replace(self.condition, values=(("common_mode", 0.5, "1"),)),
        )
        gradient = bench_calls.call(self.found, self.block, "test_gradient", condition)
        requests = bench_calls.on_fixture_of(decisions, gradient)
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


def _share(comparator: _Comparator) -> float:
    """How much of the sources' difference reaches the inputs' difference
    at clk's rising edge, as the inputs' own capacitance shares the DAC's
    steps: from two cycles at 1 mV and two at -1 mV."""
    cycles = comparator.cycles(comparator.condition, [0.001, 0.001, -0.001, -0.001])
    at_edges = [value_in(c.input_at_edge, "V") for c in cycles]
    return (at_edges[1] - at_edges[3]) / 2e-3


def _around(
    comparator: _Comparator, condition: Condition, share: float
) -> tuple[float, list[tuple[float, int]]]:
    """The offset from the regeneration's start at `condition`, and the
    decisions of cycles about it, in one transient: (each one's inputs'
    difference at clk's rising edge less the offset, its decision), from
    the lowest up."""
    found = comparator.regeneration(condition)
    # The first cycle starts from the initial operating point, where the
    # DAC's top plates are at the sources; the steps after it reach them
    # in the DAC's share.
    first = found + _AROUND[0]
    sources = [first + (d - _AROUND[0]) / share for d in _AROUND]
    cycles = comparator.cycles(condition, [first, *sources])[1:]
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
            comparator = _Comparator(pdk)
            share = _share(comparator)
            conditions = [replace(comparator.condition, gradient=g) for g in gradients]
            results = map_conditions(
                lambda c: _around(comparator, c, share), conditions
            )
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
            share = _share(_Comparator(pdk))
            sources = (_GATE_SOURCE, -_GATE_SOURCE)
            comparators = [_Comparator(pdk, gate_source=v) for v in sources]
            results = map_conditions(
                lambda c: _around(c, c.condition, share), comparators
            )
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


class OnFixtureOfTest(unittest.TestCase):
    """`bench_calls.on_fixture_of` resolves the moved call's bound probes
    freshly against the destination fixture and PDK rather than copying
    `inside`/`net` from the source fixture's view."""

    @staticmethod
    def _fixture(name: str, modules: list[circuit_pb2.Module]) -> compile_pb2.Fixture:
        top = circuit_pb2.Module(
            name=name,
            kind=circuit_pb2.Module.TESTBENCH,
            ports=[circuit_pb2.Port(name="gnd", role=circuit_pb2.Port.GROUND)],
            netlist=circuit_pb2.Netlist(
                nets=["gnd"],
                instances=[
                    circuit_pb2.Instance(name="DUT", module=modules[0].name),
                ],
            ),
        )
        return compile_pb2.Fixture(
            testbench=circuit_pb2.Package(top=name, modules=[top, *modules])
        )

    def test_resolves_bound_probes_on_destination_fixture(self) -> None:
        # Source DUT holds a flat net named "X1.mid" directly inside DUT.
        src_dut = circuit_pb2.Module(
            name="src_dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(nets=["X1.mid"]),
        )
        # Destination DUT places child instance X1 holding net "mid".
        dst_child = circuit_pb2.Module(
            name="dst_child",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(nets=["mid"]),
        )
        dst_dut = circuit_pb2.Module(
            name="dst_dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(
                instances=[circuit_pb2.Instance(name="X1", module="dst_child")]
            ),
        )
        # Missing-probe destination has neither X1 nor X1.mid.
        empty_dut = circuit_pb2.Module(
            name="empty_dut",
            kind=circuit_pb2.Module.MANUFACTURABLE,
            netlist=circuit_pb2.Netlist(),
        )

        params = ComparatorCyclesParameters(precharged=[Probe(name="DUT.X1.mid")])
        source_req = data_run.PlannedCalls(
            requests=protocol_pb2.Requests(
                requests=[
                    protocol_pb2.Request(
                        id="src_call",
                        parameters=pack(params),
                        fixture="src_tb",
                        plan=protocol_pb2.Plan(),
                    )
                ],
                views={
                    "src_tb": protocol_pb2.FixtureView(
                        nets=["gnd"],
                        ground="gnd",
                        probes=[
                            protocol_pb2.Probe(
                                path="DUT.X1.mid", inside=["DUT"], net="X1.mid"
                            )
                        ],
                    )
                },
            ),
            compile_inputs=protocol_pb2.CompileInputs(
                fixtures={"src_tb": self._fixture("src_tb", [src_dut])},
                calls=[protocol_pb2.CompileCall(id="src_call", fixture="src_tb")],
            ),
            simulation=simulation_pb2.Simulation(),
        )
        dest_req = data_run.PlannedCalls(
            requests=protocol_pb2.Requests(
                requests=[
                    protocol_pb2.Request(
                        id="dst_call",
                        fixture="dst_tb",
                        plan=protocol_pb2.Plan(),
                    )
                ],
                views={"dst_tb": protocol_pb2.FixtureView(nets=["gnd"], ground="gnd")},
            ),
            compile_inputs=protocol_pb2.CompileInputs(
                fixtures={"dst_tb": self._fixture("dst_tb", [dst_dut, dst_child])},
                calls=[protocol_pb2.CompileCall(id="dst_call", fixture="dst_tb")],
            ),
            simulation=simulation_pb2.Simulation(),
        )
        moved = bench_calls.on_fixture_of(source_req, dest_req)
        self.assertEqual(
            [
                (p.path, list(p.inside), p.net)
                for p in moved.requests.views["dst_tb"].probes
            ],
            [("DUT.X1.mid", ["DUT", "X1"], "mid")],
        )

        missing_req = data_run.PlannedCalls(
            requests=protocol_pb2.Requests(
                requests=[
                    protocol_pb2.Request(
                        id="empty_call",
                        fixture="empty_tb",
                        plan=protocol_pb2.Plan(),
                    )
                ],
                views={
                    "empty_tb": protocol_pb2.FixtureView(nets=["gnd"], ground="gnd")
                },
            ),
            compile_inputs=protocol_pb2.CompileInputs(
                fixtures={"empty_tb": self._fixture("empty_tb", [empty_dut])},
                calls=[protocol_pb2.CompileCall(id="empty_call", fixture="empty_tb")],
            ),
            simulation=simulation_pb2.Simulation(),
        )
        with self.assertRaisesRegex(
            ProtocolError, "has no instance 'X1' or net 'X1.mid'"
        ):
            bench_calls.on_fixture_of(source_req, missing_req)


if __name__ == "__main__":
    sharded_unittest.main()
