"""Plan declared measurements, advance explicit workflows and bind readers."""

from __future__ import annotations

import functools
import hashlib
import subprocess
import tempfile
import threading
from collections import OrderedDict
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf import symbol_database
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import stress_estimates
from ledare.schematic.schematic import Block
from ledare.sim import kernel, rawfile, readback, session_cache, session_pb2, stress
from ledare.sim.mismatch import Estimated
from ledare.sim.simulator import Result, _ngspice, member_result
from ledare.spec import preparation_pb2
from ledare.spec import spec as spec_lib
from ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementCall,
    MeasurementData,
    Simulation,
    Step,
    _freeze,
)
from ledare.spec.conditions import Condition


@dataclass(frozen=True)
class _Analysis:
    text: str
    plot_prefix: str

    def command(self) -> str:
        return self.text


class Results:
    """Bounded lazy access to complete session artifacts: in `directories`
    those simulated with the PDK's models, and in `mismatch_directories`
    those simulated with the copy that deals mismatch by device. A result is
    named by its request's digest and its models
    (`PreparedSession.mismatch_models`), as the request doesn't say which;
    a request that a session of several simulated, which `combined` names
    (its plan's `Preparation.combined`), is read from its session's, with
    those models."""

    def __init__(
        self,
        directories: Sequence[Path] = (),
        mismatch_directories: Sequence[Path] = (),
        combined: Sequence[preparation_pb2.CombinedSession] = (),
    ) -> None:
        self.directories = tuple(directories)
        self.mismatch_directories = tuple(mismatch_directories)
        # By a member's digest and models: its session's digest, its
        # position there, and the outputs that its members share.
        self.members: dict[tuple[str, bool], tuple[str, int, tuple[str, ...]]] = {}
        self.combine(combined)
        self.cache: OrderedDict[tuple[str, bool], session_pb2.SessionResult] = (
            OrderedDict()
        )
        self.lock = threading.Lock()

    def combine(self, combined: Sequence[preparation_pb2.CombinedSession]) -> None:
        """Read the requests that `combined`'s sessions simulated from
        theirs, as well."""
        for session in combined:
            for position, member in enumerate(session.members):
                self.members[(member, session.mismatch_models)] = (
                    session.digest,
                    position,
                    tuple(session.shared_outputs),
                )

    @classmethod
    def from_runfiles(
        cls,
        paths: Sequence[str],
        mismatch_paths: Sequence[str],
        combined: Sequence[preparation_pb2.CombinedSession] = (),
    ) -> Results:
        """Resolve result trees, including empty stages absent from a manifest.

        Empty tree artifacts have no manifest entries. Omit unresolved roots;
        read() still requires every result referenced by a measurement.
        """
        files = runfiles.Create()
        if files is None and (paths or mismatch_paths):
            raise FileNotFoundError("simulation results are not in the runfiles")

        def resolved(chosen: Sequence[str]) -> list[Path]:
            return [
                Path(located)
                for path in chosen
                if files is not None and (located := files.Rlocation(path)) is not None
            ]

        return cls(resolved(paths), resolved(mismatch_paths), combined)

    def read(self, digest: str, mismatch_models: bool) -> session_pb2.SessionResult:
        with self.lock:
            if (digest, mismatch_models) in self.members:
                session, position, shared = self.members[(digest, mismatch_models)]
                return member_result(
                    self._read(session, mismatch_models), position, digest, shared
                )
            return self._read(digest, mismatch_models)

    def _read(self, digest: str, mismatch_models: bool) -> session_pb2.SessionResult:
        key = (digest, mismatch_models)
        if key in self.cache:
            self.cache.move_to_end(key)
            return self.cache[key]
        directories = self.mismatch_directories if mismatch_models else self.directories
        for directory in directories:
            path = directory / (digest + ".binpb")
            if path.is_file():
                result = session_pb2.SessionResult.FromString(path.read_bytes())
                if result.request_digest != digest:
                    raise ValueError(f"result identity mismatch for {digest}")
                self.cache[key] = result
                while len(self.cache) > 8:
                    self.cache.popitem(last=False)
                return result
        raise ValueError(
            f"missing simulation result {digest}"
            + (" with the models that deal mismatch" if mismatch_models else "")
        )


