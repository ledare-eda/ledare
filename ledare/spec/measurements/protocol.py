# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The protocol's messages (protocol.proto), as a measurement type's program
reads and writes them.

A type's program unpacks parameters (`unpack`), validates and writes planned
simulations with their names (`taken`, `simulation_proto`, `planned_proto`)
and search states (`state_proto`, `state_of`), wraps decoded analysis
results, which name their plots, into `Results` (`results_of`), read through
a `PlotReader`, of the program's results' directories or of an in-process
caller's memory, and packs results (`pack`). Deck compilation and
fixture/condition builders live in `ledare.spec.measurements.framework.protocol`, keeping this API
module free of Ledare's simulator, schematic, circuit and PDK Python.
"""

from __future__ import annotations

import numbers
import operator
import os
import re
from collections.abc import Collection, Sequence
from typing import TypeVar

from google.protobuf import symbol_database
from google.protobuf.message import Message

from ledare.quantity.quantity import Quantity
from ledare.sim.compile import compile_pb2
from ledare.spec import preparation_pb2
from ledare.spec.measurements import protocol_pb2
from ledare.spec.measurements.measurement_type import (
    Ac,
    Analysis,
    Dc,
    Drive,
    Noise,
    Op,
    PlotReader,
    Result,
    Results,
    Simulation,
    Tran,
)

M = TypeVar("M", bound=Message)

# As ledare/spec/dut/block.py's: where a program ran, and an object's address.
_RUNFILES_ROOT = re.compile(r"[^\s\"']*\.runfiles/")
_EXECUTION_ROOT = re.compile(r"[^\s\"']*/execroot/_main/")
_ADDRESS = re.compile(r"\b0x[0-9a-fA-F]{6,}\b")

# What says something of the machine rather than of a request.
_TRANSIENT = (OSError, MemoryError)


def portable_error(message: str) -> str:
    """`message` with each file named by its path in the runfiles or the
    execution root, and no object's address, as block.py's `portable`."""
    message = message.replace(os.getcwd() + "/", "")
    message = _EXECUTION_ROOT.sub("", _RUNFILES_ROOT.sub("", message))
    return _ADDRESS.sub("0x...", message)


def is_transient(error: BaseException) -> bool:
    """Whether `error`, or any error that it was raised from (`__cause__`)
    or while handling (`__context__`), suppressed or not, is an OS or
    memory error, which should fail the action rather than be recorded as a
    call's error: a type that meets one, as a plot that the filesystem fails
    to give, and raises another in its `except` block, hides it no more."""
    pending: list[BaseException | None] = [error]
    seen: set[int] = set()
    while pending:
        found = pending.pop()
        if found is None or id(found) in seen:
            continue
        seen.add(id(found))
        if isinstance(found, _TRANSIENT):
            return True
        pending.extend((found.__cause__, found.__context__))
    return False


class ProtocolError(ValueError):
    """A message that isn't what the protocol says it is."""


def pack(message: Message) -> protocol_pb2.Packed:
    """`message` by its type's full name and its bytes."""
    descriptor = message.DESCRIPTOR
    assert descriptor is not None
    return protocol_pb2.Packed(
        type_name=descriptor.full_name,
        payload=message.SerializeToString(deterministic=True),
    )


def unpack(packed: protocol_pb2.Packed, kind: type[M]) -> M:
    """The message of type `kind` that `packed` holds; raises ProtocolError
    where it holds another type's."""
    descriptor = kind.DESCRIPTOR
    assert descriptor is not None
    if packed.type_name != descriptor.full_name:
        raise ProtocolError(
            f"a {packed.type_name or 'message of no type'}, where a "
            f"{descriptor.full_name} is expected"
        )
    return kind.FromString(packed.payload)


def state_proto(state: Message) -> preparation_pb2.WorkflowState:
    """A search's state, as a plan records it."""
    descriptor = state.DESCRIPTOR
    assert descriptor is not None
    return preparation_pb2.WorkflowState(
        type_name=descriptor.full_name,
        payload=state.SerializeToString(deterministic=True),
    )


def state_of(state: preparation_pb2.WorkflowState) -> Message | None:
    """The state that `state` holds, of a type that the program has
    imported, as the type's module imports its state's; None where it is
    unset."""
    if not state.type_name:
        return None
    kind = symbol_database.Default().GetSymbol(state.type_name)
    found = kind()
    found.ParseFromString(state.payload)
    return found


def _real(value: object, what: str) -> float:
    """`value` as a plain float, converted once; raises ProtocolError where
    it is no real number, as an array, or is a bool."""
    if isinstance(value, bool) or not isinstance(value, numbers.Real):
        raise ProtocolError(f"{what} is a {type(value).__name__}, not a number")
    return float(value)


def _integer(value: object, what: str) -> int:
    """`value` as a plain int, converted once; raises ProtocolError where it
    is no integer, or is a bool."""
    if isinstance(value, bool) or not isinstance(value, numbers.Integral):
        raise ProtocolError(f"{what} is a {type(value).__name__}, not an integer")
    return operator.index(value)


