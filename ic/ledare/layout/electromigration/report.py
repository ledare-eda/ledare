"""The electromigration test's verdict on its check's report, from the
report alone (`judge`): its target's opt-out, which must say what the spec
declares (ic/ledare/layout/signoff/pool_reading.py's `opt_out_verdict`, as
every check that reads the check's pool holds its own), the spec's steered
states, and a wire or cut over its limit on a net and layer that the
target's `known_violations` doesn't list or bound for the check, each named
as an item there, "vdd: m3" (`item`), and an entry that no longer falls
short or names nothing (`known_problems`, `Known`, `known_wires`, by the
check's key, `CHECK`; ic/ledare/listing.py); the wires in a child's cell
whose child's own target lists them too, marked for a reader
(`mark_inner`); the report for people (`summary`); and the check as its
action measures it and its test judges it, in one process (`check`,
`Placed`). Apart from the action's program, so that an edit of how the test
judges reruns no action (decisions/verification.md, "No action's program
contains a test's judging code").

The measured report keeps, for each net carrying at least 1 pA, its worst
cross-section per metal layer, its worst cut per cut layer, and every
wire or cut over its limit. Each names its state or activity, condition,
set of resistances, exit and figure. An over-limit wire or cut fails the
test unless the target's `known_violations` lists its net and layer for
this check, such as "vdd: m3", with a bound on the worst ratio it accepts.
That holds in a child's cell too; `mark_inner` marks what the child's own
target lists, without excusing it from the parent's verdict.

A target whose block has no spec, or whose spec declares no DC state and
no activity, must name `unchecked = {"electromigration": "why"}` in its
BUILD.bazel. No other target may opt out (`opt_out_verdict`); the test
marks an accepted opt-out as unchecked. A PDK without limits is an error
of the measurement (`check.measure_layout`), not an opt-out."""

from __future__ import annotations

import math
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from ic.ledare import listing
from ic.ledare.child import Child
from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import electromigration_report_pb2
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.check import measure_target
from ic.ledare.layout.electromigration.entering import At, Measured
from ic.ledare.layout.signoff import pool_reading
from ic.ledare.layout.tech import NODE_LAYERS, Tech
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import Spec

# The key that names the check in `known_violations` and `unchecked`
# (ic/ledare/listing.bzl, `CHECKS`).
CHECK = "electromigration"

# What the check reads at the DC states and the activities that the spec
# declares, as its opt-out's problem says.
READS = "its wires' and cuts' currents"


@dataclass(frozen=True)
class Known:
    """A net's layer whose wires the block knows to fall short, an entry of
    `known_violations` for the check in its BUILD.bazel: the worst of its
    limit that it accepts, and why."""

    at_most: float
    why: str


def declined(firmness: str, why: str) -> str:
    """What a layer whose estimate the target declines says of it, in the
    words of how far to trust the estimate, as its report gives them:
    "Ledare's rough estimate declined, as its BUILD.bazel lists: ..."."""
    return f"{firmness[:1].upper()}{firmness[1:]} declined, as its BUILD.bazel lists: {why}"


def columns(report: electromigration_report_pb2.ElectromigrationReport) -> set[str]:
    """The estimates of `report` that give a whole column of limits above
    the PDK's hottest ("125 °C"), which the pool's planning reads, so that
    a block's decline or its own figure of one reaches the action, not
    only the test."""
    return {found.estimate for found in report.estimated if ": " not in found.figure}


def _hold(wire: electromigration_report_pb2.WireCurrent, figure: float) -> None:
    """Holds `wire` to `figure`, a block's own in place of an estimate's."""
    wire.limit_ma = figure
    wire.ratio = wire.value_ma / figure


