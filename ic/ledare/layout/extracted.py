"""Blocks from extracted layouts, for post-layout simulation.

An extracted netlist is a SPICE subcircuit named after the schematic's module,
with the schematic's ports as pins, possibly in another order. The block it
becomes has an ExternalSpice module with the schematic's ports, so a bench can
use it in place of the schematic. Its subcircuit is renamed to the module's
name, `<schematic module>_extracted`.
"""

from __future__ import annotations

import re

from ic.ledare.circuit import circuit_pb2, validate
from ic.ledare.schematic.schematic import Block


class ExtractedError(ValueError):
    """An extracted netlist doesn't fit its schematic."""


def _subckt_line(spice: str) -> tuple[int, str, list[str]]:
    """The line number, name and pins of the only subcircuit in `spice`.

    Handles continuation lines ("+ ...") of the .subckt line.
    """
    lines = spice.splitlines()
    found: list[tuple[int, str, list[str]]] = []
    for index, line in enumerate(lines):
        if not re.match(r"\.subckt\s", line, re.IGNORECASE):
            continue
        words = line.split()[1:]
        for following in lines[index + 1 :]:
            if not following.startswith("+"):
                break
            words.extend(following[1:].split())
        found.append((index, words[0], [w for w in words[1:] if "=" not in w]))
    if len(found) != 1:
        raise ExtractedError(f"expected one subcircuit, found {len(found)}")
    return found[0]


def _renamed(spice: str, index: int, old: str, new: str) -> str:
    """`spice` with the subcircuit on line `index` renamed from `old` to `new`."""
    lines = spice.splitlines()
    lines[index] = re.sub(
        rf"^(\.subckt\s+){re.escape(old)}\b",
        rf"\g<1>{new}",
        lines[index],
        flags=re.IGNORECASE,
    )
    lines = [
        re.sub(
            rf"^(\.ends\s+){re.escape(old)}\b",
            rf"\g<1>{new}",
            line,
            flags=re.IGNORECASE,
        )
        for line in lines
    ]
    return "\n".join(lines) + "\n"


def block(schematic: Block, spice: str) -> Block:
    """A block of the extracted netlist `spice` of `schematic`'s layout."""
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
        ports=[ports[pin] for pin in pins],
        external_spice=circuit_pb2.ExternalSpice(
            subckt=name, spice=_renamed(spice, index, subckt, name)
        ),
    )
    package = circuit_pb2.Package(top=name, modules=[module])
    validate.validate(package)
    return Block(package)
