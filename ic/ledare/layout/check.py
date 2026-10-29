"""Checks a block's layout: the main module of DRC's and the symmetry
check's report actions, and of the latter's pool's planner.

    check drc-report --gds=<path> --pdk=gf180mcuD --magic=<path>
                     --klayout=<path> --report=<path> --files=<path>
    check symmetry-report --extracted=<path> --circuit=<path> --pdk=gf180mcuD
                          [--generator=module:function --spec=module:Class
                          --parameters-file=<path> [--requirements-file=<path>]]
                          [--simulation-manifest=<path> ...] --report=<path>
    check symmetry-plan ...

Each check of a layout is a build action that writes its report whether or
not the layout passes, and a test that reads it, whose program is another
(ic/ledare/layout/reading.py), so that no action holds the code that
judges a report. `drc-report` runs the decks that the PDK's descriptor
names, Magic's, KLayout's or both, and Magic's antenna check, with
`--klayout` //tools/klayout:strmrun, and writes KLayout's report of where
each violation is into `--files`; LVS's action is ic/ledare/layout/lvs.py.
`symmetry-report` compares the parasitics of the extracted netlist's nets
with those of their mirror images, by the schematic's symmetric and
mirrored pairs (`--circuit`, a binary Package; see mirror.py), and the
members of its matched groups by the parasitic rules of their levels, the
drops at the typical DC state that the block's spec declares, from its
pool of simulations (`symmetry-plan`; see operating_point.py and
calibration.py), or, given no pool, as tests and scratch code run it, that
it simulates itself, writing a binary SymmetryReport, without what the
block lists. The actions name their files by their paths, as Bazel's
actions do. The functions that measure (`drc_report`, `lvs_report`,
`symmetry_report`, `extract_verified`) are a sweep's too.
"""

from __future__ import annotations

import argparse
import importlib
import os
import shutil
import sys
import tempfile
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import (
    calibration,
    cell_pb2,
    eda,
    extracted,
    mirror,
    operating_point,
    verification_pb2,
)
from ic.ledare.layout import dummies as dummies_lib
from ic.ledare.parallel import map_conditions
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Generator
from ic.ledare.spec import preparation, preparation_pb2
from ic.ledare.spec.spec import Spec


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _drc_rules(
    rules: Mapping[tuple[str, str], int],
) -> list[verification_pb2.DrcRule]:
    """A deck's rules, each by its name in the deck's report and its
    description, by description."""
    return [
        verification_pb2.DrcRule(name=name, description=description, violations=n)
        for (name, description), n in sorted(
            rules.items(), key=lambda item: (item[0][1], item[0][0])
        )
    ]


def _rect(rect: tuple[int, int, int, int]) -> cell_pb2.Rect:
    x0, y0, x1, y1 = rect
    return cell_pb2.Rect(x0=x0, y0=y0, x1=x1, y1=y1)


def _antenna(violation: eda.Antenna) -> verification_pb2.AntennaViolation:
    return verification_pb2.AntennaViolation(
        cell=violation.cell,
        plane=violation.plane,
        ratio=violation.ratio,
        limit=violation.limit,
        figure=violation.figure,
        gate=_rect(violation.gate),
        antenna=_rect(violation.antenna),
    )


def drc_report(
    pdk: pdk_lib.Pdk, gds: Path, workdir: Path, magic: Path, klayout: Path
) -> verification_pb2.DrcReport:
    """Runs the DRC decks the PDK's descriptor names on the top cell of
    `gds`, in `workdir`, Magic's antenna check among them. `klayout` is
    //tools/klayout:strmrun."""
    decks, result = eda.pdk_drc(pdk, gds, workdir, magic, klayout)
    return verification_pb2.DrcReport(
        cell=result.cell,
        pdk=pdk.name,
        deck="; ".join(deck.describe() for deck in decks),
        violations=result.violations,
        rules=_drc_rules(result.named),
        decks=[
            verification_pb2.DrcDeck(
                kind=deck.kind,
                deck=deck.deck,
                options=deck.options,
                violations=deck.result.violations,
                rules=_drc_rules(deck.result.named),
                antennas=[_antenna(a) for a in deck.result.antennas],
            )
            for deck in decks
        ],
    )


def lvs_report(
    magic: Path, netgen: Path, pdk: pdk_lib.Pdk, gds: Path, spice: Path, workdir: Path
) -> verification_pb2.LvsReport:
    """Compares the top cell of `gds` with the subcircuit of the same name in
    `spice`, in `workdir`."""
    gds_sha256 = eda.gds_sha256(gds)
    cell, layout_netlist = eda.extract(magic, pdk, gds, workdir)
    result = eda.lvs(netgen, pdk, (layout_netlist, cell), (spice, cell), workdir)
    return verification_pb2.LvsReport(
        cell=cell,
        pdk=pdk.name,
        netlists_match=result.netlists_match,
        properties_match=result.properties_match,
        result=result.result,
        gds_sha256=gds_sha256,
    )