def as_taken(
    report: electromigration_report_pb2.ElectromigrationReport, taken: listing.Taken
) -> list[str]:
    """`report` as the target takes Ledare's estimates of the limits that held
    its layers (`ElectromigrationReport.estimated`), `taken`, and what is
    wrong with what it takes. A layer whose estimate the target declines is
    unchecked, with its reason, its limit none; one whose estimate's figure
    it gives its own figure for, as a licon's, is held to that figure by
    its worst value, as the action held it to the estimate's. A column above
    the PDK's hottest, which the pool's planning reads, the action held
    already at the block's own derating, as its planning took it, and a
    decline of it leaves the use uncovered, so that the check measures
    nothing and its error fails the test. A decline or an override is
    refused where the check held nothing to the estimate, or where it gives
    the estimate's own figure, as where the check measured nothing: a block
    without a spec, one that declares no DC state and no activity, or a use
    that no limits cover, as one whose block declines the column above the
    PDK's hottest."""
    held: dict[str, int] = {}
    firmness: dict[str, str] = {}
    for found in report.estimated:
        held[found.estimate] = held.get(found.estimate, 0) + found.held
        firmness[found.estimate] = found.firmness
    problems = listing.stale(taken, held, CHECK, report.pdk)
    if not report.states and not report.activities:
        return problems
    whole = columns(report)
    for name in sorted(whole & set(taken.figures)):
        figure = taken.figures[name].get("")
        if figure is not None and math.isclose(
            figure, report.estimated_derating, rel_tol=1e-9
        ):
            problems.append(
                f"the target gives {name}'s own figure, {figure:g}, on "
                f"{report.pdk}: a block overrides an estimate with a figure of its "
                "own, or takes it"
            )
    for net in report.nets:
        for measured in net.layers:
            name = measured.estimate
            if not name or name in whole:
                continue
            if name in taken.declined:
                measured.declined = declined(
                    firmness.get(name, "Ledare's estimate"), taken.declined[name]
                )
                for wire in (measured.worst, *measured.over):
                    wire.limit_ma = wire.ratio = 0.0
                del measured.over[:]
                continue
            figure = taken.figures.get(name, {}).get("")
            if figure is None:
                continue
            if math.isclose(figure, measured.worst.limit_ma, rel_tol=1e-9):
                problems.append(
                    f"the target gives {name}'s own figure, {figure:g}, on "
                    f"{report.pdk}: a block overrides an estimate with a figure of "
                    "its own, or takes it"
                )
            over = [wire for wire in measured.over if wire.value_ma > figure]
            if not over and measured.worst.value_ma > figure:
                over = [measured.worst]
            copies = [type(wire)() for wire in over]
            for copy, wire in zip(copies, over):
                copy.CopyFrom(wire)
                _hold(copy, figure)
            _hold(measured.worst, figure)
            del measured.over[:]
            measured.over.extend(copies)
    return list(dict.fromkeys(problems))


def item(net: str, layer: str) -> str:
    """How `known_violations` names a net's layer, as a failure of the
    check names it, so that an author copies it: "vdd: m3"."""
    return f"{net}: {layer}"


def _wires(entries: Mapping[str, listing.Entry]) -> dict[tuple[str, str], Known]:
    """The check's entries, by item, by net and layer."""
    found: dict[tuple[str, str], Known] = {}
    for listed, entry in entries.items():
        net, separator, layer = listed.rpartition(": ")
        if not separator or entry.at_most is None:
            raise ValueError(
                f"{CHECK} lists {listed}, which isn't a net and a layer with the "
                "worst ratio to its limit that it accepts"
            )
        found[(net, layer)] = Known(entry.at_most, entry.why)
    return found


def known_wires(arguments: Sequence[str]) -> dict[tuple[str, str], Known]:
    """`--known` arguments, the target's entries of `known_violations` for
    the check, "electromigration|<net>: <layer>|<at_most>|<why>"
    (ic/ledare/listing.py), by net and layer."""
    return _wires(pool_reading.known(arguments, CHECK))


def known_children(arguments: Sequence[str]) -> dict[str, dict[tuple[str, str], Known]]:
    """What each child's own target lists for the check, from `--known-child`
    arguments, "<target>|electromigration|<net>: <layer>|<at_most>|<why>",
    by the child's target, then the net as the child names it and the
    layer."""
    return {
        target: _wires(checks[CHECK])
        for target, checks in listing.known_children(arguments, (CHECK,)).items()
    }


@dataclass(frozen=True)
class Placed:
    """A child that a parent places, as the parent's check reads it: the
    child (ic/ledare/child.py), and what its own target's
    `known_violations` lists for the check on the process, by the net as
    the child names it and the layer."""

    child: Child
    known: Mapping[tuple[str, str], Known]


def mark_inner(
    report: electromigration_report_pb2.ElectromigrationReport,
    children: Mapping[str, Mapping[tuple[str, str], Known]],
) -> None:
    """Marks, for a reader, each wire and cut over its limit in `report`
    whose child (`WireCurrent.child`, `mark_children`) lists, in what its
    own target lists, `children` by its target, the net as the child names
    it (`instance_net`) and the layer too (`WireCurrent.inner`). It is
    information only: the shortfall counts against the parent all the
    same, which lists it in its own `known_violations`, as the parent's
    test has no figure of the child's own to compare its own with
    (decisions/verification.md, "A block of blocks is measured flat,
    ...")."""
    for net in report.nets:
        for measured in net.layers:
            for wire in measured.over:
                if (wire.instance_net, measured.layer) in children.get(wire.child, {}):
                    wire.inner = wire.child


