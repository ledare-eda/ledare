"""The tests of a block's layout's checks: each reads the report that its
check's action wrote and judges it by what the block lists, in a program
of its own, which no action's program contains, so that an edit of how a
test judges reruns tests alone (decisions/verification.md, "No action's
program contains a test's judging code"). The tests whose verdicts read
the PDK's sign-off answers, DRC's and the sign-off checks', run
ledare/signoff/answers_reading.py instead, which this program doesn't
contain, so that a new hazard reruns none of these tests.

    reading lvs --report=<rlocation> --netgen_report=<rlocation>
    reading symmetry --report=<rlocation>
        [--listed=symmetry|<rlocation>] [--listed=drops|<rlocation>]
    reading matching --report=<rlocation>
        [--listed=matching|<rlocation>]
    reading electromigration --report=<rlocation> --block=<label>
        [--listed=electromigration|<rlocation>]
        [--listed-child=<target>|electromigration|<rlocation> ...]
    reading voltages --report=<rlocation> --block=<label>
        [--listed=voltages|<rlocation>]
        [--transient-figure=<pdk>|<class>|<peak>|<duty>|<why> ...]
    reading resistor_currents --report=<rlocation> --block=<label>
        [--listed=resistor_currents|<rlocation>]
    reading preferred_resistor_currents --report=<rlocation> --block=<label>
        [--listed=preferred_resistor_currents|<rlocation>]
    reading high_voltage_wells --report=<rlocation> --block=<label>
        [--listed=high_voltage_wells|<rlocation>]
    reading poly_currents --report=<rlocation> --block=<label>
        [--listed=poly_currents|<rlocation>]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading narrow_poly --report=<rlocation> --block=<label>
        [--listed=narrow_poly|<rlocation>]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading hot_carriers --report=<rlocation> --block=<label>
        [--listed=hot_carriers|<rlocation>]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]
    reading diode_bias --report=<rlocation> --block=<label>
        [--listed=diode_bias|<rlocation>]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]
        [--estimate-figure=<pdk>|<estimate>|<figure>|<value> ...]

`lvs` reads the report of LVS (ledare/signoff/lvs/lvs.py). Each other test
judges its report by what the target lists in its exceptions file, passed as
extracted `CheckExceptions` binaries (`--listed`, and `--listed-child` for
electromigration's children; ledare/listing.py), each item as the test's
failures name it, a group by its members joined by "/" in any order. `symmetry` reads two checks: `symmetry`, the parasitics that
differ from their mirror images', "capacitance between M1.d and vss", and
the groups' parasitic rules but the drops, "M1/M2: same coupling"; and
`drops`, the groups whose drops fall short or aren't measured, "M1/M2",
which a target whose spec declares no DC state opts out of
(`symmetry_problems`). `matching` reads `matching`, a group's geometric
rules, "M1/M2: dummies" (ledare/signoff/matching/matching_reading.py).
`electromigration` judges the electromigration check's report
(ledare/signoff/electromigration/report.py) by what the target and its
children list for the check. `voltages` judges the voltage check's report
(ledare/signoff/voltages/voltages_reading.py) by what the target lists
for it, a device and a quantity, "M3: V_GS", or a class and its supply,
"core: supply", and by its own figures for its devices' transients, by
class, in place of the figures that hold them at DC. `resistor_currents`
judges the resistor current check's report
(ledare/signoff/resistor_currents/resistor_currents_reading.py) by what the
target lists for it, a resistor, "R1", and `preferred_resistor_currents`
its guideline's, the current that the PDK prefers, alike, and
`high_voltage_wells` the high-voltage wells' check's
(ledare/signoff/high_voltage_wells/high_voltage_wells_reading.py), a net, "vdd".
`poly_currents` judges the poly current check's report
(ledare/signoff/poly_currents/poly_currents_reading.py) by what the target
lists for it, a net, "vdd", and `narrow_poly` its guideline's, a run of
poly narrower than a width whose DC drop is critical, alike, each by what
the target takes of Ledare's estimates of the check's figures.
`hot_carriers` judges the hot carrier check's report
(ledare/signoff/hot_carriers/hot_carriers_reading.py) by what the target
lists for it, a device and a finding, "M3: V_DS", and by what it takes of
Ledare's estimates of the check's figures. `diode_bias` judges the diode
bias check's report (ledare/signoff/diode_bias/diode_bias_reading.py) by
what the target lists for it, a diode, "X1:D1", and by what it takes of
Ledare's estimate of the voltage check's figure that holds it.
Each prints what its report says, and writes it as textproto to Bazel's
undeclared outputs, with netgen's LVS report, and fails if the layout
doesn't pass. The symmetry test's verdict and summary, and LVS's words, are
the crate `layout_reading`'s (layout_reading.rs), through its binding,
`ledare.signoff._layout_reading`, which this module gives until the tests'
program is Rust (proposals/layout_in_rust.md, step 16i-15): a report goes
to it as the bytes of its known fields, a str as its code points, and the
marks of the verdict come back in the Python's order, which this module
makes on the caller's message.

The tests of `lvs`, `electromigration`, `poly_currents`, `narrow_poly` and
`hot_carriers` run the tests' Rust program instead
(ledare/signoff/reading_tests, proposals/layout_in_rust.md, step 16i-11),
which reads their command lines as this module's parser reads them; this
module keeps their commands until 16i-15 deletes it.

The tests name their files by their paths in the runfiles
(report_files.py). An argument `@<rlocation>` is a file of arguments, one
a line, named by its path in the runfiles: the tests get all of theirs
so, the command's name first, from the file that a rule of
ledare/ledare.bzl writes from the reports' providers and the block's
LedareBlockInfo.
"""

