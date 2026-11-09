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
"""

from __future__ import annotations

import hashlib
import re
from collections.abc import Callable, Sequence
from pathlib import Path

from ic.ledare.circuit import circuit_pb2, validate
from ic.ledare.layout import extracted_marks
from ic.ledare.schematic.schematic import Block
from ic.ledare.signoff.lvs import lvs_report_pb2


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
    require_lvs(lvs)
    if lvs.cell != schematic.name:
        raise UnverifiedError(
            f"the LVS report is of {lvs.cell}, not {schematic.name}", lvs
        )
    extracted_from = extracted_marks.extracted_from(spice)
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
    problem = extracted_marks.naming_error(spice)
    if problem is not None:
        raise ExtractedError(
            f"the extracted netlist doesn't name its nets as the schematic does: "
            f"{problem}"
        )


def _subckt_header(
    lines: list[str], index: int
) -> tuple[int, str, list[re.Match[str]]]:
    """The header's end, original text, and directive/name/pin token spans.

    Continuation markers are replaced by spaces for parsing only, so spans
    still address the original text. Parameters are a suffix, including when
    assignments have spaces around '=' or use the optional PARAMS: marker.
    """
    end = index + 1
    while end < len(lines) and lines[end].lstrip().startswith("+"):
        end += 1
    header = "\n".join(lines[index:end])
    logical = re.sub(r"(?m)^(\s*)\+", r"\1 ", header)
    words = list(re.finditer(r"\S+", logical))
    if len(words) < 2:
        raise ExtractedError("a .subckt directive needs a name")
    tail = words[1].end()
    parameter = re.search(r"\bparams\s*:|[^\s=]+\s*=", logical[tail:], re.IGNORECASE)
    if parameter is not None:
        words = [word for word in words if word.start() < tail + parameter.start()]
    return end, header, words


def _subckt_line(spice: str) -> tuple[int, str, list[str]]:
    """The line number, name and pins of the only subcircuit in `spice`.

    Handles continuation lines ("+ ...") of the .subckt line.
    """
    lines = spice.splitlines()
    found: list[tuple[int, str, list[str]]] = []
    for index, line in enumerate(lines):
        if not re.match(r"\s*\.subckt\s", line, re.IGNORECASE):
            continue
        _, _, words = _subckt_header(lines, index)
        found.append((index, words[1].group(), [w.group() for w in words[2:]]))
    if len(found) != 1:
        raise ExtractedError(f"expected one subcircuit, found {len(found)}")
    return found[0]


def _renamed(
    spice: str, index: int, old: str, new: str, pins: Sequence[str] | None = None
) -> str:
    """Rename the subcircuit, optionally reordering only its interface pins."""
    lines = spice.splitlines()
    if pins is not None:
        end, header, words = _subckt_header(lines, index)
        # Replace only pin tokens; retain continuation lines, parameters, the
        # circuit body and extraction marks verbatim.
        for word, pin in reversed(list(zip(words[2:], pins, strict=True))):
            header = header[: word.start()] + pin + header[word.end() :]
        lines[index:end] = header.splitlines()
    lines[index] = re.sub(
        rf"^(\s*\.subckt\s+){re.escape(old)}\b",
        rf"\g<1>{new}",
        lines[index],
        flags=re.IGNORECASE,
    )
    lines = [
        re.sub(
            rf"^(\s*\.ends\s+){re.escape(old)}\b",
            rf"\g<1>{new}",
            line,
            flags=re.IGNORECASE,
        )
        for line in lines
    ]
    return "\n".join(lines) + "\n"


def block(schematic: Block, spice: str, lvs: lvs_report_pb2.LvsReport) -> Block:
    """A block of the extracted netlist `spice` of `schematic`'s layout,
    whose LVS report is `lvs`; raises UnverifiedError if `lvs` doesn't pass,
    or isn't of the GDS `spice` was extracted from, and ExtractedError if
    `spice` doesn't name its nets as the schematic does."""
    _verify(schematic, spice, lvs)
    index, subckt, pins = _subckt_line(spice)
    if subckt != schematic.name:
        raise ExtractedError(
            f"the extracted subcircuit is {subckt}, not {schematic.name}"
        )
    ports = {port.name: port for port in schematic.module.ports}
    if sorted(pins) != sorted(ports):
        raise ExtractedError(
            f"{subckt} has pins {' '.join(pins)}, but the schematic has ports "
            f"{' '.join(ports)}"
        )
    # The subcircuit is renamed so that a netlist can have both the schematic
    # and the extracted layout of a block.
    name = f"{schematic.name}_extracted"
    module = circuit_pb2.Module(
        name=name,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=schematic.module.ports,
        external_spice=circuit_pb2.ExternalSpice(
            subckt=name, spice=_renamed(spice, index, subckt, name, list(ports))
        ),
    )
    package = circuit_pb2.Package(top=name, modules=[module])
    validate.validate(package)
    return Block(package, schematic=schematic)


def from_files(
    schematic: Block,
    spice_path: Path,
    gds_path: Path,
    lvs: lvs_report_pb2.LvsReport,
) -> Block:
    """Verify a retained extraction against passing LVS and actual GDS bytes."""
    digest = hashlib.sha256(gds_path.read_bytes()).hexdigest()
    if digest != lvs.gds_sha256:
        raise UnverifiedError(
            f"{gds_path}: GDS sha256 {digest} differs from LVS {lvs.gds_sha256}", lvs
        )
    return block(schematic, spice_path.read_text(), lvs)


def diagnostic(original: Block, label: str, transform: Callable[[str], str]) -> Block:
    """An explicitly unverified circuit copy of an ExternalSpice block.

    The caller owns the element intervention. This helper discards extraction
    provenance and device positions and renames the subcircuit, so the copy
    cannot stand in for a verified physical layout or share its module identity.
    """
    if original.module.WhichOneof("body") != "external_spice":
        raise ValueError("a diagnostic needs an ExternalSpice block")
    if re.fullmatch(r"[a-zA-Z][a-zA-Z0-9_]*", label) is None:
        raise ValueError("a diagnostic label must be an identifier")
    module = circuit_pb2.Module()
    module.CopyFrom(original.module)
    module.name += "_diagnostic_" + label
    spice = transform(module.external_spice.spice)
    # Strip after the transformation too: no callback can preserve or add a
    # fingerprint or positions that would falsely describe this derived circuit.
    spice = (
        "\n".join(
            line
            for line in spice.splitlines()
            if not line.lstrip().lower().startswith("* ledare:")
        )
        + "\n"
    )
    index, subckt, pins = _subckt_line(spice)
    if subckt != original.module.external_spice.subckt or pins != list(original.pins):
        raise ExtractedError("a diagnostic must preserve the original subcircuit pins")
    module.external_spice.subckt = module.name
    module.external_spice.spice = (
        f"* UNVERIFIED DIAGNOSTIC ONLY: {label}; not physical acceptance\n"
        + _renamed(spice, index, subckt, module.name)
    )
    package = circuit_pb2.Package(top=module.name, modules=[module])
    validate.validate(package)
    return Block(package, schematic=original.schematic)
