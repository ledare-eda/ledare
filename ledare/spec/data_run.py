"""A spec of data's tests, run in process on a block under test, as a spec
check's actions run them (ledare/spec/simulation.bzl), for a sweep's
variant (ledare/sweep/sweep.py; decisions/specs.md, "A sweep runs a spec
of data's tests through the runner's crate in process, ..."): the runner's
steps through its crate's extension, `ledare.spec._runner`, each the
function that a command of `spec_runner` calls; each type's calls answered
by `program.respond`, which its program's `serve` calls, a fresh instance of
its class for each round's calls, as its program answers each file of calls
with an instance of its own (decisions/specs.md, "A measurement type holds no
state between calls, ..."); each round's
plan merged by the pool's merge tool, as `preparation.local` merges a
Python pool's; and each session simulated through the run's session cache
(`session_cache.execute`), so that a sweep's variants share their results,
a Python spec's among them. So a variant's report is the report that the
spec check of its block, parameters and layout writes.

A round whose previous plan has every invocation complete is copied, as the
pool's planning tool copies it, without the runner's gathering; and a
round's results are its merged sessions', each simulated, as the pool's
solver actions simulate them, under its request's name.
"""

from __future__ import annotations

import importlib
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ledare.parallel import map_conditions
from ledare.pdk import pdk as pdk_lib
from ledare.sim import session_cache, session_pb2
from ledare.sim.simulator import _ngspice
from ledare.spec import _runner, data_spec_pb2, preparation, spec_report_pb2
from ledare.spec.dut import dut_pb2
from ledare.spec.measurements import description_pb2, program, protocol_pb2
from ledare.spec.measurements.measurement_type import MeasurementType

# A type's class, which makes an instance of it without arguments, as its
# program makes one.
Made = Callable[[], MeasurementType[Any, Any]]


def measurement_types(found: data_spec_pb2.DataSpec) -> dict[str, Made]:
    """Each type of the spec of data `found`, by its name, its class: the
    attribute of its module that its description's `type` names. Raises
    ValueError for a type of no module, of a module without the class, and
    of a class whose description isn't the one that `found` holds, which a
    stale file or another class of the name would give."""
    made: dict[str, Made] = {}
    for kind in found.types:
        if not kind.module:
            raise ValueError(
                f"{found.spec_path}: the spec of data names no module of its type "
                f"{kind.name}, which a sweep answers its calls through: its "
                "spec_data's types give each one"
            )
        described = description_pb2.Description.FromString(kind.description)
        made_class = getattr(importlib.import_module(kind.module), described.type, None)
        if not isinstance(made_class, type):
            raise ValueError(
                f"{kind.module} has no class {described.type}, which the type "
                f"{kind.name} of {found.spec_path}'s spec of data is"
            )
        if program.describe(made_class()) != described:
            raise ValueError(
                f"{kind.module}.{described.type} isn't the type {kind.name} that "
                f"{found.spec_path}'s spec of data describes"
            )
        made[kind.name] = made_class
    return made


@dataclass(frozen=True)
class LayoutReads:
    """What a spec's tests read of a block's layout: its size, an
    expectation's `layout().area` or `layout().width`; its fingers' places,
    which a population
    of the gradients' cases shifts; and an extracted block's units, by which
    a Monte Carlo sample deals its mismatch, which `places.attach` finds
    with its places."""

    area: bool
    gradients: bool
    samples: bool

    def places(self, extracted: bool) -> bool:
        """Whether a block under test, `extracted` from its layout or not,
        carries its places: where a test shifts its fingers, or deals an
        extracted block's mismatch by its units."""
        return self.gradients or (extracted and self.samples)


def layout_reads(found: data_spec_pb2.DataSpec, tests: Sequence[str]) -> LayoutReads:
    """What the tests of the spec of data `found` that `tests` names,
    `test_<name>`, or all, read of the block's layout, so that a sweep draws
    a variant's layout for its block under test only where they read it,
    as a Python spec's run draws it only where a test asks."""
    return LayoutReads(*_runner.layout_reads(found.spec_path, found.spec, list(tests)))


def test_names(found: data_spec_pb2.DataSpec) -> list[str]:
    """The tests of the spec of data `found`, as its report names them,
    `test_<name>`, in their order."""
    return _runner.test_names(found.spec_path, found.spec)