def _uint32(value: object, what: str) -> int:
    """`value` as a plain uint32 int; raises ProtocolError where it is no
    integer, a bool, or outside `[0, 2**32)`."""
    found = _integer(value, what)
    if not 0 <= found < (1 << 32):
        raise ProtocolError(f"{what} is {found}, outside uint32")
    return found


def _text(value: object, what: str) -> str:
    """`value`, a plain str; raises ProtocolError where it is anything else,
    a subclass of str too."""
    if type(value) is not str:
        raise ProtocolError(f"{what} is a {type(value).__name__}, not a str")
    return value


def _rebuilt(analysis: object) -> Analysis:
    """`analysis`, one of the API's `Op`, `Dc`, `Ac`, `Tran` or `Noise`,
    made again of its fields, each read once and made a plain float, int or
    str, so that nothing that a type holds in it reaches the copy; raises
    ProtocolError for an analysis of another class or a field of another
    kind."""
    kind = type(analysis)
    if kind is Op and isinstance(analysis, Op):
        return Op()
    if kind is Dc and isinstance(analysis, Dc):
        return Dc(
            _text(analysis.source, "a DC sweep's source"),
            _real(analysis.start, "a DC sweep's start"),
            _real(analysis.stop, "a DC sweep's stop"),
            _real(analysis.step, "a DC sweep's step"),
        )
    if kind is Ac and isinstance(analysis, Ac):
        return Ac(
            _real(analysis.start_hz, "an AC analysis's start"),
            _real(analysis.stop_hz, "an AC analysis's stop"),
            _uint32(analysis.points_per_decade, "an AC analysis's points a decade"),
        )
    if kind is Tran and isinstance(analysis, Tran):
        max_step = analysis.max_step_s
        method = _text(analysis.method, "a transient's method")
        if method not in ("trapezoidal", "gear"):
            raise ProtocolError(f"a transient's method {method!r}")
        return Tran(
            _real(analysis.step_s, "a transient's step"),
            _real(analysis.stop_s, "a transient's stop"),
            None if max_step is None else _real(max_step, "a transient's step's most"),
            method=method,
        )
    if kind is Noise and isinstance(analysis, Noise):
        return Noise(
            _text(analysis.output, "a noise analysis's output"),
            _text(analysis.source, "a noise analysis's source"),
            _real(analysis.start_hz, "a noise analysis's start"),
            _real(analysis.stop_hz, "a noise analysis's stop"),
            _uint32(analysis.points_per_decade, "a noise analysis's points a decade"),
        )
    raise ProtocolError(
        f"an analysis of {kind.__name__} planned, where the API's Op, Dc, "
        "Ac, Tran or Noise is"
    )


def taken(simulation: object) -> Simulation:
    """A copy of `simulation`, as a type planned it, that nothing that the
    type holds reaches: each of its analyses one of the API's `Op`, `Dc`,
    `Ac`, `Tran` or `Noise`, made again of its fields as plain values
    (`_rebuilt`); its probes, plain strings; its drives, each its source's
    name and its value's bytes; the terminal at which it breaks a loop, a
    plain string, or None; and its name, a plain string or None. Each of
    its fields is read once. Raises ProtocolError for a simulation of
    another class, an analysis of another or with a field of another kind,
    a probe or a break that isn't a plain string, a drive of another class,
    or a name that isn't a plain string or is empty."""
    if type(simulation) is not Simulation:
        raise ProtocolError(
            f"a {type(simulation).__name__} planned, where a Simulation is"
        )
    analyses, probes, drives, broken, name = (
        tuple(simulation.analyses),
        tuple(simulation.probes),
        tuple(simulation.drives),
        simulation.broken,
        simulation.name,
    )
    copies = tuple(_rebuilt(analysis) for analysis in analyses)
    names = tuple(_text(probe, "a probe") for probe in probes)
    for found in drives:
        if type(found) is not Drive:
            raise ProtocolError(f"a {type(found).__name__} driven, where a Drive is")
    if name is not None and not _text(name, "a simulation's name"):
        raise ProtocolError("a simulation's name is empty")
    return Simulation(
        copies,
        names,
        tuple(
            Drive(_text(found.source, "a driven source's name"), found.value)
            for found in drives
        ),
        None if broken is None else _text(broken, "a break's terminal"),
        name,
    )


