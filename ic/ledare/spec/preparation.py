"""Plan declared measurements, advance explicit workflows and bind readers."""

from __future__ import annotations

import hashlib
import inspect
import threading
from collections import OrderedDict
from collections.abc import Sequence
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf import symbol_database
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare.parallel import map_conditions
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import kernel, rawfile, session_cache, session_pb2
from ic.ledare.sim.mismatch import Estimated
from ic.ledare.sim.simulator import Result, _ngspice, combined_request, member_result
from ic.ledare.spec import combined as combined_lib
from ic.ledare.spec import preparation_pb2
from ic.ledare.spec import spec as spec_lib
from ic.ledare.spec.bench import (
    Bench,
    BenchUse,
    Done,
    MeasurementCall,
    MeasurementData,
    Simulation,
    Step,
    _freeze,
)
from ic.ledare.spec.conditions import Condition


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
    (its plan's `Preparation.combined`), is read from its session's."""

    def __init__(
        self,
        directories: Sequence[Path] = (),
        mismatch_directories: Sequence[Path] = (),
        combined: Sequence[preparation_pb2.CombinedSession] = (),
    ) -> None:
        self.directories = tuple(directories)
        self.mismatch_directories = tuple(mismatch_directories)
        self.members: dict[str, tuple[str, int]] = {}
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
                self.members[member] = (session.digest, position)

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
            if not mismatch_models and digest in self.members:
                session, position = self.members[digest]
                return member_result(self._read(session, False), position, digest)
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


def data_of(
    invocation: preparation_pb2.PreparedInvocation, results: Results
) -> MeasurementData:
    sessions: list[tuple[Result, ...]] = []
    for session in invocation.sessions:
        raw = {
            wave.name: wave.raw
            for wave in results.read(session.digest, session.mismatch_models).waveforms
        }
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


def _configuration(value: object) -> object:
    """Stable configuration identity; never execute a preparation or reader."""
    if isinstance(value, Block):
        return ("block", value.package.SerializeToString(deterministic=True))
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
    the check's planning loaded (ic/ledare/pdk/mismatch_estimates.py)."""

    def __init__(
        self,
        instance: spec_lib.Spec,
        tests: Sequence[str] = (),
        *,
        estimated: Sequence[Estimated],
    ) -> None:
        self.entries: list[Entry] = []
        self.arguments: dict[tuple[str, int], tuple[object, ...]] = {}
        identity = hashlib.sha256()
        identity.update(instance.dut.package.SerializeToString(deterministic=True))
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
            try:
                inspect.signature(method).bind(
                    instance, object(), *[object() for _ in spec_lib.benches_of(method)]
                )
            except TypeError as error:
                raise TypeError(
                    f"{type(instance).__name__}.{name}: bench declarations do not match the test arguments"
                ) from error
            for index, resolved in enumerate(declared.resolve(instance.pdk)):
                case = (name, index)
                condition = replace(resolved, estimated=tuple(estimated))
                identity.update(repr((case, condition)).encode())
                arguments: list[object] = []
                for position, declaration in enumerate(spec_lib.benches_of(method)):
                    population = isinstance(
                        declaration, (spec_lib.MonteCarlo, spec_lib.Gradients)
                    )
                    conditions = (
                        declaration.conditions(condition) if population else [condition]
                    )
                    own = declaration.bench if population else declaration
                    benches: list[Bench] = []
                    for sample, at in enumerate(conditions):
                        used = spec_lib.declared_use(own, instance, at)
                        benches.append(used.bench)
                        for number, call in enumerate(used.calls):
                            identifier = f"{name}/{index}/{position}/{sample}/{number}"
                            self.entries.append(
                                Entry(identifier, case, used.bench, call)
                            )
                    arguments.append(
                        spec_lib.BenchSamples(tuple(benches))
                        if population
                        else benches[0]
                    )
                self.arguments[case] = tuple(arguments)
        for entry in self.entries:
            identity.update(_entry_identity(entry))
        self.identity = identity.hexdigest()

    @classmethod
    def empty(cls) -> Catalog:
        """A workflow with no required measurements."""
        catalog = cls.__new__(cls)
        catalog.entries = []
        catalog.arguments = {("bench", 0): ()}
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
        calls = [(used.bench, call) for used in uses for call in used.calls]
        catalog.entries = [
            Entry(f"bench/{index}", ("bench", 0), bench, call)
            for index, (bench, call) in enumerate(calls)
        ]
        catalog.arguments = {("bench", 0): tuple(used.bench for used in uses)}
        catalog.identity = hashlib.sha256(
            b"".join(_entry_identity(entry) for entry in catalog.entries)
        ).hexdigest()
        return catalog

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

    def bind(
        self, case: tuple[str, int], plan: preparation_pb2.Preparation, results: Results
    ) -> tuple[object, ...]:
        found = self.validate(plan, complete=True)
        for entry in self.entries:
            if entry.case == case:
                if not hasattr(entry.bench, "_prepared"):
                    entry.bench._prepared = {}
                entry.bench._prepared[entry.call.key(entry.bench)] = data_of(
                    found[entry.id], results
                )
        return self.arguments[case]

    def release(self, case: tuple[str, int]) -> None:
        for entry in self.entries:
            if entry.case == case and hasattr(entry.bench, "_prepared"):
                entry.bench._prepared.clear()


def plan_batch(
    catalog: Catalog,
    previous: preparation_pb2.Preparation | None,
    results: Results,
    requests: Path,
    index: int,
    count: int,
    stages: int,
) -> preparation_pb2.Preparation:
    if count < 1 or not 0 <= index < count or stages < 1:
        raise ValueError("invalid planning coordinates or stage capacity")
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
    for entry in catalog.entries[index::count]:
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
                bench, data_of(invocation, results), *call.args, **call.kwargs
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
                estimates=sorted(lowered.estimates),
                added=sorted(lowered.added),
            )
        plan.invocations.append(invocation)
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


