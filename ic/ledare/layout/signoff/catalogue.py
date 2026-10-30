"""The hazards of a PDK descriptor's catalogue (`Signoff` in
ic/ledare/pdk/pdk.proto), found by reflection, not by a list of names, so
that a hazard added to the catalogue reaches every reader at once: each
hazard with the descriptor's answer (`hazards`); what a descriptor leaves
unanswered (`unanswered`), which ic/ledare/layout/tech_test.py's
`DescriptorTest` holds every descriptor to; and the hazards that a deck
answers, by which the DRC test and the conformance suite tell a hazard's
rules from DRC's own (`decked`, `claims`)."""

from __future__ import annotations

from collections.abc import Iterator
from typing import Any

from ic.ledare.pdk import pdk_pb2

# The decks that a hazard's answer may name, by the field of `Verification`
# that runs each.
DECKS = {
    pdk_pb2.DeckRules.MAGIC_DRC: "magic_drc",
    pdk_pb2.DeckRules.KLAYOUT_DRC: "klayout_drc",
    pdk_pb2.DeckRules.MAGIC_ANTENNA: "magic_antenna",
}

# The decks of one hazard, every violation of which is the hazard's, so
# that an answer names none of their rules: Magic's antenna check, which
# describes its rules by plane, without names.
WHOLE = frozenset({pdk_pb2.DeckRules.MAGIC_ANTENNA})

# The decks whose rules have no names in their reports (`DrcRule.name`),
# only descriptions, so that no answer can name the rules that report its
# hazard, nor a test check them: Magic's DRC, until its rules carry names.
UNNAMED = frozenset({pdk_pb2.DeckRules.MAGIC_DRC})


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


def decked(descriptor: pdk_pb2.Pdk) -> dict[str, pdk_pb2.DeckRules]:
    """The hazards that `descriptor` answers by a deck, by their fields'
    names, in the catalogue's order, with the deck and its rules."""
    return {
        name: hazard.deck
        for name, hazard in hazards(descriptor)
        if hazard is not None and hazard.WhichOneof("answer") == "deck"
    }


def claims(answer: pdk_pb2.DeckRules, kind: pdk_pb2.DeckRules.Deck, rule: str) -> bool:
    """Whether `answer` claims for its hazard the rule named `rule`
    (`DrcRule.name`) of a deck of `kind` that ran (`DrcDeck.kind`): a rule
    that it names of the deck that it names, or any of a deck of the hazard
    alone (`WHOLE`)."""
    return kind == answer.deck and (kind in WHOLE or rule in answer.rules)


def unanswered(descriptor: pdk_pb2.Pdk) -> list[str]:
    """What `descriptor` leaves unanswered of the catalogue, a line per
    hazard: a hazard unset or with an empty answer; figures that are empty
    or without their source; a deck that the descriptor doesn't run, or
    without the rules that report the hazard, or with rules where the deck
    is the hazard's alone (`WHOLE`), or whose rules have no names to answer
    by (`UNNAMED`), or that claims a rule that another hazard's answer
    claims too (`claims`), as the DRC test lists a rule under one hazard's
    key; an unchecked hazard without a reason."""
    found: list[str] = []
    answered: dict[str, pdk_pb2.DeckRules] = {}
    for name, answer in decked(descriptor).items():
        for other, earlier in answered.items():
            if answer.deck != earlier.deck:
                continue
            shared = (
                ["every rule"]
                if answer.deck in WHOLE
                else sorted(set(answer.rules) & set(earlier.rules))
            )
            if shared:
                found.append(
                    f"{name}: claims {', '.join(shared)} of its deck, as {other} does"
                )
        answered[name] = answer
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
            if hazard.deck.deck in WHOLE:
                if hazard.deck.rules:
                    found.append(f"{name}: rules of a deck that checks it alone")
            elif hazard.deck.deck in UNNAMED:
                found.append(f"{name}: a deck whose rules have no names to answer by")
            elif not hazard.deck.rules:
                found.append(f"{name}: a deck without the rules that report it")
        else:
            if not getattr(hazard, answer).ListFields():
                found.append(f"{name}: empty figures")
            if not hazard.source:
                found.append(f"{name}: figures without their source")
    return found
