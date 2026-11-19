"""The symmetry check of a block's layout: the main module of its report
action and of its pool's planner.

    check symmetry-report --extracted=<path> --circuit=<path> --pdk=gf180mcuD
                          [--generator=module:function --spec=module:Class
                          --parameters-file=<path> [--requirements-file=<path>]]
                          [--declined-estimate=<estimate> ...]
                          [--estimate-override=<estimate>|<value> ...]
                          [--simulation-manifest=<path> ...] --report=<path>
    check symmetry-plan ...

Each check of a layout is a build action that writes its report whether or
not the layout passes, and a test that reads it, whose program is another
(ledare/signoff/reading.py), so that no action holds the code that
judges a report. DRC's action is ledare/signoff/drc/drc_check.py and LVS's
ledare/signoff/lvs/lvs.py, programs of their own, without this one's code.
`symmetry-report` compares the parasitics of the extracted netlist's nets
with those of their mirror images, by the schematic's symmetric and
mirrored pairs (`--circuit`, a binary Package; see mirror.py), and the
members of its matched groups by the parasitic rules of their levels, the
drops at the typical DC state that the block's spec declares, from its
pool of simulations (`symmetry-plan`; see operating_point.py and
calibration.py), or, given no pool, as tests and scratch code run it, that
it simulates itself, writing a binary SymmetryReport, with what the spec
declares of that state, without what the block lists. A group of
resistors or capacitors is held to the spread of two of its units, whose
samples deal Ledare's estimates of a mismatch, which the program loads
where such a group needs them (ledare/pdk/mismatch_estimates.py),
but those that the block declines, by its own figures where it gives
them, as the spec checks' do. The actions name
their files by their paths, as Bazel's actions do. The function that
measures, `symmetry_report`, is a sweep's too.
"""

from __future__ import annotations

import argparse
import importlib
import os
import sys
from collections.abc import Callable, Sequence
from pathlib import Path

from python.runfiles import runfiles

from ledare import arguments, parameters
from ledare import requirements as requirements_lib
from ledare.circuit import circuit_pb2, external_spice
from ledare.layout import eda, extracted_marks
from ledare.pdk import estimate_part_pb2, mismatch_estimates
from ledare.pdk import estimates as estimates_lib
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Generator
from ledare.signoff.symmetry import (
    calibration,
    mirror,
    operating_point,
    symmetry_report_pb2,
)
from ledare.spec import preparation, preparation_pb2
from ledare.spec.spec import Spec, no_operating_point_reason, typical_state


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def symmetry_report(
    pdk: pdk_lib.Pdk,
    spice: str,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    spec_class: type[Spec] | None,
    units: Callable[[circuit_pb2.Device], mirror.PassiveUnit] | None = None,
) -> symmetry_report_pb2.SymmetryReport:
    """Compares the parasitics of the nets of the extracted netlist of
    `schematic`'s top module with those of their mirror images, and the
    members of its matched groups by the explicit electrical intents,
    the drops at `operating`, or, without it, not, for the reason that
    `spec_class`, the block's spec's class (None for a block without one),
    gives (`operating_point.unchecked_drops`; see `mirror.compare_groups`);
    and records what the spec says of the DC state at which the drops are
    taken, its typical state (`typical_state`) or why it declares none
    (`no_operating_point`), so that the test holds the target's opt-out of
    the drops by the report alone, needing none of the block's code: what
    the check's action measures, without what the block lists, which its
    test reads (ledare/signoff/reading.py)."""
    report = symmetry_report_pb2.SymmetryReport(
        cell=schematic.top, pdk=pdk.name, symmetric=mirror.symmetric(schematic)
    )
    if spec_class is not None:
        state = typical_state(spec_class)
        report.typical_state = f"the DC state {state.name}" if state else ""
        report.no_operating_point = no_operating_point_reason(spec_class) or ""
    cells = eda.extracted_cells(pdk)
    parsed = external_spice.parse(
        schematic.top, spice, external_spice.vocabulary(pdk.descriptor)
    )
    if report.symmetric:
        comparison = mirror.compare(parsed, schematic, cells)
        report.compared = comparison.compared
        report.unmirrored.extend(comparison.unmirrored)
        for mismatch in comparison.mismatches:
            report.mismatches.add(
                quantity=mismatch.quantity,
                mirror=mismatch.mirror,
                value=mismatch.value,
                mirror_value=mismatch.mirror_value,
                unit=mismatch.unit,
            )
        for compared in comparison.comparisons:
            report.comparisons.add(
                quantity=compared.quantity,
                mirror=compared.mirror,
                value=compared.value,
                mirror_value=compared.mirror_value,
                unit=compared.unit,
                limit=compared.limit,
            )
    without = operating_point.unchecked_drops(spec_class)
    for group in mirror.compare_groups(
        parsed, schematic, cells, operating, without=without, units=units
    ):
        entry = report.groups.add(
            group=group.group, level=group.level, not_checked=group.not_checked
        )
        for rule in group.rules:
            measured = entry.rules.add(
                rule=rule.rule,
                not_checked=rule.not_checked,
                compared=len(rule.comparisons),
                covered=rule.covered,
                finger_current=rule.finger_current,
                unit_sigma=rule.unit_sigma,
                unit_spread=rule.unit_spread,
                resting=rule.resting,
                passive=rule.passive,
            )
            if rule.worst is not None:
                measured.worst.CopyFrom(_member_comparison(rule.worst))
            measured.shortfalls.extend(
                _member_comparison(shortfall) for shortfall in rule.shortfalls
            )
    return report