def _models(
    invocations: Sequence[preparation_pb2.PreparedInvocation],
) -> dict[str, set[bool]]:
    """By its digest, the models that `invocations`' sessions simulate each
    request with: the PDK's (False), the copy that deals mismatch (True), or
    both, which one request may be simulated with."""
    found: dict[str, set[bool]] = {}
    for invocation in invocations:
        for session in invocation.sessions:
            found.setdefault(session.digest, set()).add(session.mismatch_models)
    return found


def _shared(
    invocations: Sequence[preparation_pb2.PreparedInvocation],
) -> dict[str, int]:
    """By its digest, the length of each request's deck's lines that it
    may share a solver session by (`PreparedSession.shared`), which every
    session that names it gives alike."""
    found: dict[str, int] = {}
    for invocation in invocations:
        for session in invocation.sessions:
            if found.setdefault(session.digest, session.shared) != session.shared:
                raise ValueError(f"sessions of {session.digest} share different lines")
    return found


def _write(directory: Path, digest: str, request: session_pb2.SessionRequest) -> None:
    target = directory / f"{digest}.binpb"
    payload = request.SerializeToString(deterministic=True)
    if target.exists() and target.read_bytes() != payload:
        raise ValueError("simulation request digest collision")
    target.write_bytes(payload)


