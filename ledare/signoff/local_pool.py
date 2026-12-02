# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sign-off's pools run in process, without Bazel, by the Rust programs that
their actions run (ledare/spec/simulation.bzl, ledare/ledare.bzl), for a
sweep's variant, a fixtures' generator and a test
(proposals/done/measurement_api.md, step 7):

- `readings`, and of a fixture's spec `readings_of`: the electromigration
  check's pool, planned by its planner
  (//ledare/signoff/electromigration:plan_rust, two stages), and, where the
  hot carrier check reads them, its own pool of channels
  (//ledare/signoff/hot_carriers:plan_rust, one stage); and the readings of
  the checks that read them, each check's file, written by the readings'
  program (//ledare/signoff:pool_readings_rust);
- `symmetry`: the symmetry check's calibration
  (//ledare/signoff/symmetry:plan_rust, three stages), and its readings
  (//ledare/signoff/symmetry:read_rust).

Each stage is planned by the planning tool that a pool's planning action
runs (//ledare/spec/merge:preparation_plan), which copies a stage whose
previous plan completes every invocation and runs the planner otherwise,
and merged and simulated by the loop of a pool's stages in process
(ledare/spec/stages.py), which a sweep's spec check runs too, so that a
sweep's variants share their sessions. What a pool is planned of is
written into its directory, as an action is given its files (`Block`): the
PDK's descriptor, the circuit, the block's spec of data, its parameters
and requirements, the pool's answers of the PDK's electromigration limits
(`pool_answers`), and, of the symmetry check, the extracted netlist and the
PDK's estimates of a mismatch as the block takes them; the PDK's
coefficients of each finger's stress are given from their libraries
(`stress_estimates.coefficient_files`). A program that fails raises what
it failed with (ledare/signoff/programs.py), and a session that fails,
kernel.SimulationError.

Its contract with its callers is a block alone, of no hierarchy: it gives
the programs no child's declarations (`--child`), as a parent's action is
given them, so that a parent's electromigration readings map no instance
to a child's target, their map of children empty, as a sweep's were before
the programs were Rust's. And it gives them the block's whole spec of data
(`DataSpec`), where an action is given its spec's hooks' bundle, so that a
pool's identity, the hash of what it is planned of
(`Preparation.identity`), may be another than the action's of the same
block.
"""

from __future__ import annotations

import os
import tempfile
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from ledare import runfiles as ledare_runfiles
from ledare import taken_estimates
from ledare.circuit import circuit_pb2
from ledare.pdk import (
    check_estimates,
    descriptor_answers,
    descriptor_answers_pb2,
    estimate_part_pb2,
    planned_estimates,
    stress_estimates,
)
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.pool_estimates_listing import ESTIMATES as PLANNED
from ledare.signoff import programs
from ledare.spec import data_spec, data_spec_pb2, stages
from ledare.spec.spec import Spec

# The programs, by their paths in the runfiles.
PLANNING = ledare_runfiles.own_path("ledare/spec/merge/preparation_plan")
ELECTROMIGRATION = ledare_runfiles.own_path("ledare/signoff/electromigration/plan_rust")
CHANNELS = ledare_runfiles.own_path("ledare/signoff/hot_carriers/plan_rust")
READINGS = ledare_runfiles.own_path("ledare/signoff/pool_readings_rust")
CALIBRATION = ledare_runfiles.own_path("ledare/signoff/symmetry/plan_rust")
SYMMETRY_READINGS = ledare_runfiles.own_path("ledare/signoff/symmetry/read_rust")

# Each pool's stages, as its rule schedules them (`simulation_schedule`).
ELECTROMIGRATION_STAGES = 2
CHANNEL_STAGES = 1
CALIBRATION_STAGES = 3

# The check that reads the channels of its own pool.
_CHANNELS_READER = "hot_carriers"

# The symmetry check's readings' name, beside the checks that read the
# electromigration check's pool.
SYMMETRY = "symmetry"


@dataclass(frozen=True)
class Block:
    """What a pool is planned of, as its action is given it: the block's
    target, as errors name it; its PDK; its circuit, the layout's, or a
    variant's schematic's; its spec of data, None of a block without one;
    its parameters; and its use's requirements, None of a block without a
    spec, each message's bytes, as a pool's action is given its files."""

    target: str
    pdk: pdk_lib.Pdk
    package: circuit_pb2.Package
    spec: data_spec_pb2.DataSpec | None
    parameters: bytes
    requirements: bytes | None

    @staticmethod
    def of(spec: Spec[Any, Any], target: str) -> Block:
        """The block of `spec`, an instance of a spec of data's class, which
        `target` names: its block under test's circuit, its PDK, its
        parameters and its requirements. Raises TypeError of a class that
        no spec of data made (data_spec.py's `made`), whose pool no
        planner reads."""
        found = data_spec.data_of(type(spec))
        if found is None:
            raise TypeError(
                f"{type(spec).__name__} is no spec of data's class: sign-off's "
                "planners read a spec of data (ledare.spec.data_spec)"
            )
        return Block(
            target,
            spec.pdk,
            spec.dut.package,
            found,
            spec.parameters.SerializeToString(deterministic=True),
            spec.requirements.SerializeToString(deterministic=True),
        )


def pool_answers(
    pdk: pdk_lib.Pdk,
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
) -> descriptor_answers_pb2.DescriptorAnswers:
    """`pdk`'s answers of the pool's programs, its electromigration limits
    filled from Ledare's estimates that the pool's planning reads, as a
    block takes them, of those of `declined` and `overrides` that are such
    estimates, as the pool's answers action fills them (ledare/pdk/
    answers.bzl's `pool`, answers.py)."""
    planned = check_estimates.load(pdk, PLANNED, estimate_part_pb2.EstimatePart)
    names = {estimate.name for estimate in planned}
    return descriptor_answers.record(
        planned_estimates.take(
            pdk.descriptor,
            planned,
            (),
            sorted(name for name in declined if name in names),
            {name: value for name, value in overrides.items() if name in names},
        )
    )


def _written(directory: Path, name: str, data: bytes) -> Path:
    path = directory / name
    path.write_bytes(data)
    return path


def _files(block: Block, directory: Path) -> list[str]:
    """The arguments of `block`'s files, written into `directory`, which
    every planner and reader of a pool takes, as its action names them."""
    directory.mkdir()
    arguments = [
        f"--block={block.target}",
        f"--pdk={block.pdk.name}",
        "--descriptor="
        + str(
            _written(directory, "pdk.binpb", block.pdk.descriptor.SerializeToString())
        ),
        "--circuit="
        + str(_written(directory, "circuit.binpb", block.package.SerializeToString())),
        "--parameters-file="
        + str(
            _written(
                directory,
                "parameters.binpb",
                block.parameters,
            )
        ),
    ]
    if block.spec is not None:
        arguments.append(
            "--spec-file="
            + str(_written(directory, "spec.binpb", block.spec.SerializeToString()))
        )
    if block.requirements is not None:
        arguments.append(
            "--requirements-file="
            + str(
                _written(
                    directory,
                    "requirements.binpb",
                    block.requirements,
                )
            )
        )
    arguments += [
        f"--stress-coefficients={path}"
        for path in stress_estimates.coefficient_files(block.pdk.name)
    ]
    return arguments


def _planning(planner: str, arguments: Sequence[str], count: int) -> stages.Planning:
    """Each stage of a pool of `count` stages planned by `planner`, given
    `arguments`, through the planning tool, as a pool's planning action
    runs it (simulation.bzl's `_pool`)."""

    def planning(stage: stages.Stage) -> None:
        given = [
            str(programs.located(planner)),
            *arguments,
            f"--simulation-plan-out={stage.plan}",
            f"--simulation-requests-out={stage.requests}",
            f"--simulation-stages={count}",
        ]
        if stage.previous is not None:
            given.append(f"--simulation-previous={stage.previous}")
        given += [f"--simulation-results={path}" for path in stage.results]
        given += [
            f"--simulation-mismatch-results={path}" for path in stage.mismatch_results
        ]
        if stage.last:
            given.append("--simulation-final")
        programs.ran(PLANNING, given)

    return planning


def _pool(
    directory: Path,
    planner: str,
    arguments: Sequence[str],
    count: int,
    pdk: pdk_lib.Pdk,
    timeout: int,
) -> stages.Pool:
    directory.mkdir()
    return stages.run(
        directory, count, _planning(planner, arguments, count), pdk, timeout=timeout
    )


def _results(flag: str, pool: stages.Pool) -> list[str]:
    """The arguments of `pool`'s results with the PDK's models, as a reader
    takes them, each `--<flag>-results`."""
    return [f"--{flag}-results={path}" for path in pool.results]


@dataclass(frozen=True)
class Written:
    """Every file that the readings' program wrote in its directory of
    them, each by its name less `.binpb`, a check's readings by the check
    (`paths`, `files`), so that a file that it wrote beyond those asked of
    it is seen; and what kept the hot carrier check's own pool of channels
    from being planned or simulated, where it failed, which no other check
    reads (`channels_failure`), so that its readings alone are missing, as
    a sweep simulated the channels for that check alone."""

    paths: dict[str, Path]
    channels_failure: BaseException | None = None

    def files(self) -> dict[str, bytes]:
        """Each file's bytes, by its name (`paths`)."""
        return {name: path.read_bytes() for name, path in self.paths.items()}


def wrote(program: str, directory: Path, asked: Collection[str]) -> dict[str, Path]:
    """Every file in `directory`, which `program` wrote, by its name less
    `.binpb`, in their names' order: each of `asked`, the names of the
    files that it was asked to write, and any beside them. Raises a
    ValueError of two files of one name, as `voltages` beside
    `voltages.binpb`, naming both, and a FileNotFoundError of one of
    `asked` that it didn't write, naming it, so that no caller reads a
    part of what it asked for."""
    found: dict[str, Path] = {}
    for path in sorted(directory.iterdir()):
        name = path.name.removesuffix(".binpb")
        if name in found:
            raise ValueError(
                f"{program} wrote {found[name].name} and {path.name} in "
                f"{directory}, two files of {name}"
            )
        found[name] = path
    missing = [name for name in asked if name not in found]
    if missing:
        raise FileNotFoundError(
            f"{program} wrote no {', '.join(f'{name}.binpb' for name in missing)} "
            f"in {directory}, which it was asked to write"
        )
    return found


def readings(
    block: Block,
    checks: Sequence[str],
    directory: Path,
    *,
    answers: descriptor_answers_pb2.DescriptorAnswers,
    max_conditions: int | None = None,
    timeout: int = 3600,
) -> dict[str, bytes]:
    """The readings of each of `checks` that read the electromigration
    check's pool, by check, as its readings action writes them, of
    `block`'s pool, planned and simulated in `directory`, which exists, by
    `answers`, the pool's answers (`pool_answers`), and, where the hot
    carrier check is among them, its own pool of channels too; of the first
    `max_conditions` of the use's conditions alone, where given, as a
    fixture's recording simulates them. Each session takes at most
    `timeout` seconds. Every file that the program wrote is given, by its
    name (`Written`). Raises what failed, the channels' pool's too
    (`written`)."""
    found = written(
        block,
        checks,
        directory,
        answers=answers,
        max_conditions=max_conditions,
        timeout=timeout,
    )
    if found.channels_failure is not None:
        raise found.channels_failure
    return found.files()


def written(
    block: Block,
    checks: Sequence[str],
    directory: Path,
    *,
    answers: descriptor_answers_pb2.DescriptorAnswers,
    max_conditions: int | None = None,
    timeout: int = 3600,
) -> Written:
    """`readings`, but what keeps the hot carrier check's own pool of
    channels from being planned or simulated is that check's alone: every
    other check's readings are written without it, and the failure is kept
    (`Written.channels_failure`), as a sweep's check reads it."""
    arguments = _files(block, directory / "inputs")
    answered = str(
        _written(
            directory / "inputs",
            "pool_answers.binpb",
            answers.SerializeToString(deterministic=True),
        )
    )
    if max_conditions is not None:
        arguments.append(f"--max-conditions={max_conditions}")
    pool = _pool(
        directory / "electromigration",
        ELECTROMIGRATION,
        [*arguments, f"--answers={answered}"],
        ELECTROMIGRATION_STAGES,
        block.pdk,
        timeout,
    )
    reading = [
        *arguments,
        f"--pool-answers={answered}",
        f"--simulation-manifest={pool.manifest}",
        *_results("simulation", pool),
        *(f"--simulation-mismatch-results={path}" for path in pool.mismatch_results),
    ]
    failure: BaseException | None = None
    if _CHANNELS_READER in checks:
        try:
            channels = _pool(
                directory / "channels",
                CHANNELS,
                [*arguments, f"--pool-answers={answered}"],
                CHANNEL_STAGES,
                block.pdk,
                timeout,
            )
        except Exception as error:  # noqa: BLE001 - the hot carrier check's.
            failure = error
        else:
            reading += [
                f"--channel-manifest={channels.manifest}",
                *_results("channel", channels),
            ]
    read = [c for c in checks if not (c == _CHANNELS_READER and failure is not None)]
    out = directory / "readings"
    out.mkdir()
    reading += [f"--readings={check}={out / check}.binpb" for check in read]
    programs.ran(READINGS, reading)
    return Written(wrote(READINGS, out, read), failure)


def readings_of(
    spec: Spec[Any, Any],
    target: str,
    checks: Sequence[str],
    *,
    max_conditions: int | None = None,
    timeout: int = 3600,
) -> dict[str, bytes]:
    """`readings` of the block of `spec`, a spec of data's instance, which
    `target` names, by its PDK's own answers of the pool's programs
    (`pool_answers`), planned and simulated in a temporary directory, as a
    fixtures' generator and a test simulate a fixture's."""
    with tempfile.TemporaryDirectory(
        prefix="ledare-pool-", dir=os.environ.get("TEST_TMPDIR")
    ) as directory:
        return readings(
            Block.of(spec, target),
            checks,
            Path(directory),
            answers=pool_answers(spec.pdk),
            max_conditions=max_conditions,
            timeout=timeout,
        )


def symmetry(
    block: Block,
    extracted: str,
    directory: Path,
    *,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
    timeout: int = 3600,
) -> bytes:
    """The symmetry check's readings of `block`, whose extracted netlist is
    `extracted`, as its readings action writes them: its calibration
    planned and simulated in `directory`, which exists, of `estimated`,
    Ledare's estimates of a mismatch on its PDK, but those of `declined`,
    and of `overrides`' figures in place of theirs, those of either that
    are of `estimated`, as the block's pool's action is given them. Each
    session takes at most `timeout` seconds."""
    return symmetry_written(
        block,
        extracted,
        directory,
        estimated=estimated,
        declined=declined,
        overrides=overrides,
        timeout=timeout,
    )[SYMMETRY].read_bytes()


def symmetry_written(
    block: Block,
    extracted: str,
    directory: Path,
    *,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
    declined: Collection[str] = (),
    overrides: Mapping[str, float] = {},
    timeout: int = 3600,
) -> dict[str, Path]:
    """`symmetry`, but every file that the readings' program wrote in its
    directory of them, each by its name less `.binpb`, its readings by
    `SYMMETRY`, so that a file that it wrote beyond them is seen."""
    inputs = directory / "inputs"
    arguments = _files(block, inputs)
    arguments.append(
        "--extracted=" + str(_written(inputs, "extracted.spice", extracted.encode()))
    )
    names = {estimate.name for estimate in estimated}
    for estimate in sorted(estimated, key=lambda found: found.name):
        written = _written(
            inputs,
            f"estimate_{estimate.name}.binpb",
            estimate.SerializeToString(deterministic=True),
        )
        arguments.append(f"--estimate={written}")
    # What the block takes of them, as its extraction's file of what it
    # takes of a mismatch holds it (ledare/taken_estimates.py), which the
    # programs read as the symmetry check's actions give it them.
    taken = taken_estimates.message(
        [name for name in declined if name in names],
        {name: value for name, value in overrides.items() if name in names},
    )
    written = _written(
        inputs, "taken_estimates.binpb", taken.SerializeToString(deterministic=True)
    )
    arguments.append(f"--taken-estimates={written}")
    pool = _pool(
        directory / "calibration",
        CALIBRATION,
        arguments,
        CALIBRATION_STAGES,
        block.pdk,
        timeout,
    )
    out = directory / "symmetry_readings"
    out.mkdir()
    programs.ran(
        SYMMETRY_READINGS,
        [
            *arguments,
            f"--simulation-manifest={pool.manifest}",
            *_results("simulation", pool),
            *(
                f"--simulation-mismatch-results={path}"
                for path in pool.mismatch_results
            ),
            f"--readings={out / SYMMETRY}.binpb",
        ],
    )
    return wrote(SYMMETRY_READINGS, out, [SYMMETRY])
