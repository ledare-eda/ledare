"""The runner's pools of the OTA's spec checks, held to the Python checks'.

Of each check of the OTA, ota_fast and ota_low_offset, on both PDKs, before
layout and after it, the runner's pool (`<check>_runner_simulations`) and
the Python check's (`<check>_simulations`):

- what every session of each of the runner's calls gives its type, its
  seed's analyses' plots and what it read back of each finger's stress, is
  the Python check's of the same id, to the byte, the low-offset OTA's
  offset and nominal offset its systematic drift's, and the loop's the
  Python's without its operating point's plot; and the
  sessions that the runner's pool simulated itself, apart from those whose
  results it takes from the Python's by their digests, are the loop's
  alone;
- every call's extracted figure is the Python bench's reader's of the same
  id, to the bit, read from the Python check's own plan and results through
  its spec's catalog, which this test makes from what the runner's block
  step wrote (ledare/spec/dut), and which holds the Python plan's identity,
  so that it is the catalog that the Python check read with; the drift is
  the runner's offset less the condition's supply scale times its nominal
  offset, as the spec of data computes it.

The comparisons are held to fail where a figure differs, a result is
missing, or two samples are swapped.
"""

from __future__ import annotations

import argparse
import copy
import sys
import unittest
from collections.abc import Callable, Mapping
from pathlib import Path
from typing import Any, ClassVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from blocks.ota.ota_low_offset_spec import OtaLowOffsetSpec
from blocks.ota.ota_pb2 import (
    Loop,
    OtaLowOffsetRequirements,
    OtaParameters,
    OtaRequirements,
    TransferCurve,
)
from blocks.ota.ota_spec import OtaSpec
from ledare.pdk.pdk import Pdk
from ledare.quantity.quantity import Quantity
from ledare.sim.mismatch import Estimated
from ledare.sim.readback import tags
from ledare.sim.session_pb2 import SessionResult
from ledare.sim.stress import Coefficients
from ledare.spec.dut.dut_pb2 import BlockUnderTest
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.amplifier_offset_pb2 import AmplifierOffsetResult
from ledare.spec.measurements.open_loop_response_pb2 import OpenLoopResponseResult
from ledare.spec.measurements.operating_point_pb2 import OperatingPointResult
from ledare.spec.measurements.protocol import fixture_of, simulation_result, unpack
from ledare.spec.preparation import Catalog, Results
from ledare.spec.preparation_pb2 import Preparation, PreparedSession
from ledare.spec.spec import Samples, Spec

# The measure that reads the loop, whose requests differ.
_LOOP = "loop"

# Of a Python entry that two of the bench's instances stand in for, the
# measures of those instances, one a simulation, in its simulations' order.
_STANDS_IN = {"systematic_drift": ("offset", "nominal_offset")}

# The check whose results the comparisons' own tests mutate.
_MUTATED = "ota_low_offset_gf180mcuD_postlayout"

# Each block's spec and its messages.
_SPECS: dict[str, tuple[type[Spec[Any, Any]], type[Message]]] = {
    "ota": (OtaSpec, OtaRequirements),
    "ota_fast": (OtaSpec, OtaRequirements),
    "ota_low_offset": (OtaLowOffsetSpec, OtaLowOffsetRequirements),
}


def _full_name(kind: type[Message]) -> str:
    descriptor = kind.DESCRIPTOR
    assert descriptor is not None
    return descriptor.full_name


# Each result's message, by its full name.
_RESULTS: dict[str, type[Message]] = {
    _full_name(kind): kind
    for kind in (
        AmplifierOffsetResult,
        OperatingPointResult,
        OpenLoopResponseResult,
        TransferCurve,
    )
}

_CHECKS: list[str] = []


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(f"_main/blocks/ota/{path}") if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


def _bytes(message: Message) -> bytes:
    return message.SerializeToString(deterministic=True)


def _last_plan(pool: str) -> Preparation:
    """A pool's last merged plan, of its last round."""
    rounds = sorted(
        int(path.name.removeprefix("stage_").removesuffix(".binpb"))
        for path in _runfile(pool).iterdir()
        if path.name.startswith("stage_")
        and not path.name.endswith("_plan.binpb")
        and path.suffix == ".binpb"
    )
    return Preparation.FromString(
        _runfile(f"{pool}/stage_{rounds[-1]}.binpb").read_bytes()
    )


def _directories(pool: str, kind: str) -> list[Path]:
    """A pool's own directories of results of `kind`, `results` or
    `mismatch_results`, in their stages' order."""
    return sorted(
        (
            path
            for path in _runfile(pool).iterdir()
            if path.is_dir()
            and path.name.startswith(f"{kind}_")
            and path.name.removeprefix(f"{kind}_").isdigit()
        ),
        key=lambda path: int(path.name.removeprefix(f"{kind}_")),
    )