def _state(value: preparation_pb2.WorkflowState) -> Message | None:
    if not value.type_name:
        return None
    kind = symbol_database.Default().GetSymbol(value.type_name)
    state = kind()
    state.ParseFromString(value.payload)
    return state


def _set_state(invocation: preparation_pb2.PreparedInvocation, state: Message) -> None:
    assert state.DESCRIPTOR is not None
    invocation.state.type_name = state.DESCRIPTOR.full_name
    invocation.state.payload = state.SerializeToString(deterministic=True)


def check_read_back(
    session: preparation_pb2.PreparedSession,
    stressed: Iterable[preparation_pb2.StressedSession],
    raw: Mapping[str, bytes],
    cells: Callable[[], Mapping[str, stress.Coefficients]] | None,
    invocation: str,
) -> None:
    """Of `session`, whose result's outputs are `raw`, by their names, where
    its deck read back what ngspice simulated of Ledare's estimate of each
    finger's stress (`PreparedSession.read_back`): each instance held to the
    estimate, by the coefficients that `cells` gives, at the scales that
    `stressed`, its invocation's, carries of it, and ngspice's counts of its
    instances to those that its netlist wrote (`PreparedSession.mosfets` and
    `fingers`); raises a `readback.ReadbackError` where ngspice simulated it
    otherwise or wrote no read-back that reads, naming the invocation
    `invocation`, the session and the instance, so that no measurement reads
    such a session, and a ValueError where no coefficients are given. A
    session that read nothing back passes. As `data_of` holds a pool's
    sessions, and `data_run.answered_alone` a call's."""
    if not session.read_back:
        return
    if cells is None:
        raise ValueError(
            f"{session.digest} read back what ngspice simulated, which "
            "no coefficients were given to check"
        )
    scales = {
        scale
        for found in stressed
        if (found.digest, found.mismatch_models)
        == (session.digest, session.mismatch_models)
        for module in found.modules
        for scale in module.scales
    }
    label = f"{invocation}: session {session.digest}"
    try:
        found = readback.checked(
            raw,
            session.read_back,
            [session.seed],
            session.mismatch_models,
            scales,
            cells(),
            mosfets=session.mosfets,
            fingers=session.fingers,
        )
    except readback.ReadbackError as error:
        # A read-back that doesn't read, or none, named as a problem is.
        raise type(error)(f"{label}: {error}") from error
    readback.raise_problems(found, label)


def data_of(
    invocation: preparation_pb2.PreparedInvocation,
    results: Results,
    cells: Callable[[], Mapping[str, stress.Coefficients]] | None = None,
) -> MeasurementData:
    """The data of `invocation`'s last stage's sessions, which `results`
    reads. Of a session whose deck read back what ngspice simulated of
    Ledare's estimate of each finger's stress (`PreparedSession.read_back`),
    it holds each instance to the estimate, by the coefficients that `cells`
    gives (`Catalog.cells`), at the scale that the session's
    netlist carries (`PreparedInvocation.stressed`), and ngspice's counts of
    its instances to those that its netlist wrote, and raises a
    `readback.ReadbackError` where ngspice simulated it otherwise
    (`check_read_back`), naming the instance and what it had, so that no
    measurement reads such a session."""
    sessions: list[tuple[Result, ...]] = []
    for session in invocation.sessions:
        raw = {
            wave.name: wave.raw
            for wave in results.read(session.digest, session.mismatch_models).waveforms
        }
        check_read_back(session, invocation.stressed, raw, cells, invocation.id)
        if len(session.commands) != len(session.plot_prefixes):
            raise ValueError("invalid session analysis metadata")
        analyses = []
        for index, (command, prefix) in enumerate(
            zip(session.commands, session.plot_prefixes)
        ):
            name = f"{session.seed}_{index}.raw"
            if name not in raw:
                raise ValueError(f"missing analysis {name} in {session.digest}")
            plots = rawfile.read(raw[name])
            if len(plots) != 1 or not plots[0].name.lower().startswith(prefix):
                raise ValueError(f"invalid analysis {name} in {session.digest}")
            for vector in plots[0].vectors.values():
                vector.setflags(write=False)
            analyses.append(Result(_Analysis(command, prefix), plots[0]))
        sessions.append(tuple(analyses))
    return MeasurementData(tuple(sessions), _state(invocation.state))


