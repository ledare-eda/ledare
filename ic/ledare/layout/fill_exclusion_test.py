"""Tests fill_exclusion.py and `Layout.exclude_fill`: the PDK's fill
exclusions over every MIM capacitor's bottom plate and over the areas that
a block states, by its own fixtures, turned and mirrored too, and nothing
else."""

from __future__ import annotations

import unittest

from ic.ledare import units, units_pb2
from ic.ledare.layout import fill_exclusion
from ic.ledare.layout.cell import Cell, Shape
from ic.ledare.layout.fill_exclusion import FillExclusion
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Devices, Layout, LayoutError, layout
from ic.ledare.layout.routing.pictures import draw, expand
from ic.ledare.layout.routing.pictures.capacitor_cases import CASES
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    generator,
    ground,
    inout,
)

GF = pdk_lib.load("gf180mcuD")
NDMY, PMNDMY = (
    GF.descriptor.layout.fill_exclusion,
    GF.descriptor.layout.poly_metal_fill_exclusion,
)
WHY = "its parasitics would change"


def _parts(pdk: Pdk, *, transistor: bool = False) -> Block:
    """Capacitors C1 and C2, 6 um square, and resistors R1 and R2 of
    poly_high, 5 um long, each on nets of its own, their bodies on vss;
    and with `transistor`, an NMOS M1."""
    netlist = Netlist()
    mim = pdk.capacitor_class("mim").capacitor(w=units.um(6), l=units.um(6))
    for name in ("C1", "C2"):
        netlist.add(name, mim, a=f"{name.lower()}a", b=f"{name.lower()}b")
    poly = pdk.resistor_class("poly_high").resistor(l=units.um(5))
    for name in ("R1", "R2"):
        netlist.add(name, poly, a=f"{name.lower()}a", b=f"{name.lower()}b", body="vss")
    if transistor:
        core = pdk.device_class("core")
        netlist.add(
            "M1",
            core.nmos(w=units.um(1), l=core.min_length_nm),
            d="r1a",
            g="r1b",
            s="vss",
            b="vss",
        )
    nets = ["c1a", "c1b", "c2a", "c2b", "r1a", "r1b", "r2a", "r2b"]
    return netlist.build("parts", [*(inout(n) for n in nets), ground("vss")])


def _pinned(layout: Layout, devices: Devices, names: tuple[str, ...]) -> None:
    """Pins on every terminal of `names` in `devices`."""
    for name in names:
        for terminal in ("a", "b"):
            shape = devices.terminal(name, terminal)
            layout.pin(shape.net, shape.layer, shape.rect)


def _drawn(
    pdk: Pdk, *, block: Block | None = None, turn: tuple[int, bool] = (0, False)
) -> tuple[Layout, list[Devices]]:
    """`_parts` laid out: C1 at the origin, turned by `turn`'s rotation and
    mirrored if it says so, C2 30 um right of it, and R1 and R2 side by
    side 30 um above them, each pinned; R1 and R2's tap rail is vss's
    pin."""
    layout = Layout(block or _parts(pdk), pdk)
    rotation, mirror = turn
    c1 = layout.capacitor("C1").orient(rotation=rotation, mirror=mirror)
    c2 = layout.capacitor("C2").move(30000, 0)
    row = layout.resistors("R1", "R2").move(0, 30000)
    _pinned(layout, c1, ("C1",))
    _pinned(layout, c2, ("C2",))
    _pinned(layout, row, ("R1", "R2"))
    rail = row.terminal("R1", "body")
    layout.pin("vss", rail.layer, rail.rect)
    return layout, [c1, c2, row]


def _rects(cell: Cell, layer: str) -> list[Rect]:
    return sorted(s.rect for s in cell.shapes if s.layer == layer)


def _bottoms(cell: Cell) -> list[Rect]:
    return fill_exclusion.bottom_plates(cell.shapes, GF.descriptor.layout)


