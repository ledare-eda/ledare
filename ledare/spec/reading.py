"""Reading a spec check's reports: the spec test, which judges a check by
them, and what describes and combines them for it and for the datasheet.

A check of a block against its spec, before layout or after it, is a build
action per shard (`<check>_report`; see ledare/spec/runner.py), which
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
        [--known=postlayout|<test>: <expectation>||<why> ...]
        [--declined-estimate=<estimate>|<why> ...]
        [--estimate-override=<pdk>|<estimate>|<why> ...]

A report is named by its path in the runfiles, or by a path; an argument
`@<rlocation>` is a file of arguments, one a line, as the test gets its
reports and what its target lists (ledare/arguments.py). An
item is a test of the spec, its method without `test_`, and an
expectation, "delay: energy", as the qualification table names its rows,
over all its conditions. `--test`, which can be repeated (`bazel test ...
--test_arg=--test=test_offset`), judges only those of the spec's methods,
and the target's entries of them, from reports that hold all of them, and
the check's own errors (`reports.CHECKS`) whichever it selects.

The runner doesn't import this module, so that a change to how a report is
read or printed reruns no planning action.
"""

from __future__ import annotations

import argparse
import sys
from collections.abc import Collection, Mapping, Sequence
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import arguments, listing
from ledare.pdk import pdk_pb2
from ledare.quantity import quantity
from ledare.spec import measurement_pb2, prefixes, spec_report_pb2
from ledare.spec import reports as reports_lib
from ledare.spec.reports import CHECKS, relative_margin, summarize

# The key of the spec after layout in `known_violations` (`CHECKS` in
# ledare/listing.bzl).
POSTLAYOUT = "postlayout"


def describe_value(measurement: measurement_pb2.Measurement) -> str:
    """A measurement's value with its unit; of a statistic of samples, that
    it is a bound and what the estimate is; and of several values, which
    one it is: "0.0169 V (the 95 % bound of 50 samples' estimate 0.01407
    V; the worst of 8, at [3])"."""
    unit = measurement.unit
    notes = []
    if measurement.HasField("sampled"):
        sampled = measurement.sampled
        estimate = prefixes.joined(f"{sampled.estimate:.6g}", unit)
        notes.append(
            f"the {sampled.confidence:.0%} bound of {sampled.samples} samples' "
            f"estimate {estimate}"
        )
    if measurement.HasField("every"):
        every = measurement.every
        notes.append(f"the worst of {every.count}, at [{every.key}]")
    text = prefixes.joined(f"{measurement.value:.6g}", unit)
    return f"{text} ({'; '.join(notes)})" if notes else text


def describe_margin(measurement: measurement_pb2.Measurement) -> str:
    """A measurement's margin, as the spec test prints the worst's: its
    relative margin, "+12.5%", or, where it records none
    (`no_relative_margin`), as of a level or degC, its margin in the unit
    of its limit's differences, "+3.2 dB" (`quantity.difference_unit`)."""
    relative = relative_margin(measurement)
    if relative is not None:
        return f"{relative:+.1%}"
    return f"{measurement.margin:+.6g} {quantity.difference_unit(measurement.unit)}"


def describe_limit(limit: measurement_pb2.Limit) -> str:
    kind = limit.WhichOneof("kind")
    if kind == "at_least":
        return f">= {limit.at_least:.6g}"
    if kind == "at_most":
        return f"<= {limit.at_most:.6g}"
    return f"in [{limit.between.low:.6g}, {limit.between.high:.6g}]"


def describe_condition(condition: measurement_pb2.Condition) -> str:
    """A condition as a report records it: "ss, 125 °C, vdd 1.62 V,
    iin=2e-05 A", its block-specific dimensions each in the unit that the
    report records, no unit of a number's, `1` ("vcm=0.5"), with its
    passive corner where it isn't the typical one ("ss, passives hl, ..."),
    and its Monte Carlo sample's number, if any. As a spec's condition
    prints (`conditions.Condition.describe`)."""
    parts = [condition.corner]
    if condition.passive_corner:
        parts.append(f"passives {condition.passive_corner}")
    temperature = quantity.value_in(condition.temperature, "degC")
    vdd = quantity.value_in(condition.vdd, "V")
    parts += [f"{temperature:g} °C", f"vdd {vdd:.4g} V"]
    parts += [
        f"{swept.name}="
        + prefixes.joined(f"{swept.quantity.value:g}", swept.quantity.unit)
        for swept in condition.swept
    ]
    if condition.sample:
        parts.append(f"sample {condition.sample}")
    return ", ".join(parts)


