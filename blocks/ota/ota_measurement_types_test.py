"""The OTA's measurements as measurement types, held to OtaBench.

The four types that the OTA's port instantiates (proposals/measurements.md,
step 5), AmplifierOffset, OperatingPoint and OpenLoopResponse of Ledare's
library and the OTA's own AmplifierSwing, each run as its program on
requests made from OtaBench's own fixtures, at conditions of both PDKs, a
Monte Carlo sample among them, as a bench of data will declare them:

- `offset`, an AmplifierOffset on the follower, `inp` held to `out`;
- `supply_current`, an OperatingPoint's current of VDD on the follower;
- `systematic_drift`, the offset at the condition less the supply's scale
  times the offset at the nominal condition, on the follower made at it:
  an expression of two AmplifierOffsets, or of two OperatingPoints'
  voltages;
- `dc_gain`, an OpenLoopResponse on the follower, and `loop`, one closed,
  on the loop;
- `transfer_curve`, an AmplifierSwing on the open loop.

Each plans the requests that OtaBench's preparation makes, to the byte,
and records them as its planning does, but the loop's: its preparation runs
an operating point before the AC analysis, which no reader reads, and the
type plans the AC analysis alone. Each type's figures, from the results of
OtaBench's own simulations, are its readers' to the bit; the loop's, from
the type's own request, are too.
"""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, ClassVar, TypeVar

from google.protobuf.message import Message

from blocks.ota import ota_parameters
from blocks.ota.amplifier_swing_pb2 import AmplifierSwingParameters
from blocks.ota.ota import ota
from blocks.ota.ota_bench import OtaBench
from blocks.ota.ota_pb2 import Loop, TransferCurve
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity, value_in
from ledare.sim import kernel
from ledare.sim.simulator import _ngspice
from ledare.spec.bench import MeasurementCall, use
from ledare.spec.conditions import (
    Condition,
    corners,
    monte_carlo,
    nominal,
    passive_corners,
    supplies,
    temperatures,
)
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.amplifier_offset_pb2 import (
    AmplifierOffsetParameters,
    AmplifierOffsetResult,
)
from ledare.spec.measurements.harness import program, run
from ledare.spec.measurements.open_loop_response_pb2 import (
    OpenLoopResponseParameters,
    OpenLoopResponseResult,
)
from ledare.spec.measurements.operating_point_pb2 import (
    OperatingPointParameters,
    OperatingPointResult,
)
from ledare.spec.measurements.protocol import (
    condition_proto,
    fixture_proto,
    pack,
    simulation_result,
    unpack,
)
from ledare.spec.measurements.roles_pb2 import Net, Source
from ledare.spec.preparation import Catalog, Results, local
from ledare.spec.preparation_pb2 import PreparedSession
from tools.python import sharded_unittest

M = TypeVar("M", bound=Message)

# The types' programs, by their names.
_PROGRAMS = {
    "amplifier_offset": "_main/ledare/spec/measurements/amplifier_offset_program",
    "operating_point": "_main/ledare/spec/measurements/operating_point_program",
    "open_loop_response": "_main/ledare/spec/measurements/open_loop_response_program",
    "amplifier_swing": "_main/blocks/ota/amplifier_swing_program",
}

# The load of the OTA's requirements on both PDKs.
_LOAD_F = 1e-12

# OtaSpec's transfer curve: 200 mV either way, in steps of 0.1 mV.
_SPAN_V = 0.2
_STEP_V = 0.0001


def _q(value: float, unit: str) -> Quantity:
    return Quantity(value=value, unit=unit)


def _response(*, closed: bool) -> OpenLoopResponseParameters:
    """OtaBench's AC analysis, from VIN to out: 1 Hz to 10 GHz, 20 points a
    decade."""
    return OpenLoopResponseParameters(
        output=Net(name="out"),
        source=Source(name="VIN"),
        start=_q(1.0, "Hz"),
        stop=_q(10e9, "Hz"),
        per_decade=20,
        closed=closed,
    )


def _bits(message: Message) -> bytes:
    """`message`'s bytes, which hold each double's bits."""
    return message.SerializeToString(deterministic=True)


