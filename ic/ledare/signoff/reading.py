"""The tests of a block's layout's checks: each reads the report that its
check's action wrote and judges it by what the block lists, in a program
of its own, which no action's program contains, so that an edit of how a
test judges reruns tests alone (decisions/verification.md, "No action's
program contains a test's judging code"). The tests whose verdicts read
the PDK's sign-off answers, DRC's and the sign-off checks', run
ic/ledare/signoff/answers_reading.py instead, which this program doesn't
contain, so that a new hazard reruns none of these tests.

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
        [--transient-figure=<pdk>|<class>|<peak>|<duty>|<why> ...]
    reading resistor_currents --report=<rlocation> --block=<label>
        [--unchecked=resistor_currents|<why>]
        [--known=resistor_currents|<resistor>|<at_most>|<why> ...]
    reading preferred_resistor_currents --report=<rlocation> --block=<label>
        [--unchecked=preferred_resistor_currents|<why>]
        [--known=preferred_resistor_currents|<resistor>|<at_most>|<why> ...]
    reading high_voltage_wells --report=<rlocation> --block=<label>
        [--unchecked=high_voltage_wells|<why>]
        [--known=high_voltage_wells|<net>||<why> ...]
    reading poly_currents --report=<rlocation> --block=<label>
        [--unchecked=poly_currents|<why>]
        [--known=poly_currents|<net>|<at_most>|<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading narrow_poly --report=<rlocation> --block=<label>
        [--unchecked=narrow_poly|<why>]
        [--known=narrow_poly|<net>|<at_most>|<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading hot_carriers --report=<rlocation> --block=<label>
        [--unchecked=hot_carriers|<why>]
        [--known=hot_carriers|<device>: <finding>|<at_most>|<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading diode_bias --report=<rlocation> --block=<label>
        [--unchecked=diode_bias|<why>]
        [--known=diode_bias|<diode>|<at_most>|<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]

`lvs` reads the report of LVS (ic/ledare/signoff/lvs/lvs.py). Each other test
judges its report by what the target lists, `known_violations` and
`unchecked`, in lines that name each check (ic/ledare/listing.py), each
item as the test's failures name it, a group by its members joined by "/"
in any order. `symmetry` reads two checks: `symmetry`, the parasitics that
differ from their mirror images', "capacitance between M1.d and vss", and
the groups' parasitic rules but the drops, "M1/M2: same coupling"; and
`drops`, the groups whose drops fall short or aren't measured, "M1/M2",
which a target whose spec declares no DC state opts out of
(`symmetry_problems`). `matching` reads `matching`, a group's geometric
rules, "M1/M2: dummies" (ic/ledare/signoff/matching/matching_reading.py).
`electromigration` judges the electromigration check's report
(ic/ledare/signoff/electromigration/report.py) by what the target and its
children list for the check. `voltages` judges the voltage check's report
(ic/ledare/signoff/voltages/voltages_reading.py) by what the target lists
for it, a device and a quantity, "M3: V_GS", or a class and its supply,
"core: supply", and by its own figures for its devices' transients, by
class, in place of the figures that hold them at DC. `resistor_currents`
judges the resistor current check's report
(ic/ledare/signoff/resistor_currents/resistor_currents_reading.py) by what the
target lists for it, a resistor, "R1", and `preferred_resistor_currents`
its guideline's, the current that the PDK prefers, alike, and
`high_voltage_wells` the high-voltage wells' check's
(ic/ledare/signoff/high_voltage_wells/high_voltage_wells_reading.py), a net, "vdd".
`poly_currents` judges the poly current check's report
(ic/ledare/signoff/poly_currents/poly_currents_reading.py) by what the target
lists for it, a net, "vdd", and `narrow_poly` its guideline's, a run of
poly narrower than a width whose DC drop is critical, alike, each by what
the target takes of Ledare's estimates of the check's figures.
`hot_carriers` judges the hot carrier check's report
(ic/ledare/signoff/hot_carriers/hot_carriers_reading.py) by what the target
lists for it, a device and a finding, "M3: V_DS", and by what it takes of
Ledare's estimates of the check's figures. `diode_bias` judges the diode
bias check's report (ic/ledare/signoff/diode_bias/diode_bias_reading.py) by
what the target lists for it, a diode, "X1:D1", and by what it takes of
Ledare's estimate of the voltage check's figure that holds it.
Each prints what its report says, and writes it as textproto to Bazel's
undeclared outputs, with netgen's LVS report, and fails if the layout
doesn't pass.

The tests name their files by their paths in the runfiles
(report_files.py). An argument `@<rlocation>` is a file of arguments, one
a line, named by its path in the runfiles: the tests get all of theirs
so, the command's name first, from the file that a rule of
ic/ledare/ledare.bzl writes from the reports' providers and the block's
LedareBlockInfo.
"""

