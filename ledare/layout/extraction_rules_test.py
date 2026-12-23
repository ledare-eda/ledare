# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests Ledare's extraction against a PDK's rules for its parasitic
extraction (extraction_rules/<pdk>.txtpb), each a measure of a fixture of
Ledare's own: a small layout drawn here from the PDK's layout rules,
extracted as the blocks are (`extraction_check.extract_parasitics`), and what it
gives compared with the figure that the rule predicts, from the PDK's
sources, within the file's tolerance. Each measure says whether the
extraction holds it, and the test fails if that changes either way; the
PDK's rules index answers each rule by its measures
(decisions/signoff.md, "Ledare's extraction is tested against a PDK's
extraction rules, ...").

Usage: extraction_rules_test.py <pdk> <magic rlocation> <rules rlocation>
    <rules index rlocation> <source rlocation>...
"""

from __future__ import annotations

import hashlib
import os
import re
import subprocess
import sys
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

import numpy as np
from google.protobuf import text_format
from python.runfiles import runfiles

from ledare import parameters_pb2
from ledare.circuit import cards as cards_lib
from ledare.circuit import cards_testing, devices, extraction_testing
from ledare.layout import (
    cell_pb2,
    extraction_check,
    extraction_rules_pb2,
    gds,
    magic_testing,
    names,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import rules_index, rules_pb2
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import value_in
from ledare.schematic.schematic import Block, Netlist, ground, inout
from ledare.toolbox.ngspice import simulation as simulation_lib

PDK = ""
MAGIC = ""
RULES = ""
INDEX = ""
SOURCES: list[str] = []

# The lengths of wire whose difference a wire's measures extract, and the
# pitches of the chains of cuts, whose two extrapolate each chain's
# resistance to a cut's: the chain's metal between its cuts adds the same
# per nm at both.
_LENGTHS_NM = (10_000, 50_000)
# The width of the wires whose sheet resistance the sheets' measures
# extract. A rule's sheet figure is the layer's resistance a square, and
# SR.X has a wire's resistance of its width as made, its drawn width plus
# the models' bias: at the least width, where the bias is up to 28 % of a
# metal1 wire's, both can't hold on one wire. So the sheets are measured
# where the bias, up to 90 nm on SKY130's metal5, changes the resistance a
# square by under 0.5 %, a quarter of the tolerance, and the width biases
# at the least width, where it changes it most.
_SHEET_WIDTH_NM = 20_000
_PITCHES_NM = (1_000, 2_000)
_CHAIN_CUTS = 10
# The transistors' widths, whose difference the gates' measures extract,
# by the contacts in their columns: whole contacts more, so that each
# transistor's ends, its gate's head among them, stand alike beside its
# contacts (see `_contacts`); and both over 16 um, so that what the li
# beside their channels shields at their ends is alike in both, as Magic
# shields a conductor within 8 um (`sidehalo` in SKY130's tech file): at 2
# and 6 um, the wider gate had 1.8 aF less to the substrate.
_COLUMN_CONTACTS = (49, 97)
# The poly that lengthens a resistor's head.
_HEAD_NM = 1_000
# How far from the gate the drain's contacts stand in the two transistors
# of the diffusion's measure, beyond the least.
_DRAIN_GAPS_NM = (1_000, 3_000)


# The letters that a device's name begins with in an extracted netlist, of
# every kind of device (`devices.KINDS`), where the resistors and
# capacitors that it writes as elements are parasitics.
_EXTRACTED_PREFIXES = "".join(
    sorted({p for facts in devices.KINDS.values() for p in facts.extracted_prefixes})
)


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _draw_resistor(block: Block, pdk: pdk_lib.Pdk) -> Cell:
    """A script's resistor row for `block` on `pdk`, exporting `a`, `b` and
    `vss` directly on the row's terminals and rail, drawn and finished
    through `script_layout` and `draw`."""
    script = (
        "def layout():\n"
        '    r = resistors("r", "R1", tap = "down")\n'
        "    place_rows([r])\n"
        "    return interface(\n"
        "        exports = [\n"
        '            expose(port("a"), contacts(r, net("a"))[0]),\n'
        '            expose(port("b"), contacts(r, net("b"))[0]),\n'
        '            expose(port("vss"), route_point("r_rail", source = "r.rail")),\n'
        "        ],\n"
        "    )\n"
    )
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        script_path = work / "resistor.stk.star"
        script_path.write_text(script)
        params_text = work / "parameters.txtpb"
        params_text.write_text("# proto-message: ledare.NoParameters\n")
        params_bin = work / "parameters.binpb"
        params_bin.write_bytes(
            parameters_pb2.NoParameters().SerializeToString(deterministic=True)
        )
        circuit_path = work / "circuit.binpb"
        circuit_path.write_bytes(block.package.SerializeToString(deterministic=True))
        pdk_path = work / "pdk.binpb"
        pdk_path.write_bytes(pdk.descriptor.SerializeToString(deterministic=True))
        descriptors = _runfile(os.environ["DESCRIPTORS"])
        declarations_path = work / "declarations.binpb"
        statements_path = work / "rows_statements.binpb"
        rows_path = work / "rows.binpb"
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        for step, command in (
            (
                "script_layout",
                [
                    str(_runfile(os.environ["SCRIPT_LAYOUT"])),
                    f"--script={script_path}",
                    "--name=resistor.stk.star",
                    f"--descriptors={descriptors}",
                    f"--parameters-text={params_text}",
                    f"--parameters={params_bin}",
                    f"--circuit={circuit_path}",
                    f"--pdk-descriptor={pdk_path}",
                    f"--declarations={declarations_path}",
                    f"--rows-statements={statements_path}",
                    f"--rows={rows_path}",
                    f"--expanded={expanded_path}",
                    f"--text={work / 'text.txt'}",
                ],
            ),
            (
                "draw",
                [
                    str(_runfile(os.environ["DRAW"])),
                    "draw",
                    "--block=//ledare/layout:resistor",
                    "--variant=resistor",
                    f"--pdk={pdk.name}",
                    f"--script={script_path}",
                    f"--descriptors={descriptors}",
                    f"--pdks={pdk.name}",
                    f"--parameters-text={params_text}",
                    f"--parameters={params_bin}",
                    f"--circuit-in={circuit_path}",
                    f"--pdk-descriptor={pdk_path}",
                    f"--declarations={declarations_path}",
                    f"--statements={statements_path}",
                    f"--rows={rows_path}",
                    f"--expanded={expanded_path}",
                    f"--gds={work / 'drawn.gds'}",
                    f"--cells={cells_path}",
                    f"--drawing={work / 'drawing.binpb'}",
                    f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                    f"--circuit={work / 'circuit_drawn.binpb'}",
                ],
            ),
        ):
            result = subprocess.run(
                command, capture_output=True, text=True, check=False
            )
            if result.returncode != 0:
                raise RuntimeError(
                    f"{step} failed ({result.returncode}): "
                    f"{result.stdout}{result.stderr}"
                )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


def _net(node: str) -> str:
    """The net of a node of an extracted netlist: Magic names the nodes of a
    net's resistor network after it (`d.t0`, `d.n3`), and a net without a
    label after a point of it (`w_n83_n26#`)."""
    return names.net(node, ()).rstrip("#")


def _resistance_between(spice: str, a: str, b: str) -> float:
    """The resistance between nodes `a` and `b` of one net's resistor
    network in `spice`."""
    if a == b:
        return 0.0
    resistors = [
        (words[1], words[2], float(words[3]))
        for words in map(str.split, spice.splitlines())
        if words and words[0].startswith("R") and _net(words[1]) == _net(a)
    ]
    nodes = sorted({node for r in resistors for node in r[:2]})
    index = {node: k for k, node in enumerate(nodes)}
    conductance = np.zeros((len(nodes), len(nodes)))
    for p, q, ohms in resistors:
        i, j = index[p], index[q]
        conductance[[i, j], [i, j]] += 1 / ohms
        conductance[[i, j], [j, i]] -= 1 / ohms
    # Inject 1 A at `a`, take it out at `b`, and ground `b`.
    current = np.zeros(len(nodes))
    current[index[a]] = 1.0
    keep = [k for k in range(len(nodes)) if k != index[b]]
    voltages = np.linalg.solve(conductance[np.ix_(keep, keep)], current[keep])
    return float(voltages[keep.index(index[a])])


def _devices(spice: str) -> list[list[str]]:
    """The devices of an extracted netlist, each as its words."""
    return [
        words
        for words in map(str.split, spice.splitlines())
        if words and words[0][:1].upper() in _EXTRACTED_PREFIXES
    ]


def _model_cards(models: str, cell: str) -> dict[str, dict[str, str]]:
    """The parameters of each `.model` card of the model file `models`
    whose name is `cell` and a bin's suffix (`nfet_03v3.4`), by its name
    and line, lower case."""
    cards: dict[str, dict[str, str]] = {}
    card: dict[str, str] | None = None
    for number, line in enumerate(models.splitlines(), 1):
        words = line.split()
        if words[:1] == [".model"] and re.fullmatch(
            re.escape(cell) + r"\.\d+", words[1]
        ):
            card = cards.setdefault(f"{words[1]}:{number}", {})
        elif card is not None and line.startswith("+"):
            card.update(
                (k.lower(), v) for k, v in re.findall(r"(\w+)\s*=\s*([^\s=]+)", line)
            )
        elif line.strip() and not line.startswith("*"):
            card = None
    return cards


def _to_terminal(spice: str, pin: str, terminal: int) -> float:
    """The resistance from port `pin` to the nearest of its net's device
    terminals at word `terminal` of their lines (a MOSFET's 1, its drain,
    or 2, its gate; a resistor's 1 or 2, its ends)."""
    nodes = {
        words[terminal] for words in _devices(spice) if _net(words[terminal]) == pin
    }
    assert nodes, (pin, spice)
    return min(_resistance_between(spice, pin, node) for node in nodes)


def _capacitance(spice: str, net: str, other: str | None = None) -> float:
    """The capacitance between net `net` and net `other` of an extracted
    netlist on the PDK, or every other net, in fF: of the names that Magic
    made up too, where the extraction couldn't name a net, as a cell's
    unlabelled wells."""
    parsed = cards_testing.cards(spice)
    return sum(
        femtofarads
        for a, b, femtofarads in names.capacitors(parsed)
        if net in (_net(a), _net(b))
        and _net(a) != _net(b)
        and (other is None or other in (_net(a), _net(b)))
    )


def _ladder(count: int, rung: float, segment: float) -> float:
    """The resistance between the middle node of a ladder and its rail:
    `count` rungs of `rung` ohms, from nodes `segment` ohms apart."""
    # The rail is node `count`, which the solution grounds.
    resistors = [(k, count, rung) for k in range(count)]
    resistors += [(k, k + 1, segment) for k in range(count - 1)]
    conductance = np.zeros((count + 1, count + 1))
    for a, b, ohms in resistors:
        conductance[[a, b], [a, b]] += 1 / ohms
        conductance[[a, b], [b, a]] -= 1 / ohms
    current = np.zeros(count)
    current[count // 2] = 1.0
    voltages = np.linalg.solve(conductance[:count, :count], current)
    return float(voltages[count // 2])


# How `_placed` turns a fixture: as drawn, mirrored across x = 0, and
# turned a quarter, so that its gates run along x.
_PLACINGS: dict[str, Callable[[Rect], Rect]] = {
    "drawn": lambda r: r,
    "mirrored": lambda r: Rect(-r.x1, r.y0, -r.x0, r.y1),
    "turned": lambda r: Rect(-r.y1, r.x0, -r.y0, r.x1),
}


def _placed(cell: Cell, placing: str) -> Cell:
    """`cell` placed as `_PLACINGS[placing]` gives, frozen."""
    move = _PLACINGS[placing]
    placed = Cell(cell.name)
    for shape in cell.shapes:
        placed.add(shape.layer, move(shape.rect), shape.net)
    for pin in cell.pins:
        placed.pin(pin.net, pin.layer, move(pin.rect))
    placed.freeze()
    return placed


def _rect(x0: int, y0: int, x1: int, y1: int) -> Rect:
    return Rect(min(x0, x1), min(y0, y1), max(x0, x1), max(y0, y1))


class _Fixtures:
    """Draws the fixtures from the PDK's layout rules, and extracts them."""

    def __init__(self, pdk: pdk_lib.Pdk, magic: Path, directory: Path) -> None:
        self.pdk = pdk
        self.tech = Tech(pdk)
        self.magic = magic
        self.directory = directory
        self._extracted: dict[str, str] = {}

    def extract(self, name: str, draw: Callable[[], Cell]) -> str:
        """The netlist of the cell that `draw` draws, extracted once."""
        if name not in self._extracted:
            path = self.directory / f"{name}.gds"
            gds.write(draw(), self.tech, path)
            netlist = extraction_check.extract_parasitics(
                self.magic, self.pdk, path, self.directory / name
            )
            self._extracted[name] = extraction_testing.text_of(netlist)
        return self._extracted[name]

    # --- Transistors ---------------------------------------------------

    def parallel_wires(self, layer: str, gap: int, length: int, turned: bool) -> str:
        """Two isolated, pinned wires, 1 um wide, with no fill or shield."""
        name = f"parallel_{layer}_{gap}_{length}_{turned}"

        def draw() -> Cell:
            cell = Cell(name)

            def place(box: Rect) -> Rect:
                return Rect(box.y0, box.x0, box.y1, box.x1) if turned else box

            for net, offset in (("a", 0), ("b", 1_000 + gap)):
                box = Rect(offset, 0, offset + 1_000, length)
                cell.add(layer, place(box), net)
                if layer == "poly":
                    # Poly has no GDS pin layer on every PDK. A contacted
                    # tab labels each wire; identical tabs in both lengths
                    # cancel from the added-length capacitance measurement.
                    cut = self.tech.cut("contact")
                    x = offset + (1_000 - cut.size_nm) // 2
                    y = self.tech.enclosure("poly", "contact").ends
                    contact = Rect(x, y, x + cut.size_nm, y + cut.size_nm)
                    enclosure = self.tech.enclosure(cut.above, "contact")
                    tab = Rect(
                        contact.x0 - enclosure.sides,
                        contact.y0 - enclosure.ends,
                        contact.x1 + enclosure.sides,
                        contact.y1 + enclosure.ends,
                    )
                    cell.add("contact", place(contact), net)
                    cell.add(cut.above, place(tab), net)
                    cell.pin(net, cut.above, place(tab))
                else:
                    cell.pin(net, layer, place(box))
            cell.freeze()
            return cell

        return self.extract(name, draw)

    def _contacts(
        self, cell: Cell, x0: int, width: int, net: str, middle: bool = False
    ) -> Rect:
        """A column of contacts on diffusion `width` tall, from x0, with li
        over it, which is `net`'s pin, or, if `middle`, the li over its
        middle contact alone; li is the conductor above the contacts, m1 on
        a PDK without li. Returns the li."""
        cut = self.tech.cut("contact")
        sides = self.tech.enclosure("diff", "contact").sides
        above = self.tech.cut("contact").above
        li = self.tech.enclosure(above, "contact")
        pitch = cut.size_nm + cut.space_nm
        ys = range(sides, width - sides - cut.size_nm + 1, pitch)
        for y in ys:
            cell.add("contact", Rect(x0, y, x0 + cut.size_nm, y + cut.size_nm), net)
        strip = Rect(
            x0, ys[0] - li.ends, x0 + cut.size_nm, ys[-1] + cut.size_nm + li.ends
        )
        cell.add(above, strip, net)
        if middle:
            y = ys[len(ys) // 2]
            cell.pin(net, above, Rect(x0, y, x0 + cut.size_nm, y + cut.size_nm))
        else:
            cell.pin(net, above, strip)
        return strip

    def _gate(
        self, cell: Cell, x: int, width: int, net: str, up: bool, short: bool = False
    ) -> None:
        """A gate from x across diffusion `width` tall, contacted on a head
        above the diffusion (`up`) or below it, whose li is `net`'s pin;
        with `short`, its poly ending at the diffusion's edge away from the
        head, which no rule allows, for a fixture's extraction alone."""
        length = self.pdk.device_class("core").min_length_nm
        extension = self.tech.extension("poly", "diff")
        cut = self.tech.cut("contact").size_nm
        poly = self.tech.enclosure("poly", "contact")
        above = self.tech.cut("contact").above
        li = self.tech.enclosure(above, "contact")
        y0, y1 = -extension, width + extension
        if short:
            y0, y1 = (0, y1) if up else (y0, width)
        cell.add("poly", Rect(x, y0, x + length, y1), net)
        middle = x + length // 2
        edge = width + extension if up else -extension
        sign = 1 if up else -1
        head = _rect(
            middle - cut // 2 - poly.sides,
            edge,
            middle + cut // 2 + poly.sides,
            edge + sign * (cut + 2 * poly.ends),
        )
        cell.add("poly", head, net)
        contact = _rect(
            middle - cut // 2,
            edge + sign * poly.ends,
            middle + cut // 2,
            edge + sign * (poly.ends + cut),
        )
        cell.add("contact", contact, net)
        pad = Rect(contact.x0, contact.y0 - li.ends, contact.x1, contact.y1 + li.ends)
        cell.add(above, pad, net)
        cell.pin(net, above, pad)

    def transistor(
        self,
        name: str,
        width: int,
        drain_gap: int = 0,
        implant: str = "nplus",
        gates: int = 1,
        middle_pin: bool = False,
    ) -> tuple[Cell, Rect]:
        """A transistor of the least length `width` wide, its source's and
        drain's contacts each a column, the drain's `drain_gap` further from
        the gate than the least, and its pin its whole li or, if
        `middle_pin`, the li over its middle contact; with `gates` 2, two in
        series, gates g1 and g2, a column of contacts on the diffusion
        between them, m. Returns the cell, unfrozen, and the drain's li."""
        cell = Cell(name)
        length = self.pdk.device_class("core").min_length_nm
        cut = self.tech.cut("contact").size_nm
        gap = (self.pdk.descriptor.source_drain.shared_nm - cut) // 2
        end = self.tech.enclosure("diff", "contact").ends
        nets = ["g"] if gates == 1 else ["g1", "g2"]
        x = 0
        source = -gap - cut
        regions: list[tuple[int, int, str]] = [(source - end, 0, "s")]
        for k, gate in enumerate(nets):
            self._gate(cell, x, width, gate, up=k == 0)
            cell.add("diff", Rect(x, 0, x + length, width))
            if k + 1 < len(nets):
                middle = x + length + gap
                self._contacts(cell, middle, width, "m")
                regions.append((x + length, middle + cut + gap, "m"))
                x = middle + cut + gap
        drain = x + length + gap + drain_gap
        regions.append((x + length, drain + cut + end, "d"))
        for x0, x1, net in regions:
            cell.add("diff", Rect(x0, 0, x1, width), net)
        self._contacts(cell, source, width, "s")
        strip = self._contacts(cell, drain, width, "d", middle_pin)
        whole = Rect(source - end, 0, drain + cut + end, width)
        cell.add(implant, whole.grown(self.tech.enclosure(implant, "diff").sides))
        if implant == "pplus":
            cell.add("nwell", whole.grown(self.tech.enclosure("nwell", "diff").sides))
        return cell, strip

    def _concave(self, side: int | None, below: int) -> Cell:
        """A gate of the least length across diffusion `widths()[0]` tall,
        contacted on a head above it, its poly ending at the diffusion's
        lower edge, and the conductor above the contacts, net l, its pin,
        around the channel's lower left corner: an L, 1 um up the channel's
        left side, `side` from it, and on below it, `below` from it, past
        its right side, so that its concave corner faces the channel; or,
        `side` None, the arm below alone. The gate's poly beyond the channel
        is over 8 um from it, Magic's halo, so that nothing but the channel
        couples to l."""
        cell = Cell(f"concave_{side}_{below}")
        length = self.pdk.device_class("core").min_length_nm
        width = self.widths()[0]
        self._gate(cell, 0, width, "g", up=True, short=True)
        cell.add("diff", Rect(0, 0, length, width))
        cell.add("diff", Rect(-1_000, 0, 0, width), "s")
        cell.add("diff", Rect(length, 0, length + 1_000, width), "d")
        whole = Rect(-1_000, 0, length + 1_000, width)
        cell.add("nplus", whole.grown(self.tech.enclosure("nplus", "diff").sides))
        above = self.tech.cut("contact").above
        wide = self.tech.width(above)
        x = -wide - (below if side is None else side)
        arm = Rect(x, -below - wide, length + 500, -below)
        cell.add(above, arm, "l")
        if side is not None:
            cell.add(above, Rect(x, -below - wide, -side, 1_000), "l")
        cell.pin("l", above, arm)
        cell.freeze()
        return cell

    def concave(self, side: int | None, below: int) -> str:
        """The netlist of `_concave`, extracted once."""
        return self.extract(
            f"concave_{side}_{below}", lambda: self._concave(side, below)
        )

    def corner_coupling(
        self, side: int | None, below: int, *, scale_grid: bool = False
    ) -> float:
        """The coupling between g and l of `_concave` in aF, as its .ext file
        has it, extracted with Magic's corner fringe (`extract do corners`),
        which the parasitic extraction leaves off: the .ext keeps a negative
        coupling, where the netlist would drop it."""
        name = f"corners_{side}_{below}_{scale_grid}"
        path = self.directory / f"{name}.gds"
        gds.write(self._concave(side, below), self.tech, path)
        workdir = self.directory / name
        workdir.mkdir(parents=True, exist_ok=True)
        # Rescale after the extraction style has loaded: ec_offset changed
        # from int to float upstream, so the fringe-distance patch must use
        # float scaling too. GDS import then keeps the physical geometry.
        script = (
            ("scalegrid 1 2\n" if scale_grid else "")
            + magic_testing.load_top_cell(path)
            + (
                "extract do capacitance\nextract do coupling\n"
                "extract do corners\nextract all\n"
            )
        )
        lines = magic_testing.run_magic(
            self.magic, self.pdk, script, workdir, parasitics=True
        )
        cell = magic_testing.loaded_cell(lines, path)
        coupling = 0.0
        for line in (workdir / f"{cell}.ext").read_text().splitlines():
            words = line.split()
            nodes = {word.strip('"') for word in words[1:3]}
            if words[:1] == ["cap"] and nodes == {"g", "l"}:
                coupling += float(words[3])
        return coupling

    def transistor_netlist(
        self,
        width: int,
        drain_gap: int = 0,
        gates: int = 1,
        middle_pin: bool = False,
    ) -> str:
        """The netlist of `transistor`, extracted once."""
        name = f"transistor_{width}_{drain_gap}_{gates}_{middle_pin}"

        def draw() -> Cell:
            cell, _ = self.transistor(
                name, width, drain_gap, gates=gates, middle_pin=middle_pin
            )
            cell.freeze()
            return cell

        return self.extract(name, draw)

    def widths(self) -> tuple[int, int]:
        """The transistors' widths: `_COLUMN_CONTACTS` contacts tall."""
        cut = self.tech.cut("contact")
        sides = self.tech.enclosure("diff", "contact").sides
        narrow, wide = (
            2 * sides + cut.size_nm + (n - 1) * (cut.size_nm + cut.space_nm)
            for n in _COLUMN_CONTACTS
        )
        return narrow, wide

    def _from_drain(self, name: str) -> tuple[Cell, int, int]:
        """A transistor whose drain's li leads down to a point below it, from
        which a fixture goes on. Returns the cell, unfrozen, and the point."""
        cell, strip = self.transistor(name, self.widths()[0])
        cell.pins = [pin for pin in cell.pins if pin.net != "d"]
        y = -2_000
        above = self.tech.cut("contact").above
        cell.add(above, Rect(strip.x0, y - strip.width // 2, strip.x1, strip.y0), "d")
        return cell, strip.cx, y

    def _via(self, cell: Cell, bottom: str, top: str, x: int, y: int) -> None:
        for shape in primitives.via(self.tech, bottom, top, x, y, "d"):
            cell.add(shape.layer, shape.rect, shape.net)

    def wire(self, layer: str, length: int, width: int | None = None) -> float:
        """The resistance from the end of `length` nm of `layer`, `width`
        wide or at its least width, from the drain, to the drain."""
        wide = self.tech.width(layer) if width is None else width

        def draw() -> Cell:
            cell, x, y = self._from_drain(f"wire_{layer}")
            base = self.tech.cut("contact").above
            if layer != base:
                self._via(cell, base, layer, x, y)
            half = wide // 2
            cell.add(layer, Rect(x - half, y - half, x + length + half, y + half), "d")
            end = x + length
            pin = self.tech.width(layer) // 2
            cell.pin("d", layer, Rect(end - pin, y - pin, end + pin, y + pin))
            cell.freeze()
            return cell

        name = f"wire_{layer}_{length}" + ("" if width is None else f"_{width}")
        return _to_terminal(self.extract(name, draw), "d", 1)

    def chain(self, cut: str, below: str, implant: str, cuts: int, pitch: int) -> float:
        """The resistance from the end of a chain of `cuts` cuts `pitch`
        apart, from the drain, to the drain: each between conductor `below`
        and the cut's layer above, through `implant` on diffusion, and joined
        alternately on the layer above and on `below`."""
        above = self.tech.cut(cut).above
        size = self.tech.cut(cut).size_nm
        drawn_below = below in ("poly", "diff")

        def width(layer: str) -> int:
            wide = size + 2 * self.tech.enclosure(layer, cut).sides
            if not drawn_below or layer != below:
                wide = max(wide, self.tech.width(layer))
            return -(-wide // 2) * 2

        reach = size // 2 + max(
            self.tech.enclosure(layer, cut).ends for layer in (below, above)
        )

        def draw() -> Cell:
            cell, x, y = self._from_drain(f"chain_{cut}_{below}")
            base = self.tech.cut("contact").above
            if above != base:
                self._via(cell, base, above, x, y)
            start = x + 1_000
            end = start + 2 * _CHAIN_CUTS * pitch
            points = [x, *(start + k * pitch for k in range(cuts)), end]
            for k, (x0, x1) in enumerate(zip(points, points[1:])):
                layer = above if k % 2 == 0 else below
                half = width(layer) // 2
                segment = Rect(x0 - reach, y - half, x1 + reach, y + half)
                cell.add(layer, segment, "d")
                if layer == "diff":
                    enclosure = self.tech.enclosure(implant, "diff").sides
                    cell.add(implant, segment.grown(enclosure))
            for k in range(cuts):
                at = start + k * pitch
                if drawn_below:
                    square = Rect.centered(at, y, size, size)
                    cell.add(cut, square, "d")
                    ends = self.tech.enclosure(above, cut).ends
                    cell.add(
                        above,
                        Rect(square.x0 - ends, square.y0, square.x1 + ends, square.y1),
                        "d",
                    )
                else:
                    for shape in primitives.via(self.tech, below, above, at, y, "d"):
                        cell.add(shape.layer, shape.rect, shape.net)
            if implant == "pplus":
                # Short of the transistor, which it would turn into a tap.
                well = self.tech.enclosure("nwell", "diff").sides + 500
                cell.add("nwell", Rect(start - well, y - well, end + well, y + well))
            half = width(above) // 2
            cell.pin("d", above, Rect(end - half, y - half, end + half, y + half))
            cell.freeze()
            return cell

        name = f"chain_{cut}_{below}_{implant}_{cuts}_{pitch}"
        return _to_terminal(self.extract(name, draw), "d", 1)

    # --- Plates --------------------------------------------------------

    def plates(self, name: str, draw: Callable[[Cell], None]) -> float:
        """The capacitance of net a, which `draw` draws in a cell of its
        own, to everything else."""

        def drawn() -> Cell:
            cell = Cell(name)
            draw(cell)
            cell.freeze()
            return cell

        return _capacitance(self.extract(name, drawn), "a")

    # --- Resistors -----------------------------------------------------

    def resistor(
        self,
        resistor_class: str,
        length: int,
        change: Callable[[Cell, Rect, Rect], None] | None = None,
        name: str = "",
    ) -> str:
        """The netlist of a resistor of `resistor_class` `length` nm long from
        a to b, a script's resistor row, exporting its terminals and its tap's
        rail directly, drawn and finished through `script_layout` and `draw`,
        which `change` changes, given its body's and its a end's head's
        poly."""
        netlist = Netlist()
        resistor = self.pdk.resistor_class(resistor_class).resistor(l=length)
        netlist.add("R1", resistor, a="a", b="b", body="vss")
        block = netlist.build("resistor", [inout("a"), inout("b"), ground("vss")])

        def draw() -> Cell:
            drawn = _draw_resistor(block, self.pdk)
            if change is None:
                return drawn
            cell = Cell(drawn.name)
            for shape in drawn.shapes:
                cell.add(shape.layer, shape.rect, shape.net)
            for pin in drawn.pins:
                cell.pin(pin.net, pin.layer, pin.rect)
            (body,) = [s.rect for s in drawn.shapes if s.layer == "resistor"]
            (head,) = [
                s.rect for s in drawn.shapes if s.layer == "poly" and s.net == "a"
            ]
            change(cell, body, head)
            cell.freeze()
            return cell

        return self.extract(name or f"resistor_{resistor_class}_{length}", draw)


class ExtractionRulesTest(unittest.TestCase):
    rules: extraction_rules_pb2.ExtractionRules
    pdk: pdk_lib.Pdk
    fixtures: _Fixtures

    @classmethod
    def setUpClass(cls) -> None:
        cls.rules = text_format.Parse(
            _runfile(RULES).read_text(), extraction_rules_pb2.ExtractionRules()
        )
        cls.pdk = pdk_testing.load(PDK)
        cls.fixtures = _Fixtures(cls.pdk, _runfile(MAGIC), Path(tempfile.mkdtemp()))

    def _close(self, measured: float, predicted: float, scale: float = 0.0) -> bool:
        """Whether `measured` is within the tolerance of `predicted`, or, where
        that is none, of `scale`, what the rule leaves out would give."""
        reference = abs(predicted) or abs(scale)
        self.assertGreater(reference, 0)
        return abs(measured - predicted) <= self.rules.tolerance * reference

    def _measures(self, kind: str) -> list[extraction_rules_pb2.Measure]:
        found = [
            measure
            for rule in self.rules.rules
            for measure in rule.measures
            if measure.WhichOneof("fixture") == kind
        ]
        if not found:
            self.skipTest(f"no rule of {PDK}'s needs a {kind} fixture")
        return found

    def _check(
        self,
        measure: extraction_rules_pb2.Measure,
        held: bool,
        what: str,
        value: float | None = None,
    ) -> None:
        """That `measure` is held as its data says, and where it records
        what its fixture extracted (`recorded`), that the fixture's `value`
        is that within the tolerance."""
        print(f"{measure.WhichOneof('fixture')}: {what}: {'' if held else 'not '}held")
        self.assertEqual(
            held,
            measure.held,
            f"{what}: the extraction {'holds' if held else 'no longer holds'} "
            "its figure; answer the rule again in the rules index",
        )
        if measure.HasField("recorded"):
            assert value is not None, what
            self.assertTrue(
                self._close(value, measure.recorded),
                f"{what}: the extraction gives {value:.4g} where it gave "
                f"{measure.recorded:.4g}; record it again",
            )

    # --- Resistance ----------------------------------------------------

    def _wire_added(self, layer: str, width: int | None = None) -> float:
        """The resistance that the longer of `_LENGTHS_NM` of `layer` adds,
        `width` wide or at its least width."""
        short, long = (self.fixtures.wire(layer, n, width) for n in _LENGTHS_NM)
        return long - short

    def test_sheets(self) -> None:
        """A wide wire (`_SHEET_WIDTH_NM`) adds the figure's resistance a
        square: a figure 2 % off would fail."""
        for measure in self._measures("sheet"):
            sheet = measure.sheet
            added = self._wire_added(sheet.layer, _SHEET_WIDTH_NM)
            squares = (_LENGTHS_NM[1] - _LENGTHS_NM[0]) / _SHEET_WIDTH_NM
            with self.subTest(layer=sheet.layer):
                self._check(
                    measure,
                    self._close(added, sheet.sheet.value * squares),
                    f"{sheet.layer}: {added:.4g} ohms for {squares:.4g} squares",
                )

    def test_a_sheet_off_by_twice_the_tolerance_fails(self) -> None:
        """A wire's measure catches a wrong figure: what the extraction gives
        is held to no figure twice the tolerance over or under the rule's,
        as an extraction whose sheet resistance were as far off from the
        rule's would fail."""
        for measure in self._measures("sheet"):
            sheet = measure.sheet
            squares = (_LENGTHS_NM[1] - _LENGTHS_NM[0]) / _SHEET_WIDTH_NM
            added = self._wire_added(sheet.layer, _SHEET_WIDTH_NM)
            for factor in (1 - 2 * self.rules.tolerance, 1 + 2 * self.rules.tolerance):
                with self.subTest(layer=sheet.layer, factor=factor):
                    self.assertFalse(
                        self._close(added, factor * sheet.sheet.value * squares)
                    )

    def test_width_biases(self) -> None:
        """A wire at its least width adds the figure's resistance a square of
        a wire wider by the models' bias."""
        for measure in self._measures("width_bias"):
            bias = measure.width_bias
            width = self.fixtures.tech.width(bias.layer)
            added = self._wire_added(bias.layer)
            length = _LENGTHS_NM[1] - _LENGTHS_NM[0]
            predicted = bias.sheet.value * length / (width + bias.bias_nm.value)
            with self.subTest(layer=bias.layer):
                self._check(
                    measure,
                    self._close(added, predicted),
                    f"{bias.layer}: {added:.4g} ohms against {predicted:.4g}",
                )

    def test_cuts(self) -> None:
        """Each cut of a chain adds the figure's resistance: the chain's added
        resistance a cut, at two pitches, extrapolated to none between the
        cuts."""
        for measure in self._measures("cut"):
            cut = measure.cut
            per_cut = [
                (
                    self.fixtures.chain(cut.cut, cut.below, cut.implant, _CHAIN_CUTS, p)
                    - self.fixtures.chain(cut.cut, cut.below, cut.implant, 0, p)
                )
                / _CHAIN_CUTS
                for p in _PITCHES_NM
            ]
            # Linear in the pitch, and the second pitch twice the first.
            ohms = 2 * per_cut[0] - per_cut[1]
            with self.subTest(cut=cut.cut, below=cut.below, implant=cut.implant):
                self._check(
                    measure,
                    self._close(ohms, cut.ohms.value),
                    f"{cut.cut} on {cut.below}: {ohms:.4g} ohms against "
                    f"{cut.ohms.value:.4g}",
                )

    def test_gates(self) -> None:
        """A gate's resistance from its contact reaches the middle of its
        channel: a wider gate adds its poly's resistance over half the added
        width."""
        (measure,) = self._measures("gate")
        widths = self.fixtures.widths()
        ohms = [
            _to_terminal(self.fixtures.transistor_netlist(width), "g", 2)
            for width in widths
        ]
        length = self.pdk.device_class("core").min_length_nm
        squares = (widths[1] - widths[0]) / 2 / length
        predicted = measure.gate.sheet.value * squares
        self._check(
            measure,
            self._close(ohms[1] - ohms[0], predicted),
            f"{ohms[1] - ohms[0]:.4g} ohms against {predicted:.4g}",
        )

    def test_diffusion(self) -> None:
        """A drain contacted further from its gate adds no resistance:
        `_DRAIN_GAPS_NM` apart, the diffusion's figure would add its
        resistance over the added length."""
        (measure,) = self._measures("diffusion")
        width = self.fixtures.widths()[0]
        ohms = [
            _to_terminal(self.fixtures.transistor_netlist(width, gap), "d", 1)
            for gap in _DRAIN_GAPS_NM
        ]
        added = ohms[1] - ohms[0]
        would = (
            measure.diffusion.sheet.value
            * (_DRAIN_GAPS_NM[1] - _DRAIN_GAPS_NM[0])
            / width
        )
        self._check(
            measure,
            self._close(added, 0, would),
            f"{added:.4g} ohms, {would:.4g} at its sheet's",
        )

    def test_contact_columns(self) -> None:
        """A drain's column of contacts at the least space from its gate,
        pinned on its middle contact's li, has between its pin and its
        terminal what the rules give it with no resistance in its diffusion:
        a ladder of its contacts, each the contact's figure, from the li
        between them, li's figure a square, to the terminal, fed at its
        middle (`_ladder`)."""
        (measure,) = self._measures("contact_column")
        column = measure.contact_column
        width = self.fixtures.widths()[0]
        spice = self.fixtures.transistor_netlist(width, middle_pin=True)
        ohms = _to_terminal(spice, "d", 1)
        cut = self.fixtures.tech.cut("contact")
        sides = self.fixtures.tech.enclosure("diff", "contact").sides
        pitch = cut.size_nm + cut.space_nm
        count = (width - 2 * sides - cut.size_nm) // pitch + 1
        # The li over the column is as wide as its contacts.
        segment = column.sheet.value * pitch / (cut.size_nm + column.bias_nm.value)
        predicted = _ladder(count, column.ohms.value, segment)
        self._check(
            measure,
            self._close(ohms, predicted),
            f"{ohms:.4g} ohms against {count} contacts' ladder, {predicted:.4g}",
            ohms,
        )

    def test_source_drain_squares(self) -> None:
        """The extracted transistors give their sources' and drains' squares."""
        (measure,) = self._measures("squares")
        spice = self.fixtures.transistor_netlist(self.fixtures.widths()[0])
        (device,) = _devices(spice)
        given = {word.split("=")[0] for word in device if "=" in word}
        self._check(measure, {"nrs", "nrd"} <= given, f"parameters {sorted(given)}")

    def test_model_diffusion(self) -> None:
        """A drain contacted further from its gate has, through its nrd, the
        resistance that BSIM4 gives it, rsh times nrd, as rgeomod is 0
        (ngspice's b4temp.c): the figure's a square where the model's rsh,
        which every card of the core class's NMOS gives, is the figure."""
        (measure,) = self._measures("model_diffusion")
        model = measure.model_diffusion
        (core,) = [c for c in self.pdk.descriptor.device_classes if c.name == "core"]
        cards = _model_cards(
            (pdk_lib.root(self.pdk) / model.model_sheet.file).read_text(),
            core.nmos.cell,
        )
        self.assertTrue(cards, core.nmos.cell)
        for name, card in cards.items():
            with self.subTest(card=name):
                self.assertEqual(float(card["rsh"]), model.model_sheet.value)
                self.assertEqual(float(card.get("rgeomod", "0")), 0)
        width = self.fixtures.widths()[0]
        spice = self.fixtures.transistor_netlist(width, _DRAIN_GAPS_NM[1])
        (device,) = _devices(spice)
        nrd = float(dict(w.split("=") for w in device if "=" in w)["nrd"])
        ohms = model.model_sheet.value * nrd
        predicted = model.sheet.value * nrd
        self._check(
            measure,
            self._close(ohms, predicted),
            f"{ohms:.4g} ohms for {nrd:.4g} squares against {predicted:.4g}",
        )

    def test_squares_follow_the_terminals(self) -> None:
        """Each transistor's nrd and nrs are of the diffusion of the nets
        that Magic puts in its drain's and its source's places: a drain
        `_DRAIN_GAPS_NM[0]` further from its gate than the source, as drawn,
        mirrored, so that it is on the low side, and turned, with an odd and
        an even number of contacts in a column (`_contacts`). Each is its
        column's distance from the gate over the width, and the spreading
        along the stretches that its cuts don't reach, the enclosure at each
        end and the space between each two, in its region's depth
        (extraction/diffusions.rs); and its sa and sb, in the netlists'
        unit, run to its diffusion's ends."""
        cut = self.fixtures.tech.cut("contact")
        enclosure = self.fixtures.tech.enclosure("diff", "contact")
        gap = (self.pdk.descriptor.source_drain.shared_nm - cut.size_nm) // 2
        extra = _DRAIN_GAPS_NM[0]
        unit = simulation_lib.cards_of(self.pdk).length_unit_m
        odd = self.fixtures.widths()[0]
        for width in (odd, odd - cut.size_nm - cut.space_nm):
            count = (width - 2 * enclosure.sides - cut.size_nm) // (
                cut.size_nm + cut.space_nm
            ) + 1
            cubes = 2 * enclosure.sides**3 + (count - 1) * cut.space_nm**3 / 4
            spaces = {"d": gap + extra, "s": gap}
            depths = {
                net: space + cut.size_nm + enclosure.ends
                for net, space in spaces.items()
            }
            squares = {
                net: spaces[net] / width + cubes / (3 * depths[net] * width**2)
                for net in spaces
            }
            for placing in _PLACINGS:
                name = f"squares_{width}_{placing}"
                cell, _ = self.fixtures.transistor(name, width, extra)
                spice = self.fixtures.extract(name, lambda: _placed(cell, placing))
                (device,) = _devices(spice)
                values = dict(word.split("=") for word in device if "=" in word)
                drain, source = _net(device[1]), _net(device[3])
                with self.subTest(width=width, placing=placing):
                    self.assertAlmostEqual(
                        cards_lib.number(values["nrd"]), squares[drain], places=5
                    )
                    self.assertAlmostEqual(
                        cards_lib.number(values["nrs"]), squares[source], places=5
                    )
                    # The source is the low side, sa's.
                    self.assertAlmostEqual(
                        cards_lib.number(values["sa"]) * unit,
                        depths[source] * 1e-9,
                        places=12,
                    )
                    self.assertAlmostEqual(
                        cards_lib.number(values["sb"]) * unit,
                        depths[drain] * 1e-9,
                        places=12,
                    )

    def test_resistor_bodies(self) -> None:
        """A resistor's body has no resistance of its nets: the device is its
        drawn length, and its ends have under the tolerance of the body's
        resistance between them and their pins."""
        for measure in self._measures("resistor_body"):
            name = measure.resistor_body.resistor_class
            descriptor = self.pdk.resistor_class(name).descriptor
            length = 5 * descriptor.min_length_nm
            spice = self.fixtures.resistor(name, length)
            (device,) = _devices(spice)
            parameters = dict(word.split("=") for word in device if "=" in word)
            extracted = cards_lib.number(parameters[descriptor.spice.length])
            unit = simulation_lib.cards_of(self.pdk).length_unit_m
            width = descriptor.fixed_width_nm or descriptor.min_width_nm
            body = value_in(descriptor.sheet_resistance, "ohm/sq") * length / width
            wiring = max(_to_terminal(spice, end, k) for k, end in ((1, "a"), (2, "b")))
            with self.subTest(resistor_class=name):
                self._check(
                    measure,
                    round(extracted * unit * 1e9) == length
                    and self._close(wiring, 0, body),
                    f"l={extracted:g}, {wiring:.4g} ohms of wiring",
                )

    # --- Capacitance ---------------------------------------------------

    def test_contacts(self) -> None:
        """Plates joined by an array of cuts have the capacitance of plates
        joined by one: a contact adds none."""
        for measure in self._measures("contact_capacitance"):
            cut = self.fixtures.tech.cut(measure.contact_capacitance.cut)
            below = cut.below[0]
            size = 5_000

            def plates(count: int) -> Callable[[Cell], None]:
                def draw(cell: Cell) -> None:
                    for layer in (below, cut.above):
                        cell.add(layer, Rect(0, 0, size, size), "a")
                    pitch = cut.size_nm + cut.space_nm
                    for i in range(count):
                        for j in range(count):
                            x, y = 500 + i * pitch, 500 + j * pitch
                            square = Rect(x, y, x + cut.size_nm, y + cut.size_nm)
                            cell.add(cut.name, square, "a")
                    cell.pin("a", cut.above, Rect(0, 0, 500, 500))

                return draw

            one = self.fixtures.plates(f"plates_{cut.name}_1", plates(1))
            many = self.fixtures.plates(f"plates_{cut.name}_10", plates(10))
            with self.subTest(cut=cut.name):
                self._check(
                    measure, self._close(many, one), f"{many:.6g} fF against {one:.6g}"
                )

    def _transistors(self, gates: int) -> list[str]:
        """The netlists of transistors of both `widths`, with `gates` gates."""
        return [
            self.fixtures.transistor_netlist(width, gates=gates)
            for width in self.fixtures.widths()
        ]

    def _added_width(self) -> int:
        widths = self.fixtures.widths()
        return widths[1] - widths[0]

    def test_gate_area(self) -> None:
        """A wider gate has no more capacitance to the substrate: its channel
        has none, which poly's figure would give it."""
        (measure,) = self._measures("gate_area")
        added = []
        for spice in self._transistors(1):
            (device,) = _devices(spice)
            added.append(_capacitance(spice, "g", _net(device[4])))
        length = self.pdk.device_class("core").min_length_nm
        would = measure.gate_area.area_cap.value * length * self._added_width() * 1e-9
        self._check(
            measure,
            self._close(added[1] - added[0], 0, would),
            f"{added[1] - added[0]:.4g} fF, {would:.4g} at poly's figure",
        )

    def test_parallel_wire_coupling_characterization(self) -> None:
        """Pin the changed sidewall normalization and fractional offsets.
        These figures characterize the engine and tech file together;
        agreement does not establish physical accuracy of their fits."""
        for measure in self._measures("parallel_wires"):
            wires = measure.parallel_wires
            predicted = wires.coefficient.value / (
                wires.gap_nm / 1_000 + wires.offset_um.value
            )
            for turned in (False, True):
                short, long = (
                    _capacitance(
                        self.fixtures.parallel_wires(
                            wires.layer, wires.gap_nm, length, turned
                        ),
                        "a",
                        "b",
                    )
                    for length in _LENGTHS_NM
                )
                # fF per nm -> aF per um.
                measured = (long - short) / (_LENGTHS_NM[1] - _LENGTHS_NM[0]) * 1e6
                with self.subTest(layer=wires.layer, gap=wires.gap_nm, turned=turned):
                    self._check(
                        measure,
                        self._close(measured, predicted),
                        f"{wires.layer} gap {wires.gap_nm} nm, turned={turned}: "
                        f"{measured:.6g} aF/um against {predicted:.6g}",
                        measured,
                    )

    def test_a_concave_corner_beside_a_gate(self) -> None:
        """li around a gate's corner, an L whose concave corner faces the
        channel (`concave`): at the least space on both sides, where li has
        no fringe to the gate, nor has the concave corner's correction for
        what its two edges' fringes count twice, they don't couple; just
        beyond it, they do; and with its side arm at the least space and the
        arm below further, the L couples as that arm alone does, as only
        that arm's fringe counts the corner's quadrant."""
        (measure,) = self._measures("local_beside_gate")
        if not measure.local_beside_gate.beyond_nm:
            self.skipTest(f"{PDK}'s li keeps its fringe to gates at any distance")
        cut = self.fixtures.tech.cut("contact")
        least = (self.pdk.descriptor.source_drain.shared_nm - cut.size_nm) // 2
        at, beyond, mixed, alone = (
            _capacitance(self.fixtures.concave(side, below), "g", "l")
            for side, below in (
                (least, least),
                (least + 50, least + 50),
                (least, 4 * least),
                (None, 4 * least),
            )
        )
        corners = [
            self.fixtures.corner_coupling(side, below)
            for side, below in (
                (least, least),
                (least + 50, least + 50),
                (least, 4 * least),
                (None, 4 * least),
            )
        ]
        print(
            f"concave corner: {at:.4g} fF at {least} nm, {beyond:.4g} at "
            f"{least + 50}; {mixed:.6g} with the arm below at {4 * least}, "
            f"{alone:.6g} for that arm alone; with corners, in aF: "
            + ", ".join(f"{c:.6g}" for c in corners)
        )
        self.assertEqual(at, 0)
        self.assertGreater(beyond, 0)
        self.assertAlmostEqual(mixed, alone, delta=1e-6)
        with self.subTest(corners=True):
            self.assertEqual(corners[0], 0)
            self.assertGreater(corners[1], 0)
            self.assertAlmostEqual(corners[2], corners[3], delta=1e-3)
        for (side, below), expected in zip(
            (
                (least, least),
                (least + 50, least + 50),
                (least, 4 * least),
                (None, 4 * least),
            ),
            corners,
            strict=True,
        ):
            with self.subTest(scale_grid=True, side=side, below=below):
                actual = self.fixtures.corner_coupling(side, below, scale_grid=True)
                self.assertAlmostEqual(actual, expected, delta=1e-3)

    def test_local_beside_gates(self) -> None:
        """A wider gate has no more capacitance to the li over its source's and
        drain's contacts, at the least space from it: li's fringe to poly
        would give it some on each side."""
        (measure,) = self._measures("local_beside_gate")
        coupled = [
            _capacitance(spice, "g", "s") + _capacitance(spice, "g", "d")
            for spice in self._transistors(1)
        ]
        would = 2 * measure.local_beside_gate.fringe.value * self._added_width() * 1e-6
        held = self._close(coupled[1] - coupled[0], 0, would)
        what = f"{coupled[1] - coupled[0]:.4g} fF, {would:.4g} at li's fringe"
        beyond = measure.local_beside_gate.beyond_nm
        if beyond:
            cut = self.fixtures.tech.cut("contact")
            least = (self.pdk.descriptor.source_drain.shared_nm - cut.size_nm) // 2
            far = [
                _capacitance(
                    self.fixtures.transistor_netlist(width, beyond - least), "g", "d"
                )
                for width in self.fixtures.widths()
            ]
            kept = far[1] - far[0]
            held = held and kept > self.rules.tolerance * would / 2
            what += f"; {kept:.4g} fF from li {beyond} nm away"
        self._check(measure, held, what)

    def test_gates_fringe(self) -> None:
        """Two gates of different nets on one diffusion, a column of contacts
        between them, couple no more where they are wider."""
        (measure,) = self._measures("gates_fringe")
        coupled = [_capacitance(spice, "g1", "g2") for spice in self._transistors(2)]
        would = measure.gates_fringe.sidewall.value * self._added_width() * 1e-6
        self._check(
            measure,
            self._close(coupled[1] - coupled[0], 0, would),
            f"{coupled[1] - coupled[0]:.4g} fF, {would:.4g} at poly's sidewall",
        )

    def test_merged_metal(self) -> None:
        """A plate drawn as two overlapping rectangles has the capacitance of
        one rectangle of its outline."""
        for measure in self._measures("merged_metal"):
            layer = measure.merged_metal.layer

            def plate(*rects: Rect) -> Callable[[Cell], None]:
                def draw(cell: Cell) -> None:
                    for rect in rects:
                        cell.add(layer, rect, "a")
                    cell.pin("a", layer, Rect(0, 0, 500, 500))

                return draw

            one = self.fixtures.plates(
                f"plate_{layer}", plate(Rect(0, 0, 5_000, 5_000))
            )
            two = self.fixtures.plates(
                f"plates_{layer}",
                plate(Rect(0, 0, 3_000, 5_000), Rect(2_000, 0, 5_000, 5_000)),
            )
            with self.subTest(layer=layer):
                self._check(
                    measure, self._close(two, one), f"{two:.6g} fF against {one:.6g}"
                )

    def test_resistor_body_capacitance(self) -> None:
        """A longer resistor body adds no capacitance to its ends: poly's
        figures would give it its area's and its sides'."""
        for measure in self._measures("resistor_body_capacitance"):
            figures = measure.resistor_body_capacitance
            descriptor = self.pdk.resistor_class(figures.resistor_class).descriptor
            lengths = (5 * descriptor.min_length_nm, 40 * descriptor.min_length_nm)
            ends = [
                _capacitance(spice, "a") + _capacitance(spice, "b")
                for spice in (
                    self.fixtures.resistor(figures.resistor_class, n) for n in lengths
                )
            ]
            width = descriptor.fixed_width_nm or descriptor.min_width_nm
            added = lengths[1] - lengths[0]
            would = (
                figures.area_cap.value * width * added * 1e-9
                + figures.perimeter_cap.value * 2 * added * 1e-6
            )
            with self.subTest(resistor_class=figures.resistor_class):
                self._check(
                    measure,
                    self._close(ends[1] - ends[0], 0, would),
                    f"{ends[1] - ends[0]:.4g} fF, {would:.4g} at poly's figures",
                )

    def test_resistor_head_capacitance(self) -> None:
        """A resistor's head lengthened by `_HEAD_NM` of poly, with the
        marks around it, adds no capacitance to its end: poly's figures
        would give the added poly its area's and its sides'."""
        for measure in self._measures("resistor_head_capacitance"):
            figures = measure.resistor_head_capacitance
            descriptor = self.pdk.resistor_class(figures.resistor_class).descriptor
            length = 5 * descriptor.min_length_nm

            def longer(cell: Cell, body: Rect, head: Rect) -> None:
                sign = 1 if head.y0 >= body.y1 else -1
                edge = head.y1 if sign > 0 else head.y0
                cell.add(
                    "poly", _rect(head.x0, edge, head.x1, edge + sign * _HEAD_NM), "a"
                )
                # The marks and implants around the head, which reach past it.
                for shape in list(cell.shapes):
                    if shape.net or not (shape.rect.y0 < edge < shape.rect.y1):
                        continue
                    if not (shape.rect.x0 <= head.x0 and head.x1 <= shape.rect.x1):
                        continue
                    r = shape.rect
                    grown = (
                        Rect(r.x0, r.y0, r.x1, r.y1 + _HEAD_NM)
                        if sign > 0
                        else Rect(r.x0, r.y0 - _HEAD_NM, r.x1, r.y1)
                    )
                    cell.add(shape.layer, grown)

            ends = [
                _capacitance(
                    self.fixtures.resistor(
                        figures.resistor_class, length, change, name
                    ),
                    "a",
                )
                for change, name in ((None, ""), (longer, "resistor_longer_head"))
            ]
            width = descriptor.fixed_width_nm or descriptor.min_width_nm
            would = (
                figures.area_cap.value * width * _HEAD_NM * 1e-9
                + figures.perimeter_cap.value * 2 * _HEAD_NM * 1e-6
            )
            with self.subTest(resistor_class=figures.resistor_class):
                self._check(
                    measure,
                    self._close(ends[1] - ends[0], 0, would),
                    f"{ends[1] - ends[0]:.4g} fF, {would:.4g} at poly's figures",
                )

    def test_resistor_regions(self) -> None:
        """A resistor's poly within `within_nm` of its body's marker has no
        capacitance: the marker drawn short of the body's end at a by half
        that, so that its poly there is its head's, adds none to the end,
        where poly's figures would give that poly its area's and its
        sides'."""
        for measure in self._measures("resistor_region"):
            figures = measure.resistor_region
            descriptor = self.pdk.resistor_class(figures.resistor_class).descriptor
            length = 5 * descriptor.min_length_nm
            short = figures.within_nm // 2

            def shorter(cell: Cell, body: Rect, head: Rect) -> None:
                (marker,) = [s for s in cell.shapes if s.layer == "polyres"]
                cell.shapes.remove(marker)
                r = marker.rect
                if head.y0 >= body.y1:
                    cell.add("polyres", Rect(r.x0, r.y0, r.x1, r.y1 - short))
                else:
                    cell.add("polyres", Rect(r.x0, r.y0 + short, r.x1, r.y1))

            name = f"resistor_short_marker_{figures.within_nm}"
            ends = [
                _capacitance(
                    self.fixtures.resistor(figures.resistor_class, length, change, n),
                    "a",
                )
                for change, n in ((None, ""), (shorter, name))
            ]
            width = descriptor.fixed_width_nm or descriptor.min_width_nm
            would = (
                figures.area_cap.value * width * short * 1e-9
                + figures.perimeter_cap.value * 2 * short * 1e-6
            )
            with self.subTest(within_nm=figures.within_nm):
                self._check(
                    measure,
                    self._close(ends[1] - ends[0], 0, would),
                    f"{ends[1] - ends[0]:.4g} fF, {would:.4g} at poly's figures",
                )

    # --- The data ------------------------------------------------------

    def _figures(self) -> list[extraction_rules_pb2.Figure]:
        found = []
        for rule in self.rules.rules:
            for measure in rule.measures:
                fixture = getattr(measure, measure.WhichOneof("fixture"))
                found.extend(
                    value
                    for _, value in fixture.ListFields()
                    if isinstance(value, extraction_rules_pb2.Figure)
                )
                found.extend(measure.disagreeing)
        return found

    def test_figures_are_their_sources(self) -> None:
        """Verify each pinned source line and the selected figure on it.

        The source uses the fixture's unit or a factor of 1,000 in either
        direction, as with milliohms and micrometres.
        """
        sources = [_runfile(path) for path in SOURCES]
        for figure in self._figures():
            with self.subTest(file=figure.file, line=figure.line):
                if figure.file.startswith(f"{PDK}/"):
                    path = pdk_lib.root(self.pdk) / figure.file
                else:
                    (path,) = [
                        p for p in sources if p.as_posix().endswith("/" + figure.file)
                    ]
                self.assertGreater(figure.line, 0)
                source_line = path.read_text(encoding="utf-8").splitlines()[
                    figure.line - 1
                ]
                self.assertEqual(
                    hashlib.sha256(source_line.encode("utf-8")).hexdigest(),
                    figure.source_line_sha256,
                    "the pinned source line changed",
                )
                numbers = re.findall(r"-?\d+(?:\.\d+)?", source_line)
                self.assertTrue(
                    1 <= figure.source_number <= len(numbers),
                    f"source number {figure.source_number} is outside 1–{len(numbers)}",
                )
                number = float(numbers[figure.source_number - 1])
                self.assertTrue(
                    any(
                        abs(number - figure.value * scale) <= 1e-9 * abs(number)
                        for scale in (1e-3, 1, 1e3)
                    ),
                    f"source number {figure.source_number} is {number}, "
                    f"expected {figure.value} in a compatible unit",
                )

    def test_the_rules_index_answers_each_rule(self) -> None:
        """The PDK's rules index answers each rule here by its measures:
        `has_check: "extraction"` where every one holds, and where one
        doesn't, `not_yet`, the step whose follow-up fixes the extraction;
        and names the extraction for no other rule. A published figure and
        a characterization have no answer."""
        index = text_format.Parse(_runfile(INDEX).read_text(), rules_pb2.RulesIndex())
        keys = {rule.key for rule in self.rules.rules}
        keys_by_digest = {rules_index.ledger_key_sha256(key): key for key in keys}
        cases = {
            keys_by_digest.get(
                row.ledger_case.key, row.ledger_case.key
            ): row.ledger_case
            for row in index.rules
            if row.WhichOneof("answer") == "ledger_case"
        }
        for rule in self.rules.rules:
            if rule.published or rule.characterization:
                self.assertNotIn(rule.key, cases)
                continue
            with self.subTest(rule=rule.key):
                self.assertIn(rule.key, cases)
                case = cases[rule.key]
                if all(measure.held for measure in rule.measures):
                    self.assertEqual(case.WhichOneof("answer"), "has_check")
                    self.assertEqual(case.has_check, "extraction")
                else:
                    self.assertEqual(case.WhichOneof("answer"), "not_yet")
        self.assertEqual(
            sorted(
                key
                for key, case in cases.items()
                if case.WhichOneof("answer") == "has_check"
                and case.has_check == "extraction"
                and key not in keys
            ),
            [],
        )


if __name__ == "__main__":
    PDK, MAGIC, RULES, INDEX, *SOURCES = sys.argv[1:]
    del sys.argv[1:]
    unittest.main()
