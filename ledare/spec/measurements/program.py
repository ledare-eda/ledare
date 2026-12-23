# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""A measurement type's program: it serves calls on instances of its type.

A type's module ends with

    if __name__ == "__main__":
        program.serve(OpenLoopResponse())

and `ledare_measurement` (measurement.bzl) makes it a program, which reads
a file of requests (protocol.proto's `Requests`) and writes their responses
(`Responses`), one a request, in their order:

    open_loop_response --requests=<path> --responses=<path>
        [--results=<set>=<dir> ...]

One run serves every instance of its type in an action. An advance's,
extraction's or show's analysis result names its plot, the solver's Arrow
file of its session's directory, which the program finds among the results'
directories that it is given and reads the vectors of that the type asks
for alone (`serve`, which states what its caller promises of those
directories). A `plan` or
`advance` response writes what the type planned as data (`Planned.plans`,
with `Planned.state` for a search's stage) and compiles nothing; the
framework's Rust deck compiler (`//ledare/spec/measurements/framework:compile_rust`)
compiles those plans into `PlannedSimulation`s. Each request is answered on its own: one whose
parameters aren't the type's, whose roles its fixture view doesn't have,
whose call the type raises in, or whose advance would plan a stage past the
type's `max_stages`, is answered with its error, and the others as they
would be alone, as nothing that a type does to the fixture view that it is
given, or keeps of it, reaches any other request (`respond`). A show, which
a spec view's actions alone call, of a type that has `show`, is answered
with its figure, which `figure.check` holds to the result (`Shows`). With
`--describe=<path>`, it writes its type's description (`describe`) instead,
which `ledare_measurement` makes at build time. The responses are
deterministic: an error's traceback names files by their paths in the
runfiles, and no object by its address, as a spec's report does
(ledare/spec/dut/block.py, `portable`). An OSError or a MemoryError, which
says something of the machine rather than of the request, fails the
program, so that Bazel caches no response of it: one that a call raised, or
raised another error while handling, and the machine's failure that a read
of a plot met, whatever the type did with it (`_respond`).
"""

from __future__ import annotations

import argparse
import sys
import traceback
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from google.protobuf import descriptor_pb2, message_factory
from google.protobuf.descriptor import Descriptor, FileDescriptor
from google.protobuf.message import Message

from ledare.quantity import quantity
from ledare.spec.measurements import _plots, description_pb2, figure, protocol_pb2
from ledare.spec.measurements.measurement_type import (
    Done,
    Fixture,
    MeasurementType,
    Plan,
    PlotReader,
    Search,
    Step,
    bound_roles,
    roles,
)
from ledare.spec.measurements.protocol import (
    ProtocolError,
    is_transient,
    pack,
    planned_proto,
    portable_error,
    results_of,
    state_proto,
    unpack,
)


def _add_files(files: Any, *messages: Descriptor) -> None:
    """Adds to `files`, a FileDescriptorSet, the files of `messages` and
    every file that they import, each once, after what it imports."""
    ordered: list[FileDescriptor] = []
    seen: set[str] = set()

    def visit(file: FileDescriptor) -> None:
        if file.name in seen:
            return
        seen.add(file.name)
        for imported in file.dependencies:
            visit(imported)
        ordered.append(file)

    for message in messages:
        visit(message.file)
    for file in ordered:
        file.CopyToProto(files.file.add())


def _simulations(
    measurement_type: MeasurementType[Any, Any],
    plan: Plan,
    search: bool,
    fixture: Fixture,
) -> protocol_pb2.Planned:
    """What a plan or an advance gave, written as plan messages without
    compiling any deck: a search's `Step`, or a type's simulations. Each
    simulation, with its name, and the state are taken at once
    (`planned_proto`, `state_proto`), so that nothing that the type holds
    or calls changes the plan; each probe that `fixture` reads a voltage at,
    a device's terminal or an instance's port (`Fixture.readings`), among
    its simulation's readings."""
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
    found = planned_proto(given, fixture.readings)
    if not found.plans:
        raise ProtocolError("a stage must plan simulations")
    if state is not None:
        found.state.CopyFrom(state)
    return found


# `descriptor_pb2` has no stubs, so `DescriptorProto` comes from its descriptor.
_DESCRIPTOR_PROTO: Any = message_factory.GetMessageClass(
    descriptor_pb2.DESCRIPTOR.message_types_by_name["DescriptorProto"]
)


def _check_result_schema(measurement_type: MeasurementType[Any, Any]) -> None:
    """Refuses a measurement type whose result message, or any message
    reachable through its fields (nested, repeated, or map values), declares
    an extension range, or has a Quantity field that states no dimension or
    a level (`quantity.result_dimension`). Parameters keep their extensions
    and may state levels."""
    name = type(measurement_type).__name__
    root = measurement_type.result.DESCRIPTOR
    assert root is not None
    visited: set[str] = set()
    pending: list[Descriptor] = [root]
    while pending:
        descriptor = pending.pop()
        if descriptor.full_name in visited:
            continue
        visited.add(descriptor.full_name)
        proto = _DESCRIPTOR_PROTO()
        descriptor.CopyToProto(proto)
        if proto.extension_range:
            raise ProtocolError(
                f"{name}: {descriptor.full_name} "
                "declares an extension range, which a measurement type's result "
                "may not: state the figure as a field of the result's message"
            )
        for field in descriptor.fields:
            nested = field.message_type
            if nested is None:
                continue
            if nested.GetOptions().map_entry:
                nested = nested.fields_by_name["value"].message_type
                if nested is None:
                    continue
            if nested == quantity.Quantity.DESCRIPTOR:
                try:
                    quantity.result_dimension(field)
                except quantity.QuantityError as error:
                    raise ProtocolError(f"{name}: {error}") from None
            else:
                pending.append(nested)


def _checked(measurement_type: MeasurementType[Any, Any], result: object) -> Message:
    """`result`, which the type extracted or a `show` request supplied, if it
    is a message of its result type (declaring no extension ranges) whose every
    quantity has its value and its unit, the exact unit that its field's
    `(ledare.dimension)` states (or any valid unit where that is `"any"`,
    `quantity.check_result`); raises ProtocolError or QuantityError
    otherwise."""
    _check_result_schema(measurement_type)
    kind = measurement_type.result
    if not isinstance(result, kind):
        raise ProtocolError(
            f"{type(measurement_type).__name__} extracted a "
            f"{type(result).__name__}, not its result, a {kind.__name__}"
        )
    quantity.check_result(result, type(measurement_type).__name__)
    return result


class _Given:
    """What a file's requests give their calls: each call's type a `Fixture`
    of its own from `requests.views`, made fresh from the requests' message,
    so that nothing that a type does to a view reaches any other request;
    and the reader through which an analysis result finds the plot that it
    names."""

    def __init__(
        self, requests: protocol_pb2.Requests, plots: PlotReader | None
    ) -> None:
        self.views = requests.views
        self.plots = plots

    def view(self, name: str) -> Fixture:
        """A `Fixture` view of fixture `name` for a call's type."""
        if name not in self.views:
            raise ProtocolError(f"the requests have no fixture view {name!r}")
        return Fixture(self.views[name])


def respond(
    measurement_type: MeasurementType[Any, Any],
    requests: protocol_pb2.Requests,
    plots: PlotReader | None = None,
) -> protocol_pb2.Responses:
    """The responses to `requests`, calls on instances of `measurement_type`,
    one a request in their order: what each call gives, or its error. Each
    call's type is given a fixture view of its own (`_Given`), and the
    plots that its results name are read through `plots`: of the results'
    directories, as `serve` gives them, or of the vectors that a caller in
    this process holds in memory (`_plots.MemoryPlots`), as the framework's
    in-process callers give them; requests that give no analysis result, as
    plans or an advance, extraction or show of no analyses, need none, and
    a call that is given one without a reader is answered with its error.
    Raises OSError where a call raised one, or where a read of a plot met
    the machine's failure, however the call ended."""
    given = _Given(requests, plots)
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
    """The response to `request`, its type given a `Fixture` view of its
    fixture as `given` makes it. The type's result schema is checked first
    (`_check_result_schema`), so that a type whose result states a level or
    declares an extension range is refused, as this call's error, before it
    plans, advances, extracts or shows anything: in process and from a
    program that was never asked to describe itself, as `testing.executed`'s
    callers."""
    response = protocol_pb2.Response(id=request.id)
    name = type(measurement_type).__name__
    search = isinstance(measurement_type, Search)
    try:
        _check_result_schema(measurement_type)
        parameters = unpack(request.parameters, measurement_type.parameters)
        fixture = given.view(request.fixture)
        bound_roles(parameters, fixture)
        match request.WhichOneof("call"):
            case "plan":
                plan = measurement_type.plan(parameters, fixture)
                response.planned.CopyFrom(
                    _simulations(measurement_type, plan, search, fixture)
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
                step = measurement_type.advance(
                    parameters,
                    fixture,
                    results_of(advance.results, advance.state, given.plots),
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
                        _simulations(measurement_type, step, search, fixture)
                    )
            case "extract":
                extract = request.extract
                result = measurement_type.extract(
                    parameters,
                    fixture,
                    results_of(extract.results, extract.state, given.plots),
                )
                response.result.CopyFrom(pack(_checked(measurement_type, result)))
            case "show":
                shows = getattr(measurement_type, "show", None)
                if not callable(shows):
                    raise ProtocolError(f"{name} shows no figure")
                show = request.show
                result = _checked(
                    measurement_type, unpack(show.result, measurement_type.result)
                )
                shown = shows(
                    parameters,
                    fixture,
                    results_of(show.results, show.state, given.plots),
                    result,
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
        _raise_failure(given, error)
        if is_transient(error):
            raise
        response.error = portable_error(traceback.format_exc())
    _raise_failure(given)
    return response


def _raise_failure(given: _Given, error: BaseException | None = None) -> None:
    """Raises OSError of the machine's failure that a read of a plot met,
    if one did, which the type may have raised another error on, or
    swallowed: it fails the program, which writes no responses, so that
    Bazel caches none."""
    failure = given.plots.failure() if given.plots is not None else None
    if failure is not None:
        raise OSError(failure) from error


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
    _check_result_schema(measurement_type)
    found = description_pb2.Description(
        type=type(measurement_type).__name__,
        parameters=parameters.full_name,
        result=result.full_name,
        search=isinstance(measurement_type, Search),
        max_stages=_max_stages(measurement_type),
    )
    if callable(getattr(measurement_type, "show", None)):
        found.shows = True
    _add_files(found.files, parameters, result)
    for field, (role, repeated) in roles(measurement_type.parameters).items():
        found.roles.add(field=field, type=role.value, repeated=repeated)
    return found


def _set_directory(value: str) -> tuple[str, Path]:
    """A `--results` value, `<set>=<directory>`, as the set and its
    directory."""
    name, separator, directory = value.partition("=")
    if not separator or not name or not directory:
        raise argparse.ArgumentTypeError(f"{value!r} isn't <set>=<directory>")
    return name, Path(directory)


def serve(
    measurement_type: MeasurementType[Any, Any], argv: Sequence[str] | None = None
) -> None:
    """Answers the requests in the file that `--requests` names, writing
    their responses to the file that `--responses` names; or, with
    `--describe`, writes the type's description to the file that it
    names.

    The plot that an analysis result names is read of the results'
    directories that `--results=<set>=<directory>` names, each of a set of
    the simulator's models, as often as there are, as the runner's commands
    take them: in the first of its set's directories that holds its session
    (its `session.binpb`), passing over one that doesn't, or isn't there,
    and refusing a session whose directory there lacks the plot. Its plot is read through a map of its file in place,
    which is sound only while nothing modifies or truncates the file, so the
    program's caller promises that no file reached through those
    directories, whatever links lead to it, is modified or truncated until
    the program has exited: a Bazel action's inputs, which no build changes
    while the action runs, links and all, keep it; a caller that isn't an
    action gives directories that it made and keeps as they are, or copies,
    never directories that another process may write. Requests that give no
    analysis result need none."""
    parser = argparse.ArgumentParser(
        description=f"The measurement type {type(measurement_type).__name__}."
    )
    parser.add_argument("--requests", type=Path)
    parser.add_argument("--responses", type=Path)
    parser.add_argument("--describe", type=Path)
    parser.add_argument("--results", type=_set_directory, action="append", default=[])
    arguments = parser.parse_args(sys.argv[1:] if argv is None else argv)
    if arguments.describe is not None:
        if (
            arguments.requests is not None
            or arguments.responses is not None
            or arguments.results
        ):
            parser.error("--describe takes no requests")
        found = describe(measurement_type)
        arguments.describe.write_bytes(found.SerializeToString(deterministic=True))
        return
    if arguments.requests is None or arguments.responses is None:
        parser.error("--requests and --responses are required")
    requests = protocol_pb2.Requests.FromString(arguments.requests.read_bytes())
    # The promise that `_plots` maps the plots' files in place on, which this
    # alone gives it: no file reached through the directories of the command
    # line is modified or truncated until the program has exited, which its
    # caller keeps (above).
    plots = _plots.Plots(arguments.results, in_place=True)
    responses = respond(measurement_type, requests, plots)
    arguments.responses.write_bytes(responses.SerializeToString(deterministic=True))