@generator(parameters=units_pb2.Length, ports=[inout("top"), inout("bottom")])
def capacitor(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """A MIM capacitor `p` wide and long."""
    part = pdk.capacitor_class("mim").capacitor(w=p, l=p)
    netlist.add("C", part, a="top", b="bottom")


@layout(schematic=capacitor)
def capacitor_layout(p: units_pb2.Length, layout: Layout) -> None:
    c = layout.capacitor("C")
    for terminal in ("a", "b"):
        shape = c.terminal("C", terminal)
        layout.pin(shape.net, shape.layer, shape.rect)


@generator(parameters=units_pb2.Length, ports=[inout("top"), inout("bottom")])
def placed(p: units_pb2.Length, pdk: Pdk, netlist: Netlist) -> None:
    """`capacitor` placed once, as X1."""
    netlist.add("X1", capacitor(p, pdk), top="top", bottom="bottom")


def _placed(rotation: int, mirror: bool) -> Layout:
    """`placed`'s X1, turned by `rotation` and mirrored if `mirror`, moved,
    its pins its parent's, and stated fill-sensitive."""
    layout = Layout(placed(units.um(6), GF), GF)
    x1 = layout.instance("X1", capacitor_layout)
    x1.orient(rotation=rotation, mirror=mirror).move(7000, 3000)
    for pin in x1.pins():
        layout.add(pin.layer, pin.rect, pin.net)
        layout.pin(pin.net, pin.layer, pin.rect)
    layout.exclude_fill("X1", why=WHY)
    return layout


class DrawnTest(unittest.TestCase):
    """The exclusions as a layout draws them on gf180mcuD."""

    def test_a_stated_area_gets_both_layers(self) -> None:
        """A stated capacitor's area, its drawing's bounding box, gets the
        diffusion fill's exclusion and the poly and metal fill's; the
        unstated one only the first, over its bottom plate."""
        layout, (c1, c2, _) = _drawn(GF)
        layout.exclude_fill("C1", why=WHY)
        cell = layout.finish()
        self.assertEqual(_rects(cell, PMNDMY), [c1.bbox])
        self.assertEqual(_rects(cell, NDMY), sorted([c1.bbox, *_bottoms(cell)]))
        self.assertTrue(c2.bbox.contains(_bottoms(cell)[1]))

    def test_unstated_areas_get_nothing(self) -> None:
        """Without a statement, only the bottom plates are covered, and
        resistors are not."""
        layout, _ = _drawn(GF)
        cell = layout.finish()
        self.assertEqual(_rects(cell, PMNDMY), [])
        self.assertEqual(_rects(cell, NDMY), sorted(_bottoms(cell)))
        self.assertEqual(len(_bottoms(cell)), 2)

    def test_stated_resistors(self) -> None:
        """Resistors that one call draws are stated together, their
        drawing's bounding box one area."""
        layout, (_, _, row) = _drawn(GF)
        layout.exclude_fill("R1", "R2", why=WHY)
        cell = layout.finish()
        self.assertEqual(_rects(cell, PMNDMY), [row.bbox])
        self.assertIn(row.bbox, _rects(cell, NDMY))

    def test_one_area_a_statement(self) -> None:
        """Members stated together are one area, their bounding box, over
        the gap between them."""
        layout, (c1, c2, _) = _drawn(GF)
        layout.exclude_fill("C1", "C2", why=WHY)
        cell = layout.finish()
        self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding([c1.bbox, c2.bbox])])

    def test_passive_rows(self) -> None:
        """A device of a passive row is stated by its row's shapes, among
        native rows routed from a picture."""
        case = CASES["over"]
        layout = Layout(case.block(GF), GF)
        native = case.place(layout)
        layout.exclude_fill("RZ", why=WHY)
        draw(layout, expand(case.routing("gf180mcuD"), native, name="over"), native)
        cell = layout.finish()
        owned = [s.rect for s, row in native.owners.items() if row == "rz"]
        self.assertEqual(_rects(cell, PMNDMY), [Rect.bounding(owned)])
        self.assertEqual(
            _rects(cell, NDMY), sorted([Rect.bounding(owned), *_bottoms(cell)])
        )

    def test_capacitor_units_bottom_plates(self) -> None:
        """Every unit's bottom plate is covered, as a capacitor's."""
        block = _parts(GF)
        layout = Layout(block, GF)
        unit = layout.capacitor_unit("C1")
        (shape,) = [s for s in unit.shapes if s.layer == NDMY]
        bottom = unit.terminal("C1", "b")
        self.assertEqual(shape.rect, bottom.rect)

    def test_turned_and_mirrored(self) -> None:
        """A capacitor turned and mirrored keeps its bottom plate covered;
        a block placed turned and mirrored, stated, gets the exclusions over
        its placed cell, and its own over its bottom plate where it lands."""
        for rotation in (0, 90, 180, 270):
            for mirror in (False, True):
                with self.subTest(rotation=rotation, mirror=mirror):
                    layout, _ = _drawn(GF, turn=(rotation, mirror))
                    cell = layout.finish()
                    self.assertEqual(_rects(cell, NDMY), sorted(_bottoms(cell)))
                    parent = _placed(rotation, mirror)
                    cell = parent.finish()
                    (x1,) = cell.instances
                    self.assertEqual(_rects(cell, NDMY), [x1.bbox])
                    self.assertEqual(_rects(cell, PMNDMY), [x1.bbox])
                    flat = [s for _, s in cell.flat()]
                    plates = fill_exclusion.bottom_plates(flat, GF.descriptor.layout)
                    (plate,) = plates
                    own = [s.rect for s in flat if s.layer == NDMY]
                    self.assertIn(plate, own)
                    self.assertTrue(x1.bbox.contains(plate))

    def test_a_marker_beyond_the_areas_fails(self) -> None:
        """Either exclusion drawn beyond the bottom plates and the stated
        areas fails `finish`."""
        for layer in (NDMY, PMNDMY):
            with self.subTest(layer=layer):
                layout, (c1, _, _) = _drawn(GF)
                layout.exclude_fill("C1", why=WHY)
                layout.add(layer, c1.bbox.moved(0, -20000))
                with self.assertRaisesRegex(LayoutError, f"{layer} at .* reaches"):
                    layout.finish()

    def test_sky130a_draws_none(self) -> None:
        """A PDK without fill exclusions draws nothing for a statement."""
        sky = pdk_lib.load("sky130A")
        layout, _ = _drawn(sky)
        layout.exclude_fill("C1", why=WHY)
        rules = sky.descriptor.layout
        self.assertEqual(
            (rules.fill_exclusion, rules.poly_metal_fill_exclusion), ("", "")
        )
        cell = layout.finish()
        self.assertEqual({s.layer for s in cell.shapes} & {NDMY, PMNDMY}, set())