from __future__ import annotations

import argparse
import shutil
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from ic.ledare import arguments, listing
from ic.ledare.signoff import pool_reading, verification_pb2
from ic.ledare.signoff.diode_bias import diode_bias_reading, diode_bias_report_pb2
from ic.ledare.signoff.electromigration import report as electromigration
from ic.ledare.signoff.high_voltage_wells import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)
from ic.ledare.signoff.hot_carriers import hot_carriers_reading, hot_carriers_report_pb2
from ic.ledare.signoff.matching import matching_reading
from ic.ledare.signoff.matching.matching_rules import RULES as MATCHING_RULES
from ic.ledare.signoff.poly_currents import (
    poly_currents_reading,
    poly_currents_report_pb2,
)
from ic.ledare.signoff.report_files import (
    read_report,
    runfile,
    undeclared_outputs,
    write_report,
)
from ic.ledare.signoff.resistor_currents import (
    resistor_currents_reading,
    resistor_currents_report_pb2,
)
from ic.ledare.signoff.symmetry import mirror_rules
from ic.ledare.signoff.voltages import voltages_reading, voltages_report_pb2

# The keys of the checks that the symmetry test reads, in `known_violations`
# and `unchecked` (`CHECKS` in ic/ledare/listing.bzl): the parasitics that it
# compares with their mirror images' and the groups' parasitic rules but the
# drops, `symmetry`; and the groups' drops, `drops`, a check of their own,
# as they alone read a DC state, which a spec may refuse.
SYMMETRY = "symmetry"
DROPS = "drops"


