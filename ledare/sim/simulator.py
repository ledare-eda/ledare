# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Runs testbenches in ngspice.

Analyses and Result are the block-facing types. Declared bench preparation
uses the framework-owned `_Simulator` to compile a canonical SessionRequest;
the independent kernel executes it in a separate Bazel action. Framework
numerical tests can also execute the private solver directly, with a bounded
in-process session cache.

Results hold the voltages of the testbench's nets and the currents of its
voltage sources; nets inside instances only if they are asked for (`probes`).
Saving every node would make post-layout simulations, whose extracted
netlists have a node per piece of wire, take gigabytes.

Every deck also captures an operating point once for each seed, after the
seed's analyses (`_captured`): the DC solution with every source at its DC
value, which saves the nets inside the testbench's instances too
(`<seed>_op.raw`), its devices' quantities as ngspice lists them
(`<seed>_devices.show`), and after each `Noise` analysis the totals of each
device that isn't an extraction's parasitic (`<seed>_<i>_noise.raw`), whose
names come of the PDK's file of its subcircuit cells' devices
(`cell_devices`), for views of the results; a capture whose solve fails
writes a marker of none and fails no session. Nothing in Ledare reads them
yet (docs/simulations.md, "What every simulation keeps of its operating
point").

A probe is the path of instances to a net, `DUT.X1.mid`, the same before and
after layout: an extracted netlist names the nets inside the blocks of the
layout as ngspice does when it flattens the schematic (`XX1.mid`; see
ledare/layout/names.py).

A simulator may have a gradient across the die (`_Simulator.gradient`),
which shifts each finger of the testbench's blocks that have the places of
their fingers (`Block.places`) by where it is (see gradient.py). The
netlist of an extracted block that has the scale of Ledare's estimate of
each finger's stress (`Block.stress_scale`) writes it on each of its
MOSFETs' instances (see stress.py).
"""

from __future__ import annotations

import functools
import hashlib
import itertools
import math
import re
import threading
from collections import OrderedDict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field
from numbers import Integral, Real
from pathlib import Path
from types import MappingProxyType
from typing import ClassVar, Literal, Protocol, assert_never

import numpy as np
import numpy.typing as npt
from python.runfiles import runfiles

from ledare import runfiles as ledare_runfiles
from ledare.circuit import canonical, circuit_pb2
from ledare.circuit import devices as circuit_devices
from ledare.pdk import cell_devices_pb2, pdk_pb2, section_files, stress_estimates
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.sim import (
    kernel,
    netlister,
    rawfile,
    readback,
    session_cache,
    session_pb2,
    spice_writer,
)
from ledare.sim.gradient import Gradient, Place
from ledare.sim.mismatch import SIGN, Dealer, Estimated, Unit
from ledare.sim.tolerances import (
    DEFAULT_RELTOL_OPTION,
    DEFAULT_VNTOL_OPTION,
    GRADIENT_STATIC_OPTIONS,
    STATIC_RELTOL_OPTION,
)

_NGSPICE = "third_party/ngspice/ngspice"
_SOURCE_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")
_NET_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_.\[\]]*")
_NOISE_VECTORS = (
    "onoise_spectrum",
    "inoise_spectrum",
    "onoise_total",
    "inoise_total",
)
_MAX_NGSPICE_INT = (1 << 31) - 1
# What every deck lists of its devices at its operating point, by ngspice's
# device letters and its names of their quantities: every MOSFET, diode,
# behavioural source (a PDK resistor's body), voltage and current source,
# controlled source and inductor. Never `r` or `c`, which would list every
# piece of an extracted netlist's wiring.
_LISTED = (
    "m : id vgs vds vbs vth vdsat gm gds gmbs cgg cgs cgd , d : id vd gd cd , "
    "b : i v , v : i , i : v , e : i v , g : i v , l : i"
)
# Names a `save` line of the capture holds at most: in a deck of a Noise
# analysis, ngspice saved every vector, the spectra's too, for one `save`
# line of 1,000 names (980 kept what they named), where lines of 40 keep
# what they name, whatever their number.
_SAVED_PER_LINE = 40
# The longest name that the capture saves, in characters, as `save` writes
# it (`v(xdut.mid)`): ngspice aborts, "buffer overflow detected", on a
# saved name of 515 characters or more, which its frontend copies into
# buffers of 512 (`BSIZE_SP`, outitf.c's `name_eq`), and saved one of 514.
# A longer net or device is left out of the capture; the analyses run as
# they would without it. With 40 names a line, no line of it is above some
# 20,000 characters, where ngspice read lines of 40,000.
_SAVED_LONGEST = 500
# What the capture's `op` writes of ngspice's messages, in the session's
# directory and among none of its outputs, so that one that fails, as
# where no Newton iteration from the circuit's DC values converges, prints
# none of the errors by which the kernel fails a session (ledare/sim/solver,
# `reported_error`).
_CAPTURE_LOG = "ledare_capture.log"
# The plot of a noise analysis's totals, which the spectra's precedes.
_NOISE_TOTALS = "integrated noise"
# Bounds on a Noise sweep's frequencies: far from float64 underflow/overflow
# (ngspice overflows its decade step near 1e308 and loops indefinitely), and a
# relative span wide enough that ngspice's decimal parser (which can differ by
# a few ULPs from IEEE-754) always sees a band and creates both noise plots so
# `setplot previous` selects the spectra plot.
_NOISE_MIN_HZ = 1e-100
_NOISE_MAX_HZ = 1e100
_NOISE_MIN_RELATIVE_SPAN = 1e-12


IntegrationMethod = Literal["trapezoidal", "gear"]


def _number(value: float) -> str:
    """A number as SPICE text; also for numpy scalars, whose repr is not."""
    return repr(float(value))


SimulationError = kernel.SimulationError


@dataclass(frozen=True)
class Op:
    """DC operating point, optionally updating independent sources first.

    `sources` maps exact top-level schematic names to finite DC values in
    volts or amperes. Updates leave AC and transient waveforms intact and
    persist for subsequent analyses in this seed. Omitted sources keep
    their current values. Each Monte Carlo seed starts from the schematic
    values and replays the analyses; separate runs start afresh too.
    """

    sources: Mapping[str, float] = field(default_factory=dict, kw_only=True)

    def __post_init__(self) -> None:
        if not isinstance(self.sources, Mapping):
            raise ValueError(
                "operating point sources must be a mapping of names to values"
            )
        sources: dict[str, float] = {}
        names: dict[str, str] = {}
        for name, value in self.sources.items():
            if not isinstance(name, str) or _SOURCE_NAME.fullmatch(name) is None:
                raise ValueError(f"invalid operating point source name {name!r}")
            other = names.setdefault(name.lower(), name)
            if other != name:
                raise ValueError(
                    f"source names {other!r} and {name!r} differ only in case, "
                    "which SPICE does not distinguish"
                )
            if isinstance(value, bool) or not isinstance(value, Real):
                raise ValueError(f"source {name!r} needs a finite real DC value")
            try:
                number = float(value)
            except OverflowError as error:
                raise ValueError(
                    f"source {name!r} needs a finite real DC value"
                ) from error
            if not math.isfinite(number):
                raise ValueError(f"source {name!r} needs a finite real DC value")
            sources[name] = number
        # A frozen dataclass alone would still expose the caller's mutable
        # dict. Copy and normalize values before making the snapshot read-only.
        object.__setattr__(
            self, "sources", MappingProxyType(dict(sorted(sources.items())))
        )

    def __hash__(self) -> int:
        return hash(tuple(self.sources.items()))

    def command(self) -> str:
        return f"{STATIC_RELTOL_OPTION}\nop"

    plot_prefix = "operating point"


@dataclass(frozen=True)
class Dc:
    """DC sweep of a source's value. `source` is the source's name in the
    testbench, e.g. "VIN"."""

    source: str
    start: float
    stop: float
    step: float

    def command(self) -> str:
        return (
            f"{STATIC_RELTOL_OPTION}\ndc V{self.source} {_number(self.start)} "
            f"{_number(self.stop)} {_number(self.step)}"
        )

    plot_prefix = "dc transfer characteristic"


@dataclass(frozen=True)
class Ac:
    """Small-signal AC analysis, logarithmic in frequency."""

    start_hz: float
    stop_hz: float
    points_per_decade: int = 20

    def command(self) -> str:
        return (
            f"{DEFAULT_RELTOL_OPTION}\nac dec {int(self.points_per_decade)} "
            f"{_number(self.start_hz)} {_number(self.stop_hz)}"
        )

    plot_prefix = "ac analysis"


@dataclass(frozen=True)
class Tran:
    """Transient analysis. `max_step_s` limits the internal time step.

    `method` selects trapezoidal integration (the default) or Gear.
    """

    step_s: float
    stop_s: float
    max_step_s: float | None = None
    method: IntegrationMethod = field(default="trapezoidal", kw_only=True)

    def __post_init__(self) -> None:
        if self.method not in ("trapezoidal", "gear"):
            raise ValueError("integration method must be 'trapezoidal' or 'gear'")

    def command(self) -> str:
        command = f"tran {_number(self.step_s)} {_number(self.stop_s)}"
        if self.max_step_s is not None:
            command += f" 0 {_number(self.max_step_s)}"
        # ngspice's method option persists across analyses. Select it for
        # every transient, including defaults and after mc_source.
        method = "trap" if self.method == "trapezoidal" else "gear"
        return f"{DEFAULT_RELTOL_OPTION}\noption method={method}\n{command}"

    plot_prefix = "transient analysis"


@dataclass(frozen=True)
class Noise:
    """Small-signal noise at `output`, a net of the testbench's own, and
    the same referred to `source`, a voltage source of its own, at the
    testbench's DC operating point, logarithmic in frequency."""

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

    def command(self) -> str:
        # ngspice 47 refuses noise on KLU (`option sparse` before and
        # `option klu` after switch the solver within a session) and creates
        # two plots, the totals' last, so `setplot previous` selects the
        # spectra's for the `write` that follows. `unset sqrnoise` ensures
        # amplitude spectral density in V/sqrt(Hz) even if a PDK's spiceinit
        # sets `sqrnoise`. The last 1, points per summary, gives the totals
        # each device's contribution, which the deck saves of the devices
        # that aren't an extraction's parasitics (`_noise_totals`), leaving
        # the spectra as they were.
        return (
            f"{DEFAULT_RELTOL_OPTION}\n"
            "unset sqrnoise\n"
            "option sparse\n"
            f"noise v({self.output}) V{self.source} dec "
            f"{self.points_per_decade} "
            f"{_number(self.start_hz)} {_number(self.stop_hz)} 1\n"
            "option klu\n"
            "setplot previous"
        )

    plot_prefix = "noise spectral density curves"


class Analysis(Protocol):
    @property
    def plot_prefix(self) -> str: ...

    def command(self) -> str: ...


def _converged(command: str) -> str:
    """`command`, an `Op`'s or a `Dc`'s, under a gradient (`_Simulator._deck`):
    at GRADIENT_STATIC_OPTIONS in place of its reltol, and then the default
    vntol again, which ngspice keeps across analyses and the requests of a
    session, so that no command after it sees the gradient's, in its deck or
    in a session that simulates another request after it."""
    prefix = f"{STATIC_RELTOL_OPTION}\n"
    if not command.startswith(prefix):
        raise SimulationError(
            f"a static analysis's command starts with {STATIC_RELTOL_OPTION!r}: "
            f"{command!r}"
        )
    return (
        f"{GRADIENT_STATIC_OPTIONS}\n{command.removeprefix(prefix)}\n"
        f"{DEFAULT_VNTOL_OPTION}"
    )


@dataclass(frozen=True)
class Result:
    """The vectors of one analysis.

    Nets are those of the testbench's top module; nets inside instances are
    given with the path of instance names, e.g. `v("mid", inside=["DUT"])`,
    and must have been named in the simulation's `probes` ("DUT.mid").
    Currents are of the testbench's voltage sources, by their name.
    """

    analysis: Analysis
    plot: rawfile.Plot = field(repr=False)

    @property
    def x(self) -> npt.NDArray[np.float64]:
        """The swept variable: time, frequency or the DC sweep value."""
        name = self.plot.variables[0]
        return np.real(self.plot.vectors[name]).astype(np.float64)

    def _vector(
        self, name: str
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        vector = self.plot.vectors.get(name.lower())
        if vector is None:
            known = ", ".join(sorted(self.plot.vectors))
            raise KeyError(
                f"no vector {name!r} in the results (they have: {known}); nets "
                "inside instances must be named in the simulation's probes"
            )
        return vector

    def v(
        self, net: str, inside: Sequence[str] = ()
    ) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The voltage of a net. Complex for AC analyses."""
        if net == "gnd" and not inside:
            return np.zeros(len(self.plot.vectors[self.plot.variables[0]]))
        name = ".".join([f"x{instance}" for instance in inside] + [net])
        return self._vector(f"v({name})")

    def i(self, source: str) -> npt.NDArray[np.float64] | npt.NDArray[np.complex128]:
        """The current through voltage source `source`, from p through the
        source to n."""
        return self._vector(f"i(v{source})")

    def scalar_v(self, net: str, inside: Sequence[str] = ()) -> float:
        """The voltage of a net in an operating point analysis."""
        return float(np.real(self.v(net, inside))[0])

    def scalar_i(self, source: str) -> float:
        """The current through a source in an operating point analysis."""
        return float(np.real(self.i(source))[0])

    @property
    def onoise(self) -> npt.NDArray[np.float64]:
        """The output noise spectral density of a noise analysis, in V/sqrt(Hz)."""
        vector = np.real(self._vector("onoise_spectrum")).astype(np.float64)
        vector.setflags(write=False)
        return vector

    @property
    def inoise(self) -> npt.NDArray[np.float64]:
        """The input-referred noise spectral density of a noise analysis,
        in V/sqrt(Hz)."""
        vector = np.real(self._vector("inoise_spectrum")).astype(np.float64)
        vector.setflags(write=False)
        return vector


# The passive corner of typical resistors and capacitors, at which a
# condition that names none simulates (ledare/spec/conditions.py).
TYPICAL_PASSIVE_CORNER = "tt"


def corner_sections(
    pdk: pdk_lib.Pdk, corner: str, passive_corner: str
) -> tuple[pdk_pb2.Corner, pdk_pb2.PassiveCorner]:
    """The descriptor's MOSFET corner `corner` and its passive corner
    `passive_corner`, whose sections a deck includes in that order."""
    simulation = pdk.descriptor.simulation
    mosfets = next((c for c in simulation.corners if c.name == corner), None)
    if mosfets is None:
        known = ", ".join(c.name for c in simulation.corners)
        raise SimulationError(f"{pdk.name} has no corner {corner!r}; it has {known}")
    passives = next(
        (c for c in mosfets.passive_corners if c.name == passive_corner), None
    )
    if passives is None:
        known = ", ".join(c.name for c in mosfets.passive_corners)
        raise SimulationError(
            f"{pdk.name} has no passive corner {passive_corner!r} with its corner "
            f"{corner}; it has {known}"
        )
    return mosfets, passives


def pdk_passives(package: circuit_pb2.Package) -> bool:
    """Whether the circuit of `package` may hold the PDK's resistors or
    capacitors, whose models a passive corner's sections set: a PDK resistor
    or capacitor in any of its modules, or a module of SPICE text, as an
    extracted netlist, whose devices nothing here reads. Ideal elements
    don't count: no PDK's section sets them."""
    for module in package.modules:
        if module.HasField("external_spice"):
            return True
        for device in module.netlist.devices:
            if _cornered_passive(device):
                return True
    return False


def _cornered_passive(device: circuit_pb2.Device) -> bool:
    """Whether `device` is a PDK resistor or capacitor, whose models a
    passive corner's sections set."""
    if device.WhichOneof("kind") is None:
        return False
    kind = circuit_devices.kind(device)
    match kind:
        case "pdk_resistor" | "pdk_capacitor":
            return True
        case (
            "mosfet"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "voltage_source"
            | "current_source"
            | "vcvs"
            | "vccs"
        ):
            return False
        case _:
            assert_never(kind)


def pdk_diodes(package: circuit_pb2.Package, pdk: pdk_pb2.Pdk) -> bool:
    """Whether the circuit of `package` holds one of `pdk`'s diodes, whose
    models a deck includes then alone (`Simulation.diodes`): a PDK diode in
    any of its modules, or a module of SPICE text, as an extracted netlist,
    with a diode class's cell, as the grammar of what the netlister writes
    parses it (ledare/circuit/external_spice.py): the cell of an X card,
    a subcircuit's, or the model of a D card."""
    cells = {c.cell for c in pdk.diode_classes}
    for module in package.modules:
        if module.HasField("external_spice"):
            spice = spice_writer.parsed(module.name, module.external_spice.spice, pdk)
            if any(card.kind in "XD" and card.cell in cells for card in spice.cards):
                return True
            continue
        for device in module.netlist.devices:
            if device.WhichOneof("kind") == "pdk_diode":
                return True
    return False


# How every deck ends.
_END = ".endc\n.end\n"


def _member(position: int) -> str:
    """The prefix of the names of the outputs of the request at `position`
    of a session of several, as the merge tool writes them
    (`combined_request` in ledare/spec/merge/lib.rs)."""
    return f"m{position}_"


def member_result(
    result: session_pb2.SessionResult,
    position: int,
    digest: str,
    shared: Collection[str] = (),
) -> session_pb2.SessionResult:
    """The result of `digest`, the request at `position` of a session of
    several (`_member`), from `result`, the session's: its outputs under
    their own names, and those that the members' shared lines wrote for
    them all, `shared` (`CombinedSession.shared_outputs`), each a Monte
    Carlo seed's read-back."""
    prefix = _member(position)
    return session_pb2.SessionResult(
        request_digest=digest,
        waveforms=[
            session_pb2.Waveform(name=wave.name[len(prefix) :], raw=wave.raw)
            if wave.name.startswith(prefix)
            else wave
            for wave in result.waveforms
            if wave.name.startswith(prefix) or wave.name in shared
        ],
    )


def _sources(bench: Block) -> dict[str, float]:
    """The DC values of the testbench's own independent sources, by name."""
    found = {
        device.name: value.dc
        for device in bench.module.netlist.devices
        if (value := _independent_source(device)) is not None
    }
    return dict(sorted(found.items()))


def _independent_source(device: circuit_pb2.Device) -> circuit_pb2.SourceValue | None:
    """The value of `device` if it is an independent voltage or current
    source; None if it is another device, or has no kind."""
    if device.WhichOneof("kind") is None:
        return None
    kind = circuit_devices.kind(device)
    match kind:
        case "voltage_source" | "current_source":
            return getattr(device, kind).value
        case (
            "mosfet"
            | "pdk_resistor"
            | "pdk_capacitor"
            | "pdk_diode"
            | "ideal_resistor"
            | "ideal_capacitor"
            | "ideal_inductor"
            | "vcvs"
            | "vccs"
        ):
            return None
        case _:
            assert_never(kind)


def _structure(bench: Block) -> circuit_pb2.Package:
    """`bench`'s package with its own independent sources' DC values at 0,
    and its top module named by that content, as `Netlist.build` names a
    module: what a deck that sets those values by `alter` netlists
    (`_Simulator.shared_request`), so that testbenches that differ only in
    them share every line before the values."""
    package = circuit_pb2.Package()
    package.CopyFrom(bench.package)
    top = next(m for m in package.modules if m.name == package.top)
    for device in top.netlist.devices:
        value = _independent_source(device)
        if value is not None:
            value.dc = 0.0
    base = top.name.rsplit("_", 1)[0]
    top.name = f"{base}_{canonical.module_hash(package, top.name)[:12]}"
    package.top = top.name
    return package


def _ngspice() -> tuple[str, dict[str, str]]:
    files = runfiles.Create()
    path = (
        files.Rlocation(ledare_runfiles.own_path(_NGSPICE))
        if files is not None
        else None
    )
    if files is None or path is None or not Path(path).exists():
        raise SimulationError(
            "ngspice is not in the runfiles; depend on //third_party/ngspice"
        )
    return path, files.EnvVars()


# Results by deck, per Monte Carlo seed and analysis: the most recent ones,
# so that a long-running process (e.g. a sweep) doesn't accumulate them all.
# A Monte Carlo session is one entry, which its samples read concurrently.
_cache: OrderedDict[str, list[list[rawfile.Plot]]] = OrderedDict()
_CACHE_SIZE = 64
# One lock per deck, so that concurrent requests for the same session (e.g.
# the samples of one Monte Carlo chunk) wait for one simulation.
_locks: dict[str, threading.Lock] = {}
_locks_lock = threading.Lock()


@dataclass(frozen=True)
class Lowered:
    """A simulation's request, as a planner writes it (`_Simulator.lowered`):
    the request; the length of its deck's lines that it may share a solver
    session by, 0 if none (`_Simulator.shared_request`), and of a Monte
    Carlo sample's, where its seeds' own lines and the shared lines between
    them end (`seams`, `PreparedSession.seams`); and of a Monte Carlo
    sample's, the mismatches of Ledare's choosing whose units its
    netlist has, which no model of the PDK's draws, so that a spec's report
    can say which tests rest on each: Ledare's estimates whose cells' units
    it has, by their names (`Estimated`), which it varies, or leaves at
    their nominal values where the block declines the estimate, and the
    cells whose mismatch the copy of the models adds from the PDK's
    documented matching (`MismatchCell.added`), as the descriptor names
    them; and of every simulation, what its netlist's modules of SPICE text
    have of Ledare's estimate of each finger's stress, the scale on each of
    their MOSFETs' instances (`spice_writer.Stressed`), so that a spec's report
    can say what its sessions simulated; the name of the source by which it
    reads back what ngspice simulated of it after each seed's analyses
    (`readback.Source`), "" where it reads nothing back; and how many MOSFET
    instances its netlist writes, each module's times the times that it is
    placed, and of them, the fingers that the stress applies to
    (`spice_writer.Mosfets`), to which the read-back holds ngspice's counts."""

    request: session_pb2.SessionRequest
    shared: int
    estimates: frozenset[str] = frozenset()
    added: frozenset[str] = frozenset()
    stressed: tuple[spice_writer.Stressed, ...] = ()
    read_back: str = ""
    mosfets: int = 0
    fingers: int = 0
    seams: tuple[int, ...] = ()


@dataclass(frozen=True)
class _Deck:
    """A deck, as `_Simulator._deck` writes it: its text; where the lines
    that it may share a solver session by end, 0 if none, and of a Monte
    Carlo sample's, where its seeds' own lines and the shared lines between
    them end (`Lowered.seams`), in characters; for a sample that deals
    mismatch, what dealt it; the outputs of its read-backs; the MOSFET
    instances that its netlist writes; and the outputs of its captures of
    the operating point, each seed's after its analyses."""

    text: str
    shared: int
    seams: tuple[int, ...]
    dealer: Dealer | None
    read: list[session_pb2.Output]
    mosfets: spice_writer.Mosfets
    captured: list[session_pb2.Output]


@dataclass(frozen=True)
class _Simulator:
    """Runs analyses at one corner of a PDK's MOSFETs, one of its resistors
    and capacitors, and one temperature."""

    pdk: pdk_lib.Pdk | None
    corner: str = "tt"
    temperature_c: float = 27.0
    # Extra .param lines, e.g. to turn on Monte Carlo variation.
    params: tuple[tuple[str, str], ...] = ()
    # For Monte Carlo: the seed of this simulation's random values, and the
    # seeds simulated together in one ngspice session (including `seed`).
    # Each gets its random values from `setseed` and `mc_source`, which re-reads
    # the circuit in milliseconds, without loading the models again. A seed's
    # values do not depend on the other seeds of its session.
    seed: int = 0
    session_seeds: tuple[int, ...] = ()
    # A gradient across the blocks with places, which shifts their fingers
    # (see ledare/sim/gradient.py).
    gradient: Gradient | None = None
    # For Monte Carlo samples with mismatch: deal each device's random values
    # by its identity, with the copy of the models that takes them from each
    # instance (see ledare/sim/mismatch.py), rather than let ngspice draw
    # them in the netlist's order.
    mismatch: bool = False
    # The corner of the resistors and capacitors (`Corner.passive_corners`
    # in the PDK's descriptor), as `corner` is of the MOSFETs; a circuit
    # without the PDK's (`pdk_passives`) simulates at the typical one.
    passive_corner: str = TYPICAL_PASSIVE_CORNER
    # Ledare's estimates of a mismatch that the PDK's models don't draw,
    # which a sample that deals mismatch deals too (`mismatch_models`; see
    # ledare/pdk/mismatch_estimates.py): its condition's, which
    # `Condition._simulator` gives it (`Condition.estimated`).
    estimated: tuple[Estimated, ...] = ()

    @property
    def mismatch_models(self) -> bool:
        """Whether this simulator deals each device's mismatch, and so
        simulates with the copy of the PDK's models that takes it from each
        instance (`pdk.mismatch_root`), not with the copy of the PDK's own
        (`pdk.models_root`). Its requests don't say so: the plan that holds
        them does (`PreparedSession.mismatch_models`)."""
        return self.mismatch and self.seed > 0 and self.pdk is not None

    def _readback_for(
        self, read_back: readback.Source | None
    ) -> readback.Source | None:
        """The source by which this simulator's decks read back what ngspice
        simulated of Ledare's estimate of each finger's stress, on a PDK whose
        subcircuits take its scale (`Simulation.stress_subcircuits`):
        `read_back` when given explicitly (independent of `readback.SOURCE`),
        else the run's (`readback.SOURCE`), without which such a deck is an
        error, as the read-back is what holds the estimate; none on another
        PDK, as sky130A's models take BSIM4's own stress."""
        if self.pdk is None:
            return None
        if not self.pdk.descriptor.simulation.HasField("stress_subcircuits"):
            return None
        if read_back is not None:
            return read_back
        if readback.SOURCE is None:
            raise SimulationError(
                f"{self.pdk.name}'s subcircuits take the scale of Ledare's estimate "
                "of each finger's stress, but no source reads back what ngspice "
                "simulated of it (readback.SOURCE)"
            )
        return readback.SOURCE

    def _root(self) -> Path:
        assert self.pdk is not None
        if self.mismatch_models:
            return pdk_lib.mismatch_root(self.pdk)
        return pdk_lib.models_root(self.pdk)

    def shares(self, analyses: Sequence[Analysis]) -> bool:
        """Whether a deck of `analyses` may share its solver session with
        others (`shared_request`): operating points and AC analyses alone,
        with Monte Carlo seeds or without. Such a deck sets its testbench's
        own sources' DC values by `alter` before each seed's analyses, after
        `mc_source` has read the circuit again, alone or not, so that a
        result never depends on what shares its session."""
        # Their classes exactly: a subclass whose command set another option
        # would leave it to the next request in a session.
        return all(type(a) in (Op, Ac) for a in analyses)

    def deck(
        self,
        bench: Block,
        analyses: Sequence[Analysis],
        directory: Path,
        probes: Sequence[str] = (),
    ) -> str:
        """The full ngspice deck, writing analysis i for seed s to
        directory/<s>_<i>.raw (seed 0 without Monte Carlo). `probes` are
        nets inside instances to save, as "DUT.mid" or "X1.X2.net" (see
        `probe_vector`)."""
        root = self._root() if self.pdk is not None else Path(".")
        return self._deck(bench, analyses, directory, probes, root).text

    def _deck(
        self,
        bench: Block,
        analyses: Sequence[Analysis],
        directory: Path,
        probes: Sequence[str],
        root: Path,
        stressed: list[spice_writer.Stressed] | None = None,
        *,
        read_back: readback.Source | None = None,
        devices_by_cell: Mapping[str, tuple[str, ...]] | None = None,
    ) -> _Deck:
        """The deck (`_Deck`): of one that `shares` its session with the
        decks of testbenches that differ from `bench` only in their own
        sources' DC values, which it writes at 0 (`_structure`), what it
        shares with them, up to what it saves, and then each seed's own
        lines, which set those values by `alter` and run the analyses; of a
        Monte Carlo sample's, between each seed's own lines, lines that it
        shares again: its read-back of the seed and the next seed's start,
        up to what that saves. Then, for a sample that deals mismatch, what
        dealt it, which keeps what of Ledare's choosing it dealt; and the
        outputs of its read-backs of what ngspice simulated of Ledare's
        estimate of each finger's stress (`_readback_for`), which each seed
        writes after its analyses, and of a sample that deals mismatch,
        once more after it reads the circuit with every dealt value negated
        (ledare/sim/readback.py): in the deck's own lines without Monte
        Carlo seeds, in its shared lines with them, after every analysis of
        the seed of every request that shares its session, as the negated
        circuit would move them; and the MOSFET instances that its netlist
        writes (`spice_writer.Mosfets`). It includes the models from `root`,
        the copy of the PDK's models that it simulates with (`_root`), or
        the kernel's placeholder for it."""
        shares = self.shares(analyses)
        reading = self._readback_for(read_back)
        package = _structure(bench) if shares else bench.package
        lines = [f"* ledare testbench {package.top}"]
        # KLU, which ngspice has but doesn't select (SPARSE is its default):
        # about three times faster on an extracted netlist's sweeps and
        # transients. Each analysis selects its tolerance (tolerances.py).
        lines.append(".options klu")
        if self.pdk is not None:
            simulation = self.pdk.descriptor.simulation
            for include in simulation.includes:
                lines.append(f'.include "{root / include}"')
            corner, passives = corner_sections(
                self.pdk, self.corner, self.passive_corner
            )
            # A circuit without the PDK's resistors and capacitors simulates
            # the same at every passive corner, to the bit, as no MOSFET
            # model reads their parameters (conformance_test.py checks it on
            # each PDK), so its deck takes the typical passive corner's
            # sections, and a pool simulates its passive corners' requests,
            # then the same, once (decisions/netlists_and_simulation.md).
            if not pdk_passives(bench.package):
                corner, passives = corner_sections(
                    self.pdk, self.corner, TYPICAL_PASSIVE_CORNER
                )
            # Each library section from the file of its own that Ledare's
            # copies of the models hold (ledare/pdk/sections.py): with
            # `.lib "<file>" <section>`, ngspice reads the whole library,
            # every section's includes too, which was most of a session on
            # SKY130 (decisions/netlists_and_simulation.md). Those of every
            # corner; the diodes', where the circuit has a diode, so that a
            # deck without one is as it was without them; the MOSFET
            # corner's, then its passive corner's.
            diodes = (
                simulation.diodes
                if pdk_diodes(bench.package, self.pdk.descriptor)
                else []
            )
            for section in [
                *simulation.always,
                *diodes,
                *corner.libs,
                *passives.libs,
            ]:
                own = section_files.section_file(section.file, section.section)
                lines.append(f'.include "{root / own}"')
        for name, value in self.params:
            lines.append(f".param {name}={value}")
        lines.append(f".temp {_number(self.temperature_c)}")
        descriptor = self.pdk.descriptor if self.pdk is not None else None
        places = _places(bench) if self.gradient is not None else None
        if places is not None and bench.name in places:
            places[package.top] = places.pop(bench.name)
        dealer = Dealer() if self.mismatch_models else None
        if reading is not None and dealer is None and self.pdk is not None:
            # The models' own draws, in the delvto and mulu0 that carry the
            # stress, which only a dealt sample's negated circuit separates.
            given = self.pdk.descriptor.simulation.mismatch_params
            if {(p.name, p.value) for p in given} & set(self.params):
                raise SimulationError(
                    f"on {self.pdk.name}, whose subcircuits take the scale of "
                    "Ledare's estimate of each finger's stress, a sample's mismatch "
                    "is dealt (mismatch=True), as the read-back of what ngspice "
                    "simulated separates it from the stress so: its models' own "
                    "draws it can't"
                )
        counted: list[spice_writer.Mosfets] = []
        has_noise = any(isinstance(a, Noise) for a in analyses)
        # The devices whose noise a deck of a Noise analysis saves.
        devices: list[str] = []
        circuit = netlister.circuit(
            package,
            descriptor,
            self.gradient,
            places,
            dealer,
            _units(bench) if dealer is not None else None,
            self.estimated,
            _stress_scales(bench),
            stressed,
            counted,
            devices if has_noise else None,
            (devices_by_cell if devices_by_cell is not None else cell_devices(self.pdk))
            if has_noise and self.pdk is not None
            else None,
        )
        # Each device's random values, which each seed sets (below), each
        # written times SIGN, which each seed sets to 1.
        if dealer is not None:
            lines.append(f".param {SIGN}=1")
        for draw in dealer.draws if dealer is not None else ():
            lines.append(f".param {draw.parameter}=0")
        lines.append("")
        lines.append(circuit)
        lines.append(".control")
        lines.append("set filetype=binary")
        for analysis in analyses:
            if isinstance(analysis, Noise):
                _check_noise(bench, analysis)
        if has_noise and descriptor is not None:
            _check_noise_resistors(bench.package, descriptor)
        saved = _saved(bench, probes, descriptor)
        if has_noise:
            saved.extend(_NOISE_VECTORS)
        # And of a deck with a Noise analysis, each device's contribution to
        # the totals, a line of a few each (`_saves`).
        saves = [
            "save " + " ".join(saved),
            *(_saves(_noise_totals(devices)) if has_noise else ()),
        ]
        inner = _inner_nets(bench, descriptor)
        # ngspice seeds its random numbers from its process ID at startup, so
        # the values drawn while loading the deck are not reproducible. Each
        # seed draws its own with setseed and mc_source instead. (A
        # ".option seed" would be re-applied by every mc_source.) Mismatch
        # is the deck's own: each seed sets every device's values, which
        # mc_source reads the circuit with.
        # The deck's text, cut where its shared and its own lines meet.
        parts: list[str] = []

        def cut() -> None:
            parts.append("".join(f"{line}\n" for line in lines))
            lines.clear()

        read: list[session_pb2.Output] = []
        captured: list[session_pb2.Output] = []
        for seed in self._seeds:
            if seed:
                lines.append(f"setseed {seed}")
                if dealer is not None:
                    lines.append(f"alterparam {SIGN}=1")
                for draw in dealer.draws if dealer is not None else ():
                    lines.append(
                        f"alterparam {draw.parameter}={_number(draw.value(seed))}"
                    )
                lines.append("mc_source")
            # After mc_source too, which re-reads the circuit.
            lines.extend(saves)
            if shares:
                # What the decks of testbenches that differ only in their
                # sources' values share ends here. Each then sets its own,
                # overriding what the analyses before it in a session set,
                # and what mc_source read: the netlist's 0.
                cut()
                lines.extend(_source_commands(bench, _sources(bench)))
            for index, analysis in enumerate(analyses):
                # A failed analysis must not write the previous plot, even
                # when both analyses have the same plot type. Circuit state
                # and the current mismatch realization remain in place.
                lines.append("destroy all")
                if isinstance(analysis, Op):
                    lines.extend(_source_commands(bench, analysis.sources))
                command = analysis.command()
                # Under a gradient, `Op` and `Dc` converge far below the
                # difference that a gradient's figure is (tolerances.py).
                if self.gradient is not None and isinstance(analysis, (Op, Dc)):
                    command = _converged(command)
                lines.append(command)
                lines.append(f"write {directory / f'{seed}_{index}.raw'} all")
                if isinstance(analysis, Noise):
                    # The totals' plot, after the spectra's, which holds
                    # each saved device's contribution.
                    totals = f"{seed}_{index}_noise.raw"
                    lines += ["setplot next", f"write {directory / totals} all"]
                    captured.append(
                        session_pb2.Output(name=totals, plot_prefix=_NOISE_TOTALS)
                    )
            # The seed's operating point, once after its analyses, in its own
            # lines, before its read-back: the voltages of the nets inside
            # its instances, which only this saves, and its devices'
            # quantities (`_captured`).
            point = f"{seed}_op.raw"
            listed = f"{seed}_devices.show"
            lines += _captured(
                analyses[-1],
                self.gradient is not None,
                inner,
                saves,
                directory / point,
                directory / listed,
            )
            captured += [
                session_pb2.Output(name=point, plot_prefix=Op.plot_prefix),
                session_pb2.Output(name=listed, text=True),
            ]
            if shares and seed:
                # The seed's own lines end here: its read-back, which reads
                # the circuit again with every dealt value negated, follows
                # every request's analyses of the seed in a session.
                cut()
            if reading is not None:
                # What ngspice simulated, after any command that could have
                # altered it; of a sample that deals mismatch, then of its
                # circuit with every dealt value negated, whose mean with the
                # sample's is the stress alone. The next seed sets SIGN and
                # every value again, and reads the circuit again.
                assert self.pdk is not None
                for tag in readback.tags(seed, dealer is not None):
                    if tag != str(seed):
                        lines.extend([f"alterparam {SIGN}=-1", "mc_source"])
                    written = reading.written(
                        tag, directory, package, self.pdk.descriptor
                    )
                    lines.append("destroy all")
                    lines.extend(written.commands)
                    read.extend(written.outputs)
        cut()
        ends = list(itertools.accumulate(len(part) for part in parts))
        return _Deck(
            "".join(parts) + _END,
            ends[0] if shares else 0,
            # A deck without seeds has one part of its own, the rest of it.
            tuple(ends[1:-1]) if shares and self._seeds != (0,) else (),
            dealer,
            read,
            counted[0],
            captured,
        )

    def run(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str] = ()
    ) -> list[Result]:
        """Runs `analyses` of testbench `bench`, in one ngspice session.
        `probes` are nets inside instances to save, e.g. "DUT.mid"."""
        if bench.module.kind != circuit_pb2.Module.TESTBENCH:
            raise SimulationError(f"{bench.name} is not a testbench")
        # The deck names its output files; hash a version with a fixed
        # directory so that the cache key does not depend on it.
        key = hashlib.sha256(
            self.deck(bench, analyses, Path("/out"), probes).encode()
        ).hexdigest()
        with _locks_lock:
            lock = _locks.setdefault(key, threading.Lock())
        with lock:
            with _locks_lock:
                plots = _cache.get(key)
                if plots is not None:
                    _cache.move_to_end(key)
            if plots is None:
                plots = self._simulate(bench, analyses, probes)
                with _locks_lock:
                    _cache[key] = plots
                    while len(_cache) > _CACHE_SIZE:
                        evicted, _ = _cache.popitem(last=False)
                        _locks.pop(evicted, None)
        position = self._seeds.index(self.seed)
        return [
            Result(analysis, plot) for analysis, plot in zip(analyses, plots[position])
        ]

    @property
    def _seeds(self) -> tuple[int, ...]:
        if not self.seed:
            return (0,)
        if self.session_seeds and self.seed not in self.session_seeds:
            raise SimulationError(f"seed {self.seed} is not in its session")
        return self.session_seeds or (self.seed,)

    def request(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str] = ()
    ) -> session_pb2.SessionRequest:
        """Canonical solver instructions, independent of execution paths."""
        return self.shared_request(bench, analyses, probes)[0]

    def shared_request(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str] = ()
    ) -> tuple[session_pb2.SessionRequest, int]:
        """The request, and the length of its deck's lines that the requests
        of testbenches that differ from `bench` only in their own sources'
        DC values share, after which it sets them (`shares`), and which a
        solver session may simulate together (ledare/spec/merge/lib.rs);
        0 for a request that simulates alone."""
        lowered = self.lowered(bench, analyses, probes)
        return lowered.request, lowered.shared

    def lowered(
        self,
        bench: Block,
        analyses: Sequence[Analysis],
        probes: Sequence[str] = (),
        *,
        read_back: readback.Source | None = None,
        cell_devices: Mapping[str, tuple[str, ...]] | None = None,
    ) -> Lowered:
        """The request, as `shared_request` gives it, and what of Ledare's
        choosing its netlist deals (`Lowered`). When `read_back` or
        `cell_devices` is given explicitly, it is used in place of the
        process global `readback.SOURCE` or runfiles lookup."""
        if bench.module.kind != circuit_pb2.Module.TESTBENCH:
            raise SimulationError(f"{bench.name} is not a testbench")
        if not analyses:
            raise SimulationError("a simulation needs at least one analysis")
        # The models' directory is the kernel's placeholder, which it puts
        # in the copy's place, so that planning, which lowers every request,
        # needs no copy of the models, only the descriptor.
        stressed: list[spice_writer.Stressed] = []
        deck = self._deck(
            bench,
            analyses,
            Path(kernel.OUTPUT),
            probes,
            Path(kernel.MODELS),
            stressed,
            read_back=read_back,
            devices_by_cell=cell_devices,
        )
        dealer, mosfets = deck.dealer, deck.mosfets
        spiceinit = self.pdk.descriptor.simulation.spiceinit if self.pdk else ()
        if self.pdk is not None:
            # With soacheck, ngspice adds `.param SWSOA=1` after each `.lib`
            # line, and so not where a deck includes a section's file.
            if any(re.search(r"soacheck", line, re.IGNORECASE) for line in spiceinit):
                raise SimulationError(
                    f"{self.pdk.name}'s spiceinit sets soacheck, which a deck that "
                    "includes its library sections' files doesn't honour"
                )
        request = session_pb2.SessionRequest(
            deck=deck.text,
            spiceinit=spiceinit,
            outputs=[
                *(
                    session_pb2.Output(
                        name=f"{seed}_{index}.raw", plot_prefix=a.plot_prefix
                    )
                    for seed in self._seeds
                    for index, a in enumerate(analyses)
                ),
                *deck.captured,
                *deck.read,
            ],
        )
        reading = self._readback_for(read_back)
        return Lowered(
            request,
            deck.shared,
            frozenset(dealer.estimates) if dealer is not None else frozenset(),
            frozenset(dealer.added) if dealer is not None else frozenset(),
            tuple(stressed),
            reading.name if reading is not None else "",
            mosfets.instances,
            mosfets.fingers,
            deck.seams,
        )

    def _simulate(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str]
    ) -> list[list[rawfile.Plot]]:
        ngspice, environment = _ngspice()
        lowered = self.lowered(bench, analyses, probes)
        result = session_cache.execute(
            lowered.request,
            self._root() if self.pdk else Path("."),
            ngspice,
            environment,
            timeout=300,
        )
        waveforms = {wave.name: wave.raw for wave in result.waveforms}
        if lowered.read_back:
            # What ngspice simulated of Ledare's estimate of each finger's
            # stress, at the scale that the netlist carries.
            assert self.pdk is not None
            readback.raise_problems(
                readback.checked(
                    waveforms,
                    lowered.read_back,
                    self._seeds,
                    self.mismatch_models,
                    {s for found in lowered.stressed for s in found.scales},
                    stress_estimates.coefficients(self.pdk),
                    mosfets=lowered.mosfets,
                    fingers=lowered.fingers,
                ),
                f"{bench.name}'s session",
            )
        return [
            [
                rawfile.read(waveforms[f"{seed}_{index}.raw"])[0]
                for index in range(len(analyses))
            ]
            for seed in self._seeds
        ]

    def op(
        self,
        bench: Block,
        probes: Sequence[str] = (),
        *,
        sources: Mapping[str, float] | None = None,
    ) -> Result:
        """An operating point, with optional DC source updates (see `Op`)."""
        return self.run(
            bench, [Op(sources={} if sources is None else sources)], probes
        )[0]

    def dc(
        self,
        bench: Block,
        source: str,
        start: float,
        stop: float,
        step: float,
        probes: Sequence[str] = (),
    ) -> Result:
        return self.run(bench, [Dc(source, start, stop, step)], probes)[0]

    def ac(
        self,
        bench: Block,
        start_hz: float,
        stop_hz: float,
        points_per_decade: int = 20,
        probes: Sequence[str] = (),
    ) -> Result:
        return self.run(bench, [Ac(start_hz, stop_hz, points_per_decade)], probes)[0]

    def tran(
        self,
        bench: Block,
        step_s: float,
        stop_s: float,
        max_step_s: float | None = None,
        probes: Sequence[str] = (),
        *,
        method: IntegrationMethod = "trapezoidal",
    ) -> Result:
        return self.run(
            bench, [Tran(step_s, stop_s, max_step_s, method=method)], probes
        )[0]

    def noise(
        self,
        bench: Block,
        output: str,
        source: str,
        start_hz: float,
        stop_hz: float,
        points_per_decade: int = 20,
        probes: Sequence[str] = (),
    ) -> Result:
        return self.run(
            bench,
            [Noise(output, source, start_hz, stop_hz, points_per_decade)],
            probes,
        )[0]


