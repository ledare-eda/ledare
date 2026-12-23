# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The interface of a measurement type, and what a type plans and reads.

A measurement type is the Python that a kind of measurement needs, and the
only Python of a bench in data (docs/measurement_types.md). It gives
`MeasurementType`'s members, an interface in the manner of a Java
interface, and inherits nothing: what types share is a function that they
call (decisions/specs.md, "`MeasurementType` is an interface, ..."). Its
roles, what an instance binds of its fixture, are fields of its parameters
message whose types are `ledare.Net`, `ledare.Source`, `ledare.Probe` and
`ledare.Terminal` (roles.proto), which `roles` lists, and which it reads
through its `Fixture` (a view of the fixture built by the runner: its
top-module nets, ground net, voltage sources and resolved probes).

`ledare_measurement` (measurement.bzl) builds a type into a program of its
own, which program.py serves: it plans an instance's simulations from its
parameters and fixture view, and extracts its result from decoded results
(`Result`), protos in and out; and of a type that shows (`Shows`), draws
the figure of a result that it extracted, for a spec view.
"""

from __future__ import annotations

import math
import re
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from enum import Enum
from numbers import Integral, Real
from typing import ClassVar, Literal, Protocol, TypeAlias, TypeVar, runtime_checkable

import numpy as np
import numpy.typing as npt
from google.protobuf import unknown_fields
from google.protobuf.message import Message

from ledare.circuit import circuit_pb2
from ledare.spec.measurements import protocol_pb2, roles_pb2
from ledare.spec.measurements.figure_pb2 import Figure

P = TypeVar("P", bound=Message)
R = TypeVar("R", bound=Message, covariant=True)

IntegrationMethod: TypeAlias = Literal["trapezoidal", "gear"]

_SOURCE_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
_NET_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_.\[\]]*")
_MAX_NGSPICE_INT = (1 << 31) - 1
_NOISE_MIN_HZ = 1e-100
_NOISE_MAX_HZ = 1e100
_NOISE_MIN_RELATIVE_SPAN = 1e-12


class RoleError(ValueError):
    """A role that an instance leaves unbound, or binds to what its fixture
    doesn't have of the role's kind."""


class Role(Enum):
    """A kind of role, by the full name of its message (roles.proto)."""

    NET = "ledare.Net"
    SOURCE = "ledare.Source"
    PROBE = "ledare.Probe"
    TERMINAL = "ledare.Terminal"


def roles(parameters: type[Message]) -> dict[str, tuple[Role, bool]]:
    """The roles of a type whose parameters message is `parameters`, its
    fields whose type is a role's message, by their names: each its kind,
    and whether it is repeated, in the fields' order."""
    descriptor = parameters.DESCRIPTOR
    assert descriptor is not None
    kinds = {role.value: role for role in Role}
    found: dict[str, tuple[Role, bool]] = {}
    for item in descriptor.fields:
        if item.message_type is None:
            continue
        role = kinds.get(item.message_type.full_name)
        if role is not None:
            found[item.name] = (role, item.is_repeated)
    return found


@dataclass(frozen=True)
class Op:
    """DC operating point of the fixture as built (or with `Simulation.drives`
    applied). Drive sources through `Simulation.drives`."""


@dataclass(frozen=True)
class Dc:
    """DC sweep of a voltage source's value. `source` is the source's name in
    the fixture, e.g. "VIN"."""

    source: str
    start: float
    stop: float
    step: float


@dataclass(frozen=True)
class Ac:
    """Small-signal AC analysis, logarithmic in frequency."""

    start_hz: float
    stop_hz: float
    points_per_decade: int = 20


@dataclass(frozen=True)
class Tran:
    """Transient analysis. `max_step_s` limits the internal time step.

    `method` selects trapezoidal integration (the default) or Gear. The
    tolerances are the same for every transient, `reltol=1e-3` and
    `trtol=1`: the bound and the method are a type's accuracy controls.
    """

    step_s: float
    stop_s: float
    max_step_s: float | None = None
    method: IntegrationMethod = field(default="trapezoidal", kw_only=True)

    def __post_init__(self) -> None:
        if self.method not in ("trapezoidal", "gear"):
            raise ValueError("integration method must be 'trapezoidal' or 'gear'")