def merge(
    manifests: Sequence[Path],
    directories: Sequence[Path],
    output: Path,
    mismatch_output: Path | None = None,
) -> preparation_pb2.Preparation:
    """The batches' plans as one, and the solver sessions of their requests,
    each request once, in `output`, a session for several that share their
    lines (combined.py), which the plan's `combined` records with those of
    the earlier stages, but those of sessions that simulate with the models
    that deal mismatch (`PreparedSession.mismatch_models`) in
    `mismatch_output`, whose solvers take that copy of the models, each
    alone; a request that sessions simulate with both is in both. It holds
    one request at a time, and then one session's: a stage's requests can be
    hundreds of megabytes."""
    plans = [
        preparation_pb2.Preparation.FromString(path.read_bytes()) for path in manifests
    ]
    if not plans or len({plan.identity for plan in plans}) != 1:
        raise ValueError("inconsistent planning batch identities")
    result = preparation_pb2.Preparation(identity=plans[0].identity)
    invocations = [item for plan in plans for item in plan.invocations]
    if len({item.id for item in invocations}) != len(invocations):
        raise ValueError("duplicate planning invocation ownership")
    result.invocations.extend(sorted(invocations, key=lambda item: item.id))
    seen = _seen(plans)
    named = _models(invocations)
    shared = _shared(invocations)
    outputs = {False: output, True: mismatch_output}
    for directory in outputs.values():
        if directory is not None:
            directory.mkdir(parents=True, exist_ok=True)
    fresh: dict[bool, set[str]] = {False: set(), True: set()}
    # The requests that may share a session, by digest: what they share
    # and where each is.
    keys: dict[str, str | None] = {}
    paths: dict[str, Path] = {}
    for directory in directories:
        for path in sorted(directory.iterdir()):
            request = session_pb2.SessionRequest.FromString(path.read_bytes())
            if path.stem != kernel.digest(request):
                raise ValueError(f"invalid simulation request identity {path}")
            if path.stem not in named:
                raise ValueError(f"no planned session simulates {path}")
            for dealt in sorted(named[path.stem]):
                if path.stem in seen[dealt]:
                    continue
                into = outputs[dealt]
                if into is None:
                    raise ValueError(f"{path} needs the models that deal mismatch")
                fresh[dealt].add(path.stem)
                if dealt:
                    _write(into, path.stem, request)
                else:
                    keys[path.stem] = combined_lib.key(request, shared[path.stem])
                    paths[path.stem] = path
    combined: list[preparation_pb2.CombinedSession] = []
    for members in combined_lib.sessions(keys):
        requests = [
            session_pb2.SessionRequest.FromString(paths[digest].read_bytes())
            for digest in members
        ]
        if len(members) == 1:
            _write(output, members[0], requests[0])
            continue
        session = combined_request(
            [(request, shared[digest]) for digest, request in zip(members, requests)]
        )
        digest = kernel.digest(session)
        _write(output, digest, session)
        combined.append(preparation_pb2.CombinedSession(digest=digest, members=members))
    for dealt, digests in fresh.items():
        seen[dealt].update(digests)
    earlier = {session.digest: session for plan in plans for session in plan.combined}
    result.combined.extend([*earlier.values(), *combined])
    _record_seen(result, seen)
    return result


def local(
    catalog: Catalog, directory: Path, *, timeout: int = 3600
) -> tuple[preparation_pb2.Preparation, Results]:
    """The same protocol for sweeps and standalone tools, without Bazel,
    which reads a request when it simulates it, and a session's of several
    then, as several of a sweep's variants prepare at once."""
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
        plan = plan_batch(catalog, previous, results, requests, 0, 1, capacity)
        if stage == capacity:
            catalog.validate(plan, complete=True)
            return plan, results
        out = {
            False: directory / f"results_{stage}",
            True: directory / f"mismatch_results_{stage}",
        }
        for path in out.values():
            path.mkdir()
        seen = _seen([plan])
        models = _models(plan.invocations)
        fresh = {
            dealt: sorted(
                digest
                for digest, used in models.items()
                if dealt in used and digest not in seen[dealt]
            )
            for dealt in (False, True)
        }

        def read(digest: str) -> session_pb2.SessionRequest:
            return session_pb2.SessionRequest.FromString(
                (requests / f"{digest}.binpb").read_bytes()
            )

        # A session for the requests that share their lines, as a pool's
        # merging makes them (combined.py).
        shared = _shared(plan.invocations)
        invoked: dict[str, list[str]] = {}
        for invocation in plan.invocations:
            for session in invocation.sessions:
                invoked.setdefault(session.digest, []).append(invocation.id)
        work = [
            (members, False)
            for members in combined_lib.sessions(
                {
                    digest: combined_lib.key(read(digest), shared[digest])
                    for digest in fresh[False]
                }
            )
        ] + [((digest,), True) for digest in fresh[True]]

        def simulate(
            item: tuple[tuple[str, ...], bool],
        ) -> preparation_pb2.CombinedSession | None:
            members, dealt = item
            if len(members) == 1:
                digest, request = members[0], read(members[0])
            else:
                request = combined_request(
                    [(read(digest), shared[digest]) for digest in members]
                )
                digest = kernel.digest(request)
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
            if len(members) == 1:
                return None
            return preparation_pb2.CombinedSession(digest=digest, members=members)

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

    Specs receive prepared benches from their runner instead. This executor is
    intentionally outside the modules block code is allowed to import.
    """
    import tempfile

    catalog = Catalog.for_bench(used)
    with tempfile.TemporaryDirectory(prefix="ledare-bench-") as temporary:
        plan, results = local(catalog, Path(temporary), timeout=timeout)
        catalog.bind(("bench", 0), plan, results)
    return used.bench
