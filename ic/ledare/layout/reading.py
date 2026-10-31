"""The tests of a block's layout's checks: each reads the report that its
check's action wrote and judges it by what the block lists, in a program
of its own, which no action's program contains, so that an edit of how a
test judges reruns tests alone (decisions/verification.md, "No action's
program contains a test's judging code").

    reading drc --report=<rlocation> --files=<rlocation>
        [--known=drc|<rule>||<why> ...] [--known=antenna|<rule>||<why> ...]
    reading lvs --report=<rlocation> --netgen_report=<rlocation>
    reading symmetry --report=<rlocation> [--unchecked=drops|<why>]
        [--known=symmetry|<parasitic>||<why> ...]
        [--known=symmetry|<group>: <rule>||<why> ...]
        [--known=drops|<group>||<why> ...]
    reading matching --report=<rlocation>
        [--known=matching|<group>: <rule>||<why> ...]
    reading electromigration --report=<rlocation> --block=<label>
        [--unchecked=electromigration|<why>]
        [--known=electromigration|<net>: <layer>|<at_most>|<why> ...]
        [--known-child=<target>|electromigration|<net>: <layer>|<at_most>|<why>
         ...]
    reading voltages --report=<rlocation> --block=<label>
        [--unchecked=voltages|<why>]
        [--known=voltages|<device>: <quantity>|<at_most>|<why> ...]
    reading signoff --report=<rlocation>
        [--known=tap_distance|<device>|<at_most>|<why> ...]
        [--known=well_bias|<device>||<why> ...]
    reading resistor_currents --report=<rlocation> --block=<label>
        [--unchecked=resistor_currents|<why>]
        [--known=resistor_currents|<resistor>|<at_most>|<why> ...]
    reading preferred_resistor_currents --report=<rlocation> --block=<label>
        [--unchecked=preferred_resistor_currents|<why>]
        [--known=preferred_resistor_currents|<resistor>|<at_most>|<why> ...]
    reading high_voltage_wells --report=<rlocation> --block=<label>
        [--unchecked=high_voltage_wells|<why>]
        [--known=high_voltage_wells|<net>||<why> ...]

`drc` and `lvs` read the reports of DRC (ic/ledare/layout/drc_check.py's
`drc-report`) and of LVS (ic/ledare/layout/lvs.py). `drc` and each other
test but `lvs` judge their reports by what the target lists,
`known_violations` and `unchecked`, in lines that name each check
(ic/ledare/listing.py), each item as the test's failures name it, a group
by its members joined by "/" in any order. `drc` reads `drc`, the rules of
the decks that DRC's action runs, each by its name in its deck's report
("M1.1") or Magic's description of it, and, under its own key, each hazard
of the catalogue that the PDK answers by a deck (`antenna`), whose rules
it tells from DRC's own by the PDK's answer, from the PDK's sign-off file,
which it loads itself (`signoff.load`, `drc_problems`).
`symmetry` reads two checks: `symmetry`, the parasitics that differ from
their mirror images', "capacitance between M1.d and vss", and the groups'
parasitic rules but the drops, "M1/M2: same coupling"; and `drops`, the
groups whose drops fall short or aren't measured, "M1/M2", which a target
whose spec declares no DC state opts out of (`symmetry_problems`).
`matching` reads `matching`, a group's geometric rules, "M1/M2: dummies"
(ic/ledare/layout/matching_reading.py). `electromigration` judges the
electromigration check's report (ic/ledare/layout/electromigration/report.py)
by what the target and its children list for the check. `voltages` judges
the voltage check's report (ic/ledare/layout/signoff/voltages_reading.py)
by what the target lists for it, a device and a quantity, "M3: V_GS", or a
class and its supply, "core: supply". `signoff` judges the report of the
sign-off checks' action (ic/ledare/layout/signoff/main.py) by what the
target lists for each hazard that they answer, by a device, "XC:M3" for one
of the block placed as XC: `tap_distance` with the worst ratio to the PDK's
figure that it accepts, `well_bias`, a rule that states none, without
(`signoff_problems`). `resistor_currents` judges the resistor current
check's report (ic/ledare/layout/signoff/resistor_currents_reading.py) by
what the target lists for it, a resistor, "R1", and
`preferred_resistor_currents` its guideline's, the current that the PDK
prefers, alike, and `high_voltage_wells`
the high-voltage wells' check's
(ic/ledare/layout/signoff/high_voltage_wells_reading.py), a net, "vdd".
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
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import TypeVar

from google.protobuf import text_format
from google.protobuf.message import Message
from python.runfiles import runfiles

from ic.ledare import arguments, listing
from ic.ledare.layout import cell_pb2, eda, matching_reading, mirror, verification_pb2
from ic.ledare.layout.electromigration import report as electromigration
from ic.ledare.layout.matching import RULES as MATCHING_RULES
from ic.ledare.layout.signoff import (
    catalogue,
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
    pool_reading,
    report_pb2,
    resistor_currents_reading,
    resistor_currents_report_pb2,
    voltages_reading,
    voltages_report_pb2,
)
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk import pdk_pb2, signoff_pb2
from ic.ledare.pdk import signoff as signoff_lib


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


# The keys of the checks that the symmetry test reads, in `known_violations`
# and `unchecked` (`CHECKS` in ic/ledare/listing.bzl): the parasitics that it
# compares with their mirror images' and the groups' parasitic rules but the
# drops, `symmetry`; and the groups' drops, `drops`, a check of their own,
# as they alone read a DC state, which a spec may refuse.
SYMMETRY = "symmetry"
DROPS = "drops"


def group_name(name: str) -> str:
    """The name of the group that `name` names, its members joined by "/"
    in any order (see `mirror.group_name`), after the path of its instance
    and ":" for a group of a placed block: "X1:M2/M1" is "X1:M1/M2"."""
    path, colon, members = name.rpartition(":")
    return path + colon + mirror.group_name(members.split("/"))


@dataclass(frozen=True)
class SymmetryListing:
    """What a target lists for the symmetry test, by the items that its
    failures name: why it accepts each shortfall, of `symmetry` and of
    `drops` in its `known_violations` on the process, and why its
    `unchecked` says that the drops have nothing to read."""

    # A parasitic that differs from its mirror image's, by its name in the
    # report, "capacitance between M1.d and vss".
    parasitics: Mapping[str, str] = field(default_factory=dict)
    # A group's parasitic rule but the drops, by group, its members in
    # order, and rule: ("M1/M2", "same coupling").
    rules: Mapping[tuple[str, str], str] = field(default_factory=dict)
    # A group whose drops fall short or aren't measured, by group.
    drops: Mapping[str, str] = field(default_factory=dict)
    # Why the target's `unchecked` says that the drops have nothing to
    # read; "" where it doesn't name them.
    no_drops: str = ""


def _group_and_rule(item: str) -> tuple[str, str] | None:
    """The group, its members in order, and the rule that `item` names,
    "M2/M1: same coupling"; None for an item that names a parasitic."""
    group, separator, rule = item.rpartition(": ")
    if not separator or not group or " " in group:
        return None
    return group_name(group), rule


def symmetry_listing(known: Sequence[str], unchecked: Sequence[str]) -> SymmetryListing:
    """What the target lists for the symmetry test, from `--known` lines,
    "symmetry|<item>||<why>" and "drops|<group>||<why>", and `--unchecked`
    lines, "drops|<why>" (ic/ledare/listing.py), a group named by its
    members in any order. Raises ValueError for one group listed twice in
    two orders, as "M1/M2" and "M2/M1"."""
    entries = listing.known(known, (SYMMETRY, DROPS))
    parasitics: dict[str, str] = {}
    rules: dict[tuple[str, str], str] = {}
    for item, entry in entries[SYMMETRY].items():
        named = _group_and_rule(item)
        if named is None:
            parasitics[item] = entry.why
        elif named in rules:
            raise ValueError(f"{SYMMETRY} lists {named[0]}: {named[1]} twice")
        else:
            rules[named] = entry.why
    drops: dict[str, str] = {}
    for item, entry in entries[DROPS].items():
        if group_name(item) in drops:
            raise ValueError(f"{DROPS} lists {group_name(item)} twice")
        drops[group_name(item)] = entry.why
    no_drops = listing.unchecked(unchecked, (DROPS,)).get(DROPS, "")
    return SymmetryListing(parasitics, rules, drops, no_drops)


def parasitic_problems(
    report: verification_pb2.SymmetryReport, listed: Mapping[str, str]
) -> list[str]:
    """What fails the comparison of `report`'s parasitics with their mirror
    images', by those that `listed` accepts, by their names in the report:
    one that differs and isn't listed, and a listed one that doesn't differ
    or that the check doesn't compare. Marks each listed one in `report`
    with why."""
    problems: list[str] = []
    unlisted: set[str] = set()
    for mismatch in report.mismatches:
        why = listed.get(mismatch.quantity)
        if why is not None:
            mismatch.known = why
        elif mismatch.quantity not in unlisted:
            unlisted.add(mismatch.quantity)
            problems.append(
                f"{mismatch.quantity} differs from its mirror image's, "
                f"{mismatch.mirror}, which known_violations doesn't list for "
                f"{SYMMETRY} on {report.pdk}: {mismatch.value:.4g} and "
                f"{mismatch.mirror_value:.4g} {mismatch.unit}"
            )
    differing = {mismatch.quantity for mismatch in report.mismatches}
    compared = {compared.quantity for compared in report.comparisons}
    images = {
        **{c.mirror: c.quantity for c in report.comparisons},
        **{m.mirror: m.quantity for m in report.mismatches},
    }
    for quantity in sorted(set(listed) - differing):
        lists = f"known_violations lists {quantity} for {SYMMETRY}"
        if quantity in compared:
            problems.append(
                f"{lists}, which is within its limit of its mirror image's: "
                "remove it from the list"
            )
        elif quantity in images:
            problems.append(
                f"{lists}, the mirror image of {images[quantity]}, by which the "
                "check names their comparison"
            )
        else:
            problems.append(
                f"{lists}, which names no parasitic that the check compares with "
                f"its mirror image's in {report.cell}"
            )
    return problems


def rule_problems(
    report: verification_pb2.SymmetryReport, listed: Mapping[tuple[str, str], str]
) -> list[str]:
    """What fails the comparison of `report`'s matched groups by their
    parasitic rules but the drops, by the shortfalls that `listed` accepts,
    by group, its members in any order, and rule: a rule that a group falls
    short of, or that isn't checked, and that `listed` doesn't list; and a
    listed one that the group meets, that its intents don't ask for, of a
    group that isn't compared (of resistors), that the block doesn't have,
    or of a placed block's group, which its own block's test compares, or
    that is no parasitic rule (the matching test's, or misspelt). Marks
    each listed rule in `report` with why."""
    listed = {(group_name(group), rule): why for (group, rule), why in listed.items()}
    groups = {group.group: group for group in report.groups}
    problems: list[str] = []
    for (group, rule), why in sorted(listed.items()):
        lists = f"known_violations lists {group}: {rule} for {SYMMETRY}"
        found = groups.get(group)
        measured = (
            next((r for r in found.rules if r.rule == rule), None)
            if found is not None
            else None
        )
        if rule == mirror.DROPS:
            problems.append(
                f"{lists}, but the drops are a check of their own: list {group} "
                f"under {DROPS}"
            )
        elif found is None and ":" in group:
            problems.append(
                f"{lists}, a group of a placed block, whose own block's symmetry "
                "test compares it"
            )
        elif found is None:
            problems.append(
                f"{lists}, but {group} is no matched group of {report.cell}"
            )
        elif measured is None and rule in MATCHING_RULES:
            problems.append(
                f"{lists}, but {rule} is a geometric rule, which the matching test "
                f"measures: list it under matching"
            )
        elif measured is None and rule not in mirror.RULES:
            problems.append(
                f"{lists}, but {rule!r} is no parasitic rule of a group's (see "
                "mirror.RULES, and matching.RULES for the matching test's)"
            )
        elif measured is None:
            reason = found.not_checked or f"{group}'s intents don't ask for it"
            problems.append(f"{lists}, which isn't checked: {reason}")
        else:
            measured.known = why
            if not measured.not_checked and not measured.shortfalls:
                problems.append(
                    f"{lists}, which {group} meets: remove it from the list"
                )
    for group in report.groups:
        for rule in group.rules:
            if rule.rule == mirror.DROPS or (group.group, rule.rule) in listed:
                continue
            unlisted = (
                f"which known_violations doesn't list for {SYMMETRY} on {report.pdk}"
            )
            if rule.shortfalls:
                problems.append(f"{group.group}: {rule.rule} falls short, {unlisted}")
            elif rule.not_checked:
                problems.append(
                    f"{group.group}: {rule.rule} isn't checked, {unlisted}: "
                    f"{rule.not_checked}"
                )
    return problems


def _drops(
    group: verification_pb2.GroupParasitics,
) -> verification_pb2.ParasiticRule | None:
    """`group`'s drops, if its intents ask for them and it is compared."""
    return next((rule for rule in group.rules if rule.rule == mirror.DROPS), None)


def drops_opt_out_problem(
    report: verification_pb2.SymmetryReport, no_drops: str
) -> str | None:
    """What is wrong with why the target's `unchecked` says that the drops
    have nothing to read, `no_drops` ("" where it doesn't name them), given
    what the block's spec declares, as `report` says (`typical_state`,
    `no_operating_point`; `check.symmetry_report`): the check needs it where
    a group asks for the drops and the spec declares no DC state, or the
    block has no spec, and refuses it where the spec declares one, or no
    group asks for them, so that it can't go stale."""
    asking = [group.group for group in report.groups if _drops(group) is not None]
    names = f"unchecked names {DROPS} ({no_drops!r})"
    if no_drops and report.typical_state:
        return (
            f"{names}, but the block's spec declares {report.typical_state}, at "
            "which the check takes the drops: remove it from the target's "
            "BUILD.bazel"
        )
    if no_drops and not asking:
        return (
            f"{names}, but no matched group of {report.cell} asks for the same "
            "drops: remove it from the target's BUILD.bazel"
        )
    if not no_drops and asking and not report.typical_state:
        why = (
            "the block's spec declares no DC state "
            f"(no_operating_point={report.no_operating_point!r})"
            if report.no_operating_point
            else "the block has no spec, which would declare its DC states"
        )
        return (
            f"{why}, so the drops of {', '.join(asking)} have nothing to read: its "
            "target says so, with why, in its BUILD.bazel: "
            f'unchecked = {{"{DROPS}": "why"}}'
        )
    return None


def drops_problems(
    report: verification_pb2.SymmetryReport, listed: Mapping[str, str], no_drops: str
) -> list[str]:
    """What fails the drops of `report`'s matched groups: the target's
    opt-out, `no_drops`, where it is wrong for what the spec declares
    (`drops_opt_out_problem`), and, where the spec declares a DC state, at
    which the drops were measured, those too; else a group whose drops fall
    short, or aren't measured with its members off, that `listed` doesn't
    list, by group, its members in any order; and a listed one whose drops
    are within their limit, that doesn't ask for them, that isn't compared,
    that the block doesn't have, or of a placed block. Marks `report` with
    the opt-out's reason, and each listed group's drops with why."""
    listed = {group_name(group): why for group, why in listed.items()}
    problem = drops_opt_out_problem(report, no_drops)
    if problem is not None and not report.typical_state:
        return [problem]
    if problem is not None:
        return [problem, *_listed_drops_problems(report, listed)]
    if no_drops:
        report.drops_unchecked = no_drops
        return [
            f"known_violations lists {group} for {DROPS}, but unchecked says that "
            "the drops have nothing to read"
            for group in sorted(listed)
        ]
    return _listed_drops_problems(report, listed)


def _listed_drops_problems(
    report: verification_pb2.SymmetryReport, listed: Mapping[str, str]
) -> list[str]:
    """What fails the measured drops of `report`'s groups by what `listed`
    lists, by group, its members in order (`drops_problems`)."""
    groups = {group.group: group for group in report.groups}
    problems: list[str] = []
    for group, why in sorted(listed.items()):
        lists = f"known_violations lists {group} for {DROPS}"
        found = groups.get(group)
        drops = _drops(found) if found is not None else None
        if found is None and ":" in group:
            problems.append(
                f"{lists}, a group of a placed block, whose own block's symmetry "
                "test compares its drops"
            )
        elif found is None:
            problems.append(f"{lists}, but it is no matched group of {report.cell}")
        elif drops is None:
            reason = found.not_checked or "its intents don't ask for the same drops"
            problems.append(f"{lists}, which isn't checked: {reason}")
        else:
            drops.known = why
            if not drops.not_checked and not drops.shortfalls:
                problems.append(
                    f"{lists}, whose drops are within their limit: remove it from "
                    "the list"
                )
    unlisted = f"which known_violations doesn't list for {DROPS} on {report.pdk}"
    for group in report.groups:
        drops = _drops(group)
        if drops is None or group.group in listed:
            continue
        if drops.shortfalls:
            problems.append(f"{group.group} falls short of the same drops, {unlisted}")
        elif drops.not_checked:
            problems.append(
                f"{group.group} isn't checked for the same drops, {unlisted}: "
                f"{drops.not_checked}"
            )
    return problems


def symmetry_problems(
    report: verification_pb2.SymmetryReport, listed: SymmetryListing
) -> list[str]:
    """What fails the symmetry test's report by what the target lists,
    from the report alone: its parasitics (`parasitic_problems`), its
    groups' parasitic rules but the drops (`rule_problems`), and their drops
    (`drops_problems`). Marks `report` as the target sees it."""
    return (
        parasitic_problems(report, listed.parasitics)
        + rule_problems(report, listed.rules)
        + drops_problems(report, listed.drops, listed.no_drops)
    )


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


def _describe_rule(rule: verification_pb2.ParasiticRule, no_drops: str = "") -> str:
    known = f"; known: {rule.known}" if rule.known else ""
    if rule.rule == mirror.DROPS and no_drops:
        return f"{rule.rule}: unchecked: {no_drops}"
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
            + (f"; known: {m.known}" if m.known else "")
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
                lines += [
                    f"    {_describe_rule(rule, report.drops_unchecked)}"
                    for rule in group.rules
                ]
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


# The key of DRC's own rules in `known_violations` (`CHECKS` in
# ic/ledare/listing.bzl): those of no hazard that a deck answers, each of
# which has the key of its field of the catalogue (`antenna`).
DRC = "drc"


def drc_item(rule: verification_pb2.DrcRule) -> str:
    """A rule of DRC's decks as `known_violations` lists it, and this test
    prints it: its name in its deck's report, a KLayout deck's category
    ("M1.1", "ANT.16_i_ANT.2"), or, of a deck that names its rules by
    description alone, Magic's, the description ("Antenna violation
    detected at plane metal1")."""
    return rule.name or rule.description


def _deck(deck: verification_pb2.DrcDeck) -> str:
    """A deck that ran, for people: its kind and its file or style,
    "klayout_drc gf180mcu.drc"."""
    return f"{pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()} {deck.deck}"


@dataclass(frozen=True)
class DrcFinding:
    """A rule of a deck that DRC's action ran that found violations, by the
    key that lists it, `drc` or a hazard's, and its item."""

    key: str
    item: str
    rule: verification_pb2.DrcRule
    deck: str


def drc_finding(
    answers: signoff_pb2.Signoff,
    deck: verification_pb2.DrcDeck,
    rule: verification_pb2.DrcRule,
) -> DrcFinding:
    """`rule` of `deck`, under the key that lists it: the hazard whose
    answer by a deck in `answers`, the PDK's whole catalogue
    (`signoff.load`), claims it (`catalogue.claims`), or `drc`. Raises
    ValueError for a rule that two answers claim, which a descriptor's test
    refuses (`catalogue.unanswered`)."""
    keys = [
        hazard
        for hazard, answer in catalogue.decked(answers).items()
        if catalogue.claims(answer, deck.kind, rule.name)
    ]
    if len(keys) > 1:
        raise ValueError(
            f"the answers to {' and '.join(keys)} each claim {drc_item(rule)}"
        )
    return DrcFinding(keys[0] if keys else DRC, drc_item(rule), rule, _deck(deck))


def drc_findings(
    report: verification_pb2.DrcReport, answers: signoff_pb2.Signoff
) -> list[DrcFinding]:
    """Each rule of `report` that found violations, by deck, under the key
    that lists it (`drc_finding`)."""
    return [
        drc_finding(answers, deck, rule)
        for deck in report.decks
        for rule in deck.rules
        if rule.violations
    ]


def drc_problems(
    report: verification_pb2.DrcReport,
    answers: signoff_pb2.Signoff,
    listed: Mapping[str, Mapping[str, listing.Entry]],
    checked: Collection[str] = (),
) -> dict[str, list[str]]:
    """What fails DRC's report of a layout by what its target lists for
    `drc` and for the hazards that a deck answers, `listed`, by key and
    item, by the key whose check it fails, so that the DRC test and the
    sign-off table, which gives each key a line, read one verdict: a rule
    that fails and that the target doesn't list under its key, its key's
    (`drc_findings`), which says under which where the target lists it
    under another; and a listed one that doesn't fail: of a hazard that the
    PDK's whole catalogue, `answers`, answers by no deck, of another key,
    that no longer
    fails, or that names no rule of the decks. `checked` is every rule that
    a deck checked, by name, where its report lists them (a KLayout deck's
    categories), by which a rule that no longer fails is told from one
    that names none; Magic names its rules by description, and only those
    that fail; each the key's that lists it. A report whose decks' rules
    don't count its violations is refused too, as DRC's (`DRC`)."""
    decked = catalogue.decked(answers)
    found = drc_findings(report, answers)
    problems: dict[str, list[str]] = {}

    def fails(key: str, problem: str) -> None:
        problems.setdefault(key, []).append(problem)

    counted = sum(finding.rule.violations for finding in found)
    if counted != report.violations:
        fails(
            DRC,
            f"the report counts {report.violations} violation(s), but its decks' "
            f"rules {counted}",
        )
    failing = {(finding.key, finding.item) for finding in found}
    keys = {finding.item: finding.key for finding in found}

    def whose(key: str) -> str:
        if key == DRC:
            return f"{DRC}'s, a rule of no hazard that a deck answers on {report.pdk}"
        return f"{key}'s, as {report.pdk}'s answer to {key} claims it"

    for finding in found:
        if finding.item in listed.get(finding.key, {}):
            continue
        elsewhere = sorted(
            key for key, items in listed.items() if finding.item in items
        )
        if elsewhere:
            fails(
                finding.key,
                f"known_violations lists {finding.item} for {', '.join(elsewhere)}, "
                f"but it is {whose(finding.key)}: list it under {finding.key}",
            )
        else:
            fails(
                finding.key,
                f"{finding.item} fails, {finding.rule.violations} violation(s) of "
                f"{finding.deck}, which known_violations doesn't list for "
                f"{finding.key} on {report.pdk}",
            )
    # Of a rule that doesn't fail, the key that names it, where the PDK's
    # answers name their rules (a KLayout deck's), and else DRC's, where a
    # deck checked it.
    named = {rule: hazard for hazard, answer in decked.items() for rule in answer.rules}
    unnamed = any(
        deck.kind in catalogue.UNNAMED | catalogue.WHOLE for deck in report.decks
    )
    for key, items in sorted(listed.items()):
        for item in sorted(items):
            lists = f"known_violations lists {item} for {key}"
            if (key, item) in failing:
                continue
            if item in keys and item not in listed.get(keys[item], {}):
                # It fails under another key, which doesn't list it: the
                # failing rule says where it belongs.
                continue
            owner = keys.get(item) or named.get(item, DRC if item in checked else None)
            if key != DRC and key not in decked:
                fails(
                    key,
                    f"{lists}, but {report.pdk} answers {key} by no deck that "
                    "DRC's action runs, so the DRC test doesn't check it",
                )
            elif item in keys:
                fails(
                    key,
                    f"{lists}, but it is {whose(keys[item])}, which lists it too: "
                    f"remove it from {key}",
                )
            elif owner is not None and owner != key:
                fails(
                    key,
                    f"{lists}, but it is {whose(owner)}, and it no longer fails: "
                    "remove it from the list",
                )
            elif owner is not None:
                fails(key, f"{lists}, which no longer fails: remove it from the list")
            elif unnamed:
                fails(
                    key,
                    f"{lists}, which no deck reports on {report.pdk}: it no longer "
                    "fails, or names no rule of the decks, each by its name in its "
                    "deck's report (\"M1.1\") or Magic's description of it, as this "
                    "test prints it: remove it from the list",
                )
            else:
                fails(
                    key,
                    f"{lists}, which names no rule of the decks that ran on "
                    f"{report.pdk}: {'; '.join(_deck(deck) for deck in report.decks)}",
                )
    return problems


def describe_drc_rule(
    finding: DrcFinding, known: Mapping[str, Mapping[str, listing.Entry]]
) -> str:
    """A rule that found violations, for people: how many, and its item as
    `known_violations` lists it, which starts its description, or before
    it, its key where it is a hazard's, and why the target accepts it, if
    it does: "2  M1.1 : min. metal1 width : 0.23µm; known: why",
    "1  Antenna violation detected at plane metal1 (antenna)"."""
    rule = finding.rule
    text = f"{rule.violations:6d}  "
    if rule.description.startswith(finding.item):
        text += rule.description
    else:
        text += f"{finding.item}: {rule.description}"
    if finding.key != DRC:
        text += f" ({finding.key})"
    entry = known.get(finding.key, {}).get(finding.item)
    return text + (f"; known: {entry.why}" if entry is not None else "")


def check_drc(args: argparse.Namespace, outputs: Path) -> bool:
    """The DRC test: the report that its action wrote, by what the target
    lists for `drc` and for the hazards that a deck answers, each under its
    key, which it tells by the PDK's answers, its descriptor's and its
    sign-off file's (`signoff.load`)."""
    report = _read(verification_pb2.DrcReport, args.report)
    answers = signoff_lib.load(pdk_lib.load(report.pdk))
    known = listing.known(
        args.known, (DRC, *(hazard for hazard, _ in catalogue.hazards(answers)))
    )
    listed = {key: items for key, items in known.items() if items}
    _write(report, outputs / "drc_report.textproto")
    shutil.copytree(_runfile(args.files), outputs / "drc", dirs_exist_ok=True)
    lyrdb = outputs / "drc" / "drc.lyrdb"
    checked = eda.read_klayout_categories(lyrdb) if lyrdb.exists() else []
    print(f"DRC of {report.cell} on {report.pdk}: {report.violations} violation(s)")
    for deck in report.decks:
        kind = pdk_pb2.DeckRules.Deck.Name(deck.kind).lower()
        print(f"  {' '.join([kind, deck.deck, *deck.options])}: {deck.violations}")
        for rule in deck.rules:
            finding = drc_finding(answers, deck, rule)
            print(f"    {describe_drc_rule(finding, listed)}")
            # Magic's antenna check's, under the rule of their plane, as
            # eda.Antenna.rule describes it.
            for violation in deck.antennas:
                if rule.description == (
                    f"Antenna violation detected at plane {violation.plane}"
                ):
                    print(f"            {describe_antenna(violation)}")
    if report.violations and lyrdb.exists():
        print("Where each violation is: drc/drc.lyrdb in the test's outputs")
    problems = [
        problem
        for found in drc_problems(report, answers, listed, checked).values()
        for problem in found
    ]
    if problems:
        print("\nThe DRC check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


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
    target lists for `symmetry` and `drops`, and its opt-out of the
    drops."""
    report = _read(verification_pb2.SymmetryReport, args.report)
    problems = symmetry_problems(report, symmetry_listing(args.known, args.unchecked))
    _write(report, outputs / "symmetry_report.textproto")
    print(symmetry_summary(report))
    if problems:
        print("\nThe symmetry check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_matching(args: argparse.Namespace, outputs: Path) -> bool:
    """The matching test: the report that its action wrote, by the
    shortfalls that the block lists."""
    report = _read(verification_pb2.MatchingReport, args.report)
    # Without the groups measured, as for fingers that can't be recognised,
    # what the block lists names nothing of the report, and the error alone
    # fails the test.
    if not report.error:
        matching_reading.mark_known(report, matching_reading.known_rules(args.known))
    _write(report, outputs / "matching_report.textproto")
    print(matching_reading.summary(report))
    found = matching_reading.problems(report)
    if found:
        print("\nThe matching check fails:")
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
        pool_reading.opted_out(args.unchecked, electromigration.CHECK),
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


def check_voltages(args: argparse.Namespace, outputs: Path) -> bool:
    """The voltage test: the report that its action wrote, by the target's
    opt-out and the shortfalls that it lists."""
    report = _read(voltages_report_pb2.VoltagesReport, args.report)
    known = pool_reading.known(args.known, voltages_reading.CHECK)
    problems = voltages_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, voltages_reading.CHECK),
        known,
    )
    _write(report, outputs / "voltages_report.textproto")
    print(voltages_reading.summary(report))
    if problems:
        print("\nThe voltage check fails:")
        for problem in problems:
            print(f"  {problem}")
        listed = voltages_reading.to_list(report, known)
        if listed:
            print(f"\n{listed}")
    return not problems


def describe_finding(finding: report_pb2.SignoffFinding) -> str:
    """A sign-off finding as the sign-off test prints it: the item, its worst
    value, its ratio to the figure that holds it, where it is, and what
    chose the figure: "M3: 7.890 um, 1.31 of 6 um, at (-1.18, 8.99) um;
    n-well 1.75 um from n-diffusion". Of a figure that is a least
    (`at_least`), the value's ratio to it, and the figure's to the value, by
    which an entry's `at_most` bounds it: "n-well of M7: 2.689 %, 0.90 of at
    least 3 %, the figure 1.12 of it". A check of a rule that states no
    figure has no value."""
    f = finding
    if not f.limit:
        text = f"{f.item}: breaks the rule"
    elif f.at_least:
        text = (
            f"{f.item}: {f.value:.3f} {f.unit}, {f.value / f.limit:.2f} of at least "
            f"{f.limit:g} {f.unit}, the figure {f.ratio:.2f} of it"
        )
    else:
        text = (
            f"{f.item}: {f.value:.3f} {f.unit}, {f.ratio:.2f} of {f.limit:g} {f.unit}"
        )
    if f.HasField("x_um") and f.HasField("y_um"):
        text += f", at ({f.x_um:.2f}, {f.y_um:.2f}) um"
    if f.state or f.condition:
        text += f", {' at '.join(x for x in (f.state, f.condition) if x)}"
    if f.context:
        text += f"; {f.context}"
    return text


def falls_short(finding: report_pb2.SignoffFinding) -> bool:
    """Whether a sign-off finding falls short: over its figure, or, of a
    figure that the value must exceed (`at_least`, GF180MCU's LU.7: "more
    than 3%"), at it too, unless the value may be at it (`may_equal`,
    GF180MCU's CO.6iii: a "minimum" overlap); or, of a check of a rule that
    states none, any."""
    if not finding.limit:
        return True
    if finding.at_least and not finding.may_equal:
        return finding.ratio >= 1
    return finding.ratio > 1


def signoff_problems(
    report: report_pb2.SignoffReport,
    known: Mapping[str, Mapping[str, listing.Entry]],
) -> list[str]:
    """Why the sign-off report fails, by what the target lists for each
    hazard, `known`: none where it passes. A check that couldn't measure the
    cell fails it; so does a finding that falls short unless the target lists
    its item under its hazard, within its `at_most`, and an entry that names
    nothing that falls short, as the report holds what falls short and, of
    a check that holds a figure where nothing does, its worst item alone."""
    problems: list[str] = []
    for error in report.errors:
        problems.append(f"{error.hazard} couldn't measure the cell: {error.reason}")
    short = {(f.hazard, f.item): f for f in report.findings if falls_short(f)}
    for (hazard, item), f in short.items():
        entry = known.get(hazard, {}).get(item)
        if entry is None:
            problems.append(
                f"{hazard}: {describe_finding(f)}, which known_violations doesn't "
                f"list on {report.pdk}"
            )
        elif entry.at_most is not None and f.ratio > entry.at_most:
            problems.append(
                f"{hazard}: {describe_finding(f)}, beyond the {entry.at_most:g} "
                f"that known_violations accepts on {report.pdk}"
            )
    for hazard, items in known.items():
        for item in items:
            if (hazard, item) not in short:
                problems.append(
                    f"known_violations lists {hazard}'s {item} on {report.pdk}, "
                    "which doesn't fall short, or is nothing that the check "
                    "measures: remove it"
                )
    return problems


def _source(source: str, guideline: bool) -> str:
    """The line under a hazard's finding that names its figure's source."""
    return f"    ({source}{', a guideline' if guideline else ''})"


def signoff_summary(
    report: report_pb2.SignoffReport,
    known: Mapping[str, Mapping[str, listing.Entry]],
    answers: signoff_pb2.Signoff,
) -> str:
    """What the sign-off report says: by hazard, in the catalogue's order,
    each finding, with what the target lists of it, or, of a check that ran
    and found nothing, that none falls short, with the source of its answer
    in `answers`, the report's PDK's whole catalogue (`signoff.load`); then
    each hazard that the PDK answers as unchecked, with its reason."""
    lines = [f"Sign-off of {report.cell} on {report.pdk}:"]
    for error in report.errors:
        lines.append(f"  {error.hazard}: couldn't measure the cell: {error.reason}")
    for hazard, answer in catalogue.hazards(answers):
        found = [f for f in report.findings if f.hazard == hazard]
        for f in found:
            line = f"  {f.hazard}: {describe_finding(f)}"
            entry = known.get(f.hazard, {}).get(f.item)
            if entry is not None:
                at_most = (
                    f", at most {entry.at_most:g}" if entry.at_most is not None else ""
                )
                line += f"; known{at_most}: {entry.why}"
            lines.append(line)
            if f.source:
                lines.append(_source(f.source, f.guideline))
        if not found and hazard in report.checked:
            lines.append(f"  {hazard}: none falls short")
            if answer is not None and answer.source:
                lines.append(_source(answer.source, answer.guideline))
    for u in report.unchecked:
        lines.append(f"  {u.hazard}: unchecked: {u.reason}")
    return "\n".join(lines)


def check_signoff(args: argparse.Namespace, outputs: Path) -> bool:
    """The sign-off test: the report of the sign-off checks' action, by what
    the target lists for each hazard of the catalogue that the action's
    checks answer, with the sources of the report's PDK's answers, its
    descriptor's and its sign-off file's, which it loads itself
    (`signoff.load`)."""
    report = _read(report_pb2.SignoffReport, args.report)
    answers = signoff_lib.load(pdk_lib.load(report.pdk))
    known = {
        hazard: items
        for hazard, items in listing.known(
            args.known, [hazard for hazard, _ in catalogue.hazards(answers)]
        ).items()
        if items
    }
    _write(report, outputs / "signoff_report.textproto")
    print(signoff_summary(report, known, answers))
    problems = signoff_problems(report, known)
    if problems:
        print("\nThe sign-off check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_resistor_currents(args: argparse.Namespace, outputs: Path) -> bool:
    """The resistor current test, or its guideline's, the current that the
    PDK prefers, by the command's name, the check's key: the report that its
    action wrote, by the target's opt-out and the shortfalls that it
    lists."""
    check = args.command
    report = _read(resistor_currents_report_pb2.ResistorCurrentsReport, args.report)
    problems = resistor_currents_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, check),
        pool_reading.known(args.known, check),
        check,
    )
    _write(report, outputs / f"{check}_report.textproto")
    print(resistor_currents_reading.summary(report, check))
    if problems:
        print(f"\nThe {resistor_currents_reading.NAMES[check]} check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_high_voltage_wells(args: argparse.Namespace, outputs: Path) -> bool:
    """The high-voltage wells' test: the report that its action wrote, by
    the target's opt-out and the shortfalls that it lists."""
    report = _read(high_voltage_wells_report_pb2.HighVoltageWellsReport, args.report)
    problems = high_voltage_wells_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, high_voltage_wells_reading.CHECK),
        pool_reading.known(args.known, high_voltage_wells_reading.CHECK),
    )
    _write(report, outputs / "high_voltage_wells_report.textproto")
    print(high_voltage_wells_reading.summary(report))
    if problems:
        print("\nThe high-voltage wells' check fails:")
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
    voltages = commands.add_parser("voltages")
    signoff = commands.add_parser("signoff")
    resistor_currents = commands.add_parser("resistor_currents")
    preferred_resistor_currents = commands.add_parser("preferred_resistor_currents")
    high_voltage_wells = commands.add_parser("high_voltage_wells")
    for command in (
        drc,
        lvs,
        symmetry,
        matching,
        electromigration_,
        voltages,
        signoff,
        resistor_currents,
        preferred_resistor_currents,
        high_voltage_wells,
    ):
        command.add_argument("--report", required=True)
    # The directory of KLayout's report of where each violation is, which the
    # test copies to its outputs, for people, and reads the deck's rules
    # from.
    drc.add_argument("--files", required=True)
    drc.add_argument(
        "--known",
        action="append",
        default=[],
        help="drc|<rule>||<why>, or <hazard>|<rule>||<why> of a hazard that a "
        "deck answers, antenna|<rule>||<why>",
    )
    lvs.add_argument("--netgen_report", required=True)
    symmetry.add_argument(
        "--known",
        action="append",
        default=[],
        help="symmetry|<parasitic>||<why>, symmetry|<group>: <rule>||<why> or "
        "drops|<group>||<why>",
    )
    symmetry.add_argument(
        "--unchecked", action="append", default=[], help="drops|<why>"
    )
    matching.add_argument(
        "--known", action="append", default=[], help="matching|<group>: <rule>||<why>"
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
    voltages.add_argument("--block", required=True)
    voltages.add_argument(
        "--unchecked", action="append", default=[], help="voltages|<why>"
    )
    voltages.add_argument(
        "--known",
        action="append",
        default=[],
        help="voltages|<device>: <quantity>|<at_most>|<why>",
    )
    signoff.add_argument(
        "--known",
        action="append",
        default=[],
        help="<hazard>|<item>|<at_most>|<why>: tap_distance|<device>|<at_most>|<why> "
        "or well_bias|<device>||<why>",
    )
    for command, key, item in (
        (resistor_currents, "resistor_currents", "<resistor>|<at_most>"),
        (
            preferred_resistor_currents,
            "preferred_resistor_currents",
            "<resistor>|<at_most>",
        ),
        (high_voltage_wells, "high_voltage_wells", "<net>|"),
    ):
        command.add_argument("--block", required=True)
        command.add_argument(
            "--unchecked", action="append", default=[], help=f"{key}|<why>"
        )
        command.add_argument(
            "--known", action="append", default=[], help=f"{key}|{item}|<why>"
        )
    # A file of arguments, one a line, is named by its path in the runfiles.
    args = arguments.parse(parser, argv)
    check = {
        "drc": check_drc,
        "lvs": check_lvs,
        "symmetry": check_symmetry,
        "matching": check_matching,
        "electromigration": check_electromigration,
        "voltages": check_voltages,
        "signoff": check_signoff,
        "resistor_currents": check_resistor_currents,
        "preferred_resistor_currents": check_resistor_currents,
        "high_voltage_wells": check_high_voltage_wells,
    }
    return 0 if check[args.command](args, _outputs()) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