def _analysis_proto(analysis: Analysis) -> compile_pb2.Analysis:
    """`analysis` (already validated by `_rebuilt`) as a plan message."""
    if type(analysis) is Op and isinstance(analysis, Op):
        return compile_pb2.Analysis(op=compile_pb2.Op())
    if type(analysis) is Dc and isinstance(analysis, Dc):
        return compile_pb2.Analysis(
            dc=compile_pb2.Dc(
                source=analysis.source,
                start=Quantity(value=analysis.start, unit="V"),
                stop=Quantity(value=analysis.stop, unit="V"),
                step=Quantity(value=analysis.step, unit="V"),
            )
        )
    if type(analysis) is Ac and isinstance(analysis, Ac):
        return compile_pb2.Analysis(
            ac=compile_pb2.Ac(
                start=Quantity(value=analysis.start_hz, unit="Hz"),
                stop=Quantity(value=analysis.stop_hz, unit="Hz"),
                points_per_decade=analysis.points_per_decade,
            )
        )
    if type(analysis) is Tran and isinstance(analysis, Tran):
        tran = compile_pb2.Tran(
            step=Quantity(value=analysis.step_s, unit="s"),
            stop=Quantity(value=analysis.stop_s, unit="s"),
            method=(
                compile_pb2.Tran.TRAPEZOIDAL
                if analysis.method == "trapezoidal"
                else compile_pb2.Tran.GEAR
            ),
        )
        if analysis.max_step_s is not None:
            tran.max_step.CopyFrom(Quantity(value=analysis.max_step_s, unit="s"))
        return compile_pb2.Analysis(tran=tran)
    if type(analysis) is Noise and isinstance(analysis, Noise):
        return compile_pb2.Analysis(
            noise=compile_pb2.Noise(
                output=analysis.output,
                source=analysis.source,
                start=Quantity(value=analysis.start_hz, unit="Hz"),
                stop=Quantity(value=analysis.stop_hz, unit="Hz"),
                points_per_decade=analysis.points_per_decade,
            )
        )
    raise ProtocolError(
        f"an analysis of {type(analysis).__name__} planned, where the "
        "API's Op, Dc, Ac, Tran or Noise is"
    )


def simulation_proto(
    simulation: object, readings: Collection[str] = frozenset()
) -> compile_pb2.Simulation:
    """`simulation`, taken as `taken` takes it, as a plan message
    (`compile.proto`'s `Simulation`), ready to cross the process boundary
    to the deck compiler: each of its probes whose path `readings` holds, a
    device's terminal or an instance's port that its fixture's view reads a
    voltage at (`FixtureView.Probe.reading`), among the simulation's
    readings (`Simulation.readings`), each once, in their order, and each
    other among its probes, the nets (proposals/done/names_and_terminals.md,
    step 5)."""
    checked = taken(simulation)
    if not checked.analyses:
        raise ProtocolError("a simulation needs at least one analysis")
    read: list[str] = []
    for probe in checked.probes:
        if probe in readings and probe not in read:
            read.append(probe)
    return compile_pb2.Simulation(
        analyses=[_analysis_proto(analysis) for analysis in checked.analyses],
        probes=[probe for probe in checked.probes if probe not in readings],
        readings=read,
        drives=[
            compile_pb2.Drive(source=found.source, value=found.value)
            for found in checked.drives
        ],
        broken=[] if checked.broken is None else [checked.broken],
    )


def planned_proto(
    simulations: Sequence[object], readings: Collection[str] = frozenset()
) -> protocol_pb2.Planned:
    """`simulations`, one stage of a call's, each taken as `taken` takes it,
    as the plan messages of a `Planned` (`simulation_proto`), each probe
    whose path `readings` holds among its readings, with their names
    (`Planned.names`): none where no simulation is named, else one each,
    empty where one isn't. Raises ProtocolError as `simulation_proto` does,
    and where two simulations have one name."""
    checked = [taken(simulation) for simulation in simulations]
    seen: set[str] = set()
    for found in checked:
        if found.name is None:
            continue
        if found.name in seen:
            raise ProtocolError(f"two simulations of a stage are named {found.name!r}")
        seen.add(found.name)
    planned = protocol_pb2.Planned(
        plans=[simulation_proto(simulation, readings) for simulation in checked]
    )
    if seen:
        planned.names.extend(found.name or "" for found in checked)
    return planned


def _decoded_result(
    analysis: protocol_pb2.AnalysisResult, plots: PlotReader | None
) -> Result:
    """Wraps a decoded `AnalysisResult` in `Result`, translating validation
    errors, a missing reader among them, into `ProtocolError`."""
    try:
        return Result(analysis, plots=plots)
    except ValueError as error:
        raise ProtocolError(str(error)) from None


def results_of(
    simulations: Sequence[protocol_pb2.SimulationResult],
    state: preparation_pb2.WorkflowState | None = None,
    plots: PlotReader | None = None,
) -> Results:
    """The `Results` of an advance or extraction from its decoded
    `SimulationResult`s and search state; every `AnalysisResult` must carry
    its `ground` and name its plot, which `plots` finds, the program's
    results' directories or the vectors that an in-process caller holds in
    memory (`PlotReader`), and each series its vector there, carrying no
    field that `Series` reserves. Raises ProtocolError otherwise (`Result`),
    and where an analysis is given and `plots` isn't; simulations of no
    analysis need no reader."""
    sessions = tuple(
        tuple(_decoded_result(analysis, plots) for analysis in simulation.analyses)
        for simulation in simulations
    )
    return Results(sessions=sessions, state=state_of(state) if state else None)
