"""The comparators' library types, ComparatorCycles, ComparatorOffset and
RegenerationOffset, planned on the double tail bench's one fixture,
`testbench`, its DAC's bottom plates' sources at the common mode: each
simulation that a type plans is the request that the bench's measurement
makes, to the byte, on both PDKs, but for the probes of the latches'
nodes, fn and fp, which the bench saves in its offset's and its
regeneration's simulations, which don't read them, and a type plans only
what it reads (docs/measurement_types.md); and the fixture, from which
every stage plans, stays as it was: the plans are lowering only, without a
simulation. And
each type's figures, read from the simulation of its request, are the
bench's readers', to the bit, at the nominal condition on gf180mcuD:
dropping the probes moves none.

The types read the clock's timing from its source's pulse and the common
mode and the supply from their sources' DC values (comparator.py), which
the bench's fixture states as the bench computes them.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from dataclasses import replace
from typing import TypeVar

from google.protobuf.message import Message

from blocks.double_tail import double_tail_parameters, double_tail_spec
from blocks.double_tail.double_tail import double_tail
from blocks.double_tail.double_tail_bench import _SPAN, _STEP, DoubleTailBench
from blocks.double_tail.double_tail_spec import DoubleTailSpec
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim import session_pb2
from ledare.spec import bench as bench_lib
from ledare.spec.bench import use
from ledare.spec.conditions import Condition, nominal
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.comparator_cycles_pb2 import (
    ComparatorCyclesParameters,
    ComparatorCyclesResult,
)
from ledare.spec.measurements.comparator_offset_pb2 import (
    ComparatorOffsetParameters,
    ComparatorOffsetResult,
)
from ledare.spec.measurements.measured import measured, planned
from ledare.spec.measurements.measurement_type import Fixture
from ledare.spec.measurements.protocol import planned as lowered
from ledare.spec.measurements.protocol import unpack
from ledare.spec.measurements.regeneration_offset import RegenerationOffset
from ledare.spec.measurements.regeneration_offset_pb2 import (
    RegenerationOffsetParameters,
    RegenerationOffsetResult,
)
from ledare.spec.measurements.roles_pb2 import Net, Probe, Source
from ledare.spec.preparation import prepare

_PDKS = ("gf180mcuD", "sky130A")

M = TypeVar("M", bound=Message)


def _spec(pdk_name: str) -> tuple[DoubleTailSpec, Condition]:
    """The spec of the parameter files' schematic, and the nominal
    condition."""
    pdk = pdk_lib.load(pdk_name)
    params = double_tail_parameters.parameters(pdk_name)
    spec = DoubleTailSpec(
        double_tail(params, pdk),
        pdk,
        params,
        requirements=double_tail_parameters.requirements(pdk_name),
    )
    (condition,) = nominal.resolve(pdk)
    return spec, condition


def _volts(values: Sequence[float]) -> list[Quantity]:
    return [Quantity(value=v, unit="V") for v in values]


def _bound(parameters: M) -> M:
    """`parameters` with the roles that every type binds of the bench's
    fixture: the sources at the DAC's bottom plates, and the inputs, its
    top plates."""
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


def _regeneration() -> RegenerationOffsetParameters:
    """The bench's regeneration offset's search: 10 mV, then 1 mV either
    way, centred within 50 uV, three times at most, read at a twentieth of
    the supply, each stage after a cycle at its middle, where the DAC's top
    plates start."""
    return _bound(
        RegenerationOffsetParameters(
            span=Quantity(value=_SPAN, unit="V"),
            step=Quantity(value=_STEP, unit="V"),
            centred=Quantity(value=50e-6, unit="V"),
            centrings=3,
            fraction=Quantity(value=0.05, unit="1"),
            warm_up=0,
        )
    )


def _cycles(sequence: Sequence[float]) -> ComparatorCyclesParameters:
    """The cycles at `sequence`, with the latches' nodes, which their
    precharge level reads."""
    return _bound(
        ComparatorCyclesParameters(
            other_clocks=[Source(name="VCLKB")],
            precharged=[Probe(name="DUT.fn"), Probe(name="DUT.fp")],
            differences=_volts(sequence),
            commit_fraction=Quantity(value=0.1, unit="1"),
        )
    )


def _offset(span: float) -> ComparatorOffsetParameters:
    """The scan of 60 cycles `span` either way of 0."""
    return _bound(
        ComparatorOffsetParameters(span=Quantity(value=span, unit="V"), steps=60)
    )


def _unprobed(simulation: bench_lib.Simulation) -> bench_lib.Simulation:
    """The bench's `simulation` without its probes of fn and fp, which no
    reading of it reads."""
    return replace(simulation, probes=())


class PlansTest(unittest.TestCase):
    def _check(
        self,
        found: session_pb2.SessionRequest,
        today: bench_lib.Simulation,
        **case: object,
    ) -> None:
        with self.subTest(**case):
            self.assertEqual(found, today.lowered().request)

    def _plan(
        self,
        kind: str,
        parameters: Message,
        bench: DoubleTailBench,
        condition: Condition,
        common_mode: float,
    ) -> session_pb2.SessionRequest:
        """The one simulation that `kind`'s program plans of `parameters`
        on the bench's fixture at `common_mode`."""
        response = planned(
            kind,
            parameters,
            bench.testbench([0.0], common_mode),
            condition.pdk,
            condition,
        )
        self.assertEqual(response.WhichOneof("outcome"), "planned", response)
        (simulation,) = response.planned.simulations
        return simulation.request

    def test_the_cycles_of_the_decisions_and_of_a_late_clkb(self) -> None:
        """With the latches' nodes, which the cycles' precharge level
        reads."""
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            required = spec.requirements
            delay = value_in(required.clkb_delay_period_fraction, "1") * value_in(
                required.clock_period, "s"
            )
            for late, sequence in (
                (0.0, spec._inputs(1, -1, -1, 1, 1)),
                (delay, spec._inputs(1, -1, 1, -1)),
            ):
                bench = spec._bench(condition, late)
                common_mode = 0.8 * condition.vdd
                self._check(
                    self._plan(
                        "comparator_cycles",
                        _cycles(sequence),
                        bench,
                        condition,
                        common_mode,
                    ),
                    bench._prepare_cycles(
                        sequence, common_mode, bench.period, condition.vdd
                    ),
                    pdk=pdk_name,
                    clkb_delay=late,
                )

    def test_the_offsets_scans(self) -> None:
        """The systematic offset's and the Monte Carlo offset's."""
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            bench = spec._bench(condition)
            for common, span in (
                (0.5, 0.006),
                (double_tail_spec._OFFSET_COMMON_MODE, 0.06),
            ):
                common_mode = common * condition.vdd
                self._check(
                    self._plan(
                        "comparator_offset",
                        _offset(span),
                        bench,
                        condition,
                        common_mode,
                    ),
                    _unprobed(
                        bench._prepare_offset(
                            common_mode, span, 60, bench.period, condition.vdd
                        )
                    ),
                    pdk=pdk_name,
                    span=span,
                )

    def test_the_regeneration_offset_s_stages(self) -> None:
        """Its first stage about zero, as its program plans it, and two
        centrings, each about what the stage before found, as its advance
        would plan them."""
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            bench = spec._bench(condition)
            common_mode = double_tail_spec._OFFSET_COMMON_MODE * condition.vdd
            testbench = bench.testbench([0.0], common_mode)
            before = testbench.package.SerializeToString(deterministic=True)
            parameters = _regeneration()
            (first,) = bench._regeneration_step(common_mode, 0.0, _SPAN, 0).simulations
            self._check(
                self._plan(
                    "regeneration_offset", parameters, bench, condition, common_mode
                ),
                _unprobed(first),
                pdk=pdk_name,
                stage=1,
            )
            fixture = Fixture(testbench, condition.pdk.descriptor)
            for middle, refinements in ((1.3e-3, 1), (1.25e-3, 2)):
                stage = RegenerationOffset()._stage(
                    parameters, fixture, middle, _STEP, refinements
                )
                (simulation,) = stage.simulations
                (today,) = bench._regeneration_step(
                    common_mode, middle, _STEP, refinements
                ).simulations
                self._check(
                    lowered(fixture, condition, simulation).request,
                    _unprobed(today),
                    pdk=pdk_name,
                    stage=refinements + 1,
                )
            after = testbench.package.SerializeToString(deterministic=True)
            self.assertEqual(after, before)