def group_name(name: str) -> str:
    """The name of the group that `name` names, its members joined by "/"
    in any order (see `mirror_rules.group_name`), after the path of its instance
    and ":" for a group of a placed block: "X1:M2/M1" is "X1:M1/M2"."""
    path, colon, members = name.rpartition(":")
    return path + colon + mirror_rules.group_name(members.split("/"))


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
    group that isn't compared (of instances), that the block doesn't have,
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
        if rule == mirror_rules.DROPS:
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
        elif measured is None and rule not in mirror_rules.RULES:
            problems.append(
                f"{lists}, but {rule!r} is no parasitic rule of a group's (see "
                "mirror_rules.RULES, and matching_rules.RULES for the matching test's)"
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
            if rule.rule == mirror_rules.DROPS or (group.group, rule.rule) in listed:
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
    return next((rule for rule in group.rules if rule.rule == mirror_rules.DROPS), None)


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


def _describe(
    comparison: verification_pb2.MemberComparison, passive: bool = False
) -> str:
    """Two members compared, for people: MOSFETs, or resistors or
    capacitors (`passive`)."""
    c = comparison
    apart = abs(c.value - c.other_value)
    if not c.unit:
        # A resistor's or a capacitor's drops: the share of the voltage
        # across it that its wiring takes, negative where it takes some.
        return (
            f"{c.member}'s wiring moves its voltage by {c.value * 100:.4g} % and "
            f"{c.other}'s by {c.other_value * 100:.4g} %, {apart * 100:.3g} % "
            f"apart (limit {c.limit * 100:.3g} %)"
        )
    if c.unit == "V":
        return (
            f"{c.member} at {c.value * 1e6:.4g} uV and {c.other} at "
            f"{c.other_value * 1e6:.4g} uV on {c.net}, {apart * 1e6:.3g} uV apart "
            f"(limit {c.limit * 1e6:.3g} uV)"
        )
    end, per = ("other end", "unit") if passive else ("drain", "finger")
    return (
        f"{c.member}'s {end} {c.value:.4g} {c.unit} and {c.other}'s "
        f"{c.other_value:.4g} {c.unit} per {per} "
        f"to {c.net}, {apart:.3g} {c.unit} "
        f"apart (limit {c.limit:.3g} {c.unit})"
    )


def _describe_rule(rule: verification_pb2.ParasiticRule, no_drops: str = "") -> str:
    known = f"; known: {rule.known}" if rule.known else ""
    if rule.rule == mirror_rules.DROPS and no_drops:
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
    text += _describe(rule.worst, rule.passive)
    if rule.covered:
        text += f"; {rule.covered} more left to the pairs"
    if rule.unit_sigma:
        text += (
            f"; at {rule.finger_current * 1e6:.4g} uA per finger, two units "
            f"at least {rule.unit_sigma * 1e3:.3g} mV apart at one sigma (95 %)"
        )
    if rule.unit_spread:
        text += (
            f"; two units at least {rule.unit_spread * 100:.3g} % apart at one "
            "sigma (95 %)" + (f", {rule.resting}" if rule.resting else "")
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


def check_lvs(args: argparse.Namespace, outputs: Path) -> bool:
    report = read_report(verification_pb2.LvsReport, args.report)
    write_report(report, outputs / "lvs_report.txtpb")
    shutil.copyfile(runfile(args.netgen_report), outputs / "lvs.report")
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
    report = read_report(verification_pb2.SymmetryReport, args.report)
    problems = symmetry_problems(report, symmetry_listing(args.known, args.unchecked))
    write_report(report, outputs / "symmetry_report.txtpb")
    print(symmetry_summary(report))
    if problems:
        print("\nThe symmetry check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def _taken(args: argparse.Namespace, pdk: str) -> listing.Taken:
    """What the target takes of Ledare's estimates of the check's figures on
    `pdk`, as its arguments give it."""
    return listing.taken(
        args.declined_estimate, args.estimate_override, args.estimate_figure, pdk
    )


def check_matching(args: argparse.Namespace, outputs: Path) -> bool:
    """The matching test: the report that its action wrote, by the
    shortfalls that the block lists."""
    report = read_report(verification_pb2.MatchingReport, args.report)
    # Without the groups measured, as for fingers that can't be recognised,
    # what the block lists names nothing of the report, and the error alone
    # fails the test.
    taking: list[str] = []
    if not report.error:
        taking = matching_reading.as_taken(report, _taken(args, report.pdk))
        matching_reading.mark_known(report, matching_reading.known_rules(args.known))
    write_report(report, outputs / "matching_report.txtpb")
    print(matching_reading.summary(report))
    found = taking + matching_reading.problems(report)
    if found:
        print("\nThe matching check fails:")
        for problem in found:
            print(f"  {problem}")
    return not found


def check_electromigration(args: argparse.Namespace, outputs: Path) -> bool:
    """The electromigration test: the report that its action wrote, by the
    target's opt-out and the shortfalls that it and its children's list."""
    report = read_report(verification_pb2.ElectromigrationReport, args.report)
    taking = electromigration.as_taken(report, _taken(args, report.pdk))
    problems = taking + electromigration.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, electromigration.CHECK),
        electromigration.known_wires(args.known),
        electromigration.known_children(args.known_child),
    )
    write_report(report, outputs / "electromigration_report.txtpb")
    print(electromigration.summary(report))
    if problems:
        print("\nThe electromigration check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_voltages(args: argparse.Namespace, outputs: Path) -> bool:
    """The voltage test: the report that its action wrote, by the target's
    opt-out, its own figures for its devices' transients and the shortfalls
    that it lists."""
    report = read_report(voltages_report_pb2.VoltagesReport, args.report)
    known = pool_reading.known(args.known, voltages_reading.CHECK)
    taken = _taken(args, report.pdk)
    taking = voltages_reading.as_taken(report, taken)
    taking += voltages_reading.own_figures(
        report,
        listing.transient_figures(args.transient_figure).get(report.pdk, {}),
        taken,
    )
    problems = taking + voltages_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, voltages_reading.CHECK),
        known,
    )
    write_report(report, outputs / "voltages_report.txtpb")
    print(voltages_reading.summary(report))
    if problems:
        print("\nThe voltage check fails:")
        for problem in problems:
            print(f"  {problem}")
        listed = voltages_reading.to_list(report, known, taken)
        if listed:
            print(f"\n{listed}")
    return not problems