# What a PDK's voltage figures are, in words, by their kind.
_KINDS = {
    pdk_pb2.VoltageFigures.RELIABILITY: "its limits for their life",
    pdk_pb2.VoltageFigures.MODEL_VALIDITY: "where its models of them are valid",
}


def _listed(items: Sequence[str]) -> str:
    """ "a", "a and b", "a, b and c", of one item or more."""
    if len(items) == 1:
        return items[0]
    return f"{', '.join(items[:-1])} and {items[-1]}"


def describe_supply_cap(report: spec_report_pb2.SpecReport) -> str | None:
    """The cap on the supplies that `report`'s tests state, and the tests
    whose supplies it lowered, as the qualification table and the spec test
    say it: "On sky130A, a supply above 1.95 V, 1.083 of the core devices'
    nominal 1.8 V, is capped there, the highest that sky130A's voltage
    figures allow them, where its models of them are valid (<source>): delay
    and static_levels state 1.1 of nominal."; None where the cap lowers no
    test's supply."""
    cap = report.supply_cap
    if not cap.capped:
        return None
    stated: dict[tuple[float, ...], list[str]] = {}
    for test in cap.capped:
        stated.setdefault(tuple(test.stated), []).append(
            test.test.removeprefix("test_")
        )
    which = "; ".join(
        f"{_listed(tests)} {'state' if len(tests) > 1 else 'states'} "
        f"{_listed([f'{scale:g}' for scale in scales])} of nominal"
        for scales, tests in stated.items()
    )
    kind = _KINDS.get(cap.kind, "its figures for them")
    return (
        f"On {report.pdk}, a supply above {cap.highest:.4g} V, {cap.scale:.4g} of "
        f"the {cap.device_class} devices' nominal {cap.nominal:.4g} V, is capped "
        f"there, the highest that {report.pdk}'s voltage figures allow them, "
        f"{kind} ({cap.source}): {which}."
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
    if not chosen.estimate:
        return (
            f"with the `{chosen.device_class}` mismatch that Ledare reads from the "
            "PDK's documented matching"
        )
    if chosen.declined:
        return f"without {chosen.estimated} {chosen.phrase}"
    if chosen.own_percent_um:
        return f"with the block's own {chosen.phrase}, in place of {chosen.firmness}"
    return f"with {chosen.estimated} {chosen.phrase}"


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
    it is: its BUILD.bazel's, with its reason where `reasons` gives it, by
    the estimate's name, or of those that `swept` names, a sweep's file's,
    which gives none: "... leave `poly_high` at nominal, declining Ledare's
    estimated resistor mismatch, 3.47 % µm (...): offset. Its BUILD.bazel
    declines it: <why>."."""
    found = []
    for chosen in report.chosen:
        names = [test.removeprefix("test_") for test in chosen.tests]
        tests = _listed(names) if names else ""
        figure = f"{chosen.coefficient_percent_um:g} % µm"
        if not chosen.estimate:
            found.append(
                f"On {report.pdk}, the Monte Carlo tests' samples vary "
                f"`{chosen.device_class}` by the mismatch that Ledare reads from the "
                f"PDK's documented matching, {figure}, as the PDK's models draw "
                f"none: {tests}."
            )
            continue
        basis = f"({chosen.basis}: {chosen.source})"
        estimate = f"{chosen.estimated} {chosen.phrase}"
        swept_one = chosen.estimate in swept
        whose = "The sweep's file" if swept_one else "Its BUILD.bazel"
        own = f"{'the sweep' if swept_one else 'the block'}'s own"
        why = "" if swept_one else reasons.get(chosen.estimate, "")
        if chosen.declined:
            lead = (
                f"leave `{chosen.device_class}` at nominal, declining {estimate}, "
                f"{figure} {basis}"
            )
            call = f"{whose} declines it"
            missed = f"{estimate}, which {whose[0].lower() + whose[1:]} declines"
        elif chosen.own_percent_um:
            lead = (
                f"vary `{chosen.device_class}` by {own} {chosen.phrase}, "
                f"{chosen.own_percent_um:g} % µm, in place of {chosen.firmness}, "
                f"{figure} {basis}"
            )
            call = f"{whose} gives that figure"
            missed = (
                f"{estimate}, in place of which {whose[0].lower() + whose[1:]} gives "
                f"{chosen.own_percent_um:g} % µm"
            )
        else:
            found.append(
                f"On {report.pdk}, the Monte Carlo tests' samples vary "
                f"`{chosen.device_class}` by {estimate}, {figure} {basis}, as "
                f"{chosen.missing}: {tests}."
            )
            continue
        if chosen.tests:
            sentence = (
                f"On {report.pdk}, the Monte Carlo tests' samples {lead}: {tests}."
            )
        else:
            sentence = (
                f"On {report.pdk}, nothing rests on {missed}: no Monte Carlo test's "
                f"samples have a unit of `{chosen.device_class}`."
            )
        found.append(f"{sentence} {call}" + (f": {why}." if why else "."))
    return found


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
    Ledare's roughly estimated diffusion's stress (...). Its BUILD.bazel
    declines it: <why>."; where it scales it, "... 6 extracted fingers
    take the block's own diffusion's stress, 0.5 times the coefficients of
    Ledare's rough estimate (...). Its BUILD.bazel gives that scale:
    <why>."; with whose call it is, as `describe_chosen` says it. Without
    `counted`, as a sweep's table says it of variants of other fingers,
    "its extracted fingers" in place of how many."""
    found = []
    for chosen in report.stressed:
        basis = f"({chosen.basis}: {chosen.source})"
        estimate = f"{chosen.estimated} {chosen.phrase}"
        swept_one = chosen.estimate in swept
        whose = "The sweep's file" if swept_one else "Its BUILD.bazel"
        own = f"{'the sweep' if swept_one else 'the block'}'s own"
        why = "" if swept_one else reasons.get(chosen.estimate, "")
        one = counted and chosen.fingers == 1
        fingers = (
            f"{chosen.fingers} extracted finger{'' if one else 's'}"
            if counted
            else "its extracted fingers"
        )
        take = "takes" if one else "take"
        if chosen.declined:
            lead = f"{fingers} {'is' if one else 'are'} left without {estimate} {basis}"
            call = f"{whose} declines it"
            missed = f"{estimate}, which {whose[0].lower() + whose[1:]} declines"
        elif chosen.own_scale:
            lead = (
                f"{fingers} {take} {own} {chosen.phrase}, {chosen.own_scale:g} "
                f"times the coefficients of {chosen.firmness} {basis}"
            )
            call = f"{whose} gives that scale"
            missed = (
                f"{estimate}, of which {whose[0].lower() + whose[1:]} gives the "
                f"scale {chosen.own_scale:g}"
            )
        else:
            found.append(
                f"On {report.pdk}, after layout, {fingers} {take} {chosen.firmness} "
                f"of the {chosen.phrase} {basis}, as {chosen.missing}."
            )
            continue
        if chosen.fingers:
            sentence = f"On {report.pdk}, after layout, {lead}."
        else:
            sentence = (
                f"On {report.pdk}, nothing rests on {missed}: no extracted "
                "finger is of its classes."
            )
        found.append(f"{sentence} {call}" + (f": {why}." if why else "."))
    return found


def estimate_problems(report: spec_report_pb2.SpecReport) -> list[str]:
    """What fails `report` of what its target takes of Ledare's estimates,
    as the report records it (`ChosenMismatch`): an estimate that it
    declines, or gives its own figure for, that nothing in it rests on, no
    Monte Carlo test's samples having a unit of its cell, so that neither
    can go stale (decisions/verification.md, "A check's accepted shortfalls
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
    found = []
    for stressed in report.stressed:
        given = 0.0 if stressed.declined else stressed.own_scale or 1.0
        other = [scale for scale in stressed.scales if scale != given]
        if other:
            found.append(
                f"the check's sessions on {report.pdk} simulate extracted MOSFETs at "
                f"{stressed.estimate}'s scale {', '.join(f'{s:g}' for s in other)}, "
                f"where the block's choice gives {given:g}"
            )
        unread = stressed.sessions - stressed.read_back_sessions
        if unread:
            found.append(
                f"{unread} of the check's {stressed.sessions} sessions on "
                f"{report.pdk} that simulate extracted MOSFETs read nothing back of "
                f"what ngspice simulated of {stressed.estimate}, which is what holds "
                "it (ledare/sim/readback.py)"
            )
        found.extend(
            f"ngspice didn't simulate {stressed.estimate} as the check's netlist "
            f"on {report.pdk} states it: {problem}"
            for problem in stressed.read_back_problems
        )
        shown = [s for s in stressed.read_back_scales if s != given]
        if shown:
            found.append(
                f"ngspice simulated the check's extracted fingers on {report.pdk} at "
                f"{stressed.estimate}'s scale {', '.join(f'{s:g}' for s in shown)}, "
                f"where the block's choice gives {given:g}"
            )
        if (
            stressed.read_back_sessions
            and stressed.fingers
            and not (stressed.read_back_fingers)
        ):
            found.append(
                f"ngspice shifted none of the check's {stressed.fingers} extracted "
                f"fingers on {report.pdk} by {stressed.estimate}: none has sa and sb "
                "as ngspice has them"
            )
        if stressed.scaled != stressed.instances:
            found.append(
                f"{stressed.instances - stressed.scaled} of the extracted MOSFET "
                f"instances that the check's {stressed.sessions} sessions on "
                f"{report.pdk} simulate carry no scale of {stressed.estimate}, "
                "which the PDK's subcircuits take as 0"
            )
    for stressed in report.stressed:
        if stressed.declined:
            taken = f"declined_estimates lists {stressed.estimate}"
        elif stressed.own_scale:
            taken = (
                f"estimate_overrides gives {stressed.own_scale:g} times the "
                f"coefficients for {stressed.estimate} on {report.pdk}"
            )
        else:
            continue
        if not stressed.fingers:
            found.append(
                f"{taken}, but nothing in the block rests on it on {report.pdk}: "
                "no extracted finger is of its classes; remove it"
            )
        if stressed.own_scale == 1:
            found.append(
                f"{taken}, which is {stressed.firmness}'s own scale; remove it"
            )
    for chosen in report.chosen:
        if not chosen.estimate:
            continue
        if chosen.declined:
            taken = f"declined_estimates lists {chosen.estimate}"
        elif chosen.own_percent_um:
            taken = (
                f"estimate_overrides gives {chosen.own_percent_um:g} % µm for "
                f"{chosen.estimate} on {report.pdk}"
            )
        else:
            continue
        if not chosen.tests:
            found.append(
                f"{taken}, but nothing in the block rests on it on {report.pdk}: no "
                f"Monte Carlo test's samples have a unit of `{chosen.device_class}` "
                f"({chosen.cell}); remove it"
            )
        if (
            chosen.own_percent_um
            and chosen.own_percent_um == chosen.coefficient_percent_um
        ):
            found.append(f"{taken}, which is {chosen.firmness}'s own figure; remove it")
    return found


# What a target's spec checks leave out, by the key of its `unsimulated`
# (ledare/listing.bzl's UNSIMULATED, runner.py's, as
# :unsimulated_kinds_test checks), as the tables name the tests that
# declare a measurement of that kind.
UNSIMULATED = {
    "gradients": "under the gradients across the die",
    "monte_carlo": "of Monte Carlo samples",
}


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
    by_why: dict[str, list[str]] = {}
    for kind, why in sorted(left_out.items(), key=lambda item: item[0], reverse=True):
        by_why.setdefault(why, []).append(UNSIMULATED[kind])
    return [
        f"Its tests {_listed(kinds)} aren't simulated, as its BUILD.bazel lists: {why}"
        for why, kinds in by_why.items()
    ]


def merge(
    reports: Sequence[spec_report_pb2.SpecReport],
) -> list[spec_report_pb2.SpecReport]:
    """The reports of each check, its shards' combined, without losing any
    shard's worst case or count: one report per block, PDK, module and
    netlist. Each expectation's summary is that of all its shards
    (`reports.combined`): of their measurements where every shard holds
    them, as every report that a check writes does, so that its worst is
    ranked by margin where any measurement records no relative margin;
    else of their summaries, exactly, or a ValueError where they can't
    give the worst of all, whatever the shards' order. A label recorded in
    more than one unit has no summary but its error, once
    (`reports.refuse_mixed_units`), however its shards came."""
    grouped: dict[tuple[str, str, str, int], list[spec_report_pb2.SpecReport]] = {}
    for report in reports:
        key = (report.block, report.pdk, report.module, report.netlist)
        grouped.setdefault(key, []).append(report)
    merged = []
    for shards in grouped.values():
        target = spec_report_pb2.SpecReport()
        target.CopyFrom(shards[0])
        for report in shards[1:]:
            if target.lvs != report.lvs:
                raise ValueError("cannot combine shards with different LVS reports")
            target.measurements.extend(report.measurements)
            target.errors.extend(report.errors)
        # Each label, in the order that its shards first name it, with each
        # shard's summary and measurements of it.
        labels: dict[
            tuple[str, str],
            list[
                tuple[
                    spec_report_pb2.ExpectationSummary | None,
                    list[measurement_pb2.Measurement],
                ]
            ],
        ] = {}
        for report in shards:
            summaries = {(s.test, s.label): s for s in report.expectations}
            measured = reports_lib.by_label(report)
            for key in dict.fromkeys([*summaries, *measured]):
                labels.setdefault(key, []).append(
                    (summaries.get(key), measured.get(key, []))
                )
        del target.expectations[:]
        for (test, label), parts in labels.items():
            target.expectations.append(reports_lib.combined(test, label, parts))
        # A label in two units has no summary, but its error, once, as in
        # each shard's or a sweep's report (`reports.refuse_mixed_units`).
        reports_lib.refuse_mixed_units(target)
        merged.append(target)
    return merged


def _condition(
    result: measurement_pb2.Measurement | spec_report_pb2.TestError,
) -> measurement_pb2.Condition | None:
    """The condition of a measurement or an error, or None for an error of
    no condition's, such as the generator's not being deterministic."""
    return result.condition if result.HasField("condition") else None


def _where(test: str, condition: measurement_pb2.Condition | None) -> str:
    return f"{test} [{describe_condition(condition)}]" if condition else test


def failures(report: spec_report_pb2.SpecReport) -> list[str]:
    """What fails in `report`: each failed measurement, with its condition,
    value and limit, then each error, with its message."""
    found = [
        f"{_where(m.test, _condition(m))} {m.label} = {describe_value(m)}, "
        f"limit {describe_limit(m.limit)}"
        for m in report.measurements
        if not m.passed
    ]
    found += [f"{_where(e.test, _condition(e))}: {e.message}" for e in report.errors]
    return found


def item(test: str, label: str) -> str:
    """An expectation as `known_violations` lists it for `postlayout`, and
    the qualification table names its row: its test, the spec's method
    without `test_`, and its label, "delay: energy"."""
    return f"{test.removeprefix('test_')}: {label}"


def known_expectations(lines: Sequence[str]) -> dict[tuple[str, str], str]:
    """What the target lists for `postlayout`, from `--known` lines,
    "postlayout|<test>: <expectation>||<why>" (ledare/listing.py): why it
    accepts each expectation's shortfall, by the spec's method, `test_` and
    the test, and the expectation's label."""
    listed: dict[tuple[str, str], str] = {}
    for named, entry in listing.known(lines, (POSTLAYOUT,))[POSTLAYOUT].items():
        test, separator, label = named.partition(": ")
        if not separator:
            raise ValueError(
                f"--known={POSTLAYOUT}|{named} isn't a test and an expectation, "
                '"delay: energy"'
            )
        listed[("test_" + test, label)] = entry.why
    return listed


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
    after = report.netlist == spec_report_pb2.SpecReport.EXTRACTED
    if listed and not after:
        return [
            f"the spec before layout takes no entries, but the target lists "
            f"{', '.join(item(*key) for key in sorted(listed))} for it"
        ]
    found = [
        f"{_where(m.test, _condition(m))} {m.label} = {describe_value(m)}, "
        f"limit {describe_limit(m.limit)}"
        for m in report.measurements
        if not m.passed and (m.test, m.label) not in listed
    ]
    found += [f"{_where(e.test, _condition(e))}: {e.message}" for e in report.errors]
    # After layout, each expectation that falls short unlisted, as an item.
    found += [
        f"{item(s.test, s.label)} falls short at {s.failures} of {s.evaluations} "
        f"condition(s), which known_violations doesn't list for {POSTLAYOUT} on "
        f"{report.pdk}"
        for s in report.expectations
        if after and not s.passed and (s.test, s.label) not in listed
    ]
    found += estimate_problems(report)
    summaries = {(s.test, s.label): s for s in report.expectations}
    for key in sorted(listed):
        test, _ = key
        if tests and test not in tests:
            continue
        lists = f"known_violations lists {item(*key)} for {POSTLAYOUT}"
        summary = summaries.get(key)
        if summary is None:
            names = sorted(item(s.test, s.label) for s in report.expectations)
            found.append(
                f"{lists}, which names no expectation of the spec's after layout: "
                f"they are {', '.join(names) or 'none'}"
            )
        elif summary.passed:
            found.append(
                f"{lists}, which meets its limit at all its {summary.evaluations} "
                "condition(s): remove it from the list"
            )
    return found


def print_summary(
    report: spec_report_pb2.SpecReport,
    listed: Mapping[tuple[str, str], str] = {},
    reasons: Mapping[str, str] = {},
) -> None:
    when = (
        "after layout"
        if report.netlist == spec_report_pb2.SpecReport.EXTRACTED
        else "before layout"
    )
    print(f"Spec report for {report.block} on {report.pdk} ({report.module}), {when}:")
    capped = describe_supply_cap(report)
    if capped is not None:
        print(f"  {capped}")
    for chosen in describe_chosen(report, reasons):
        print(f"  {chosen}")
    for stressed in describe_stressed(report, reasons):
        print(f"  {stressed}")
    for summary in report.expectations:
        worst = summary.worst
        status = "PASS" if summary.passed else "FAIL"
        why = listed.get((summary.test, summary.label))
        print(
            f"  {status} {summary.test}/{summary.label}: worst "
            f"{describe_value(worst)} ({describe_limit(worst.limit)}, "
            f"margin {describe_margin(worst)}) over {summary.evaluations} "
            f"conditions" + (f"; known: {why}" if why is not None else "")
        )
    for error in report.errors:
        lines = error.message.splitlines() or [""]
        print(f"  ERROR {error.test}: {lines[-1]}")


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
    """`report` with only the results of `tests`, and the check's own
    errors (`reports.CHECKS`), which are of no method."""
    chosen = spec_report_pb2.SpecReport()
    chosen.CopyFrom(report)
    del chosen.measurements[:]
    del chosen.errors[:]
    chosen.measurements.extend(m for m in report.measurements if m.test in tests)
    chosen.errors.extend(
        e for e in report.errors if e.test in tests or e.test in CHECKS
    )
    return chosen


def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+")
    parser.add_argument("--test", action="append", default=[])
    parser.add_argument(
        "--known",
        action="append",
        default=[],
        help=f"{POSTLAYOUT}|<test>: <expectation>||<why>",
    )
    parser.add_argument(
        "--declined-estimate", action="append", default=[], help="<estimate>|<why>"
    )
    parser.add_argument(
        "--estimate-override",
        action="append",
        default=[],
        help="<pdk>|<estimate>|<why>",
    )
    args = arguments.parse(parser, argv)
    listed = known_expectations(args.known)
    declined = listing.declined(args.declined_estimate)
    overridden = listing.overridden(args.estimate_override)
    checks = merge(read(args.reports))
    if len(checks) != 1:
        print(
            "the reports are of more than one check: "
            + "; ".join(f"{r.block} on {r.pdk}, {r.module}" for r in checks),
            file=sys.stderr,
        )
        return 1
    (report,) = checks
    if args.test:
        known = {m.test for m in report.measurements} | {
            e.test for e in report.errors if e.test not in CHECKS
        }
        unknown = sorted(set(args.test) - known)
        if unknown:
            print(
                f"the reports have no test {', '.join(unknown)}; they have "
                f"{', '.join(sorted(known))}",
                file=sys.stderr,
            )
            return 1
        report = select(report, args.test)
    # Its shards' summaries, in order.
    summarize(report)
    print_summary(report, listed, {**declined, **overridden.get(report.pdk, {})})
    found = problems(report, listed, args.test)
    if not report.measurements and not report.errors:
        found.append("the reports record no evaluation")
    if found:
        print(f"\n{len(found)} failure(s):")
        for failure in found:
            print(failure)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
