# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Sweeps: checks variants of a block's parameters against its spec, through
layout and post-layout simulation. The command line of `ledare_block`'s
`name_sweep` targets, whose main module, main.py, holds BLAS and OpenMP to
one thread before it imports this one; see docs/sweeps.md.

    bazel run //blocks/strongarm:strongarm_sweep -- my_sweep.txtpb

Worker processes check variants, reusing each worker for several variants
when --jobs is greater than one: the schematic's spec tests, then (with a
layout) the layout, its matching, its electromigration, the
checks that read the electromigration check's pool beside it, from the
same simulations (`--pool-check`), and the sign-off checks of its cell and
circuit, DRC, LVS, extraction, the spec tests on the extracted netlist and
its symmetry; or, in a schematic_only sweep, of those, the checks that need
no layout. Its spec checks' pools are run in process by the runner's steps
(ledare/spec/data_run.py), and its sign-off pools, the electromigration
check's, the hot carrier check's and the symmetry check's, by the Rust
programs that a block's actions run (ledare/signoff/local_pool.py), both
through one loop of a pool's stages (ledare/spec/stages.py).
The variants share their sessions' results for the run
(ledare/sim/session_cache.py): a variant whose schematic an earlier
one had simulates only what its layout changes. A sweep varies the
parameters only: every variant is checked with the block's requirements on
the sweep's PDK. A variant may change a child's fields, and so place a cell
that no target declares, which the block's children test would fail for:
the sweep finds such instances as that test does, and reports them,
checking the variant all the same. It draws the cells of the blocks that a
variant places itself, first, in its process, each with the layout of the
block's child whose target lays it out, and gives them to the variant's
layout as data, as the build gives a layout action the cells that its
children's actions drew (ledare/layout/child_cells.py). A table of the worst value of each
expectation is printed, and the full SweepReport, with every measurement,
is written to the output directory along with each variant's parameters,
layout and netlists.
"""

from __future__ import annotations

import argparse
import fcntl
import importlib
import itertools
import multiprocessing
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback
from collections.abc import Callable, Collection, Iterator, Mapping, Sequence
from concurrent.futures import Future, ProcessPoolExecutor, as_completed
from concurrent.futures.process import BrokenProcessPool
from contextlib import ExitStack, contextmanager, suppress
from dataclasses import dataclass, field
from multiprocessing import reduction
from pathlib import Path
from typing import Any, Protocol

import psutil
from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ledare import arguments, block_spec, parameters, taken_estimates
from ledare import child as child_lib
from ledare import children as children_lib
from ledare import requirements as requirements_lib
from ledare import runfiles as ledare_runfiles
from ledare.child import Child, Other
from ledare.circuit import circuit_pb2
from ledare.layout import child_cells, dummies, extracted, references, verified
from ledare.layout import gds as gds_lib
from ledare.layout.cell import Cell
from ledare.layout.child_cells import ChildLayout, Drawer
from ledare.layout.tech import Tech
from ledare.pdk import (
    check_estimates,
    descriptor_answers_pb2,
    estimate_part_pb2,
    estimated_figure_pb2,
    mismatch_estimates,
    pdk_pb2,
    stress_estimates,
)
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.pdk.electromigration_estimates_listing import (
    ESTIMATES as ELECTROMIGRATION_ESTIMATES,
)
from ledare.pdk.pool_estimates_listing import ESTIMATES as PLANNED
from ledare.schematic.schematic import Block as Circuit
from ledare.schematic.schematic import Generator
from ledare.signoff import (
    local_pool,
    measuring,
    pool_program,
    report_pb2,
    reports_pb2,
)
from ledare.signoff.drc import drc_check
from ledare.signoff.electromigration import check as electromigration
from ledare.signoff.electromigration.limits import Limits, limits_of
from ledare.signoff.hot_carriers.channel_readings import ChannelReadings
from ledare.signoff.hot_carriers.channel_readings_pb2 import HotCarriersReadings
from ledare.signoff.lvs import lvs_report_pb2
from ledare.signoff.matching import matching_program
from ledare.signoff.pool import Given
from ledare.signoff.reading_tests import arguments as listing_arguments
from ledare.signoff.reading_tests import shortfalls_pb2
from ledare.signoff.readings import Readings
from ledare.signoff.readings_pb2 import PoolReadings
from ledare.signoff.symmetry import symmetry_program
from ledare.sim import session_cache
from ledare.spec import (
    data_run,
    data_spec,
    data_spec_pb2,
    prefixes,
    spec_report_pb2,
)
from ledare.spec import spec as spec_lib
from ledare.spec.dut import block as dut_block
from ledare.spec.dut import dut as dut_lib
from ledare.spec.reading import (
    describe_chosen,
    describe_stressed,
    describe_supply_cap,
)
from ledare.sweep import sweep_pb2


class SweepError(ValueError):
    """A sweep that can't run, e.g. with unknown tests or duplicate names."""


def variants(
    sweep: sweep_pb2.Sweep, parameters_type: type[Message]
) -> list[sweep_pb2.Variant]:
    """The variants a sweep checks: its variants, or with axes, every
    combination of one value from each axis applied to each of them. A
    combination's parameters are its parts' parameters, each replacing what
    the ones before it set, as a variant's replace the base's
    (`parameters.overridden`): later axes override earlier ones where they
    set the same field, a repeated field too. A part's clears (`clear`)
    clear what the parts before it set, and the base's fields. The parts
    are read as `parameters_type`, the block's parameters message."""
    if not sweep.axes:
        result = list(sweep.variants)
    else:
        bases = list(sweep.variants) or [sweep_pb2.Variant()]
        result = []
        for base in bases:
            for values in itertools.product(*(axis.values for axis in sweep.axes)):
                parts = [base, *values]
                name = "_".join(part.name for part in parts if part.name)
                combined = parameters_type()
                clear: list[str] = []
                for part in parts:
                    combined = parameters.cleared(
                        combined, part.clear, f"variant {name}"
                    )
                    clear += [path for path in part.clear if path not in clear]
                    combined = parameters.replaced(
                        combined, part.parameters, f"variant {name}"
                    )
                result.append(
                    sweep_pb2.Variant(
                        name=name,
                        parameters=text_format.MessageToString(combined),
                        clear=clear,
                    )
                )
    if not result:
        raise SweepError("the sweep has no variants")
    names = [variant.name for variant in result]
    for name in names:
        if not name or "/" in name or name.startswith("."):
            raise SweepError(f"variant name {name!r} can't name a directory")
    duplicates = sorted({name for name in names if names.count(name) > 1})
    if duplicates:
        raise SweepError(f"variant names are not unique: {', '.join(duplicates)}")
    return result


def with_tests(sweep: sweep_pb2.Sweep, tests: Sequence[str]) -> sweep_pb2.Sweep:
    """`sweep` running the spec's tests that `tests` name, each a method's
    name or several joined by ",", in place of the tests that it names
    (`--tests`); without any, `sweep` as it is. `run` refuses a name that
    the spec has no test of."""
    names = [name for entry in tests for name in entry.split(",") if name]
    if not names:
        return sweep
    narrowed = sweep_pb2.Sweep()
    narrowed.CopyFrom(sweep)
    narrowed.ClearField("tests")
    narrowed.tests.extend(names)
    return narrowed


def merged(
    base: Message, changes: str, source: str, clear: Sequence[str] = ()
) -> Message:
    """`base` with the fields that `clear` names cleared
    (`parameters.cleared`), then those set in textproto `changes` replaced,
    recursing into nested messages (`parameters.overridden`), as a
    ledare_block's `parameters` replace a file's (`parameters.with_values`),
    but for an empty list: `pins: []` sets no values, so it leaves the
    base's, where the dict's `"pins": []` empties them, and a variant
    clears them instead."""
    return parameters.overridden(
        parameters.cleared(base, clear, source), changes, source
    )


# A block's own figures for its devices' transients on a process, by device
# class (`listing_arguments.transient_figures`), by which the tests' program counts
# the voltages' shortfalls (`shortfalls`).
Figures = Mapping[str, listing_arguments.TransientFigure]

# The tests' program of a layout's checks, whose mode counts a check's
# shortfalls (`reading counts`, ledare/signoff/reading_tests/counts.rs), by
# its path in the runfiles.
READING = ledare_runfiles.own_path("ledare/signoff/reading_tests/reading")

# The tests' answers program, whose mode counts the sign-off report's
# shortfalls (`answers_reading counts`, ledare/signoff/answers_tests/
# counts.rs), whose code the program of the other checks doesn't carry.
ANSWERS = ledare_runfiles.own_path("ledare/signoff/answers_tests/answers_reading")

# The fill's program, which fills a drawn layout with its PDK's fill as a
# block's fill action does (ledare/layout/fill/fill_main.rs), by its path in
# the runfiles.
FILL = ledare_runfiles.own_path("ledare/layout/fill/fill_program")


def _signal(number: int) -> str:
    """The signal's name, or its number where it has none."""
    try:
        return signal.Signals(number).name
    except ValueError:
        return f"signal {number}"


def shortfalls(check: str, report: Message, figures: Figures) -> list[str]:
    """The shortfalls of `report`, `check`'s, as the target's
    `known_violations` keys them, nothing listed, an entry each that the
    target would list to accept them all, as the tests' program gives them
    (`counted`): of the voltages, each held to the block's own figure for its
    class's transients on the sweep's process where `figures` gives one, as
    the voltage test holds it."""
    return list(counted(READING, check, report, figures).keys)