def answered(types: Mapping[str, Made], calls: Mapping[str, bytes]) -> list[bytes]:
    """Each type's responses to its calls of `calls`, as bytes, in the
    types' names' order, each type's by a fresh instance of its class, as
    its program answers a file of calls: none of a type that has none,
    which a pool's answering tool answers without starting its program."""
    return [
        program.respond(
            types[name](), protocol_pb2.Requests.FromString(calls[name])
        ).SerializeToString(deterministic=True)
        for name in sorted(calls)
        if calls[name]
    ]


def _simulated(
    sessions: Path,
    out: Path,
    root: Path,
    ngspice: str,
    environment: Mapping[str, str],
    timeout: int,
) -> None:
    """Each session of a merged round in `sessions` simulated with the
    models in `root`, its result in `out` under its request's name, as a
    pool's solver actions write them; through the run's session cache, in
    the order of this process's (`session_cache.spread`), as many at once
    as LEDARE_WORKERS allows."""
    out.mkdir()
    names = sorted(path.name for path in sessions.iterdir())

    def simulate(name: str) -> None:
        request = session_pb2.SessionRequest.FromString((sessions / name).read_bytes())
        result = session_cache.execute(
            request, root, ngspice, environment, timeout=timeout
        )
        (out / name).write_bytes(result.SerializeToString(deterministic=True))

    map_conditions(simulate, session_cache.spread(names))


def run(
    found: data_spec_pb2.DataSpec,
    types: Mapping[str, Made],
    block: dut_pb2.BlockUnderTest,
    pdk: pdk_lib.Pdk,
    tests: Sequence[str],
    directory: Path,
    *,
    timeout: int = 3600,
) -> spec_report_pb2.SpecReport:
    """The report of the spec of data `found`'s tests that `tests` names,
    `test_<name>`, or all, on `block`, the block under test on `pdk` (the
    `BlockUnderTest` that `dut.block_under_test` builds), its types
    `types`, by their names (`measurement_types`), its rounds' files
    written in `directory`, which exists; each session at most `timeout`
    seconds. Raises ValueError where the files don't check against the
    block, a call can't be made or a round can't be gathered, as a check's
    actions fail; and kernel.SimulationError where a session fails."""
    runner = _runner.Runner(
        found.bench_path,
        found.bench,
        found.spec_path,
        found.spec,
        found.descriptors,
        [(kind.name, kind.description) for kind in found.types],
        found.parameters_type,
        found.requirements_type,
        block.SerializeToString(deterministic=True),
        list(tests),
    )
    stages = runner.stages()
    first = runner.plan()
    calls: Mapping[str, bytes] = first
    ngspice, environment = _ngspice()
    roots = {False: pdk_lib.models_root(pdk), True: pdk_lib.mismatch_root(pdk)}
    results: dict[bool, list[str]] = {False: [], True: []}
    previous: bytes | None = None
    for stage in range(stages + 1):
        if previous is not None:
            # A search's advances of its last stage.
            calls = runner.advance(previous, first, results[False], results[True])
        plan, requests = runner.gather(
            first, answered(types, calls), previous, stage == stages
        )
        manifest = directory / f"stage_{stage}_plan.binpb"
        manifest.write_bytes(plan)
        request_dir = directory / f"stage_{stage}_plan_requests"
        request_dir.mkdir()
        for digest, request in requests.items():
            (request_dir / f"{digest}.binpb").write_bytes(request)
        sessions = {
            False: directory / f"requests_{stage}",
            True: directory / f"mismatch_requests_{stage}",
        }
        previous = preparation.merge(
            manifest, request_dir, sessions[False], sessions[True]
        ).SerializeToString(deterministic=True)
        if stage == stages:
            break
        for dealt, name in ((False, "results"), (True, "mismatch_results")):
            out = directory / f"{name}_{stage}"
            _simulated(
                sessions[dealt], out, roots[dealt], ngspice, environment, timeout
            )
            results[dealt].append(str(out))
    assert previous is not None
    extractions, refused = runner.extract(
        previous, first, results[False], results[True]
    )
    return spec_report_pb2.SpecReport.FromString(
        runner.report(
            previous,
            results[False],
            results[True],
            [*answered(types, extractions), refused],
        )
    )
