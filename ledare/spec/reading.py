# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reading a spec check's reports: the spec test, which judges a check by
them, and what describes and combines them for it and for the datasheet.

A check of a block against its spec, before layout or after it, is a build
action per shard (`<check>_report`; see ledare/spec/report.bzl), which
writes a SpecReport textproto whether or not the block meets its spec. The
check's test, `<block>_<pdk>` or `<block>_<pdk>_postlayout`, is this
module's main, which reads them: it prints the worst evaluation of each
expectation, then every failed measurement with its condition, value and
limit, and every error, and fails if there is any, but, after layout, an
expectation that the target lists for `postlayout` in its
`known_violations`, which must fall short (`problems`). It fails, too,
where the target declines one of Ledare's estimates, or gives its own
figure for one, that nothing in it rests on, or gives the estimate's own
figure, as the reports record them (`estimate_problems`); the reasons,
which no report carries, it prints with what they say.

Usage (see ledare/ledare.bzl):

    reading <report's rlocation> ... [--test=method ...]
        [--listed=postlayout|<rlocation> ...]
        [--estimates=<pdk>|<rlocation> ...]

A report is named by its path in the runfiles, or by a path; an argument
`@<rlocation>` is a file of arguments, one a line, as the test gets its
reports and what its target lists (ledare/arguments.py). An
item is a test of the spec, its method without `test_`, and an
expectation, "delay: energy", as the qualification table names its rows,
over all its conditions. A test that a check before layout leaves out, as
it needs the drawn layout (`SpecReport.left_to_layout`), it prints on a
line of its own, Unchecked, and passes, promising no check after layout,
which a target that draws no layout lacks.
`--test`, which can be repeated (`bazel test ...
--test_arg=--test=test_offset`), judges only those of the spec's methods,
and the target's entries of them, from reports that hold all of them, and
the check's own errors (`reports.CHECKS`) whichever it selects. A check
that the spec's `run_only` marks narrow (`SpecReport.run_only`) fails
whatever its marked tests found, after its verdict of them, so that a
reading is never taken for the whole spec's.

The words in which the test and the tables describe a report, and the merge
of a check's shards, are the expectation core's, in Rust (ledare/spec/words.rs,
merges.rs), which a report reaches as its bytes; reading the files and the
arguments, and the test's verdict, are this module's. The runner doesn't
import this module, so that a change to how a report is read or printed
reruns no planning action.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path
from typing import Protocol

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import arguments
from ledare.quantity import quantity
from ledare.signoff.reading_tests import arguments as listed_arguments
from ledare.spec import _reading, measurement_pb2, spec_report_pb2
from ledare.spec import reports as reports_lib
from ledare.spec.reports import CHECKS

# The key of the spec after layout in `known_violations` (`CHECKS` in
# ledare/listing.bzl).
POSTLAYOUT = "postlayout"


def describe_value(measurement: measurement_pb2.Measurement) -> str:
    """A measurement's value with its unit; of a statistic of samples, that
    it is a bound and what the estimate is; and of several values, which
    one it is: "0.0169 V (the 95% bound of 50 samples' estimate 0.01407
    V; the worst of 8, at [3])". The expectation core writes it
    (ledare/spec/words.rs), as each word that follows."""
    return _reading.describe_value(measurement.SerializeToString())


def describe_margin(measurement: measurement_pb2.Measurement) -> str:
    """A measurement's margin, as the spec test prints the worst's: its
    relative margin, "+12.5%", or, where it records none
    (`no_relative_margin`), as of a level or degC, its margin in the unit
    of its limit's differences, "+3.2 dB" (`quantity.difference_unit`)."""
    return _reading.describe_margin(
        measurement.SerializeToString(), quantity.QuantityError
    )


def describe_limit(limit: measurement_pb2.Limit) -> str:
    """A limit's bounds: ">= 1", "<= 2", "in [1, 2]"."""
    return _reading.describe_limit(limit.SerializeToString())


def describe_condition(condition: measurement_pb2.Condition) -> str:
    """A condition as a report records it: "ss, 125 °C, vdd 1.62 V,
    iin=2e-05 A", its block-specific dimensions each in the unit that the
    report records, no unit of a number's, `1` ("vcm=0.5"), with its
    passive corner where it isn't the typical one ("ss, passives hl, ..."),
    and its Monte Carlo sample's number, if any. As a spec's condition
    prints (`conditions.Condition.describe`)."""
    return _reading.describe_condition(
        condition.SerializeToString(), quantity.QuantityError
    )


