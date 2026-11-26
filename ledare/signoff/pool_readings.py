"""The readings of the checks that read the electromigration check's pool,
each check's what it reads of the pool and of the block's spec
(readings.proto's `PoolReadings`, readings.py), and the program of a
block's readings action, `:<block>_<pdk>_electromigration_readings`
(ledare/ledare.bzl), which writes them, one file for each check
(proposals/layout_in_rust.md, step 16c):

    pool_readings --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        --pool-answers=<path> [--child=<field>|<target>|<module:function>|<path> ...]
        --simulation-manifest=<path> --simulation-results=<path> ...
        --readings=<check>=<path> ...

It builds the block's spec from its generator, parameters and requirements
(ledare/block_spec.py), finds the conditions of its use at the limits that
the pool's planning reads (`--pool-answers`), as the planning does, and
reads the pool there, once for every check, as `prepared` and `voltages`
read it (signoff/electromigration/simulation.py). A sweep and a test
build a check's readings in process by the same functions (`of_spec`),
the pool read only where the check reads it. Each check's file holds what
it reads (`READERS`), so that an edit that leaves a check's file the same
reruns nothing of the check. The action names its files by their paths,
as Bazel's actions do."""

from __future__ import annotations

import argparse
import dataclasses
import sys
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, TypeVar

from ledare import arguments, block_spec
from ledare import child as child_lib
from ledare.child import Child
from ledare.circuit import circuit_pb2
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Block
from ledare.signoff import pool, pool_measuring, pool_simulations
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Measured, Waveforms
from ledare.signoff.electromigration.simulation import (
    conditions_of,
    prepared,
    simulated,
    simulated_voltages,
    use_of,
    voltages,
)
from ledare.signoff.readings import (
    FAILURES,
    Readings,
    VoltageReadings,
    currents_part,
    stated_conditions,
    voltages_part,
)
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.spec.conditions import Condition
from ledare.spec.spec import (
    Spec,
    activities,
    dc_states,
    no_activity_reason,
    no_operating_point_reason,
    no_steering_reason,
)

T = TypeVar("T")


@dataclass(frozen=True)
class Reads:
    """What a check reads of the pool and of the spec, beside what the spec
    declares and the conditions of its use: the currents (`currents`), the
    terminals' voltages (`voltages`), either of the DC states alone or of
    the activities' periods too (`periods`); the spec's block under test
    (`dut`); which states and activities hold an input above its mirror
    image, and why none does (`steering`); and the children of a parent
    (`children`)."""

    currents: bool
    voltages: bool
    periods: bool = True
    dut: bool = False
    steering: bool = False
    children: bool = False


# Each check that reads the pool, by its key in ledare.bzl's `_POOL_CHECKS`,
# with what it reads.
READERS: Mapping[str, Reads] = {
    "diode_bias": Reads(currents=False, voltages=True, dut=True),
    "electromigration": Reads(
        currents=True, voltages=False, steering=True, children=True
    ),
    "high_voltage_wells": Reads(currents=False, voltages=True, dut=True),
    # The DC states' currents alone, as the poly checks hold no activity's
    # (poly_currents.py's `measure_target`).
    "narrow_poly": Reads(currents=True, voltages=False, periods=False),
    "poly_currents": Reads(currents=True, voltages=False, periods=False),
    "preferred_resistor_currents": Reads(currents=True, voltages=False, dut=True),
    "resistor_currents": Reads(currents=True, voltages=False, dut=True),
    "voltages": Reads(currents=False, voltages=True, dut=True),
}


def _reads(check: str) -> Reads:
    found = READERS.get(check)
    if found is None:
        raise ValueError(
            f"{check} is no check that reads the pool (its checks: "
            f"{', '.join(READERS)})"
        )
    return found


def declared_part(
    spec_class: type[Spec[Any, Any]], steering: bool
) -> PoolReadings.Declared:
    """What `spec_class` declares and refuses of what a check reads, with
    its steered states where the check reads them (`steering`)."""
    found = PoolReadings.Declared()
    for state in dc_states(spec_class):
        added = found.states.add(name=state.name)
        if steering and state.steered is not None:
            added.steered = state.steered
    for activity in activities(spec_class):
        found.activities.add(
            name=activity.name, steered=activity.steered if steering else ()
        )
    for field, reason in (
        ("no_operating_point", no_operating_point_reason(spec_class)),
        ("no_activity", no_activity_reason(spec_class)),
        ("no_steering", no_steering_reason(spec_class) if steering else None),
    ):
        if reason is not None:
            setattr(found, field, reason)
    return found