def _check_noise(bench: Block, analysis: Noise) -> None:
    """Checks that `analysis`'s output net and voltage source belong to
    `bench`'s top module."""
    module = bench.module
    grounds = {p.name for p in module.ports if p.role == circuit_pb2.Port.GROUND}
    if analysis.output not in module.netlist.nets:
        raise SimulationError(
            f"noise output {analysis.output!r} is not a net of {bench.name}"
        )
    if analysis.output in grounds:
        raise SimulationError(
            f"noise output {analysis.output!r} is ground of {bench.name}"
        )
    devices = {device.name: device for device in module.netlist.devices}
    device = devices.get(analysis.source)
    if device is None:
        raise SimulationError(
            f"noise source {analysis.source!r} is not a top-level device of "
            f"{bench.name}; use the exact schematic source name"
        )
    if device.WhichOneof("kind") != "voltage_source":
        raise SimulationError(
            f"noise source {analysis.source!r} of {bench.name} is "
            f"{device.WhichOneof('kind')}, not a voltage source"
        )
    ac_magnitude = device.voltage_source.value.ac_magnitude
    if not math.isfinite(ac_magnitude) or ac_magnitude == 0:
        raise SimulationError(
            f"noise source {analysis.source!r} of {bench.name} needs a nonzero "
            f"finite AC magnitude, got {ac_magnitude!r}"
        )


