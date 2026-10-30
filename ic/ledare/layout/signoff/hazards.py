"""The hazards of a PDK descriptor's catalogue (`Signoff` in
ic/ledare/pdk/pdk.proto), found by reflection, not by a list of names, so
that a hazard added to the catalogue reaches every reader at once, each
with the descriptor's answer. A library of its own, so that the checks'
report (report.py), which an action's program loads, and the catalogue's
judging (catalogue.py), which no action's program may contain, both read
the hazards one way."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from ic.ledare.pdk import pdk_pb2


def hazards(descriptor: pdk_pb2.Pdk) -> Iterator[tuple[str, Any]]:
    """Each hazard of the catalogue, by its field's name, in the
    catalogue's order, with `descriptor`'s answer to it, its message, or
    None where `descriptor` leaves it unset."""
    catalogue = pdk_pb2.Signoff.DESCRIPTOR
    assert catalogue is not None
    signoff = descriptor.signoff
    for field in catalogue.fields:
        name = field.name
        yield name, getattr(signoff, name) if signoff.HasField(name) else None
