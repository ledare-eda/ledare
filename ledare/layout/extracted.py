# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Blocks from extracted layouts, for post-layout simulation.

An extracted netlist is a SPICE subcircuit named after the schematic's module,
with the schematic's ports as pins, possibly in another order. The block it
becomes has an ExternalSpice module and subcircuit interface in the schematic's
port order, so a bench can use it in place of the schematic. Its subcircuit is
renamed to the module's name, `<schematic module>_extracted`.

Results of a layout that doesn't match its schematic don't describe the
block, so a block is only made of an extracted netlist together with a
passing LVS report of the same layout: same cell, same GDS, and only if its
nets have the schematic's names (see `extracted_marks.naming_error`).
`verified.extract_verified` runs both and makes the block.

The block under test is made of the extraction's typed result
(ledare/circuit/extraction.proto, `of_extraction`): its marks are the
message's fields, and its module's text is the card writer's of the
message (ledare/circuit/extraction_cards.rs), renamed, which names the
module as before, while the deck compiler takes its cards of the message,
which the block under test carries beside it (ledare/spec/dut/dut.py), and
the block under test reads its devices' places, its coupling and what its
netlist rests on of the message's cards and fields (`Extracted`). A block
made of SPICE text (`block`, `from_files`) is read of its text.
"""

from __future__ import annotations

import hashlib
import re
from collections.abc import Callable, Mapping, Sequence
from dataclasses import dataclass, replace
from pathlib import Path

from ledare.circuit import (
    _extraction_cards,
    circuit_pb2,
    external_spice,
    extraction_pb2,
    validate,
)
from ledare.circuit.external_spice import Spice
from ledare.layout import extracted_marks
from ledare.pdk.pdk import Pdk
from ledare.schematic.schematic import Block
from ledare.signoff.lvs import lvs_report_pb2


class ExtractedError(ValueError):
    """An extracted netlist doesn't fit its schematic."""


class UnverifiedError(ExtractedError):
    """The layout doesn't pass LVS, or the LVS report is of another layout."""

    def __init__(self, message: str, lvs: lvs_report_pb2.LvsReport) -> None:
        super().__init__(message)
        self.lvs = lvs


def require_lvs(lvs: lvs_report_pb2.LvsReport) -> None:
    """Raises UnverifiedError unless `lvs` passes."""
    if not (lvs.netlists_match and lvs.properties_match):
        raise UnverifiedError(
            f"the layout of {lvs.cell} doesn't pass LVS ({lvs.result}), so its "
            "extracted netlist doesn't describe the block",
            lvs,
        )


def _verify(schematic: Block, spice: str, lvs: lvs_report_pb2.LvsReport) -> None:
    """Raises UnverifiedError unless `lvs` passes and is of the layout of
    `schematic` that `spice` was extracted from."""
    _verified(
        schematic,
        extracted_marks.extracted_from(spice),
        extracted_marks.naming_error(spice),
        lvs,
    )


def _verified(
    schematic: Block,
    extracted_from: str | None,
    problem: str | None,
    lvs: lvs_report_pb2.LvsReport,
) -> None:
    """Raises UnverifiedError unless `lvs` passes and is of the layout of
    `schematic` whose GDS's SHA-256, `extracted_from`, an extracted netlist
    names, and ExtractedError where the netlist doesn't name its nets as the
    schematic does, for `problem`."""
    require_lvs(lvs)
    if lvs.cell != schematic.name:
        raise UnverifiedError(
            f"the LVS report is of {lvs.cell}, not {schematic.name}", lvs
        )
    if extracted_from is None:
        raise UnverifiedError(
            "the extracted netlist doesn't say which GDS it is of; extract it "
            "with extraction.extract_parasitics",
            lvs,
        )
    if extracted_from != lvs.gds_sha256:
        raise UnverifiedError(
            f"the LVS report of {lvs.cell} is of another GDS (sha256 "
            f"{lvs.gds_sha256 or 'not recorded'}) than the extracted netlist "
            f"({extracted_from})",
            lvs,
        )
    if problem is not None:
        raise ExtractedError(
            f"the extracted netlist doesn't name its nets as the schematic does: "
            f"{problem}"
        )


def _parsed(module: str, spice: str, pdk: Pdk) -> Spice:
    """`spice`, module `module`'s text, parsed by the grammar of what the
    netlister writes into a deck, with the cells of `pdk`'s classes
    (ledare/circuit/external_spice.py), which refuses anything else;
    ExtractedError, naming the line, where it isn't."""
    try:
        return external_spice.parse(module, spice, external_spice.vocabulary(pdk))
    except external_spice.SpiceError as error:
        raise ExtractedError(str(error)) from None