class Pool:
    """A pool's last plan, its sessions by its calls' ids, its tests named
    without `test_`, and its results."""

    def __init__(self, plan: Preparation, results: Results) -> None:
        self.plan = plan
        self.results = results
        self.sessions = {
            invocation.id.removeprefix("test_"): list(invocation.sessions)
            for invocation in plan.invocations
        }

    def result(self, session: PreparedSession) -> SessionResult:
        return self.results.read(session.digest, session.mismatch_models)


def python_pool(check: str) -> Pool:
    pool = f"{check}_simulations"
    plan = _last_plan(pool)
    return Pool(
        plan,
        Results(
            _directories(pool, "results"),
            _directories(pool, "mismatch_results"),
            plan.combined,
        ),
    )


def runner_pool(check: str) -> Pool:
    """The runner's pool, its results the Python pool's that it took and
    its own."""
    pool = f"{check}_runner_simulations"
    plan = _last_plan(pool)
    python = f"{check}_simulations"
    return Pool(
        plan,
        Results(
            _directories(python, "results") + _directories(pool, "results"),
            _directories(python, "mismatch_results")
            + _directories(pool, "mismatch_results"),
            plan.combined,
        ),
    )


def own_sessions(check: str) -> set[str]:
    """The digests of the sessions that the runner's pool simulated itself."""
    pool = f"{check}_runner_simulations"
    return {
        path.name.removesuffix(".binpb")
        for kind in ("results", "mismatch_results")
        for directory in _directories(pool, kind)
        for path in directory.iterdir()
    }


def _python_of(id: str) -> tuple[str, int]:
    """The Python entry of the runner's call `id` and its simulation's
    position there: its own, or the entry that `_STANDS_IN` names."""
    test, index, measure, sample = id.split("/")
    for entry, measures in _STANDS_IN.items():
        if measure in measures and measure != measures[0]:
            return f"{test}/{index}/{entry}/{sample}", measures.index(measure)
    return id, -1


def seeded(
    session: PreparedSession, result: SessionResult
) -> tuple[protocol_pb2.SimulationResult, dict[str, bytes]]:
    """What a call's session gives its type of `result`, its session's,
    which a Monte Carlo sample's shares with its chunk's other seeds: its
    seed's analyses' plots, as `simulation_result` takes them, and what its
    seed read back of each finger's stress."""
    read_back = {
        f"stress_{tag}.show" for tag in tags(session.seed, session.mismatch_models)
    }
    return simulation_result(session, result), {
        wave.name: wave.raw for wave in result.waveforms if wave.name in read_back
    }


def result_differences(python: Pool, runner: Pool) -> list[str]:
    """Where what a session of the runner's calls gives its type isn't
    what the Python check's of the same id gives, its seed's plots and
    read-back: missing, or another; of the loop, the Python's without its
    operating point's plot."""
    problems: list[str] = []
    for id, sessions in sorted(runner.sessions.items()):
        of, position = _python_of(id)
        theirs = python.sessions.get(of)
        if theirs is None:
            problems.append(f"{id} is no Python entry's")
            continue
        if position >= 0:
            theirs = [theirs[position]]
        if len(theirs) != len(sessions):
            problems.append(
                f"{id} has {len(sessions)} sessions, the Python {len(theirs)}"
            )
            continue
        for at, (own, other) in enumerate(zip(sessions, theirs)):
            try:
                found = seeded(own, runner.result(own))
                expected = seeded(other, python.result(other))
            except ValueError as error:
                problems.append(f"{id}'s session {at}: {error}")
                continue
            if id.split("/")[2] == _LOOP:
                if not expected[0].analyses[0].command.endswith("\nop"):
                    problems.append(
                        f"{id}'s Python session runs no operating point first"
                    )
                    continue
                del expected[0].analyses[0]
            if (_bytes(found[0]), found[1]) != (_bytes(expected[0]), expected[1]):
                problems.append(f"{id}'s session {at}'s result differs")
    return problems


