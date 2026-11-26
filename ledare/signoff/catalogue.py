"""The hazards of a PDK's catalogue (`Signoff` in
ledare/pdk/signoff.proto),
found by reflection, not by a list of names, so that a hazard added to the
catalogue reaches every reader at once: each hazard with the PDK's answer
(`hazards`, hazards.py's); what a PDK leaves unanswered (`unanswered`),
which ledare/layout/tech_test.py's `DescriptorTest` holds every PDK to;
and the hazards that a deck answers, by which the DRC test and the
conformance suite tell a hazard's rules from DRC's own (`decked`,
`claims`). Each reads the whole catalogue, the descriptor's answers with
the sign-off file's (`signoff.load`).

The judging is the crate `catalogue`'s (catalogue.rs), a judge's, which
finds the hazards from the catalogue's descriptors as the crate
`signoff_hazards` does, and which this gives through its binding,
`_catalogue`, until the tests' program is Rust
(proposals/layout_in_rust.md, step 16i-15): a message crosses as the bytes
of its known fields (`listing.known_fields`), a str as its code points."""

from __future__ import annotations

from drc import decks_pb2
from ledare import listing
from ledare.pdk import pdk_pb2, signoff_pb2
from ledare.signoff import _catalogue
from ledare.signoff.hazards import hazards

__all__ = ["DECKS", "UNNAMED", "WHOLE", "claims", "decked", "hazards", "unanswered"]

_decks, _whole, _unnamed = _catalogue.decks()

# The package's deck ids that a hazard's answer may name, by the deck's
# kind (`DeckRules.Deck`), the crate's.
DECKS: dict[int, str] = dict(_decks)

# The decks of one hazard, every violation of which is the hazard's, so
# that an answer names none of their rules: Magic's antenna check, which
# describes its rules by plane, without names.
WHOLE = frozenset(_whole)

# The decks whose rules have no names in their reports (`DrcRule.name`),
# only descriptions, so that no answer can name the rules that report its
# hazard, nor a test check them: Magic's DRC, until its rules carry names.
UNNAMED = frozenset(_unnamed)


def _named(value: object) -> str:
    """The name of `value`'s type for a refusal's words, read through
    `type`'s own descriptor, so that no hook of its metaclass runs."""
    return type.__dict__["__name__"].__get__(type(value))


def _exactly(value: object, kind: type, what: str) -> None:
    """A TypeError of `value`, `what`, unless it is exactly of `kind`: a
    message of another type would cross as its bytes, read as the other's."""
    if type(value) is not kind:
        raise TypeError(f"{what} is a {kind.__name__}, not {_named(value)}")


def decked(answers: signoff_pb2.Signoff) -> dict[str, pdk_pb2.DeckRules]:
    """The hazards that `answers`, a PDK's whole catalogue, answers by a
    deck, by their fields' names, in the catalogue's order, with the deck
    and its rules, the catalogue's own messages. A TypeError of a catalogue
    that isn't exactly a Signoff."""
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    return {
        name: getattr(answers, name).deck
        for name in _catalogue.decked(listing.known_fields(answers))
    }


def claims(answer: pdk_pb2.DeckRules, kind: pdk_pb2.DeckRules.Deck, rule: str) -> bool:
    """Whether `answer` claims for its hazard the rule named `rule`
    (`DrcRule.name`) of a deck of `kind` that ran (`DrcDeck.kind`): a rule
    that it names of the deck that it names, or any of a deck of the hazard
    alone (`WHOLE`). `answer` is exactly a DeckRules, `kind` an exact int
    and `rule` an exact str, as a report's fields are: a TypeError of
    another, a bool or a subclass among them, before anything is read."""
    _exactly(answer, pdk_pb2.DeckRules, "an answer")
    _exactly(kind, int, "a deck's kind")
    _exactly(rule, str, "a rule")
    return _catalogue.claims(
        listing.known_fields(answer), kind, rule.encode("utf-8", "surrogatepass")
    )


def unanswered(config: decks_pb2.Decks, answers: signoff_pb2.Signoff) -> list[str]:
    """What `answers`, the whole catalogue of `config`'s PDK
    (`signoff.load`), leaves unanswered, a line per hazard: a hazard unset
    or with an empty answer; figures that are empty or without their source;
    a deck that the package doesn't run, or without the rules that report
    the hazard, or with rules where the deck is the hazard's alone
    (`WHOLE`), or whose rules have no names to answer by (`UNNAMED`), or
    that claims a rule that another hazard's answer claims too (`claims`),
    as the DRC test lists a rule under one hazard's key; an unchecked hazard
    without a reason. The catalogue is read before the configuration, as
    the Python read it: a TypeError of a catalogue that isn't exactly a
    Signoff, then of a configuration that isn't exactly a Decks, before
    either is read."""
    _exactly(answers, signoff_pb2.Signoff, "a catalogue")
    _exactly(config, decks_pb2.Decks, "a configuration")
    answered = listing.known_fields(answers)
    found, refused = _catalogue.unanswered(listing.known_fields(config), answered)
    if refused is not None:
        raise AttributeError(refused)
    return found