@dataclass(frozen=True)
class Noise:
    """Small-signal noise at `output`, a net of the fixture's own, and
    the same referred to `source`, a voltage source of its own, at the
    fixture's DC operating point, logarithmic in frequency."""

    output: str
    source: str
    start_hz: float
    stop_hz: float
    points_per_decade: int = 20

    MIN_HZ: ClassVar[float] = _NOISE_MIN_HZ
    MAX_HZ: ClassVar[float] = _NOISE_MAX_HZ

    def __post_init__(self) -> None:
        if not isinstance(self.output, str) or _NET_NAME.fullmatch(self.output) is None:
            raise ValueError(f"invalid noise output net name {self.output!r}")
        if (
            not isinstance(self.source, str)
            or _SOURCE_NAME.fullmatch(self.source) is None
        ):
            raise ValueError(f"invalid noise source name {self.source!r}")
        for label, value in (
            ("start_hz", self.start_hz),
            ("stop_hz", self.stop_hz),
        ):
            if isinstance(value, bool) or not isinstance(value, Real):
                raise ValueError(f"noise {label} must be a positive finite real number")
            try:
                number = float(value)
            except OverflowError as error:
                raise ValueError(
                    f"noise {label} must be a positive finite real number"
                ) from error
            if not math.isfinite(number) or not (
                _NOISE_MIN_HZ <= number <= _NOISE_MAX_HZ
            ):
                raise ValueError(
                    f"noise {label} must be a positive finite real number between "
                    f"{_NOISE_MIN_HZ:g} and {_NOISE_MAX_HZ:g} Hz"
                )
            object.__setattr__(self, label, number)
        if self.stop_hz < self.start_hz * (1.0 + _NOISE_MIN_RELATIVE_SPAN):
            raise ValueError(
                f"noise stop_hz ({self.stop_hz}) must exceed start_hz "
                f"({self.start_hz}) by at least a relative span of "
                f"{_NOISE_MIN_RELATIVE_SPAN:g}"
            )
        if isinstance(self.points_per_decade, bool) or not isinstance(
            self.points_per_decade, Integral
        ):
            raise ValueError("noise points_per_decade must be a positive integer")
        points = int(self.points_per_decade)
        if not (1 <= points <= _MAX_NGSPICE_INT):
            raise ValueError(
                f"noise points_per_decade must be between 1 and {_MAX_NGSPICE_INT}"
            )
        object.__setattr__(self, "points_per_decade", points)


Analysis: TypeAlias = Op | Dc | Ac | Tran | Noise


@dataclass(frozen=True, init=False)
class Source:
    """A voltage source of the fixture's own module: its name, its positive
    and negative terminal nets (`p` and `n`), and its value (DC, AC and
    waveform), stored as bytes so that mutating a returned `SourceValue`
    cannot affect the fixture."""

    name: str
    p: str
    n: str
    _value: bytes

    def __init__(
        self,
        name: str,
        p: str,
        n: str,
        value: circuit_pb2.SourceValue,
    ) -> None:
        object.__setattr__(self, "name", name)
        object.__setattr__(self, "p", p)
        object.__setattr__(self, "n", n)
        object.__setattr__(self, "_value", value.SerializeToString(deterministic=True))

    @property
    def value(self) -> circuit_pb2.SourceValue:
        """A copy of the source's value."""
        return circuit_pb2.SourceValue.FromString(self._value)


@dataclass(frozen=True)
class ProbedNet:
    """Where a voltage is read inside the block under test that a
    `ledare.Probe` role binds (`Fixture.probe`), a net, or a device's
    terminal or an instance's port, which a simulation reads where it is
    named (`Fixture.readings`): the instances that hold it, outermost first,
    and its name inside the innermost, a net's, `mid`, or a connection's form,
    `M1.g`, by which a result reads it (`Result.v(net, inside=inside)`)."""

    inside: tuple[str, ...]
    net: str

    @property
    def name(self) -> str:
        """The name by which a type gives its figure, beside the fixture's
        nets': its path inside its outermost instance, `tail` of
        `DUT/tail`, `R1.b` of `DUT/R1.b`, a net whose name holds a dot, and
        `X1/mid` of `DUT/X1/mid`, the same before layout and after it,
        which the checker of benches reads of the path alone
        (ledare/spec/format/check.rs)."""
        return "/".join((*self.inside[1:], self.net))


