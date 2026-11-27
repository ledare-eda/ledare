"""A measurement type's program: it serves calls on instances of its type.

A type's module ends with

    if __name__ == "__main__":
        program.serve(OpenLoopResponse())

and `ledare_measurement` (measurement.bzl) makes it a program, which reads
a file of requests (protocol.proto's `Requests`) and writes their responses
(`Responses`), one a request, in their order:

    open_loop_response --requests=<path> --responses=<path>

One run serves every instance of its type in an action. Each request is
answered on its own: one whose parameters aren't the type's, whose roles
its fixture doesn't have, whose call the type raises in, or whose advance
would plan a stage past the type's `max_stages`, is answered with its
error, and the others as they would be alone, as nothing that a type does
to the fixture that it is given, or keeps of it, reaches a request
(`respond`). A show, which a spec view's actions alone call, of a type
that has `show`, is answered with its figure, which `figure.check` holds to
the result (`Shows`). With `--describe=<path>`, it writes its type's
description (`describe`) instead, which `ledare_measurement` makes at
build time. The responses are
deterministic: an error's traceback names files by their paths in the
runfiles, and no object by its address, as a spec's report does
(ledare/spec/dut/block.py, `portable`). An OSError or a MemoryError, which
says something of the machine rather than of the request, fails the
program, so that Bazel caches no response of it.
"""

from __future__ import annotations

import argparse
import os
import re
import sys
import traceback
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from google.protobuf.message import Message

from ledare.descriptor_set import add_files
from ledare.pdk import pdk_pb2
from ledare.pdk.pdk import Pdk
from ledare.quantity import quantity
from ledare.spec.conditions import Condition
from ledare.spec.measurements import description_pb2, figure, protocol_pb2
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    MeasurementType,
    Plan,
    Search,
    Step,
    bound_roles,
    roles,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    condition_of,
    fixture_of,
    pack,
    planned,
    results_of,
    state_proto,
    taken,
    unpack,
)

# As ledare/spec/dut/block.py's: where a program ran, and an object's address.
_RUNFILES_ROOT = re.compile(r"[^\s\"']*\.runfiles/")
_EXECUTION_ROOT = re.compile(r"[^\s\"']*/execroot/_main/")
_ADDRESS = re.compile(r"\b0x[0-9a-fA-F]{6,}\b")

# What says something of the machine rather than of a request.
_TRANSIENT = (OSError, MemoryError)


def _portable(message: str) -> str:
    """`message` with each file named by its path in the runfiles or the
    execution root, and no object's address, as block.py's `portable`."""
    message = message.replace(os.getcwd() + "/", "")
    message = _EXECUTION_ROOT.sub("", _RUNFILES_ROOT.sub("", message))
    return _ADDRESS.sub("0x...", message)


def _transient(error: BaseException) -> bool:
    cause: BaseException | None = error
    while cause is not None:
        if isinstance(cause, _TRANSIENT):
            return True
        cause = cause.__cause__
    return False


def _simulations(
    measurement_type: MeasurementType[Any, Any],
    fixture: Fixture,
    condition: Condition,
    plan: Plan,
    search: bool,
) -> protocol_pb2.Planned:
    """What a plan or an advance gave, lowered from `fixture`, the
    program's own, which no type sees: a search's `Step`, or a type's
    simulations. Each simulation and the state are taken at once, before
    any is lowered (`taken`, `state_proto`), so that nothing that the type
    holds or calls changes a request."""
    if type(plan) is Step:
        if not search:
            raise ProtocolError(
                f"{type(measurement_type).__name__} planned a Step, which only a "
                "search, a type with advance and max_stages, plans"
            )
        given, state = plan.simulations, state_proto(plan.state)
    else:
        if search:
            raise ProtocolError(
                f"{type(measurement_type).__name__} is a search, whose plan is "
                "its first Step"
            )
        given = plan if isinstance(plan, tuple) else (plan,)
        state = None
    simulations = [taken(simulation) for simulation in given]
    if not simulations:
        raise ProtocolError("a stage must plan simulations")
    found = protocol_pb2.Planned(
        simulations=[planned(fixture, condition, s) for s in simulations]
    )
    if state is not None:
        found.state.CopyFrom(state)
    return found


