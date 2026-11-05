"""The electromigration check's command line, the main module of a
block's `:<block>_<pdk>_electromigration_report` action and of its pool's
planner (ic/ledare/ledare.bzl):

    electromigration report --cells=<path> --circuit=<path>
        --pdk=gf180mcuD --block=<label> --generator=module:function
        [--spec=module:Class --parameters-file=<path>
        --requirements-file=<path>]
        [--declined-estimate=<estimate> ...]
        [--estimate-override=<estimate>|<value> ...]
        [--child=<field>|<target>|<module:function>|<path> ...]
        [--simulation-manifest=<path> --simulation-results=<path> ...]
        --report=<path>
    electromigration plan --circuit=<path> ... --simulation-plan-out=<path> ...

`report` is the check's action, which reads the cells and the circuit that
the block's layout action drew, and its DC states' and activities'
currents from its pool of simulations, which `plan` plans from the circuit
alone (given no pool, as tests and scratch code run it, it simulates them
itself), and writes its ElectromigrationReport, binary, whether or not the
layout passes, without what the target lists. Both hold the PDK's limits
filled from Ledare's estimates (`limits_of`), each loaded by name, and both
take what the block takes of those that the pool's planning reads, a
column above the PDK's hottest, as they change which temperatures the
limits cover (`--declined-estimate`, `--estimate-override`), never their
reasons, which its test reads with the rest of what the block takes. Its
test,
`:<block>_<pdk>_electromigration`, is ic/ledare/layout/reading.py's
`electromigration`, with report.py's verdict, which this program doesn't
contain. The action and the planner name their files by their paths, as
Bazel's actions do.
"""

from __future__ import annotations

import argparse
import importlib
import os
import sys
from collections.abc import Callable, Mapping, Sequence
from pathlib import Path
from typing import Any

from ic.ledare import arguments, parameters
from ic.ledare import child as child_lib
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.layout.cell import from_library
from ic.ledare.layout.electromigration.at import At
from ic.ledare.layout.electromigration.check import measure_target
from ic.ledare.layout.electromigration.entering import Measured
from ic.ledare.layout.electromigration.simulation import (
    Limits,
    catalog,
    conditions_of,
    estimate_overrides,
    limits_of,
    prepared,
    simulated,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import check_estimates, estimate_part_pb2
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.electromigration_estimates_listing import ESTIMATES
from ic.ledare.pdk.pool_estimates_listing import ESTIMATES as PLANNED
from ic.ledare.schematic.schematic import Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec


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


def limits(args: argparse.Namespace, pdk: pdk_lib.Pdk, checked: bool) -> Limits:
    """`pdk`'s electromigration limits filled from Ledare's estimates of
    them, each from its library (`check_estimates.load`): those that the
    pool's planning reads (`PLANNED`), as the block takes them, and, where
    `checked`, the check's figures alone, as the action measures against
    every one of them, whatever the block takes, which its test reads."""
    estimated = check_estimates.load(pdk, ESTIMATES, estimate_part_pb2.EstimatePart)
    return limits_of(
        pdk,
        [estimate for estimate in estimated if estimate.name in PLANNED],
        [estimate for estimate in estimated if estimate.name not in PLANNED]
        if checked
        else [],
        args.declined_estimate,
        estimate_overrides(args.estimate_override),
    )


def run_report(args: argparse.Namespace) -> bool:
    """The check's action: measures the layout and writes its report."""
    pdk = pdk_lib.load(args.pdk)
    filled = limits(args, pdk, checked=True)
    tech = Tech(filled.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    library = cell_pb2.Library.FromString(Path(args.cells).read_bytes())
    if library.top != package.top:
        raise ValueError(
            f"{args.cells} has the cells of {library.top}, not of {package.top}"
        )
    cell = from_library(library)
    spec = _spec(args, pdk, package, Path) if args.spec else None

    def simulate(
        spec: Spec[Any, Any], conditions: Sequence[Condition]
    ) -> Mapping[At, Measured]:
        if not args.simulation_manifest:
            return simulated(spec, conditions)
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
        return prepared(spec, found.bind(("bench", 0), planned, results))

    report = measure_target(
        cell,
        package,
        tech,
        spec,
        args.block,
        simulate,
        [child_lib.parse(argument) for argument in args.child],
        filled,
    )
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def run_plan(args: argparse.Namespace) -> bool:
    """Plans the pool's simulations of the DC states and the activities, or
    none where the check simulates nothing (a block without either) or
    fails before simulating (a PDK without limits, a use without a
    lifetime), which the test reports. The currents depend on the circuit
    and the use, not on the drawn cells, which it doesn't read."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("electromigration planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    tech = Tech(limits(args, pdk, checked=False).pdk)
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
    measuring = commands.add_parser("report")
    planning = commands.add_parser("plan")
    measuring.add_argument("--cells", required=True)
    for command in (measuring, planning):
        # The target, as errors name it.
        command.add_argument("--block", required=True)
        command.add_argument("--circuit", required=True)
        command.add_argument("--spec")
        command.add_argument("--pdk", required=True)
        command.add_argument("--generator", required=True)
        command.add_argument("--parameters-file")
        command.add_argument("--requirements-file")
        command.add_argument("--simulation-results", action="append", default=[])
        command.add_argument(
            "--simulation-mismatch-results", action="append", default=[]
        )
        # What the block takes of Ledare's estimates that the pool's
        # planning reads, without why.
        command.add_argument("--declined-estimate", action="append", default=[])
        command.add_argument(
            "--estimate-override",
            action="append",
            default=[],
            help="<estimate>|<value>",
        )
    measuring.add_argument(
        "--child",
        action="append",
        default=[],
        help="<field>|<target>|<module:function>|<parameters>",
    )
    measuring.add_argument("--simulation-manifest")
    measuring.add_argument("--report", required=True)
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out", required=True)
    planning.add_argument("--simulation-requests-out", required=True)
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-batch-index", type=int, default=0)
    planning.add_argument("--simulation-batch-count", type=int, default=1)
    planning.add_argument("--simulation-stages", type=int, default=2)
    planning.add_argument("--simulation-final", action="store_true")
    args = arguments.parse(parser, argv)
    run = {"report": run_report, "plan": run_plan}[args.command]
    return 0 if run(args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