def _check_noise_resistors(package: circuit_pb2.Package, pdk: pdk_pb2.Pdk) -> None:
    """Refuses a Noise analysis of a circuit holding a PDK resistor whose
    class's models don't give its thermal noise (`ResistorClass.noise`), in
    schematic modules and in modules of SPICE text reachable from `package.top`
    (as `pdk_diodes` reads them). Plain `R` cards in extracted netlists (wiring
    resistors) are noisy and allowed."""
    by_cell = {c.cell.lower(): c for c in pdk.resistor_classes}
    modules = {m.name: m for m in package.modules}
    placed: list[str] = [package.top]
    seen: set[str] = set()
    while placed:
        name = placed.pop()
        if name in seen:
            continue
        seen.add(name)
        module = modules.get(name)
        if module is None:
            continue
        if module.HasField("external_spice"):
            spice = spice_writer.parsed(module.name, module.external_spice.spice, pdk)
            for card in spice.cards:
                if card.kind != "X":
                    continue
                resistor_class = by_cell.get(card.cell.lower())
                if resistor_class is not None and not resistor_class.noise.thermal:
                    raise SimulationError(
                        f"noise analysis refused: {module.name}.{card.name} is a "
                        f"resistor of {pdk.name}'s class {resistor_class.name!r} "
                        f"({resistor_class.cell}), whose models do not give its "
                        "thermal noise"
                    )
            continue
        if module.WhichOneof("body") != "netlist":
            continue
        placed.extend(instance.module for instance in module.netlist.instances)
        for device in module.netlist.devices:
            if device.WhichOneof("kind") != "pdk_resistor":
                continue
            resistor = device.pdk_resistor
            resistor_class = by_cell.get(resistor.cell.lower())
            if resistor_class is None:
                label = resistor.device_class or resistor.cell
                raise SimulationError(
                    f"noise analysis refused: {module.name}.{device.name} is a "
                    f"PDK resistor of unknown class {label!r} ({resistor.cell}) "
                    f"on {pdk.name}, whose thermal noise is not verified"
                )
            if not resistor_class.noise.thermal:
                raise SimulationError(
                    f"noise analysis refused: {module.name}.{device.name} is a "
                    f"resistor of {pdk.name}'s class {resistor_class.name!r} "
                    f"({resistor_class.cell}), whose models do not give its "
                    "thermal noise"
                )