def check_resistor_currents(args: argparse.Namespace, outputs: Path) -> bool:
    """The resistor current test, or its guideline's, the current that the
    PDK prefers, by the command's name, the check's key: the report that its
    action wrote, by the target's opt-out and the shortfalls that it
    lists."""
    check = args.command
    report = read_report(
        resistor_currents_report_pb2.ResistorCurrentsReport, args.report
    )
    problems = resistor_currents_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, check),
        pool_reading.known(args.known, check),
        check,
    )
    write_report(report, outputs / f"{check}_report.txtpb")
    print(resistor_currents_reading.summary(report, check))
    if problems:
        print(f"\nThe {resistor_currents_reading.NAMES[check]} check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_high_voltage_wells(args: argparse.Namespace, outputs: Path) -> bool:
    """The high-voltage wells' test: the report that its action wrote, by
    the target's opt-out and the shortfalls that it lists."""
    report = read_report(
        high_voltage_wells_report_pb2.HighVoltageWellsReport, args.report
    )
    problems = high_voltage_wells_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, high_voltage_wells_reading.CHECK),
        pool_reading.known(args.known, high_voltage_wells_reading.CHECK),
    )
    write_report(report, outputs / "high_voltage_wells_report.txtpb")
    print(high_voltage_wells_reading.summary(report))
    if problems:
        print("\nThe high-voltage wells' check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_poly_currents(args: argparse.Namespace, outputs: Path) -> bool:
    """The poly current test, or its guideline's, narrow poly, by the
    command's name, the check's key: the report that its action wrote, by
    the target's opt-out, what it takes of Ledare's estimates of the
    check's figures, and the shortfalls that it lists."""
    check = args.command
    report = read_report(poly_currents_report_pb2.PolyCurrentsReport, args.report)
    taken = _taken(args, report.pdk)
    problems = poly_currents_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, check),
        pool_reading.known(args.known, check),
        check,
        taken,
    )
    write_report(report, outputs / f"{check}_report.txtpb")
    print(poly_currents_reading.summary(report, check))
    if problems:
        print(f"\nThe {poly_currents_reading.NAMES[check]} check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def check_hot_carriers(args: argparse.Namespace, outputs: Path) -> bool:
    """The hot carrier test: the report that its action wrote, by the
    target's opt-out, what it takes of Ledare's estimates of the check's
    figures, and the shortfalls that it lists."""
    check = hot_carriers_reading.CHECK
    report = read_report(hot_carriers_report_pb2.HotCarriersReport, args.report)
    known = pool_reading.known(args.known, check)
    problems = hot_carriers_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, check),
        known,
        _taken(args, report.pdk),
    )
    write_report(report, outputs / f"{check}_report.txtpb")
    print(hot_carriers_reading.summary(report))
    if problems:
        print(f"\nThe {hot_carriers_reading.NAME} check fails:")
        for problem in problems:
            print(f"  {problem}")
        listed = hot_carriers_reading.to_list(report, known)
        if listed:
            print(f"\n{listed}")
    return not problems


