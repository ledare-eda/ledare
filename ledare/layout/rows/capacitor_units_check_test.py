"""A row of capacitor units that the rows' placement placed, routed by the
lowering and checked with the PDK's DRC: the second probe of
docs/proposals/done/expressivity_gaps.md ("What the probes showed") on a placed
row, its pins and its bound the placement's own.

The routing is a channel below the row, its legs down: a stub down from each
foot to a via onto its net's track, on the metal above the bottom plates,
the top plates joined by a wire over them, and an order from the top down
that keeps what it orders the bound's space from the row's bound on the
bottom plates' layer, every pad of that metal with it:

- `channel`: the bound, a shield on vss, C1's track, C2's track and a
  second shield, as the capacitor array's channels stand;
- `tight`: the bound and one capacitor's track alone, no shield, so that
  the track's pads stand the bound's space below the feet, the shortest
  leg that the row allows ending where the decks' plate does; on
  gf180mcuD, whose decks hold the plate's space from the plate as they
  grow it against its own net's metal too (MIMTM.1), of units upright and
  of units 5 um by 8 um turned a quarter.

And the misses that a script's host is to refuse before the lowering
(the proposal's "What holds a pad off its own plate", step 3): a track
that no order holds, one ordered above a legs-down row's bound, and one
whose order holds the tracks' metal alone (`layers`). The test records
what the lowering makes of each, on these graphs alone: of the first and
the third, it completes an order of the pad below the bound itself, as of
any object's space, so the pad stands at the bound's space and DRC finds
nothing; the second it refuses. No more than that: a graph pinned nearer
is refused, and the final proof keeps no space from a netless bound that
a shape overlaps (routing/lowering/passes/proofs.rs), so the host's checks
stand.

Usage: capacitor_units_check_test.py <pdk>
"""

from __future__ import annotations

import os
import sys
import tempfile
import unittest
from collections.abc import Sequence
from pathlib import Path

from ledare.layout import cell_pb2, gds
from ledare.layout.cell import Cell, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.routing import graph_texts
from ledare.layout.routing.lowered import DrawnGraph, apply_lowering, objects_of
from ledare.layout.routing.lowering.metric import ConstraintError
from ledare.layout.stick.cases import script_rows
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.schematic import Netlist, ground, inout
from ledare.signoff.drc import drc_check

PDK = ""

# How far left and right of the row the vss columns stand, and how wide
# and tall they are, which the shields run between.
_COLUMN = (2500, 1000, 14000)


def _layout(pdk: pdk_lib.Pdk, pattern: str, length: int, turned: int) -> Layout:
    """A layout of the row of units `pattern` of capacitors C1 and C2, of
    two units each, 5 um wide and `length` long, from top to b1 and b2,
    every unit turned `turned`, legs down, placed alone, from a procedural
    layout of the row alone (`script_rows.rows`)."""
    mim = pdk.capacitor_class("mim")
    netlist = Netlist()
    for name, net in (("C1", "b1"), ("C2", "b2")):
        netlist.add(
            name,
            mim.capacitor(w=5000, l=length, multiplier=2),
            a="top",
            b=net,
        )
    block = netlist.build(
        "capacitor_units_check",
        [inout(n) for n in ("top", "b1", "b2")] + [ground("vss", no_connect=True)],
    )
    layout = Layout(block, pdk)
    angles = {n: turned for n in ("C1", "C2") if turned and n in pattern}
    turns = ", ".join(f'"{n}": {a}' for n, a in angles.items())
    script = (
        "def layout():\n"
        "    place_rows([\n"
        f'        capacitor_units("units", "{pattern}", legs = "down", '
        f"turned = {{{turns}}}),\n"
        "    ])\n"
    )
    script_rows.rows(layout, "units.stk.star", text=script)
    return layout


