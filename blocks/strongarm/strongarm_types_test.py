"""The comparators' library types, ComparatorCycles, ComparatorOffset and
RegenerationOffset, and the StrongARM's own DecisionThreshold, planned on
the StrongARM bench's one fixture, `clocked_testbench`, its inputs' sources
at the common mode: each simulation that a type plans is the request that
the bench's measurement makes, to the byte, on both PDKs, so that its port
reruns no solver action; and the fixture, from which every stage plans,
stays as it was. The plans are lowering only, without a simulation.

The types read the clock's timing from its source's pulse and the common
mode and the supply from their sources' DC values (comparator.py), which
the bench's fixture states as the bench computes them.

And each type's figures, read from the simulation of its request, are the
bench's readers' at the nominal condition on gf180mcuD, but for what moves
by rounding (decisions/specs.md, "The comparators' types read one kind of
fixture, ..."): a cycle's energy, which the types integrate once, the
supply's current and the clocks' summed, where the bench integrated each
apart, within `_ENERGY` of it; and the offsets, which the types read in the
inputs' difference at the clock's edge, where the bench read the sources'
difference, which the inputs' differs from by rounding, within `_VOLTS`.
"""

from __future__ import annotations

import unittest
from collections.abc import Sequence
from typing import TypeVar

import numpy as np
from google.protobuf.message import Message

from blocks.strongarm import strongarm_parameters, strongarm_spec
from blocks.strongarm.decision_threshold import (
    DecisionThreshold,
    edge_scans,
    fine_scan,
    offset_bracket,
)
from blocks.strongarm.decision_threshold_pb2 import (
    DecisionThresholdParameters,
    DecisionThresholdResult,
)
from blocks.strongarm.strongarm import strongarm
from blocks.strongarm.strongarm_bench import _SPAN, _STEP, StrongArmBench
from blocks.strongarm.strongarm_spec import StrongArmSpec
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
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.preparation import prepare

_PDKS = ("gf180mcuD", "sky130A")

_THRESHOLD = "_main/blocks/strongarm/decision_threshold_program"

M = TypeVar("M", bound=Message)

# How far a cycle's energy may move, relative to it: the two integrals'
# rounding, 2.1e-16 at most here, a few times over.
_ENERGY = 1e-15

# How far the inputs' difference at the edge may be from the sources', and
# an offset, the mean of two of them or a line's zero through three, from
# the bench's: a few ulps of the common mode, 1.65 V, whose sides' rounding
# leaves the inputs' difference 3.3e-16 V from the sources' here, a few
# times over; the offset moved 3.5e-18 V and the regeneration offset
# 7.4e-17 V.
_VOLTS = 1e-15


def _spec(pdk_name: str) -> tuple[StrongArmSpec, Condition]:
    """The spec of the parameter files' schematic, and the nominal
    condition."""
    pdk = pdk_lib.load(pdk_name)
    params = strongarm_parameters.parameters(pdk_name)
    spec = StrongArmSpec(
        strongarm(params, pdk),
        pdk,
        params,
        requirements=strongarm_parameters.requirements(pdk_name),
    )
    (condition,) = nominal.resolve(pdk)
    return spec, condition


def _volts(values: Sequence[float]) -> list[Quantity]:
    return [Quantity(value=v, unit="V") for v in values]


def _bound(parameters: M) -> M:
    """`parameters` with the roles that every type binds of the bench's
    fixture."""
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


def _threshold() -> DecisionThresholdParameters:
    """The decision threshold, of the bench's fixture's roles but its
    inputs, which it doesn't read."""
    return DecisionThresholdParameters(
        positive_source=Source(name="VINP"),
        negative_source=Source(name="VINN"),
        positive_output=Net(name="outp"),
        negative_output=Net(name="outn"),
        supply=Source(name="VDD"),
        clock=Source(name="VCLK"),
    )


