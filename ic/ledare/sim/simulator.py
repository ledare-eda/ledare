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

A probe is the path of instances to a net, `DUT.X1.mid`, the same before and
after layout: an extracted netlist names the nets inside the blocks of the
layout as ngspice does when it flattens the schematic (`XX1.mid`; see
ic/ledare/layout/names.py).

A simulator may have a gradient across the die (`_Simulator.gradient`),
which shifts each finger of the testbench's blocks that have the places of
their fingers (`Block.places`) by where it is (see gradient.py).
"""

from __future__ import annotations

import hashlib
import math
import re
import threading
from collections import OrderedDict
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from numbers import Real
from pathlib import Path
from types import MappingProxyType
from typing import Literal, Protocol

import numpy as np
import numpy.typing as npt
from python.runfiles import runfiles

from ic.ledare.circuit import canonical, circuit_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2, sections
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import kernel, netlister, rawfile, session_cache, session_pb2
from ic.ledare.sim.gradient import Gradient, Place
from ic.ledare.sim.mismatch import Dealer, Estimated, Unit

_NGSPICE = "_main/tools/ngspice/ngspice"
_SOURCE_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")

IntegrationMethod = Literal["trapezoidal", "gear"]


def _number(value: float) -> str:
    """A number as SPICE text; also for numpy scalars, whose repr is not."""
    return repr(float(value))


SimulationError = kernel.SimulationError


# The relative tolerance of each analysis (ngspice's reltol), which ngspice
# keeps across analyses, so that each selects its own: 1e-6 for `Op` and
# `Dc`, whose figures may be differences of microvolts, where KLU at
# ngspice's default stops short of SPARSE's accuracy; the default, 1e-3, for
# AC and transient analyses, their own operating points included, at which
# KLU gives SPARSE's results, and which also bounds a transient's error per
# step (decisions/netlists_and_simulation.md).
_STATIC_RELTOL = "option reltol=1e-6"
_DEFAULT_RELTOL = "option reltol=1e-3"


def _reltol(option: str) -> float:
    """The relative tolerance that `option`, "option reltol=<value>", sets,
    and nothing else. Raises ValueError for any other option."""
    found = re.fullmatch(r"option reltol=(\S+)", option)
    if found is None:
        raise ValueError(f"{option!r} isn't an option that sets reltol alone")
    return float(found.group(1))


# The `Op`'s and `Dc`'s tolerance, as a number, read from the option that
# their commands say, so that a change of it moves it: for a check that
# holds a node's voltage at an operating point to a figure, which a node
# that ngspice puts at the figure exactly may pass by as much
# (ic/ledare/layout/signoff/voltages.py).
STATIC_RELTOL = _reltol(_STATIC_RELTOL)
# A transient's, alike, from the option that `Tran`'s command says: for the
# same check's activities, whose every time point ngspice converges to it.
TRANSIENT_RELTOL = _reltol(_DEFAULT_RELTOL)
# ngspice's absolute tolerance of a node's voltage, `vntol`, in volts: its
# default, as no deck and no PDK's `spiceinit` sets it, which a test of
# this module checks of every deck and both PDKs' descriptors.
VNTOL = 1e-6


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
        return f"{_STATIC_RELTOL}\nop"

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
            f"{_STATIC_RELTOL}\ndc V{self.source} {_number(self.start)} "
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
            f"{_DEFAULT_RELTOL}\nac dec {int(self.points_per_decade)} "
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
        return f"{_DEFAULT_RELTOL}\noption method={method}\n{command}"

    plot_prefix = "transient analysis"


class Analysis(Protocol):
    @property
    def plot_prefix(self) -> str: ...

    def command(self) -> str: ...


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


# The passive corner of typical resistors and capacitors, at which a
# condition that names none simulates (ic/ledare/spec/conditions.py).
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
            if device.WhichOneof("kind") in ("pdk_resistor", "pdk_capacitor"):
                return True
    return False


# How every deck ends.
_END = ".endc\n.end\n"


def _member(position: int) -> str:
    """The prefix of the names of the outputs of the request at `position`
    of a session of several (`combined_request`)."""
    return f"m{position}_"


def _own(request: session_pb2.SessionRequest, shared: int) -> str:
    """The lines of `request`'s deck after its `shared` ones, which set its
    sources and run its analyses, without the deck's end."""
    deck = request.deck
    if not 0 < shared <= len(deck) - len(_END) or not deck.endswith(_END):
        raise SimulationError(f"a deck that shares {shared} characters isn't one")
    if deck[shared - 1] != "\n":
        raise SimulationError("a deck's shared lines end at the end of a line")
    return deck[shared : len(deck) - len(_END)]