@dataclass(frozen=True)
class Instance:
    """An instance of a type, as a bench of data declares it: the type, its
    parameters, its fixture, by its name, and the condition."""

    type: str
    parameters: Message
    fixture: str
    condition: Condition


@dataclass(frozen=True)
class Today:
    """What OtaBench gives at a condition: each measurement's figure and its
    sessions, by the measurement's name, and the solver's results and the
    requests that its planning wrote."""

    figures: Mapping[str, object]
    sessions: Mapping[str, Sequence[PreparedSession]]
    results: Results
    requests: Path


def _today(
    bench: OtaBench,
    calls: Mapping[str, MeasurementCall[OtaBench, Any]],
    directory: Path,
) -> Today:
    """OtaBench's `calls` on `bench`, simulated and read as a spec's runner
    plans, simulates and reads them (`preparation.local`)."""
    catalog = Catalog.for_bench(use(bench, *calls.values()))
    plan, results = local(catalog, directory)
    catalog.bind(("bench", 0), plan, results)
    found = {invocation.id: invocation for invocation in plan.invocations}
    return Today(
        figures={name: call.read(bench) for name, call in calls.items()},
        sessions={
            name: list(found[f"bench/{index}"].sessions)
            for index, name in enumerate(calls)
        },
        results=results,
        requests=directory / "requests_0",
    )


def _responses(
    pdk: pdk_lib.Pdk,
    kind: str,
    requests: Iterable[protocol_pb2.Request],
    fixtures: Mapping[str, protocol_pb2.Fixture],
) -> dict[str, protocol_pb2.Response]:
    """The responses of type `kind`'s program to `requests`, on the fixtures
    of `fixtures` that they name, by their ids, each checked to have no
    error."""
    given = list(requests)
    responses = run(
        program(_PROGRAMS[kind]),
        protocol_pb2.Requests(
            pdk=pdk.descriptor,
            requests=given,
            fixtures={r.fixture: fixtures[r.fixture] for r in given},
        ),
    )
    found = {response.id: response for response in responses.responses}
    for response in found.values():
        if response.WhichOneof("outcome") == "error":
            raise AssertionError(f"{kind} {response.id}: {response.error}")
    return found


