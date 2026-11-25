"""What the programs of the checks that read the electromigration check's
pool beside it share, the voltage check's, the resistor currents', the
high-voltage wells' and the poly checks' (their `*_main.py`): what a check
measures from, the objects (`Given`): the block's target, the circuit that
the layout action drew, the cells that it drew, where the check reads them,
the block's spec and the pool (`Simulations`); what the check reads of the
pool (`reader`), the pool's benches bound to its results, which must be its
plan's, or, given no pool, as tests and scratch code run a check, simulated
in process, so that no check simulates anything of its own; and one command
line (`main`), which loads those objects from the files that the action
names, the spec built from its generator, parameters and requirements
(ledare/block_spec.py), and
calls the check's function of them, its program's `measure`, which a sweep
calls too, with the objects that its variant has. It holds no check's code,
so that each program holds its own check's alone
(decisions/verification.md, "A report is in a file that only its readers
load"). The electromigration check's program, which plans the pool, isn't
one of them (decisions/verification.md, "The checks that read the
electromigration check's pool, that check among them, share one pair of
rules, ...")."""

from __future__ import annotations

import argparse
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf.message import Message

from ledare import arguments, block_spec
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.cell import Cell, from_library
from ledare.pdk import check_estimates, descriptor_answers, estimate_part_pb2, pdk_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.signoff.electromigration.simulation import (
    Limits,
    catalog,
    limited,
    uncovered,
)
from ledare.spec import preparation, preparation_pb2
from ledare.spec.conditions import Condition
from ledare.spec.spec import Spec

# What a check reads of the pool: its own readings of the DC states and the
# activities.
T = TypeVar("T")


@dataclass(frozen=True)
class Simulations:
    """The pool: the plan of the simulations of a block's DC states and
    activities at the conditions of its use, which the electromigration
    check plans, and their results, as a block's pool action wrote them or
    a sweep's variant simulated them."""

    planned: preparation_pb2.Preparation
    results: preparation.Results

    def bind(
        self, spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Sequence[object]:
        """The pool's benches of `spec`'s DC states and activities at
        `conditions`, bound to its results, which must be its plan's."""
        found = catalog(spec, conditions)
        found.validate(self.planned, complete=True)
        return found.bind(("bench", 0), self.planned, self.results)


@dataclass(frozen=True)
class Given:
    """What a check that reads the pool measures from, of a block on a
    process: its `target`, as errors name it; `pdk`, its electromigration
    limits filled from Ledare's estimates that the pool's planning reads, as
    the block takes them, by which the check finds the use's temperature
    covered, as the pool's planning does (`limits_of`); `package`, the circuit
    that the block's layout action drew; `cell`, the cells that it drew of
    `package`, given only to a check that reads them, None to the others;
    `spec`, the block's spec, with its schematic under test and its use's
    requirements, None for a block without one; `simulations`, the
    pool, None where there is none, so that the check simulates in process,
    as tests and scratch code run it, or finds why it can't measure; and
    `answers`, the PDK's answers file of the check's set of readers, the
    answers that it reads filled from Ledare's estimates, as its action
    reads them in place of filling them (ledare/pdk/answers.bzl), None for a
    check that reads none, or where a sweep or a test runs it, which then
    fills them in process.

    No field has a default, so that both that make one, `main` and a sweep
    (ledare/sweep/sweep.py, `pool_reports`), give every field: ty
    refuses a call that leaves one out. A field that a check comes to read,
    such as the parent's children, then reaches it from both, with nothing
    else to guard it; pool_test.py holds that none has a default."""

    target: str
    pdk: pdk_lib.Pdk
    package: circuit_pb2.Package
    cell: Cell | None
    spec: Spec[Any, Any] | None
    simulations: Simulations | None
    answers: Path | None

    def drawn(self) -> Cell:
        """The cells, for a check that reads them."""
        if self.cell is None:
            raise ValueError(
                f"the check of {self.target} reads the cells that its layout "
                "drew, which it wasn't given"
            )
        return self.cell


# A check's function of what it measures from: its report, whether or not
# the block passes, without what the target lists, which its test reads.
Measure = Callable[[Given], Message]


def reader(
    simulations: Simulations | None,
    readings: Callable[[Spec[Any, Any], Sequence[object]], T],
    simulated: Callable[[Spec[Any, Any], Sequence[Condition]], T],
) -> Callable[[Spec[Any, Any], Sequence[Condition]], T]:
    """What a check reads of the pool at the conditions that it gives:
    `readings` of the pool's benches, bound to its results
    (`Simulations.bind`), or, given no pool (`simulations` None), as tests
    and scratch code run it, `simulated` in process
    (signoff/electromigration/simulation.py's `prepared` and `simulated`,
    or
    `voltages` and `simulated_voltages`)."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> T:
        if simulations is None:
            return simulated(spec, conditions)
        return readings(spec, simulations.bind(spec, conditions))

    return read


def _add_arguments(
    parser: argparse.ArgumentParser, reads_cells: bool, reads_answers: bool
) -> None:
    """The arguments of a check's `report` command: the target, as errors
    name it; the cells that the layout action drew, where the check reads
    them (`reads_cells`), and the circuit; the block's spec, process,
    generator, parameters and requirements; the pool's manifest and
    results, without which the check simulates in process, as tests and
    scratch code run it; the PDK's answers file of the pool's programs,
    its electromigration limits filled from Ledare's estimates that the
    pool's planning reads, as the block takes them (`planned_limits`), and,
    of a check that reads one (`reads_answers`), its own set's
    (`Given.answers`), which the command then requires, as the program
    carries no estimate to fill them from; and where the report goes."""
    parser.add_argument("--block", required=True)
    if reads_cells:
        parser.add_argument("--cells", required=True)
    parser.add_argument("--circuit", required=True)
    parser.add_argument("--spec")
    parser.add_argument("--pdk", required=True)
    parser.add_argument("--generator", required=True)
    parser.add_argument("--parameters-file")
    parser.add_argument("--requirements-file")
    parser.add_argument("--simulation-manifest")
    parser.add_argument("--simulation-results", action="append", default=[])
    parser.add_argument("--simulation-mismatch-results", action="append", default=[])
    parser.add_argument("--pool-answers", required=True)
    if reads_answers:
        parser.add_argument("--answers", required=True)
    parser.add_argument("--report", required=True)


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


def _circuit(args: argparse.Namespace) -> circuit_pb2.Package:
    """The circuit that the block's layout action drew."""
    return circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())