from __future__ import annotations

import argparse
import shutil
import sys
from collections.abc import Mapping, Sequence
from dataclasses import dataclass, field
from pathlib import Path

from ledare import arguments, listing
from ledare.signoff import _layout_reading, pool_reading, verification_pb2
from ledare.signoff.diode_bias import diode_bias_reading, diode_bias_report_pb2
from ledare.signoff.electromigration import report as electromigration
from ledare.signoff.high_voltage_wells import (
    high_voltage_wells_reading,
    high_voltage_wells_report_pb2,
)
from ledare.signoff.hot_carriers import hot_carriers_reading, hot_carriers_report_pb2
from ledare.signoff.matching import matching_reading
from ledare.signoff.poly_currents import (
    poly_currents_reading,
    poly_currents_report_pb2,
)
from ledare.signoff.report_files import (
    read_report,
    runfile,
    undeclared_outputs,
    write_report,
)
from ledare.signoff.resistor_currents import (
    resistor_currents_reading,
    resistor_currents_report_pb2,
)
from ledare.signoff.voltages import voltages_reading, voltages_report_pb2

# The keys of the checks that the symmetry test reads, in `known_violations`
# and `unchecked` (`CHECKS` in ledare/listing.bzl): the parasitics that it
# compares with their mirror images' and the groups' parasitic rules but the
# drops, `symmetry`; and the groups' drops, `drops`, a check of their own,
# as they alone read a DC state, which a spec may refuse.
SYMMETRY = "symmetry"
DROPS = "drops"


def _code(text: str) -> bytes:
    """`text`'s code points, as the binding takes a str."""
    return text.encode("utf-8", "surrogatepass")


def _marked(report: verification_pb2.SymmetryReport, marks: Sequence[tuple]) -> None:
    """Makes the crate's marks of the symmetry verdict on `report`, one at
    a time, in the order that the Python made them: a parasitic's entry, a
    group's rule's or drops' entry, and the drops' opt-out."""
    for mark in marks:
        kind = mark[0]
        if kind == "mismatch":
            _, at, why = mark
            report.mismatches[at].known = why
        elif kind == "rule":
            _, group, rule, why = mark
            report.groups[group].rules[rule].known = why
        else:
            report.drops_unchecked = mark[1]


def _judged(
    report: verification_pb2.SymmetryReport,
    found: tuple[list[str], list[tuple], str | None],
) -> list[str]:
    """The crate's problems, its marks made on `report`, then the
    ValueError that it says the Python raised after them."""
    problems, marks, refused = found
    _marked(report, marks)
    if refused is not None:
        raise ValueError(refused)
    return problems


def group_name(name: str) -> str:
    """The name of the group that `name` names, its members joined by "/"
    in any order (see `mirror_rules.group_name`), after the path of its instance
    and ":" for a group of a placed block: "X1:M2/M1" is "X1:M1/M2"."""
    named, refused = _layout_reading.group_name(_code(name))
    if refused is not None:
        raise ValueError(refused)
    assert named is not None
    return named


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