def combined_request(
    members: Sequence[tuple[session_pb2.SessionRequest, int]],
) -> session_pb2.SessionRequest:
    """One solver session of `members`, each a request and the length of
    its deck's lines that they all share (`_Simulator.shared_request`):
    those lines once, then each request's own, in their order, which set
    its sources and run its analyses, the request at position k writing
    its outputs as "m<k>_<name>" (`member_result`)."""
    first, length = members[0]
    shared = first.deck[:length]
    deck = [shared]
    outputs: list[session_pb2.Output] = []
    for position, (request, length) in enumerate(members):
        if request.deck[:length] != shared:
            raise SimulationError("requests of a session share different lines")
        own = _own(request, length)
        written = own.count(kernel.OUTPUT + "/")
        if written != len(request.outputs):
            raise SimulationError(
                f"a deck writes {written} outputs where its request names "
                f"{len(request.outputs)}"
            )
        prefix = _member(position)
        deck.append(own.replace(kernel.OUTPUT + "/", kernel.OUTPUT + "/" + prefix))
        outputs += [
            session_pb2.Output(
                name=prefix + output.name, plot_prefix=output.plot_prefix
            )
            for output in request.outputs
        ]
    deck.append(_END)
    return session_pb2.SessionRequest(
        deck="".join(deck), spiceinit=first.spiceinit, outputs=outputs
    )


def member_result(
    result: session_pb2.SessionResult, position: int, digest: str
) -> session_pb2.SessionResult:
    """The result of `digest`, the request at `position` of a session of
    several (`combined_request`), from `result`, the session's: its outputs
    under their own names."""
    prefix = _member(position)
    return session_pb2.SessionResult(
        request_digest=digest,
        waveforms=[
            session_pb2.Waveform(name=wave.name[len(prefix) :], raw=wave.raw)
            for wave in result.waveforms
            if wave.name.startswith(prefix)
        ],
    )


def _sources(bench: Block) -> dict[str, float]:
    """The DC values of the testbench's own independent sources, by name."""
    found = {
        device.name: getattr(device, kind).value.dc
        for device in bench.module.netlist.devices
        if (kind := device.WhichOneof("kind")) in ("voltage_source", "current_source")
    }
    return dict(sorted(found.items()))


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
        kind = device.WhichOneof("kind")
        if kind in ("voltage_source", "current_source"):
            getattr(device, kind).value.dc = 0.0
    base = top.name.rsplit("_", 1)[0]
    top.name = f"{base}_{canonical.module_hash(package, top.name)[:12]}"
    package.top = top.name
    return package