def check_diode_bias(args: argparse.Namespace, outputs: Path) -> bool:
    """The diode bias test: the report that its action wrote, by the
    target's opt-out, what it takes of Ledare's estimate of the figure, and
    the forward-biased diodes that it lists."""
    check = diode_bias_reading.CHECK
    report = read_report(diode_bias_report_pb2.DiodeBiasReport, args.report)
    problems = diode_bias_reading.judge(
        report,
        args.block,
        pool_reading.opted_out(args.unchecked, check),
        pool_reading.known(args.known, check),
        _taken(args, report.pdk),
    )
    write_report(report, outputs / f"{check}_report.txtpb")
    print(diode_bias_reading.summary(report))
    if problems:
        print("\nThe diode bias check fails:")
        for problem in problems:
            print(f"  {problem}")
    return not problems


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(
        description="Judges a check of a block's layout by its report."
    )
    commands = parser.add_subparsers(dest="command", required=True)
    lvs = commands.add_parser("lvs")
    symmetry = commands.add_parser("symmetry")
    matching = commands.add_parser("matching")
    electromigration_ = commands.add_parser("electromigration")
    voltages = commands.add_parser("voltages")
    resistor_currents = commands.add_parser("resistor_currents")
    preferred_resistor_currents = commands.add_parser("preferred_resistor_currents")
    high_voltage_wells = commands.add_parser("high_voltage_wells")
    poly_currents = commands.add_parser("poly_currents")
    narrow_poly = commands.add_parser("narrow_poly")
    hot_carriers = commands.add_parser("hot_carriers")
    diode_bias = commands.add_parser("diode_bias")
    for command in (
        lvs,
        symmetry,
        matching,
        electromigration_,
        voltages,
        resistor_currents,
        preferred_resistor_currents,
        high_voltage_wells,
        poly_currents,
        narrow_poly,
        hot_carriers,
        diode_bias,
    ):
        command.add_argument("--report", required=True)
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
    # What the target takes of Ledare's estimates of the check's figures.
    for taking in (
        matching,
        voltages,
        electromigration_,
        poly_currents,
        narrow_poly,
        hot_carriers,
        diode_bias,
    ):
        taking.add_argument(
            "--declined-estimate", action="append", default=[], help="<estimate>|<why>"
        )
        taking.add_argument(
            "--estimate-override",
            action="append",
            default=[],
            help="<pdk>|<estimate>|<why>",
        )
        taking.add_argument(
            "--estimate-figure",
            action="append",
            default=[],
            help="<pdk>|<estimate>|<figure>|<value>",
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
    # The target's own figures for its devices' transients, which are no
    # check's listing.
    voltages.add_argument(
        "--transient-figure",
        action="append",
        default=[],
        help="<pdk>|<class>|<peak>|<duty>|<why>",
    )
    for command, key, item in (
        (resistor_currents, "resistor_currents", "<resistor>|<at_most>"),
        (
            preferred_resistor_currents,
            "preferred_resistor_currents",
            "<resistor>|<at_most>",
        ),
        (high_voltage_wells, "high_voltage_wells", "<net>|"),
        (poly_currents, "poly_currents", "<net>|<at_most>"),
        (narrow_poly, "narrow_poly", "<net>|<at_most>"),
        (hot_carriers, "hot_carriers", "<device>: <finding>|<at_most>"),
        (diode_bias, "diode_bias", "<diode>|<at_most>"),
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
        "lvs": check_lvs,
        "symmetry": check_symmetry,
        "matching": check_matching,
        "electromigration": check_electromigration,
        "voltages": check_voltages,
        "resistor_currents": check_resistor_currents,
        "preferred_resistor_currents": check_resistor_currents,
        "high_voltage_wells": check_high_voltage_wells,
        "poly_currents": check_poly_currents,
        "narrow_poly": check_poly_currents,
        "hot_carriers": check_hot_carriers,
        "diode_bias": check_diode_bias,
    }
    return 0 if check[args.command](args, undeclared_outputs()) else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
