"""Checks a block's layout: the main module of `ledare_block` layout tests.

    check drc --gds=<rlocation> --pdk=gf180mcuD --magic=<rlocation>
              --klayout=<rlocation>
    check lvs --report=<rlocation> --netgen_report=<rlocation>
    check symmetry --extracted=<rlocation> --circuit=<rlocation>
                   --pdk=gf180mcuD [--generator=module:function
                   --spec=module:Class --parameters-file=<rlocation>
                   [--requirements-file=<rlocation>]]
                   [--known=<group>|<rule>|<why> ...]

`drc` runs the DRC decks the PDK's descriptor names: Magic's, KLayout's or
both (`--klayout` is //tools/klayout:strmrun). `lvs` reads the report of LVS, which
runs as a build action (ic/ledare/layout/lvs.py), so that the post-layout spec
test can read the same report. `symmetry` compares the parasitics of the
extracted netlist's nets with those of their mirror images, by the
schematic's symmetric and mirrored pairs (`--circuit`, a binary Package; see
mirror.py), and the members of its matched groups by the parasitic rules of
their levels, the drops at the typical DC state that the block's spec
declares (see operating_point.py). It passes if no parasitic differs
from its mirror image's and the groups fall short of, or leave unchecked
(the drops without an operating point), exactly the parasitic rules that
`--known` lists, each as the group, its members joined by "/" in any
order, the rule and why (`known_mismatches` in `ledare_block`); it
leaves the other rules to the matching test.
Each writes its report (a DrcReport, LvsReport or SymmetryReport textproto) to
Bazel's undeclared outputs, with Magic's DRC files or netgen's LVS report,
and fails if the layout doesn't pass.

An argument `@<rlocation>` is a file of arguments, one a line, named by its
path in the runfiles: the DRC and LVS tests get all of theirs so, the
command's name first, from the file that a rule of ic/ledare/ledare.bzl
writes from the layout's LedareLayoutInfo or its LVS's LedareLvsInfo.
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

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, parameters
from ic.ledare import requirements as requirements_lib
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import (
    calibration,
    calibration_pb2,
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


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


def _write(report: Message, path: Path) -> None:
    path.write_text(text_format.MessageToString(report))
    print(f"Report: {path}")


def drc_report(
    pdk: pdk_lib.Pdk, gds: Path, workdir: Path, magic: Path, klayout: Path
) -> verification_pb2.DrcReport:
    """Runs the DRC decks the PDK's descriptor names on the top cell of
    `gds`, in `workdir`. `klayout` is //tools/klayout:strmrun."""
    deck, result = eda.pdk_drc(pdk, gds, workdir, magic, klayout)
    return verification_pb2.DrcReport(
        cell=result.cell,
        pdk=pdk.name,
        deck=deck,
        violations=result.violations,
        rules=[
            verification_pb2.DrcRule(description=rule, violations=count)
            for rule, count in sorted(result.rules.items())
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


# Shortfalls of matched groups that a block knows of, from `known_mismatches`
# in `ledare_block`: why, by group (its members joined by "/", in any order)
# and rule.
KnownMismatches = Mapping[tuple[str, str], str]


def group_name(name: str) -> str:
    """The name of the group that `name` names, its members joined by "/"
    in any order (see `mirror.group_name`), after the path of its instance
    and ":" for a group of a placed block: "X1:M2/M1" is "X1:M1/M2"."""
    path, colon, members = name.rpartition(":")
    return path + colon + mirror.group_name(members.split("/"))


def known_mismatches(entries: Sequence[str]) -> dict[tuple[str, str], str]:
    """`--known` arguments, "<group>|<rule>|<why>", by group and rule: of
    the parasitic rules, those that the symmetry test checks."""
    known: dict[tuple[str, str], str] = {}
    for entry in entries:
        group, rule, why = entry.split("|", 2)
        if rule in mirror.RULES:
            known[(group_name(group), rule)] = why
    return known


def symmetry_report(
    pdk: pdk_lib.Pdk,
    spice: str,
    schematic: circuit_pb2.Package,
    operating: mirror.OperatingPoint | None = None,
    known: KnownMismatches | None = None,
    *,
    without: str,
) -> verification_pb2.SymmetryReport:
    """Compares the parasitics of the nets of the extracted netlist of
    `schematic`'s top module with those of their mirror images, and the
    members of its matched groups by the explicit electrical intents,
    the drops at `operating`, or, without it, not, for the reason
    `without` (see `mirror.compare_groups`). `known` marks the rules that
    the groups are known to fall short of."""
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
    why = {
        (group_name(group), rule): text for (group, rule), text in (known or {}).items()
    }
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
                known=why.get((group.group, rule.rule), ""),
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


def known_mismatch_problems(
    report: verification_pb2.SymmetryReport, known: KnownMismatches
) -> list[str]:
    """What fails the comparison of `report`'s matched groups, by the
    shortfalls that `known` lists: a rule that a group falls short of, or
    that the block leaves unchecked (the drops, if it has no spec or its
    spec refuses DC states, or its members are off at the typical one),
    and that `known` doesn't list; and one that it lists that the group
    meets, or that the group's level doesn't ask for, or of a group that
    isn't compared, or that the block doesn't have."""
    listed = {(group_name(group), rule) for group, rule in known}
    groups = {group.group: group for group in report.groups}
    problems: list[str] = []
    for group, rule in sorted(listed):
        found = groups.get(group)
        if found is None and ":" in group:
            problems.append(
                f"known_mismatches lists {rule} for {group}, a group of a placed "
                "block, whose own block's symmetry test compares it"
            )
            continue
        if found is None:
            problems.append(
                f"known_mismatches lists {group}, which is no matched group of "
                f"{report.cell}"
            )
            continue
        measured = next((r for r in found.rules if r.rule == rule), None)
        if measured is None:
            reason = found.not_checked or "its intents do not require it"
            problems.append(
                f"known_mismatches lists {rule} for {group}, which isn't checked: "
                f"{reason}"
            )
        elif not measured.not_checked and not measured.shortfalls:
            problems.append(
                f"known_mismatches lists {rule} for {group}, which it meets: "
                "remove it from the list"
            )
    for group in report.groups:
        for rule in group.rules:
            if (group.group, rule.rule) in listed:
                continue
            if rule.shortfalls:
                problems.append(
                    f"{group.group} falls short of {rule.rule}, which "
                    "known_mismatches doesn't list"
                )
            elif rule.not_checked:
                # What the block leaves unchecked is to be listed, with why,
                # as a shortfall is: a block whose spec refuses DC states
                # would otherwise pass, with nothing in its BUILD file to
                # say that its drops go unchecked.
                problems.append(
                    f"{group.group} isn't checked for {rule.rule}, which "
                    f"known_mismatches doesn't list: {rule.not_checked}"
                )
    return problems


def measured_rules(
    group: verification_pb2.GroupParasitics,
) -> list[verification_pb2.ParasiticRule]:
    """The parasitic rules of `group` that were measured: none of a group
    that isn't compared (of resistors, or of members in parallel), nor one
    that the block leaves unchecked (the drops without an operating
    point)."""
    if group.not_checked:
        return []
    return [rule for rule in group.rules if not rule.not_checked]


def _describe(comparison: verification_pb2.MemberComparison) -> str:
    """Two members compared, for people."""
    c = comparison
    apart = abs(c.value - c.other_value)
    if c.unit == "V":
        return (
            f"{c.member} at {c.value * 1e6:.4g} uV and {c.other} at "
            f"{c.other_value * 1e6:.4g} uV on {c.net}, {apart * 1e6:.3g} uV apart "
            f"(limit {c.limit * 1e6:.3g} uV)"
        )
    return (
        f"{c.member}'s drain {c.value:.4g} {c.unit} and {c.other}'s "
        f"{c.other_value:.4g} {c.unit} per finger to {c.net}, {apart:.3g} {c.unit} "
        f"apart (limit {c.limit:.3g} {c.unit})"
    )


def _describe_rule(rule: verification_pb2.ParasiticRule) -> str:
    known = f"; known: {rule.known}" if rule.known else ""
    if rule.not_checked:
        return f"{rule.rule}: not checked, {rule.not_checked}{known}"
    if not rule.compared and rule.covered:
        return (
            f"{rule.rule}: left to the pairs, which compare the members as each "
            f"other's mirror images ({rule.covered} comparisons)"
        )
    if not rule.compared:
        # E.g. the coupling of a mirror of two, whose diode is left out.
        return (
            f"{rule.rule}: nothing to compare, no net that the members share has "
            "two that it compares"
        )
    text = f"{rule.rule}: "
    if rule.shortfalls:
        text += (
            f"falls short in {len(rule.shortfalls)} of {rule.compared} comparisons; "
            "the worst, "
        )
    else:
        text += f"met in {rule.compared} comparisons; the nearest its limit, "
    text += _describe(rule.worst)
    if rule.covered:
        text += f"; {rule.covered} more left to the pairs"
    if rule.unit_sigma:
        text += (
            f"; at {rule.finger_current * 1e6:.4g} uA per finger, two units "
            f"at least {rule.unit_sigma * 1e3:.3g} mV apart at one sigma (95 %)"
        )
    return text + known


def symmetry_summary(report: verification_pb2.SymmetryReport) -> str:
    """What `report` says, for people: how many parasitics differ from
    their mirror images', which, or where none does, the one nearest its
    limit, and the nets that weren't compared; and what the matched groups'
    members fall short of."""
    lines: list[str] = []
    if report.symmetric:
        lines.append(
            f"Symmetry of {report.cell} on {report.pdk}: {len(report.mismatches)} "
            f"of {report.compared} parasitics differ from their mirror images'"
        )
        if report.unmirrored:
            lines.append(
                "Not compared as mirror images by the mirrored pairs, which give "
                "them none: " + ", ".join(report.unmirrored)
            )
        lines += [
            f"  {m.quantity}: {m.value:.4g} {m.unit}, but {m.mirror}: "
            f"{m.mirror_value:.4g} {m.unit}"
            for m in report.mismatches
        ]
        if report.comparisons and not report.mismatches:
            c = max(
                report.comparisons,
                key=lambda c: abs(c.value - c.mirror_value) / c.limit,
            )
            lines.append(
                f"  The nearest its limit, {c.quantity}: {c.value:.4g} {c.unit}, "
                f"and {c.mirror}: {c.mirror_value:.4g} {c.unit}, "
                f"{abs(c.value - c.mirror_value):.3g} {c.unit} apart "
                f"(limit {c.limit:.3g} {c.unit})"
            )
    elif not report.groups:
        return (
            f"{report.cell} has no symmetric or mirrored pairs, nor matched groups, "
            "so nothing to compare"
        )
    else:
        lines.append(
            f"{report.cell} has no symmetric or mirrored pairs, so no mirror images "
            "to compare"
        )
    if report.groups:
        # A group is compared if a rule of its level was measured.
        compared = [g for g in report.groups if measured_rules(g)]
        short = [g for g in compared if any(r.shortfalls for r in g.rules)]
        others = len(report.groups) - len(compared)
        heading = f"Matched groups of {report.cell} on {report.pdk}: "
        if compared:
            heading += (
                f"{len(short)} of the {len(compared)} compared fall short of their "
                "declared electrical intents"
            )
            if others:
                heading += f"; {others} not compared"
        else:
            heading += f"none of {len(report.groups)} compared"
        lines.append(heading)
        for group in report.groups:
            heading = f"  {group.group} ({group.level})"
            if group.not_checked:
                lines.append(f"{heading}: not compared, {group.not_checked}")
            elif not group.rules:
                lines.append(f"{heading}: its intents ask for no electrical comparison")
            else:
                lines.append(heading + ":")
                lines += [f"    {_describe_rule(rule)}" for rule in group.rules]
    return "\n".join(lines)


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    pdk = pdk_lib.load(args.pdk)
    report = drc_report(
        pdk,
        _runfile(args.gds),
        outputs / "drc",
        _runfile(args.magic),
        _runfile(args.klayout),
    )
    _write(report, outputs / "drc_report.textproto")
    print(f"DRC of {report.cell} on {pdk.name}: {report.violations} violation(s)")
    for rule in report.rules:
        print(f"  {rule.violations:6d}  {rule.description}")
    return report.violations == 0


def check_lvs(args: argparse.Namespace, outputs: Path) -> bool:
    report = verification_pb2.LvsReport.FromString(_runfile(args.report).read_bytes())
    _write(report, outputs / "lvs_report.textproto")
    shutil.copyfile(_runfile(args.netgen_report), outputs / "lvs.report")
    print(f"LVS of {report.cell} on {report.pdk}: {report.result}")
    if not report.properties_match:
        print("Device sizes differ")
    passed = report.netlists_match and report.properties_match
    if not passed:
        print("See netgen's report, lvs.report in the test's outputs")
    return passed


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


def check_symmetry(args: argparse.Namespace, outputs: Path) -> bool:
    pdk = pdk_lib.load(args.pdk)
    spice = _runfile(args.extracted).read_text()
    problem = eda.naming_error(spice)
    if problem is not None:
        # Without the schematic's names, there are no mirror images to find.
        print(
            f"The extracted netlist doesn't name its nets as the schematic does: {problem}"
        )
        return False
    package = circuit_pb2.Package.FromString(_runfile(args.circuit).read_bytes())
    operating = None
    if getattr(args, "simulation_manifest", None):
        instance = (
            _spec(args, pdk, package)
            if args.spec and mirror.needs_operating_point(package)
            else None
        )
        catalog = calibration.catalog(pdk, package, spice, instance)
        planned = preparation_pb2.Preparation.FromString(
            _runfile(args.simulation_manifest).read_bytes()
        )
        results = preparation.Results.from_runfiles(
            args.simulation_results,
            args.simulation_mismatch_results,
            planned.combined,
        )
        catalog.validate(planned, complete=True)
        arguments = catalog.bind(("bench", 0), planned, results)
        if arguments:
            assert isinstance(arguments[0], calibration._CalibrationBench)
            operating = arguments[0].operating_point()
    elif getattr(args, "calibration_plan", None):
        if args.spec and mirror.needs_operating_point(package):
            _spec(args, pdk, package)
        planned = calibration_pb2.CalibrationPlan.FromString(
            _runfile(args.calibration_plan).read_bytes()
        )
        batches = [
            calibration_pb2.CalibrationBatch.FromString(_runfile(path).read_bytes())
            for path in args.calibration_batch
        ]
        operating = calibration.collect(planned, batches, pdk, package, spice)
    elif args.spec and mirror.needs_operating_point(package):
        operating = operating_point.measure(_spec(args, pdk, package))
    known = known_mismatches(args.known)
    report = symmetry_report(
        pdk,
        spice,
        package,
        operating,
        known,
        without=operating_point.unchecked_drops(
            _spec_class(args) if args.spec else None
        ),
    )
    _write(report, outputs / "symmetry_report.textproto")
    print(symmetry_summary(report))
    problems = known_mismatch_problems(report, known)
    if problems:
        print("\n".join(["Matched groups:", *(f"  {p}" for p in problems)]))
    return not report.mismatches and not problems


def plan_symmetry(args: argparse.Namespace, outputs: Path) -> bool:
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
    drc = commands.add_parser("drc")
    lvs = commands.add_parser("lvs")
    symmetry = commands.add_parser("symmetry")
    planning = commands.add_parser("symmetry-plan")
    drc.add_argument("--gds", required=True)
    drc.add_argument("--pdk", required=True)
    drc.add_argument("--magic", required=True)
    drc.add_argument("--klayout", required=True)
    lvs.add_argument("--report", required=True)
    lvs.add_argument("--netgen_report", required=True)
    for command in (symmetry, planning):
        command.add_argument("--pdk", required=True)
        command.add_argument("--extracted", required=True)
        command.add_argument("--circuit", required=True)
        # The block's generator, spec, parameters and requirements, for the
        # typical DC state that its spec declares.
        command.add_argument("--generator")
        command.add_argument("--spec")
        command.add_argument("--parameters-file")
        command.add_argument("--requirements-file")
    planning.add_argument("--out")
    planning.add_argument("--input-paths", action="store_true")
    planning.add_argument("--simulation-plan-out")
    planning.add_argument("--simulation-requests-out")
    planning.add_argument("--simulation-previous")
    planning.add_argument("--simulation-batch-index", type=int, default=0)
    planning.add_argument("--simulation-batch-count", type=int, default=1)
    planning.add_argument("--simulation-stages", type=int, default=3)
    planning.add_argument("--simulation-final", action="store_true")
    for command in (symmetry, planning):
        command.add_argument("--simulation-manifest")
        command.add_argument("--simulation-results", action="append", default=[])
        command.add_argument(
            "--simulation-mismatch-results", action="append", default=[]
        )
    symmetry.add_argument("--calibration-plan")
    symmetry.add_argument("--calibration-batch", action="append", default=[])
    symmetry.add_argument(
        "--known", action="append", default=[], help="<group>|<rule>|<why>"
    )
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    outputs = _outputs()
    check = {
        "drc": check_drc,
        "lvs": check_lvs,
        "symmetry": check_symmetry,
        "symmetry-plan": plan_symmetry,
    }
    return 0 if check[args.command](args, outputs) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
