"""A layout's sign-off report on a PDK (`SignoffReport` in
ic/ledare/layout/verification.proto): what the checks found of the hazards
of the descriptor's catalogue, to which each check adds its findings, and
every hazard that the descriptor answers as unchecked, with its reason, as
the sign-off table shows them (ic/ledare/docs/proposals/signoff.md, "The
generic checks")."""

from __future__ import annotations

from ic.ledare.layout import verification_pb2
from ic.ledare.layout.signoff import catalogue
from ic.ledare.pdk import pdk_pb2
from ic.ledare.pdk.pdk import Pdk


def unchecked(descriptor: pdk_pb2.Pdk) -> list[verification_pb2.UncheckedHazard]:
    """Each hazard of `descriptor`'s catalogue that it answers as
    unchecked, with its reason, in the catalogue's order
    (`catalogue.hazards`)."""
    return [
        verification_pb2.UncheckedHazard(hazard=name, reason=hazard.unchecked.reason)
        for name, hazard in catalogue.hazards(descriptor)
        if hazard is not None and hazard.WhichOneof("answer") == "unchecked"
    ]


def report(cell: str, pdk: Pdk) -> verification_pb2.SignoffReport:
    """The report of `cell`, a layout's top cell, on `pdk`, before any
    check adds its findings: the hazards that its descriptor answers as
    unchecked."""
    return verification_pb2.SignoffReport(
        cell=cell, pdk=pdk.name, unchecked=unchecked(pdk.descriptor)
    )