def _ngspice() -> tuple[str, dict[str, str]]:
    files = runfiles.Create()
    path = files.Rlocation(_NGSPICE) if files is not None else None
    if files is None or path is None or not Path(path).exists():
        raise SimulationError(
            "ngspice is not in the runfiles; depend on //tools/ngspice"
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
    session by, 0 if none (`_Simulator.shared_request`); and of a Monte
    Carlo sample's, the mismatches of Ledare's choosing whose units its
    netlist has, which no model of the PDK's draws, so that a spec's report
    can say which tests rest on each: Ledare's estimates whose cells' units
    it has, by their names (`Estimated`), which it varies, or leaves at
    their nominal values where the block declines the estimate, and the
    cells whose mismatch the copy of the models adds from the PDK's
    documented matching (`MismatchCell.added`), as the descriptor names
    them."""

    request: session_pb2.SessionRequest
    shared: int
    estimates: frozenset[str] = frozenset()
    added: frozenset[str] = frozenset()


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
    # (see ic/ledare/sim/gradient.py).
    gradient: Gradient | None = None
    # For Monte Carlo samples with mismatch: deal each device's random values
    # by its identity, with the copy of the models that takes them from each
    # instance (see ic/ledare/sim/mismatch.py), rather than let ngspice draw
    # them in the netlist's order.
    mismatch: bool = False
    # The corner of the resistors and capacitors (`Corner.passive_corners`
    # in the PDK's descriptor), as `corner` is of the MOSFETs; a circuit
    # without the PDK's (`pdk_passives`) simulates at the typical one.
    passive_corner: str = TYPICAL_PASSIVE_CORNER
    # Ledare's estimates of a mismatch that the PDK's models don't draw,
    # which a sample that deals mismatch deals too (`mismatch_models`; see
    # ic/ledare/pdk/mismatch_estimates.py): its condition's, which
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

    def _root(self) -> Path:
        assert self.pdk is not None
        if self.mismatch_models:
            return pdk_lib.mismatch_root(self.pdk)
        return pdk_lib.models_root(self.pdk)

    def shares(self, analyses: Sequence[Analysis]) -> bool:
        """Whether a deck of `analyses` may share its solver session with
        others (`shared_request`): operating points and AC analyses alone,
        without Monte Carlo seeds, whose `mc_source` would read the circuit
        again. Such a deck sets its testbench's own sources' DC values by
        `alter`, before its analyses, alone or not, so that a result never
        depends on what shares its session."""
        # Their classes exactly: a subclass whose command set another option
        # would leave it to the next request in a session.
        return self._seeds == (0,) and all(type(a) in (Op, Ac) for a in analyses)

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
        shared, own, _ = self._deck(bench, analyses, directory, probes)
        return shared + own

    def _deck(
        self,
        bench: Block,
        analyses: Sequence[Analysis],
        directory: Path,
        probes: Sequence[str],
    ) -> tuple[str, str, Dealer | None]:
        """The deck in two parts: the lines that a deck which `shares` its
        session shares with the decks of testbenches that differ from
        `bench` only in their own sources' DC values, which it writes at 0
        (`_structure`), up to what it saves; and the rest, which sets those
        values by `alter` and runs the analyses. "" and the whole deck for
        one that doesn't share. Then, for a sample that deals mismatch, what
        dealt it, which keeps what of Ledare's choosing it dealt."""
        shares = self.shares(analyses)
        package = _structure(bench) if shares else bench.package
        lines = [f"* ledare testbench {package.top}"]
        # KLU, which ngspice has but doesn't select (SPARSE is its default):
        # about three times faster on an extracted netlist's sweeps and
        # transients. Each analysis selects its tolerance (_STATIC_RELTOL).
        lines.append(".options klu")
        if self.pdk is not None:
            root = self._root()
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
            # copies of the models hold (ic/ledare/pdk/sections.py): with
            # `.lib "<file>" <section>`, ngspice reads the whole library,
            # every section's includes too, which was most of a session on
            # SKY130 (decisions/netlists_and_simulation.md). The MOSFET
            # corner's, then its passive corner's.
            for section in [*simulation.always, *corner.libs, *passives.libs]:
                own = sections.section_file(section.file, section.section)
                lines.append(f'.include "{root / own}"')
        for name, value in self.params:
            lines.append(f".param {name}={value}")
        lines.append(f".temp {_number(self.temperature_c)}")
        descriptor = self.pdk.descriptor if self.pdk is not None else None
        places = _places(bench) if self.gradient is not None else None
        if places is not None and bench.name in places:
            places[package.top] = places.pop(bench.name)
        dealer = Dealer() if self.mismatch_models else None
        circuit = netlister.circuit(
            package,
            descriptor,
            self.gradient,
            places,
            dealer,
            _units(bench) if dealer is not None else None,
            self.estimated,
        )
        # Each device's random values, which each seed sets (below).
        for draw in dealer.draws if dealer is not None else ():
            lines.append(f".param {draw.parameter}=0")
        lines.append("")
        lines.append(circuit)
        lines.append(".control")
        lines.append("set filetype=binary")
        save = "save " + " ".join(_saved(bench, probes))
        # ngspice seeds its random numbers from its process ID at startup, so
        # the values drawn while loading the deck are not reproducible. Each
        # seed draws its own with setseed and mc_source instead. (A
        # ".option seed" would be re-applied by every mc_source.) Mismatch
        # is the deck's own: each seed sets every device's values, which
        # mc_source reads the circuit with.
        shared = ""
        for seed in self._seeds:
            if seed:
                lines.append(f"setseed {seed}")
                for draw in dealer.draws if dealer is not None else ():
                    lines.append(
                        f"alterparam {draw.parameter}={_number(draw.value(seed))}"
                    )
                lines.append("mc_source")
            # After mc_source too, which re-reads the circuit.
            lines.append(save)
            if shares:
                # What the decks of testbenches that differ only in their
                # sources' values share ends here. Each then sets its own,
                # overriding what the analyses before it in a session set.
                shared = "\n".join(lines) + "\n"
                lines = _source_commands(bench, _sources(bench))
            for index, analysis in enumerate(analyses):
                # A failed analysis must not write the previous plot, even
                # when both analyses have the same plot type. Circuit state
                # and the current mismatch realization remain in place.
                lines.append("destroy all")
                if isinstance(analysis, Op):
                    lines.extend(_source_commands(bench, analysis.sources))
                lines.append(analysis.command())
                lines.append(f"write {directory / f'{seed}_{index}.raw'} all")
        return shared, "\n".join(lines) + "\n" + _END, dealer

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
        solver session may simulate together (ic/ledare/spec/combined.py);
        0 for a request that simulates alone."""
        lowered = self.lowered(bench, analyses, probes)
        return lowered.request, lowered.shared

    def lowered(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str] = ()
    ) -> Lowered:
        """The request, as `shared_request` gives it, and what of Ledare's
        choosing its netlist deals (`Lowered`)."""
        if bench.module.kind != circuit_pb2.Module.TESTBENCH:
            raise SimulationError(f"{bench.name} is not a testbench")
        if not analyses:
            raise SimulationError("a simulation needs at least one analysis")
        shared, own, dealer = self._deck(bench, analyses, Path(kernel.OUTPUT), probes)
        spiceinit = self.pdk.descriptor.simulation.spiceinit if self.pdk else ()
        if self.pdk is not None:
            root = str(self._root())
            shared = shared.replace(root, kernel.MODELS)
            own = own.replace(root, kernel.MODELS)
            # With soacheck, ngspice adds `.param SWSOA=1` after each `.lib`
            # line, and so not where a deck includes a section's file.
            if any(re.search(r"soacheck", line, re.IGNORECASE) for line in spiceinit):
                raise SimulationError(
                    f"{self.pdk.name}'s spiceinit sets soacheck, which a deck that "
                    "includes its library sections' files doesn't honour"
                )
        request = session_pb2.SessionRequest(
            deck=shared + own,
            spiceinit=spiceinit,
            outputs=[
                session_pb2.Output(
                    name=f"{seed}_{index}.raw", plot_prefix=a.plot_prefix
                )
                for seed in self._seeds
                for index, a in enumerate(analyses)
            ],
        )
        return Lowered(
            request,
            len(shared),
            frozenset(dealer.estimates) if dealer is not None else frozenset(),
            frozenset(dealer.added) if dealer is not None else frozenset(),
        )

    def _simulate(
        self, bench: Block, analyses: Sequence[Analysis], probes: Sequence[str]
    ) -> list[list[rawfile.Plot]]:
        ngspice, environment = _ngspice()
        result = session_cache.execute(
            self.request(bench, analyses, probes),
            self._root() if self.pdk else Path("."),
            ngspice,
            environment,
            timeout=300,
        )
        waveforms = {wave.name: wave.raw for wave in result.waveforms}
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
        kind = device.WhichOneof("kind")
        if kind not in ("voltage_source", "current_source"):
            raise SimulationError(
                f"source {name!r} of {bench.name} is {kind}, not an independent "
                "voltage or current source"
            )
        commands.append(
            f"alter {netlister.spice_name(device, None)} dc = {_number(value)}"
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


def _saved(bench: Block, probes: Sequence[str]) -> list[str]:
    """The vectors to save: the testbench's nets (but ground), its voltage
    sources' currents and the probed nets inside instances."""
    module = bench.module
    grounds = {p.name for p in module.ports if p.role == circuit_pb2.Port.GROUND}
    vectors = [f"v({net})" for net in module.netlist.nets if net not in grounds]
    vectors += [
        f"i({netlister.spice_name(device, None)})"
        for device in module.netlist.devices
        if device.WhichOneof("kind") == "voltage_source"
    ]
    return vectors + [probe_vector(bench, probe) for probe in probes]


def _spice_nodes(spice: str) -> set[str]:
    """The nodes of SPICE text: the subcircuits' pins and the nodes that
    elements connect (not their names, models or parameters)."""
    nodes: set[str] = set()
    for line in spice.splitlines():
        words = [word for word in line.split() if "=" not in word]
        if not words or words[0].startswith(("*", "+")):
            continue
        kind = words[0][0].upper()
        if words[0].lower() == ".subckt":
            nodes.update(words[2:])
        elif kind in "RCLVIDB":
            nodes.update(words[1:3])
        elif kind == "M":
            nodes.update(words[1:5])
        elif kind == "X":
            nodes.update(words[1:-1])
    return nodes


def probe_vector(bench: Block, probe: str) -> str:
    """The vector of a net inside an instance of `bench`, by its path of
    instances: "DUT.mid", "DUT.X1.mid", or "DUT.M1.d" for a net named "M1.d".

    In a module of SPICE text, such as an extracted layout, the rest of the
    path names a net of its netlist, where the nets inside the blocks that
    the layout placed are named with the SPICE names of their instances
    (`XX1.mid`), as ngspice names them when it flattens the schematic.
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
            nodes = _spice_nodes(module.external_spice.spice)
            for k in range(len(rest)):
                net = ".".join([f"X{p}" for p in rest[:k]] + [".".join(rest[k:])])
                if net in nodes:
                    return f"v({'.'.join([*path, net])})"
            raise SimulationError(
                f"probe {probe!r}: {module.name} has no net {'.'.join(rest)!r}"
            )
        if ".".join(rest) in module.netlist.nets:
            if not path:
                raise SimulationError(
                    f"probe {probe!r} is not inside an instance; the testbench's "
                    "own nets are always saved"
                )
            return f"v({'.'.join([*path, '.'.join(rest)])})"
        instance = next((i for i in module.netlist.instances if i.name == part), None)
        if instance is None:
            raise SimulationError(
                f"probe {probe!r}: {module.name} has no instance {part!r} or net "
                f"{'.'.join(rest)!r}"
            )
        path.append(f"x{part}")
        module = modules[instance.module]
    raise SimulationError(f"probe {probe!r} is an instance, not a net")


def clear_cache() -> None:
    """Forgets all cached results, e.g. for tests."""
    with _locks_lock:
        _cache.clear()
        _locks.clear()


def _tail(log: str, lines: int = 30) -> str:
    return "\n".join(log.splitlines()[-lines:])