def _member_comparison(
    comparison: mirror.MemberComparison,
) -> symmetry_report_pb2.MemberComparison:
    return symmetry_report_pb2.MemberComparison(
        net=comparison.net,
        member=comparison.member,
        value=comparison.value,
        other=comparison.other,
        other_value=comparison.other_value,
        limit=comparison.limit,
        unit=comparison.unit,
    )


def _import(reference: str) -> object:
    module_name, _, attribute = reference.partition(":")
    return getattr(importlib.import_module(module_name), attribute)


def _spec_class(args: argparse.Namespace) -> type[Spec]:
    """The block's spec's class, `--spec`."""
    spec_class = _import(args.spec)
    if not (isinstance(spec_class, type) and issubclass(spec_class, Spec)):
        raise TypeError(f"{args.spec} is not a Spec")
    return spec_class


def _spec(
    args: argparse.Namespace,
    pdk: pdk_lib.Pdk,
    package: circuit_pb2.Package,
    resolve: Callable[[str], Path] = _runfile,
) -> Spec:
    """The block's spec, with its schematic under test, built from its
    generator and parameters, which must give the circuit `package`, and
    with its use's requirements, from `--requirements-file` (without one,
    as `Spec` has them when given none)."""
    generator = _import(args.generator)
    spec_class = _spec_class(args)
    if not isinstance(generator, Generator):
        raise TypeError(f"{args.generator} is not a schematic generator")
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


