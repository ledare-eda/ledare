"""Guideline findings, their output-count pins, and Ledare's verdict.

The package keeps guideline outputs apart from mandatory rules, and its
report gives each its published guideline ID (`drc.Rule.guideline`). A
block's decline accepts output names and their finding counts. A changed
place appears in the committed sign-off page. The guideline IDs that a
check of Ledare's judges in the deck's place are the PDK's answer
(`Signoff.package_guidelines`), which callers pass as sets: the matched
cuts' outputs are scoped by the sign-off check's matching intent and
judged there. So are the two that G13 answers, whose findings are read
with what the block states and what G13 recorded: the relaxed widths'
and the end pads'.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.drc import report_pb2, rules_pb2
from ic.ledare.layout import cell_pb2
from ic.ledare.signoff import report_pb2 as signoff_pb2
from ic.ledare.signoff.drc import drc_report_pb2

# The blocker that G13's end-pad pass records where a block's
# `no_notch_fill` statement keeps out a pad that needs a same-net fill
# (relaxed_rules.STATED_FILL), with the statement's reason beside it.
NO_NOTCH_FILL = "no_notch_fill"

# What explains a finding of G13's check of the finished cell
# (`G13Line.statement` in cell.proto): a block's statement of its kind's
# minimum, or the pass's recorded outcome.
G13_EXPLAINED = (
    "least_widths",
    "least_end_caps",
    "least_enclosures",
    "least_spaces",
    "outcome",
)
# G13's findings by kind (`G13Line.kind`), as a report counts them.
G13_KINDS = {
    "": "line(s) with room for the relaxed figure",
    "end_cap": "gate end cap(s) with room for the relaxed figure",
    "enclosure": "cut enclosure(s) with room for the relaxed figure",
    "space": "pair(s) of nets' metal nearer than the relaxed space",
}


@dataclass(frozen=True)
class Finding:
    """One package guideline marker and its recorded landing source."""

    output: str
    purposes: tuple[int, ...]
    violation: report_pb2.Violation
    source: int


def grouped(report: drc_report_pb2.DrcReport) -> dict[str, list[Finding]]:
    """All findings under each guideline ID that the report gives, without
    merging their places."""
    found: dict[str, list[Finding]] = defaultdict(list)
    position = 0
    for output in report.guidelines:
        if output.kind != rules_pb2.guideline:
            raise ValueError(f"{output.name} is not a guideline output")
        if not output.guideline:
            raise ValueError(f"{output.name} names no guideline ID")
        found.setdefault(output.guideline, [])
        for violation in output.violations:
            if position >= len(report.guideline_origins):
                raise ValueError("guideline origins are shorter than findings")
            found[output.guideline].append(
                Finding(
                    output.name,
                    tuple(output.purposes),
                    violation,
                    report.guideline_origins[position].source,
                )
            )
            position += 1
    if position != len(report.guideline_origins):
        raise ValueError("guideline origins are longer than findings")
    if position != report.guideline_findings:
        raise ValueError("guideline count differs from its output markers")
    return dict(found)


def output_counts(findings: Sequence[Finding]) -> dict[str, int]:
    """The number of markers for each output, including repeated places."""
    counts: dict[str, int] = defaultdict(int)
    for finding in findings:
        counts[finding.output] += 1
    return dict(counts)


def places(findings: Sequence[Finding]) -> str:
    """The exact output and typed place of each finding for a reviewer."""
    return "; ".join(
        sorted(
            f"{finding.output}: {place.cell} {place.role} {place.value}"
            for finding in findings
            for place in finding.violation.places
        )
    )


def stated_width_why(
    finding: Finding, signoff: signoff_pb2.SignoffReport | None
) -> str:
    """Why a DFM.2 marker's line keeps the least width, if stated."""
    if signoff is None:
        return ""
    layer = "m" + finding.output.rsplit("Metal", 1)[-1]
    for place in finding.violation.places:
        if not place.HasField("bounds_nm"):
            continue
        r = place.bounds_nm
        for stated in signoff.stated_least_widths:
            s = stated.line
            if (
                stated.cell == place.cell
                and stated.layer == layer
                and max(r.x0, s.x0) < min(r.x1, s.x1)
                and max(r.y0, s.y0) < min(r.y1, s.y1)
            ):
                return stated.why
    return ""


def _pad_metal(finding: Finding) -> str:
    """The conductor of a DMF.5 output: "DMF.5_Via1_Metal1"'s m1, and
    poly for the contact's."""
    if "Metal" in finding.output:
        return "m" + finding.output.rsplit("Metal", 1)[-1]
    return "poly"