@dataclass(frozen=True)
class Entry:
    id: str
    case: tuple[str, int]
    bench: Bench
    call: MeasurementCall[Any, Any]


def _stress_scales(block: Block) -> tuple[tuple[str, float], ...]:
    """The scales of Ledare's estimate of each finger's stress that `block`
    and the blocks that it places carry (`Block.stress_scale`), by module,
    which the netlister writes on their extracted MOSFETs' instances: what
    of a block's simulations its package doesn't say, so that a plan
    prepared at another scale belongs to another circuit."""
    found: set[tuple[str, float]] = set()

    def walk(inner: Block) -> None:
        if inner.stress_scale is not None:
            found.add((inner.name, inner.stress_scale))
        for placed in inner.blocks.values():
            walk(placed)

    walk(block)
    return tuple(sorted(found))


def _configuration(value: object) -> object:
    """Stable configuration identity; never execute a preparation or reader."""
    if isinstance(value, Block):
        return (
            "block",
            value.package.SerializeToString(deterministic=True),
            _stress_scales(value),
        )
    if isinstance(value, pdk_lib.Pdk):
        return ("pdk", value.descriptor.SerializeToString(deterministic=True))
    if isinstance(value, Condition):
        return ("condition", repr(value))
    if isinstance(value, spec_lib.Spec):
        return (
            "spec",
            type(value).__module__,
            type(value).__qualname__,
            _configuration(value.dut),
            _configuration(value.pdk),
            _configuration(value.parameters),
            _configuration(value.requirements),
        )
    if isinstance(value, (tuple, list)):
        return (type(value).__name__, tuple(_configuration(item) for item in value))
    if isinstance(value, dict):
        return (
            "dict",
            tuple(sorted((key, _configuration(item)) for key, item in value.items())),
        )
    return _freeze(value)


def _entry_identity(entry: Entry) -> bytes:
    method = entry.call.method()
    configuration = tuple(
        (name, _configuration(value))
        for name, value in sorted(vars(entry.bench).items())
        if name != "_prepared"
    )
    return repr(
        (
            entry.id,
            type(entry.bench).__module__,
            type(entry.bench).__qualname__,
            method.__name__,
            entry.call.key(entry.bench)[1:],
            configuration,
        )
    ).encode()