class _Ota(unittest.TestCase):
    """The types against OtaBench on one PDK, whose name a subclass gives."""

    PDK: ClassVar[str]
    pdk: ClassVar[pdk_lib.Pdk]
    directory: ClassVar[tempfile.TemporaryDirectory[str]]
    # By condition, its index among `conditions`.
    conditions: ClassVar[list[Condition]]
    # By "<condition's index>/<name>".
    fixtures: ClassVar[dict[str, protocol_pb2.Fixture]]
    today: ClassVar[list[Today]]
    instances: ClassVar[dict[tuple[int, str], Instance]]
    planned: ClassVar[dict[tuple[int, str], protocol_pb2.Planned]]
    extracted: ClassVar[dict[tuple[int, str], Message]]
    # The loop's figures from the type's own request.
    own_loop: ClassVar[dict[int, OpenLoopResponseResult]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_lib.load(cls.PDK)
        cls.directory = tempfile.TemporaryDirectory(prefix="ota-types-")
        parameters = ota_parameters.parameters(cls.PDK)
        dut = ota(parameters, cls.pdk)
        bias = value_in(parameters.bias_current, "A")
        resolved = [
            *nominal.resolve(cls.pdk),
            *(corners("ss") * temperatures(125) * supplies(0.9)).resolve(cls.pdk),
            *(
                corners("ff")
                * temperatures(-40)
                * supplies(1.1)
                * passive_corners("hl")
            ).resolve(cls.pdk),
        ]
        (sample,) = monte_carlo(1).resolve(cls.pdk)
        cls.conditions = [*resolved, sample]
        cls.today, cls.instances, cls.fixtures = [], {}, {}
        for index, condition in enumerate(cls.conditions):
            bench = OtaBench(dut, condition, bias, condition.vdd / 2, _LOAD_F)
            follower = f"{index}/follower"
            cls.fixtures[follower] = fixture_proto(bench.follower_testbench())
            offset = AmplifierOffsetParameters(
                inp=Net(name="inp"), held=Net(name="out")
            )
            point = OperatingPointParameters(
                voltages=[Net(name="inp"), Net(name="out")],
                currents=[Source(name="VDD")],
            )
            instances = {
                "offset": Instance("amplifier_offset", offset, follower, condition),
                "operating_point": Instance(
                    "operating_point", point, follower, condition
                ),
            }
            calls: dict[str, MeasurementCall[OtaBench, Any]] = {
                "offset": OtaBench.offset.call(),
                "supply_current": OtaBench.supply_current.call(),
            }
            if not condition.sample:
                nominal_condition = replace(
                    condition, corner="tt", temperature_c=27.0, supply_scale=1.0
                )
                at_nominal = OtaBench(
                    dut, nominal_condition, bias, nominal_condition.vdd / 2, _LOAD_F
                )
                nominal_follower, loop, open_loop = (
                    f"{index}/{name}" for name in ("nominal", "loop", "open")
                )
                cls.fixtures |= {
                    nominal_follower: fixture_proto(at_nominal.follower_testbench()),
                    loop: fixture_proto(bench.loop_testbench()),
                    open_loop: fixture_proto(
                        bench.open_loop_testbench(bench.common_mode)
                    ),
                }
                instances |= {
                    "offset_nominal": Instance(
                        "amplifier_offset", offset, nominal_follower, nominal_condition
                    ),
                    "operating_point_nominal": Instance(
                        "operating_point", point, nominal_follower, nominal_condition
                    ),
                    "dc_gain": Instance(
                        "open_loop_response",
                        _response(closed=False),
                        follower,
                        condition,
                    ),
                    "loop": Instance(
                        "open_loop_response",
                        _response(closed=True),
                        loop,
                        condition,
                    ),
                    "transfer_curve": Instance(
                        "amplifier_swing",
                        AmplifierSwingParameters(
                            source=Source(name="VIN"),
                            output=Net(name="out"),
                            span=_q(_SPAN_V, "V"),
                            step=_q(_STEP_V, "V"),
                        ),
                        open_loop,
                        condition,
                    ),
                }
                calls |= {
                    "systematic_drift": bench.systematic_drift(
                        nominal_common_mode=nominal_condition.vdd / 2
                    ),
                    "dc_gain": OtaBench.dc_gain.call(),
                    "loop": OtaBench.loop.call(),
                    "transfer_curve": bench.transfer_curve(span=_SPAN_V, step=_STEP_V),
                }
            directory = Path(cls.directory.name) / str(index)
            directory.mkdir()
            cls.today.append(_today(bench, calls, directory))
            cls.instances |= {(index, n): i for n, i in instances.items()}
        cls._plan()
        cls._extract()
        cls._own_loop()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.directory.cleanup()

    @staticmethod
    def _id(key: tuple[int, str]) -> str:
        return f"{key[0]}/{key[1]}"

    @classmethod
    def _by_type(cls) -> dict[str, list[tuple[int, str]]]:
        found: dict[str, list[tuple[int, str]]] = {}
        for key, instance in cls.instances.items():
            found.setdefault(instance.type, []).append(key)
        return found

    @classmethod
    def _plan(cls) -> None:
        """Every instance's plan, each type's in one run of its program."""
        cls.planned = {}
        for kind, keys in cls._by_type().items():
            responses = _responses(
                cls.pdk,
                kind,
                (
                    protocol_pb2.Request(
                        id=cls._id(key),
                        parameters=pack(cls.instances[key].parameters),
                        fixture=cls.instances[key].fixture,
                        plan=protocol_pb2.Plan(
                            condition=condition_proto(cls.instances[key].condition)
                        ),
                    )
                    for key in keys
                ),
                cls.fixtures,
            )
            for key in keys:
                cls.planned[key] = responses[cls._id(key)].planned

    # Of each instance, the measurement of OtaBench's, and its session,
    # that simulates what it plans.
    _SAME: ClassVar[dict[str, tuple[str, int]]] = {
        "offset": ("offset", 0),
        "operating_point": ("supply_current", 0),
        "offset_nominal": ("systematic_drift", 1),
        "operating_point_nominal": ("systematic_drift", 1),
        "dc_gain": ("dc_gain", 0),
        "loop": ("loop", 0),
        "transfer_curve": ("transfer_curve", 0),
    }

    def _todays_session(self, key: tuple[int, str]) -> PreparedSession:
        measurement, position = self._SAME[key[1]]
        return self.today[key[0]].sessions[measurement][position]

    @classmethod
    def _results(cls, key: tuple[int, str]) -> list[protocol_pb2.SimulationResult]:
        """The results of OtaBench's simulation of what `key` plans: of the
        loop, its AC analysis's alone."""
        measurement, position = cls._SAME[key[1]]
        today = cls.today[key[0]]
        session = today.sessions[measurement][position]
        found = simulation_result(
            session, today.results.read(session.digest, session.mismatch_models)
        )
        if key[1] == "loop":
            del found.analyses[0]
        return [found]

    @classmethod
    def _extract(cls) -> None:
        """Every instance's result, from OtaBench's results, each type's in
        one run of its program."""
        cls.extracted = {}
        for kind, keys in cls._by_type().items():
            responses = _responses(
                cls.pdk,
                kind,
                (
                    protocol_pb2.Request(
                        id=cls._id(key),
                        parameters=pack(cls.instances[key].parameters),
                        fixture=cls.instances[key].fixture,
                        extract=protocol_pb2.Extract(results=cls._results(key)),
                    )
                    for key in keys
                ),
                cls.fixtures,
            )
            for key in keys:
                instance = cls.instances[key]
                result_type = {
                    "amplifier_offset": AmplifierOffsetResult,
                    "operating_point": OperatingPointResult,
                    "open_loop_response": OpenLoopResponseResult,
                    "amplifier_swing": TransferCurve,
                }[instance.type]
                cls.extracted[key] = unpack(responses[cls._id(key)].result, result_type)

    @classmethod
    def _own_loop(cls) -> None:
        """The loop's figures from the type's own request, simulated as a
        solver action simulates it."""
        ngspice, environment = _ngspice()
        cls.own_loop = {}
        requests = []
        for (index, name), planned in cls.planned.items():
            if name != "loop":
                continue
            (simulation,) = planned.simulations
            result = kernel.execute(
                simulation.request,
                pdk_lib.models_root(cls.pdk),
                ngspice,
                environment,
                timeout=300,
            )
            requests.append(
                protocol_pb2.Request(
                    id=str(index),
                    parameters=pack(cls.instances[(index, name)].parameters),
                    fixture=cls.instances[(index, name)].fixture,
                    extract=protocol_pb2.Extract(
                        results=[simulation_result(simulation.session, result)]
                    ),
                )
            )
        for found in _responses(
            cls.pdk, "open_loop_response", requests, cls.fixtures
        ).values():
            cls.own_loop[int(found.id)] = unpack(found.result, OpenLoopResponseResult)

    def test_requests_are_todays(self) -> None:
        """Each type's request is the one that OtaBench's preparation made,
        to the byte, and its session as its planning recorded it, but the
        loop's."""
        # Seven instances at each of three conditions, an offset and an
        # operating point at the sample.
        self.assertEqual(len(self.planned), 7 * 3 + 2)
        for key, planned in self.planned.items():
            if key[1] == "loop":
                continue
            with self.subTest(condition=self.conditions[key[0]].describe(), of=key[1]):
                (simulation,) = planned.simulations
                session = self._todays_session(key)
                written = self.today[key[0]].requests / f"{session.digest}.binpb"
                self.assertEqual(_bits(simulation.request), written.read_bytes())
                self.assertEqual(simulation.session, session)
                self.assertFalse(planned.HasField("state"))

    def test_loop_plans_its_analysis_alone(self) -> None:
        """The loop's request runs the AC analysis of OtaBench's, without
        the operating point before it, which no reader read."""
        self.assertEqual(sum(key[1] == "loop" for key in self.planned), 3)
        for key, planned in self.planned.items():
            if key[1] != "loop":
                continue
            with self.subTest(condition=self.conditions[key[0]].describe()):
                (simulation,) = planned.simulations
                session = self._todays_session(key)
                self.assertEqual(
                    list(session.commands[1:]), simulation.session.commands
                )
                self.assertTrue(session.commands[0].endswith("\nop"))
                self.assertNotEqual(simulation.session.digest, session.digest)

    def _figure(self, key: tuple[int, str]) -> object:
        return self.today[key[0]].figures[key[1]]

    def _quantity(self, key: tuple[int, str]) -> Quantity:
        figure = self._figure(key)
        assert isinstance(figure, Quantity)
        return figure

    def _extracted(self, key: tuple[int, str], kind: type[M]) -> M:
        found = self.extracted[key]
        assert isinstance(found, kind)
        return found

    def test_figures_are_todays(self) -> None:
        """Each type's figures, from OtaBench's results, are its readers', to
        the bit."""
        self.assertEqual(len(self.extracted), len(self.planned))
        for index, condition in enumerate(self.conditions):
            with self.subTest(condition=condition.describe()):
                offset = self._extracted((index, "offset"), AmplifierOffsetResult)
                self.assertEqual(
                    _bits(offset.offset), _bits(self._quantity((index, "offset")))
                )
                point = self._extracted(
                    (index, "operating_point"), OperatingPointResult
                )
                self.assertEqual(
                    _bits(point.currents["VDD"]),
                    _bits(self._quantity((index, "supply_current"))),
                )
                self.assertEqual(
                    point.voltages["inp"].value - point.voltages["out"].value,
                    offset.offset.value,
                )
                if condition.sample:
                    continue
                self._check_drift(index, condition)
                gain = self._extracted((index, "dc_gain"), OpenLoopResponseResult)
                self.assertEqual(
                    _bits(gain.dc_gain), _bits(self._quantity((index, "dc_gain")))
                )
                loop = self._extracted((index, "loop"), OpenLoopResponseResult)
                self._check_loop(loop, self._figure((index, "loop")))
                curve = self._extracted((index, "transfer_curve"), TransferCurve)
                today = self._figure((index, "transfer_curve"))
                assert isinstance(today, TransferCurve)
                self.assertEqual(_bits(curve), _bits(today))

    def _check_drift(self, index: int, condition: Condition) -> None:
        """The drift, as a bench's expression gives it of two offsets or of
        two operating points' voltages, is the bench's."""
        today = _bits(self._quantity((index, "systematic_drift")))
        at = self._extracted((index, "offset"), AmplifierOffsetResult)
        there = self._extracted((index, "offset_nominal"), AmplifierOffsetResult)
        drift = at.offset.value - condition.supply_scale * there.offset.value
        self.assertEqual(_bits(_q(drift, "V")), today)
        point = self._extracted((index, "operating_point"), OperatingPointResult)
        nominal_point = self._extracted(
            (index, "operating_point_nominal"), OperatingPointResult
        )
        drift = (point.voltages["inp"].value - point.voltages["out"].value) - (
            condition.supply_scale
            * (
                nominal_point.voltages["inp"].value
                - nominal_point.voltages["out"].value
            )
        )
        self.assertEqual(_bits(_q(drift, "V")), today)

    def _check_loop(self, found: OpenLoopResponseResult, today: object) -> None:
        assert isinstance(today, Loop)
        self.assertEqual(
            _bits(found.unity_gain_frequency), _bits(today.unity_gain_frequency)
        )
        self.assertEqual(_bits(found.phase_margin), _bits(today.phase_margin))

    def test_loop_figures_from_its_own_request(self) -> None:
        """The loop's figures from the type's own request, its AC analysis
        alone, are those of OtaBench's, to the bit."""
        self.assertEqual(len(self.own_loop), 3)
        for index, found in self.own_loop.items():
            with self.subTest(condition=self.conditions[index].describe()):
                self._check_loop(found, self._figure((index, "loop")))


class Gf180mcuDTest(_Ota):
    PDK = "gf180mcuD"


class Sky130ATest(_Ota):
    PDK = "sky130A"


# The PDKs' classes run its tests; it runs none of its own.
del _Ota


if __name__ == "__main__":
    sharded_unittest.main()