def parsed(block: Block, pdk: Pdk) -> Spice:
    """The text of `block`, of a module of SPICE text, parsed by the grammar
    of what the netlister writes, with the cells of `pdk`'s classes
    (`_parsed`)."""
    return _parsed(block.module.name, block.module.external_spice.spice, pdk)


def _renamed(spice: Spice, name: str, pins: Sequence[str] | None = None) -> Spice:
    """`spice`'s subcircuit renamed `name`, and its pins `pins`, in the
    place of its own, one for one, where they're given; its comment lines,
    its cards and the lines of its `.subckt` card as they are, and its text
    ending in a newline (`Spice.text`): the cards that the grammar parses
    of that text, as it splits the text at its newlines alone."""
    return replace(
        spice,
        subckt=name,
        pins=spice.pins if pins is None else tuple(pins),
        ends=(spice.ends[0], name) if len(spice.ends) == 2 else spice.ends,
        tail=spice.tail if spice.tail[-1:] == ("",) else (*spice.tail, ""),
    )


def block(
    schematic: Block, spice: str, lvs: lvs_report_pb2.LvsReport, pdk: Pdk
) -> Block:
    """A block of the extracted netlist `spice` of `schematic`'s layout on
    `pdk`, whose LVS report is `lvs`; raises UnverifiedError if `lvs`
    doesn't pass, or isn't of the GDS `spice` was extracted from, and
    ExtractedError if `spice` doesn't name its nets as the schematic does,
    or is outside the grammar of what the netlister writes (`_parsed`)."""
    _verify(schematic, spice, lvs)
    return _block(schematic, spice, pdk)[0]


@dataclass(frozen=True)
class Extracted:
    """A block of an extraction's typed result, `block` (`of_extraction`),
    with what the block under test reads of the result in place of the
    block's module's text and its marks (ledare/spec/dut/block.py): its
    cards, the card writer's netlist of the message, parsed and renamed to
    the module, which are those that the grammar parses of the module's
    text; the points of its transistors' channels, in nm, by device; each
    resistor's and capacitor's width and length, in whole nm, by its card,
    which the extraction measured in its own unit of length (`Device.size`),
    as the typed result gives them, which `places.units` refuses where one
    isn't above 0;
    how
    many transistors' squares rest on Ledare's estimate, and the most that
    it adds to a terminal to six figures, as the text's mark has it, None of
    a netlist without transistors; the block's own fill that it took out;
    and the
    message, `extraction`, which the block under test carries beside its
    module (`Annotated.extraction`)."""

    block: Block
    extraction: extraction_pb2.Extraction
    cards: Spice
    points: Mapping[str, tuple[int, int]]
    sizes: Mapping[str, tuple[int, int]]
    estimated_squares: extracted_marks.EstimatedSquares | None
    own_fill: extracted_marks.OwnFill


def of_extraction(
    schematic: Block,
    extraction: extraction_pb2.Extraction,
    lvs: lvs_report_pb2.LvsReport,
    pdk: Pdk,
) -> Extracted:
    """A block of `extraction`, the typed result of the extraction of
    `schematic`'s layout on `pdk`, whose LVS report is `lvs`, as `block`
    makes one of its text, refusing it alike: where `lvs` doesn't pass, or
    isn't of the GDS whose hash the message names, where the message's
    nets aren't named as the schematic's (its `naming_problem`, its lines
    as `extracted_marks.naming_error` reads them of its text), and where
    its cards, as the card writer writes them, are outside the grammar.
    Its module's text is the card writer's text of the message, renamed,
    which the deck compiler holds the message to; with what the block
    under test reads of the message (`Extracted`)."""
    problem = extraction.naming_problem.splitlines()
    _verified(
        schematic,
        extraction.gds_sha256 or None,
        "\n".join(problem) if problem else None,
        lvs,
    )
    try:
        spice = _extraction_cards.text(extraction.SerializeToString(deterministic=True))
    except ValueError as error:
        raise ExtractedError(str(error)) from None
    made, cards = _block(schematic, spice, pdk)
    squares = extraction.estimated_squares
    return Extracted(
        block=made,
        extraction=extraction,
        cards=cards,
        points={point.device: (point.x_nm, point.y_nm) for point in extraction.points},
        sizes={
            card.name: (card.device.size.width_nm, card.device.size.length_nm)
            for card in extraction.cards
            if card.WhichOneof("element") == "device" and card.device.HasField("size")
        },
        estimated_squares=(
            extracted_marks.EstimatedSquares(
                squares.estimated,
                squares.transistors,
                # As the text's mark writes it, to six figures (the card
                # writer's `estimated_squares_line`, by python_format's
                # `format_general`, Python's ".6g"), so that the words that
                # round it again (ledare/spec/dut/block.py, `_ohms`) are
                # those of the text: 0.05250001 is 0.0525, 52 mΩ, not 53.
                float(f"{squares.ohms:.6g}"),
            )
            if extraction.HasField("estimated_squares")
            else None
        ),
        own_fill=extracted_marks.OwnFill(
            extraction.own_fill.squares, extraction.own_fill.stated_exclusions
        ),
    )