def _at_cut(finding: Finding, cell: str, cut: cell_pb2.Rect) -> bool:
    """Whether a DMF.5 marker stands on `cut` in `cell`. KLayout's polygon
    box may extend one nm beyond the recorded grid-aligned cut at a high
    edge."""
    return any(
        place.HasField("bounds_nm")
        and place.cell == cell
        and all(
            abs(a - b) <= 1
            for a, b in zip(
                (
                    place.bounds_nm.x0,
                    place.bounds_nm.y0,
                    place.bounds_nm.x1,
                    place.bounds_nm.y1,
                ),
                (cut.x0, cut.y0, cut.x1, cut.y1),
                strict=True,
            )
        )
        for place in finding.violation.places
    )


def stated_pad_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a DMF.5 marker's cut keeps its end without a pad, as a block's
    `no_end_pads` statement says; "" where none covers it."""
    if signoff is None:
        return ""
    metal = _pad_metal(finding)
    return next(
        (
            stated.why
            for stated in signoff.stated_no_end_pads
            if stated.metal == metal and _at_cut(finding, stated.cell, stated.cut.rect)
        ),
        "",
    )


def measured_pad_blocker(
    finding: Finding, signoff: signoff_pb2.SignoffReport | None
) -> str:
    """What G13's end-pad pass recorded as keeping a pad from a generated
    DMF.5 marker's cut: no room for one, or a notch beside more of its net
    that the same-net fill can't close, or the pad left out to keep a
    mirrored pair or a matched group alike, or a neighbouring pad that
    wants the same room, or a block's `no_notch_fill` statement
    (`NO_NOTCH_FILL`); "" where it recorded none, or drew the pad, or found
    the end already covered, each a difference between Ledare's reading
    of DMF.5 and the deck's."""
    if signoff is None:
        return ""
    metal = _pad_metal(finding)
    return next(
        (
            outcome.blocker
            for outcome in signoff.end_pads
            if outcome.metal == metal
            and outcome.blocker
            and outcome.blocker != "already covered"
            and _at_cut(finding, outcome.cell, outcome.cut.rect)
        ),
        "",
    )


def stated_fill_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a generated DMF.5 marker's cut keeps its end without a pad that
    needs G13's same-net fill, as a block's `no_notch_fill` statement
    says; "" where none keeps it out."""
    if signoff is None:
        return ""
    metal = _pad_metal(finding)
    return next(
        (
            outcome.statement_why
            for outcome in signoff.end_pads
            if outcome.metal == metal
            and outcome.blocker == NO_NOTCH_FILL
            and _at_cut(finding, outcome.cell, outcome.cut.rect)
        ),
        "",
    )


def declines(lines: Sequence[str]) -> dict[str, tuple[dict[str, int], str]]:
    """Parse `<ID>|<output=count,...>|<why>` with positive exact counts."""
    found: dict[str, tuple[dict[str, int], str]] = {}
    for line in lines:
        parts = line.split("|", 2)
        if len(parts) != 3 or not all(part.strip() for part in parts):
            raise ValueError(f"invalid guideline decline: {line}")
        name, pinned, why = parts
        if name in found:
            raise ValueError(f"duplicate guideline decline: {name}")
        counts: dict[str, int] = {}
        for item in pinned.split(","):
            output, separator, raw = item.partition("=")
            if (
                not separator
                or not output
                or output in counts
                or not raw.isdecimal()
                or int(raw) < 1
            ):
                raise ValueError(f"invalid guideline output count: {item}")
            counts[output] = int(raw)
        found[name] = (counts, why)
    return found


def scope(
    report: drc_report_pb2.DrcReport,
    signoff: signoff_pb2.SignoffReport,
    matched: Collection[str],
) -> tuple[dict[str, int], list[str]]:
    """Count deck markers outside matching intent and compare shared cuts,
    of the guideline IDs that the matched cuts' check judges, `matched`."""
    judged = {
        (item.output, item.cut.x0, item.cut.y0, item.cut.x1, item.cut.y1): item
        for item in signoff.matched_cut_guidelines
    }
    deck: set[tuple[str, int, int, int, int]] = set()
    outside: dict[str, int] = defaultdict(int)
    for name, findings in grouped(report).items():
        if name not in matched:
            continue
        for finding in findings:
            for place in finding.violation.places:
                if not place.HasField("bounds_nm") or place.cell != report.cell:
                    outside[name] += 1
                    continue
                rect = place.bounds_nm
                key = (name, rect.x0, rect.y0, rect.x1, rect.y1)
                if key in judged:
                    deck.add(key)
                else:
                    outside[name] += 1
    errors = []
    for key, item in judged.items():
        failed = item.enclosure_nm < item.required_nm
        if failed != (key in deck):
            errors.append(
                f"{key[0]} at ({key[1]}, {key[2]}) nm: deck and matched_cuts disagree"
            )
    return dict(outside), errors