def _graph(
    tech: Tech,
    layout: Layout,
    nets: Sequence[str],
    shields: tuple[bool, bool],
    order: str | None,
    layers: Sequence[str] = (),
) -> tuple[str, dict[str, Shape], list[str]]:
    """The channel's graph, its pins and its vias: a stub down from each foot of
    `nets`' units to a via, a track for each net between its vias, the top
    plates joined over them, shields on vss above and below the tracks
    where `shields` says, between two vss columns; and the order of `order`
    from the top down, "bound" for one from the row's bound, "reversed" for
    one that puts the tracks above it, None for none, on `layers` alone
    where given."""
    native = layout.native_rows
    assert native is not None
    (row,) = native.rows
    (rules,) = tech.rules.capacitors
    bottom = rules.bottom
    above = tech.conductors[tech.conductors.index(bottom) + 1]
    pins: dict[str, Shape] = {}
    text = ""
    vias: dict[str, list[str]] = {}
    named = {c.name: c.name.replace(".", "_") for c in row.contacts}
    for contact in row.contacts:
        terminal = contact.name.split(".")[2]
        pin = named[contact.name]
        pins[pin] = contact.shape
        if terminal == "b" and contact.shape.net in nets:
            via = f"v_{pin}"
            vias.setdefault(contact.shape.net, []).append(via)
            text += f'nodes {{ via {{ name: "{via}" bottom: "{bottom}" top: "{above}" }} }}\n'
            text += (
                f'segments {{ name: "stub_{pin}" layer: "{bottom}" start: "{pin}" '
                f'end: "{via}" direction: DOWN }}\n'
            )
    tops = sorted(
        (c for c in row.contacts if ".a." in c.name), key=lambda c: c.shape.rect.cx
    )
    for left, right in zip(tops, tops[1:], strict=False):
        start, end = named[left.name], named[right.name]
        text += (
            f'segments {{ name: "top_{start}" layer: "{above}" start: "{start}" '
            f'end: "{end}" direction: RIGHT }}\n'
        )
    bound = native.objects[row.obstacle]
    gap, width, height = _COLUMN
    for side, rect in (
        (
            "l",
            Rect(bound.x0 - gap - width, bound.y0 - height, bound.x0 - gap, bound.y0),
        ),
        (
            "r",
            Rect(bound.x1 + gap, bound.y0 - height, bound.x1 + gap + width, bound.y0),
        ),
    ):
        layout.cell.add(above, rect, "vss", cell_pb2.Shape.BLOCK)
        for end in ("t", "b"):
            pins[f"{side}{end}"] = Shape(above, rect, "vss")
    items = [row.obstacle]
    for end, wanted in zip(("t", "b"), shields, strict=True):
        if not wanted:
            del pins[f"l{end}"], pins[f"r{end}"]
            continue
        text += (
            f'segments {{ name: "shield_{end}" layer: "{above}" start: "l{end}" '
            f'end: "r{end}" direction: RIGHT }}\n'
        )
    tracks = []
    for net in nets:
        first, *rest = vias[net]
        for k, via in enumerate(rest):
            start = first if k == 0 else rest[k - 1]
            text += (
                f'segments {{ name: "track_{net}_{k}" layer: "{above}" start: "{start}" '
                f'end: "{via}" direction: RIGHT }}\n'
            )
        tracks.append(f"track_{net}_0")
    if shields[0]:
        items.append("shield_t")
    items += tracks
    if shields[1]:
        items.append("shield_b")
    if order == "reversed":
        items = [*items[1:], items[0]]
    if order is not None:
        listed = "".join(f' items: "{i}"' for i in items)
        listed += "".join(f' layers: "{layer}"' for layer in layers)
        text += f'orders {{ direction: TOP_TO_BOTTOM{listed} name: "channel" }}\n'
    head = "".join(
        f'nodes {{ pin {{ name: "{name}" source: "{name}" native_area: OFF }} }}\n'
        for name in pins
    )
    return head + text, pins, [v for net in nets for v in vias[net]]


def _lowered(layout: Layout, text: str, pins: dict[str, Shape]) -> DrawnGraph:
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "graph.txtpb"
        path.write_text(text)
        graph = graph_texts.read(path)
    native = layout.native_rows
    assert native is not None
    return apply_lowering(layout, graph, pins, objects_of(native))