def known_problems(
    report: electromigration_report_pb2.ElectromigrationReport,
    known: Mapping[tuple[str, str], Known],
) -> list[str]:
    """What fails `report` by what `known` lists: a wire over its limit on
    a net and layer that it doesn't list, or more over it than the entry
    accepts; and an entry of a net and layer that no longer falls short, or
    that the report doesn't have, or that no source limits. A shortfall in
    a child's cell counts as any other, whether or not the child's own
    target lists it too (`mark_inner`). Marks each listed layer in `report`
    with its entry."""
    problems: list[str] = []
    nets = {net.net: net for net in report.nets}
    for (net, layer), entry in sorted(known.items()):
        found = nets.get(net)
        measured = (
            next((m for m in found.layers if m.layer == layer), None)
            if found is not None
            else None
        )
        listed = item(net, layer)
        if found is None:
            problems.append(
                f"known_violations lists {listed}, but {net} carries no current "
                f"in {report.cell}'s wires"
            )
            continue
        if measured is None:
            problems.append(
                f"known_violations lists {listed}, but {net} has no current on {layer}"
            )
            continue
        measured.known = entry.why
        measured.at_most = entry.at_most
        if measured.declined:
            problems.append(
                f"known_violations lists {listed}, but the target declines "
                f"{measured.estimate}, which alone limits {layer}"
            )
        elif not measured.worst.limit_ma:
            problems.append(
                f"known_violations lists {listed}, but no source limits {layer}"
            )
        elif not measured.over:
            problems.append(
                f"known_violations lists {listed}, whose worst wire is "
                f"{measured.worst.ratio:.3g} of its limit: remove it from the list"
            )
        elif measured.worst.ratio > entry.at_most:
            problems.append(
                f"{listed} is {measured.worst.ratio:.3g} of its limit, more than "
                f"the {entry.at_most:g} that known_violations accepts: "
                f"{_describe(measured.worst, layer)}"
            )
    for net in report.nets:
        for measured in net.layers:
            if measured.over and (net.net, measured.layer) not in known:
                problems.append(
                    f"{item(net.net, measured.layer)} is over its limit, which "
                    f"known_violations doesn't list on {report.pdk}: "
                    f"{_describe(measured.worst, measured.layer)}"
                )
    return problems


# A figure of a wire's current (`FIGURES`) in words, after its value; none
# for the average, a DC state's current.
_FIGURE_WORDS = {
    "bidirectional": " averaged over the direction with the higher peak",
    "each direction": " averaged in one direction",
    "rms": " RMS",
}


def _describe(wire: electromigration_report_pb2.WireCurrent, layer: str) -> str:
    """A wire's current, for people."""
    if wire.cuts:
        on = f" on {wire.below}" if wire.below in NODE_LAYERS else ""
        size = f"{wire.cuts} cut{'s' if wire.cuts > 1 else ''} of {layer}{on}"
        unit = "mA a cut"
    else:
        shapes = ", ".join(wire.shapes[:2]) + (
            f" and {len(wire.shapes) - 2} more" if len(wire.shapes) > 2 else ""
        )
        size = f"{layer} {wire.width_um:.3g} um wide across {shapes}"
        unit = "mA per um"
    figure = _FIGURE_WORDS.get(wire.figure, "")
    text = (
        f"{wire.value_ma:.3g} {unit}{figure}, {size}, at ({wire.x_um:.2f}, "
        f"{wire.y_um:.2f}) um"
    )
    if wire.limit_ma:
        text += f", {wire.ratio:.2f} of its limit, {wire.limit_ma:g}"
    else:
        text += ", which no source limits"
    at = At(wire.state, wire.condition).describe()
    return text + f"; {at}, {wire.resistances} resistances, {wire.exit}"


def _split(split: electromigration_report_pb2.SteeredSplit) -> str:
    """How a steered DC state's pair splits its current, for people."""
    return (
        f"{split.state} holds {split.input} above {split.image}: the pair's "
        f"drains split {100 * split.input_share:.1f} % "
        f"({', '.join(split.input_devices)}, on {split.input}) to "
        f"{100 * (1 - split.input_share):.1f} % "
        f"({', '.join(split.image_devices)}, on {split.image}) at its most even, "
        f"{split.amperes * 1e3:.3g} mA in all, at {split.condition}"
    )