def describe_supply_cap(report: spec_report_pb2.SpecReport) -> str | None:
    """The cap on the supplies that `report`'s tests and its measurements'
    own conditions state, and the tests and measurements whose supplies it
    lowered, as the qualification table and the spec test
    say it: "On sky130A, a supply above 1.95 V, 1.083 of the core devices'
    nominal 1.8 V, is capped there, the highest that sky130A's voltage
    figures allow them, where its models of them are valid (<source>): delay
    and static_levels state 1.1 of nominal."; None where the cap lowers no
    test's supply and no measurement's own."""
    return _reading.describe_supply_cap(report.SerializeToString())


def describe_supply_caps(
    reports: Sequence[spec_report_pb2.SpecReport],
) -> list[str]:
    """The cap on the supplies of each PDK of `reports`, as
    `describe_supply_cap` says it, of the capped tests and measurements of
    all its reports, before and after layout, each once: a sentence a PDK
    whose cap lowers a test's supply or a measurement's own. The expectation core merges them
    (ledare/spec/words.rs, `describe_supply_caps`)."""
    return _reading.describe_supply_caps(
        [report.SerializeToString() for report in reports]
    )


def resting(chosen: spec_report_pb2.ChosenMismatch) -> str:
    """A mismatch of Ledare's choosing that a result rests on, in the words
    of how far to trust it, as the sign-off table's spec line says it after
    its rating: "with Ledare's estimated resistor mismatch"; where the block
    gives its own figure in its place, "with the block's own resistor
    mismatch, in place of Ledare's estimate", and where it declines it,
    "without Ledare's estimated resistor mismatch"; or of Ledare's reading
    of the PDK's documented matching, "with the `mim` mismatch that Ledare
    reads from the PDK's documented matching"."""
    return _reading.resting(chosen.SerializeToString())


def describe_chosen(
    report: spec_report_pb2.SpecReport,
    reasons: Mapping[str, str] = {},
    swept: Collection[str] = (),
) -> list[str]:
    """Each mismatch of Ledare's choosing that `report`'s Monte Carlo tests
    rest on, a sentence each, with the tests, as the spec test, the
    qualification table and a sweep's table say it: "On gf180mcuD, the
    Monte Carlo tests' samples vary `poly_high` by Ledare's estimated
    resistor mismatch, 3.47 % µm (another PDK's figure: SKY130's res_high_po
    and res_xhigh_po), as <what the PDK publishes of it>: offset."; or of
    Ledare's reading of the PDK's documented matching, "... vary `mim` by
    the mismatch that Ledare reads from the PDK's documented matching,
    5.27 % µm, as the PDK's models draw none: mismatch.". An estimate that
    the block declines or gives its own figure for says so, and whose call
    it is: its exceptions file's, with its reason where `reasons` gives it, by
    the estimate's name, or of those that `swept` names, a sweep's file's,
    which gives none: "... leave `poly_high` at nominal, declining Ledare's
    estimated resistor mismatch, 3.47 % µm (...): offset. Its exceptions
    file declines it: <why>."."""
    return _reading.describe_chosen(
        report.SerializeToString(), dict(reasons), set(swept)
    )


def describe_stressed(
    report: spec_report_pb2.SpecReport,
    reasons: Mapping[str, str] = {},
    swept: Collection[str] = (),
    counted: bool = True,
) -> list[str]:
    """Each of Ledare's estimates of a finger's stress that `report`'s
    extracted fingers take, a sentence each, as the spec test and a
    sweep's table say it: "On gf180mcuD, after layout, 6 extracted fingers
    take Ledare's rough estimate of the diffusion's stress (another PDK's
    figure: SKY130's coefficients), as <what the PDK publishes of it>.";
    where the block declines it, "... 6 extracted fingers are left without
    Ledare's roughly estimated diffusion's stress (...). Its exceptions
    file declines it: <why>."; where it scales it, "... 6 extracted fingers
    take the block's own diffusion's stress, 0.5 times the coefficients of
    Ledare's rough estimate (...). Its exceptions file gives that scale:
    <why>."; with whose call it is, as `describe_chosen` says it. Without
    `counted`, as a sweep's table says it of variants of other fingers,
    "its extracted fingers" in place of how many."""
    return _reading.describe_stressed(
        report.SerializeToString(), dict(reasons), set(swept), counted
    )


