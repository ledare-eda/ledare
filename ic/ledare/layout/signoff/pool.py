"""What the programs of the checks that read the electromigration check's
pool share, the resistor currents' and the high-voltage wells' (their
`*_main.py`): their command line's arguments, the block's spec built from
them, and the pool's benches bound to its results (`bound`), which each
reads as its check does, so that no check simulates anything of its own.
It holds no check's code, so that each program holds its own check's alone
(decisions/verification.md, "A report is in a file that only its readers
load"). The voltage check's program, voltages_main.py, has its own copies
of these, which it predates."""

from __future__ import annotations

import argparse
import importlib
from collections.abc import Sequence
from pathlib import Path
from typing import Any

from ic.ledare import parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.electromigration.simulation import catalog
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def add_arguments(parser: argparse.ArgumentParser) -> None:
    """The arguments of a check's `report` command: the target, as errors
    name it; the circuit that the layout action drew; the block's spec,
    process, generator, parameters and requirements; the pool's manifest
    and results, without which the check simulates in process, as tests and
    scratch code run it; and where the report goes."""
    parser.add_argument("--block", required=True)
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


def circuit(args: argparse.Namespace) -> circuit_pb2.Package:
    """The circuit that the block's layout action drew."""
    return circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())


def spec_of(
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


def bound(
    args: argparse.Namespace, spec: Spec[Any, Any], conditions: Sequence[Condition]
) -> Sequence[object] | None:
    """The pool's benches of `spec`'s DC states and activities at
    `conditions`, bound to the pool's results, which must be its plan's;
    None where the action is given no pool, so that the check simulates
    them in process."""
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


def write(args: argparse.Namespace, report: Any) -> None:
    """Writes `report`, a report message, binary, where the action said."""
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