class Fixture:
    """What a measurement type sees of its fixture (`protocol_pb2.FixtureView`):
    the testbench's own module's nets, its single ground net (`ground`), its
    voltage sources with their terminals and values, and the probes bound by
    the file's calls, already resolved by the runner.

    A type reads it through its roles, `net`, `source`, `probe` and
    `terminal`, which refuse a role that names what the view doesn't have of
    the role's kind.
    """

    def __init__(self, view: protocol_pb2.FixtureView) -> None:
        self._nets: tuple[str, ...] = tuple(view.nets)
        self._nets_set: frozenset[str] = frozenset(self._nets)
        self._ground: str = view.ground
        self._sources: dict[str, Source] = {
            source.name: Source(source.name, source.p, source.n, source.value)
            for source in view.sources
        }
        self._probes: dict[str, ProbedNet] = {
            probe.path: ProbedNet(tuple(probe.inside), probe.net)
            for probe in view.probes
        }
        self._readings: frozenset[str] = frozenset(
            probe.path for probe in view.probes if probe.reading
        )

    @property
    def ground(self) -> str:
        """The name of the testbench's single GROUND port."""
        return self._ground

    @property
    def nets(self) -> tuple[str, ...]:
        """The testbench's own module's nets."""
        return self._nets

    @property
    def readings(self) -> frozenset[str]:
        """The paths of its probes that name a device's terminal or an
        instance's port, whose voltage a simulation reads rather than a net's
        (`FixtureView.Probe.reading`): the program carries each among its
        simulation's readings (`Simulation.readings`), and a type reads it as
        any probe, by `Result.v` (proposals/done/names_and_terminals.md, step
        5)."""
        return self._readings

    def net(self, role: roles_pb2.Net) -> str:
        """The name of the net that `role` binds, a net of the testbench's
        own module; raises RoleError where it has none of the name."""
        if role.name not in self._nets_set:
            raise RoleError(
                f"the fixture has no net {role.name!r} (its nets: "
                f"{', '.join(self._nets)})"
            )
        return role.name

    def source(self, role: roles_pb2.Source) -> Source:
        """The voltage source that `role` binds, an independent voltage
        source of the testbench's own module; raises RoleError where the
        fixture has no voltage source of the name."""
        found = self._sources.get(role.name)
        if found is None:
            raise RoleError(
                f"the fixture has no voltage source {role.name!r} (its voltage "
                f"sources: {', '.join(self._sources)})"
            )
        return found

    def probe(self, role: roles_pb2.Probe) -> ProbedNet:
        """The resolved net, device's terminal or instance's port inside an
        instance of the testbench that `role` names by its path, `DUT/tail`
        or `DUT/M1.g`. Raises RoleError where the path is not of an
        instance and what is inside it or wasn't resolved into the
        fixture's view."""
        if "/" not in role.name:
            raise RoleError(
                f"the probe {role.name!r} isn't a path of an instance and a net "
                "inside it, as DUT/tail"
            )
        found = self._probes.get(role.name)
        if found is None:
            known = ", ".join(sorted(self._probes))
            raise RoleError(
                f"the fixture has no resolved probe {role.name!r} (its probes: {known})"
            )
        return found

    def terminal(self, role: roles_pb2.Terminal) -> str:
        """The path of the terminal that `role` names, `DUT/M11.g`: the
        instances that hold a MOSFET, joined by a slash, and the device's
        name and the terminal's joined by a dot, at which a simulation breaks
        a loop (`Simulation.broken`). The view holds none of the block's
        devices: the runner's planning found the terminal in the block's
        schematic before any type ran (ledare/sim/compile/terminal.rs).
        Raises RoleError where the path isn't of that form."""
        *inside, last = role.name.split("/")
        device, dot, pin = last.partition(".")
        if not inside or not all(inside) or not device or not dot or not pin:
            raise RoleError(
                f"the terminal {role.name!r} isn't a path of an instance and a "
                "device's terminal inside it, as DUT/M11.g"
            )
        return role.name


@dataclass(frozen=True, init=False)
class Drive:
    """A source of the fixture that one simulation drives otherwise than
    the fixture does: its element's name, or the `ledare.Source` role that
    binds it, and its value in that simulation, DC, AC and waveform alike,
    as circuit.proto's `SourceValue` holds an element's, which replaces the
    fixture's. Made with `drive`; it holds the value's bytes, so that what
    made it can't change it after."""

    source: str
    _value: bytes

    def __init__(
        self, source: str | roles_pb2.Source, value: circuit_pb2.SourceValue
    ) -> None:
        name = source.name if isinstance(source, roles_pb2.Source) else source
        object.__setattr__(self, "source", name)
        object.__setattr__(self, "_value", value.SerializeToString(deterministic=True))

    @property
    def value(self) -> circuit_pb2.SourceValue:
        """A copy of the value."""
        return circuit_pb2.SourceValue.FromString(self._value)


def drive(
    source: str | roles_pb2.Source,
    dc: float = 0,
    *,
    ac: float = 0,
    ac_phase_degrees: float = 0,
    transient: circuit_pb2.Pulse
    | circuit_pb2.Sine
    | Sequence[tuple[float, float]]
    | None = None,
) -> Drive:
    """`source` driven at `dc`, `ac` and `transient`, making a
    `circuit_pb2.SourceValue`: a `Pulse`, a `Sine`, or piecewise linear
    `(time_s, volts)` points."""
    value = circuit_pb2.SourceValue(
        dc=dc, ac_magnitude=ac, ac_phase_degrees=ac_phase_degrees
    )
    if isinstance(transient, circuit_pb2.Pulse):
        value.pulse.CopyFrom(transient)
    elif isinstance(transient, circuit_pb2.Sine):
        value.sine.CopyFrom(transient)
    elif transient is not None:
        for time_s, level in transient:
            value.pwl.points.add(time_s=time_s, value=level)
    return Drive(source, value)