class FiguresTest(unittest.TestCase):
    """Each type's figures and the bench's readers', each of the
    simulations of its own requests, at the nominal condition on
    gf180mcuD and the common mode of the offset's tests."""

    def setUp(self) -> None:
        self.spec, self.condition = _spec("gf180mcuD")
        self.bench = self.spec._bench(self.condition)
        self.common_mode = double_tail_spec._OFFSET_COMMON_MODE * self.condition.vdd
        self.fixture = self.bench.testbench([0.0], self.common_mode)

    def _measured(self, kind: str, parameters: Message) -> protocol_pb2.Packed:
        return measured(
            kind, parameters, self.fixture, self.condition.pdk, self.condition
        )

    def test_the_cycles(self) -> None:
        """Every figure of each cycle, the bench's reset level the higher
        of the outputs'."""
        sequence = self.spec._inputs(1, -1, -1, 1, 1)
        call = self.bench.cycles(sequence, self.common_mode)
        today = call.read(prepare(use(self.bench, call))).cycles
        found = unpack(
            self._measured("comparator_cycles", _cycles(sequence)),
            ComparatorCyclesResult,
        ).cycles
        self.assertEqual(len(found), len(today))
        for k, (cycle, expected) in enumerate(zip(found, today, strict=True)):
            with self.subTest(cycle=k):
                self.assertEqual(cycle.decision, expected.decision)
                for name, other in (
                    ("input_difference", "input_difference"),
                    ("input_at_edge", "input_at_edge"),
                    ("decision_time", "decision_time"),
                    ("reset_high", "reset_level"),
                    ("precharge_level", "precharge_level"),
                    ("kickback", "kickback"),
                    ("residual", "residual"),
                    ("residual_magnitude", "residual_magnitude"),
                    ("energy", "energy"),
                ):
                    self.assertEqual(
                        cycle.HasField(name), expected.HasField(other), name
                    )
                    self.assertEqual(
                        getattr(cycle, name), getattr(expected, other), name
                    )

    def test_the_offset(self) -> None:
        call = self.bench.offset(self.common_mode, span=0.06, steps=60)
        today = call.read(prepare(use(self.bench, call)))
        found = unpack(
            self._measured("comparator_offset", _offset(0.06)), ComparatorOffsetResult
        )
        self.assertEqual(found.offset, today)

    def test_the_regeneration_offset(self) -> None:
        call = self.bench.regeneration_offset(self.common_mode)
        today = call.read(prepare(use(self.bench, call)))
        found = unpack(
            self._measured("regeneration_offset", _regeneration()),
            RegenerationOffsetResult,
        )
        self.assertEqual(found.offset, today)


if __name__ == "__main__":
    unittest.main()