@dataclass(frozen=True)
class PostLayout:
    """A layout that passes LVS, extracted for post-layout simulation."""

    # The extracted netlist, as a block to simulate in place of the schematic.
    block: Block
    lvs: verification_pb2.LvsReport
    # The extracted netlist's file.
    netlist: Path


def extract_verified(
    magic: Path,
    netgen: Path,
    pdk: pdk_lib.Pdk,
    gds: Path,
    schematic: Block,
    workdir: Path,
    dummies: dummies_lib.ByModule | None = None,
) -> PostLayout:
    """Runs LVS of `gds` against `schematic` and extracts its parasitics,
    within the worker budget, in `workdir` (`schematic.spice`, `lvs/`, `pex/`), with
    the `dummies` that the layout's cells report (by module, as
    `dummies.by_module` gives them), which LVS compares as devices of their
    modules and the extraction's names check takes as dummies. Raises
    extracted.UnverifiedError, with the LVS report, if it doesn't pass
    LVS."""
    workdir.mkdir(parents=True, exist_ok=True)
    spice = workdir / "schematic.spice"
    spice.write_text(
        dummies_lib.netlist(schematic.package, dummies or {}, pdk.descriptor)
    )

    def run_lvs() -> verification_pb2.LvsReport:
        report = lvs_report(magic, netgen, pdk, gds, spice, workdir / "lvs")
        # Report an LVS failure before inspecting a PEX failure.
        extracted.require_lvs(report)
        return report

    def run_pex() -> Path:
        return eda.extract_parasitics(
            magic, pdk, gds, workdir / "pex", schematic.package, dummies
        )

    tasks: list[Callable[[], verification_pb2.LvsReport | Path]] = [run_lvs, run_pex]
    report, path = map_conditions(lambda task: task(), tasks)
    assert isinstance(report, verification_pb2.LvsReport)
    assert isinstance(path, Path)
    block = extracted.block(schematic, path.read_text(), report)
    return PostLayout(block=block, lvs=report, netlist=path)


def symmetry_report(
    pdk: pdk_lib.Pdk,
    spice: str,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    *,
    without: str,
) -> verification_pb2.SymmetryReport:
    """Compares the parasitics of the nets of the extracted netlist of
    `schematic`'s top module with those of their mirror images, and the
    members of its matched groups by the explicit electrical intents,
    the drops at `operating`, or, without it, not, for the reason
    `without` (see `mirror.compare_groups`): what the check's action
    measures, without what the block lists, which its test reads
    (ic/ledare/layout/reading.py)."""
    report = verification_pb2.SymmetryReport(
        cell=schematic.top, pdk=pdk.name, symmetric=mirror.symmetric(schematic)
    )
    cells = eda.extracted_cells(pdk)
    if report.symmetric:
        comparison = mirror.compare(spice, schematic, cells)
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
    for group in mirror.compare_groups(
        spice, schematic, cells, operating, without=without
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
            )
            if rule.worst is not None:
                measured.worst.CopyFrom(_member_comparison(rule.worst))
            measured.shortfalls.extend(
                _member_comparison(shortfall) for shortfall in rule.shortfalls
            )
    return report


def _member_comparison(
    comparison: mirror.MemberComparison,
) -> verification_pb2.MemberComparison:
    return verification_pb2.MemberComparison(
        net=comparison.net,
        member=comparison.member,
        value=comparison.value,
        other=comparison.other,
        other_value=comparison.other_value,
        limit=comparison.limit,
        unit=comparison.unit,
    )


# What the DRC decks write in their directory, which their errors name.
_DRC_LOGS = ("magic.log", "klayout.log", "antenna/magic.log")

# Of the decks' files, what DRC's action keeps: KLayout's report of where
# each violation is, which eda.klayout_drc makes the same wherever it ran.
# The logs aren't, and print where a deck fails; nor are the antenna
# check's, its extraction's .ext files, its script with the GDS's path and
# its log, in `antenna`.
_DRC_FILES = ("drc.lyrdb",)


