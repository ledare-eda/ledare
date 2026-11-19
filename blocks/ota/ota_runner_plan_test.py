"""The runner's plans of the OTA's spec checks, held to the Python checks'.

Each check of the OTA, ota_fast and ota_low_offset, on both PDKs, before
layout and after it, is planned twice: by its Python spec, whose pool's
first round writes its plan and its requests (`<check>_simulations`'
`first_plan`), and by the runner from ota.bench and the spec as data,
whose types' programs answer its calls (`<check>_runner_plan`). Each of the
runner's calls is the Python check's entry of the same id,
`<test>/<index>/<measure>/<sample>`, its test named without `test_`: once
each, every sample and gradients' case of a population in its place, and
each of its simulations, in their order, the Python's, its request to the
byte, its session and what it records of its netlist's stress as the
Python's plan records them. Two entries stand otherwise:

- the low-offset OTA's systematic drift, of two simulations, at the
  condition and at the nominal one, which the bench of data measures as two
  instances: its first is the offset's at the condition, and its second the
  nominal offset's (`_STANDS_IN`);
- the loop, whose type plans its AC analysis without the operating point
  before it (decisions/specs.md, "`MeasurementType` is an interface: ..."):
  the Python's request without that analysis, its lines of the deck and its
  output, its later outputs numbered down (`without_operating_point`), is
  the runner's, with every other field of the request, its session and its
  stress the Python's.

The comparator is held to fail where the runner's plan drops a call,
repeats one, swaps two samples or cases, or plans another loop. It reads
the plans alone, and simulates nothing.
"""

from __future__ import annotations

import argparse
import copy
import hashlib
import re
import sys
import unittest
from dataclasses import dataclass
from pathlib import Path
from typing import ClassVar

from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.sim.session_pb2 import SessionRequest
from ledare.spec.measurements import protocol_pb2
from ledare.spec.preparation_pb2 import (
    Preparation,
    PreparedSession,
    StressedSession,
)

# The types that the OTA's bench instantiates, whose calls the runner
# writes, by their names.
_TYPES = (
    "amplifier_offset",
    "amplifier_swing",
    "open_loop_response",
    "operating_point",
)

# The measure that reads the loop, whose requests differ.
_LOOP = "loop"

# Of a Python entry that two of the bench's instances stand in for, the
# measures of those instances, one a simulation, in its simulations' order.
_STANDS_IN = {"systematic_drift": ("offset", "nominal_offset")}

# The check whose plans the comparator's own tests mutate: one of Monte
# Carlo samples, gradients' cases, the drift and stressed sessions.
_MUTATED = "ota_low_offset_gf180mcuD_postlayout"

_CHECKS: list[str] = []


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    found = files.Rlocation(f"_main/blocks/ota/{path}") if files is not None else None
    if found is None or not Path(found).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(found)


@dataclass
class Simulation:
    """A simulation as a plan records it: its session, its request, and
    what its netlist has of the stress, where it has any."""

    session: PreparedSession
    request: SessionRequest
    stressed: StressedSession | None


# A plan's calls, each its id and its simulations in their order, in the
# order of their files.
Calls = list[tuple[str, list[Simulation]]]


def _bytes(message: Message) -> bytes:
    """`message`'s bytes, deterministic, as the plans write them."""
    return message.SerializeToString(deterministic=True)


def _digest(request: SessionRequest) -> str:
    """A request's digest, as the kernel takes it (`kernel.digest`)."""
    return hashlib.sha256(_bytes(request)).hexdigest()


def python_calls(check: str) -> Calls:
    """The Python check's first round, each entry by its id, its test named
    without `test_`, and its sessions, each with its request and its
    stress."""
    directory = Path(f"{check}_simulations")
    plan = Preparation.FromString(
        _runfile(str(directory / "stage_0_plan.binpb")).read_bytes()
    )
    requests = _runfile(str(directory / "stage_0_plan_requests"))
    calls: Calls = []
    for invocation in plan.invocations:
        stressed = {
            (found.digest, found.mismatch_models): found
            for found in invocation.stressed
        }
        simulations = [
            Simulation(
                session,
                SessionRequest.FromString(
                    (requests / f"{session.digest}.binpb").read_bytes()
                ),
                stressed.get((session.digest, session.mismatch_models)),
            )
            for session in invocation.sessions
        ]
        calls.append((invocation.id.removeprefix("test_"), simulations))
    return calls


