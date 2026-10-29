"""The tests of a block's layout's checks: each reads the report that its
check's action wrote and judges it by what the block lists, in a program
of its own, which no action's program contains, so that an edit of how a
test judges reruns tests alone (decisions/verification.md, "No action's
program contains a test's judging code").

    reading drc --report=<rlocation> --files=<rlocation>
    reading lvs --report=<rlocation> --netgen_report=<rlocation>
    reading symmetry --report=<rlocation> [--known=<group>|<rule>|<why> ...]
    reading matching --report=<rlocation> [--known=<group>|<rule>|<why> ...]
    reading electromigration --report=<rlocation> --block=<label>
        [--unchecked=electromigration|<why>]
        [--known=electromigration|<net>: <layer>|<at_most>|<why> ...]
        [--known-child=<target>|electromigration|<net>: <layer>|<at_most>|<why>
         ...]

`drc` and `lvs` read the reports of DRC (ic/ledare/layout/check.py's
`drc-report`) and of LVS (ic/ledare/layout/lvs.py). `symmetry` passes if no
parasitic differs from its mirror image's and the groups fall short of, or
leave unchecked (the drops without an operating point), exactly the
parasitic rules that `--known` lists, each as the group, its members joined
by "/" in any order, the rule and why (`known_mismatches` in
`ledare_block`); it leaves the other rules to `matching`
(ic/ledare/layout/matching_reading.py). `electromigration` judges the
electromigration check's report (ic/ledare/layout/electromigration/report.py)
by what the target and its children list for the check, in lines that name
it (`known_violations` and `unchecked`; ic/ledare/listing.py).
Each prints what its report says, and writes it as textproto to Bazel's
undeclared outputs, with KLayout's DRC report or netgen's LVS report, and
fails if the layout doesn't pass.

The tests name their files by their paths in the runfiles. An argument
`@<rlocation>` is a file of arguments, one a line, named by its path in the
runfiles: the tests get all of theirs so, the command's name first, from
the file that a rule of ic/ledare/ledare.bzl writes from the reports'
providers and the block's LedareBlockInfo.
"""

from __future__ import annotations

import argparse
import os
import shutil
import sys
import tempfile
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments
from ic.ledare.layout import cell_pb2, matching_reading, mirror, verification_pb2
from ic.ledare.layout.electromigration import report as electromigration
from ic.ledare.pdk import pdk_pb2


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{path} is not in the runfiles")
    return Path(located)


def _outputs() -> Path:
    directory = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
    return Path(directory) if directory else Path(tempfile.mkdtemp())


# A check's report.
_Report = TypeVar("_Report", bound=Message)


def _write(report: Message, path: Path) -> None:
    path.write_text(text_format.MessageToString(report))
    print(f"Report: {path}")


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


def mark_known(report: verification_pb2.SymmetryReport, known: KnownMismatches) -> None:
    """Marks in `report` each rule that `known` lists, with why: the test
    does, as the report action measures without what the block lists."""
    why = {(group_name(group), rule): text for (group, rule), text in known.items()}
    for group in report.groups:
        for rule in group.rules:
            rule.known = why.get((group.group, rule.rule), "")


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


def _read(message: type[_Report], rlocation: str) -> _Report:
    """The report of a check's action at `rlocation`, which must be one: an
    action that writes a report writes it whole, so an empty one is a bug,
    which no test may read as a pass."""
    report = message.FromString(_runfile(rlocation).read_bytes())
    if not getattr(report, "cell"):
        raise ValueError(f"{rlocation} is no {message.__name__}: it names no cell")
    return report


def _corners(rect: cell_pb2.Rect) -> str:
    return (
        f"({rect.x0 / 1000:g}, {rect.y0 / 1000:g}) to "
        f"({rect.x1 / 1000:g}, {rect.y1 / 1000:g}) um"
    )


def describe_antenna(violation: verification_pb2.AntennaViolation) -> str:
    """A violation of Magic's antenna check, for people: where the gate is,
    Magic's ratio and limit on the plane and their ratio, the node's
    figure, and a rectangle of a gate and one of the antenna, in um: "X1:
    a gate at (-0.075, 0.44) to (0.075, 0.86) um, 3439.94 > 400, 8.6 of
    its limit, by metal1 at (...)"."""
    return (
        f"{violation.cell}: a gate at {_corners(violation.gate)}, "
        f"{violation.ratio:g} > {violation.limit:g}, "
        f"{violation.figure:.3g} of its limit, by {violation.plane} at "
        f"{_corners(violation.antenna)}"
    )


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    report = _read(verification_pb2.DrcReport, args.report)
    _write(report, outputs / "drc_report.textproto")
    shutil.copytree(_runfile(args.files), outputs / "drc", dirs_exist_ok=True)
    print(f"DRC of {report.cell} on {report.pdk}: {report.violations} violation(s)")
    for deck in report.decks:
        kind = pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()
        print(f"  {' '.join([kind, deck.deck, *deck.options])}: {deck.violations}")
        for rule in deck.rules:
            print(f"    {rule.violations:6d}  {rule.description}")
            # Magic's antenna check's, under the rule of their plane, as
            # eda.Antenna.rule describes it.
            for violation in deck.antennas:
                if rule.description == (
                    f"Antenna violation detected at plane {violation.plane}"
                ):
                    print(f"            {describe_antenna(violation)}")
    if report.violations and (outputs / "drc" / "drc.lyrdb").exists():
        print("Where each violation is: drc/drc.lyrdb in the test's outputs")
    return report.violations == 0