def _regeneration() -> RegenerationOffsetParameters:
    """The bench's regeneration offset's search: 10 mV, then 1 mV either
    way, centred within 50 uV, three times at most, read at a twentieth of
    the supply, each stage after a cycle at its highest input."""
    return _bound(
        RegenerationOffsetParameters(
            span=Quantity(value=_SPAN, unit="V"),
            step=Quantity(value=_STEP, unit="V"),
            centred=Quantity(value=50e-6, unit="V"),
            centrings=3,
            fraction=Quantity(value=0.05, unit="1"),
            warm_up=1,
        )
    )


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
        bench: StrongArmBench,
        condition: Condition,
        common_mode: float,
    ) -> session_pb2.SessionRequest:
        """The one simulation that `kind`'s program plans of `parameters`
        on the bench's fixture at `common_mode`."""
        response = planned(
            kind,
            parameters,
            bench.clocked_testbench([0.0], common_mode),
            condition.pdk,
            condition,
        )
        self.assertEqual(response.WhichOneof("outcome"), "planned", response)
        (simulation,) = response.planned.simulations
        return simulation.request

    def test_the_cycles_of_the_decisions_and_of_a_late_clkb(self) -> None:
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            delay = value_in(spec.requirements.clkb_delay_period_fraction, "1") * (
                value_in(spec.requirements.clock_period, "s")
            )
            for late in (0.0, delay):
                bench = spec._bench(condition, late)
                common_mode = 0.8 * condition.vdd
                sequence = spec._sequence()
                parameters = _bound(
                    ComparatorCyclesParameters(
                        other_clocks=[Source(name="VCLKB")],
                        differences=_volts(sequence),
                        commit_fraction=Quantity(value=0.1, unit="1"),
                    )
                )
                self._check(
                    self._plan(
                        "comparator_cycles", parameters, bench, condition, common_mode
                    ),
                    bench._prepare_cycles(
                        sequence, common_mode, bench.period, condition.vdd
                    ),
                    pdk=pdk_name,
                    clkb_delay=late,
                )

    def test_the_offset_s_scan(self) -> None:
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            bench = spec._bench(condition)
            common_mode = strongarm_spec._OFFSET_COMMON_MODE * condition.vdd
            parameters = _bound(
                ComparatorOffsetParameters(
                    span=Quantity(value=0.06, unit="V"), steps=60
                )
            )
            self._check(
                self._plan(
                    "comparator_offset", parameters, bench, condition, common_mode
                ),
                bench._prepare_offset(
                    common_mode, 0.06, 60, bench.period, condition.vdd
                ),
                pdk=pdk_name,
            )

    def test_the_regeneration_offset_s_stages(self) -> None:
        """Its first stage about zero, as its program plans it, and a
        centring about what that found, as its advance would plan it."""
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            bench = spec._bench(condition)
            common_mode = strongarm_spec._OFFSET_COMMON_MODE * condition.vdd
            testbench = bench.clocked_testbench([0.0], common_mode)
            before = testbench.package.SerializeToString(deterministic=True)
            parameters = _regeneration()
            (first,) = bench._regeneration_step(common_mode, 0.0, _SPAN, 0).simulations
            self._check(
                self._plan(
                    "regeneration_offset", parameters, bench, condition, common_mode
                ),
                first,
                pdk=pdk_name,
                stage=1,
            )
            fixture = Fixture(testbench, condition.pdk.descriptor)
            stage = RegenerationOffset()._stage(parameters, fixture, 1.3e-3, _STEP, 1)
            (simulation,) = stage.simulations
            (today,) = bench._regeneration_step(
                common_mode, 1.3e-3, _STEP, 1
            ).simulations
            self._check(
                lowered(fixture, condition, simulation).request,
                today,
                pdk=pdk_name,
                stage=2,
            )
            after = testbench.package.SerializeToString(deterministic=True)
            self.assertEqual(after, before)

    def test_the_decision_threshold_s_stages(self) -> None:
        """The coarse scan, as its program plans it; the fine scan about a
        bracket that it found, and the two scans about the ends of one
        that that found, as its advances would plan them."""
        for pdk_name in _PDKS:
            spec, condition = _spec(pdk_name)
            bench = spec._bench(condition)
            common_mode = strongarm_spec._OFFSET_COMMON_MODE * condition.vdd
            testbench = bench.clocked_testbench([0.0], common_mode)
            coarse = [float(v) for v in np.linspace(-10e-3, 10e-3, 41)]
            self._check(
                self._plan(_THRESHOLD, _threshold(), bench, condition, common_mode),
                bench._clocked([coarse[-1], *coarse], common_mode),
                pdk=pdk_name,
                stage=1,
            )
            fixture = Fixture(testbench, condition.pdk.descriptor)
            fine = fine_scan(offset_bracket(-1.5e-3, -1.0e-3))
            lower, upper = edge_scans(offset_bracket(-1.225e-3, -1.2e-3))
            for stage, scan in ((2, fine), (3, lower), (3, upper)):
                simulation = DecisionThreshold()._scan(_threshold(), fixture, scan)
                self._check(
                    lowered(fixture, condition, simulation).request,
                    bench._clocked([scan[-1], *scan], common_mode),
                    pdk=pdk_name,
                    stage=stage,
                    first=scan[0],
                )


