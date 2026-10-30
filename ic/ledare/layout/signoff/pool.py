"""What the programs of the checks that read the electromigration check's
pool beside it share, the voltage check's, the resistor currents' and the
high-voltage wells' (their `*_main.py`): one command line (`main`), whose
`report` reads the circuit that the layout action drew and the block's
spec, built from its generator, parameters and requirements; the cells that
it drew, where the check reads them (`cells`); and what the check reads of
the pool (`reader`): the pool's benches bound to its results, which must be
its plan's, or, given no pool, as tests and scratch code run a check,
simulated in process, so that no check simulates anything of its own. It
holds no check's code, so that each program holds its own check's alone
(decisions/verification.md, "A report is in a file that only its readers
load"). The electromigration check's program, which plans the pool, isn't
one of them (decisions/verification.md, "The checks that read the
electromigration check's pool, that check among them, share one pair of
rules, ...")."""

from __future__ import annotations

import argparse
import importlib
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any, TypeVar

from google.protobuf.message import Message

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import Cell, from_library
from ic.ledare.layout.electromigration.simulation import catalog
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec

# What a check reads of the pool: its own readings of the DC states and the
# activities.
T = TypeVar("T")


def _add_arguments(parser: argparse.ArgumentParser, reads_cells: bool) -> None:
    """The arguments of a check's `report` command: the target, as errors
    name it; the cells that the layout action drew, where the check reads
    them (`reads_cells`), and the circuit; the block's spec, process,
    generator, parameters and requirements; the pool's manifest and
    results, without which the check simulates in process, as tests and
    scratch code run it; and where the report goes."""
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
    parser.add_argument("--report", required=True)


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _circuit(args: argparse.Namespace) -> circuit_pb2.Package:
    """The circuit that the block's layout action drew."""
    return circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())


def cells(args: argparse.Namespace, package: circuit_pb2.Package) -> Cell:
    """The cells that the block's layout action drew of `package`, its
    circuit."""
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    return from_library(library)


def _spec_of(
    args: argparse.Namespace, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
) -> Spec[Any, Any] | None:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements; None for a block without one."""
    if not args.spec:
        return None
    generator = _import(args.generator)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    spec_class = _import(args.spec)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    params = parameters.parse(
        Path(args.parameters_file).read_text(),
        generator.parameters_type,
        args.parameters_file,
    )
    schematic = generator(params, pdk)
    if schematic.package != package:
        raise ValueError(
            f"{args.generator} doesn't build the circuit that was laid out, "
            f"{package.top}, from {args.parameters_file}"
        )
    requirements = requirements_lib.read(
        spec_class,
        Path(args.requirements_file) if args.requirements_file else None,
        f"{args.spec} on {pdk.name}",
    )
    return spec_class(schematic, pdk, params, requirements=requirements)


def _bound(
    args: argparse.Namespace, spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> Sequence[object] | None:
    """The pool's benches of `spec`'s DC states and activities at
    `conditions`, bound to the pool's results, which must be its plan's;
    None where the action is given no pool."""
    if not args.simulation_manifest:
        return None
    found = catalog(spec, conditions)
    planned = preparation_pb2.Preparation.FromString(
        Path(args.simulation_manifest).read_bytes()
    )
    results = preparation.Results(
        [Path(path) for path in args.simulation_results],
        [Path(path) for path in args.simulation_mismatch_results],
        planned.combined,
    )
    found.validate(planned, complete=True)
    return found.bind(("bench", 0), planned, results)


def reader(
    args: argparse.Namespace,
    readings: Callable[[Spec[Any, Any], Sequence[object]], T],
    simulated: Callable[[Spec[Any, Any], Sequence[Condition]], T],
) -> Callable[[Spec[Any, Any], Sequence[Condition]], T]:
    """What a check reads of the pool at the conditions that it gives:
    `readings` of the pool's benches, bound to its results (`_bound`), or,
    where the action is given no pool, as tests and scratch code run it,
    `simulated` in process (electromigration/simulation.py's `prepared` and
    `simulated`, or `voltages` and `simulated_voltages`)."""

    def read(spec: Spec[Any, Any], conditions: Sequence[Condition]) -> T:
        benches = _bound(args, spec, conditions)
        if benches is None:
            return simulated(spec, conditions)
        return readings(spec, benches)

    return read


def main(
    argv: Sequence[str],
    description: str,
    measure: Callable[
        [argparse.Namespace, pdk_lib.Pdk, circuit_pb2.Package, Spec[Any, Any] | None],
        Message,
    ],
    reads_cells: bool = False,
) -> int:
    """A check's command line, whose `report` command is its action: it
    reads the circuit that the layout action drew and the block's spec, and
    writes the report that `measure` gives of them, binary, whether or not
    the block passes, without what the target lists, which its test reads;
    with `reads_cells`, it takes the cells that the layout action drew too,
    which `measure` reads (`cells`). The action names its files by their paths,
    as Bazel's actions do."""
    parser = argparse.ArgumentParser(description=description)
    commands = parser.add_subparsers(dest="command", required=True)
    _add_arguments(commands.add_parser("report"), reads_cells)
    args = arguments.parse(parser, argv)
    pdk = pdk_lib.load(args.pdk)
    package = _circuit(args)
    report = measure(args, pdk, package, _spec_of(args, pdk, package))
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return 0