def counted(
    program: str, check: str, report: Message, figures: Figures | None = None
) -> shortfalls_pb2.Shortfalls:
    """What `program`, a tests' program by its path in the runfiles
    (`READING`, `ANSWERS`), counts of `report`, `check`'s, of a file of the
    report (`counts`), run as a process, as the build runs it
    (proposals/done/layout_in_rust.md, Decided 18), the block's own figures for
    its devices' transients, `figures`, given to the tests' program of a
    layout's checks. The program runs in the files' directory, which it names
    them in, so that its command line is ASCII whatever the directory's name.
    A SweepError of the program's error where it fails, of the signal or the
    status that stopped it, its words as UTF-8 can show them, where it
    couldn't run, or where it wrote no counts."""

    def failed(said: str) -> SweepError:
        return SweepError(
            f"the shortfalls of {check}'s report couldn't be counted: {said}"
        )

    with tempfile.TemporaryDirectory(prefix="ledare_counts_") as directory:
        here = Path(directory)
        (here / "report.binpb").write_bytes(report.SerializeToString())
        try:
            command = [
                str(_runfile(program)),
                "counts",
                f"--check={check}",
                "--report=report.binpb",
                "--out=shortfalls.binpb",
            ]
        except FileNotFoundError as missing:
            raise failed(f"the tests' program couldn't run: {missing}") from missing
        if figures is not None:
            # The figures of the sweep's process, which hold whatever the
            # report names, in a file, so that no reason's size or bytes can
            # stop the program's launch; the mode reads them of the voltages
            # alone.
            (here / "figures.binpb").write_bytes(
                shortfalls_pb2.BlockTransientFigures(
                    figures=[
                        shortfalls_pb2.BlockTransientFigure(
                            device_class=device_class,
                            peak=figure.peak,
                            duty=figure.duty,
                            why=figure.why,
                        )
                        for device_class, figure in figures.items()
                    ]
                ).SerializeToString()
            )
            command.append("--figures=figures.binpb")
        try:
            done = subprocess.run(command, capture_output=True, cwd=here)
        except OSError as unrun:
            raise failed(f"the tests' program couldn't run: {unrun}") from unrun
        said = done.stderr.decode("utf-8", "replace").strip()
        if done.returncode < 0:
            raise failed(
                f"the tests' program was stopped by {_signal(-done.returncode)}"
                + (f": {said}" if said else "")
            )
        if done.returncode != 0:
            raise failed(said or f"the tests' program exited with {done.returncode}")
        keys = here / "shortfalls.binpb"
        if not keys.exists():
            raise failed("the tests' program exited with 0 and wrote no counts")
        return shortfalls_pb2.Shortfalls.FromString(keys.read_bytes())


@dataclass(frozen=True)
class PoolCheck:
    """A check that reads the electromigration check's pool beside it, as a
    sweep runs it (`--pool-check`, which ledare.bzl writes of each such check
    of `_POOL_CHECKS`, "<check>|<program>|cells"): its key, which names its
    field of the variant's record and its check in the tests' program's
    count of its report's shortfalls, which the `volts` column counts
    (`count`); its program's main module, whose `measure`, the check's
    function of what it measures from, which the program's command line
    calls with what it loads, the sweep calls with what the variant has
    (`measure`), and refuses to start without (`run`); and whether it reads
    the cells that the layout draws, which a schematic_only sweep doesn't
    draw."""

    check: str
    program: str
    cells: bool

    @staticmethod
    def parse(argument: str) -> PoolCheck:
        """A `--pool-check` argument."""
        parts = argument.split("|")
        if len(parts) != 3 or not all(parts[:2]) or parts[2] not in ("", "cells"):
            raise SweepError(f"--pool-check={argument}: not <check>|<program>|[cells]")
        check, program, cells = parts
        return PoolCheck(check, program, cells == "cells")

    def measure(self, given: Given) -> Message:
        """The check's report of `given`, as its program, a Rust program
        that its action runs, writes it of the files that it reads, run as
        a process by the program's Python wrapper, the main module's
        `measure` (signoff/pool_program.py)."""
        return importlib.import_module(self.program).measure(given)

    def count(self, report: Message, figures: Figures) -> int:
        """How many shortfalls `report`, of this check, has, as the target's
        `known_violations` keys them, nothing listed, as the tests' program
        counts them (`shortfalls`), each held to the block's own figure for
        its class's transients where `figures`, by class, gives one, which
        only the voltages read."""
        return len(shortfalls(self.check, report, figures))


@dataclass(frozen=True)
class Block:
    """What a sweep needs to know about a block: its generator, the path of
    its generator file (ledare/block.py), or "module:function" of one that
    Python makes, as a test names one (ledare/child.py, `generator`), a
    reference to its spec's class, as "module:attribute", and to its layout,
    `stick:...` or `script:...` (ledare/layout/references.py), and its
    parameter and requirement files and tools as paths. A block without requirement files (`{}`) gives its spec none
    (see `Spec`). A parent's children on each process, and the other blocks
    that a block depends on, are as the children test takes them, from
    which the sweep finds the cells that no target declares (`undeclared`):
    none for a block that names no children and depends on no other."""

    label: str
    generator: str
    spec: str
    layout: str | None
    parameters_files: dict[str, Path]
    requirements_files: dict[str, Path]
    magic: Path | None
    netgen: Path | None
    # //third_party/klayout:strmrun, for PDKs with a KLayout DRC deck.
    klayout: Path | None
    # Each process's children, `<field>|<target>|<generator file>|<path>`,
    # their generator files' and parameter files' paths in the runfiles, or
    # absolute, and the other blocks, `<target>|<generator file>|<module>,...`,
    # as ledare/child.py reads them.
    children: Mapping[str, Sequence[str]] = field(default_factory=dict)
    others: Sequence[str] = ()
    # The layouts of its children's targets, at any depth, each
    # "<path>|<stick:... or script:...>" (child_cells.child_layouts), which draw, in
    # the sweep's process, the cells of the blocks that a variant places,
    # at the variant's parameters, which no target need declare, as the
    # build gives a layout action the cells that its children's own actions
    # drew (ledare/layout/child_cells.py).
    child_layouts: Sequence[str] = ()
    # The checks that read the electromigration check's pool beside it,
    # which a block with a layout has.
    pool_checks: Sequence[PoolCheck] = ()
    # Ledare's estimates that the block's exceptions file declines, and its
    # own figures in place of others', by process, those of a mismatch and
    # a stress that its spec checks there get, which the variants' samples
    # deal as the block's checks' do (`taken`), and those that the pool's
    # planning reads, as its pool's actions get them (`limits`), each from
    # its extraction's file of them (`--taken-estimates`).
    declined_estimates: Mapping[str, Collection[str]] = field(default_factory=dict)
    estimate_overrides: Mapping[str, Mapping[str, float]] = field(default_factory=dict)
    # Its own figures for its devices' transients, by process, then device
    # class, by which its `volts` column counts the voltages as its voltage
    # test holds them (`--transient-figures`, decided by the user on commit ca077a802);
    # what it takes of Ledare's estimates of a check's figures it gets
    # none of, so that the column counts against those estimates.
    transient_figures: Mapping[str, Figures] = field(default_factory=dict)
    # Of a spec of data (`spec` is `ledare.spec.data_spec:<file>`), the
    # module that states the gradients across the die that every spec
    # assumes, as blocks/process.py does, which its expressions read
    # (`process().threshold_gradient`), as its checks are given it
    # (LedareBlockInfo's `process`).
    process: str | None = None


def taken(
    block: Block,
    sweep: sweep_pb2.Sweep,
    estimated: Sequence[estimate_part_pb2.EstimatePart],
) -> tuple[frozenset[str], dict[str, float]]:
    """What the variants of `sweep` take of `estimated`, Ledare's estimates
    on its PDK that its runs deal, of a mismatch and of a finger's stress:
    those that they decline, and their own figures in place of others', by
    name: the block's exceptions file's, but of an estimate that the sweep's
    file declines or overrides, the sweep's (decision 2 of
    proposals/done/estimates.md). Raises SweepError for one in the sweep's
    file that isn't of `estimated`, that it both declines and overrides, or
    whose figure isn't above 0 or is the estimate's own
    (`estimates.own_figure`)."""
    names = {estimate.name: estimate for estimate in estimated}
    own = set(sweep.declined_estimates) | set(sweep.estimate_overrides)
    unknown = sorted(own - set(names))
    if unknown:
        raise SweepError(
            f"the sweep's file takes {', '.join(unknown)}, which is no estimate of "
            f"{sweep.pdk}'s that the sweep deals; those are "
            f"{', '.join(sorted(names)) or 'none'}"
        )
    both = sorted(set(sweep.declined_estimates) & set(sweep.estimate_overrides))
    if both:
        raise SweepError(
            f"the sweep's file both declines and overrides {', '.join(both)}"
        )
    for name, value in sorted(sweep.estimate_overrides.items()):
        if not value > 0 or value == estimates_lib.own_figure(names[name]):
            raise SweepError(
                f"the sweep's file gives {value:g} for {name}, in its unit, "
                "which is not above 0, or is the estimate's own figure"
            )
    overrides = {
        name: value
        for name, value in block.estimate_overrides.get(sweep.pdk, {}).items()
        if name not in own and name in names
    }
    overrides.update(sweep.estimate_overrides)
    declined = {
        name
        for name in block.declined_estimates.get(sweep.pdk, ())
        if name not in own and name in names
    }
    return frozenset(declined | set(sweep.declined_estimates)), overrides


def limits(block: Block, pdk: pdk_lib.Pdk) -> Limits:
    """The PDK's electromigration limits filled from Ledare's estimates of
    them, as the block's pool's actions fill them (`limits_of`): those that
    the pool's planning reads, a column above the PDK's hottest, as the
    block's exceptions file takes them, which a sweep's file doesn't, and the
    check's figures alone, as a licon's, which the check holds whatever the
    block takes of them."""
    estimated = check_estimates.load(
        pdk, ELECTROMIGRATION_ESTIMATES, estimate_part_pb2.EstimatePart
    )
    return limits_of(
        pdk,
        [estimate for estimate in estimated if estimate.name in PLANNED],
        [estimate for estimate in estimated if estimate.name not in PLANNED],
        [
            name
            for name in block.declined_estimates.get(pdk.name, ())
            if name in PLANNED
        ],
        {
            name: value
            for name, value in block.estimate_overrides.get(pdk.name, {}).items()
            if name in PLANNED
        },
    )


def _data_spec(block: Block) -> data_spec_pb2.DataSpec:
    """The spec of data that `block`'s spec is, whose class declares its
    hooks alone and whose tests the runner's steps run (`data_run`). Raises
    TypeError for a reference to a Python spec's class, which a block's
    spec never is (decisions/specs.md, "A block's bench and spec are data,
    ...")."""
    path = data_spec.file_of(block.spec)
    if path is None:
        raise TypeError(
            f"{block.spec} names a Python spec's class, but a block's spec is "
            "data: ledare.spec.data_spec:<its file>"
        )
    return data_spec.found_of(path)


def test_names(block: Block) -> list[str]:
    """The tests of `block`'s spec of data, as a report names them,
    `test_<name>`."""
    return data_run.test_names(_data_spec(block))


@dataclass(frozen=True)
class Variant:
    """What a variant's spec runs on, beside its block under test: the
    block's spec's class, the variant's parameters and its use's
    requirements on the PDK, the block's generator and its layout
    generator, with the blocks that it places, and what the variant takes
    of Ledare's estimates."""

    spec_class: type[spec_lib.Spec]
    pdk: pdk_lib.Pdk
    parameters: Message
    requirements: Message
    generator: Generator[Message]
    schematic: Circuit
    layout: Drawer | None
    placed: Sequence[ChildLayout]
    estimated: Sequence[estimate_part_pb2.EstimatePart]
    stressed: Sequence[estimate_part_pb2.EstimatePart]
    declined: Collection[str]
    overrides: Mapping[str, float]


