"""The electromigration check's command line, the main module of a
block's `:<block>_<pdk>_electromigration` test and of its pool's planner
(ic/ledare/ledare.bzl):

    electromigration check --cells=<rlocation> --circuit=<rlocation>
        --pdk=gf180mcuD --block=<label> --generator=module:function
        [--spec=module:Class --parameters-file=<rlocation>
        --requirements-file=<rlocation>]
        [--no-electromigration-check=<why>]
        [--known=<net>|<layer>|<at_most>|<why> ...]
        [--child=<field>|<target>|<module:function>|<rlocation> ...]
        [--known-child=<field>|<net>|<layer>|<at_most>|<why> ...]
        [--simulation-manifest=<rlocation> --simulation-results=<rlocation> ...]
    electromigration plan --circuit=<path> ... --simulation-plan-out=<path> ...

`check` is the test, `:<block>_<pdk>_electromigration`, which reads the
cells and the circuit that the block's layout action drew, and its DC
states' and activities' currents from its pool of simulations, which
`plan` plans from the circuit alone; given no pool, it simulates them
itself. Its report, an ElectromigrationReport textproto, goes to Bazel's
undeclared outputs.
"""

from __future__ import annotations

import argparse
import importlib
import os
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from google.protobuf import text_format
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.electromigration.check import check
from ic.ledare.layout.electromigration.entering import At, Measured
from ic.ledare.layout.electromigration.report import (
    known_overcurrents,
    placed,
    summary,
)
from ic.ledare.layout.electromigration.simulation import (
    catalog,
    conditions_of,
    prepared,
    simulated,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _spec_class(reference: str) -> type[Spec[Any, Any]]:
    spec_class = _import(reference)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{reference} is not a Spec")
    return spec_class


def _spec(
    args: argparse.Namespace,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    resolve: Callable[[str], Path],
) -> Spec[Any, Any]:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements."""
    generator = _import(args.generator)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
    spec_class = _spec_class(args.spec)
    params = parameters.parse(
        resolve(args.parameters_file).read_text(),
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
        resolve(args.requirements_file) if args.requirements_file else None,
        f"{args.spec} on {pdk.name}",
    )
    return spec_class(schematic, pdk, params, requirements=requirements)


def run_check(args: argparse.Namespace) -> bool:
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(pdk)
    package = circuit_pb2.Package.FromString(_runfile(args.circuit).read_bytes())
    library = cell_pb2.Library.FromString(_runfile(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    cell = from_library(library)
    spec_class = _spec_class(args.spec) if args.spec else None
    spec = _spec(args, pdk, package, _runfile) if args.spec else None

    def simulate(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Measured]:
        if not args.simulation_manifest:
            return simulated(spec, conditions)
        found = catalog(spec, conditions)
        planned = preparation_pb2.Preparation.FromString(
            _runfile(args.simulation_manifest).read_bytes()
        )
        results = preparation.Results.from_runfiles(
            args.simulation_results,
            args.simulation_mismatch_results,
            planned.combined,
        )
        found.validate(planned, complete=True)
        return prepared(spec, found.bind(("bench", 0), planned, results))

    report, problems = check(
        cell,
        package,
        tech,
        spec,
        spec_class,
        args.block,
        args.no_electromigration_check,
        known_overcurrents(args.known),
        simulate,
        placed(args.child, args.known_child, _runfile),
    )
    path = _outputs() / "electromigration_report.textproto"
    path.write_text(text_format.MessageToString(report))
    print(summary(report))
    print(f"Report: {path}")
    if problems:
        print("\nThe electromigration check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def run_plan(args: argparse.Namespace) -> bool:
    """Plans the pool's simulations of the DC states and the activities, or
    none where the check simulates nothing (a block without either) or
    fails before simulating (a PDK without limits, a use without a
    lifetime), which the test reports. The currents depend on the circuit
    and the use, not on the drawn cells, which it doesn't read."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("electromigration planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spec = _spec(args, pdk, package, Path) if args.spec else None
    conditions: list[Condition] = []
    if spec is not None:
        try:
            conditions = conditions_of(spec, tech, args.block)
        except ValueError:
            # The test reports it: ElectromigrationError, RequirementError
            # or TechError.
            conditions = []
    found = catalog(spec, conditions)
    previous = (
        preparation_pb2.Preparation.FromString(
            Path(args.simulation_previous).read_bytes()
        )
        if args.simulation_previous
        else None
    )
    planned = preparation.plan_batch(
        found,
        previous,
        preparation.Results(
            [Path(path) for path in args.simulation_results],
            [Path(path) for path in args.simulation_mismatch_results],
            previous.combined if previous is not None else (),
        ),
        Path(args.simulation_requests_out),
        args.simulation_batch_index,
        args.simulation_batch_count,
        args.simulation_stages,
    )
    if args.simulation_final and (
        any(not item.complete for item in planned.invocations)
        or any(Path(args.simulation_requests_out).iterdir())
    ):
        raise ValueError(
            "the DC states' and the activities' currents exceeded their "
            "allocated stages"
        )
    Path(args.simulation_plan_out).write_bytes(
        planned.SerializeToString(deterministic=True)
    )
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Checks the current in a block's wires and cuts."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    checking = commands.add_parser("check")
    planning = commands.add_parser("plan")
    checking.add_argument("--cells", required=True)
    for command in (checking, planning):
        command.add_argument("--pdk", required=True)
        command.add_argument("--circuit", required=True)
        # The target, as errors name it.
        command.add_argument("--block", required=True)
        command.add_argument("--generator", required=True)
        command.add_argument("--spec")
        command.add_argument("--parameters-file")
        command.add_argument("--requirements-file")
        command.add_argument("--simulation-results", action="append", default=[])
        command.add_argument(
            "--simulation-mismatch-results", action="append", default=[]
        )
    checking.add_argument("--no-electromigration-check", default="")
    checking.add_argument(
        "--known", action="append", default=[], help="<net>|<layer>|<at_most>|<why>"
    )
    checking.add_argument(
        "--child",
        action="append",
        default=[],
        help="<field>|<target>|<module:function>|<parameters>",
    )
    checking.add_argument(
        "--known-child",
        action="append",
        default=[],
        help="<field>|<net>|<layer>|<at_most>|<why>",
    )
    checking.add_argument("--simulation-manifest")
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out", required=True)
    planning.add_argument("--simulation-requests-out", required=True)
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-batch-index", type=int, default=0)
    planning.add_argument("--simulation-batch-count", type=int, default=1)
    planning.add_argument("--simulation-stages", type=int, default=2)
    planning.add_argument("--simulation-final", action="store_true")
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    run = run_check if args.command == "check" else run_plan
    return 0 if run(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