def measure_symmetry(args: argparse.Namespace) -> symmetry_report_pb2.SymmetryReport:
    """The symmetry check's report, as its action measures it: from the
    extracted netlist and the circuit, at the typical DC state that the
    pool's calibration simulated (or, given no pool, as tests and scratch
    code run it, that it simulates itself), with what the spec declares of
    that state, without what the block lists, which its test reads. Raises ValueError for an extracted netlist that
    doesn't name its nets as the schematic does, which has no mirror images
    to find, as its planning does."""
    pdk = pdk_lib.load(args.pdk)
    spice = Path(args.extracted).read_text()
    problem = extracted_marks.naming_error(spice)
    if problem is not None:
        raise ValueError(
            f"The extracted netlist doesn't name its nets as the schematic does: {problem}"
        )
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    operating = None
    units = None
    instance = (
        _spec(args, pdk, package, Path)
        if args.spec and mirror.needs_operating_point(package)
        else None
    )
    estimated, declined, overrides = _estimates(args, pdk, package)
    if args.simulation_manifest:
        catalog = calibration.catalog(
            pdk,
            package,
            spice,
            instance,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
        planned = preparation_pb2.Preparation.FromString(
            Path(args.simulation_manifest).read_bytes()
        )
        results = preparation.Results(
            [Path(path) for path in args.simulation_results],
            [Path(path) for path in args.simulation_mismatch_results],
            planned.combined,
        )
        catalog.validate(planned, complete=True)
        arguments = catalog.bind(("bench", 0), planned, results)
        if arguments:
            assert isinstance(arguments[0], calibration._CalibrationBench)
            calibrated = calibration.collected(
                arguments[0].calibrated(), pdk, package, spice
            )
            operating, units = calibrated.operating, calibrated.units
    else:
        if instance is not None:
            operating = operating_point.measure(instance)
        if mirror.needs_units(package):
            units = operating_point.passive_units(pdk, estimated, declined, overrides)
    return symmetry_report(
        pdk,
        spice,
        package,
        operating,
        spec_class=_spec_class(args) if args.spec else None,
        units=units,
    )


def _estimates(
    args: argparse.Namespace, pdk: pdk_lib.Pdk, package: circuit_pb2.Package
) -> tuple[list[estimate_part_pb2.EstimatePart], frozenset[str], dict[str, float]]:
    """Ledare's estimates of a mismatch that the units of a group of
    resistors or capacitors deal, loaded where `package` has such a group,
    and what the block takes of them: those that it declines
    (`--declined-estimate`) and its own figures (`--estimate-override`)."""
    declined = frozenset(args.declined_estimate)
    overrides: dict[str, float] = {}
    for argument in args.estimate_override:
        name, separator, value = argument.partition("|")
        if not separator or name in overrides:
            raise ValueError(
                f"--estimate-override={argument} isn't <estimate>|<value>, once"
            )
        overrides[name] = float(value)
    if not mirror.needs_units(package):
        return [], declined, overrides
    estimated = mismatch_estimates.load(pdk)
    estimates_lib.taken(estimated, declined, overrides)
    return estimated, declined, overrides


def report_symmetry(args: argparse.Namespace) -> bool:
    """The symmetry check's action: writes its report, binary, whether or
    not the layout passes."""
    report = measure_symmetry(args)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def plan_symmetry(args: argparse.Namespace) -> bool:
    """Materialize currents and calibration requests before measuring them."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("symmetry planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spice = Path(args.extracted).read_text()
    problem = extracted_marks.naming_error(spice)
    if problem is not None:
        raise ValueError(problem)
    instance = (
        _spec(args, pdk, package, Path)
        if args.spec and mirror.needs_operating_point(package)
        else None
    )
    estimated, declined, overrides = _estimates(args, pdk, package)
    if getattr(args, "simulation_plan_out", None):
        catalog = calibration.catalog(
            pdk,
            package,
            spice,
            instance,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
        previous = (
            preparation_pb2.Preparation.FromString(
                Path(args.simulation_previous).read_bytes()
            )
            if args.simulation_previous
            else None
        )
        planned = preparation.plan_stage(
            catalog,
            previous,
            preparation.Results(
                [Path(path) for path in args.simulation_results],
                [Path(path) for path in args.simulation_mismatch_results],
                previous.combined if previous is not None else (),
            ),
            Path(args.simulation_requests_out),
            args.simulation_stages,
        )
        if args.simulation_final and (
            any(not item.complete for item in planned.invocations)
            or any(Path(args.simulation_requests_out).iterdir())
        ):
            raise ValueError("symmetry calibration exceeded its allocated stages")
        Path(args.simulation_plan_out).write_bytes(
            planned.SerializeToString(deterministic=True)
        )
    else:
        planned = calibration.plan(
            pdk,
            package,
            spice,
            instance,
            estimated=estimated,
            declined=declined,
            overrides=overrides,
        )
        Path(args.out).write_bytes(planned.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    measuring = commands.add_parser("symmetry-report")
    planning = commands.add_parser("symmetry-plan")
    for command in (measuring, planning):
        command.add_argument("--pdk", required=True)
        command.add_argument("--extracted", required=True)
        command.add_argument("--circuit", required=True)
        # The block's generator, spec, parameters and requirements, for the
        # typical DC state that its spec declares.
        command.add_argument("--generator")
        command.add_argument("--spec")
        command.add_argument("--parameters-file")
        command.add_argument("--requirements-file")
        command.add_argument("--simulation-results", action="append", default=[])
        command.add_argument(
            "--simulation-mismatch-results", action="append", default=[]
        )
        # What the block takes of Ledare's estimates of a mismatch, which
        # the units of its groups of resistors and capacitors deal.
        command.add_argument("--declined-estimate", action="append", default=[])
        command.add_argument("--estimate-override", action="append", default=[])
    measuring.add_argument("--simulation-manifest")
    measuring.add_argument("--report", required=True)
    planning.add_argument("--out")
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out")
    planning.add_argument("--simulation-requests-out")
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-stages", type=int, default=3)
    planning.add_argument("--simulation-final", action="store_true")
    args = arguments.parse(parser, argv)
    run = {
        "symmetry-report": report_symmetry,
        "symmetry-plan": plan_symmetry,
    }
    return 0 if run[args.command](args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