def _drc(tech: Tech, layout: Layout, name: str) -> dict[str, int]:
    """The violations of the DRC of everything drawn, by rule, with one
    fill exclusion over the bottom plates, as an array states one over its
    units (the proposal's "DE.4 is the script's statement")."""
    (rules,) = tech.rules.capacitors
    cell = Cell(name)
    shapes = layout._drawn_shapes()
    for s in shapes:
        cell.add(s.layer, s.rect, s.net)
    fill = tech.pdk.descriptor.layout.fill_exclusion
    native = layout.native_rows
    if fill and native is not None:
        plates = [
            s.rect
            for s in native.shapes
            if s.layer == rules.bottom and s.rect.height > 2000
        ]
        cell.add(fill, Rect.bounding(plates), "")
    cell.freeze()
    root = Path(os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR") or tempfile.mkdtemp())
    directory = root / name
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{name}.gds"
    gds.write(cell, tech, path)
    report = drc_check.drc_report(tech.pdk, path, directory / "drc")
    return {r.name or r.description: r.violations for r in report.rules if r.violations}


class CapacitorUnitsCheckTest(unittest.TestCase):
    pdk: pdk_lib.Pdk
    tech: Tech

    @classmethod
    def setUpClass(cls) -> None:
        cls.pdk = pdk_lib.load(PDK)
        cls.tech = Tech(cls.pdk)

    def pads(self, tech: Tech, drawn: DrawnGraph, vias: Sequence[str]) -> list[Rect]:
        """The pads on the bottom plates' metal of `vias`, the shapes on
        that metal that the lowering drew of each, which every one of them
        has."""
        (rules,) = tech.rules.capacitors
        owned: dict[str, list[Rect]] = {}
        for owner, shape in drawn.shapes:
            if shape.layer == rules.bottom:
                owned.setdefault(owner, []).append(shape.rect)
        for via in vias:
            self.assertTrue(owned.get(via), (via, sorted(owned)))
        return [rect for via in vias for rect in owned[via]]

    def _bound(self, layout: Layout) -> Rect:
        native = layout.native_rows
        assert native is not None
        return native.objects["row.units"]

    def test_a_channel_below_the_row_passes_drc(self) -> None:
        layout = _layout(self.pdk, "C1 C2 C1 C2", 5000, 0)
        bound = self._bound(layout)
        text, pins, vias = _graph(
            self.tech, layout, ("b1", "b2"), (True, True), "bound"
        )
        drawn = _lowered(layout, text, pins)
        (rules,) = self.tech.rules.capacitors
        self.assertEqual(len(vias), 4)
        for pad in self.pads(self.tech, drawn, vias):
            self.assertGreaterEqual(bound.y0 - pad.y1, rules.space_nm, pad)
        self.assertEqual(_drc(self.tech, layout, "channel"), {})

    def test_the_shortest_leg_with_its_pad_at_the_bounds_space_passes_drc(self) -> None:
        if PDK != "gf180mcuD":
            self.skipTest("sky130A's decks don't grow the plate")
        (rules,) = self.tech.rules.capacitors
        for case, length, turned in (
            ("tight", 5000, 0),
            ("tight_turned", 8000, 90),
        ):
            with self.subTest(case=case):
                layout = _layout(self.pdk, "C1 C1", length, turned)
                bound = self._bound(layout)
                text, pins, vias = _graph(
                    self.tech, layout, ("b1",), (False, False), "bound"
                )
                drawn = _lowered(layout, text, pins)
                first = max(pad.y1 for pad in self.pads(self.tech, drawn, vias))
                self.assertEqual(bound.y0 - first, rules.space_nm)
                self.assertEqual(_drc(self.tech, layout, case), {})

    def test_what_the_lowering_makes_of_a_track_that_no_order_holds(self) -> None:
        # It completes an order of the track's pad below the bound itself,
        # as of any route's shape and an object that no difference proves
        # that far apart and that the proof doesn't take as one conductor
        # (docs/lowering.md, "Orders, withins and correspondences"): the
        # pad stands at the bound's space.
        (rules,) = self.tech.rules.capacitors
        layout = _layout(self.pdk, "C1 C1", 5000, 0)
        bound = self._bound(layout)
        text, pins, vias = _graph(self.tech, layout, ("b1",), (False, False), None)
        drawn = _lowered(layout, text, pins)
        first = max(pad.y1 for pad in self.pads(self.tech, drawn, vias))
        self.assertEqual(bound.y0 - first, rules.space_nm)
        self.assertEqual(_drc(self.tech, layout, "unordered"), {})

    def test_a_track_ordered_above_a_legs_down_rows_bound_is_refused(self) -> None:
        # The stub leaves the foot down, and the order puts its via above
        # the bound, which the foot ends.
        layout = _layout(self.pdk, "C1 C1", 5000, 0)
        text, pins, _ = _graph(self.tech, layout, ("b1",), (False, False), "reversed")
        with self.assertRaisesRegex(
            ConstraintError, "contradictory geometry constraints"
        ):
            _lowered(layout, text, pins)

    def test_what_the_lowering_makes_of_an_order_of_the_tracks_metal_alone(
        self,
    ) -> None:
        # The order keeps the track's metal from the bound alone, and the
        # lowering completes one of its pad on the bottom plates' metal, as
        # of a track that no order holds.
        (rules,) = self.tech.rules.capacitors
        above = self.tech.conductors[self.tech.conductors.index(rules.bottom) + 1]
        layout = _layout(self.pdk, "C1 C1", 5000, 0)
        bound = self._bound(layout)
        text, pins, vias = _graph(
            self.tech, layout, ("b1",), (False, False), "bound", layers=(above,)
        )
        drawn = _lowered(layout, text, pins)
        first = max(pad.y1 for pad in self.pads(self.tech, drawn, vias))
        self.assertEqual(bound.y0 - first, rules.space_nm)
        self.assertEqual(_drc(self.tech, layout, "layers"), {})


if __name__ == "__main__":
    PDK = sys.argv[1]
    del sys.argv[1]
    unittest.main()