def symmetry_listing_of(
    symmetry_entries: Mapping[str, listing.Entry],
    drops_entries: Mapping[str, listing.Entry],
    no_drops: str,
) -> SymmetryListing:
    """Build a `SymmetryListing` from already-parsed `symmetry` and `drops`
    entries and `drops` opt-out reason: an item of `symmetry` that names a
    group and a rule, "M2/M1: same coupling", is a rule's, any other a
    parasitic's. Raises ValueError for a group's rule or drops listed
    twice, in two orders of its members."""
    found, refused = _layout_reading.listing_of(
        [(_code(item), _code(entry.why)) for item, entry in symmetry_entries.items()],
        [(_code(item), _code(entry.why)) for item, entry in drops_entries.items()],
    )
    if refused is not None:
        raise ValueError(refused)
    assert found is not None
    parasitics, rules, drops = found
    return SymmetryListing(dict(parasitics), dict(rules), dict(drops), no_drops)


def symmetry_listing(listed: Sequence[str]) -> SymmetryListing:
    """What the target lists for the symmetry test, from `--listed` files
    (ledare/listing.py), a group named by its members in any order. Raises
    ValueError for one group listed twice in two orders, as "M1/M2" and
    "M2/M1"."""
    listed_entries, listed_unchecked = listing.listed(listed, (SYMMETRY, DROPS))
    if SYMMETRY in listed_unchecked:
        raise ValueError(f"--listed names {SYMMETRY} unchecked")
    return symmetry_listing_of(
        listed_entries[SYMMETRY],
        listed_entries[DROPS],
        listed_unchecked.get(DROPS, ""),
    )


def parasitic_problems(
    report: verification_pb2.SymmetryReport, listed: Mapping[str, str]
) -> list[str]:
    """What fails the comparison of `report`'s parasitics with their mirror
    images', by those that `listed` accepts, by their names in the report:
    one that differs and isn't listed, and a listed one that doesn't differ
    or that the check doesn't compare. Marks each listed one in `report`
    with why."""
    return _judged(
        report,
        _layout_reading.parasitic_problems(
            listing.known_fields(report),
            [(_code(name), _code(why)) for name, why in listed.items()],
        ),
    )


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
    return _judged(
        report,
        _layout_reading.rule_problems(
            listing.known_fields(report),
            [
                ((_code(group), _code(rule)), _code(why))
                for (group, rule), why in listed.items()
            ],
        ),
    )


def drops_opt_out_problem(
    report: verification_pb2.SymmetryReport, no_drops: str
) -> str | None:
    """What is wrong with why the target's `unchecked` says that the drops
    have nothing to read, `no_drops` ("" where it doesn't name them), given
    what the block's spec declares, as `report` says (`typical_state`,
    `no_operating_point`; symmetry_report.rs): the check needs it where
    a group asks for the drops and the spec declares no DC state, or the
    block has no spec, and refuses it where the spec declares one, or no
    group asks for them, so that it can't go stale. Its advice holds for
    an exceptions file that several targets share, where an entry without
    `target` is each of theirs: the entry that it gives names the target,
    which the report doesn't name, and the one that it would have removed
    may stay for the others."""
    return _layout_reading.drops_opt_out_problem(
        listing.known_fields(report), _code(no_drops)
    )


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
    return _judged(
        report,
        _layout_reading.drops_problems(
            listing.known_fields(report),
            [(_code(group), _code(why)) for group, why in listed.items()],
            _code(no_drops),
        ),
    )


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
    return [
        group.rules[at]
        for at in _layout_reading.measured_rules(listing.known_fields(group))
    ]


def _describe(
    comparison: verification_pb2.MemberComparison, passive: bool = False
) -> str:
    """Two members compared, for people: MOSFETs, or resistors or
    capacitors (`passive`, read by its truth, as the binding takes a
    bool)."""
    return _layout_reading.describe(listing.known_fields(comparison), bool(passive))


def symmetry_summary(report: verification_pb2.SymmetryReport) -> str:
    """What `report` says, for people: how many parasitics differ from
    their mirror images', which, or where none does, the one nearest its
    limit, and the nets that weren't compared; and what the matched groups'
    members fall short of. Raises ZeroDivisionError of a comparison of a
    limit of nought, by which it finds the one nearest its limit."""
    words = _layout_reading.summary(listing.known_fields(report))
    if words is None:
        raise ZeroDivisionError("float division by zero")
    return words