class Catalog:
    """Resolve declarations only. Neither spec checks nor measurement
    readers run. Each condition of a bench carries `estimated`, Ledare's
    estimates of a mismatch that the PDK's models don't draw, which a
    Monte Carlo sample's netlist deals (`Condition.estimated`): those that
    the check's planning loaded (ledare/pdk/mismatch_estimates.py)."""

    def __init__(
        self,
        instance: spec_lib.Spec,
        tests: Sequence[str] = (),
        *,
        estimated: Sequence[Estimated],
        cells: Mapping[str, stress.Coefficients] | None = None,
    ) -> None:
        self._cells = cells
        self.entries: list[Entry] = []
        # The benches of an explicit declaration's case (`for_bench`), which
        # `bind` gives back; a spec's test cases have none.
        self.arguments: dict[tuple[str, int], tuple[object, ...]] = {}
        # Each test case's measurements, by the names that its test's
        # parameters receive them by: whether it is a population, and its
        # entry in each sample.
        self.measured: dict[tuple[str, int], dict[str, tuple[bool, list[Entry]]]] = {}
        identity = hashlib.sha256()
        identity.update(instance.dut.package.SerializeToString(deterministic=True))
        identity.update(repr(_stress_scales(instance.dut)).encode())
        identity.update(instance.pdk.descriptor.SerializeToString(deterministic=True))
        identity.update(instance.parameters.SerializeToString(deterministic=True))
        identity.update(instance.requirements.SerializeToString(deterministic=True))
        names = {
            name
            for name in dir(type(instance))
            if spec_lib.conditions_of(getattr(type(instance), name)) is not None
        }
        if unknown := set(tests) - names:
            raise ValueError(
                f"{type(instance).__name__} has no test {', '.join(sorted(unknown))}"
            )
        for name in sorted(set(tests) if tests else names):
            method = getattr(type(instance), name)
            declared = spec_lib.conditions_of(method)
            assert declared is not None
            for index, resolved in enumerate(declared.resolve(instance.pdk)):
                case = (name, index)
                condition = replace(resolved, estimated=tuple(estimated))
                identity.update(repr((case, condition)).encode())
                measured: dict[str, tuple[bool, list[Entry]]] = {}
                for key, declaration in spec_lib.measurements_of(method).items():
                    population = isinstance(
                        declaration, (spec_lib.MonteCarlo, spec_lib.Gradients)
                    )
                    conditions = (
                        declaration.conditions(condition) if population else [condition]
                    )
                    own = declaration.bench if population else declaration
                    samples: list[Entry] = []
                    for sample, at in enumerate(conditions):
                        used = spec_lib.declared_use(own, instance, at)
                        identifier = f"{name}/{index}/{key}/{sample}"
                        samples.append(
                            Entry(identifier, case, used.bench, used.calls[0])
                        )
                    self.entries.extend(samples)
                    measured[key] = (population, samples)
                self.measured[case] = measured
        for entry in self.entries:
            identity.update(_entry_identity(entry))
        self.identity = identity.hexdigest()

    @classmethod
    def empty(cls) -> Catalog:
        """A workflow with no required measurements."""
        catalog = cls.__new__(cls)
        catalog.entries = []
        catalog.arguments = {("bench", 0): ()}
        catalog.measured = {}
        catalog.identity = hashlib.sha256(b"").hexdigest()
        return catalog

    @classmethod
    def for_bench(cls, *uses: BenchUse) -> Catalog:
        """An explicit tool/test declaration, outside block code: the
        measurements of one bench or more, as one case, whose arguments are
        the benches in their order. The benches are of one PDK, as `local`
        simulates them with its models."""
        if not uses:
            raise ValueError("a declaration names at least one bench")
        catalog = cls.__new__(cls)
        catalog._cells = None
        calls = [(used.bench, call) for used in uses for call in used.calls]
        catalog.entries = [
            Entry(f"bench/{index}", ("bench", 0), bench, call)
            for index, (bench, call) in enumerate(calls)
        ]
        catalog.arguments = {("bench", 0): tuple(used.bench for used in uses)}
        catalog.measured = {}
        catalog.identity = hashlib.sha256(
            b"".join(_entry_identity(entry) for entry in catalog.entries)
        ).hexdigest()
        return catalog

    @property
    def cells(self) -> Mapping[str, stress.Coefficients]:
        """The coefficients of Ledare's estimates of each finger's stress, by
        the cell that they shift, against which the sessions that read back
        what ngspice simulated are held (`data_of`): those that the catalog
        was given, the estimates that a check loaded, or else its PDK's own,
        from the libraries of their coefficients (`stress_estimates`)."""
        if self._cells is None:
            if not self.entries:
                return {}
            pdk = self.entries[0].bench.condition.pdk
            self._cells = stress_estimates.coefficients(pdk)
        return self._cells

    def validate(
        self, plan: preparation_pb2.Preparation, complete: bool = False
    ) -> dict[str, preparation_pb2.PreparedInvocation]:
        if plan.identity != self.identity:
            raise ValueError(
                "prepared measurements belong to another circuit or population"
            )
        found = {invocation.id: invocation for invocation in plan.invocations}
        if len(found) != len(plan.invocations) or set(found) != {
            entry.id for entry in self.entries
        }:
            raise ValueError(
                "prepared measurements have incomplete or duplicate invocation coverage"
            )
        if complete and any(not item.complete for item in found.values()):
            raise ValueError("a multistage measurement exceeded its allocated stages")
        return found

    def _hold(
        self, case: tuple[str, int], plan: preparation_pb2.Preparation, results: Results
    ) -> None:
        """Gives each bench of `case` its measurements' data, which their
        methods read, until `release`."""
        found = self.validate(plan, complete=True)
        for entry in self.entries:
            if entry.case == case:
                if not hasattr(entry.bench, "_prepared"):
                    entry.bench._prepared = {}
                entry.bench._prepared[entry.call.key(entry.bench)] = data_of(
                    found[entry.id], results, lambda: self.cells
                )

    def bind(
        self, case: tuple[str, int], plan: preparation_pb2.Preparation, results: Results
    ) -> tuple[object, ...]:
        """The benches of `case` of an explicit declaration (`for_bench`),
        each holding its measurements' data, which their methods read."""
        if case not in self.arguments:
            raise ValueError(
                f"{case} is no explicit declaration's: a spec's test case is "
                "read with Catalog.read, which gives its measurements' results"
            )
        self._hold(case, plan, results)
        return self.arguments[case]

    def read(
        self, case: tuple[str, int], plan: preparation_pb2.Preparation, results: Results
    ) -> dict[str, object]:
        """The results of the measurements of test case `case`, by the
        names that its test receives them by: a population's as its
        `Samples`."""
        self._hold(case, plan, results)
        return {
            key: (
                spec_lib.Samples(
                    tuple(entry.call.read(entry.bench) for entry in samples)
                )
                if population
                else samples[0].call.read(samples[0].bench)
            )
            for key, (population, samples) in self.measured[case].items()
        }

    def release(self, case: tuple[str, int]) -> None:
        for entry in self.entries:
            if entry.case == case and hasattr(entry.bench, "_prepared"):
                entry.bench._prepared.clear()


