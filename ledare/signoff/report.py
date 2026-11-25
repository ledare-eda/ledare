"""A layout's sign-off report on a PDK (`SignoffReport` in
ledare/signoff/report.proto): what the checks found of the hazards
of the PDK's catalogue, to which each check adds its findings, and every
hazard that the PDK answers as unchecked, with its reason, as the sign-off
table shows them (docs/proposals/done/signoff.md, "The generic
checks"): begun by the crate `signoff_report` (report.rs), the sign-off
report action's program's, through `ledare.signoff._report`."""

from __future__ import annotations

from ledare.pdk import signoff_pb2
from ledare.signoff import _report, report_pb2
from ledare.signoff.hazards import hazards


def answered(answers: signoff_pb2.Signoff) -> list[tuple[str, str | None, str]]:
    """What the unchecked report reads of each hazard of `answers`, a PDK's
    whole catalogue, in the catalogue's order (`hazards`): the hazard, the
    member of its `answer` that `answers` sets, None where it sets none or
    leaves the hazard unset, and that member's reason where it is
    `unchecked`, else "". Read as this module read them before the crate,
    each unchecked hazard's reason set as protobuf sets it, which takes
    UTF-8 `bytes` and refuses what it refused, hazard by hazard, so that the
    crate's callers raise as it did, and of no other field, so that what
    crosses to the crate is these alone."""
    found: list[tuple[str, str | None, str]] = []
    for name, hazard in hazards(answers):
        member = hazard.WhichOneof("answer") if hazard is not None else None
        reason = ""
        if member == "unchecked":
            set_as = report_pb2.UncheckedHazard(
                hazard=name, reason=hazard.unchecked.reason
            )
            reason = set_as.reason
        found.append((name, member, reason))
    return found


def unchecked(answers: signoff_pb2.Signoff) -> list[report_pb2.UncheckedHazard]:
    """Each hazard of `answers`, a PDK's whole catalogue (`signoff.load`),
    that it answers as unchecked, with its reason, in the catalogue's order
    (`hazards`)."""
    return [
        report_pb2.UncheckedHazard(hazard=name, reason=reason)
        for name, reason in _report.unchecked(answered(answers))
    ]


def report(
    cell: str, pdk: str, answers: signoff_pb2.Signoff
) -> report_pb2.SignoffReport:
    """The report of `cell`, a layout's top cell, on `pdk`, whose whole
    catalogue is `answers` (`signoff.load`), before any check adds its
    findings: the hazards that it answers as unchecked. The answers are read
    first, then `cell` and `pdk` are set as protobuf sets them, which takes
    `None` for unset and UTF-8 `bytes`, and refuses what it refused, as the
    report was built before the crate."""
    answers_read = answered(answers)
    names = report_pb2.SignoffReport(cell=cell, pdk=pdk)
    return report_pb2.SignoffReport.FromString(
        _report.report(names.cell, names.pdk, answers_read)
    )
