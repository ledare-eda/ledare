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
from collections.abc import Callable, Collection, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from google.protobuf.message import DecodeError
from python.runfiles import runfiles

from drc import report_pb2, rules_pb2
from ledare import exceptions_pb2
from ledare.layout import cell_pb2
from ledare.signoff import report_pb2 as signoff_pb2
from ledare.signoff.drc import drc_report_pb2

# The blocker that G13's end-pad pass records where a block's
# `no_notch_fill` statement keeps out a pad that needs a same-net fill
# (relaxed_rules.STATED_FILL), with the statement's reason beside it.
NO_NOTCH_FILL = "no_notch_fill"
# The blocker that it records where the metal there already covers the
# pad (relaxed_rules.COVERED): the end is padded.
ALREADY_COVERED = "already covered"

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
    """Why a DFM.2 marker's line keeps the least width, if stated: the
    reason of a stated line that the marker meets, where each drawing whose
    least-width line meets it (`StatedLeastWidth.scope`), a line that it
    drew unstated among them (`unstated_least_widths`), states a line that
    it meets; "" where none does, or where one drawing's line meets it
    unstated and none of that drawing's that meets it is stated, as a
    wire that a cell continues from a subcell's stated one, or a line
    beside it."""
    if signoff is None:
        return ""
    layer = "m" + finding.output.rsplit("Metal", 1)[-1]
    for place in finding.violation.places:
        if not place.HasField("bounds_nm"):
            continue
        stated = [
            line for line in signoff.stated_least_widths if _meets(line, place, layer)
        ]
        unstated = {
            line.scope
            for line in signoff.unstated_least_widths
            if _meets(line, place, layer)
        }
        if stated and not unstated - {line.scope for line in stated}:
            return stated[0].why
    return ""


def _meets(
    line: signoff_pb2.StatedLeastWidth, place: report_pb2.Place, layer: str
) -> bool:
    """Whether `line`, of `layer`, shares area with a marker's `place`, in
    its cell."""
    r, s = place.bounds_nm, line.line
    return (
        line.cell == place.cell
        and line.layer == layer
        and max(r.x0, s.x0) < min(r.x1, s.x1)
        and max(r.y0, s.y0) < min(r.y1, s.y1)
    )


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


def _pad_cut(finding: Finding) -> str:
    """The cut layer of a DMF.5 output: "DMF.5_Via1_Metal1"'s via1, and
    the contact's for "DMF.5_Contact_Poly2"; "" where it names none."""
    parts = finding.output.split("_")
    return parts[1].lower() if len(parts) > 2 else ""


def _stated_at(
    finding: Finding, signoff: signoff_pb2.SignoffReport
) -> list[signoff_pb2.StatedNoEndPad]:
    """The `no_end_pads` statements at a DMF.5 marker's cut, of its layer,
    on its metal, of whichever drawing drew the cut."""
    layer, metal = _pad_cut(finding), _pad_metal(finding)
    return [
        stated
        for stated in signoff.stated_no_end_pads
        if stated.metal == metal
        and stated.cut.layer == layer
        and _at_cut(finding, stated.cell, stated.cut.rect)
    ]