def check_lvs(args: argparse.Namespace, outputs: Path) -> bool:
    report = read_report(verification_pb2.LvsReport, args.report)
    write_report(report, outputs / "lvs_report.txtpb")
    shutil.copyfile(runfile(args.netgen_report), outputs / "lvs.report")
    lines, passed = _layout_reading.lvs_lines(listing.known_fields(report))
    for line in lines:
        print(line)
    return passed


def check_symmetry(args: argparse.Namespace, outputs: Path) -> bool:
    """The symmetry test: the report that its action wrote, by what the
    target lists for `symmetry` and `drops`, and its opt-out of the
    drops."""
    report = read_report(verification_pb2.SymmetryReport, args.report)
    problems = symmetry_problems(report, symmetry_listing(args.listed))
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
        matching_reading.mark_known(
            report,
            matching_reading.known_rules(args.listed),
        )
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
    entries, no_check = pool_reading.read(args.listed, electromigration.CHECK)
    problems = taking + electromigration.judge(
        report,
        args.block,
        no_check,
        electromigration.wires_of(entries),
        electromigration.known_children(args.listed_child),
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
    measured = read_report(voltages_report_pb2.VoltagesReport, args.report)
    known, no_check = pool_reading.read(args.listed, voltages_reading.CHECK)
    taken = _taken(args, measured.pdk)
    held = voltages_reading.hold(
        measured,
        taken,
        listing.transient_figures(args.transient_figure).get(measured.pdk, {}),
    )
    report = held.report
    problems = held.problems + voltages_reading.judge(
        report,
        args.block,
        no_check,
        known,
    )
    write_report(report, outputs / "voltages_report.txtpb")
    print(voltages_reading.summary(report))
    if problems:
        print("\nThe voltage check fails:")
        for problem in problems:
            print(f"  {problem}")
        listed = voltages_reading.to_list(
            report, known, taken, target=args.block.rpartition(":")[2]
        )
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
    known, no_check = pool_reading.read(args.listed, check)
    problems = resistor_currents_reading.judge(
        report,
        args.block,
        no_check,
        known,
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
    known, no_check = pool_reading.read(args.listed, high_voltage_wells_reading.CHECK)
    problems = high_voltage_wells_reading.judge(
        report,
        args.block,
        no_check,
        known,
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
    known, no_check = pool_reading.read(args.listed, check)
    problems = poly_currents_reading.judge(
        report,
        args.block,
        no_check,
        known,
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
    known, no_check = pool_reading.read(args.listed, check)
    problems = hot_carriers_reading.judge(
        report,
        args.block,
        no_check,
        known,
        _taken(args, report.pdk),
    )
    write_report(report, outputs / f"{check}_report.txtpb")
    print(hot_carriers_reading.summary(report))
    if problems:
        print(f"\nThe {hot_carriers_reading.NAME} check fails:")
        for problem in problems:
            print(f"  {problem}")
        listed = hot_carriers_reading.to_list(
            report, known, target=args.block.rpartition(":")[2]
        )
        if listed:
            print(f"\n{listed}")
    return not problems


def check_diode_bias(args: argparse.Namespace, outputs: Path) -> bool:
    """The diode bias test: the report that its action wrote, by the
    target's opt-out, what it takes of Ledare's estimate of the figure, and
    the forward-biased diodes that it lists."""
    check = diode_bias_reading.CHECK
    report = read_report(diode_bias_report_pb2.DiodeBiasReport, args.report)
    known, no_check = pool_reading.read(args.listed, check)
    problems = diode_bias_reading.judge(
        report,
        args.block,
        no_check,
        known,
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
    symmetry.add_argument("--listed", action="append", default=[])
    matching.add_argument("--listed", action="append", default=[])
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
    electromigration_.add_argument("--listed", action="append", default=[])
    electromigration_.add_argument("--listed-child", action="append", default=[])
    voltages.add_argument("--block", required=True)
    voltages.add_argument("--listed", action="append", default=[])
    # The target's own figures for its devices' transients, which are no
    # check's listing.
    voltages.add_argument(
        "--transient-figure",
        action="append",
        default=[],
        help="<pdk>|<class>|<peak>|<duty>|<why>",
    )
    for command in (
        resistor_currents,
        preferred_resistor_currents,
        high_voltage_wells,
        poly_currents,
        narrow_poly,
        hot_carriers,
        diode_bias,
    ):
        command.add_argument("--block", required=True)
        command.add_argument("--listed", action="append", default=[])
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
