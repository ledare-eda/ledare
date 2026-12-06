# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Test-only: the typed result of an extraction (extraction.proto) of an
extracted netlist that a test writes as text, as Magic writes one, with the
marks of what the extraction found, read by the extraction's own reading of
Magic's netlist (extraction_testing.rs), so that a test of a reader of the
typed result keeps its netlists of text; the message has no passive's size,
which the extraction measures and the text doesn't hold. And the text of a
typed result, as its card writer writes it, which a test of the extraction
reads (`text`); and a PDK's vocabulary of the cells that an extracted
netlist instantiates (`vocabulary`)."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import _extraction_testing, extraction_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.toolbox.spice import card_format_pb2


def _mosfet_parameters(pdk: pdk_lib.Pdk) -> list[str]:
    """The parameters that an extracted netlist may give a MOSFET on `pdk`,
    of its cards' facts (its manifest's)."""
    cards = card_format_pb2.CardFormat.FromString(
        pdk_lib.spice_card_format_path(pdk).read_bytes()
    )
    return list(cards.mosfet_parameters)


@dataclass(frozen=True)
class Vocabulary:
    """The cells that an extracted netlist may instantiate on a PDK, each
    with the parameters that it may give them: its subcircuits', of X
    cards, and its diodes' models', of D cards."""

    subcircuits: Mapping[str, frozenset[str]]
    models: Mapping[str, frozenset[str]]


def vocabulary(pdk: pdk_lib.Pdk) -> Vocabulary:
    """`pdk`'s vocabulary, by which the extraction reads Magic's netlist
    (ledare/circuit/magic_netlist.rs's `vocabulary`)."""
    subcircuits, models = _extraction_testing.vocabulary(
        pdk.descriptor.SerializeToString(), _mosfet_parameters(pdk)
    )
    return Vocabulary(
        {cell: frozenset(names) for cell, names in subcircuits.items()},
        {model: frozenset(names) for model, names in models.items()},
    )


def extraction(
    text: str, pdk: pdk_lib.Pdk | None, ports: Sequence[str] | None = None
) -> extraction_pb2.Extraction:
    """The typed result of `text`, of the cells of `pdk`'s classes and the
    MOSFET parameters of its cards' facts (its manifest's), or of none; its
    ports in the order of `ports`, where they are its pins, else in its
    pins'. ValueError of a text that the message isn't of."""
    descriptor = None
    parameters: list[str] = []
    if pdk is not None:
        descriptor = pdk.descriptor.SerializeToString()
        parameters = _mosfet_parameters(pdk)
    found = _extraction_testing.extraction(
        text, descriptor, parameters, list(ports) if ports is not None else None
    )
    return extraction_pb2.Extraction.FromString(found)


def text(extraction: extraction_pb2.Extraction) -> str:
    """The text of `extraction`, as the extraction's card writer writes it
    (ledare/circuit/extraction_cards.rs's `text`): the marks of its fields
    and Magic's netlist, as the extraction wrote it before its typed result
    replaced it. ValueError of a message that no text of the grammar is
    of."""
    return _extraction_testing.text(extraction.SerializeToString())


def text_of(path: Path) -> str:
    """The text of the extraction's typed result in the file `path`, a
    binary `ledare.Extraction` (`text`)."""
    return text(extraction_pb2.Extraction.FromString(path.read_bytes()))