@dataclass(frozen=True)
class Simulation:
    """A simulation that a type plans: its analyses, in their order, each
    one of the API's `Op`, `Dc`, `Ac`, `Tran` or `Noise`, the nets inside
    the fixture's instances that it saves (`probes`, as "DUT/mid"), and the
    sources that it drives otherwise than the fixture (`drives`), each once,
    as the stages of a comparator's search drive its inputs' sources with
    each stage's differences. The program takes a copy of it as the plan
    returns (protocol.py, `taken`).

    `broken` is the terminal at which it breaks a loop, as `Fixture.terminal`
    gives one, `DUT/M11.g`, or None. A simulation that breaks one runs one
    `Ac` analysis and saves no probe: the framework injects at the break
    twice and gives the loop gain there, T, as its result's `Result.broken`
    (decisions/netlists_and_simulation.md, "A break moves a device's
    terminal onto a node of its own, ...").

    `name`, optional, says what the simulation is, as "code 7" or
    "level 3.06 V": its place among the call's simulations doesn't, and the
    type alone knows what it chose it to be. A name is unique among the
    simulations that one stage of a call plans, which the program holds,
    and isn't empty. It travels with the stage's simulations to their
    readers and is in no deck and no request, so naming a simulation
    simulates nothing again."""

    analyses: tuple[Analysis, ...]
    probes: tuple[str, ...] = ()
    drives: tuple[Drive, ...] = ()
    broken: str | None = None
    name: str | None = None


@dataclass(frozen=True)
class Step:
    """A stage of a search of several stages: its simulations, and the
    state that its next advance, or its extraction, is given."""

    simulations: tuple[Simulation, ...]
    state: Message


@dataclass(frozen=True)
class Done:
    """A search's end: its last state, which its extraction reads."""

    state: Message


# What a plan gives: a simulation, several, or a search's first stage.
Plan: TypeAlias = Simulation | tuple[Simulation, ...] | Step


def _values(
    real: npt.NDArray[np.float64], imag: npt.NDArray[np.float64]
) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
    """A read-only array of a vector's parts: complex where it has an
    imaginary part."""
    if imag.size:
        # `real + 1j * imag`, as rawfile.py's reader made a complex value,
        # whose bits decode_test holds this to on signed zeros and NaNs.
        values: npt.NDArray[np.float64] | npt.NDArray[np.complex128] = real + 1j * imag
    else:
        values = real
    values.setflags(write=False)
    return values


class PlotVectors(Protocol):
    """An analysis's plot as a `PlotReader` gives it: its points, which its
    result states, and its vectors by their positions."""

    @property
    def points(self) -> int:
        """Each vector's length, as its result states it."""
        ...

    def vector(self, index: int) -> tuple[bytes, bytes]:
        """The values of its vector at `index`: its real part's bytes, and
        its imaginary part's of a complex plot, or no bytes of a real one,
        each value a native-endian float64. Raises ValueError for what the
        data holds wrongly, and OSError for what the machine fails to
        give."""
        ...


class PlotReader(Protocol):
    """What finds the plots that analysis results name
    (`protocol_pb2.Plot`), which `Result` reads through, and `results_of`
    and `program.respond` take: the measurement API's file reader,
    `_plots.Plots`, of the results' directories of a program's command line,
    a session's directory by its name, as the runner gives a type's program
    them; or its memory reader, `_plots.MemoryPlots`, of the vectors that a
    caller in the type's own process read of a session's files before it
    removed them, which the framework's in-process callers give. Neither is
    a type's to name (decisions/specs.md, "A type's modules are block code,
    ...")."""

    @property
    def in_place(self) -> bool:
        """Whether two plots of one reference hold the same values, as of
        files kept as they are or of memory, so that two results that name
        one plot alike are equal without reading it."""
        ...

    def plot(self, set: str, session: str, file: str, points: int) -> PlotVectors:
        """The plot that a result names, of its session `session` of the
        set of models `set`, unread. Raises ValueError where a name isn't
        one directory entry's."""
        ...

    def failure(self) -> str | None:
        """The machine's failure that a read of a plot met, whatever the
        type did with it, which fails the program; none where none did."""
        ...


def _vector_array(
    plot: PlotVectors, series: protocol_pb2.Series
) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
    """The values of the vector of `plot` that `series` names, as a
    read-only numpy array; raises ValueError for what the plot holds wrongly
    and OSError for what the filesystem fails to give."""
    real, imag = plot.vector(series.vector)
    return _values(
        np.frombuffer(real, dtype=np.float64), np.frombuffer(imag, dtype=np.float64)
    )


def _voltage_key(net: str, inside: Sequence[str] = ()) -> str:
    """The lowercased ngspice voltage vector interior that `Result.v`
    resolves `(net, inside)` to, preserving case-insensitive reads and the
    boundary between nested instances and dotted net names."""
    return ".".join([*(f"x{instance}" for instance in inside), net]).lower()