def _source_commands(bench: Block, sources: Mapping[str, float]) -> list[str]:
    """Resolve schematic source names before writing DC-only alterations."""
    if not sources:
        return []
    devices = {device.name: device for device in bench.module.netlist.devices}
    commands: list[str] = []
    for name, value in sources.items():
        device = devices.get(name)
        if device is None:
            raise SimulationError(
                f"source {name!r} is not a top-level device of {bench.name}; "
                "use the exact schematic source name"
            )
        if _independent_source(device) is None:
            raise SimulationError(
                f"source {name!r} of {bench.name} is {device.WhichOneof('kind')}, "
                "not an independent voltage or current source"
            )
        commands.append(
            f"alter {spice_writer.spice_name(device, None)} dc = {_number(value)}"
        )
    return commands


def _places(bench: Block) -> dict[str, tuple[Place, ...]]:
    """The places of the fingers of `bench` and of the blocks placed in it,
    by module, for a simulation under a gradient: of each block that has
    them (`Block.places`), whose own blocks' fingers are among its own.
    Blocks of one module must have the same places, as a netlist has one
    subcircuit of the module, which a gradient shifts by them."""
    found: dict[str, tuple[Place, ...]] = {}

    def walk(block: Block) -> None:
        if block.places is not None:
            own = block.places()
            if found.setdefault(block.name, own) != own:
                raise SimulationError(
                    f"{bench.name} has blocks of module {block.name} whose fingers "
                    "are at different places, which a gradient can't shift each by "
                    "its own: the netlist has one subcircuit of the module"
                )
            return
        for inner in block.blocks.values():
            walk(inner)

    walk(bench)
    if not found:
        raise SimulationError(
            f"{bench.name} is simulated under a gradient, but no block in it has "
            "the places of its fingers: they come from a block's layout "
            "generator, before and after layout"
        )
    return found


