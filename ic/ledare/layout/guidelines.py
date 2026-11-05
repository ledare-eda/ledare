"""Guideline findings, their output-count pins, and Ledare's verdict.

The package keeps guideline outputs apart from mandatory rules, and its
report gives each its published guideline ID (`drc.Rule.guideline`). A
block's decline accepts output names and their finding counts. A changed
place appears in the committed sign-off page. The guideline IDs that a
check of Ledare's judges in the deck's place are the PDK's answer
(`Signoff.package_guidelines`), which callers pass as sets: the matched
cuts' outputs are scoped by the sign-off check's matching intent and
judged there.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Collection, Mapping, Sequence
from dataclasses import dataclass

from ic.drc import report_pb2, rules_pb2
from ic.ledare.layout import cell_pb2, drc_report_pb2
from ic.ledare.layout.signoff import report_pb2 as signoff_pb2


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
) -> list[str]:
    """Unaccepted findings, changed pins, and obsolete declines, but of the
    guideline IDs that Ledare's checks judge, `judged`, `matched` the
    matched cuts' among them, which their checks hold."""
    groups = grouped(report)
    errors: list[str] = []
    if signoff is not None:
        _, disagreements = scope(report, signoff, matched)
        errors.extend(disagreements)
    for name, (counts, _) in accepted.items():
        findings = groups.get(name, [])
        if name == "DMF.5":
            findings = [f for f in findings if f.source == cell_pb2.Shape.BLOCK]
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
        if name == "DMF.5":
            block = [f for f in findings if f.source == cell_pb2.Shape.BLOCK]
            unknown = [f for f in findings if f.source == cell_pb2.Shape.UNKNOWN]
            if unknown:
                errors.append(
                    f"DMF.5: {len(unknown)} landing(s) have no recorded source: "
                    f"{places(unknown)}"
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
    return errors