def problems(
    report: drc_report_pb2.DrcReport,
    accepted: Mapping[str, tuple[dict[str, int], str]],
    judged: Collection[str],
    matched: Collection[str],
    signoff: signoff_pb2.SignoffReport | None = None,
    relaxed_widths: Collection[str] = (),
    end_pads: Collection[str] = (),
) -> list[str]:
    """Unaccepted findings, changed pins, and obsolete declines, but of the
    guideline IDs that Ledare's checks judge, `judged`, `matched` the
    matched cuts' among them, which their checks hold; and G13's findings
    that nothing explains, or that differ from the block's decline of
    `G13`. The findings of `relaxed_widths`, the guidelines that find
    parallel least-width lines, are less those that a `least_widths`
    statement of `signoff` covers; those of `end_pads`, the guidelines
    that find narrow lines' end landings, are judged by their landings'
    provenance, a generated one's by the blocker that G13 recorded
    (`measured_pad_blocker`). Each set is the PDK's answer
    (`Signoff.package_guidelines`)."""
    groups = {
        name: [f for f in findings if not stated_width_why(f, signoff)]
        if name in relaxed_widths
        else findings
        for name, findings in grouped(report).items()
    }
    errors: list[str] = []
    if signoff is not None:
        _, disagreements = scope(report, signoff, matched)
        errors.extend(disagreements)
    for name, (counts, _) in accepted.items():
        if name == "G13":
            # G13's check is Ledare's, its outputs no deck's; it is held
            # below.
            continue
        findings = groups.get(name, [])
        if name in end_pads:
            findings = [
                f
                for f in findings
                if f.source == cell_pb2.Shape.BLOCK and not stated_pad_why(f, signoff)
            ]
        if not findings or name in judged:
            errors.append(f"{name}: decline has no findings")
        outputs = {
            output.name for output in report.guidelines if output.guideline == name
        }
        errors.extend(
            f"{output} is not an output of {name}"
            for output in sorted(counts)
            if output not in outputs
        )
    for name, findings in groups.items():
        if not findings:
            continue
        if name in judged:
            continue
        if name in end_pads:
            findings = [f for f in findings if not stated_pad_why(f, signoff)]
            block = [f for f in findings if f.source == cell_pb2.Shape.BLOCK]
            unknown = [f for f in findings if f.source == cell_pb2.Shape.UNKNOWN]
            generated_unexplained = [
                f
                for f in findings
                if f.source == cell_pb2.Shape.GENERATED
                and not measured_pad_blocker(f, signoff)
            ]
            if unknown:
                errors.append(
                    f"{name}: {len(unknown)} landing(s) have no recorded source: "
                    f"{places(unknown)}"
                )
            if generated_unexplained:
                errors.append(
                    f"{name}: {len(generated_unexplained)} generated landing(s) "
                    "with no recorded blocker, where Ledare's end-pad reading "
                    f"and the deck's differ: {places(generated_unexplained)}"
                )
            findings = block
            if not findings:
                continue
        entry = accepted.get(name)
        if entry is None:
            errors.append(
                f"{name}: {len(findings)} undeclined guideline finding(s): "
                f"{places(findings)}"
            )
        elif output_counts(findings) != entry[0]:
            errors.append(
                f"{name}: findings differ from the block's pinned output "
                f"counts {entry[0]}; found {output_counts(findings)} at "
                f"{places(findings)}"
            )
    if signoff is not None:
        unaccepted = [
            line
            for line in signoff.g13_lines
            if not (line.why and line.statement in G13_EXPLAINED)
        ]
        by_layer: dict[str, int] = defaultdict(int)
        for line in unaccepted:
            by_layer[
                f"G13_{line.kind}_{line.layer}" if line.kind else f"G13_{line.layer}"
            ] += 1
        entry = accepted.get("G13")
        if entry is None and unaccepted:
            for kind, what in G13_KINDS.items():
                found = [line for line in unaccepted if line.kind == kind]
                if not found:
                    continue
                errors.append(
                    f"G13: {len(found)} {what} and no statement, recorded "
                    "outcome or decline: "
                    + "; ".join(
                        f"{line.cell} {line.net} {line.layer} at "
                        f"({line.line.x0}, {line.line.y0}) nm"
                        for line in found
                    )
                )
        elif entry is not None and dict(by_layer) != entry[0]:
            errors.append(
                f"G13: findings differ from the block's pinned output "
                f"counts {entry[0]}; found {dict(by_layer)}"
            )
    return errors