def estimate_problems(report: spec_report_pb2.SpecReport) -> list[str]:
    """What fails `report` of what its target takes of Ledare's estimates,
    as the report records it (`ChosenMismatch`): an estimate that it
    declines, or gives its own figure for, that nothing in it rests on, no
    Monte Carlo test's samples having a unit of its cell, so that neither
    can go stale (decisions/signoff.md, "A check's accepted shortfalls
    are entries of `known_violations`, ..."); and its own figure where it
    is the estimate's; and likewise of an estimate of a finger's stress
    that it declines or scales, that no extracted finger is of its classes
    (`ChosenStress`), or its scale, where it is the estimate's own, 1; and
    of every estimate of a finger's stress, a session of the check that
    simulates an extracted MOSFET instance at another scale than the
    block's choice gives, 0 where it declines it, its own where it gives
    one, else 1, or without a scale, as the netlister wrote them
    (`ChosenStress.scales`); and what ngspice simulated of it, as the
    sessions read it back from ngspice's state (`read_back_*`,
    ledare/sim/readback.py), which decides: a session that read nothing
    back, each problem that the read-backs found, a scale that ngspice's
    delvto shows other than the choice's, and extracted fingers of which
    ngspice shifted none."""
    return _reading.estimate_problems(report.SerializeToString())


# What a target's spec checks leave out, by the key of its `unsimulated`
# (ledare/listing.bzl's UNSIMULATED, as :unsimulated_kinds_test checks,
# and the runner's), as the tables name the tests that
# declare a measurement of that kind: the expectation core's words
# (ledare/spec/words.rs).
UNSIMULATED = dict(_reading.unsimulated_kinds())


def unsimulated(lines: Sequence[str]) -> dict[str, str]:
    """What a target's spec checks leave out, from its `--unsimulated`
    lines, "<kind>|<why>" (`unsimulated_arguments` in ledare/listing.bzl):
    why, by kind. Raises ValueError for a line of no kind of `UNSIMULATED`,
    or without why."""
    found: dict[str, str] = {}
    for line in lines:
        kind, separator, why = line.partition("|")
        if kind not in UNSIMULATED or not separator or not why.strip():
            raise ValueError(
                f"--unsimulated={line} isn't <kind>|<why>, of a kind of "
                f"{', '.join(sorted(UNSIMULATED))}"
            )
        found[kind] = why
    return found


def describe_unsimulated(left_out: Mapping[str, str]) -> list[str]:
    """What the spec checks leave out, `left_out` as `unsimulated` gives it,
    a sentence a reason, as the qualification and sign-off tables say it:
    "Its tests of Monte Carlo samples and under the gradients across the die
    aren't simulated, as its BUILD.bazel lists: <why>"."""
    return _reading.describe_unsimulated(list(left_out.items()))


def describe_extractions(report: spec_report_pb2.SpecReport) -> str | None:
    """The blocks below `report`'s whose extractions its simulations have, by
    its target's `pex_overrides`, with how much of each one's wiring; None of
    a target without them."""
    return _reading.describe_extractions(report.SerializeToString())


def describe_left_to_layout(report: spec_report_pb2.SpecReport) -> list[str]:
    """Each test that `report`, of a check before layout, leaves out, as it
    needs the drawn layout, a line each, as the spec test prints it and the
    tables say it: "test_area needs the drawn layout, which a check before
    layout doesn't read: it reads the drawn cell's size, layout().area or
    layout().width". The expectation core writes it
    (ledare/spec/words.rs)."""
    return _reading.describe_left_to_layout(report.SerializeToString())


def describe_postlayout_subsets(report: spec_report_pb2.SpecReport) -> list[str]:
    """Each test of `report` whose post-layout check ran a stated subset of
    its pre-layout conditions or fewer Monte Carlo samples, a line each,
    with counts and the spec's stated reason."""
    return _reading.describe_postlayout_subsets(report.SerializeToString())


