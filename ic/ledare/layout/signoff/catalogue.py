"""The hazards of a PDK descriptor's catalogue (`Signoff` in
ic/ledare/pdk/pdk.proto), found by reflection, not by a list of names, so
that a hazard added to the catalogue reaches every reader at once: each
hazard with the descriptor's answer (`hazards`), and what a descriptor
leaves unanswered (`unanswered`), which ic/ledare/layout/tech_test.py's
`DescriptorTest` holds every descriptor to."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from ic.ledare.pdk import pdk_pb2

# The decks that a hazard's answer may name, by the field of `Verification`
# that runs each.
DECKS = {
    pdk_pb2.DeckRules.MAGIC_DRC: "magic_drc",
    pdk_pb2.DeckRules.KLAYOUT_DRC: "klayout_drc",
}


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


def unanswered(descriptor: pdk_pb2.Pdk) -> list[str]:
    """What `descriptor` leaves unanswered of the catalogue, a line per
    hazard: a hazard unset or with an empty answer; figures that are empty
    or without their source; a deck that the descriptor doesn't run, or
    without the rules that report the hazard; an unchecked hazard without
    a reason."""
    found: list[str] = []
    for name, hazard in hazards(descriptor):
        if hazard is None:
            found.append(f"{name}: unanswered")
            continue
        answer = hazard.WhichOneof("answer")
        if answer is None:
            found.append(f"{name}: an empty answer")
        elif answer == "unchecked":
            if not hazard.unchecked.reason:
                found.append(f"{name}: unchecked without a reason")
        elif answer == "deck":
            runs = DECKS.get(hazard.deck.deck)
            if runs is None or not descriptor.verification.HasField(runs):
                found.append(f"{name}: a deck that the descriptor doesn't run")
            if not hazard.deck.rules:
                found.append(f"{name}: a deck without the rules that report it")
        else:
            if not getattr(hazard, answer).ListFields():
                found.append(f"{name}: empty figures")
            if not hazard.source:
                found.append(f"{name}: figures without their source")
    return found
