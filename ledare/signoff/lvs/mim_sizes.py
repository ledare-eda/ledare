"""The MIM capacitors' widths and lengths that LVS compares itself, in the
frame where netgen compares each cell: netgen's setups take the PDKs' MIM
cells for black boxes, on both PDKs ("... are black boxes" in its report),
so it compares no size of theirs, and its verdict says nothing of them.

Each subcircuit of the reference, a module, has its MIM capacitors by their
class, the nets of their terminals, a and b in order, and their width and
length, each counted as many times as its `m`; and so does the extracted
cell of the module's name, as Magic extracts them, width along x in the
cell's own frame, its nets named as the schematic's by the cell's labels
(layout/gds.py), and as the reference states them, a capacitor that its
cell turns a quarter with its width and length swapped (layout/turned.py).
The two must be the same, capacitor by capacitor on its nets, so that two
capacitors that exchange their sizes differ; and a module with MIM
capacitors whose cell Magic didn't extract can't be compared, which is a
difference too (`unlike`)."""

from __future__ import annotations

from collections import Counter
from collections.abc import Iterator

from ledare.circuit.external_spice import SpiceError, number
from ledare.pdk import pdk_pb2

# Where a capacitor of a subcircuit is: its class's cell, and the nets of
# its terminals, a and b.
_Place = tuple[str, tuple[str, ...]]
# A capacitor's width and length, in nm.
_Size = tuple[int, int]


def unlike(layout: str, reference: str, pdk: pdk_pb2.Pdk) -> list[str]:
    """What differs between the MIM capacitors of `layout`, the netlist
    that Magic extracted for LVS, and those of `reference`, the netlist
    that LVS compares it with, in each subcircuit of the reference that has
    any: each a line that names the subcircuit, the capacitors' nets and
    the sizes that each netlist gives them there, or the subcircuit that
    Magic didn't extract."""
    found = _capacitors(layout, pdk)
    stated = _capacitors(reference, pdk)
    problems: list[str] = []
    for subckt in sorted(stated):
        wanted = stated[subckt]
        if not wanted:
            continue
        if subckt not in found:
            problems.append(
                f"{subckt}: its MIM capacitors, {_listed(wanted)} in the schematic, "
                "can't be compared: Magic extracted no cell of its name"
            )
            continue
        drawn = found[subckt]
        for place in sorted(set(drawn) | set(wanted)):
            if drawn.get(place, Counter()) != wanted.get(place, Counter()):
                cell, nets = place
                problems.append(
                    f"{subckt}: its MIM capacitors on {', '.join(nets)} are "
                    f"{_described(cell, drawn.get(place))} as extracted, but "
                    f"{_described(cell, wanted.get(place))} in the schematic"
                )
    return problems


def _described(cell: str, sizes: Counter[_Size] | None) -> str:
    """`sizes` of class `cell`, each width by length in um and its count."""
    if not sizes:
        return "none"
    return ", ".join(
        f"{n} x {cell} {width / 1000:g} by {length / 1000:g} um"
        for (width, length), n in sorted(sizes.items())
    )


def _listed(capacitors: dict[_Place, Counter[_Size]]) -> str:
    """`capacitors`, each on its nets."""
    return "; ".join(
        f"{_described(cell, sizes)} on {', '.join(nets)}"
        for (cell, nets), sizes in sorted(capacitors.items())
    )


def _capacitors(text: str, pdk: pdk_pb2.Pdk) -> dict[str, dict[_Place, Counter[_Size]]]:
    """The MIM capacitors of each subcircuit of the netlist `text`, by the
    subcircuit's name, then by their class and their nets: X cards whose
    cell is a capacitor class's, or the cell that Magic extracts it as,
    their width and length read in the netlist's unit of length
    (`Simulation.length_unit_m`), each counted as many times as its `m`.
    Neither Magic's netlists for LVS nor the reference states an `.option
    scale`, which would change that unit."""
    classes = {}
    for c in pdk.capacitor_classes:
        classes[c.cell] = c
        if c.extracted_cell:
            classes[c.extracted_cell] = c
    unit = pdk.simulation.length_unit_m
    found: dict[str, dict[_Place, Counter[_Size]]] = {}
    subckt = ""
    for words in _cards(text):
        head = words[0].lower()
        if head == ".subckt" and len(words) > 1:
            subckt = words[1]
            found.setdefault(subckt, {})
        elif head == ".ends":
            subckt = ""
        elif head.startswith("x") and subckt:
            positional = [w for w in words if "=" not in w]
            c = classes.get(positional[-1])
            if c is None:
                continue
            given = {
                name.lower(): value
                for name, _, value in (w.partition("=") for w in words if "=" in w)
            }
            size = (
                _nm(given.get(c.spice.width.lower(), ""), unit),
                _nm(given.get(c.spice.length.lower(), ""), unit),
            )
            place = (c.cell, tuple(positional[1:-1]))
            found[subckt].setdefault(place, Counter())[size] += _count(
                given.get("m", "1")
            )
    return found


def _cards(text: str) -> Iterator[list[str]]:
    """The netlist's cards, each its words, its `+` lines joined, its
    comments left out."""
    card: list[str] = []
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped or stripped.startswith("*"):
            continue
        if stripped.startswith("+"):
            card.extend(stripped[1:].split())
            continue
        if card:
            yield card
        card = stripped.split()
    if card:
        yield card


def _nm(value: str, unit_m: float) -> int:
    """A length as a netlist in units of `unit_m` metres writes it, read as
    ngspice reads a parameter, in nm; -1 where it isn't one, which no
    capacitor's length is."""
    try:
        return round(number(value) * unit_m * 1e9)
    except SpiceError:
        return -1


def _count(value: str) -> int:
    """A card's `m`, how many devices it stands for."""
    try:
        return round(number(value))
    except SpiceError:
        return 1