def spec_report(
    block: Block,
    variant: Variant,
    dut: Circuit,
    lvs: lvs_report_pb2.LvsReport | None,
    report: spec_report_pb2.SpecReport,
    tests: Sequence[str],
) -> None:
    """Runs the spec's tests that `tests` names, or all, on `dut`, the
    variant's schematic or its extracted block, whose LVS report is `lvs`,
    into `report`: through the runner's steps in process (`data_run`), on
    the block under test that a check's `dut` program writes, but its cases
    of the block's code (`dut.block_under_test`), and of its layout, which
    it draws in process, only what the tests read (`data_run.layout_reads`):
    so that a schematic_only sweep of tests that read none needs no layout
    that draws. The wiring's coupling, likewise, is of the variant's block,
    0 of each aggressor before layout."""
    found = _data_spec(block)
    cell = (
        dut_block.drawn_cell(
            variant.layout, variant.parameters, variant.pdk, variant.placed
        )
        if variant.layout is not None
        else None
    )
    reads = data_run.layout_reads(found, tests)
    under_test = dut_lib.block_under_test(
        label=block.label,
        reference=child_lib.named(block.generator, variant.generator),
        generator=variant.generator,
        parameters=variant.parameters,
        requirements=variant.requirements,
        pdk=variant.pdk,
        schematic=variant.schematic,
        dut=dut,
        lvs=lvs,
        places=cell if reads.places(extracted=lvs is not None) else None,
        area=cell if reads.area else None,
        coupling=reads.coupling,
        estimated=variant.estimated,
        stressed=variant.stressed,
        declined=variant.declined,
        overrides=variant.overrides,
        process=block.process,
        cases=False,
    )
    with tempfile.TemporaryDirectory(prefix="ledare-runner-") as rounds:
        report.CopyFrom(
            data_run.run(
                found,
                data_run.measurement_types(found),
                under_test,
                variant.pdk,
                tests,
                Path(rounds),
            )
        )


def undeclared(
    generator: Generator[Message],
    instance: spec_lib.Spec,
    children: Sequence[Child],
    others: Sequence[Other],
) -> list[sweep_pb2.UndeclaredInstance]:
    """The cells that no target declares that a variant places: the
    modules that another block's code made, at parameters that none of
    the block's `children` on the process has, in `instance`'s block under
    test, the variant's schematic, and in the benches of every test of its
    spec, as the block's children test finds them, which fails for them
    (ledare/children.py), each compared with the child whose field the
    variant changed, if one holds its parameters. `generator` is the
    block's, and `others` the blocks that it depends on. A block that names
    no children and depends on no other block places none, so its benches
    aren't built."""
    if not children and not others:
        return []
    roots = [("", instance.dut), *children_lib.benches(instance)]
    return [
        sweep_pb2.UndeclaredInstance(
            instance=found.instance,
            more_instances=found.more,
            generator=found.generator,
            child=found.child.field if found.child else "",
            target=found.target,
            differences=found.differences,
        )
        for found in children_lib.undeclared(
            roots, generator, children, others, instance.parameters
        )
    ]


class Pool:
    """A variant's pools and their readings, made in process into
    `directory` the first time that a check reads them (`read`), as a
    block's actions make them: the electromigration check's pool, of its
    spec's DC states and activities at the conditions of its use, and, where
    the hot carrier check is among `checks`, its own pool of channels,
    planned, simulated and read by the Rust programs that the actions run
    (ledare/signoff/local_pool.py), of `block`, the variant's spec's, by
    `answers`, the pool's answers of the PDK's limits; and each of `checks`'
    readings of them, which every check that reads the pool then reads,
    simulating nothing again. Where they couldn't be made, why, a traceback,
    which each check reports as its error (`failure`); but where the hot
    carrier check's own pool of channels alone couldn't be, what it failed
    with is that check's error alone, as each other check reads the
    electromigration check's pool without it (`local_pool.written`). What keeps the
    conditions from being known, a use that states no lifetime or that the
    limits don't cover, plans nothing, and each check's readings say it, as
    a block's do. A variant's lasts while those checks read it (`pool`)."""

    def __init__(
        self,
        directory: Path,
        block: local_pool.Block,
        answers: descriptor_answers_pb2.DescriptorAnswers,
        checks: Sequence[str],
    ) -> None:
        self.directory = directory
        self.block = block
        self.answers = answers
        self.checks = list(dict.fromkeys(checks))
        # Each check's readings, by check; None where nothing made them.
        self.found: Mapping[str, bytes] | None = None
        # What kept the hot carrier check's own pool of channels from being
        # made, which that check alone reads; None where nothing did.
        self.channels_failure: BaseException | None = None
        # Why they couldn't be made, a traceback; "" where they were, or
        # nothing tried.
        self.failure = ""

    def make(self) -> None:
        """Makes the pools and the readings, where nothing has tried; where
        they can't be made, keeps why (`failure`), and raises it."""
        if self.found is not None:
            return
        if self.failure:
            raise PoolError(self.failure)
        try:
            made = local_pool.written(
                self.block, self.checks, self.directory, answers=self.answers
            )
        except Exception:
            self.failure = traceback.format_exc()
            raise
        self.found = made.files()
        self.channels_failure = made.channels_failure

    def read(self, check: str) -> Readings:
        """`check`'s readings, one of `checks`, as its readings action
        writes them: the hot carrier check's of its channels too
        (`ChannelReadings`). Raises what made them fail, and of the hot
        carrier check what kept its own pool of channels from being made."""
        self.make()
        assert self.found is not None
        if check == HOT_CARRIERS and self.channels_failure is not None:
            raise self.channels_failure
        if check == HOT_CARRIERS:
            return ChannelReadings(HotCarriersReadings.FromString(self.found[check]))
        return Readings(PoolReadings.FromString(self.found[check]))


class PoolError(RuntimeError):
    """A variant's pool that couldn't be made, which a check read again:
    the traceback of why."""


# The check that reads the channels of its own pool beside the
# electromigration check's (local_pool.py).
HOT_CARRIERS = "hot_carriers"

# The electromigration check's key, of the readings of its own.
ELECTROMIGRATION = "electromigration"


@contextmanager
def pool(
    block: local_pool.Block,
    answers: descriptor_answers_pb2.DescriptorAnswers,
    checks: Sequence[str],
) -> Iterator[Pool]:
    """A variant's pool of `block` by `answers`, read by `checks`, in a
    directory of its own, which it removes as the checks that read it
    have."""
    with tempfile.TemporaryDirectory(prefix="ledare-pool-") as simulations:
        yield Pool(Path(simulations), block, answers, checks)


def check_variant(
    block: Block,
    sweep: sweep_pb2.Sweep,
    variant: sweep_pb2.Variant,
    directory: Path,
    pdk: pdk_lib.Pdk | None = None,
) -> sweep_pb2.VariantReport:
    """Checks one variant on `pdk`, by default the sweep's PDK as
    `pdk_lib.load` gives it, writing its files to `directory`."""
    report = sweep_pb2.VariantReport(name=variant.name)
    try:
        _check_variant(
            block,
            sweep,
            variant,
            directory,
            pdk if pdk is not None else pdk_lib.load(sweep.pdk),
            report,
        )
    except Exception:  # noqa: BLE001 - reported per variant.
        report.error = traceback.format_exc()
    return report


def _fill(
    block: Block,
    pdk: pdk_lib.Pdk,
    drawn: Path,
    cells: Path,
    circuit: Path,
    gds: Path,
    workdir: Path,
) -> None:
    """`drawn`, a variant's layout as drawn, of `cells` and the schematic
    `circuit`, filled with `pdk`'s fill, of the descriptor that the sweep
    holds, into `gds` by the fill's program, by the block's KLayout and
    Magic, as a block's fill action fills it: the generators run in
    `workdir`, which keeps their logs, the descriptor's file there too; a
    SweepError of the program's words where it fails, which name the logs
    there."""
    workdir.mkdir(parents=True, exist_ok=True)
    descriptor = workdir / "descriptor.binpb"
    descriptor.write_bytes(pdk.descriptor.SerializeToString())
    done = subprocess.run(
        [
            str(_runfile(FILL)),
            f"--drawn={drawn}",
            f"--cells={cells}",
            f"--circuit={circuit}",
            f"--descriptor={descriptor}",
            f"--klayout={block.klayout}",
            f"--magic={block.magic}",
            f"--gds={gds}",
            f"--workdir={workdir}",
        ],
        capture_output=True,
        text=True,
    )
    if done.returncode != 0:
        said = done.stderr.strip()
        if done.returncode < 0:
            said = f"the fill's program was stopped by {_signal(-done.returncode)}" + (
                f": {said}" if said else ""
            )
        elif not said:
            said = f"the fill's program exited with {done.returncode}"
        raise SweepError(f"the layout couldn't be filled: {said}")