def _block(schematic: Block, spice: str, pdk: Pdk) -> tuple[Block, Spice]:
    """The block of `spice`, the verified extracted netlist of `schematic`'s
    layout on `pdk`, and its module's cards, renamed to it (`_renamed`):
    refused where it is outside the grammar of what the netlister writes
    (`_parsed`), or isn't the schematic's subcircuit with its ports."""
    parsed = _parsed(schematic.name, spice, pdk)
    if parsed.subckt != schematic.name:
        raise ExtractedError(
            f"the extracted subcircuit is {parsed.subckt}, not {schematic.name}"
        )
    ports = {port.name: port for port in schematic.module.ports}
    if sorted(parsed.pins) != sorted(ports):
        raise ExtractedError(
            f"{parsed.subckt} has pins {' '.join(parsed.pins)}, but the schematic "
            f"has ports {' '.join(ports)}"
        )
    # The subcircuit is renamed so that a netlist can have both the schematic
    # and the extracted layout of a block.
    name = f"{schematic.name}_extracted"
    renamed = _renamed(parsed, name, list(ports))
    module = circuit_pb2.Module(
        name=name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        external_spice=circuit_pb2.ExternalSpice(subckt=name, spice=renamed.text()),
    )
    package = circuit_pb2.Package(top=name, modules=[module])
    validate.validate(package)
    return Block(package, schematic=schematic), renamed


def from_files(
    schematic: Block,
    spice_path: Path,
    gds_path: Path,
    lvs: lvs_report_pb2.LvsReport,
    pdk: Pdk,
) -> Block:
    """Verify a retained extraction against passing LVS and actual GDS bytes."""
    digest = hashlib.sha256(gds_path.read_bytes()).hexdigest()
    if digest != lvs.gds_sha256:
        raise UnverifiedError(
            f"{gds_path}: GDS sha256 {digest} differs from LVS {lvs.gds_sha256}", lvs
        )
    return block(schematic, spice_path.read_text(), lvs, pdk)


def diagnostic(
    original: Block, label: str, transform: Callable[[Spice], Spice], pdk: Pdk
) -> Block:
    """An explicitly unverified circuit copy of an ExternalSpice block on
    `pdk`.

    The caller owns the element intervention, which `transform` makes of
    the block's parsed text (ledare/circuit/external_spice.py), and the
    grammar holds what it makes. This helper discards extraction
    provenance and device positions and renames the subcircuit, so the copy
    cannot stand in for a verified physical layout or share its module identity.
    It keeps the block's scale of Ledare's estimate of each finger's stress
    (`Block.stress_scale`), the block's choice, which the netlister writes on
    the copy's MOSFETs' instances as on the original's.
    """
    if original.module.WhichOneof("body") != "external_spice":
        raise ValueError("a diagnostic needs an ExternalSpice block")
    if re.fullmatch(r"[a-zA-Z][a-zA-Z0-9_]*", label) is None:
        raise ValueError("a diagnostic label must be an identifier")
    module = circuit_pb2.Module()
    module.CopyFrom(original.module)
    module.name += "_diagnostic_" + label
    made = transform(_parsed(module.name, module.external_spice.spice, pdk))

    # Strip after the transformation too: no callback can preserve or add a
    # fingerprint or positions that would falsely describe this derived circuit.
    def marked(item: object) -> bool:
        return isinstance(item, str) and item.lower().startswith("* ledare:")

    made = replace(
        made,
        head=tuple(line for line in made.head if not marked(line)),
        body=tuple(item for item in made.body if not marked(item)),
        tail=tuple(line for line in made.tail if not marked(line)),
    )
    spice = _parsed(module.name, "\n".join(made.text().splitlines()) + "\n", pdk)
    if spice.subckt != original.module.external_spice.subckt or list(
        spice.pins
    ) != list(original.pins):
        raise ExtractedError("a diagnostic must preserve the original subcircuit pins")
    module.external_spice.subckt = module.name
    module.external_spice.spice = (
        f"* UNVERIFIED DIAGNOSTIC ONLY: {label}; not physical acceptance\n"
        + _renamed(spice, module.name).text()
    )
    package = circuit_pb2.Package(top=module.name, modules=[module])
    validate.validate(package)
    return Block(
        package, schematic=original.schematic, stress_scale=original.stress_scale
    )