def plan_stage(
    catalog: Catalog,
    previous: preparation_pb2.Preparation | None,
    results: Results,
    requests: Path,
    stages: int,
) -> preparation_pb2.Preparation:
    """A stage's plan of every entry of `catalog`, after `previous`, the
    merged plan of the stage before, whose results `results` reads, or
    None for the first; it writes the requests that no earlier stage
    simulated in `requests`, and allows a measurement `stages` stages."""
    if stages < 1:
        raise ValueError("invalid stage capacity")
    for entry in catalog.entries:
        if entry.call.method().max_stages > stages:
            raise ValueError(
                f"{entry.id} requires {entry.call.method().max_stages} stages; BUILD allocates {stages}"
            )
    old = catalog.validate(previous) if previous is not None else {}
    seen = _seen([previous] if previous is not None else [])
    plan = preparation_pb2.Preparation(identity=catalog.identity)
    _record_seen(plan, seen)
    # Carried on, so that the stages after read the requests that sessions
    # of several simulated.
    if previous is not None:
        plan.combined.extend(previous.combined)
    requests.mkdir(parents=True, exist_ok=True)
    for entry in catalog.entries:
        method, bench, call = entry.call.method(), entry.bench, entry.call
        invocation = preparation_pb2.PreparedInvocation(id=entry.id)
        if previous is None:
            prepared = method.prepare(bench, *call.args, **call.kwargs)
            if isinstance(prepared, Step):
                if method.advance is None:
                    raise ValueError(f"{entry.id}: Step requires advance")
                simulations = prepared.simulations
                _set_state(invocation, prepared.state)
            else:
                if method.advance is not None:
                    raise ValueError(
                        f"{entry.id}: adaptive preparation must return Step"
                    )
                simulations = (
                    (prepared,) if isinstance(prepared, Simulation) else prepared
                )
                invocation.complete = True
            invocation.stages = 1
        else:
            invocation.CopyFrom(old[entry.id])
            if invocation.complete:
                plan.invocations.append(invocation)
                continue
            if method.advance is None:
                raise ValueError(f"{entry.id}: unfinished measurement without advance")
            next_step = method.advance(
                bench,
                data_of(invocation, results, lambda: catalog.cells),
                *call.args,
                **call.kwargs,
            )
            if isinstance(next_step, Done):
                _set_state(invocation, next_step.state)
                invocation.complete = True
                plan.invocations.append(invocation)
                continue
            if not isinstance(next_step, Step):
                raise TypeError(f"{entry.id}: advance must return Step or Done")
            if invocation.stages >= method.max_stages:
                raise ValueError(
                    f"{entry.id} exceeded its {method.max_stages} stage budget"
                )
            invocation.stages += 1
            _set_state(invocation, next_step.state)
            del invocation.sessions[:]
            simulations = next_step.simulations
        if not simulations:
            raise ValueError(f"{entry.id}: a measurement step must request simulations")
        for simulation in simulations:
            lowered = simulation.lowered()
            request = lowered.request
            digest = kernel.digest(request)
            dealt = simulation.mismatch_models
            if digest not in seen[dealt]:
                (requests / (digest + ".binpb")).write_bytes(
                    request.SerializeToString(deterministic=True)
                )
            invocation.sessions.add(
                digest=digest,
                seed=simulation.condition.sample,
                commands=[analysis.command() for analysis in simulation.analyses],
                plot_prefixes=[
                    analysis.plot_prefix for analysis in simulation.analyses
                ],
                mismatch_models=dealt,
                shared=lowered.shared,
                seams=lowered.seams,
                estimates=sorted(lowered.estimates),
                added=sorted(lowered.added),
                read_back=lowered.read_back,
                mosfets=lowered.mosfets,
                fingers=lowered.fingers,
            )
            # Kept across the stages, which replace `sessions`.
            if lowered.stressed:
                invocation.stressed.add(
                    digest=digest,
                    mismatch_models=dealt,
                    read_back=lowered.read_back,
                    mosfets=lowered.mosfets,
                    fingers=lowered.fingers,
                    modules=[
                        preparation_pb2.StressedModule(
                            module=found.module,
                            instances=found.instances,
                            scaled=found.scaled,
                            scales=sorted(found.scales),
                        )
                        for found in sorted(lowered.stressed, key=lambda f: f.module)
                    ],
                )
        plan.invocations.append(invocation)
    # By their ids, as merging writes them, so that a round whose previous
    # plan is complete, which the planning tool copies without the catalog
    # (ledare/spec/merge/copy.rs), writes them in the same order.
    plan.invocations.sort(key=lambda invocation: invocation.id)
    return plan