class Result:
    """The decoded vectors of one analysis (`protocol_pb2.AnalysisResult`),
    converting each series to a cached read-only numpy array lazily on
    first read.

    Nets are those of the testbench's top module; nets inside instances are
    given with the path of instance names, e.g. `v("mid", inside=["DUT"])`,
    and must have been named in the simulation's `probes` ("DUT/mid").
    Currents are of the testbench's voltage sources, by their name.
    `AnalysisResult.ground` is required and returns read-only zeros without
    a stored vector. Of a simulation that breaks a loop, `broken` is the
    loop gain at the break, T, which the result carries by its values, as no
    plot holds it, and the result has no net's, source's or probe's series.

    The analysis names its plot (`AnalysisResult.plot`), and each series its
    vector there, which `plots` finds (`PlotReader`): of the results'
    directories of the program, the plot is opened when a value is first
    read, once for this result (another result that names the same plot
    opens it on its own), and read a vector at a time; of memory, each
    vector is given as its reader holds it. It refuses, in this order: a
    series that carries a field that `Series` reserves, the first such of
    the message, whatever else it holds, as a message of an older Ledare
    that held its values there does (`_refuse_reserved`); a result that
    names no ground or no plot; a series that names no vector; a loop gain
    at a break of other counts of real and imaginary parts than the plot's
    points; and then no reader, `plots` None. Its length is the points that
    the result states, which its plot is held to as it is read, so that
    `repr` and the ground's zeros trust them and read nothing. It reads a
    copy of the message taken as it is made, so that a change to the
    caller's message after changes neither what it reads nor what it
    compares.

    Two results are equal where their shapes and their values are
    (`_equal`): their ground, the presence of each series, the names and
    order of their nets, sources and probes, and whatever else their
    messages hold but their plots, vectors and loop gain's values, as
    protobuf compares it; and their values, a loop gain's at a break among
    them, bit for bit, whichever reader gives them, so that NaNs of the same
    bits are equal and zeros of other signs are not. Two with alike messages
    and loop gains of equal readers whose plots keep their values
    (`PlotReader.in_place`: of directories read in place, or of one reader
    of memory, never of directories read by copies) are equal without
    reading them; otherwise their values are read of their plots, so that
    their errors are raised.
    """

    def __init__(
        self,
        message: protocol_pb2.AnalysisResult,
        *,
        plots: PlotReader | None = None,
    ) -> None:
        # The message as it is now, which holds no value and so is small:
        # its plot is taken now, so that a change to the caller's message
        # after can't make what it compares disagree with what it reads.
        taken = protocol_pb2.AnalysisResult()
        taken.CopyFrom(message)
        message = taken
        named = _named_series(message)
        for what, series in named:
            _refuse_reserved(series, what)
        if not message.ground:
            raise ValueError("an analysis result names no ground")
        if not message.HasField("plot"):
            raise ValueError("an analysis result names no plot")
        for what, series in named:
            if not series.HasField("vector"):
                raise ValueError(
                    f"{what} names no vector of its analysis result's plot"
                )
        if message.HasField("broken"):
            counts = (len(message.broken.real), len(message.broken.imaginary))
            if counts != (message.plot.points, message.plot.points):
                raise ValueError(
                    f"an analysis result's loop gain at a break has {counts[0]} "
                    f"real parts and {counts[1]} imaginary ones, where its plot "
                    f"has {message.plot.points} points"
                )
        if plots is None:
            raise ValueError(
                "an analysis result names its plot, and no reader of plots was "
                "given to read it"
            )
        voltages: dict[str, protocol_pb2.Series] = {
            _voltage_key(entry.name): entry.values for entry in message.voltages
        }
        # A reading's terms, each its series, none of the ground's, and its
        # weight, by the key that `v` reads it by.
        readings: dict[str, tuple[tuple[protocol_pb2.Series | None, float], ...]] = {}
        for probe in message.probes:
            key = _voltage_key(probe.net, probe.inside)
            if probe.terms:
                readings[key] = tuple(
                    (term.values if term.HasField("values") else None, term.weight)
                    for term in probe.terms
                )
            else:
                voltages[key] = probe.values
        currents: dict[str, protocol_pb2.Series] = {
            entry.name.lower(): entry.values for entry in message.currents
        }
        place = message.plot
        self._plots = plots
        self._plot = plots.plot(place.set, place.session, place.file, place.points)
        self._message = message
        self._ground = message.ground
        self._voltages = voltages
        self._readings = readings
        self._currents = currents
        self._x: npt.NDArray[np.float64] | None = None
        self._zeros: npt.NDArray[np.float64] | None = None
        self._onoise: npt.NDArray[np.float64] | None = None
        self._inoise: npt.NDArray[np.float64] | None = None
        self._broken: npt.NDArray[np.complex128] | None = None
        self._voltage_arrays: dict[
            str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]
        ] = {}
        self._current_arrays: dict[
            str, npt.NDArray[np.float64] | npt.NDArray[np.complex128]
        ] = {}

    @property
    def _points(self) -> int:
        """Each series' length: the points that the result states."""
        return self._plot.points

    def __repr__(self) -> str:
        return f"Result(points={self._points})"

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, Result):
            return NotImplemented
        return _equal(self, other)

    def _parts(self, series: protocol_pb2.Series) -> tuple[bytes, bytes]:
        """`series`' values as its real and its imaginary parts' bytes, each
        value a native-endian float64, of its vector of the plot, which is
        opened where this is its first read."""
        real, imaginary = self._plot.vector(series.vector)
        return bytes(real), bytes(imaginary)

    def _array(
        self, series: protocol_pb2.Series
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """`series`' values, of its vector of the plot."""
        return _vector_array(self._plot, series)

    @property
    def x(self) -> npt.NDArray[np.float64]:
        """The swept variable: time, frequency or the DC sweep value."""
        if self._x is None:
            # The real part of the sweep's `real + 1j * imag` of a complex
            # plot, as rawfile.py's reader made it (decode_test holds its
            # bits).
            array = np.real(self._array(self._message.sweep)).astype(np.float64)
            array.setflags(write=False)
            self._x = array
        return self._x

    def v(
        self, net: str, inside: Sequence[str] = ()
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The voltage of a net, or of a probe that reads a device's terminal
        or an instance's port, the weighted sum of the nodes that it reads
        (`_weighted`), by the instances and the part's pin of its path, `v("M1.g",
        inside=["DUT"])`. Complex for AC analyses."""
        if not inside and net.lower() == self._ground.lower():
            if self._zeros is None:
                zeros = np.zeros(self._points, dtype=np.float64)
                zeros.setflags(write=False)
                self._zeros = zeros
            return self._zeros
        key = _voltage_key(net, inside)
        cached = self._voltage_arrays.get(key)
        if cached is not None:
            return cached
        terms = self._readings.get(key)
        if terms is not None:
            weighted = self._weighted(terms)
            self._voltage_arrays[key] = weighted
            return weighted
        series = self._voltages.get(key)
        if series is None:
            known = ", ".join(
                sorted(f"v({name})" for name in (*self._voltages, *self._readings))
            )
            raise KeyError(
                f"no vector {f'v({key})'!r} in the results (they have: {known}); nets "
                "inside instances must be named in the simulation's probes"
            )
        array = self._array(series)
        self._voltage_arrays[key] = array
        return array

    def _weighted(
        self, terms: tuple[tuple[protocol_pb2.Series | None, float], ...]
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """A reading's voltage: the weighted sum of its terms' vectors, in
        their order, each part apart, as a plot's real and imaginary parts
        are read (`_values`), each vector times its weight and summed from
        the first term that has one, so that a reading of one node of weight
        1 is that node's voltage bit for bit; a term of the testbench's
        ground, of no vector, is 0 V, which keeps its weight and adds
        nothing, and a reading of the ground alone is zeros. Its bit parity
        with a reader in Rust that sums the parts alike is of the summed real
        and imaginary parts, before they are made complex: the complex array
        that `_values` makes of them, `real + 1j * imag`, as rawfile.py's
        reader made a plot's, turns an imaginary part of `-0.0` into `+0.0`,
        a legacy of that reader, where the parts keep its sign."""
        real: npt.NDArray[np.float64] | None = None
        imaginary: npt.NDArray[np.float64] | None = None
        for series, weight in terms:
            if series is None:
                continue
            real_bytes, imaginary_bytes = self._plot.vector(series.vector)
            part = weight * np.frombuffer(real_bytes, dtype=np.float64)
            real = part if real is None else real + part
            if imaginary_bytes:
                other = weight * np.frombuffer(imaginary_bytes, dtype=np.float64)
                imaginary = other if imaginary is None else imaginary + other
        if real is None:
            zeros = np.zeros(self._points, dtype=np.float64)
            zeros.setflags(write=False)
            return zeros
        return _values(
            real, imaginary if imaginary is not None else np.empty(0, dtype=np.float64)
        )

    def i(self, source: str) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The current through voltage source `source`, from p through the
        source to n."""
        key = source.lower()
        cached = self._current_arrays.get(key)
        if cached is not None:
            return cached
        series = self._currents.get(key)
        if series is None:
            known = ", ".join(sorted(f"i(v{name})" for name in self._currents))
            raise KeyError(
                f"no vector {f'i(v{source})'!r} in the results (they have: {known})"
            )
        array = self._array(series)
        self._current_arrays[key] = array
        return array

    def scalar_v(self, net: str, inside: Sequence[str] = ()) -> float:
        """The voltage of a net in an operating point analysis."""
        return float(np.real(self.v(net, inside))[0])

    def scalar_i(self, source: str) -> float:
        """The current through a source in an operating point analysis."""
        return float(np.real(self.i(source))[0])

    @property
    def onoise(self) -> npt.NDArray[np.float64]:
        """The output noise spectral density of a noise analysis, in V/sqrt(Hz)."""
        if self._onoise is None:
            if not self._message.HasField("output_noise"):
                raise KeyError("no output_noise spectrum in the results")
            array = np.real(self._array(self._message.output_noise)).astype(np.float64)
            array.setflags(write=False)
            self._onoise = array
        return self._onoise

    @property
    def inoise(self) -> npt.NDArray[np.float64]:
        """The input-referred noise spectral density of a noise analysis,
        in V/sqrt(Hz)."""
        if self._inoise is None:
            if not self._message.HasField("input_noise"):
                raise KeyError("no input_noise spectrum in the results")
            array = np.real(self._array(self._message.input_noise)).astype(np.float64)
            array.setflags(write=False)
            self._inoise = array
        return self._inoise

    @property
    def broken(self) -> npt.NDArray[np.complex128]:
        """The loop gain at the break of a simulation that breaks a loop
        (`Simulation.broken`), T, at each of `x`'s frequencies: the
        framework's, by Tian's method of its two AC runs, which the result
        carries by its values (`AnalysisResult.broken`), `real + 1j * imag`
        as a plot's complex vector reads. Raises KeyError of a result of a
        simulation that breaks no loop."""
        if self._broken is None:
            if not self._message.HasField("broken"):
                raise KeyError(
                    "no loop gain at a break in the results: its simulation "
                    "breaks no loop"
                )
            computed = self._message.broken
            array = np.asarray(computed.real, dtype=np.float64) + 1j * np.asarray(
                computed.imaginary, dtype=np.float64
            )
            array.setflags(write=False)
            self._broken = array
        return self._broken


# The numbers of the fields that protocol.proto's `Series` reserves, in which
# an older Ledare held a series' values, so that they reach this one as
# fields that it doesn't know.
_RESERVED = frozenset((1, 2))


def _named_series(
    message: protocol_pb2.AnalysisResult,
) -> list[tuple[str, protocol_pb2.Series]]:
    """Every series that `message` names, each by what it is of, in the
    order in which `Result` checks them: its sweep, set or not, its nets',
    its probes', its sources' and its noise spectra's where it has them."""
    found = [("sweep", message.sweep)]
    found += [(f"voltage {entry.name!r}", entry.values) for entry in message.voltages]
    for probe in message.probes:
        key = _voltage_key(probe.net, probe.inside)
        if probe.terms:
            found += [
                (f"probe {key!r}'s node {at}", term.values)
                for at, term in enumerate(probe.terms)
                if term.HasField("values")
            ]
        else:
            found.append((f"probe {key!r}", probe.values))
    found += [(f"current {entry.name!r}", entry.values) for entry in message.currents]
    for spectrum in ("output_noise", "input_noise"):
        if message.HasField(spectrum):
            found.append((spectrum, getattr(message, spectrum)))
    return found


def _refuse_reserved(series: protocol_pb2.Series, what: str) -> None:
    """Raises ValueError where `series` carries a field that `Series`
    reserves, whatever else it holds or names."""
    found = sorted(
        {field.field_number for field in unknown_fields.UnknownFieldSet(series)}
        & _RESERVED
    )
    if found:
        numbers = " and ".join(str(number) for number in found)
        raise ValueError(
            f"{what} carries field{'s' if len(found) > 1 else ''} {numbers} of "
            "Series, which it reserves: an older Ledare held a series' values "
            "there, which Ledare no longer reads; a result names its plot, and "
            "each series its vector there"
        )


def _series_of(message: protocol_pb2.AnalysisResult) -> list[protocol_pb2.Series]:
    """Every series that `message` has, in its fields' order: its sweep, its
    nets', its sources', its probes' and its noise spectra's."""
    found = [message.sweep] if message.HasField("sweep") else []
    found += [entry.values for entry in message.voltages if entry.HasField("values")]
    found += [entry.values for entry in message.currents if entry.HasField("values")]
    for probe in message.probes:
        if probe.HasField("values"):
            found.append(probe.values)
        found += [term.values for term in probe.terms if term.HasField("values")]
    for spectrum in ("output_noise", "input_noise"):
        if message.HasField(spectrum):
            found.append(getattr(message, spectrum))
    return found


def _shape(message: protocol_pb2.AnalysisResult) -> protocol_pb2.AnalysisResult:
    """`message` but its plot, the vectors that its series name and the
    values of its loop gain at a break: each series that it has kept, and
    the loop gain where it has one, so that it stays present in its parent
    and keeps whatever else it holds, as fields that this program doesn't
    know, which protobuf compares too."""
    found = protocol_pb2.AnalysisResult()
    found.CopyFrom(message)
    found.ClearField("plot")
    for series in _series_of(found):
        series.ClearField("vector")
    if found.HasField("broken"):
        found.broken.ClearField("real")
        found.broken.ClearField("imaginary")
    return found


def _computed(message: protocol_pb2.AnalysisResult) -> tuple[bytes, bytes] | None:
    """The bytes of the real and the imaginary parts of `message`'s loop
    gain at a break, each a native-endian float64, which compare bit for
    bit as a plot's values do; None where it has none."""
    if not message.HasField("broken"):
        return None
    return (
        np.asarray(message.broken.real, dtype=np.float64).tobytes(),
        np.asarray(message.broken.imaginary, dtype=np.float64).tobytes(),
    )


def _equal(first: Result, second: Result) -> bool:
    """Whether `first` and `second` are equal: where their loop gains at a
    break are, bit for bit (`_computed`), their shapes are, as protobuf
    compares them (`_shape`), and each series' values' bytes are, bit for
    bit, read of its plot. A result and itself, and two with alike messages
    of equal readers whose plots keep their values (`PlotReader.in_place`:
    of directories whose files are kept as they are, or one memory reader),
    are so without a read: of directories read by copies, two results of one
    reference may have copied a file that changed between them, so those are
    compared as any others."""
    if first is second:
        return True
    # A loop gain's values are the message's own, which protobuf would
    # compare as numbers, NaNs unequal and zeros of either sign equal.
    if _computed(first._message) != _computed(second._message):
        return False
    if (
        first._message == second._message
        and first._plots == second._plots
        and first._plots.in_place
        and second._plots.in_place
    ):
        return True
    if _shape(first._message) != _shape(second._message):
        return False
    return all(
        first._parts(one) == second._parts(other)
        for one, other in zip(
            _series_of(first._message), _series_of(second._message), strict=True
        )
    )


@dataclass(frozen=True)
class Results:
    """The results of an instance's last stage: each of its simulations',
    in its plan's order, as each analysis's `Result`, in its order; and of
    a search, its last state."""

    sessions: tuple[tuple[Result, ...], ...]
    state: Message | None = None


class MeasurementType(Protocol[P, R]):
    """A kind of measurement: what a type gives, and nothing that it
    inherits.

    `parameters` is its parameters message, whose quantities state their
    dimensions and whose role fields (`roles`) are its interface, and
    `result` its result message. `plan` gives an instance's simulations on
    `fixture`, of a search its first `Step`; `extract` its result from
    their results, leaving unset a figure that it can't find, as a crossing
    that never comes, and raising for a result that it can't read at all."""

    @property
    def parameters(self) -> type[P]: ...

    @property
    def result(self) -> type[R]: ...

    def plan(self, parameters: P, fixture: Fixture) -> Plan: ...

    def extract(self, parameters: P, fixture: Fixture, results: Results) -> R: ...


@runtime_checkable
class Shows(Protocol):
    """A type that shows the figure that it judges of a call's result:
    `show` is given what `extract` was, and the result that it gave, and
    builds the figure (figure.py) of what `extract` reads, of its own
    parameters' and result's types, with the points
    that the result's fields are, where each lies on an axis, and how it
    is read, in a sentence. It shares its computation with `extract`, so
    that what it shows is what was judged. No check calls it; a spec view
    does (decisions/specs.md, "A measurement type shows the figure that it
    judges, ...")."""

    def show(
        self, parameters: Message, fixture: Fixture, results: Results, result: Message
    ) -> Figure: ...


@runtime_checkable
class Search(MeasurementType[P, R], Protocol):
    """A type that searches over several stages: its plan gives its first
    `Step`, and `advance` the next from the last's results, or `Done`, in
    at most `max_stages` stages, its plan's the first. Its description
    states the limit (program.py, `describe`), which the program holds
    each advance to, and the runner too."""

    @property
    def max_stages(self) -> int: ...

    def advance(
        self, parameters: P, fixture: Fixture, results: Results
    ) -> Step | Done: ...


def bound_roles(parameters: Message, fixture: Fixture) -> Mapping[str, tuple[str, ...]]:
    """The names that `parameters`' roles bind, each checked against
    `fixture` (`Fixture.net`, `Fixture.source`, `Fixture.probe`,
    `Fixture.terminal`), by role; raises RoleError for a role that is
    unbound, a singular one that is unset, or one that names what the
    fixture doesn't have of its kind."""
    bound: dict[str, tuple[str, ...]] = {}
    for name, (role, repeated) in roles(type(parameters)).items():
        values = (
            list(getattr(parameters, name))
            if repeated
            else ([getattr(parameters, name)] if parameters.HasField(name) else [])
        )
        if not repeated and not values:
            raise RoleError(f"the role {name} is unbound")
        names: list[str] = []
        for value in values:
            try:
                match role:
                    case Role.NET:
                        names.append(fixture.net(value))
                    case Role.SOURCE:
                        fixture.source(value)
                        names.append(value.name)
                    case Role.PROBE:
                        fixture.probe(value)
                        names.append(value.name)
                    case Role.TERMINAL:
                        names.append(fixture.terminal(value))
            except RoleError as error:
                raise RoleError(f"the role {name}: {error}") from None
        bound[name] = tuple(names)
    return bound