def catalog_of(check: str, python: Pool) -> Catalog:
    """The Python check's catalog, its spec made from what the runner's
    block step wrote, held to the Python plan's identity."""
    block = BlockUnderTest.FromString(
        _runfile(f"{check}_runner_plan/block_under_test.binpb").read_bytes()
    )
    spec_class, requirements_type = _SPECS[
        check.split("_gf180mcuD")[0].split("_sky130A")[0]
    ]
    spec = spec_class(
        fixture_of(block.dut).testbench,
        Pdk(block.pdk),
        OtaParameters.FromString(block.parameters),
        None,
        requirements=requirements_type.FromString(block.requirements),
    )
    catalog = Catalog(
        spec,
        estimated=tuple(
            Estimated(
                e.name,
                e.cell,
                e.parameter,
                e.parallel,
                e.scale if e.HasField("scale") else None,
            )
            for e in block.estimated
        ),
        cells={
            c.cell: Coefficients(c.kvth0, c.ku0, c.wkvth0, c.wku0, c.reference)
            for c in block.cells
        },
    )
    catalog.validate(python.plan, complete=True)
    return catalog


def python_figures(catalog: Catalog, python: Pool) -> dict[str, object]:
    """Every figure that the Python check's readers give, by the id of the
    runner's call that measures it, and of the drift, by its own; with
    each case's supply scale, by the drift's id."""
    figures: dict[str, object] = {}
    for case, measured in catalog.measured.items():
        test, index = case[0].removeprefix("test_"), case[1]
        found = catalog.read(case, python.plan, python.results)
        try:
            for key, (population, _) in measured.items():
                value = found[key]
                if population:
                    assert isinstance(value, Samples)
                    for sample, figure in enumerate(value):
                        figures[f"{test}/{index}/{key}/{sample}"] = figure
                else:
                    figures[f"{test}/{index}/{key}/0"] = value
        finally:
            catalog.release(case)
    return figures


def supply_scales(catalog: Catalog) -> dict[str, float]:
    """Each case's supply scale, by its test and index."""
    return {
        f"{entry.case[0].removeprefix('test_')}/{entry.case[1]}": entry.bench.condition.supply_scale
        for entry in catalog.entries
    }


def runner_figures(check: str) -> dict[str, protocol_pb2.Response]:
    """Each call's extraction, by its id."""
    extracted = protocol_pb2.Responses.FromString(
        _runfile(f"{check}_runner_simulations/extracted.binpb").read_bytes()
    )
    return {response.id: response for response in extracted.responses}


def _result(response: protocol_pb2.Response) -> Message:
    if response.WhichOneof("outcome") != "result":
        raise ValueError(f"{response.id}: {response.error}")
    return unpack(response.result, _RESULTS[response.result.type_name])


# Each measure's figure, as its Python reader gives it, of its type's
# result, by the measure's name.
_FIGURES: dict[str, Callable[[Message], Message]] = {
    "offset": lambda r: getattr(r, "offset"),
    "offsets": lambda r: getattr(r, "offset"),
    "supply_current": lambda r: getattr(r, "currents")["VDD"],
    "dc_gain": lambda r: getattr(r, "dc_gain"),
    "loop": lambda r: Loop(
        unity_gain_frequency=getattr(r, "unity_gain_frequency"),
        phase_margin=getattr(r, "phase_margin"),
    ),
    "curve": lambda r: r,
}


def figure_differences(
    python: Mapping[str, object],
    runner: Mapping[str, protocol_pb2.Response],
    scales: Mapping[str, float],
) -> list[str]:
    """Where a figure of the runner's calls isn't the Python reader's of the
    same id, to the bit: missing, refused, or another; and the runner's
    calls whose figures no Python reader gives."""
    problems: list[str] = []
    used: set[str] = set()
    for id, expected in sorted(python.items()):
        test, index, measure, sample = id.split("/")
        try:
            if measure in _STANDS_IN:
                offset, nominal = (
                    f"{test}/{index}/{instead}/{sample}"
                    for instead in _STANDS_IN[measure]
                )
                used.update((offset, nominal))
                if offset not in runner or nominal not in runner:
                    problems.append(f"{id}: the runner has no {offset} or {nominal}")
                    continue
                a = getattr(_result(runner[offset]), "offset")
                b = getattr(_result(runner[nominal]), "offset")
                scale = scales[f"{test}/{index}"]
                found: Message = Quantity(value=a.value - scale * b.value, unit="V")
            else:
                used.add(id)
                if id not in runner:
                    problems.append(f"{id} is missing")
                    continue
                found = _FIGURES[measure](_result(runner[id]))
        except ValueError as error:
            problems.append(str(error))
            continue
        assert isinstance(expected, Message)
        if _bytes(found) != _bytes(expected):
            problems.append(f"{id}'s figure differs")
    for id in sorted(set(runner) - used):
        problems.append(f"{id} is no Python reader's figure")
    return problems