def _units(bench: Block) -> dict[str, tuple[Unit, ...]]:
    """The units of the extracted blocks in `bench` (`Block.units`), by
    module, for a Monte Carlo sample, which deals each device's random
    values by its unit."""
    found: dict[str, tuple[Unit, ...]] = {}

    def walk(block: Block) -> None:
        if block.units is not None:
            found[block.name] = block.units()
            return
        for inner in block.blocks.values():
            walk(inner)

    walk(bench)
    return found


def _stress_scales(bench: Block) -> dict[str, float]:
    """The scale of Ledare's estimate of each finger's stress of each
    extracted block in `bench` that a spec check gives one
    (`Block.stress_scale`), by module, which the netlister writes on its
    MOSFETs' instances. Blocks of one module must have the same, as a
    netlist has one subcircuit of the module."""
    found: dict[str, float] = {}

    def walk(block: Block) -> None:
        if block.stress_scale is not None:
            if found.setdefault(block.name, block.stress_scale) != block.stress_scale:
                raise SimulationError(
                    f"{bench.name} has blocks of module {block.name} with different "
                    "scales of the estimate of the stress: the netlist has one "
                    "subcircuit of the module"
                )
            return
        for inner in block.blocks.values():
            walk(inner)

    walk(bench)
    return found


def _saved(bench: Block, probes: Sequence[str], pdk: pdk_pb2.Pdk | None) -> list[str]:
    """The vectors to save: the testbench's nets (but ground), its voltage
    sources' currents and the probed nets inside instances, of a circuit on
    `pdk` (`probe_vector`)."""
    module = bench.module
    grounds = {p.name for p in module.ports if p.role == circuit_pb2.Port.GROUND}
    vectors = [f"v({net})" for net in module.netlist.nets if net not in grounds]
    vectors += [
        f"i({spice_writer.spice_name(device, None)})"
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "voltage_source"
    ]
    return vectors + [probe_vector(bench, probe, pdk) for probe in probes]