def runner_calls(check: str) -> tuple[Calls, list[str]]:
    """The runner's plan, each call by its id and its simulations, in the
    order of its types' files, and every error that a type answered."""
    directory = Path(f"{check}_runner_plan")
    calls: Calls = []
    errors: list[str] = []
    for name in _TYPES:
        requests = protocol_pb2.Requests.FromString(
            _runfile(str(directory / f"{name}_requests.binpb")).read_bytes()
        )
        responses = protocol_pb2.Responses.FromString(
            _runfile(str(directory / f"{name}_responses.binpb")).read_bytes()
        )
        if [r.id for r in requests.requests] != [r.id for r in responses.responses]:
            errors.append(f"{name}'s responses aren't its requests'")
        for response in responses.responses:
            if response.WhichOneof("outcome") != "planned":
                errors.append(f"{name} {response.id}: {response.error}")
                continue
            calls.append(
                (
                    response.id,
                    [
                        Simulation(
                            simulation.session,
                            simulation.request,
                            simulation.stressed
                            if simulation.HasField("stressed")
                            else None,
                        )
                        for simulation in response.planned.simulations
                    ],
                )
            )
    return calls, errors


_OUTPUT = re.compile(r"@LEDARE_OUTPUT@/(\d+)_(\d+)\.raw")


def without_operating_point(simulation: Simulation) -> Simulation:
    """`simulation`, whose first analysis is an operating point, without
    it: its deck without that analysis's lines, `destroy all`, its command
    and the line that writes its output, its outputs without that output,
    each later one numbered one lower, its session without its command and
    its plot's prefix, and the request's digest, in the session and the
    stress, the new request's. Raises AssertionError where it has none."""
    session = simulation.session
    command = session.commands[0]
    if not command.endswith("\nop"):
        raise AssertionError(f"{session.digest}'s first analysis is no operating point")
    seed = session.seed
    block = f"destroy all\n{command}\nwrite @LEDARE_OUTPUT@/{seed}_0.raw all\n"
    deck = simulation.request.deck
    if deck.count(block) != 1:
        raise AssertionError(f"{session.digest}'s deck has its operating point once")

    def lower(found: re.Match[str]) -> str:
        index = int(found.group(2))
        if int(found.group(1)) != seed or index == 0:
            raise AssertionError(f"{session.digest} writes {found.group(0)} again")
        return f"@LEDARE_OUTPUT@/{seed}_{index - 1}.raw"

    request = SessionRequest()
    request.CopyFrom(simulation.request)
    request.deck = _OUTPUT.sub(lower, deck.replace(block, ""))
    del request.outputs[:]
    for output in simulation.request.outputs:
        if output.name == f"{seed}_0.raw":
            continue
        moved = request.outputs.add()
        moved.CopyFrom(output)
        found = re.fullmatch(rf"{seed}_(\d+)\.raw", output.name)
        if found is not None:
            moved.name = f"{seed}_{int(found.group(1)) - 1}.raw"
    digest = _digest(request)
    without = PreparedSession()
    without.CopyFrom(session)
    without.digest = digest
    del without.commands[0]
    del without.plot_prefixes[0]
    stressed = None
    if simulation.stressed is not None:
        stressed = StressedSession()
        stressed.CopyFrom(simulation.stressed)
        stressed.digest = digest
    return Simulation(without, request, stressed)


def _key(simulation: Simulation) -> tuple[bytes, bytes, bytes]:
    stressed = simulation.stressed
    return (
        _bytes(simulation.session),
        _bytes(simulation.request),
        b"" if stressed is None else _bytes(stressed),
    )