def report_drc(args: argparse.Namespace) -> bool:
    """DRC's action: runs the decks that the PDK's descriptor names, and
    writes its report, binary, and into `--files` KLayout's report of where
    each violation is, where a KLayout deck ran, whether or not the layout
    passes; fails, with the decks' logs, where a deck does (a ToolError),
    so that nothing reads a report of decks that didn't run."""
    pdk = pdk_lib.load(args.pdk)
    with tempfile.TemporaryDirectory() as workdir:
        try:
            # Not resolved: the wrappers find the tools in their runfiles,
            # next to them.
            report = drc_report(
                pdk,
                Path(args.gds).resolve(),
                Path(workdir),
                Path(args.magic).absolute(),
                Path(args.klayout).absolute(),
            )
        except eda.ToolError:
            # The decks' files are in a temporary directory, which errors
            # refer to.
            for log in _DRC_LOGS:
                if (Path(workdir) / log).exists():
                    sys.stderr.write((Path(workdir) / log).read_text())
            raise
        files = Path(args.files)
        files.mkdir(parents=True, exist_ok=True)
        for name in _DRC_FILES:
            if (Path(workdir) / name).exists():
                shutil.copyfile(Path(workdir) / name, files / name)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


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


def measure_symmetry(args: argparse.Namespace) -> verification_pb2.SymmetryReport:
    """The symmetry check's report, as its action measures it: from the
    extracted netlist and the circuit, at the typical DC state that the
    pool's calibration simulated (or, given no pool, as tests and scratch
    code run it, that it simulates itself), without what the block lists,
    which its test reads. Raises ValueError for an extracted netlist that
    doesn't name its nets as the schematic does, which has no mirror images
    to find, as its planning does."""
    pdk = pdk_lib.load(args.pdk)
    spice = Path(args.extracted).read_text()
    problem = eda.naming_error(spice)
    if problem is not None:
        raise ValueError(
            f"The extracted netlist doesn't name its nets as the schematic does: {problem}"
        )
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    operating = None
    instance = (
        _spec(args, pdk, package, Path)
        if args.spec and mirror.needs_operating_point(package)
        else None
    )
    if args.simulation_manifest:
        catalog = calibration.catalog(pdk, package, spice, instance)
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
            operating = arguments[0].operating_point()
    elif instance is not None:
        operating = operating_point.measure(instance)
    return symmetry_report(
        pdk,
        spice,
        package,
        operating,
        without=operating_point.unchecked_drops(
            _spec_class(args) if args.spec else None
        ),
    )


def report_symmetry(args: argparse.Namespace) -> bool:
    """The symmetry check's action: writes its report, binary, whether or
    not the layout passes."""
    report = measure_symmetry(args)
    Path(args.report).write_bytes(report.SerializeToString(deterministic=True))
    return True


def plan_symmetry(args: argparse.Namespace) -> bool:
    """Materialize currents and calibration requests before measuring batches."""
    if os.environ.get("LEDARE_WORKERS", "1") != "1":
        raise ValueError("symmetry planning must use one CPU")
    pdk = pdk_lib.load(args.pdk)
    package = circuit_pb2.Package.FromString(Path(args.circuit).read_bytes())
    spice = Path(args.extracted).read_text()
    problem = eda.naming_error(spice)
    if problem is not None:
        raise ValueError(problem)
    instance = (
        _spec(args, pdk, package, Path)
        if args.spec and mirror.needs_operating_point(package)
        else None
    )
    if getattr(args, "simulation_plan_out", None):
        catalog = calibration.catalog(pdk, package, spice, instance)
        previous = (
            preparation_pb2.Preparation.FromString(
                Path(args.simulation_previous).read_bytes()
            )
            if args.simulation_previous
            else None
        )
        planned = preparation.plan_batch(
            catalog,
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
            raise ValueError("symmetry calibration exceeded its allocated stages")
        Path(args.simulation_plan_out).write_bytes(
            planned.SerializeToString(deterministic=True)
        )
    else:
        planned = calibration.plan(pdk, package, spice, instance)
        Path(args.out).write_bytes(planned.SerializeToString(deterministic=True))
    return True


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser()
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc-report")
    measuring = commands.add_parser("symmetry-report")
    planning = commands.add_parser("symmetry-plan")
    for flag in ("--gds", "--pdk", "--magic", "--klayout", "--report"):
        drc.add_argument(flag, required=True)
    # The directory into which it writes KLayout's report of where each
    # violation is.
    drc.add_argument("--files", required=True)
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
    measuring.add_argument("--simulation-manifest")
    measuring.add_argument("--report", required=True)
    planning.add_argument("--out")
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out")
    planning.add_argument("--simulation-requests-out")
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-batch-index", type=int, default=0)
    planning.add_argument("--simulation-batch-count", type=int, default=1)
    planning.add_argument("--simulation-stages", type=int, default=3)
    planning.add_argument("--simulation-final", action="store_true")
    args = arguments.parse(parser, argv)
    run = {
        "drc-report": report_drc,
        "symmetry-report": report_symmetry,
        "symmetry-plan": plan_symmetry,
    }
    return 0 if run[args.command](args) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