def _saves(names: Sequence[str]) -> list[str]:
    """`save` lines of `names`, `_SAVED_PER_LINE` a line, each adding to
    what ngspice saves, of those no longer than `_SAVED_LONGEST`, which it
    would abort on."""
    kept = [name for name in names if len(name) <= _SAVED_LONGEST]
    return [
        "save " + " ".join(kept[at : at + _SAVED_PER_LINE])
        for at in range(0, len(kept), _SAVED_PER_LINE)
    ]


def _captured(
    last: Analysis,
    gradient: bool,
    inner: Sequence[str],
    saves: Sequence[str],
    point: Path,
    listed: Path,
) -> list[str]:
    """The lines of a seed's capture of its operating point, after its
    analyses, of which `last` is the last: an `op` of the circuit with every
    source at its DC value, at `last`'s tolerance and on its matrix solver,
    so that it is as likely to converge as `last`'s own operating point,
    which saves the nets `inner` too; its plot in `point` and ngspice's
    listing of its devices (`_LISTED`) in `listed`. Where the `op` fails,
    `point` holds one vector, `no_operating_point`, 1, and `listed` the line
    "no operating point": its messages go to `_CAPTURE_LOG`, and ngspice's
    `sim_status`, by which it exits, is put back as the analyses left it, so
    that a capture that fails fails no session and keeps every analysis's
    output. Each output is named once in the lines, as merging counts them
    (ledare/spec/merge/lib.rs, `written`). After it, `saves`, the deck's
    own save lines, are put back where it saved more, and every option is
    as `last` left it."""
    if isinstance(last, (Op, Dc)):
        options = [GRADIENT_STATIC_OPTIONS if gradient else STATIC_RELTOL_OPTION]
        restore = [DEFAULT_VNTOL_OPTION] if gradient else []
    else:
        options, restore = [DEFAULT_RELTOL_OPTION], []
    if isinstance(last, Noise):
        # A Noise analysis's operating point is solved on SPARSE.
        options, restore = ["option sparse", *options], [*restore, "option klu"]
    return [
        "destroy all",
        *_saves(inner),
        "set ledare_status = $sim_status",
        f"set ledare_point = {point}",
        f"set ledare_listed = {listed}",
        *options,
        f"op >& {_CAPTURE_LOG}",
        *restore,
        "if $sim_status = 0",
        "write $ledare_point all",
        "set show_exact",
        f"show {_LISTED} > $ledare_listed",
        "unset show_exact",
        "else",
        # The failed op's plot, empty, of the name of every operating
        # point's, whose scale the marker becomes, its one vector.
        "let no_operating_point = 1",
        "setscale no_operating_point",
        "write $ledare_point no_operating_point",
        "echo no operating point > $ledare_listed",
        "end",
        "set sim_status = $ledare_status",
        "unset ledare_status ledare_point ledare_listed",
        *(["delete all", *saves] if inner else []),
    ]