def _check_variant(
    block: Block,
    sweep: sweep_pb2.Sweep,
    variant: sweep_pb2.Variant,
    directory: Path,
    pdk: pdk_lib.Pdk,
    report: sweep_pb2.VariantReport,
) -> None:
    directory.mkdir(parents=True, exist_ok=True)
    # Ledare's estimates of a mismatch that the PDK's models don't draw,
    # which the variants' samples deal, as the block's checks' do, but those
    # that the block or the sweep's file declines, by their own figures
    # where either gives one.
    estimated = mismatch_estimates.load(pdk)
    # And of a finger's stress that they leave out, which the variants'
    # extracted fingers take, as the block's checks' do.
    stressed = stress_estimates.load(pdk)
    declined, overrides = taken(block, sweep, [*estimated, *stressed])
    # The limits that the pool's checks hold, as the block's do, and the
    # pool's answers, of those that its planning reads, as the block's pool's
    # actions are given them.
    filled = limits(block, pdk)
    answers = local_pool.pool_answers(
        pdk,
        block.declined_estimates.get(pdk.name, ()),
        block.estimate_overrides.get(pdk.name, {}),
    )
    generator = child_lib.generator(block.generator, None)
    spec_class = block_spec.spec_class(block.spec)
    path = block.parameters_files[sweep.pdk]
    base = parameters.read_file(path, generator.parameters_type, str(path))
    params = merged(base, variant.parameters, f"variant {variant.name}", variant.clear)
    report.parameters = text_format.MessageToString(params)
    (directory / "parameters.txtpb").write_text(report.parameters)
    requirements = requirements_lib.read(
        spec_class,
        block.requirements_files.get(sweep.pdk),
        f"{block.label} on {sweep.pdk}",
    )

    # The children's files and the other blocks' code are the build's: a
    # missing one is the variant's error.
    children = [
        child_lib.parse(argument, _runfile)
        for argument in block.children.get(sweep.pdk, ())
    ]
    others = [child_lib.other(argument, _runfile) for argument in block.others]

    schematic = generator(params, pdk)
    instance = spec_class(schematic, pdk, params, requirements=requirements)
    # Not the variant's error: a bench of a test that the sweep doesn't run
    # may raise at the variant's parameters, and those that it runs record
    # their own errors.
    try:
        report.undeclared.extend(undeclared(generator, instance, children, others))
    except Exception:  # noqa: BLE001 - reported, and the variant checked.
        report.undeclared_error = traceback.format_exc()
    layout = layout_of(block.layout, generator) if block.layout else None
    placed = child_cells.child_layouts(
        block.child_layouts, references.resolver(_runfile)
    )
    checked = Variant(
        spec_class=spec_class,
        pdk=pdk,
        parameters=params,
        requirements=requirements,
        generator=generator,
        schematic=schematic,
        layout=layout,
        placed=placed,
        estimated=estimated,
        stressed=stressed,
        declined=declined,
        overrides=overrides,
    )
    # Named before its records, as a check's report is, which say what its
    # netlist rests on by which it is (`record_resting`).
    report.schematic.block = block.label
    report.schematic.pdk = pdk.name
    report.schematic.module = schematic.name
    report.schematic.netlist = spec_report_pb2.SpecReport.SCHEMATIC
    spec_report(block, checked, schematic, None, report.schematic, sweep.tests)
    if layout is None:
        return
    if sweep.schematic_only:
        # What needs no layout: of the sign-off checks, the well bias, the
        # device sizes, the MOS capacitors' and the speed-critical fanout, and
        # of those that read the pool, all but those that read the cells,
        # which alone have the pool simulated.
        report.signoff.CopyFrom(circuit_signoff(schematic.package, pdk))
        reading = reading_pool(block, cells=False)
        if reading:
            with pool(
                local_pool.Block.of(instance, block.label),
                answers,
                [found.check for found in reading],
            ) as simulations:
                with suppress(Exception):
                    # Kept as each check's error (`failure`).
                    simulations.make()
                pool_reports(
                    block, filled.pdk, schematic.package, None, simulations, report
                )
        return
    assert block.magic and block.netgen and block.klayout
    # The blocks that it places drawn first, in this process, and given to
    # it as data, as a layout action is given its children's cells.
    cell = layout(params, pdk, child_cells.drawn(schematic, pdk, placed))
    # Drawn, and then filled with the PDK's fill, as a block's layout
    # action and fill action do (ledare/layout/layout.bzl).
    drawn = directory / "drawn.gds"
    gds_lib.write(cell, Tech(pdk), drawn)
    cells = directory / "cells.binpb"
    cells.write_bytes(cell.library(pdk.name).SerializeToString())
    circuit = directory / "circuit.binpb"
    circuit.write_bytes(schematic.package.SerializeToString())
    gds = directory / "layout.gds"
    _fill(block, pdk, drawn, cells, circuit, gds, directory / "fill")
    box = cell.bbox
    report.width_um, report.height_um = box.width / 1000, box.height / 1000
    # Without the cells that blocks' own tests check, which a sweep doesn't
    # read, nor whose code the modules are: the shortfalls of the blocks
    # that a variant places all count, and a variant that places a child at
    # other sizes, which no test of its own checks, is reported, not refused
    # (its instances in `undeclared`, above).
    # The check's program, run as a process, as the action runs it, of the
    # variant's PDK and its answers filled from Ledare's estimates, as the
    # PDK's answers file keeps them.
    report.matching.CopyFrom(
        matching_program.report(
            cell, schematic.package, pdk, filled=matching_program.answers(pdk)
        )
    )
    with pool(
        local_pool.Block.of(instance, block.label),
        answers,
        [ELECTROMIGRATION, *(found.check for found in reading_pool(block, cells=True))],
    ) as simulations:
        report.electromigration.CopyFrom(
            electromigration_report(
                cell,
                schematic.package,
                filled,
                lambda: simulations.read(ELECTROMIGRATION),
                block.label,
            )
        )
        # After it, as they read what it simulated.
        pool_reports(block, filled.pdk, schematic.package, cell, simulations, report)
    report.signoff.CopyFrom(signoff(cell, schematic.package, pdk))
    report.drc.CopyFrom(drc_check.drc_report(pdk, gds, directory / "drc"))
    try:
        post_layout = verified.extract_verified(
            block.magic,
            block.netgen,
            pdk,
            gds,
            schematic,
            directory,
            dummies.by_module(cell),
            cell.library(pdk.name),
        )
    except extracted.UnverifiedError as error:
        report.lvs.CopyFrom(error.lvs)
        return
    report.lvs.CopyFrom(post_layout.lvs)
    shutil.copyfile(post_layout.netlist, directory / "extracted.spice")
    dut = post_layout.block
    report.extracted.lvs.CopyFrom(post_layout.lvs)
    report.extracted.block = block.label
    report.extracted.pdk = pdk.name
    report.extracted.module = dut.name
    report.extracted.netlist = spec_report_pb2.SpecReport.EXTRACTED
    # Alone, without the variants' shared sessions: a variant's sessions
    # after layout are its extraction's, which another variant repeats only
    # where it draws the same cell, and the largest.
    with session_cache.alone():
        spec_report(block, checked, dut, post_layout.lvs, report.extracted, sweep.tests)
    # The symmetry check's calibration of the extracted netlist, its pool
    # planned, simulated and read in process by the Rust programs that the
    # block's actions run, its units dealing the estimates of a mismatch as
    # the variant's spec checks do; and its report of them, as its action's
    # program writes it.
    with tempfile.TemporaryDirectory(prefix="ledare-calibration-") as calibrated:
        readings = local_pool.symmetry(
            local_pool.Block.of(
                spec_class(schematic, pdk, params, requirements=requirements),
                block.label,
            ),
            post_layout.netlist.read_text(),
            Path(calibrated),
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
    report.symmetry.CopyFrom(
        symmetry_program.report_of(pdk, schematic.package, readings)
    )


def electromigration_report(
    cell: Cell,
    package: circuit_pb2.Package,
    filled: Limits,
    readings: Callable[[], Readings],
    target: str,
) -> reports_pb2.ElectromigrationReport:
    """The current in the wires and cuts of a variant's layout, `cell`, the
    layout of `package`, against the PDK's limits filled from Ledare's
    estimates (`filled`, `limits`), at every DC state and over every
    activity's period that its spec declares at every condition that the
    block's electromigration test simulates (its program, run as a process:
    `electromigration.measure_target`), of the readings of the variant's
    pool that `readings` gives (`Pool.read`). Without what the target lists
    for the check, its `unchecked` and its `known_violations`, which a sweep
    doesn't read: a spec that declares no DC state and no activity is
    reported as unchecked, and every shortfall counts. What kept it from
    measuring, an exception too, as its pool that couldn't be simulated, is
    its `error`, not the variant's: its other checks stand."""
    try:
        report = electromigration.measure_target(
            cell, package, Tech(filled.pdk), readings(), target, filled, in_process=True
        )
    except Exception:  # noqa: BLE001 - reported, and the variant checked.
        return reports_pb2.ElectromigrationReport(
            cell=cell.name, pdk=filled.pdk.name, error=traceback.format_exc()
        )
    return report


def reading_pool(block: Block, cells: bool) -> list[PoolCheck]:
    """The checks of `block` that read the electromigration check's pool
    beside it that a variant runs: with its `cells`, all of them, and
    without, as a schematic_only sweep draws none, those that don't read
    them."""
    return [found for found in block.pool_checks if cells or not found.cells]


def _failed(
    found: Message, package: circuit_pb2.Package, pdk: pdk_lib.Pdk, why: str
) -> None:
    """`found`, a check's report in the variant's record, as what kept the
    check from measuring `package` on `pdk`, `why`, its error, which every
    such report has, beside its cell and its process (`VariantReport` in
    sweep.proto)."""
    found.Clear()
    report: Any = found
    report.cell, report.pdk, report.error = package.top, pdk.name, why


def pool_reports(
    block: Block,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    cell: Cell | None,
    variant_pool: Pool,
    report: sweep_pb2.VariantReport,
) -> None:
    """The reports of the checks that read the electromigration check's pool
    beside it (`block.pool_checks`), of `package`, the variant's circuit,
    each in `report`'s field named by its key: the report of the check's
    function of what it measures from (`PoolCheck.measure`), which its
    program's command line calls with what it loads from its action's
    files, given what the variant has: its readings of the variant's pool,
    `variant_pool`, as its action reads its file (`Pool.read`); and `cell`
    where the check reads the cells, as its action is given them. Without
    what the block lists, which a sweep doesn't read. Where the pool
    couldn't be simulated, each check's report is that failure, as its
    error, and no check runs, so that none simulates it again. Without
    `cell`, as a schematic_only sweep draws none, those that read the cells
    don't run (`reading_pool`). A check that fails is its report's `error`,
    not the variant's: its other checks stand."""
    checks = reading_pool(block, cells=cell is not None)
    if not checks:
        return
    if variant_pool.failure:
        for pooled in checks:
            _failed(
                getattr(report, pooled.check),
                package,
                pdk,
                "the variant's DC states and activities, which the check reads, "
                f"couldn't be simulated:\n{variant_pool.failure}",
            )
        return
    with pool_program.sharing():
        for pooled in checks:
            _pool_report(block, pdk, package, cell, variant_pool, report, pooled)


def _pool_report(
    block: Block,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    cell: Cell | None,
    variant_pool: Pool,
    report: sweep_pb2.VariantReport,
    pooled: PoolCheck,
) -> None:
    """`pool_reports`' report of `pooled`, of its readings of the variant's
    pool, as its readings action writes them; what fails to read them is
    the check's error too."""
    found = getattr(report, pooled.check)
    try:
        given = Given(
            target=block.label,
            pdk=pdk,
            package=package,
            cell=cell if pooled.cells else None,
            readings=variant_pool.read(pooled.check),
            # A sweep fills the answers in process, through the same
            # fill as the answers actions (decisions/pdks_and_tools.md,
            # "A check's figure that the PDK leaves out is filled from
            # Ledare's estimate ...").
            answers=None,
        )
        found.CopyFrom(pooled.measure(given))
    except Exception:  # noqa: BLE001 - reported per check.
        _failed(found, package, pdk, traceback.format_exc())


def signoff(
    cell: Cell, package: circuit_pb2.Package, pdk: pdk_lib.Pdk
) -> report_pb2.SignoffReport:
    """The sign-off report of a variant's layout, `cell`, and its circuit,
    `package`, as the block's sign-off checks' action measures them
    (ledare/signoff/measuring.py): what the checks of the cell and the
    circuit find, a check that can't measure saying why in its `errors`, and
    every hazard that the PDK answers as unchecked. What keeps it from
    measuring at all is an error of its own, not the variant's."""
    try:
        return measuring.measure(cell.library(pdk.name), package, pdk)
    except Exception:  # noqa: BLE001 - reported, and the variant checked.
        return report_pb2.SignoffReport(
            cell=cell.name,
            pdk=pdk.name,
            errors=[report_pb2.SignoffError(reason=traceback.format_exc())],
        )


def circuit_signoff(
    package: circuit_pb2.Package, pdk: pdk_lib.Pdk
) -> report_pb2.SignoffReport:
    """The sign-off report of the checks that read a variant's circuit,
    `package`, alone, the well bias (ledare/signoff/well_bias/well_bias.rs),
    the device sizes (signoff/device_sizes/device_sizes.rs there), the MOS
    capacitors' gate area
    (signoff/mos_capacitors/mos_capacitors.rs there) and the
    speed-critical fanout
    (signoff/speed_critical_fanout/speed_critical_fanout.rs there), as the
    sign-off checks' action
    measures them (`signoff circuit`, ledare/signoff/program, through
    measuring.py),
    for a schematic_only sweep, which draws no layout; with every hazard
    that the PDK answers as unchecked. What keeps it from measuring at all
    is an error of its own, not the variant's, as `signoff`'s is."""
    try:
        return measuring.measure_circuit(package, pdk)
    except Exception:  # noqa: BLE001 - reported, and the variant checked.
        return report_pb2.SignoffReport(
            cell=package.top,
            pdk=pdk.name,
            errors=[report_pb2.SignoffError(reason=traceback.format_exc())],
        )


@dataclass(frozen=True)
class _Task:
    """What a worker process is given with each variant, beside the block
    and the variant: how it shares its sessions' results with the others of
    its run (session_cache.share), through the run's directory, `sessions`,
    as the `rank`th of the `ranks` variants checked at once; and the PDK's
    descriptor as the run loaded it, `pdk`, serialized, which the variant
    is checked on, so that a worker's PDK is its run's, as a program that
    calls the sweep with a PDK of its own makes it
    (blocks/miller_ota/sky130_passive_sweep.py)."""

    sessions: Path
    rank: int
    ranks: int
    pdk: bytes


class _Passed(Protocol):
    """A file descriptor of the pool's process as a spawned worker is given
    it (`multiprocessing.reduction.DupFd`), which gives the worker's own."""

    def detach(self) -> int: ...


@dataclass(frozen=True)
class _PassedFile:
    """An open file by a process's descriptor, `fd`: the pool's, which each
    worker that the pool spawns is given as it starts, and which unpickles
    in the worker as the worker's own descriptor of the same open file. Its
    pickling, as the worker's process starts, has the process given it
    (`multiprocessing.reduction.DupFd`), not sent once it runs, so the
    worker has it whether the pool's process lives on or not."""

    fd: int

    def __reduce__(
        self,
    ) -> tuple[Callable[[_Passed], _PassedFile], tuple[_Passed]]:
        return (_received, (reduction.DupFd(self.fd),))


def _received(passed: _Passed) -> _PassedFile:
    """The worker's own descriptor of what the pool passed it."""
    return _PassedFile(passed.detach())


def _start_worker(lock: _PassedFile, workers: int) -> None:
    """Sets up a worker process of a run as it starts, the `initializer` of
    the run's pool: what a worker holds for the run's whole length rather
    than for one variant. A worker is spawned, so it inherits nothing of
    its run's process but its environment, which holds BLAS and OpenMP to
    one thread (main.py's `threads.run`), and what it is given: no module's
    state, and no open file but `lock`, its descriptor of the run's file of
    workers, which the pool's process locked shared and passed it
    (`_check_in_pool`, `_PassedFile`), and which it keeps open as long as
    it lives. A lock of a file is the open file's, so
    it holds from before the worker starts until the last process that has
    the file open ends, the run's or a worker: a second run into the output
    is refused while a stopped run's worker may still write into it
    (`_shared_sessions`), even one that its run's process queued a variant
    for and died before it started. And it runs `workers` simulations at
    once, as LEDARE_WORKERS says to ledare/parallel.py."""
    _held.append(lock.fd)
    os.environ["LEDARE_WORKERS"] = str(workers)


# A worker process's descriptor of its run's file of workers, locked
# (`_start_worker`), open as long as the worker lives.
_held: list[int] = []


def _check_serialized(
    block: Block, sweep: bytes, variant: bytes, directory: Path, task: _Task
) -> bytes:
    """`check_variant` with serialized messages, for worker processes,
    sharing its sessions' results and on the PDK as `task` says. What the
    variant's checks print, including the tools' and libraries' output, goes
    to `log.txt` in its directory."""
    directory.mkdir(parents=True, exist_ok=True)
    sys.stdout.flush()
    sys.stderr.flush()
    saved = [os.dup(1), os.dup(2)]
    with (directory / "log.txt").open("w") as log:
        os.dup2(log.fileno(), 1)
        os.dup2(log.fileno(), 2)
        session_cache.share(task.sessions, task.rank, task.ranks)
        try:
            report = check_variant(
                block,
                sweep_pb2.Sweep.FromString(sweep),
                sweep_pb2.Variant.FromString(variant),
                directory,
                pdk_lib.Pdk(pdk_pb2.Pdk.FromString(task.pdk)),
            )
        finally:
            session_cache.share(None)
            sys.stdout.flush()
            sys.stderr.flush()
            os.dup2(saved[0], 1)
            os.dup2(saved[1], 2)
            for descriptor in saved:
                os.close(descriptor)
    return report.SerializeToString()


def _check_in_pool(
    block: Block,
    sweep: sweep_pb2.Sweep,
    variants: Sequence[sweep_pb2.Variant],
    output: Path,
    jobs: int,
    workers: int,
    finished: Callable[[str, sweep_pb2.VariantReport], None],
    sessions: Path,
    pdk: pdk_lib.Pdk,
) -> bool:
    """Checks `variants` on `pdk` in a pool of `jobs` worker processes, each
    simulating `workers` conditions at once, which share their sessions'
    results through `sessions` (session_cache.py), each variant the next of
    the `jobs` ranks, which the variants checked at once then have each
    their own, calling `finished` with each report. False if a worker
    process died, which loses the variants that hadn't finished. The
    workers are spawned, not forked, as a fork of a process that holds
    threads, as the pool's own, may deadlock the child: each is given what
    it needs as it starts (`_start_worker`), the run's file of workers that
    this locks shared before any starts among it, and with each variant
    (`_Task`)."""
    context = multiprocessing.get_context("spawn")
    descriptor = pdk.descriptor.SerializeToString()
    futures: dict[Future[bytes], str] = {}
    broken = False
    with ExitStack() as held:
        lock = held.enter_context((output / _WORKERS_LOCK).open("w"))
        fcntl.flock(lock, fcntl.LOCK_SH)
        pool = held.enter_context(
            ProcessPoolExecutor(
                max_workers=jobs,
                mp_context=context,
                initializer=_start_worker,
                initargs=(_PassedFile(lock.fileno()), workers),
            )
        )
        for index, variant in enumerate(variants):
            try:
                future = pool.submit(
                    _check_serialized,
                    block,
                    sweep.SerializeToString(),
                    variant.SerializeToString(),
                    output / variant.name,
                    _Task(sessions, index % jobs, jobs, descriptor),
                )
            except BrokenProcessPool:
                broken = True
                break
            futures[future] = variant.name
        for future in as_completed(futures):
            try:
                result = future.result()
            except BrokenProcessPool:
                broken = True
                continue
            finished(futures[future], sweep_pb2.VariantReport.FromString(result))
    return not broken


def run(
    block: Block, sweep: sweep_pb2.Sweep, output: Path, jobs: int, workers: int
) -> sweep_pb2.SweepReport:
    """Checks every variant of `sweep`, `jobs` at a time, each simulating
    `workers` conditions at a time, the variants sharing their sessions'
    results through a directory of `output` of the run's own
    (`_shared_sessions`), on the sweep's PDK as `pdk_lib.load` gives it in
    this process. Writes each variant's files to its directory in `output`,
    and the report so far to `report.txtpb` there whenever a variant
    finishes. Prints progress. Raises SweepError where another sweep is
    running into `output`."""
    if sweep.pdk not in block.parameters_files:
        raise SweepError(
            f"{block.label} has no parameters for {sweep.pdk!r}; it has "
            f"{', '.join(sorted(block.parameters_files))}"
        )
    # A sweep that checks a layout draws it in this process, which skips a
    # fixture's own edit of what its diagram drew: it would check another
    # layout, so it refuses at once, naming the targets that hold it.
    refusal = (
        references.refused(block.layout, block.label, sweep.pdk)
        if block.layout and not sweep.schematic_only
        else None
    )
    if refusal:
        raise SweepError(refusal)
    known = test_names(block)
    unknown = sorted(set(sweep.tests) - set(known))
    if unknown:
        raise SweepError(f"no test {', '.join(unknown)}; there are {', '.join(known)}")
    descriptor = sweep_pb2.VariantReport.DESCRIPTOR
    assert descriptor is not None
    fields = descriptor.fields_by_name
    for pooled in block.pool_checks:
        found = fields.get(pooled.check)
        if found is None or found.message_type is None:
            raise SweepError(
                f"the sweep runs {pooled.check}, a check that reads the "
                "electromigration check's pool, but its record has no field of "
                "that name: add one of the check's report to VariantReport in "
                "ledare/sweep/sweep.proto"
            )
        missing = [
            name
            for name in _POOL_REPORT_FIELDS
            if name not in found.message_type.fields_by_name
        ]
        if missing:
            raise SweepError(
                f"{pooled.check}'s field of the sweep's record is a "
                f"{found.message_type.full_name}, which has no "
                f"{', '.join(missing)}, which the sweep reads of every report "
                "of a check that reads the pool"
            )
        if not callable(
            getattr(importlib.import_module(pooled.program), "measure", None)
        ):
            raise SweepError(
                f"the sweep runs {pooled.check}, whose program, "
                f"{pooled.program}, has no function `measure` of what the "
                "check measures from (Given in "
                "ledare/signoff/pool.py), which the sweep calls "
                "as the program's command line does"
            )
    # What the sweep's file takes of Ledare's estimates, which every variant
    # takes: a wrong one is the sweep's error, not each variant's.
    swept_pdk = pdk_lib.load(sweep.pdk)
    taken(
        block,
        sweep,
        [*mismatch_estimates.load(swept_pdk), *stress_estimates.load(swept_pdk)],
    )
    # Every variant reads the same requirements: a broken file is the
    # sweep's error, not each variant's.
    requirements_lib.read(
        block_spec.spec_class(block.spec),
        block.requirements_files.get(sweep.pdk),
        f"{block.label} on {sweep.pdk}",
    )
    todo = variants(sweep, child_lib.generator(block.generator, None).parameters_type)
    output.mkdir(parents=True, exist_ok=True)
    with _shared_sessions(output) as sessions:
        return _run(block, sweep, todo, output, jobs, workers, sessions, swept_pdk)


# What the sweep reads and writes of the report of every check that reads the
# electromigration check's pool beside it: its cell and process, what kept it
# from measuring, and why it had nothing to measure (`_failed`, `_volts`).
_POOL_REPORT_FIELDS = ("cell", "pdk", "error", "unchecked")

# The prefix of a run's directory of shared sessions' results in its output,
# the file that a run locks in it, and the file that its worker processes
# lock, shared (`_start_worker`).
_SESSIONS = ".ledare_sessions-"
_LOCK = ".ledare_sweep.lock"
_WORKERS_LOCK = ".ledare_sweep_workers.lock"


@contextmanager
def _shared_sessions(output: Path) -> Iterator[Path]:
    """A directory of `output` for a run's shared sessions' results, its
    own, removed as it ends. The run locks `output` meanwhile, and its
    pools hold its file of workers locked shared, from before each starts a
    worker until the last of their workers ends (`_check_in_pool`,
    `_start_worker`): a second run into it is refused while either is
    held, and so the directories that runs before it left, which a
    stopped or killed sweep's could be, from another kernel, ngspice or
    models, are removed as it starts."""
    refused = SweepError(
        f"another sweep is running into {output}, or its worker processes "
        "are: give this one another --out"
    )
    with (output / _LOCK).open("w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise refused from None
        # No worker of a stopped run lives: while this run holds its lock,
        # no other run starts any.
        with (output / _WORKERS_LOCK).open("w") as workers:
            try:
                fcntl.flock(workers, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise refused from None
        for stale in output.glob(_SESSIONS + "*"):
            shutil.rmtree(stale, ignore_errors=True)
        sessions = Path(tempfile.mkdtemp(dir=output, prefix=_SESSIONS))
        try:
            yield sessions
        finally:
            shutil.rmtree(sessions, ignore_errors=True)


def _run(
    block: Block,
    sweep: sweep_pb2.Sweep,
    todo: Sequence[sweep_pb2.Variant],
    output: Path,
    jobs: int,
    workers: int,
    sessions: Path,
    pdk: pdk_lib.Pdk,
) -> sweep_pb2.SweepReport:
    """`run`'s checks of the variants `todo` on `pdk`, sharing
    `sessions`."""
    report = sweep_pb2.SweepReport(
        block=block.label,
        pdk=sweep.pdk,
        declined_estimates=sweep.declined_estimates,
        estimate_overrides=sweep.estimate_overrides,
    )
    reports: dict[str, sweep_pb2.VariantReport] = {}
    start = time.monotonic()

    def finished(name: str, variant_report: sweep_pb2.VariantReport) -> None:
        reports[name] = variant_report
        status = "error" if variant_report.error else "done"
        print(
            f"[{len(reports)}/{len(todo)}] {name}: {status} "
            f"({time.monotonic() - start:.0f} s)",
            flush=True,
        )
        del report.variants[:]
        report.variants.extend(reports[v.name] for v in todo if v.name in reports)
        (output / "report.txtpb").write_text(text_format.MessageToString(report))

    # If a worker process dies (usually killed for lack of memory), the pool
    # breaks and its unfinished variants are lost: check them again with half
    # as many at once, and finally each in a pool of its own, so that a
    # variant whose worker dies even then is the one reported.
    pending = list(todo)
    while pending:
        pools = [pending] if jobs > 1 else [[variant] for variant in pending]
        for batch in pools:
            if not _check_in_pool(
                block, sweep, batch, output, jobs, workers, finished, sessions, pdk
            ):
                if jobs == 1:
                    finished(
                        batch[0].name,
                        sweep_pb2.VariantReport(
                            name=batch[0].name,
                            error="its worker process died, probably for lack of "
                            "memory, even checked alone; simulate fewer conditions "
                            "at once (--workers)",
                        ),
                    )
        pending = [variant for variant in pending if variant.name not in reports]
        if pending:
            jobs = max(1, jobs // 2)
            print(
                f"A worker process died, probably for lack of memory; checking "
                f"the {len(pending)} unfinished variant(s) again, {jobs} at once",
                flush=True,
            )
    del report.variants[:]
    report.variants.extend(reports[variant.name] for variant in todo)
    (output / "report.txtpb").write_text(text_format.MessageToString(report))
    return report


def quantity(value: float, unit: str, of_quantity: bool = False) -> str:
    """`value` with its unit, to three significant digits. Of a quantity
    (`Measurement.quantity`, `of_quantity`), the prefix that the library
    chooses (`prefixes.quantity_text`), as "1.34ns" of 1.34e-9 s, "500uV"
    of 0.5 mV and "0.5dBm" of 0.5 dBm. A functional check's number, which
    has no unit, as recorded, "1"; every other figure that a sweep's
    reports hold is a quantity."""
    if of_quantity:
        return prefixes.quantity_text(value, unit, 3, space="")
    return prefixes.joined(f"{value:.3g}", unit, space="")


# The test of a spec report's error that says that the report failed to
# build, which a sweep of Bazel targets records (ledare/sweep/
# sweep_table.py's `record_failure`): no test's, so its every cell is the
# error.
UNBUILT = "(its build)"


def _unbuilt(report: spec_report_pb2.SpecReport) -> bool:
    """Whether `report` is a spec check's that failed to build (`UNBUILT`)."""
    return any(error.test == UNBUILT for error in report.errors)


def _cell(report: spec_report_pb2.SpecReport, test: str, label: str) -> str:
    """An expectation's worst value in a spec report, with "!" and the
    number of failing conditions if it fails; "error" where its test, or the
    report, failed to build (`UNBUILT`)."""
    for summary in report.expectations:
        if (summary.test, summary.label) == (test, label):
            worst = summary.worst
            text = quantity(worst.value, worst.unit, worst.quantity)
            return text if summary.passed else f"{text}!{summary.failures}"
    if any(error.test in (test, UNBUILT) for error in report.errors):
        return "error"
    return "-"


def _spec_status(variant: sweep_pb2.VariantReport) -> str:
    """Whether a variant's spec checks built, before layout and after it,
    as its measurements' cells show them: "error" of one that failed to
    build, else "-"."""
    status = "error" if _unbuilt(variant.schematic) else "-"
    if variant.HasField("extracted"):
        status += " / " + ("error" if _unbuilt(variant.extracted) else "-")
    return status


def _symmetry(report: reports_pb2.SymmetryReport) -> str:
    """Whether the mirror images of nets have the same parasitics, and the
    matched groups' members what their levels ask for: "ok", or how many
    parasitics differ ("2 off"), how many rules the groups fall short of,
    counted over all groups ("1 short", the block's known shortfalls too),
    and how many rules the block leaves unchecked ("1 unchecked", the drops
    without an operating point); "-" if nothing was compared: no symmetric
    or mirrored pairs, and no rule of a group compared two members (groups
    of instances aren't compared yet)."""
    # The rules that the check measured that fall short, and whether any
    # that it measured compared two members, as the tests' program counts
    # them (`counted`).
    measured = counted(READING, "symmetry", report)
    unchecked = sum(
        1
        for group in report.groups
        if not group.not_checked
        for rule in group.rules
        if rule.not_checked
    )
    if not report.symmetric and not unchecked and not measured.compared:
        return "-"
    short = len(measured.keys)
    parts = [f"{len(report.mismatches)} off"] if report.mismatches else []
    parts += [f"{short} short"] if short else []
    parts += [f"{unchecked} unchecked"] if unchecked else []
    return ", ".join(parts) or "ok"


def _matching(report: reports_pb2.MatchingReport) -> str:
    """How well the matched groups match: "ok", or how many rules they fall
    short of, over all groups, those of the blocks placed in the layout
    included; "-" if no group's rules are measured; "error" if the layout's
    fingers, strips or plates couldn't be recognised (`report.error` says
    why)."""
    if report.error:
        return "error"
    checked = [group for group in report.groups if not group.unchecked]
    if not checked:
        return "-"
    count = len(counted(READING, "matching", report).keys)
    return str(count) if count else "ok"


def _electromigration(report: reports_pb2.ElectromigrationReport) -> str:
    """How many of the layout's nets' layers have a wire or a cut over its
    electromigration limit, at any state or activity and condition, as
    `known_violations` would list them, "vdd: m3", the block's known
    shortfalls too: "ok" if none; "-" if nothing was measured (a spec
    without a DC state or an activity); "error" if the check couldn't
    measure (`report.error` says why: a PDK without limits, say)."""
    if report.error:
        return "error"
    if report.unchecked:
        return "-"
    count = len(shortfalls("electromigration", report, {}))
    return str(count) if count else "ok"


def _signoff(report: report_pb2.SignoffReport) -> str:
    """How many items the sign-off checks of the cell and the circuit find
    short, as the answers program counts them (`counted`), as the target's
    `known_violations` keys them, by hazard and item, "tap_distance: M3",
    once each wherever it falls short, the block's known shortfalls too:
    "ok" if none; "-" if no check ran, as the PDK answers each that the
    variant's checks measure as unchecked; "error" if a check couldn't
    measure (`report.errors` says why)."""
    if report.errors:
        return "error"
    count = len(counted(ANSWERS, "signoff", report).keys)
    if not count and not report.checked:
        return "-"
    return str(count) if count else "ok"


def _volts(
    variant: sweep_pb2.VariantReport, checks: Sequence[PoolCheck], figures: Figures
) -> str:
    """How many shortfalls the checks that read the electromigration check's
    pool beside it find, over all of `checks` that the variant ran, each as
    the target's `known_violations` keys them (`PoolCheck.count`), each held
    to the block's own figure for its class's transients where `figures`
    gives one, as its voltage test holds it, the block's known shortfalls
    too: of the voltages, a node and a cause, "fn:
    overshoot", or an item that no node puts over its figure; a resistor; a
    net: "ok" if none; "-" if none of them measured anything (a spec without
    a DC state or an activity, a PDK that answers each as unchecked); "error"
    if one couldn't measure (its report's `error` says why)."""
    count = 0
    measured = False
    for pooled in checks:
        if not variant.HasField(pooled.check):
            continue
        found = getattr(variant, pooled.check)
        if found.error:
            return "error"
        if found.unchecked:
            continue
        measured = True
        count += pooled.count(found, figures)
    if not measured:
        return "-"
    return str(count) if count else "ok"


def _undeclared(found: sweep_pb2.UndeclaredInstance) -> str:
    """An instance that no target declares, in the children test's words
    (`children.wording`): its path, what made it, and how it differs from
    the nearest child, or whose code it is."""
    return children_lib.wording(
        found.instance,
        found.more_instances,
        found.generator,
        found.differences,
        child=f"{found.child} ({found.target})" if found.child else "",
        owner="" if found.child else found.target,
    )


# The column of each check whose report a sweep of Bazel targets records as
# failed to build in `check_errors`, by its field of the variant's record, but
# the checks that read the electromigration check's pool, whose column is
# `volts`.
_CHECK_COLUMNS = {
    "layout": "size µm",
    "drc": "DRC",
    "lvs": "LVS",
    "symmetry": "sym",
    "matching": "match",
    "electromigration": "em",
    "signoff": "signoff",
}


def _check_column(field: str, pool_checks: Sequence[PoolCheck]) -> str:
    """The column of the check of `field` (`_CHECK_COLUMNS`), `volts` of one
    of `pool_checks`, else the field itself."""
    if field in _CHECK_COLUMNS:
        return _CHECK_COLUMNS[field]
    if any(pooled.check == field for pooled in pool_checks):
        return "volts"
    return field


def _shown(
    variant: sweep_pb2.VariantReport, field: str, shown: Callable[[], str]
) -> str:
    """A check's column: "error" where its report failed to build
    (`check_errors`), else what `shown` gives of its report, or "-" where
    the variant has none."""
    if field in variant.check_errors:
        return "error"
    if not variant.HasField(field):
        return "-"
    return shown()


def table(
    report: sweep_pb2.SweepReport,
    pool_checks: Sequence[PoolCheck],
    figures: Figures,
    layout: bool = True,
) -> str:
    """A table of the variants: layout size, DRC, LVS, symmetry, matching
    and electromigration, which a sweep of Bazel targets without layout
    (`layout`, `ledare_sweep`'s `layout = False`) has no column of, as its
    variants draw none; the sign-off checks of the cell and the circuit,
    the checks that read the electromigration check's pool beside it,
    `pool_checks`, together, how many cells that no target declares each
    places, if any does, or "error" if they couldn't be found, and each
    expectation's worst value in the schematic and post-layout; then the cap
    on the supplies that the spec's tests state, where it lowers any, as the
    qualification table says it, once; then the errors of the variants'
    spec tests, as a label recorded in two units, which no column shows;
    then the checks whose reports failed to build, which a column shows as
    "error" (`check_errors`, of a sweep of Bazel targets), and their words;
    then those cells' instances, and why they couldn't be found. A
    variant's size shows where its record has one, its layout's, whether or
    not its DRC report is there, so that a check that failed to build blanks
    no other column."""
    expectations: list[tuple[str, str]] = []
    for variant in report.variants:
        for spec_report in (variant.schematic, variant.extracted):
            for summary in spec_report.expectations:
                if (summary.test, summary.label) not in expectations:
                    expectations.append((summary.test, summary.label))
    listed = [
        f"  {variant.name}: {_undeclared(found)}"
        for variant in report.variants
        for found in variant.undeclared
    ] + [
        f"  {variant.name}: couldn't be found: "
        + variant.undeclared_error.splitlines()[-1]
        for variant in report.variants
        if variant.undeclared_error
    ]
    # The columns of a layout's checks, of a sweep that draws one.
    drawn = ["size µm", "DRC", "LVS", "sym", "match", "em"] if layout else []
    header = ["variant", *drawn, "signoff", "volts"]
    header += ["undeclared"] if listed else []
    # Where no variant's spec check built, which leaves no expectation's
    # column, a column of whether each built, so that the failure shows in
    # its row (a sweep of Bazel targets).
    statuses = not expectations and any(
        _unbuilt(variant.schematic) or _unbuilt(variant.extracted)
        for variant in report.variants
    )
    header += ["spec"] if statuses else []
    header += [label for _, label in expectations]
    rows = [header]
    for variant in report.variants:
        if variant.error:
            rows.append([variant.name, "error: " + variant.error.splitlines()[-1]])
            continue
        sized = variant.width_um or variant.height_um
        lvs = variant.lvs
        checks = [
            "error"
            if "layout" in variant.check_errors
            else f"{variant.width_um:.1f}x{variant.height_um:.1f}"
            if sized
            else "-",
            _shown(variant, "drc", lambda: str(variant.drc.violations)),
            _shown(
                variant,
                "lvs",
                lambda: "ok" if lvs.netlists_match and lvs.properties_match else "FAIL",
            ),
            _shown(variant, "symmetry", lambda: _symmetry(variant.symmetry)),
            _shown(variant, "matching", lambda: _matching(variant.matching)),
            _shown(
                variant,
                "electromigration",
                lambda: _electromigration(variant.electromigration),
            ),
        ]
        row = [
            variant.name,
            *(checks if layout else []),
            _shown(variant, "signoff", lambda: _signoff(variant.signoff)),
            "error"
            if any(pooled.check in variant.check_errors for pooled in pool_checks)
            else _volts(variant, pool_checks, figures),
        ]
        if listed:
            count = len(variant.undeclared)
            row.append(
                "error" if variant.undeclared_error else str(count) if count else "-"
            )
        if statuses:
            row.append(_spec_status(variant))
        for test, label in expectations:
            cell = _cell(variant.schematic, test, label)
            if variant.HasField("extracted"):
                cell += " / " + _cell(variant.extracted, test, label)
            row.append(cell)
        rows.append(row)
    # A variant's error, the last cell of a shorter row, runs on past the
    # columns rather than widen the size's.
    widths = [
        max(
            len(row[i])
            for row in rows
            if i < len(row) and (len(row) == len(header) or i < len(row) - 1)
        )
        for i in range(len(header))
    ]
    lines = [
        "  ".join(
            cell.ljust(widths[i]) if i < len(widths) else cell
            for i, cell in enumerate(row)
        ).rstrip()
        for row in rows
    ]
    legend = (
        "Worst value over the spec's conditions: "
        + ("schematic / post-layout" if layout else "schematic, as no layout is drawn")
        + "; of a statistic of Monte Carlo samples, its one-sided confidence bound, "
        "which its limit is checked against. '!n': fails at n conditions."
    )
    # The cap on the supplies, alike for every variant before and after
    # layout, as they run one spec on one PDK.
    capped = dict.fromkeys(
        found
        for variant in report.variants
        for spec_report in (variant.schematic, variant.extracted)
        if (found := describe_supply_cap(spec_report)) is not None
    )
    # The mismatches of Ledare's choosing that the variants' Monte Carlo
    # tests rest on, and the estimates of a finger's stress that their
    # extracted fingers take, as their records name them, a sentence each,
    # once, with whose call each decline or override is, the block's or the
    # sweep's file's.
    swept = [*report.declined_estimates, *report.estimate_overrides]
    chosen = dict.fromkeys(
        sentence
        for variant in report.variants
        for spec_report in (variant.schematic, variant.extracted)
        for sentence in describe_chosen(spec_report, swept=swept)
    ) | dict.fromkeys(
        sentence
        for variant in report.variants
        for sentence in describe_stressed(variant.extracted, swept=swept, counted=False)
    )
    estimated = estimated_columns(report)
    # The errors of the variants' spec tests, once each by variant, stage,
    # test and last line, as a column shows a label only where a summary
    # names it: a test that raised at some conditions, or a label recorded
    # in two units, which has no summary (`reports.unit_problems`).
    failed = list(
        dict.fromkeys(
            f"  {variant.name}, {when}: {error.test}: "
            + (error.message.splitlines() or [""])[-1]
            for variant in report.variants
            for when, spec_report in (
                ("schematic", variant.schematic),
                ("post-layout", variant.extracted),
            )
            for error in spec_report.errors
        )
    )
    errors = ["", "Spec errors:", *failed] if failed else []
    # The checks whose reports failed to build and that have no field of
    # their own for why, which their columns show as "error", once each, by
    # variant and column.
    unbuilt = [
        f"  {variant.name}, {_check_column(field, pool_checks)}: "
        + (variant.check_errors[field].splitlines() or [""])[-1]
        for variant in report.variants
        if not variant.error
        for field in sorted(variant.check_errors)
    ]
    errors += ["", "Check errors:", *unbuilt] if unbuilt else []
    instances = (
        [
            "",
            "Undeclared: cells that no target declares, which the block's children "
            "test would fail for. To adopt a variant that places one, make it a "
            "target first: a child's module at other parameters as a "
            "ledare_variant of the child, which the block names in children, and "
            "another block's module that is no child by naming its target in "
            'children (sweeps.md, "Children"):',
            *listed,
        ]
        if listed
        else []
    )
    return "\n".join(
        [
            *lines,
            "",
            legend,
            *(line for found in capped for line in ("", found)),
            *(line for found in chosen for line in ("", found)),
            *(line for found in estimated for line in ("", found)),
            *errors,
            *instances,
        ]
    )


# The columns that count shortfalls of checks that hold Ledare's estimates
# of a check's figure, by the field of a variant's record whose report
# names them (`estimated`).
_ESTIMATED_COLUMNS = (
    ("electromigration", "em"),
    ("matching", "match"),
    ("signoff", "signoff"),
    ("voltages", "volts"),
    ("hot_carriers", "volts"),
    ("diode_bias", "volts"),
)


def estimated_columns(report: sweep_pb2.SweepReport) -> list[str]:
    """What the variants' check columns rest on that the PDK doesn't
    publish, a sentence each, once: each of Ledare's estimates of a check's
    figure that a variant's check held an item to, as its report names it,
    with the columns that count against it, "The `signoff` column counts
    shortfalls against Ledare's rough estimate of the well bias (another
    PDK's rule: GF180MCU's LU.9 and LU.10), as SkyWater's latch-up rules are
    under NDA", so that a reader of a column knows what it rests on, as a
    sweep file can't decline or override one."""
    found: dict[str, tuple[estimated_figure_pb2.EstimatedFigure, list[str]]] = {}
    for variant in report.variants:
        for name, column in _ESTIMATED_COLUMNS:
            if not variant.HasField(name):
                continue
            for held in getattr(variant, name).estimated:
                if not held.held:
                    continue
                columns = found.setdefault(held.estimate, (held, []))[1]
                if column not in columns:
                    columns.append(column)
    return [
        f"The {' and '.join(f'`{c}`' for c in columns)} "
        f"column{'s count' if len(columns) > 1 else ' counts'} shortfalls against "
        f"{held.firmness} of the {held.phrase} ({held.basis}: {held.source}), as "
        f"{held.missing}."
        for held, columns in found.values()
    ]


# Memory, in GB, of a variant's worker process (with the layout libraries)
# and of each simulation it runs, with some margin: a StrongARM variant on
# SKY130 peaked at 1.8 GB, simulating 4 conditions at once.
_WORKER_GB = 0.5
_SIMULATION_GB = 0.5


def available_cpus() -> int:
    """The CPUs that this process may run on: its affinity where the OS
    reports it (Linux), as `taskset` or a container's CPU set narrows it,
    but not a CPU quota, or else the machine's."""
    if hasattr(os, "sched_getaffinity"):
        return len(os.sched_getaffinity(0))
    return os.cpu_count() or 1


def _available_gb() -> float | None:
    """The memory available, in GB, by psutil's estimate; None where the OS
    cannot report it."""
    try:
        return psutil.virtual_memory().available / 2**30
    except (OSError, psutil.Error, NotImplementedError):
        return None


def default_jobs(variants: int, workers: int) -> int:
    """How many variants to check at once, each simulating `workers`
    conditions at once: as many as the CPUs allow, if their simulations fit
    in three quarters of the available memory. If the OS cannot report
    available memory, check one variant at a time. Where the workers are
    the default, they are those that the jobs leave (`default_workers`),
    and this is given one."""
    available_gb = _available_gb()
    if available_gb is None:
        return 1
    per_job_gb = _WORKER_GB + workers * _SIMULATION_GB
    by_memory = int(0.75 * available_gb / per_job_gb)
    return max(1, min(variants, available_cpus() // workers, by_memory))


def default_workers(jobs: int) -> int:
    """How many conditions each of `jobs` variants checked at once
    simulates at once: the CPUs that the jobs leave, an equal share each,
    so that the run's simulations at once, `jobs` times as many, don't
    outnumber the CPUs, each one thread (main.py holds BLAS and OpenMP to
    one), if each job's share fits in three quarters of the available
    memory, at least one, which more jobs than CPUs outnumber. If the OS
    cannot report available memory, one. An estimate, of the affinity
    (`available_cpus`) and psutil's available memory, which in a container
    may be the host's: neither reads a container's CPU quota or memory
    limit, which a sweep there states by its flags (docs/sweeps.md)."""
    available_gb = _available_gb()
    if available_gb is None:
        return 1
    by_memory = int((0.75 * available_gb / jobs - _WORKER_GB) / _SIMULATION_GB)
    return max(1, min(available_cpus() // jobs, by_memory))


def jobs_and_workers(
    variants: int, jobs: int | None, workers: int | None
) -> tuple[int, int]:
    """How many of `variants` to check at once and how many conditions each
    simulates at once, where the command line gives `jobs` and `workers`,
    or None for either's default: the variants at once first, each as if
    with one worker where `workers` is the default (`default_jobs`), as a
    variant runs all its checks where its workers run only its simulations;
    then the workers of each, of the CPUs that they leave
    (`default_workers`)."""
    jobs = jobs or default_jobs(variants, workers or 1)
    return jobs, workers or default_workers(jobs)


def layout_of(reference: str, generator: Generator[Message]) -> Drawer:
    """The layout that `reference` names, a block's stick diagram or
    procedural layout, its files in the runfiles
    (ledare/layout/references.py), after checking that it lays
    out the block's schematic, `generator`, so that a spec measures the
    layout of the block that it checks."""
    layout = references.resolve(reference, _runfile)
    if layout.schematic is not generator:
        raise TypeError(
            f"{reference} lays out {layout.schematic.name}, not the block's "
            f"schematic, {generator.name}"
        )
    return layout


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _user_path(path: str) -> Path:
    """`path` relative to where `bazel run` was invoked."""
    base = os.environ.get("BUILD_WORKING_DIRECTORY", ".")
    return Path(base, path)


def parser() -> argparse.ArgumentParser:
    """The sweep's command line: a sweep's file, how it runs, and what
    ledare_block's file of arguments says of the block (`block_of`)."""
    parser = argparse.ArgumentParser(
        description="Checks variants of a block's parameters against its spec.",
    )
    parser.add_argument("sweep", help="a Sweep textproto (ledare/sweep/sweep.proto)")
    parser.add_argument(
        "--out",
        help="output directory (default: scratch/sweeps/<block>_<sweep file name> "
        "in the workspace)",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        help="variants checked at once (default: as many as the CPUs and the "
        "available memory allow, with --workers if given, else one worker each; "
        "a value given is kept, even past the CPUs)",
    )
    parser.add_argument(
        "--workers",
        type=int,
        help="simulations each variant runs at once (default: the CPUs that "
        "the variants at once leave, the CPUs of the sweep's affinity divided "
        "by --jobs, as available memory allows, at least one; on a shared "
        "machine, or in a container with a CPU quota or memory limit, pass "
        "both --jobs and --workers; a value given is kept, even past the CPUs)",
    )
    parser.add_argument(
        "--tests",
        action="append",
        default=[],
        help="the spec's tests to run, by method name, comma-separated, in "
        "place of the sweep file's `tests` (default: those, or all)",
    )
    # From the file of arguments that ledare_block writes from the block's
    # LedareBlockInfo, `@` and its path in the runfiles.
    parser.add_argument("--block", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--spec", required=True)
    parser.add_argument("--layout")
    parser.add_argument(
        "--parameters-file",
        action="append",
        default=[],
        dest="parameters_files",
        help="pdk=rlocation",
    )
    parser.add_argument(
        "--requirements-file",
        action="append",
        default=[],
        dest="requirements_files",
        help="pdk=rlocation",
    )
    parser.add_argument(
        "--child",
        action="append",
        default=[],
        dest="children",
        help="pdk=field|target|generator rlocation|rlocation",
    )
    parser.add_argument(
        "--other",
        action="append",
        default=[],
        dest="others",
        help="target|generator rlocation|module,...",
    )
    parser.add_argument(
        "--child-layout",
        action="append",
        default=[],
        dest="child_layouts",
        help="<path>|<the child's layout's reference, stick:... or script:...>",
    )
    parser.add_argument("--magic")
    parser.add_argument("--netgen")
    parser.add_argument("--klayout")
    parser.add_argument(
        "--pool-check",
        action="append",
        default=[],
        dest="pool_checks",
        help="check|program module|shortfalls module:function|cells",
    )
    # The block's extraction's files of what it takes of Ledare's
    # estimates, of each kind on each process (`TakenEstimates`).
    parser.add_argument(
        "--taken-estimates", action="append", default=[], help="pdk|rlocation"
    )
    # Of a spec of data, the module of the gradients that every spec
    # assumes.
    parser.add_argument("--process")
    # The block's own figures for its devices' transients.
    parser.add_argument(
        "--transient-figures",
        action="append",
        default=[],
        help="pdk|rlocation",
    )
    return parser


def block_of(args: argparse.Namespace) -> Block:
    """The block that `args`, of `parser`, describe, each file by its path
    in the runfiles."""
    children: dict[str, list[str]] = {}
    for entry in args.children:
        pdk, _, child = entry.partition("=")
        children.setdefault(pdk, []).append(child)
    files: dict[str, list[Path]] = {}
    for entry in args.taken_estimates:
        pdk, _, rlocation = entry.partition("|")
        files.setdefault(pdk, []).append(_runfile(rlocation))
    declined: dict[str, list[str]] = {}
    overrides: dict[str, dict[str, float]] = {}
    for pdk, paths in files.items():
        names, figures = taken_estimates.read(paths)
        if names:
            declined[pdk] = sorted(names)
        if figures:
            overrides[pdk] = figures

    return Block(
        label=args.block,
        # A generator file by its path in the runfiles, as the build gives
        # it, or "module:function" of one that Python makes, as is.
        generator=(
            str(_runfile(args.generator))
            if child_lib.is_file(args.generator)
            else args.generator
        ),
        spec=args.spec,
        layout=args.layout,
        parameters_files={
            pdk: _runfile(path)
            for pdk, _, path in (
                entry.partition("=") for entry in args.parameters_files
            )
        },
        requirements_files={
            pdk: _runfile(path)
            for pdk, _, path in (
                entry.partition("=") for entry in args.requirements_files
            )
        },
        magic=_runfile(args.magic) if args.magic else None,
        netgen=_runfile(args.netgen) if args.netgen else None,
        klayout=_runfile(args.klayout) if args.klayout else None,
        children={pdk: tuple(entries) for pdk, entries in children.items()},
        others=tuple(args.others),
        child_layouts=tuple(args.child_layouts),
        pool_checks=tuple(PoolCheck.parse(entry) for entry in args.pool_checks),
        declined_estimates=declined,
        estimate_overrides=overrides,
        transient_figures=listing_arguments.transient_figures(args.transient_figures),
        process=args.process,
    )


def main(argv: Sequence[str]) -> int:
    args = arguments.parse(parser(), argv)
    block = block_of(args)
    sweep_path = _user_path(args.sweep)
    sweep = with_tests(
        text_format.Parse(sweep_path.read_text(), sweep_pb2.Sweep()), args.tests
    )
    if args.out:
        output = _user_path(args.out)
    else:
        workspace = Path(os.environ.get("BUILD_WORKSPACE_DIRECTORY", "."))
        block_name = args.block.rpartition(":")[2]
        output = workspace / "scratch" / "sweeps" / f"{block_name}_{sweep_path.stem}"
    count = len(
        variants(sweep, child_lib.generator(block.generator, None).parameters_type)
    )
    jobs, workers = jobs_and_workers(count, args.jobs, args.workers)
    print(
        f"Checking {count} variant(s) of {block.label} on {sweep.pdk}, {jobs} at "
        f"once, each running {workers} simulations at once"
    )
    report = run(block, sweep, output, jobs, workers)
    print()
    print(table(report, block.pool_checks, block.transient_figures.get(sweep.pdk, {})))
    print(f"\nReport, parameters, layouts and netlists: {output}")
    return 1 if any(variant.error for variant in report.variants) else 0