def merge(
    reports: Sequence[spec_report_pb2.SpecReport],
) -> list[spec_report_pb2.SpecReport]:
    """The reports of each check, its shards' combined, without losing any
    shard's worst case or count: one report per block, PDK, module and
    netlist. Each expectation's summary is that of all its shards: of
    their measurements where every shard holds them, as every report that
    a check writes does, so that its worst is ranked by margin where any
    measurement records no relative margin; else of their summaries,
    exactly, or a ValueError where they can't give the worst of all,
    whatever the shards' order. A label recorded in more than one unit has
    no summary but its error, once (`reports.unit_problems`), however its
    shards came. The expectation core merges them (ledare/spec/merges.rs),
    each report crossing as its bytes."""
    merged = _reading.merge([report.SerializeToString() for report in reports])
    return [spec_report_pb2.SpecReport.FromString(report) for report in merged]


def failures(report: spec_report_pb2.SpecReport) -> list[str]:
    """What fails in `report`: each failed measurement, with its condition,
    value and limit, then each error, with its message."""
    return _reading.failures(report.SerializeToString(), quantity.QuantityError)


def item(test: str, label: str) -> str:
    """An expectation as `known_violations` lists it for `postlayout`, and
    the qualification table names its row: its test, the spec's method
    without `test_`, and its label, "delay: energy"."""
    return _reading.item(test, label)


class _Listed(Protocol):
    """An entry of what a block lists: why it accepts the shortfall, as the
    tests' program's `reading arguments` reads it (listed_arguments.Entry)
    and the sign-off table's listing gives it."""

    @property
    def why(self) -> str: ...


def expectations_of(entries: Mapping[str, _Listed]) -> dict[tuple[str, str], str]:
    """Post-layout entries, by item, mapped to `("test_" + test, label): why`."""
    listed: dict[tuple[str, str], str] = {}
    for named, entry in entries.items():
        test, separator, label = named.partition(": ")
        if not separator:
            raise ValueError(
                f"{POSTLAYOUT} item {named!r} isn't a test and an expectation, "
                '"delay: energy"'
            )
        listed[("test_" + test, label)] = entry.why
    return listed


def known_expectations(listed: Sequence[str]) -> dict[tuple[str, str], str]:
    """What the target lists for `postlayout`, from `--listed` files, as the
    tests' program reads them (`reading arguments`,
    signoff/reading_tests/arguments.py): why it accepts each expectation's
    shortfall, by the spec's method, `test_` and the test, and the
    expectation's label."""
    return expectations_of(
        listed_arguments.listed_entries(listed, (POSTLAYOUT,))[POSTLAYOUT]
    )


def what_is_listed(
    listed: Sequence[str], taken: Sequence[str]
) -> tuple[
    dict[tuple[str, str], str], dict[str, dict[str, str]], dict[str, dict[str, str]]
]:
    """What the target lists for `postlayout` (`known_expectations`), then
    its declines and its overrides, by PDK, then estimate, of its
    extraction's files of them (`--estimates`), read in one run of the
    tests' program, each refused in that order."""
    given = listed_arguments.listing_of(
        listed=listed,
        checks=(POSTLAYOUT,),
        taken=taken,
        checked=lambda entries: expectations_of(entries[POSTLAYOUT]),
    )
    return expectations_of(given.entries[POSTLAYOUT]), given.declined, given.overridden


def problems(
    report: spec_report_pb2.SpecReport,
    listed: Mapping[tuple[str, str], str],
    tests: Collection[str] = (),
) -> list[str]:
    """What fails `report`, a check's merged and summarized, by the
    expectations whose shortfalls its target accepts, `listed` (as
    `known_expectations` gives them), only of a report after layout: each
    failed measurement of an expectation that it doesn't list, with its
    condition, value and limit, and the expectation as an item, which an
    author copies; each error, which no entry accepts; and a listed
    expectation that meets its limit at every condition, or that the spec
    doesn't have. With `tests`, the methods that the test selects, only
    their entries are judged."""
    return _reading.problems(
        report.SerializeToString(),
        list(listed.items()),
        list(tests),
        quantity.QuantityError,
    )