def load_cell_devices(path: Path) -> Mapping[str, tuple[str, ...]]:
    """The devices that ngspice builds of each subcircuit cell, by the
    cell's name in lower case, from a compiled `ledare.CellDevices` binary
    proto at `path`."""
    message = cell_devices_pb2.CellDevices.FromString(path.read_bytes())
    return MappingProxyType({c.cell.lower(): tuple(c.devices) for c in message.cells})


@functools.cache
def _cell_devices_of(name: str) -> Mapping[str, tuple[str, ...]]:
    """The devices that ngspice builds of each subcircuit cell of PDK
    `name`'s classes, by the cell's name in lower case, from its file of
    them, compiled (`<name>_cell_devices.binpb`, ledare/pdk/BUILD.bazel)."""
    files = runfiles.Create()
    found = (
        files.Rlocation(
            ledare_runfiles.own_path(f"ledare/pdk/{name}_cell_devices.binpb")
        )
        if files is not None
        else None
    )
    if found is None or not Path(found).exists():
        raise SimulationError(
            f"{name} has no file of the devices of its subcircuit cells in the "
            "runfiles; depend on //ledare/pdk:cell_devices"
        )
    return load_cell_devices(Path(found))


def cell_devices(pdk: pdk_lib.Pdk) -> Mapping[str, tuple[str, ...]]:
    """The devices that ngspice builds of each subcircuit cell of `pdk`'s
    classes, by the cell's name in lower case (`<pdk>_cell_devices.txtpb`):
    a file of its own, apart from the descriptor, which only the deck
    writer reads."""
    return _cell_devices_of(pdk.name)