def expected_calls(python: Calls) -> tuple[Calls, list[str]]:
    """The runner's calls that `python`'s entries stand for: each its own,
    but the loop's without its operating point and the entries that the
    bench's instances stand in for (`_STANDS_IN`); and where the Python's
    own entries disagree with those."""
    calls: Calls = []
    standing: list[tuple[str, int, str, Simulation]] = []
    for id, simulations in python:
        test, index, measure, sample = id.split("/")
        if measure in _STANDS_IN:
            measures = _STANDS_IN[measure]
            if len(simulations) != len(measures):
                raise AssertionError(f"{id} has {len(simulations)} simulations")
            for position, (instead, simulation) in enumerate(
                zip(measures, simulations)
            ):
                standing.append(
                    (f"{test}/{index}/{instead}/{sample}", position, id, simulation)
                )
            continue
        if measure == _LOOP:
            simulations = [without_operating_point(s) for s in simulations]
        calls.append((id, simulations))
    problems: list[str] = []
    own = dict(calls)
    for id, position, of, simulation in standing:
        if id in own:
            # The bench's own instance measures it: the Python's entry of
            # that instance holds the same simulation.
            if [_key(found) for found in own[id]] != [_key(simulation)]:
                problems.append(f"{of}'s simulation {position} isn't {id}'s")
        else:
            calls.append((id, [simulation]))
            own[id] = [simulation]
    return calls, problems


def _which(found: Simulation, expected: Simulation) -> str:
    """What of a simulation differs from another's."""
    if found.request.deck != expected.request.deck:
        return "its request's deck"
    if _bytes(found.request) != _bytes(expected.request):
        return "its request"
    if _bytes(found.session) != _bytes(expected.session):
        return "its session"
    return "its stress"


def differences(python: Calls, runner: Calls) -> list[str]:
    """Where `runner`, the runner's calls, aren't those that `python`, the
    Python check's entries, stand for (`expected_calls`): a call missing,
    one more, one given twice, or one whose simulations differ in their
    number, their order or any byte of their requests, sessions and
    stress."""
    expected, problems = expected_calls(python)
    by_id: dict[str, list[Simulation]] = {}
    for id, simulations in runner:
        if id in by_id:
            problems.append(f"{id} is called twice")
        by_id[id] = simulations
    wanted = dict(expected)
    for id in sorted(set(wanted) - set(by_id)):
        problems.append(f"{id} is missing")
    for id in sorted(set(by_id) - set(wanted)):
        problems.append(f"{id} is no Python entry's")
    for id in sorted(set(wanted) & set(by_id)):
        found, standard = by_id[id], wanted[id]
        if len(found) != len(standard):
            problems.append(
                f"{id} plans {len(found)} simulations, the Python {len(standard)}"
            )
            continue
        for position, (one, other) in enumerate(zip(found, standard)):
            if _key(one) != _key(other):
                problems.append(
                    f"{id}'s simulation {position} differs in {_which(one, other)}"
                )
    return problems


class RunnerPlanTest(unittest.TestCase):
    def test_the_runner_plans_each_check_as_the_python_check_does(self) -> None:
        self.assertEqual(len(_CHECKS), 12)
        for check in _CHECKS:
            with self.subTest(check=check):
                python = python_calls(check)
                runner, errors = runner_calls(check)
                self.assertEqual(errors, [])
                self.assertEqual(differences(python, runner), [])
                # The frequency response's fifteen conditions each read the
                # loop.
                loops = sum(id.split("/")[2] == _LOOP for id, _ in runner)
                self.assertEqual(loops, 15)
                simulations = sum(len(s) for _, s in runner)
                print(f"{check}: {len(runner)} calls of {simulations} simulations")


def _find(calls: Calls, id: str) -> int:
    return next(i for i, (found, _) in enumerate(calls) if found == id)


def _with_load(simulation: Simulation, farads: str) -> Simulation:
    """`simulation` of a fixture whose load, CL, is `farads`, its digest the
    new request's in its session and its stress, as the runner would plan
    it."""
    request = SessionRequest()
    request.CopyFrom(simulation.request)
    lines = request.deck.split("\n")
    (index,) = [i for i, line in enumerate(lines) if line.startswith("CCL ")]
    lines[index] = " ".join([*lines[index].split(" ")[:-1], farads])
    request.deck = "\n".join(lines)
    digest = _digest(request)
    session = PreparedSession()
    session.CopyFrom(simulation.session)
    session.digest = digest
    stressed = None
    if simulation.stressed is not None:
        stressed = StressedSession()
        stressed.CopyFrom(simulation.stressed)
        stressed.digest = digest
    return Simulation(session, request, stressed)