def print_summary(
    report: spec_report_pb2.SpecReport,
    listed: Mapping[tuple[str, str], str] = {},
    reasons: Mapping[str, str] = {},
) -> None:
    """Prints the spec test's summary of `report`: its block, PDK and
    module, and whether after layout; the cap on its supplies, and the
    mismatches and the stress of Ledare's choosing that it rests on; each
    expectation's worst, with its limit and margin, and why the target
    accepts its shortfall, where `listed` says; and the last line of each
    error's message. Each line is printed as it is made."""
    _reading.print_summary(
        report.SerializeToString(),
        list(listed.items()),
        dict(reasons),
        quantity.QuantityError,
        print,
    )


def read(paths: Sequence[str]) -> list[spec_report_pb2.SpecReport]:
    """The reports at `paths`, each its path in the runfiles or a path."""
    files = runfiles.Create()
    reports = []
    for path in paths:
        located = files.Rlocation(path) if files is not None else None
        reports.append(
            text_format.Parse(
                Path(located or path).read_text(), spec_report_pb2.SpecReport()
            )
        )
    return reports


def select(
    report: spec_report_pb2.SpecReport, tests: Sequence[str]
) -> spec_report_pb2.SpecReport:
    """`report` with only the results of `tests`, of those that it leaves
    out as they need the drawn layout only `tests`' (`left_to_layout`), and
    the check's own errors (`reports.CHECKS`), which are of no method."""
    chosen = spec_report_pb2.SpecReport()
    chosen.CopyFrom(report)
    del chosen.measurements[:]
    del chosen.errors[:]
    del chosen.left_to_layout[:]
    del chosen.postlayout_subsets[:]
    chosen.measurements.extend(m for m in report.measurements if m.test in tests)
    chosen.errors.extend(
        e for e in report.errors if e.test in tests or e.test in CHECKS
    )
    chosen.left_to_layout.extend(
        left for left in report.left_to_layout if left.test in tests
    )
    chosen.postlayout_subsets.extend(
        subset for subset in report.postlayout_subsets if subset.test in tests
    )
    return chosen


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument("--listed", action="append", default=[])
    parser.add_argument(
        "--estimates", action="append", default=[], help="<pdk>|<rlocation>"
    )
    args = arguments.parse(parser, argv)
    listed, declined, overridden = what_is_listed(args.listed, args.estimates)
    checks = merge(read(args.reports))
    if len(checks) != 1:
        print(
            "the reports are of more than one check: "
            + "; ".join(f"{r.block} on {r.pdk}, {r.module}" for r in checks),
            file=sys.stderr,
        )
        return 1
    (report,) = checks
    whole = report
    if args.test:
        known = (
            {m.test for m in report.measurements}
            | {e.test for e in report.errors if e.test not in CHECKS}
            | {left.test for left in report.left_to_layout}
        )
        unknown = sorted(set(args.test) - known)
        if unknown:
            # A test that the spec's `run_only` marks leave out, which the
            # check didn't run.
            marked_out = [test for test in unknown if test in report.run_only.left_out]
            if marked_out:
                print(
                    f"the reports have no test {', '.join(marked_out)}, as the spec "
                    "marks other tests run_only: mark it too, or remove run_only",
                    file=sys.stderr,
                )
            rest = [test for test in unknown if test not in marked_out]
            if rest:
                print(
                    f"the reports have no test {', '.join(rest)}; they have "
                    f"{', '.join(sorted(known))}",
                    file=sys.stderr,
                )
            return 1
        report = select(report, args.test)
    # Its shards' summaries, in order.
    reports_lib.summarize(report)
    print_summary(
        report,
        listed,
        {**declined.get(report.pdk, {}), **overridden.get(report.pdk, {})},
    )
    found = problems(report, listed, args.test)
    # A check before layout that leaves every test to the check after
    # layout, as of a spec whose one test is its area's, records none, and
    # passes, as its lines say.
    if not report.measurements and not report.errors and not report.left_to_layout:
        found.append("the reports record no evaluation")
    if found:
        print(f"\n{len(found)} failure(s):")
        for failure in found:
            print(failure)
    # A check that the spec's `run_only` marks narrow fails after its
    # verdict of the marked tests that ran, of those that `--test` selects,
    # so that a reading is never taken for the whole spec's.
    narrowed = _reading.run_only_verdict(
        whole.SerializeToString(), not found, list(args.test)
    )
    if narrowed is not None:
        print(f"\n{narrowed}")
        return 1
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