def check_lvs(args: argparse.Namespace, outputs: Path) -> bool:
    report = _read(verification_pb2.LvsReport, args.report)
    _write(report, outputs / "lvs_report.textproto")
    shutil.copyfile(_runfile(args.netgen_report), outputs / "lvs.report")
    print(f"LVS of {report.cell} on {report.pdk}: {report.result}")
    if not report.properties_match:
        print("Device sizes differ")
    passed = report.netlists_match and report.properties_match
    if not passed:
        print("See netgen's report, lvs.report in the test's outputs")
    return passed


def check_symmetry(args: argparse.Namespace, outputs: Path) -> bool:
    """The symmetry test: the report that its action wrote, by what the
    block lists."""
    report = _read(verification_pb2.SymmetryReport, args.report)
    known = known_mismatches(args.known)
    mark_known(report, known)
    _write(report, outputs / "symmetry_report.textproto")
    print(symmetry_summary(report))
    problems = known_mismatch_problems(report, known)
    if problems:
        print("\n".join(["Matched groups:", *(f"  {p}" for p in problems)]))
    return not report.mismatches and not problems


def check_matching(args: argparse.Namespace, outputs: Path) -> bool:
    """The matching test: the report that its action wrote, by the
    shortfalls that the block lists."""
    report = _read(verification_pb2.MatchingReport, args.report)
    # Without the groups measured, as for fingers that can't be recognised,
    # what the block lists names nothing of the report, and the error alone
    # fails the test.
    if not report.error:
        matching_reading.mark_known(
            report, matching_reading.known_mismatches(args.known)
        )
    _write(report, outputs / "matching_report.textproto")
    print(matching_reading.summary(report))
    found = matching_reading.problems(report)
    if found:
        if report.untested:
            print("\nThe layout fails the matching test:")
        else:
            print("\nThe layout's shortfalls aren't those of known_mismatches:")
        for problem in found:
            print(f"  {problem}")
    return not found


def check_electromigration(args: argparse.Namespace, outputs: Path) -> bool:
    """The electromigration test: the report that its action wrote, by the
    target's opt-out and the shortfalls that it and its children's list."""
    report = _read(verification_pb2.ElectromigrationReport, args.report)
    problems = electromigration.judge(
        report,
        args.block,
        electromigration.opted_out(args.unchecked),
        electromigration.known_wires(args.known),
        electromigration.known_children(args.known_child),
    )
    _write(report, outputs / "electromigration_report.textproto")
    print(electromigration.summary(report))
    if problems:
        print("\nThe electromigration check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Judges a check of a block's layout by its report."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    drc = commands.add_parser("drc")
    lvs = commands.add_parser("lvs")
    symmetry = commands.add_parser("symmetry")
    matching = commands.add_parser("matching")
    electromigration_ = commands.add_parser("electromigration")
    for command in (drc, lvs, symmetry, matching, electromigration_):
        command.add_argument("--report", required=True)
    # The directory of KLayout's report of where each violation is, which the
    # test copies to its outputs, for people.
    drc.add_argument("--files", required=True)
    lvs.add_argument("--netgen_report", required=True)
    for command in (symmetry, matching):
        command.add_argument(
            "--known", action="append", default=[], help="<group>|<rule>|<why>"
        )
    # The target, as errors name it.
    electromigration_.add_argument("--block", required=True)
    electromigration_.add_argument(
        "--unchecked", action="append", default=[], help="electromigration|<why>"
    )
    electromigration_.add_argument(
        "--known",
        action="append",
        default=[],
        help="electromigration|<net>: <layer>|<at_most>|<why>",
    )
    electromigration_.add_argument(
        "--known-child",
        action="append",
        default=[],
        help="<target>|electromigration|<net>: <layer>|<at_most>|<why>",
    )
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    check = {
        "drc": check_drc,
        "lvs": check_lvs,
        "symmetry": check_symmetry,
        "matching": check_matching,
        "electromigration": check_electromigration,
    }
    return 0 if check[args.command](args, _outputs()) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