def children_of(dut: Block, children: Sequence[Child]) -> dict[str, str]:
    """The target of the child of `children` that each instance of `dut`'s
    own module places, by instance, where one is the block that it places,
    by its generator and its parameters (check.py's `mark_children`)."""
    found: dict[str, str] = {}
    for instance, placed in dut.blocks.items():
        origin = placed.origin
        if origin is None:
            continue
        child = next(
            (
                c
                for c in children
                if c.generator is origin.generator and c.parameters == origin.parameters
            ),
            None,
        )
        if child is not None:
            found[instance] = child.target
    return found


def base(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: str,
    check: str,
    children: Sequence[Child] = (),
) -> PoolReadings:
    """`check`'s readings of `spec`, `target`'s on `pdk` (None for a block
    without one), but the pool's part: what the spec declares and refuses,
    the conditions of its use apart from the PDK's limits (`use_of`), and,
    where the check reads them, the block under test and its children's
    targets, of `children`."""
    reads = _reads(check)
    found = PoolReadings(spec=spec is not None)
    if spec is None:
        return found
    found.declared.CopyFrom(declared_part(type(spec), reads.steering))
    use = use_of(spec, target, pdk)
    if use is not None:
        found.use.CopyFrom(use)
    if reads.dut:
        found.dut.CopyFrom(spec.dut.package)
    if reads.children:
        found.children.update(children_of(spec.dut, children))
    return found


def _part(
    reads: Reads,
    currents: Callable[[], Mapping[At, Measured]],
    held: Callable[[], VoltageReadings],
) -> PoolReadings:
    """The pool's part of the readings of a check that reads `reads`: of the
    currents that `currents` gives, then the voltages that `held` gives,
    each of the DC states alone where the check reads no periods
    (`_kept`). What either raises that the check reports, one of
    `pool_measuring.ERRORS`, `_once`'s among them, is its `error`; what
    readings.py's `FAILURES` names, as a result that the pool lacks or
    can't parse, its `failure`, of its class (`_recorded`), which fails the
    check's action where it reads the pool, as the check's own reading of
    the pool failed it, and no other check's; anything else fails the
    readings action, as it would have failed the check's."""
    found = PoolReadings(read=True)
    try:
        _kept(found, reads, currents, held)
    except pool_measuring.ERRORS as error:
        del found.currents[:]
        del found.voltages[:]
        found.error = str(error)
    except Exception as error:  # noqa: BLE001 - raised where the check reads.
        recorded = _recorded(error)
        if recorded is None:
            raise
        del found.currents[:]
        del found.voltages[:]
        found.failure_type, found.failure = recorded
    return found


def _recorded(error: Exception) -> tuple[str, str] | None:
    """`error`'s class, by its name in readings.py's `FAILURES`, and the
    words that raise it again of that class as they raised it, where it is
    of one of those classes and of words alone; None for anything else,
    which fails the readings action."""
    names = {failure: name for name, failure in FAILURES.items()}
    name = names.get(type(error))
    if name is None or len(error.args) != 1 or not isinstance(error.args[0], str):
        return None
    return name, error.args[0]


def _kept(
    found: PoolReadings,
    reads: Reads,
    currents: Callable[[], Mapping[At, Measured]],
    held: Callable[[], VoltageReadings],
) -> None:
    """Records in `found` the currents that `currents` gives and the
    voltages that `held` gives, those that `reads` reads, of the DC states
    alone where it reads no periods."""
    if reads.currents:
        measured = currents()
        if not reads.periods:
            measured = {
                at: values
                for at, values in measured.items()
                if not isinstance(values, Waveforms)
            }
        found.currents.extend(currents_part(measured))
    if reads.voltages:
        terminals = held()
        if not reads.periods:
            terminals = VoltageReadings(terminals.states, {})
        found.voltages.extend(voltages_part(terminals))


# What a check reads of the pool at the conditions that it gives: the
# currents (`prepared`, `simulated`) or the voltages (`voltages`,
# `simulated_voltages`), of a reader of `pool_simulations.reader`.
CurrentsRead = Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]]
VoltagesRead = Callable[[Spec[Any, Any], Sequence[Condition]], VoltageReadings]


def of_spec(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: str,
    check: str,
    currents: CurrentsRead | None = None,
    voltages: VoltagesRead | None = None,
    children: Sequence[Child] = (),
) -> Readings:
    """`check`'s readings of `spec`, `target`'s on `pdk`, in process, as a
    sweep and a test build them: what `base` gives, and the pool's part
    the first time that the check reads it, of what `currents` or
    `voltages`, whichever the check reads, gives at the conditions of the
    use, what reading them raises raised where the check reads them, as
    the check raised it when it read them itself."""
    reads = _reads(check)
    found = base(spec, target, pdk, check, children)
    given = {"currents": currents, "voltages": voltages}
    missing = [
        name for name, read in given.items() if getattr(reads, name) and not read
    ]
    if missing:
        raise ValueError(
            f"the {check} check reads the {' and the '.join(missing)}, which "
            "aren't given"
        )

    def part() -> PoolReadings:
        assert spec is not None and found.HasField("use")
        conditions = stated_conditions(found.use, spec.pdk)
        kept = PoolReadings(read=True)
        _kept(
            kept,
            reads,
            lambda: _given(currents)(spec, conditions),
            lambda: _given(voltages)(spec, conditions),
        )
        return kept

    return Readings(found, part)


