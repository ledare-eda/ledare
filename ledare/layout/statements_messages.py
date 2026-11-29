# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The layout's statements as messages (statements.proto), both ways:
`message_of` and `statement_of_message`, each of the same frozen records
that statements.py holds (`Stated`), a statement's class its oneof's case,
each tuple a repeated field in its order and each word of a fixed set an
enum (docs/proposals/done/lowering.md, "The messages and the
program"). The kinds that a block's parameters or a cell already hold reuse
their messages: parameters.proto's `SingleCuts` and `NoMatchedEnclosures`,
and cell.proto's `RelaxationStatement`, the six relaxations told apart by
their field of the oneof, and `AllowUnrelatedConductors`.

The way back refuses, with a ValueError, what the records can't hold or
what `Layout.state` would refuse: a oneof left unset or an enum
UNSPECIFIED or of a value that the file doesn't know, naming the field;
and a statement that `stated_problem` refuses, in its words."""

from __future__ import annotations

from collections.abc import Mapping
from typing import TypeVar

from ledare import parameters_pb2
from ledare.layout import cell_pb2, statements_pb2
from ledare.layout.statements import (
    Alike,
    AllowUnrelatedConductors,
    Cleared,
    CutChoices,
    LeastEnclosures,
    LeastEndCaps,
    LeastSpaces,
    LeastWidths,
    NoEndPads,
    NoMatchedEnclosures,
    NoNotchFill,
    Ordered,
    SameMetal,
    Shielded,
    Sided,
    SingleCuts,
    Spaced,
    Stated,
    TwoCuts,
    Widened,
    stated_problem,
)

_E = TypeVar("_E", bound=int)

_COVERAGES: dict[str, statements_pb2.SameMetal.Coverage] = {
    "none": statements_pb2.SameMetal.NONE,
    "equal": statements_pb2.SameMetal.EQUAL,
}
_RELATIONS: dict[str, statements_pb2.Ordered.Relation] = {
    "left of": statements_pb2.Ordered.LEFT_OF,
    "right of": statements_pb2.Ordered.RIGHT_OF,
    "below": statements_pb2.Ordered.BELOW,
    "above": statements_pb2.Ordered.ABOVE,
}
_AXES: dict[str, statements_pb2.TwoCuts.Axis] = {
    "x": statements_pb2.TwoCuts.X,
    "y": statements_pb2.TwoCuts.Y,
}
_MODES: dict[str, statements_pb2.CutChoices.Mode] = {
    "auto": statements_pb2.CutChoices.AUTO,
    "heuristic": statements_pb2.CutChoices.HEURISTIC,
}

# The six relaxations, each the oneof's field that holds it, a
# `RelaxationStatement` of its nets, layers and reason.
_RELAXATIONS: dict[
    str,
    type[LeastWidths]
    | type[NoEndPads]
    | type[NoNotchFill]
    | type[LeastEndCaps]
    | type[LeastEnclosures]
    | type[LeastSpaces],
] = {
    "least_widths": LeastWidths,
    "no_end_pads": NoEndPads,
    "no_notch_fill": NoNotchFill,
    "least_end_caps": LeastEndCaps,
    "least_enclosures": LeastEnclosures,
    "least_spaces": LeastSpaces,
}


def message_of(statement: Stated) -> statements_pb2.Statement:
    """``statement`` as a message, its tuples in their order. A ValueError
    where a field holds a word that its enum doesn't, as a same metal's
    coverage other than "none" and "equal"."""
    if isinstance(statement, Shielded):
        return statements_pb2.Statement(
            shielded=statements_pb2.Shielded(net=statement.net, by=statement.by)
        )
    if isinstance(statement, Cleared):
        return statements_pb2.Statement(
            cleared=statements_pb2.Cleared(rows=list(statement.rows))
        )
    if isinstance(statement, Alike):
        return statements_pb2.Statement(
            alike=statements_pb2.Alike(
                gaps=[
                    statements_pb2.AlikeGap(upper=upper, lower=lower)
                    for upper, lower in statement.gaps
                ],
                why=statement.why,
            )
        )
    if isinstance(statement, Spaced):
        return statements_pb2.Statement(
            spaced=statements_pb2.Spaced(
                a=list(statement.a), b=list(statement.b), times=statement.times
            )
        )
    if isinstance(statement, Widened):
        return statements_pb2.Statement(
            widened=statements_pb2.Widened(
                nets=list(statement.nets),
                nm=statement.nm,
                layers=list(statement.layers),
            )
        )
    if isinstance(statement, SameMetal):
        return statements_pb2.Statement(
            same_metal=statements_pb2.SameMetal(
                members=list(statement.members),
                coverage=_to(_COVERAGES, statement.coverage, "coverage"),
            )
        )
    if isinstance(statement, SingleCuts):
        return statements_pb2.Statement(
            single_cuts=parameters_pb2.SingleCuts(
                nets=list(statement.nets), why=statement.why, at=list(statement.at)
            )
        )
    if isinstance(statement, NoMatchedEnclosures):
        return statements_pb2.Statement(
            no_matched_enclosures=parameters_pb2.NoMatchedEnclosures(
                devices=list(statement.devices), why=statement.why
            )
        )
    if isinstance(statement, AllowUnrelatedConductors):
        return statements_pb2.Statement(
            allow_unrelated_conductors=cell_pb2.AllowUnrelatedConductors(
                members=list(statement.members), why=statement.why
            )
        )
    if isinstance(statement, Ordered):
        return statements_pb2.Statement(
            ordered=statements_pb2.Ordered(
                first=statement.first,
                second=statement.second,
                relation=_to(_RELATIONS, statement.relation, "relation"),
                layers=list(statement.layers),
            )
        )
    if isinstance(statement, Sided):
        return statements_pb2.Statement(
            sided=statements_pb2.Sided(
                via=statement.via,
                other=statement.other,
                relation=_to(_RELATIONS, statement.relation, "relation"),
                layer=statement.layer,
                shape=statement.shape,
            )
        )
    if isinstance(statement, TwoCuts):
        return statements_pb2.Statement(
            two_cuts=statements_pb2.TwoCuts(
                at=list(statement.at), along=_to(_AXES, statement.along, "along")
            )
        )
    if isinstance(statement, CutChoices):
        return statements_pb2.Statement(
            cut_choices=statements_pb2.CutChoices(
                mode=_to(_MODES, statement.mode, "mode")
            )
        )
    field = next(f for f, kind in _RELAXATIONS.items() if isinstance(statement, kind))
    message = statements_pb2.Statement()
    getattr(message, field).CopyFrom(
        cell_pb2.RelaxationStatement(
            nets=list(statement.nets),
            layers=list(statement.layers),
            why=statement.why,
            at=list(statement.at) if isinstance(statement, NoEndPads) else [],
        )
    )
    return message


def statement_of_message(message: statements_pb2.Statement) -> Stated:
    """The statement that ``message`` holds: refused with a ValueError
    where its kind is unset, an enum is UNSPECIFIED or unknown, naming the
    field, or where `Layout.state` would refuse the statement, in the words
    of `stated_problem`."""
    statement = _statement(message)
    wrong = stated_problem(statement)
    if wrong:
        raise ValueError(wrong)
    return statement


def _statement(message: statements_pb2.Statement) -> Stated:
    kind = message.WhichOneof("kind")
    if kind == "shielded":
        return Shielded(message.shielded.net, message.shielded.by)
    if kind == "cleared":
        return Cleared(tuple(message.cleared.rows))
    if kind == "alike":
        return Alike(
            tuple((g.upper, g.lower) for g in message.alike.gaps), message.alike.why
        )
    if kind == "spaced":
        spaced = message.spaced
        return Spaced(tuple(spaced.a), tuple(spaced.b), spaced.times)
    if kind == "widened":
        widened = message.widened
        return Widened(tuple(widened.nets), widened.nm, tuple(widened.layers))
    if kind == "same_metal":
        same = message.same_metal
        return SameMetal(
            tuple(same.members),
            _back(_COVERAGES, same.coverage, "statement.same_metal.coverage"),
        )
    if kind == "single_cuts":
        cuts = message.single_cuts
        return SingleCuts(tuple(cuts.nets), cuts.why, tuple(cuts.at))
    if kind == "no_matched_enclosures":
        declined = message.no_matched_enclosures
        return NoMatchedEnclosures(tuple(declined.devices), declined.why)
    if kind == "allow_unrelated_conductors":
        allowed = message.allow_unrelated_conductors
        return AllowUnrelatedConductors(tuple(allowed.members), allowed.why)
    if kind == "ordered":
        ordered = message.ordered
        return Ordered(
            ordered.first,
            ordered.second,
            _back(_RELATIONS, ordered.relation, "statement.ordered.relation"),
            tuple(ordered.layers),
        )
    if kind == "sided":
        side = message.sided
        return Sided(
            side.via,
            side.other,
            _back(_RELATIONS, side.relation, "statement.sided.relation"),
            side.layer,
            side.shape if side.HasField("shape") else None,
        )
    if kind == "two_cuts":
        return TwoCuts(
            tuple(message.two_cuts.at),
            _back(_AXES, message.two_cuts.along, "statement.two_cuts.along"),
        )
    if kind == "cut_choices":
        return CutChoices(
            _back(_MODES, message.cut_choices.mode, "statement.cut_choices.mode")
        )
    if kind == "no_end_pads":
        relaxed = message.no_end_pads
        return NoEndPads(
            tuple(relaxed.nets), tuple(relaxed.layers), relaxed.why, tuple(relaxed.at)
        )
    if kind in _RELAXATIONS:
        relaxed = getattr(message, kind)
        return _RELAXATIONS[kind](
            tuple(relaxed.nets), tuple(relaxed.layers), relaxed.why
        )
    raise ValueError("statement: its kind is unset")


def _to(mapping: Mapping[str, _E], value: str, what: str) -> _E:
    """``value``'s number in ``mapping``, its enum's."""
    if value not in mapping:
        raise ValueError(f"{what} {value!r}: not one of {', '.join(mapping)}")
    return mapping[value]


def _back(mapping: Mapping[str, _E], number: int, field: str) -> str:
    """The word of ``mapping`` whose enum number is ``number``: refused
    where it is UNSPECIFIED (0) or unknown."""
    for value, known in mapping.items():
        if known == number:
            return value
    unspecified = "unspecified" if number == 0 else f"unknown value {number}"
    raise ValueError(f"{field}: {unspecified}")