class StatementTest(unittest.TestCase):
    """What `Layout.exclude_fill` refuses."""

    def test_refused(self) -> None:
        layout, _ = _drawn(GF, block=_parts(GF, transistor=True))
        for members, why, error in (
            ((), WHY, "name the devices or blocks"),
            (("C1", "C1"), WHY, "names C1 twice"),
            (("C1",), " ", "say why"),
            (("C9",), WHY, "C9 is not a resistor, capacitor or block"),
            (("M1",), WHY, "M1 is not a resistor, capacitor or block"),
        ):
            with (
                self.subTest(members=members),
                self.assertRaisesRegex(LayoutError, error),
            ):
                layout.exclude_fill(*members, why=why)
        layout.exclude_fill("C1", why=WHY)
        with self.assertRaisesRegex(LayoutError, "C1 is in exclude_fill"):
            layout.exclude_fill("C2", "C1", why=WHY)

    def test_a_drawing_is_stated_whole(self) -> None:
        """A resistor drawn with another names it too."""
        layout, _ = _drawn(GF)
        layout.exclude_fill("R1", why=WHY)
        with self.assertRaisesRegex(LayoutError, "R1 is drawn with R2"):
            layout.finish()


class UnexcludedTest(unittest.TestCase):
    """`unexcluded` on shapes alone."""

    def test_uncovered(self) -> None:
        """A bottom plate, or a stated area, that an exclusion doesn't
        cover; and one beyond them."""
        rules = GF.descriptor.layout
        top = Shape("capm", Rect(0, 0, 6000, 6000), "a")
        bottom = Shape("m4", Rect(-600, -600, 6600, 6600), "b")
        area = Rect(-1000, -1000, 7000, 7000)
        stated = [(FillExclusion(("C1",), WHY), area)]
        self.assertEqual(
            fill_exclusion.unexcluded([top, bottom], rules, ()),
            [f"{NDMY} doesn't cover the bottom plate at {bottom.rect}"],
        )
        found = fill_exclusion.unexcluded([top, bottom], rules, stated)
        self.assertEqual(len(found), 3)
        self.assertTrue(all("doesn't cover" in p for p in found))
        covering = [
            top,
            bottom,
            Shape(NDMY, area),
            Shape(PMNDMY, area),
        ]
        self.assertEqual(fill_exclusion.unexcluded(covering, rules, stated), [])
        # Pieces that together cover the area are as good.
        halves = [
            top,
            bottom,
            Shape(NDMY, Rect(-1000, -1000, 3000, 7000)),
            Shape(NDMY, Rect(3000, -1000, 7000, 7000)),
            Shape(PMNDMY, area),
        ]
        self.assertEqual(fill_exclusion.unexcluded(halves, rules, stated), [])
        beyond = [*covering, Shape(PMNDMY, Rect(6000, 6000, 8000, 8000))]
        (problem,) = fill_exclusion.unexcluded(beyond, rules, stated)
        self.assertIn("reaches beyond the areas that the block states", problem)
        # The bottom plate alone, without a statement, may carry the
        # diffusion fill's exclusion, not the other.
        self.assertEqual(
            fill_exclusion.unexcluded(
                [top, bottom, Shape(NDMY, bottom.rect)], rules, ()
            ),
            [],
        )
        (problem,) = fill_exclusion.unexcluded(
            [top, bottom, Shape(NDMY, bottom.rect), Shape(PMNDMY, bottom.rect)],
            rules,
            (),
        )
        self.assertIn(f"{PMNDMY} at", problem)

    def test_a_pdk_without_the_layers_holds_nothing(self) -> None:
        rules = Tech(pdk_lib.load("sky130A")).rules
        self.assertEqual(
            fill_exclusion.unexcluded(
                [Shape("m1", Rect(0, 0, 100, 100), "a")],
                rules,
                [(FillExclusion(("C1",), WHY), Rect(0, 0, 50, 50))],
            ),
            [],
        )


if __name__ == "__main__":
    unittest.main()