def _given(read: T | None) -> T:
    """`read`, which the check reads, as `of_spec` found it given."""
    assert read is not None
    return read


def in_process(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: str,
    check: str,
    simulations: pool.Simulations | None,
) -> Readings:
    """`check`'s readings of `spec`, `target`'s on `pdk`, as a sweep reads
    them (`of_spec`): of the pool, `simulations`, which a variant
    simulated, or, given none, simulated in process (`pool_simulations.reader`)."""
    return of_spec(
        spec,
        target,
        pdk,
        check,
        currents=pool_simulations.reader(simulations, prepared, simulated),
        voltages=pool_simulations.reader(simulations, voltages, simulated_voltages),
    )


def written(
    spec: Spec[Any, Any] | None,
    target: str,
    pdk: pdk_lib.Pdk,
    tech: Tech,
    checks: Sequence[str],
    simulations: pool.Simulations,
    children: Sequence[Child] = (),
) -> dict[str, PoolReadings]:
    """Each of `checks`' readings of `spec`, `target`'s on `pdk` (None for
    a block without one), from the pool, `simulations`, read once for all
    of them, as the readings action writes them: none of the pool's where
    the spec declares no DC state and no activity, or the conditions of its
    use can't be known at `tech`'s limits, the pool's planning's, which
    then planned nothing (`conditions_of` raised one of
    `pool_measuring.ERRORS`)."""
    found = {check: base(spec, target, pdk.name, check, children) for check in checks}
    if spec is None or not any(m.HasField("use") for m in found.values()):
        return found
    try:
        conditions = conditions_of(spec, tech, target)
    except pool_measuring.ERRORS:
        return found
    # The pool bound and read once, where a check reads it: what fails to
    # bind or to read it is each check's that reads it (`_part`).
    bound: list[Sequence[object]] = []
    measured: list[Mapping[At, Measured]] = []
    held: list[VoltageReadings] = []

    def benches() -> Sequence[object]:
        if not bound:
            bound.append(pool_simulations.bound(simulations, spec, conditions))
        return bound[0]

    def currents() -> Mapping[At, Measured]:
        if not measured:
            measured.append(prepared(spec, benches()))
        return measured[0]

    def terminals() -> VoltageReadings:
        if not held:
            held.append(voltages(spec, benches()))
        return held[0]

    parts: dict[Reads, PoolReadings] = {}
    for check, message in found.items():
        reads = dataclasses.replace(
            _reads(check), dut=False, steering=False, children=False
        )
        if reads not in parts:
            parts[reads] = _part(reads, currents, terminals)
        message.MergeFrom(parts[reads])
    return found


def _paths(arguments: Sequence[str]) -> dict[str, Path]:
    """Each check's file, by its key, of `--readings=<check>=<path>`."""
    found: dict[str, Path] = {}
    for argument in arguments:
        check, _, path = argument.partition("=")
        if not path or check in found:
            raise ValueError(f"--readings={argument}: give each check's file once")
        _reads(check)
        found[check] = Path(path)
    return found


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Writes what each check that reads a block's pool reads of it."
    )
    # The target, as errors name it.
    parser.add_argument("--block", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--spec")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters-file")
    parser.add_argument("--requirements-file")
    # The PDK's electromigration limits filled from Ledare's estimates that
    # the pool's planning reads, as the block takes them: the pool's
    # programs' answers file (ledare/pdk/answers.bzl).
    parser.add_argument("--pool-answers", required=True)
    parser.add_argument("--child", action="append", default=[])
    parser.add_argument("--simulation-manifest", required=True)
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    parser.add_argument("--readings", action="append", default=[], required=True)
    args = arguments.parse(parser, argv)
    paths = _paths(args.readings)
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = block_spec.from_arguments(args, pdk, package)
    simulations = pool.simulations_of(args)
    assert simulations is not None
    found = written(
        spec,
        args.block,
        pdk,
        Tech(pool.planned_limits(args, pdk).pdk),
        list(paths),
        simulations,
        [child_lib.parse(argument) for argument in args.child],
    )
    for check, path in paths.items():
        path.write_bytes(found[check].SerializeToString(deterministic=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
