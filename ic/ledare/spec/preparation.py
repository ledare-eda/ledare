"""Plan declared measurements, advance explicit workflows and bind readers."""

from __future__ import annotations

import hashlib
import inspect
import threading
from collections import OrderedDict
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf import symbol_database
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare.parallel import map_conditions
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block
from ic.ledare.sim import kernel, rawfile, session_pb2
from ic.ledare.sim.simulator import Result, _ngspice, mismatch_models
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
    """Bounded lazy access to complete session artifacts."""

    def __init__(self, directories: Sequence[Path] = ()) -> None:
        self.directories = tuple(directories)
        self.cache: OrderedDict[str, session_pb2.SessionResult] = OrderedDict()
        self.lock = threading.Lock()

    @classmethod
    def from_runfiles(cls, paths: Sequence[str]) -> Results:
        """Resolve result trees, including empty stages absent from a manifest.

        Empty tree artifacts have no manifest entries. Omit unresolved roots;
        read() still requires every result referenced by a measurement.
        """
        files = runfiles.Create()
        if files is None and paths:
            raise FileNotFoundError("simulation results are not in the runfiles")
        return cls(
            [
                Path(located)
                for path in paths
                if files is not None and (located := files.Rlocation(path)) is not None
            ]
        )

    def read(self, digest: str) -> session_pb2.SessionResult:
        with self.lock:
            return self._read(digest)

    def _read(self, digest: str) -> session_pb2.SessionResult:
        if digest in self.cache:
            self.cache.move_to_end(digest)
            return self.cache[digest]
        for directory in self.directories:
            path = directory / (digest + ".binpb")
            if path.is_file():
                result = session_pb2.SessionResult.FromString(path.read_bytes())
                if result.request_digest != digest:
                    raise ValueError(f"result identity mismatch for {digest}")
                self.cache[digest] = result
                while len(self.cache) > 8:
                    self.cache.popitem(last=False)
                return result
        raise ValueError(f"missing simulation result {digest}")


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
        raw = {wave.name: wave.raw for wave in results.read(session.digest).waveforms}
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
    """Resolve declarations only. Neither spec checks nor measurement readers run."""

    def __init__(self, instance: spec_lib.Spec, tests: Sequence[str] = ()) -> None:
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
            for index, condition in enumerate(declared.resolve(instance.pdk)):
                case = (name, index)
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
    def for_bench(cls, used: BenchUse) -> Catalog:
        """An explicit tool/test declaration, outside block code."""
        catalog = cls.__new__(cls)
        catalog.entries = [
            Entry(f"bench/{index}", ("bench", 0), used.bench, call)
            for index, call in enumerate(used.calls)
        ]
        catalog.arguments = {("bench", 0): (used.bench,)}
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
    seen = set(previous.seen_requests) if previous is not None else set()
    plan = preparation_pb2.Preparation(
        identity=catalog.identity, seen_requests=sorted(seen)
    )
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
            request = simulation.request()
            digest = kernel.digest(request)
            if digest not in seen:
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
            )
        plan.invocations.append(invocation)
    return plan


def merge(
    manifests: Sequence[Path],
    directories: Sequence[Path],
    output: Path,
    mismatch_output: Path | None = None,
) -> preparation_pb2.Preparation:
    """The batches' plans as one, and their requests, each once, in
    `output`, but those of Monte Carlo samples whose models deal their
    mismatch (`simulator.mismatch_models`) in `mismatch_output`, whose
    solvers take that copy of the models."""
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
    seen = {digest for plan in plans for digest in plan.seen_requests}
    outputs = [output] + ([mismatch_output] if mismatch_output is not None else [])
    for directory in outputs:
        directory.mkdir(parents=True, exist_ok=True)
    for directory in directories:
        for path in sorted(directory.iterdir()):
            request = session_pb2.SessionRequest.FromString(path.read_bytes())
            if path.stem != kernel.digest(request):
                raise ValueError(f"invalid simulation request identity {path}")
            if path.stem in seen:
                continue
            dealt = mismatch_models(request)
            if dealt and mismatch_output is None:
                raise ValueError(f"{path} needs the models that deal mismatch")
            into = mismatch_output if dealt else output
            assert into is not None
            target = into / path.name
            payload = request.SerializeToString(deterministic=True)
            if target.exists() and target.read_bytes() != payload:
                raise ValueError("simulation request digest collision")
            target.write_bytes(payload)
    seen.update(path.stem for directory in outputs for path in directory.iterdir())
    result.seen_requests.extend(sorted(seen))
    return result


def local(
    catalog: Catalog, directory: Path, *, timeout: int = 3600
) -> tuple[preparation_pb2.Preparation, Results]:
    """The same protocol for sweeps and standalone tools, without Bazel."""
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
        out = directory / f"results_{stage}"
        out.mkdir()

        def simulate(path: Path) -> str:
            request = session_pb2.SessionRequest.FromString(path.read_bytes())
            # The catalog belongs to one PDK, including sampled conditions.
            pdk = catalog.entries[0].bench.condition.pdk
            root = (
                pdk_lib.mismatch_root(pdk)
                if mismatch_models(request)
                else pdk_lib.root(pdk)
            )
            result = kernel.execute(
                request, root, ngspice, environment, timeout=timeout
            )
            (out / path.name).write_bytes(result.SerializeToString(deterministic=True))
            return path.stem

        completed = map_conditions(simulate, sorted(requests.iterdir()))
        plan.seen_requests.extend(sorted(set(completed) - set(plan.seen_requests)))
        results.directories += (out,)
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