def _cells(args: argparse.Namespace, package: circuit_pb2.Package) -> Cell:
    """The cells that the block's layout action drew of `package`, its
    circuit."""
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    return from_library(library)


def _simulations(args: argparse.Namespace) -> Simulations | None:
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


def main(
    argv: Sequence[str],
    description: str,
    measure: Measure,
    reads_cells: bool = False,
    reads_answers: bool = False,
) -> int:
    """A check's command line, whose `report` command is its action: it
    loads what the check measures from, the circuit that the layout action
    drew, the block's spec and the pool, and with `reads_cells` the cells
    that the layout action drew too, from the files that the action names
    by their paths, as Bazel's actions do, and the PDK's limits filled from
    Ledare's estimates that the pool's planning reads, each from its
    library, as the planning fills them, and writes the report that
    `measure`, its program's, gives of them, binary, its error naming the
    column above the PDK's hottest that the block declines where that
    leaves the use uncovered (`uncovered`). A check that reads answers of
    its own set (`reads_answers`) is given their file, which `measure`
    reads (`Given.answers`)."""
    parser = argparse.ArgumentParser(description=description)
    commands = parser.add_subparsers(dest="command", required=True)
    _add_arguments(commands.add_parser("report"), reads_cells, reads_answers)
    args = arguments.parse(parser, argv)
    pdk = pdk_lib.load(args.pdk)
    package = _circuit(args)
    spec = block_spec.from_arguments(args, pdk, package)
    covered = planned_limits(args, pdk)
    given = Given(
        target=args.block,
        pdk=covered.pdk,
        package=package,
        cell=_cells(args, package) if reads_cells else None,
        spec=spec,
        simulations=_simulations(args),
        answers=Path(args.answers) if reads_answers else None,
    )
    report = measure(given)
    error = getattr(report, "error", "")
    if error:
        setattr(report, "error", uncovered(error, covered))
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return 0