def _end_reasons(
    finding: Finding, signoff: signoff_pb2.SignoffReport
) -> list[tuple[bool, str, signoff_pb2.EndPadFinding | None]] | None:
    """Each end at a DMF.5 marker's cut, of its layer, on its metal, that
    the marker may be of, with its own reason, whether a statement's and
    which; None where an end says no reason. An end is one of the cut's
    ends in a cell, by its direction: one that G13's end-pad pass judged
    (`end_pads`), or one that the sign-off read at a stated cut among the
    assembled metal (`end_pad_landings`), with each drawing whose metal
    draws it. An end that the pass padded, or found already covered, is no
    end that the marker is of; any other's reason is a blocker that the
    pass measured, else a statement of each drawing that draws it, the
    drawing that drew the cut's at the cut (`StatedNoEndPad.scope`) or the
    one that its own outcome names, an end that no landing gives drawn by
    the drawings whose outcomes judged it. So a block's statement at its cut explains no end that
    its parent's metal draws there, nor one drawing's reason another's
    end, nor a cut's another cut's on another layer at the same place."""
    layer, metal = _pad_cut(finding), _pad_metal(finding)
    stated: dict[tuple[str, str], str] = {}
    for s in _stated_at(finding, signoff):
        stated.setdefault((s.cell, s.scope), s.why)
    ends: dict[tuple[str, str], tuple[list[signoff_pb2.EndPadFinding], set[str]]] = {}
    for outcome in signoff.end_pads:
        if (
            outcome.metal == metal
            and outcome.cut.layer == layer
            and _at_cut(finding, outcome.cell, outcome.cut.rect)
        ):
            ends.setdefault((outcome.cell, outcome.along), ([], set()))[0].append(
                outcome
            )
    for landing in signoff.end_pad_landings:
        if (
            landing.metal == metal
            and landing.cut.layer == layer
            and _at_cut(finding, landing.cell, landing.cut.rect)
        ):
            ends.setdefault((landing.cell, landing.along), ([], set()))[1].add(
                landing.scope
            )
    found: list[tuple[bool, str, signoff_pb2.EndPadFinding | None]] = []
    for (cell, _), (outcomes, drawers) in ends.items():
        if any(o.drawn or o.blocker == ALREADY_COVERED for o in outcomes):
            continue
        blocker = next((o for o in outcomes if o.blocker), None)
        if blocker is not None:
            found.append((False, blocker.blocker, blocker))
            continue
        own = {o.scope: o.statement_why for o in outcomes if o.statement_why}
        whys = [
            stated.get((cell, d)) or own.get(d, "")
            for d in sorted(drawers or {o.scope for o in outcomes})
        ]
        why = whys[0] if whys and all(whys) else ""
        if not why:
            return None
        found.append((True, why, outcomes[0] if outcomes else None))
    return found


def stated_pad_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a DMF.5 marker's cut keeps its end without a pad, as a block's
    `no_end_pads` statement says; "" where none covers it. There must be
    evidence of each end that the marker may be of, each its own drawing's
    statement's (`_end_reasons`): a subcell's statement explains no end of
    its placer's where the placer's metal lands on the subcell's cut, nor
    one that a blocker keeps, which `measured_pad_blocker` gives, nor a
    marker at a cut where no end is known."""
    if signoff is None:
        return ""
    reasons = _end_reasons(finding, signoff)
    if not reasons or not all(stated for stated, _, _ in reasons):
        return ""
    return reasons[0][1]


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
    of DMF.5 and the deck's, or where another end that it left without a
    pad at the cut, of whichever drawing judged it, says no reason of its
    own (`_end_reasons`)."""
    if signoff is None:
        return ""
    reasons = _end_reasons(finding, signoff) or []
    return next((why for stated, why, _ in reasons if not stated), "")


def stated_fill_why(finding: Finding, signoff: signoff_pb2.SignoffReport | None) -> str:
    """Why a generated DMF.5 marker's cut keeps its end without a pad that
    needs G13's same-net fill, as a block's `no_notch_fill` statement
    says; "" where none keeps it out, or where another end at the cut that
    the pass left without a pad says no reason of its own
    (`_end_reasons`)."""
    if signoff is None:
        return ""
    reasons = _end_reasons(finding, signoff) or []
    return next(
        (
            outcome.statement_why
            for stated, why, outcome in reasons
            if not stated and why == NO_NOTCH_FILL and outcome is not None
        ),
        "",
    )


