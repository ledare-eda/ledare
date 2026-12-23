# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Blocks from extracted layouts, for post-layout simulation.

A block of a layout's extraction is made of the extraction's typed result
(ledare/circuit/extraction.proto, `of_extraction`): a module of its cards
(circuit.proto's `Cards`, `cards_of`), each by its own name, named
`<schematic module>_extracted` and of the schematic's ports, so that a bench
can use it in place of the schematic. The deck compiler writes the cards
(ledare/toolbox/ngspice/compile/body.rs): no circuit holds SPICE text
(decisions/netlists_and_simulation.md, "Ledare writes the SPICE that ngspice
reads of an extracted block from the block's typed cards, ...").

Results of a layout that doesn't match its schematic don't describe the
block, so a block is only made of an extraction together with a passing LVS
report of the same layout: same cell, same GDS, and only if its nets have
the schematic's names (the extraction's `naming_problem`).
`verified.extract_verified` runs both and makes the block. The block under
test reads its devices' places, the coupling of its wiring and what its
netlist rests on of the message's cards and fields (`Extracted`).
"""

from __future__ import annotations

import hashlib
import re
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from pathlib import Path

from ledare.circuit import circuit_pb2, extraction_pb2, validate
from ledare.layout import extracted_marks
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
        # netgen's result can say the netlists match where the extraction's
        # warnings fail the layout: name the first warning then.
        why = lvs.result
        if lvs.warnings:
            more = len(lvs.warnings) - 1
            why = f"Magic's extraction warns: {lvs.warnings[0].text}" + (
                f" (and {more} more)" if more else ""
            )
        raise UnverifiedError(
            f"the layout of {lvs.cell} doesn't pass LVS ({why}), so its "
            "extracted netlist doesn't describe the block",
            lvs,
        )


def _verified(
    schematic: Block,
    extracted_from: str | None,
    problem: str | None,
    lvs: lvs_report_pb2.LvsReport,
) -> None:
    """Raises UnverifiedError unless `lvs` passes and is of the layout of
    `schematic` whose GDS's SHA-256, `extracted_from`, an extraction names,
    and ExtractedError where the extraction doesn't name its nets as the
    schematic does, for `problem`."""
    require_lvs(lvs)
    if lvs.cell != schematic.name:
        raise UnverifiedError(
            f"the LVS report is of {lvs.cell}, not {schematic.name}", lvs
        )
    if extracted_from is None:
        raise UnverifiedError(
            "the extraction doesn't say which GDS it is of; extract it with "
            "the PDK's extraction tool",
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


def cards_of(extraction: extraction_pb2.Extraction) -> circuit_pb2.Cards:
    """The body of `extraction`, an extraction's typed result: its cards, in
    order, each with its name, element, cell or value, nets and parameters,
    without its comment lines and end comments, which no reader reads
    (ledare/circuit/cards.rs's `of_extraction`, which it agrees with).
    ValueError of a card of no element, which the extraction writes none of,
    rather than a body without it."""
    found = circuit_pb2.Cards()
    for card in extraction.cards:
        element = card.WhichOneof("element")
        if element is None:
            raise ValueError(f"card {card.name!r}: has no element")
        if element == "device":
            found.cards.add(
                name=card.name,
                device=circuit_pb2.Cards.Device(
                    cell=card.device.cell,
                    nets=card.device.nets,
                    parameters=[
                        circuit_pb2.Cards.Parameter(
                            name=parameter.name, value=parameter.value
                        )
                        for parameter in card.device.parameters
                    ],
                ),
            )
        elif element in ("resistor", "capacitor"):
            parasitic = getattr(card, element)
            ideal = circuit_pb2.Cards.Ideal(nets=parasitic.nets, value=parasitic.value)
            if element == "resistor":
                found.cards.add(name=card.name, resistor=ideal)
            else:
                found.cards.add(name=card.name, capacitor=ideal)
    return found


@dataclass(frozen=True)
class Extracted:
    """A block of an extraction's typed result, `block` (`of_extraction`),
    whose module is the message's cards, with what the block under test reads
    of the message's fields (ledare/spec/dut/block.py): the points of its
    transistors' channels, in nm, by device; each resistor's and capacitor's
    width and length, in whole nm, by its card, which the extraction measured
    in its own unit of length (`Device.size`), which `places.units` refuses
    where one isn't above 0; how many transistors' squares rest on Ledare's
    estimate, and the most that it adds to a terminal to six figures, None of
    a netlist without transistors; the block's own fill that it took out; and
    the message, `extraction`."""

    block: Block
    extraction: extraction_pb2.Extraction
    points: Mapping[str, tuple[int, int]]
    sizes: Mapping[str, tuple[int, int]]
    estimated_squares: extracted_marks.EstimatedSquares | None
    own_fill: extracted_marks.OwnFill


def of_extraction(
    schematic: Block,
    extraction: extraction_pb2.Extraction,
    lvs: lvs_report_pb2.LvsReport,
) -> Extracted:
    """A block of `extraction`, the typed result of the extraction of
    `schematic`'s layout, whose LVS report is `lvs`: refused where `lvs`
    doesn't pass, or isn't of the GDS whose hash the message names, where
    the message's nets aren't named as the schematic's (its
    `naming_problem`), and where it isn't the schematic's subcircuit with
    its ports. Its module is the message's cards (`cards_of`); with what the
    block under test reads of the message (`Extracted`)."""
    problem = extraction.naming_problem.splitlines()
    _verified(
        schematic,
        extraction.gds_sha256 or None,
        "\n".join(problem) if problem else None,
        lvs,
    )
    squares = extraction.estimated_squares
    return Extracted(
        block=_block(schematic, extraction),
        extraction=extraction,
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
                # To six figures, as the extraction's mark of it wrote it
                # (the card writer's `estimated_squares_line`, by
                # python_format's `format_general`, Python's ".6g"), so that
                # the words that round it again (ledare/spec/dut/block.py,
                # `_ohms`) are those of the mark: 0.05250001 is 0.0525,
                # 52 mΩ, not 53.
                float(f"{squares.ohms:.6g}"),
            )
            if extraction.HasField("estimated_squares")
            else None
        ),
        own_fill=extracted_marks.OwnFill(
            extraction.own_fill.squares, extraction.own_fill.stated_exclusions
        ),
    )


def _block(schematic: Block, extraction: extraction_pb2.Extraction) -> Block:
    """The block of `extraction`, the verified extraction of `schematic`'s
    layout: a module of its cards, `<schematic module>_extracted`, of the
    schematic's ports in their order; refused where it isn't the
    schematic's subcircuit with its ports."""
    if extraction.subcircuit != schematic.name:
        raise ExtractedError(
            f"the extracted subcircuit is {extraction.subcircuit}, not {schematic.name}"
        )
    ports = {port.name: port for port in schematic.module.ports}
    if sorted(extraction.ports) != sorted(ports):
        raise ExtractedError(
            f"{extraction.subcircuit} has pins {' '.join(extraction.ports)}, but "
            f"the schematic has ports {' '.join(ports)}"
        )
    # Renamed so that a netlist can have both the schematic and the
    # extracted layout of a block.
    name = f"{schematic.name}_extracted"
    module = circuit_pb2.Module(
        name=name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        cards=cards_of(extraction),
    )
    package = circuit_pb2.Package(top=name, modules=[module])
    validate.validate(package)
    return Block(package, schematic=schematic)


def from_files(
    schematic: Block,
    extraction_path: Path,
    gds_path: Path,
    lvs: lvs_report_pb2.LvsReport,
) -> Extracted:
    """A block of the retained extraction at `extraction_path`, a binary
    `ledare.Extraction`, verified against passing LVS and the actual GDS's
    bytes at `gds_path` (`of_extraction`)."""
    digest = hashlib.sha256(gds_path.read_bytes()).hexdigest()
    if digest != lvs.gds_sha256:
        raise UnverifiedError(
            f"{gds_path}: GDS sha256 {digest} differs from LVS {lvs.gds_sha256}", lvs
        )
    extraction = extraction_pb2.Extraction.FromString(extraction_path.read_bytes())
    return of_extraction(schematic, extraction, lvs)


def diagnostic(
    original: Block,
    label: str,
    transform: Callable[[circuit_pb2.Cards], circuit_pb2.Cards],
) -> Block:
    """An explicitly unverified circuit copy of a block of cards.

    The caller owns the element intervention, which `transform` makes of a
    copy of the block's cards, and the deck compiler checks what it makes
    where it writes it. The copy is named `<module>_diagnostic_<label>`, so
    that it cannot stand in for a verified physical layout or share its
    module identity, and it keeps the block's ports, its schematic and its
    scale of Ledare's estimate of each finger's stress (`Block.stress_scale`),
    the block's choice, which the netlister writes on the copy's MOSFETs'
    instances as on the original's.
    """
    if original.module.WhichOneof("body") != "cards":
        raise ValueError("a diagnostic needs a block of cards")
    if re.fullmatch(r"[a-zA-Z][a-zA-Z0-9_]*", label) is None:
        raise ValueError("a diagnostic label must be an identifier")
    module = circuit_pb2.Module()
    module.CopyFrom(original.module)
    module.name += "_diagnostic_" + label
    copied = circuit_pb2.Cards()
    copied.CopyFrom(original.module.cards)
    module.cards.CopyFrom(transform(copied))
    package = circuit_pb2.Package(top=module.name, modules=[module])
    validate.validate(package)
    return Block(
        package, schematic=original.schematic, stress_scale=original.stress_scale
    )