def _checked(measurement_type: MeasurementType[Any, Any], result: object) -> Message:
    """`result`, which the type extracted, if it is a message of its result
    type whose every quantity has its value and its unit, of its field's
    dimension; raises ProtocolError otherwise, as a bench's reading does
    (ledare/spec/bench.py, `_check`)."""
    kind = measurement_type.result
    if not isinstance(result, kind):
        raise ProtocolError(
            f"{type(measurement_type).__name__} extracted a "
            f"{type(result).__name__}, not its result, a {kind.__name__}"
        )
    quantity.check(result, type(measurement_type).__name__)
    return result


class _Given:
    """What a file's requests give their calls: each call's type a view of
    its own of its fixture and of its condition's PDK, each made from the
    requests' message, and the program its own of each, which it lowers
    from and no type sees, so that nothing that a type does to a view,
    during its call or after it, kept from one call to another, reaches any
    request or the requests themselves."""

    def __init__(self, requests: protocol_pb2.Requests) -> None:
        self.fixtures = requests.fixtures
        self.descriptor = (
            requests.pdk.SerializeToString(deterministic=True)
            if requests.HasField("pdk")
            else None
        )
        self.pdk = self._pdk()
        self.own: dict[str, Fixture] = {}

    def _pdk(self) -> Pdk | None:
        descriptor = self._descriptor()
        return None if descriptor is None else Pdk(descriptor)

    def _descriptor(self) -> pdk_pb2.Pdk | None:
        if self.descriptor is None:
            return None
        return pdk_pb2.Pdk.FromString(self.descriptor)

    def _fixture(self, name: str) -> protocol_pb2.Fixture:
        if name not in self.fixtures:
            raise ProtocolError(f"the requests have no fixture {name!r}")
        return self.fixtures[name]

    def view(self, name: str) -> Fixture:
        """A view of fixture `name` for a call's type, its own, on a PDK
        of its own."""
        return fixture_of(self._fixture(name), self._descriptor())

    def lowered_from(self, name: str) -> Fixture:
        """The program's own fixture `name`, which it lowers from."""
        if name not in self.own:
            self.own[name] = fixture_of(self._fixture(name), self._descriptor())
        return self.own[name]

    def conditions(
        self, message: protocol_pb2.Condition, call: str
    ) -> tuple[Condition, Condition]:
        """The condition of `message`: a call's type's, on a PDK of its own,
        and the program's, on the program's, which it lowers at; raises
        ProtocolError where the requests name no PDK."""
        view = self._pdk()
        if view is None or self.pdk is None:
            raise ProtocolError(f"{call} requests name no PDK")
        return condition_of(message, view), condition_of(message, self.pdk)


def respond(
    measurement_type: MeasurementType[Any, Any], requests: protocol_pb2.Requests
) -> protocol_pb2.Responses:
    """The responses to `requests`, calls on instances of `measurement_type`,
    one a request in their order: what each call gives, or its error. Each
    call's type is given views of its own of its fixture and its PDK, and
    the program lowers from its own (`_Given`)."""
    given = _Given(requests)
    return protocol_pb2.Responses(
        responses=[
            _respond(measurement_type, request, given) for request in requests.requests
        ]
    )


def _max_stages(measurement_type: MeasurementType[Any, Any]) -> int:
    """How many stages the type plans at most: its `max_stages` of a
    search, a positive int, which raises ProtocolError otherwise, and 1."""
    if not isinstance(measurement_type, Search):
        return 1
    found = measurement_type.max_stages
    if type(found) is not int or found < 1:
        raise ProtocolError(
            f"{type(measurement_type).__name__}.max_stages is {found!r}, not a "
            "positive int"
        )
    return found


