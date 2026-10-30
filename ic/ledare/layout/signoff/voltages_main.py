"""The voltage check's command line, the main module of a block's
`:<block>_<pdk>_voltages_report` action (ic/ledare/ledare.bzl):

    voltages report --circuit=<path> --pdk=gf180mcuD --block=<label>
        --generator=module:function [--spec=module:Class
        --parameters-file=<path> --requirements-file=<path>]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>

`report` reads the circuit that the block's layout action drew, and its DC
states' terminals' voltages from the electromigration check's pool,
`:<block>_<pdk>_electromigration_simulations`, which it plans none of, so
that the check simulates nothing of its own (given no pool, as tests and
scratch code run it, it simulates them itself), and writes its
VoltagesReport, binary, whether or not the block passes, without what the
target lists. Its test, `:<block>_<pdk>_voltages`, is
ic/ledare/layout/reading.py's `voltages`, with voltages_reading.py's
verdict, which this program doesn't contain. The action names its files by
their paths, as Bazel's actions do.
"""

from __future__ import annotations

import argparse
import importlib
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.electromigration.simulation import (
    Voltages,
    catalog,
    simulated_voltages,
    voltages,
)
from ic.ledare.layout.signoff.voltages import measure_target
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _spec(
    args: argparse.Namespace, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
) -> Spec[Any, Any]:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements."""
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


def run_report(args: argparse.Namespace) -> bool:
    """The check's action: measures the block's voltages and writes its
    report."""
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = _spec(args, pdk, package) if args.spec else None

    def read(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Voltages]:
        if not args.simulation_manifest:
            return simulated_voltages(spec, conditions)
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
        return voltages(spec, found.bind(("bench", 0), planned, results))

    report = measure_target(package.top, pdk, spec, args.block, read)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks the voltages across a block's devices' terminals."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("report")
    # The target, as errors name it.
    measuring.add_argument("--block", required=True)
    measuring.add_argument("--circuit", required=True)
    measuring.add_argument("--spec")
    measuring.add_argument("--pdk", required=True)
    measuring.add_argument("--generator", required=True)
    measuring.add_argument("--parameters-file")
    measuring.add_argument("--requirements-file")
    measuring.add_argument("--simulation-manifest")
    measuring.add_argument("--simulation-results", action="append", default=[])
    measuring.add_argument("--simulation-mismatch-results", action="append", default=[])
    measuring.add_argument("--report", required=True)
    args = arguments.parse(parser, argv)
    return 0 if run_report(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