class ComparatorTest(unittest.TestCase):
    """That the comparator fails where the runner's plan isn't the Python
    check's, on the plans of `_MUTATED`."""

    python: ClassVar[Calls]
    runner: ClassVar[Calls]

    @classmethod
    def setUpClass(cls) -> None:
        cls.python = python_calls(_MUTATED)
        cls.runner, errors = runner_calls(_MUTATED)
        assert not errors, errors

    def _runner(self) -> Calls:
        return copy.deepcopy(self.runner)

    def _fails(self, runner: Calls, *expected: str) -> None:
        self.assertEqual(differences(self.python, runner), list(expected))

    def test_the_plans_agree(self) -> None:
        self.assertEqual(differences(self.python, self.runner), [])

    def test_a_dropped_call_fails(self) -> None:
        for id in (
            "operating_point/0/offset/0",
            "operating_point/7/nominal_offset/0",
            "gradient/0/offsets/15",
        ):
            with self.subTest(id=id):
                runner = self._runner()
                del runner[_find(runner, id)]
                self._fails(runner, f"{id} is missing")

    def test_a_repeated_call_fails(self) -> None:
        runner = self._runner()
        runner.append(copy.deepcopy(runner[_find(runner, "offset/0/offsets/7")]))
        self._fails(runner, "offset/0/offsets/7 is called twice")

    def test_a_call_of_no_entry_fails(self) -> None:
        runner = self._runner()
        _, simulations = runner[_find(runner, "offset/0/offsets/7")]
        runner.append(("offset/0/offsets/100", copy.deepcopy(simulations)))
        self._fails(runner, "offset/0/offsets/100 is no Python entry's")

    def test_swapped_samples_and_cases_fail(self) -> None:
        for test, one, other in (("gradient", 3, 4), ("offset", 10, 11)):
            with self.subTest(test=test):
                runner = self._runner()
                first = _find(runner, f"{test}/0/offsets/{one}")
                second = _find(runner, f"{test}/0/offsets/{other}")
                (first_id, a), (second_id, b) = runner[first], runner[second]
                runner[first] = (first_id, b)
                runner[second] = (second_id, a)
                # Each in its deck or, of two samples that one session
                # simulates, in its session, its seed.
                found = differences(self.python, runner)
                self.assertEqual(len(found), 2, found)
                for problem, id in zip(found, (first_id, second_id)):
                    self.assertTrue(
                        problem.startswith(f"{id}'s simulation 0 differs in its "),
                        problem,
                    )

    def test_another_loop_fails(self) -> None:
        id = "frequency_response/4/loop/0"
        runner = self._runner()
        index = _find(runner, id)
        (simulation,) = runner[index][1]
        runner[index] = (id, [_with_load(simulation, "2e-11")])
        self._fails(runner, f"{id}'s simulation 0 differs in its request's deck")
        # An empty request, its digest its own.
        empty = SessionRequest()
        session = PreparedSession()
        session.CopyFrom(simulation.session)
        session.digest = _digest(empty)
        runner[index] = (id, [Simulation(session, empty, simulation.stressed)])
        self._fails(runner, f"{id}'s simulation 0 differs in its request's deck")

    def test_the_loop_keeps_its_session_and_stress(self) -> None:
        id = "frequency_response/2/loop/0"
        runner = self._runner()
        index = _find(runner, id)
        (simulation,) = runner[index][1]
        session = PreparedSession()
        session.CopyFrom(simulation.session)
        session.shared += 1
        runner[index] = (
            id,
            [Simulation(session, simulation.request, simulation.stressed)],
        )
        self._fails(runner, f"{id}'s simulation 0 differs in its session")
        self.assertIsNotNone(simulation.stressed)
        runner[index] = (
            id,
            [Simulation(simulation.session, simulation.request, None)],
        )
        self._fails(runner, f"{id}'s simulation 0 differs in its stress")

    def test_the_drift_stands_for_the_offset_and_the_nominal_offset(self) -> None:
        drift = "operating_point/5/systematic_drift/0"
        python = [(id, s) for id, s in self.python if id != drift]
        self.assertEqual(
            differences(python, self.runner),
            ["operating_point/5/nominal_offset/0 is no Python entry's"],
        )


def main(argv: list[str]) -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="append", default=[])
    arguments, rest = parser.parse_known_args(argv[1:])
    _CHECKS.extend(arguments.check)
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
