# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""What the programs of the checks that read the electromigration check's
pool beside it share, the voltage check's, the resistor currents', the
high-voltage wells', the poly checks' and the hot carrier check's, each a
Rust program run as a process as a sweep and a test measure with it
(signoff/pool_program.py): what a check measures from, the objects
(`Given`): the block's target, the circuit that the layout action drew,
the cells that it drew, where the check reads them, and what it reads of
the block's spec and the pools, its readings (signoff/readings.py), which
the pool's readings action writes (signoff/pool_readings.py); the pool
(`Simulations`), which signoff/pool_simulations.py binds to its benches,
apart, so that a report's program carries none of them; the limits that a
check finds a use's temperature covered by (`planned_limits`); and the
descriptor's answers filled from Ledare's estimates (`filled_descriptor`).
It holds no check's code (decisions/verification.md, "A report is in a file
that only its readers load"). The electromigration check's program, which
plans the pool, isn't one of them (decisions/verification.md, "The checks
that read the electromigration check's pool, that check among them, share
one pair of rules, ...")."""

from __future__ import annotations

import argparse
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import circuit_pb2
from ledare.layout.cell import Cell
from ledare.pdk import check_estimates, descriptor_answers, estimate_part_pb2, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.limits import Limits, limited
from ledare.signoff.readings import Readings
from ledare.spec import preparation, preparation_pb2


@dataclass(frozen=True)
class Simulations:
    """The pool: the plan of the simulations of a block's DC states and
    activities at the conditions of its use, which the electromigration
    check plans, and their results, as a block's pool action wrote them or
    a sweep's variant simulated them."""

    planned: preparation_pb2.Preparation
    results: preparation.Results


@dataclass(frozen=True)
class Given:
    """What a check that reads the pool measures from, of a block on a
    process: its `target`, as errors name it; `pdk`, its electromigration
    limits filled from Ledare's estimates that the pool's planning reads, as
    the block takes them, by which the check finds the use's temperature
    covered, as the pool's planning does (`limits_of`); `package`, the circuit
    that the block's layout action drew; `cell`, the cells that it drew of
    `package`, given only to a check that reads them, None to the others;
    `readings`, what the check reads of the block's spec and the pool
    (signoff/readings.py), as the readings action wrote them or a sweep or
    a test builds them in process (signoff/pool_readings.py's `of_spec`);
    and
    `answers`, the PDK's answers file of the check's set of readers, the
    answers that it reads filled from Ledare's estimates, as its action
    reads them in place of filling them (ledare/pdk/answers.bzl), None for a
    check that reads none, or where a sweep or a test runs it, which then
    fills them in process.

    No field has a default, so that each that makes one, a sweep
    (ledare/sweep/sweep.py, `pool_reports`) and the tests, gives every
    field: ty refuses a call that leaves one out. A field that a check comes
    to read, such as the parent's children, then reaches it from each, with
    nothing else to guard it; pool_test.py holds that none has a default."""

    target: str
    pdk: pdk_lib.Pdk
    package: circuit_pb2.Package
    cell: Cell | None
    readings: Readings
    answers: Path | None

    def drawn(self) -> Cell:
        """The cells, for a check that reads them."""
        if self.cell is None:
            raise ValueError(
                f"the check of {self.target} reads the cells that its layout "
                "drew, which it wasn't given"
            )
        return self.cell


def planned_limits(args: argparse.Namespace, pdk: pdk_lib.Pdk) -> Limits:
    """`pdk`'s electromigration limits filled from Ledare's estimates that
    the pool's planning reads, as the block takes them, as the planning
    fills them: of the PDK's answers file of the pool's programs that the
    command names (`--pool-answers`, ledare/pdk/answers.bzl), which the
    block's own is where it takes one."""
    return limited(pdk, descriptor_answers.read(Path(args.pool_answers)))


def filled_descriptor(
    given: Given,
    listing: Mapping[str, tuple[tuple[str, ...], str, str, tuple[str, ...], str]],
) -> check_estimates.Filled[pdk_pb2.DescriptorSignoff]:
    """The descriptor's answers filled from Ledare's estimates of the
    figures that a check that loads no sign-off file reads: as the PDK's
    answers file of the check's set of readers keeps them (`given.answers`,
    ledare/pdk/descriptor_answers.py), as its action reads them, or, where
    a sweep or a test gives none, filled here from the estimates that the
    check's generated listing gives (`listing`), each from its library,
    read as the part that such a program reads (`EstimatePart`), as the
    answers action fills them (check_estimates.py)."""
    if given.answers is not None:
        return descriptor_answers.read(given.answers).filled
    estimated = check_estimates.load(given.pdk, listing, estimate_part_pb2.EstimatePart)
    return check_estimates.filled(given.pdk.descriptor.signoff, estimated)


def simulations_of(args: argparse.Namespace) -> Simulations | None:
    """The pool that the action names, its plan and its results; None where
    it names none."""
    if not args.simulation_manifest:
        return None
    planned = preparation_pb2.Preparation.FromString(
        Path(args.simulation_manifest).read_bytes()
    )
    results = preparation.Results(
        [Path(path) for path in args.simulation_results],
        [Path(path) for path in args.simulation_mismatch_results],
        planned.combined,
    )
    return Simulations(planned, results)
