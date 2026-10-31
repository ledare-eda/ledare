"""A layout's sign-off report on a PDK (`SignoffReport` in
ic/ledare/layout/signoff/report.proto): what the checks found of the hazards
of the PDK's catalogue, to which each check adds its findings, and every
hazard that the PDK answers as unchecked, with its reason, as the sign-off
table shows them (ic/ledare/docs/proposals/done/signoff.md, "The generic
checks")."""

from __future__ import annotations

from ic.ledare.layout.signoff import report_pb2
from ic.ledare.layout.signoff.hazards import hazards
from ic.ledare.pdk import signoff_pb2


def unchecked(answers: signoff_pb2.Signoff) -> list[report_pb2.UncheckedHazard]:
    """Each hazard of `answers`, a PDK's whole catalogue (`signoff.load`),
    that it answers as unchecked, with its reason, in the catalogue's order
    (`hazards`)."""
    return [
        report_pb2.UncheckedHazard(hazard=name, reason=hazard.unchecked.reason)
        for name, hazard in hazards(answers)
        if hazard is not None and hazard.WhichOneof("answer") == "unchecked"
    ]


def report(
    cell: str, pdk: str, answers: signoff_pb2.Signoff
) -> report_pb2.SignoffReport:
    """The report of `cell`, a layout's top cell, on `pdk`, whose whole
    catalogue is `answers` (`signoff.load`), before any check adds its
    findings: the hazards that it answers as unchecked."""
    return report_pb2.SignoffReport(cell=cell, pdk=pdk, unchecked=unchecked(answers))