def _seen(plans: Sequence[preparation_pb2.Preparation]) -> dict[bool, set[str]]:
    """The digests of the requests that `plans`' earlier stages simulated,
    by whether they simulated with the models that deal mismatch."""
    return {
        False: {digest for plan in plans for digest in plan.seen_requests},
        True: {digest for plan in plans for digest in plan.seen_mismatch_requests},
    }


def _record_seen(plan: preparation_pb2.Preparation, seen: dict[bool, set[str]]) -> None:
    del plan.seen_requests[:]
    plan.seen_requests.extend(sorted(seen[False]))
    del plan.seen_mismatch_requests[:]
    plan.seen_mismatch_requests.extend(sorted(seen[True]))


_MERGE = "_main/ledare/spec/merge/preparation_merge"


@functools.cache
def _merge_tool() -> str:
    files = runfiles.Create()
    path = files.Rlocation(_MERGE) if files is not None else None
    if path is None:
        raise RuntimeError(f"cannot find the merge tool ({_MERGE}) in runfiles")
    return path


def merge(
    manifest: Path,
    directory: Path,
    output: Path,
    mismatch_output: Path | None = None,
) -> preparation_pb2.Preparation:
    """A stage's plan, in `manifest`, merged, and the solver sessions of its
    requests, in `directory`, in `output`: a request alone, or a session
    for several that share their lines, which the plan's `combined` records
    with those of the earlier stages; but those of sessions that simulate
    with the models that deal mismatch (`PreparedSession.mismatch_models`)
    in `mismatch_output`, whose solvers take that copy of the models,
    merged alike apart from the others; a request that sessions simulate
    with both is in both. The merge tool (ledare/spec/merge), which a
    pool's `LedareMerge` actions run, merges them; a ValueError says why it
    can't."""
    with tempfile.TemporaryDirectory(prefix="ledare-merge-") as temporary:
        plan = Path(temporary) / "plan.binpb"
        completed = subprocess.run(
            [
                _merge_tool(),
                f"--manifest={manifest}",
                f"--requests={directory}",
                f"--output={plan}",
                f"--requests-output={output}",
                *(
                    [f"--mismatch-requests-output={mismatch_output}"]
                    if mismatch_output is not None
                    else []
                ),
            ],
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            # The status too, as a tool that a signal stops says nothing.
            raise ValueError(
                f"the merge tool exited with {completed.returncode}: "
                + completed.stderr.decode(errors="replace").strip()
            )
        return preparation_pb2.Preparation.FromString(plan.read_bytes())


def local(
    catalog: Catalog, directory: Path, *, timeout: int = 3600
) -> tuple[preparation_pb2.Preparation, Results]:
    """The same protocol for sweeps and standalone tools, without Bazel,
    which merges each stage with the pool's merge tool, and reads a session
    when it simulates it, as several of a sweep's variants prepare at
    once. The merge copies each of a stage's requests, or the session that
    it shares, into `sessions_<stage>` beside `requests_<stage>`, as a
    pool's does, so that a stage's requests take twice their space in
    `directory`, which counts for a large block's extracted stages."""
    if type(timeout) is not int or timeout < 1:
        raise ValueError("simulation timeout must be a positive integer")
    capacity = max(
        (entry.call.method().max_stages for entry in catalog.entries), default=1
    )
    results = Results()
    previous = None
    ngspice, environment = _ngspice()
    for stage in range(capacity + 1):
        requests = directory / f"requests_{stage}"
        plan = plan_stage(catalog, previous, results, requests, capacity)
        if stage == capacity:
            catalog.validate(plan, complete=True)
            return plan, results
        out = {
            False: directory / f"results_{stage}",
            True: directory / f"mismatch_results_{stage}",
        }
        for path in out.values():
            path.mkdir()
        # The stage's solver sessions, as a pool's merging makes them: each
        # request once, and a session for those that share their lines.
        manifest = directory / f"plan_{stage}.binpb"
        manifest.write_bytes(plan.SerializeToString(deterministic=True))
        sessions = {
            False: directory / f"sessions_{stage}",
            True: directory / f"mismatch_sessions_{stage}",
        }
        merged = merge(manifest, requests, sessions[False], sessions[True])
        seen = _seen([plan])
        fresh = {
            False: sorted(set(merged.seen_requests) - seen[False]),
            True: sorted(set(merged.seen_mismatch_requests) - seen[True]),
        }
        earlier = {
            (session.digest, session.mismatch_models) for session in plan.combined
        }
        new = {
            (tuple(session.members), session.mismatch_models): session
            for session in merged.combined
            if (session.digest, session.mismatch_models) not in earlier
        }
        work: list[tuple[tuple[str, ...], bool]] = []
        for dealt in (False, True):
            shared = [members for members, models in new if models == dealt]
            together = {member for members in shared for member in members}
            work.extend(
                (members, dealt)
                for members in sorted(
                    [*((d,) for d in fresh[dealt] if d not in together), *shared]
                )
            )
        invoked: dict[str, list[str]] = {}
        for invocation in plan.invocations:
            for session in invocation.sessions:
                invoked.setdefault(session.digest, []).append(invocation.id)

        def simulate(
            item: tuple[tuple[str, ...], bool],
        ) -> preparation_pb2.CombinedSession | None:
            members, dealt = item
            session = new.get(item)
            digest = session.digest if session is not None else members[0]
            request = session_pb2.SessionRequest.FromString(
                (sessions[dealt] / f"{digest}.binpb").read_bytes()
            )
            # The catalog belongs to one PDK, including sampled conditions.
            pdk = catalog.entries[0].bench.condition.pdk
            root = pdk_lib.mismatch_root(pdk) if dealt else pdk_lib.models_root(pdk)
            try:
                result = session_cache.execute(
                    request, root, ngspice, environment, timeout=timeout
                )
            except kernel.SimulationError as error:
                if len(members) == 1:
                    raise
                ids = sorted(id for member in members for id in invoked[member])
                raise kernel.SimulationError(
                    f"a session of {len(members)} requests failed, which fails "
                    f"each of them: {', '.join(ids)}; {error}"
                ) from error
            (out[dealt] / f"{digest}.binpb").write_bytes(
                result.SerializeToString(deterministic=True)
            )
            return session

        # In an order of this process's where a sweep's variants share
        # results, so that those checked at once simulate different
        # requests first; the plan's sessions in `work`'s.
        order = session_cache.spread(work)
        done = dict(zip(order, map_conditions(simulate, order)))
        combined = [found for item in work if (found := done[item])]
        for dealt, digests in fresh.items():
            seen[dealt].update(digests)
        _record_seen(plan, seen)
        plan.combined.extend(combined)
        results.combine(combined)
        results.directories += (out[False],)
        results.mismatch_directories += (out[True],)
        previous = plan
    raise AssertionError("unreachable")


B = TypeVar("B", bound=Bench)


def prepare(used: BenchUse[B], *, timeout: int = 3600) -> B:
    """Execute an explicit declaration for a standalone tool or framework test.

    A spec's tests receive their measurements' results from their runner
    instead. This executor is intentionally outside the modules block code
    is allowed to import.
    """
    import tempfile

    catalog = Catalog.for_bench(used)
    with tempfile.TemporaryDirectory(prefix="ledare-bench-") as temporary:
        plan, results = local(catalog, Path(temporary), timeout=timeout)
        catalog.bind(("bench", 0), plan, results)
    return used.bench