def summary(report: electromigration_report_pb2.ElectromigrationReport) -> str:
    """What `report` says, for people."""
    if report.unchecked:
        return f"Electromigration of {report.cell} on {report.pdk}: unchecked: {report.unchecked}"
    if not report.states and not report.activities:
        # Nothing simulated or measured: the use, the layout or the circuit
        # that the check couldn't take as they are.
        return f"Electromigration of {report.cell} on {report.pdk}: not measured: {report.error}"
    at = f" at {report.conditions}" if report.conditions else ""
    measured = [
        *(f"the DC state {state}" for state in report.states),
        *(f"the activity {name}" for name in report.activities),
    ]
    lines = [
        f"Electromigration of {report.cell} on {report.pdk}, at a junction of "
        f"{report.temperature_c:g} °C, held to the limits of {report.limits_c:g} °C; "
        f"{', '.join(measured)}{at}"
    ]
    lines += [f"  {_split(split)}" for split in report.steered]
    lines += [
        f"  {found.figure}: {found.firmness} of the {found.phrase}, "
        f"{found.estimate} ({found.basis}: {found.source}), as {found.missing}; "
        f"it held {found.held} of the nets' layers"
        + (
            f", at a derating of {report.estimated_derating:g} of the PDK's hottest"
            if ": " not in found.figure and report.estimated_derating
            else ""
        )
        for found in report.estimated
    ]
    wires = cuts = 0
    for net in report.nets:
        lines.append(f"  {net.net}: {net.amperes * 1e3:.3g} mA at most")
        for measured in net.layers:
            known = (
                f"; known, at most {measured.at_most:g}: {measured.known}"
                if measured.known
                else ""
            )
            # A cut layer's entries are compact arrays or cuts alone.
            many = sum(wire.cuts for wire in measured.over)
            what = "cut" if many else "wire"
            many = many or len(measured.over)
            childs = sorted({wire.inner for wire in measured.over if wire.inner})
            count = (
                f"; {many} {what}{'s' if many > 1 else ''} over the limit"
                + (
                    f", some in children's cells whose targets list them too: "
                    f"{', '.join(childs)}"
                    if childs
                    else ""
                )
                if measured.over
                else ""
            )
            by = (
                f"; {measured.declined}"
                if measured.declined
                else f"; by {measured.estimate}"
                if measured.estimate
                else ""
            )
            lines.append(
                f"    {measured.layer}: {_describe(measured.worst, measured.layer)}{count}{known}{by}"
            )
            if what == "cut":
                cuts += many
            else:
                wires += many
    lines.append(
        f"  {wires} wire{'' if wires == 1 else 's'} and {cuts} "
        f"cut{'' if cuts == 1 else 's'} over their limits"
    )
    if report.error:
        lines.append("  Current with no way out as drawn:")
        lines += [f"    {line}" for line in report.error.splitlines()]
    return "\n".join(lines)


def judge(
    report: electromigration_report_pb2.ElectromigrationReport,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    children: Mapping[str, Mapping[tuple[str, str], Known]] | None = None,
) -> list[str]:
    """What fails `report`, which `target`'s check action wrote, from the
    report alone: its target's opt-out (`no_check`, why its `unchecked`
    names the check) must say what the spec declares, failing it whatever
    was measured, and a listed layer is stale where the check measures
    nothing (`pool_reading.opt_out_verdict`); unless the target opts out,
    the spec of a block with a differential pair at its inputs must say
    which of its hooks hold each input above the other, or why its use
    doesn't (`steering`), failing it whatever was measured; what kept the
    check from measuring, and current with no way out (`error`); and a
    shortfall must be what `known` lists, the target's entries of
    `known_violations` for the check, in a child's cell too, which it marks
    where the child's own target lists it (`children`, by the child's
    target; `mark_inner`). It marks `report` as the target sees it:
    unchecked for the opt-out's reason, and each listed layer with its
    entry."""
    verdict = pool_reading.opt_out_verdict(
        report,
        CHECK,
        READS,
        target=target,
        no_check=no_check,
        listed=[item(net, layer) for net, layer in sorted(known)],
    )
    if verdict is not None:
        return verdict
    if report.steering:
        return [report.steering]
    if not report.states and not report.activities:
        # Nothing measured: the use, the layout or the circuit that the
        # check couldn't take as they are.
        return [report.error or f"the check measured nothing of {report.cell}"]
    mark_inner(report, children or {})
    return report.error.splitlines() + known_problems(report, known)


def check(
    cell: Cell,
    package: circuit_pb2.Package,
    tech: Tech,
    spec: Spec[Any, Any] | None,
    target: str,
    no_check: str,
    known: Mapping[tuple[str, str], Known],
    simulate: Callable[[Spec[Any, Any], Sequence[Condition]], Mapping[At, Measured]],
    children: Sequence[Placed] = (),
) -> tuple[electromigration_report_pb2.ElectromigrationReport, list[str]]:
    """The electromigration check of `cell`, the layout of `package`, by
    `target`, whose block's spec is `spec` (None for a block without one),
    on `tech`'s PDK, as its action measures it
    (`measure_target`) and its test judges it (`judge`), in one process: its
    report and what fails it. `simulate` gives each DC state's currents and
    each activity's at each condition; `children` are the children with
    what their own targets list."""
    report = measure_target(
        cell, package, tech, spec, target, simulate, [p.child for p in children]
    )
    problems = judge(
        report, target, no_check, known, {p.child.target: p.known for p in children}
    )
    return report, problems