def _noise_totals(devices: Sequence[str]) -> list[str]:
    """The vectors of the totals of a noise analysis of `devices`, as the
    netlister names them (`netlister.circuit`), that ngspice gives a
    contribution of, as each of its devices names it: a MOSFET's, BSIM4's,
    its total, of its channel's thermal noise and of its flicker noise; a
    resistor's and a diode's, its total."""
    vectors: list[str] = []
    for device in devices:
        if device[0] == "m":
            vectors += [
                f"onoise_total.{device}{part}" for part in ("", ".id", ".1overf")
            ]
        elif device[0] in "rd":
            vectors.append(f"onoise_total_{device}")
    return vectors


def _inner_nets(bench: Block, pdk: pdk_pb2.Pdk | None) -> list[str]:
    """The vectors of the nets inside `bench`'s instances, at every level,
    but their ports, the nets of their parents: of a schematic's module, its
    nets; of a module of SPICE text, an extracted block's, its schematic's
    nets at every level (`Block.schematic`), by the nodes that the
    extraction keeps their names on (`XX1.mid` for `mid` of `X1`), never
    the pieces of wire between them, and nothing of one without a
    schematic."""
    schematics: dict[str, Block] = {}

    def extracted(block: Block) -> None:
        if block.schematic is not None:
            schematics[block.name] = block.schematic
            return
        for inner in block.blocks.values():
            extracted(inner)

    extracted(bench)
    modules = {m.name: m for m in bench.package.modules}
    vectors: list[str] = []

    def walk(module: circuit_pb2.Module, path: list[str]) -> None:
        if module.WhichOneof("body") == "external_spice":
            schematic = schematics.get(module.name)
            if schematic is not None:
                nodes = _spice_nodes(module.name, module.external_spice.spice, pdk)
                own = {m.name: m for m in schematic.package.modules}
                vectors.extend(
                    f"v({'.'.join([*path, net])})"
                    for net in _nets_within(own, schematic.module, "")
                    if net in nodes
                )
            return
        if path:
            ports = {port.name for port in module.ports}
            vectors.extend(
                f"v({'.'.join([*path, net])})"
                for net in module.netlist.nets
                if net not in ports
            )
        for instance in module.netlist.instances:
            walk(modules[instance.module], [*path, f"x{instance.name}"])

    walk(bench.module, [])
    return vectors


def _nets_within(
    modules: Mapping[str, circuit_pb2.Module], module: circuit_pb2.Module, prefix: str
) -> list[str]:
    """The nets of `module`, and of every module of `modules` that it
    places, but their ports, as a flat netlist names them: `mid`, `XX1.mid`
    for `mid` of instance X1 (ledare/layout/names.py, `inside`)."""
    if module.WhichOneof("body") != "netlist":
        return []
    ports = {port.name for port in module.ports}
    found = [f"{prefix}{net}" for net in module.netlist.nets if net not in ports]
    for instance in module.netlist.instances:
        found += _nets_within(
            modules, modules[instance.module], f"{prefix}X{instance.name}."
        )
    return found


def _spice_nodes(module: str, spice: str, pdk: pdk_pb2.Pdk | None) -> set[str]:
    """The nodes of module `module`'s SPICE text, of a circuit on `pdk`, as
    the grammar of what the netlister writes parses it
    (ledare/circuit/external_spice.py): its subcircuit's pins and its
    cards' nodes."""
    parsed = spice_writer.parsed(module, spice, pdk)
    return {*parsed.pins, *(node for card in parsed.cards for node in card.nodes)}


@dataclass(frozen=True)
class Probed:
    """The net that a probe's path names inside an instance of a testbench
    (`probed`): the instances that hold it, outermost first, and its name
    inside the innermost, by which a result reads it
    (`Result.v(net, inside)`), and the vector that a simulation saves of it
    (`probe_vector`)."""

    inside: tuple[str, ...]
    net: str
    vector: str


def probed(bench: Block, probe: str, pdk: pdk_pb2.Pdk | None = None) -> Probed:
    """The net inside an instance of `bench` that `probe` names by its path
    of instances: "DUT.mid", "DUT.X1.mid", or "DUT.M1.d" for a net named
    "M1.d", as a module's net of the name comes before its instance's.

    In a module of SPICE text, such as an extracted layout, the rest of the
    path names a net of its netlist, where the nets inside the blocks that
    the layout placed are named with the SPICE names of their instances
    (`XX1.mid`), as ngspice names them when it flattens the schematic: of
    "DUT.X1.mid" there, `inside` is DUT and X1 and `net` mid, as of the
    schematic, which `Result.v` reads alike, as ngspice's vectors' names
    are lower case.
    """
    modules = {m.name: m for m in bench.package.modules}
    parts = probe.split(".")
    module = bench.module
    path: list[str] = []
    for index, part in enumerate(parts):
        rest = parts[index:]
        if path and ".".join(rest) in {port.name for port in module.ports}:
            # ngspice names a port's node as the module's parent does.
            raise SimulationError(
                f"probe {probe!r}: {'.'.join(rest)!r} is a port of {module.name}; "
                "probe the net that it is connected to"
            )
        if module.WhichOneof("body") == "external_spice":
            nodes = _spice_nodes(module.name, module.external_spice.spice, pdk)
            for k in range(len(rest)):
                net = ".".join(rest[k:])
                node = ".".join([f"X{p}" for p in rest[:k]] + [net])
                if node in nodes:
                    return Probed(
                        tuple(parts[: index + k]), net, f"v({'.'.join([*path, node])})"
                    )
            raise SimulationError(
                f"probe {probe!r}: {module.name} has no net {'.'.join(rest)!r}"
            )
        if ".".join(rest) in module.netlist.nets:
            if not path:
                raise SimulationError(
                    f"probe {probe!r} is not inside an instance; the testbench's "
                    "own nets are always saved"
                )
            net = ".".join(rest)
            return Probed(tuple(parts[:index]), net, f"v({'.'.join([*path, net])})")
        instance = next((i for i in module.netlist.instances if i.name == part), None)
        if instance is None:
            raise SimulationError(
                f"probe {probe!r}: {module.name} has no instance {part!r} or net "
                f"{'.'.join(rest)!r}"
            )
        path.append(f"x{part}")
        module = modules[instance.module]
    raise SimulationError(f"probe {probe!r} is an instance, not a net")


def probe_vector(bench: Block, probe: str, pdk: pdk_pb2.Pdk | None = None) -> str:
    """The vector of the net inside an instance of `bench` that `probe`
    names by its path of instances (`probed`), which a simulation saves."""
    return probed(bench, probe, pdk).vector


def cache_capacity() -> int:
    """How many complete sessions the in-process LRU retains. A bench with
    its analyses, probes and Monte Carlo seeds occupies one entry."""
    return _CACHE_SIZE


def clear_cache() -> None:
    """Forgets all cached results, e.g. for tests."""
    with _locks_lock:
        _cache.clear()
        _locks.clear()


def _tail(log: str, lines: int = 30) -> str:
    return "\n".join(log.splitlines()[-lines:])