class RunnerResultsTest(unittest.TestCase):
    def test_the_runners_pools_are_the_python_checks(self) -> None:
        self.assertEqual(len(_CHECKS), 12)
        for check in _CHECKS:
            with self.subTest(check=check):
                python, runner = python_pool(check), runner_pool(check)
                self.assertEqual(result_differences(python, runner), [])
                loops = {
                    session.digest
                    for id, sessions in runner.sessions.items()
                    if id.split("/")[2] == _LOOP
                    for session in sessions
                }
                self.assertEqual(len(loops), 15)
                self.assertEqual(own_sessions(check), loops)
                catalog = catalog_of(check, python)
                figures = python_figures(catalog, python)
                extracted = runner_figures(check)
                self.assertEqual(
                    figure_differences(figures, extracted, supply_scales(catalog)), []
                )
                print(
                    f"{check}: {len(runner.sessions)} calls, {len(figures)} figures, "
                    f"{len(loops)} sessions simulated by the runner's pool"
                )


class ComparisonsTest(unittest.TestCase):
    """That the comparisons fail where the runner's pool isn't the Python
    check's, on `_MUTATED`."""

    python: ClassVar[Pool]
    runner: ClassVar[Pool]
    figures: ClassVar[dict[str, object]]
    extracted: ClassVar[dict[str, protocol_pb2.Response]]
    scales: ClassVar[dict[str, float]]

    @classmethod
    def setUpClass(cls) -> None:
        cls.python, cls.runner = python_pool(_MUTATED), runner_pool(_MUTATED)
        catalog = catalog_of(_MUTATED, cls.python)
        cls.figures = python_figures(catalog, cls.python)
        cls.extracted = runner_figures(_MUTATED)
        cls.scales = supply_scales(catalog)

    def test_they_agree(self) -> None:
        self.assertEqual(result_differences(self.python, self.runner), [])
        self.assertEqual(
            figure_differences(self.figures, self.extracted, self.scales), []
        )

    def _extracted(self) -> dict[str, protocol_pb2.Response]:
        return {id: copy.deepcopy(found) for id, found in self.extracted.items()}

    def test_a_changed_figure_fails(self) -> None:
        for id in ("offset/0/offsets/3", "operating_point/4/nominal_offset/0"):
            with self.subTest(id=id):
                extracted = self._extracted()
                result = AmplifierOffsetResult.FromString(extracted[id].result.payload)
                result.offset.value = result.offset.value * (1 + 2**-52)
                extracted[id].result.payload = _bytes(result)
                expected = (
                    [f"{id}'s figure differs"]
                    if "nominal" not in id
                    else ["operating_point/4/systematic_drift/0's figure differs"]
                )
                self.assertEqual(
                    figure_differences(self.figures, extracted, self.scales), expected
                )

    def test_a_missing_figure_fails(self) -> None:
        extracted = self._extracted()
        del extracted["frequency_response/2/loop/0"]
        self.assertEqual(
            figure_differences(self.figures, extracted, self.scales),
            ["frequency_response/2/loop/0 is missing"],
        )
        extracted = self._extracted()
        extracted["gradient/0/offsets/5"].error = "refused"
        self.assertEqual(
            figure_differences(self.figures, extracted, self.scales),
            ["gradient/0/offsets/5: refused"],
        )

    def test_swapped_samples_fail(self) -> None:
        for test, one, other in (("gradient", 3, 4), ("offset", 10, 11)):
            with self.subTest(test=test):
                extracted = self._extracted()
                a, b = f"{test}/0/offsets/{one}", f"{test}/0/offsets/{other}"
                extracted[a].result.payload, extracted[b].result.payload = (
                    extracted[b].result.payload,
                    extracted[a].result.payload,
                )
                self.assertEqual(
                    figure_differences(self.figures, extracted, self.scales),
                    [f"{a}'s figure differs", f"{b}'s figure differs"],
                )

    def test_a_missing_or_swapped_result_fails(self) -> None:
        id = "frequency_response/6/dc_gain/0"
        runner = copy.copy(self.runner)
        runner.sessions = dict(self.runner.sessions)
        (session,) = runner.sessions[id]
        missing = PreparedSession()
        missing.CopyFrom(session)
        missing.digest = "0" * 64
        runner.sessions[id] = [missing]
        self.assertEqual(
            result_differences(self.python, runner),
            [f"{id}'s session 0: missing simulation result {'0' * 64}"],
        )
        runner.sessions = dict(self.runner.sessions)
        a, b = "offset/0/offsets/10", "offset/0/offsets/11"
        runner.sessions[a], runner.sessions[b] = runner.sessions[b], runner.sessions[a]
        self.assertEqual(
            result_differences(self.python, runner),
            [f"{a}'s session 0's result differs", f"{b}'s session 0's result differs"],
        )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="append", default=[])
    arguments, rest = parser.parse_known_args(argv[1:])
    _CHECKS.extend(arguments.check)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