def _respond(
    measurement_type: MeasurementType[Any, Any],
    request: protocol_pb2.Request,
    given: _Given,
) -> protocol_pb2.Response:
    """The response to `request`, its type given views of its fixture and
    its condition, and its simulations lowered from the program's own, as
    `given` makes them."""
    response = protocol_pb2.Response(id=request.id)
    name = type(measurement_type).__name__
    search = isinstance(measurement_type, Search)
    try:
        parameters = unpack(request.parameters, measurement_type.parameters)
        fixture = given.view(request.fixture)
        bound_roles(parameters, fixture)
        match request.WhichOneof("call"):
            case "plan":
                condition, own = given.conditions(request.plan.condition, "a plan's")
                plan = measurement_type.plan(parameters, fixture, condition)
                response.planned.CopyFrom(
                    _simulations(
                        measurement_type,
                        given.lowered_from(request.fixture),
                        own,
                        plan,
                        search,
                    )
                )
            case "advance":
                if not isinstance(measurement_type, Search):
                    raise ProtocolError(f"{name} is no search, which alone advances")
                advance = request.advance
                limit = _max_stages(measurement_type)
                if not 1 <= advance.stage <= limit:
                    raise ProtocolError(
                        f"{name}, request {request.id!r}: an advance from stage "
                        f"{advance.stage}, of a search of at most {limit}"
                    )
                condition, own = given.conditions(advance.condition, "an advance's")
                step = measurement_type.advance(
                    parameters,
                    fixture,
                    condition,
                    results_of(advance.results, advance.state),
                )
                if isinstance(step, Done):
                    response.done.CopyFrom(state_proto(step.state))
                elif advance.stage == limit:
                    raise ProtocolError(
                        f"{name}, request {request.id!r}: stage {advance.stage} "
                        f"planned a stage {advance.stage + 1}, past its "
                        f"max_stages, {limit}"
                    )
                else:
                    response.planned.CopyFrom(
                        _simulations(
                            measurement_type,
                            given.lowered_from(request.fixture),
                            own,
                            step,
                            search,
                        )
                    )
            case "extract":
                extract = request.extract
                result = measurement_type.extract(
                    parameters,
                    fixture,
                    results_of(extract.results, extract.state),
                )
                response.result.CopyFrom(pack(_checked(measurement_type, result)))
            case "show":
                shows = getattr(measurement_type, "show", None)
                if not callable(shows):
                    raise ProtocolError(f"{name} shows no figure")
                show = request.show
                result = unpack(show.result, measurement_type.result)
                shown = shows(
                    parameters, fixture, results_of(show.results, show.state), result
                )
                if not isinstance(shown, figure.Figure):
                    raise ProtocolError(
                        f"{name} showed a {type(shown).__name__}, not a Figure"
                    )
                figure.check(shown, result, name)
                response.figure.CopyFrom(shown)
            case _:
                raise ProtocolError("a request that names no call")
    except Exception as error:
        if _transient(error):
            raise
        response.error = _portable(traceback.format_exc())
    return response


def describe(
    measurement_type: MeasurementType[Any, Any],
) -> description_pb2.Description:
    """What a bench's checker and the runner read of `measurement_type`
    before anything simulates: its messages' full names and their files,
    whether it searches and in how many stages at most, and its roles; and
    whether it shows a figure, which a spec view reads, set only where it
    does, so that a type without `show` describes itself as before."""
    parameters = measurement_type.parameters.DESCRIPTOR
    result = measurement_type.result.DESCRIPTOR
    assert parameters is not None and result is not None
    found = description_pb2.Description(
        type=type(measurement_type).__name__,
        parameters=parameters.full_name,
        result=result.full_name,
        search=isinstance(measurement_type, Search),
        max_stages=_max_stages(measurement_type),
    )
    if callable(getattr(measurement_type, "show", None)):
        found.shows = True
    add_files(found.files, parameters, result)
    for field, (role, repeated) in roles(measurement_type.parameters).items():
        found.roles.add(field=field, type=role.value, repeated=repeated)
    return found


def serve(
    measurement_type: MeasurementType[Any, Any], argv: Sequence[str] | None = None
) -> None:
    """Answers the requests in the file that `--requests` names, writing
    their responses to the file that `--responses` names; or, with
    `--describe`, writes the type's description to the file that it
    names."""
    parser = argparse.ArgumentParser(
        description=f"The measurement type {type(measurement_type).__name__}."
    )
    parser.add_argument("--requests", type=Path)
    parser.add_argument("--responses", type=Path)
    parser.add_argument("--describe", type=Path)
    arguments = parser.parse_args(sys.argv[1:] if argv is None else argv)
    if arguments.describe is not None:
        if arguments.requests is not None or arguments.responses is not None:
            parser.error("--describe takes no requests")
        found = describe(measurement_type)
        arguments.describe.write_bytes(found.SerializeToString(deterministic=True))
        return
    if arguments.requests is None or arguments.responses is None:
        parser.error("--requests and --responses are required")
    requests = protocol_pb2.Requests.FromString(arguments.requests.read_bytes())
    responses = respond(measurement_type, requests)
    arguments.responses.write_bytes(responses.SerializeToString(deterministic=True))