def unflagged_ends(
    findings: Sequence[Finding], signoff: signoff_pb2.SignoffReport, cell: str
) -> list[signoff_pb2.EndPadFinding]:
    """The ends in `cell` that G13's end-pad pass left without a pad, but
    for those that it found already covered, where `findings`, the markers
    of the PDK's guideline of end pads, have none of the end's cut layer on
    its metal at its cut: each at a cut that Ledare generated, the only
    cuts that the pass judges, where Ledare's reading of the guideline and
    the deck's differ, as a generated marker without a recorded blocker is
    the other way (`measured_pad_blocker`). A marker names its cut and
    metal but no direction, so an end is flagged by any marker at its cut
    on its metal."""
    flagged = [
        (finding, _pad_cut(finding), _pad_metal(finding)) for finding in findings
    ]
    return [
        outcome
        for outcome in signoff.end_pads
        if outcome.cell == cell
        and not outcome.drawn
        and outcome.blocker != ALREADY_COVERED
        and not any(
            layer == outcome.cut.layer
            and metal == outcome.metal
            and _at_cut(finding, cell, outcome.cut.rect)
            for finding, layer, metal in flagged
        )
    ]


def _ends(outcomes: Sequence[signoff_pb2.EndPadFinding]) -> str:
    """Each end that G13's end-pad pass left without a pad, for a reviewer:
    its cut, metal, place and why, by its blocker or statement."""
    return "; ".join(
        f"{o.cell} {o.cut.layer} of {o.cut.net} on {o.metal} at "
        f"({o.cut.rect.x0}, {o.cut.rect.y0}, {o.cut.rect.x1}, {o.cut.rect.y1}) nm"
        f"{f' along {o.along}' if o.along else ''}"
        f"{f' by {o.scope}' if o.scope else ''}: "
        f"{o.blocker or f'no_end_pads, {o.statement_why}'}"
        for o in outcomes
    )


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def listed_declines(
    paths: Sequence[str],
    *,
    locate: Callable[[str], Path] = _runfile,
) -> dict[str, tuple[dict[str, int], str]]:
    """Read extracted `GuidelineDeclines` binary files into
    `{guideline: ({output: count}, why)}`."""
    found: dict[str, tuple[dict[str, int], str]] = {}
    for path in paths:
        message = exceptions_pb2.GuidelineDeclines()
        try:
            resolved = locate(path)
            raw = resolved.read_bytes()
        except OSError as error:
            raise ValueError(
                f"cannot read GuidelineDeclines from {path}: {error}"
            ) from error
        try:
            message.ParseFromString(raw)
        except DecodeError as error:
            raise ValueError(
                f"corrupt GuidelineDeclines in {resolved}: {error}"
            ) from error
        for entry in message.declines:
            name = entry.guideline
            why = entry.why
            if not name.strip() or not why.strip() or not entry.outputs:
                raise ValueError(f"invalid guideline decline in {path}: {name!r}")
            if name in found:
                raise ValueError(f"duplicate guideline decline: {name}")
            counts: dict[str, int] = {}
            for output in entry.outputs:
                if (
                    not output.HasField("name")
                    or not output.name
                    or not output.HasField("count")
                    or output.count < 1
                    or output.name in counts
                ):
                    raise ValueError(
                        f"invalid guideline output count for {name} in {path}: "
                        f"{output.name}={output.count}"
                    )
                counts[output.name] = output.count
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
    (`measured_pad_blocker`), and each end that G13's pass left without a
    pad where they find none fails (`unflagged_ends`). Each set is the
    PDK's answer (`Signoff.package_guidelines`)."""
    found = grouped(report)
    groups = {
        name: [f for f in findings if not stated_width_why(f, signoff)]
        if name in relaxed_widths
        else findings
        for name, findings in found.items()
    }
    errors: list[str] = []
    if signoff is not None:
        _, disagreements = scope(report, signoff, matched)
        errors.extend(disagreements)
        for name in sorted(end_pads):
            if name not in found:
                continue
            unflagged = unflagged_ends(found[name], signoff, report.cell)
            if unflagged:
                errors.append(
                    f"{name}: {len(unflagged)} end(s) that G13's end-pad pass left "
                    "without a pad, where the deck finds none, where Ledare's "
                    f"end-pad reading and the deck's differ: {_ends(unflagged)}"
                )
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