def _cycles(sequence: Sequence[float]) -> ComparatorCyclesParameters:
    """The cycles at `sequence`, of the bench's clocks."""
    return _bound(
        ComparatorCyclesParameters(
            other_clocks=[Source(name="VCLKB")],
            differences=_volts(sequence),
            commit_fraction=Quantity(value=0.1, unit="1"),
        )
    )


class FiguresTest(unittest.TestCase):
    """Each type's figures and the bench's readers', each of the
    simulations of its own requests, at the nominal condition on
    gf180mcuD and the common mode of the offset's tests."""

    def setUp(self) -> None:
        self.spec, self.condition = _spec("gf180mcuD")
        self.bench = self.spec._bench(self.condition)
        self.common_mode = strongarm_spec._OFFSET_COMMON_MODE * self.condition.vdd
        self.fixture = self.bench.clocked_testbench([0.0], self.common_mode)

    def _measured(self, kind: str, parameters: Message) -> protocol_pb2.Packed:
        return measured(
            kind, parameters, self.fixture, self.condition.pdk, self.condition
        )

    def test_the_cycles(self) -> None:
        sequence = self.spec._sequence()
        call = self.bench.cycles(sequence, self.common_mode)
        today = call.read(prepare(use(self.bench, call))).cycles
        found = unpack(
            self._measured("comparator_cycles", _cycles(sequence)),
            ComparatorCyclesResult,
        ).cycles
        for k, (cycle, expected) in enumerate(zip(found, today, strict=True)):
            with self.subTest(cycle=k):
                self.assertEqual(cycle.decision, expected.decision)
                self.assertEqual(cycle.decision_time, expected.decision_time)
                self.assertEqual(cycle.input_difference, expected.input_difference)
                # The bench's reset level, the lower of the outputs'.
                self.assertEqual(cycle.reset_low, expected.reset_level)
                self.assertEqual(cycle.energy.unit, "J")
                self.assertAlmostEqual(
                    value_in(cycle.energy, "J") / value_in(expected.energy, "J"),
                    1,
                    delta=_ENERGY,
                )
                self.assertAlmostEqual(
                    value_in(cycle.input_at_edge, "V"),
                    value_in(cycle.input_difference, "V"),
                    delta=_VOLTS,
                )

    def test_the_offset(self) -> None:
        call = self.bench.offset(self.common_mode, span=0.06, steps=60)
        today = call.read(prepare(use(self.bench, call)))
        found = unpack(
            self._measured(
                "comparator_offset",
                _bound(
                    ComparatorOffsetParameters(
                        span=Quantity(value=0.06, unit="V"), steps=60
                    )
                ),
            ),
            ComparatorOffsetResult,
        )
        self.assertEqual(found.offset.unit, "V")
        self.assertAlmostEqual(
            value_in(found.offset, "V"), value_in(today, "V"), delta=_VOLTS
        )

    def test_the_decision_threshold(self) -> None:
        """Its bracket, in the sources' difference, as the bench's."""
        call = self.bench.decision_threshold(self.common_mode)
        today = call.read(prepare(use(self.bench, call)))
        found = unpack(
            self._measured(_THRESHOLD, _threshold()), DecisionThresholdResult
        )
        for name in ("lower", "upper", "midpoint", "half_width"):
            self.assertEqual(getattr(found, name), getattr(today, name), name)
        self.assertEqual(found.undecided, today.undecided)

    def test_the_regeneration_offset(self) -> None:
        call = self.bench.regeneration_offset(self.common_mode)
        today = call.read(prepare(use(self.bench, call)))
        found = unpack(
            self._measured("regeneration_offset", _regeneration()),
            RegenerationOffsetResult,
        )
        self.assertEqual(found.offset.unit, "V")
        self.assertAlmostEqual(
            value_in(found.offset, "V"), value_in(today, "V"), delta=_VOLTS
        )


if __name__ == "__main__":
    unittest.main()
