"""Tests the checks of a cell's pins (`pinning`): against the edges where a
schematic says that a parent joins its ports, and against what the rows'
plan states, each on drawn layouts and on pins changed to break them; and
that `Layout` runs them, refusing a plan whose pins break a port's edge
before it draws."""

from __future__ import annotations

import dataclasses
import re
import unittest

from ic.ledare import units, units_pb2
from ic.ledare.layout import connectivity, pinning
from ic.ledare.layout.cell import Pin
from ic.ledare.layout.geometry import Rect
from ic.ledare.layout.layout import Layout, LayoutError, beside, tap
from ic.ledare.layout.rows import drawing, testing
from ic.ledare.layout.rows.plan import Plan, stack
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.schematic import (
    Edge,
    Netlist,
    PortSpec,
    generator,
    ground,
    inp,
    out,
    supply,
)

_PDKS = ("gf180mcuD", "sky130A")
_INVERTER = (tap("vdd"), "MP", "MN", tap("vss"))


def _ports(a: Edge | None = None, y: Edge | None = None) -> list[PortSpec]:
    return [inp("a", edge=a), out("y", edge=y), supply("vdd"), ground("vss")]


def _inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    w, l = units.length_nm(p), core.min_length_nm
    netlist.add("MP", core.pmos(w=2 * w, l=l), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=w, l=l), d="y", g="a", s="vss", b="vss")


@generator(parameters=units_pb2.Length, ports=_ports(a="bottom", y="top"))
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """An inverter whose parent joins its input at its bottom edge and its
    output at its top."""
    _inverter(p, pdk, netlist)


@generator(parameters=units_pb2.Length, ports=_ports())
def anywhere(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, whose parent joins its ports anywhere."""
    _inverter(p, pdk, netlist)


@generator(parameters=units_pb2.Length, ports=_ports(a="left", y="right"))
def sideways(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """The inverter, whose parent joins its input at its left edge and its
    output at its right, which the rows' columns don't reach."""
    _inverter(p, pdk, netlist)


@generator(
    parameters=units_pb2.Length,
    ports=[
        inp("a0", edge="left"),
        out("y0"),
        inp("a1"),
        out("y1"),
        supply("vdd"),
        ground("vss"),
    ],
)
def two(p: units_pb2.Length, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """Two inverters, the first's input joined at the cell's left edge."""
    core = pdk.device_class("core")
    w, l = units.length_nm(p), core.min_length_nm
    for i in (0, 1):
        a, y = f"a{i}", f"y{i}"
        netlist.add(f"MP{i}", core.pmos(w=2 * w, l=l), d=y, g=a, s="vdd", b="vdd")
        netlist.add(f"MN{i}", core.nmos(w=w, l=l), d=y, g=a, s="vss", b="vss")


def _layout(pdk: pdk_lib.Pdk, edges: bool = True) -> Layout:
    block = (inverter if edges else anywhere)(units.um(1), pdk)
    return Layout(block, pdk)


def _um(nm: int) -> str:
    return f"{nm / 1000:g}"


def _moved(pin: Pin, y0: int, y1: int) -> Pin:
    """`pin` from `y0` to `y1`."""
    return dataclasses.replace(pin, rect=Rect(pin.rect.x0, y0, pin.rect.x1, y1))


def _where(pin: Pin) -> str:
    """How `unplanned` names `pin`."""
    r = pin.rect
    return f"{pin.net}'s pin at x = {_um(r.cx)} um, from y = {_um(r.y0)} to {_um(r.y1)} um,"


class EdgesTest(unittest.TestCase):
    """Each port reaches the edge where its schematic says that a parent
    joins it."""

    def test_the_schematic_declares_edges_on_ports(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        self.assertEqual(inverter(units.um(1), pdk).edges, {"a": "bottom", "y": "top"})
        self.assertEqual(anywhere(units.um(1), pdk).edges, {})
        # Only ports that declare an edge change the circuit, and its name.
        self.assertNotEqual(
            inverter(units.um(1), pdk).name, anywhere(units.um(1), pdk).name
        )

    def test_pins_over_the_cells_height_reach_both_edges(self) -> None:
        for name in _PDKS:
            with self.subTest(name):
                layout = _layout(pdk_lib.load(name))
                layout.rows(stack("core", rows=(*_INVERTER,)))
                cell = layout.finish()
                self.assertEqual(
                    pinning.unreached(cell.pins, cell.bbox, {"a": "top", "y": "top"}),
                    [],
                )

    def test_a_pin_short_of_its_edge(self) -> None:
        box = Rect(0, 0, 10_000, 20_000)
        pins = [
            Pin("a", "m3", Rect(0, 2000, 300, 20_000)),
            Pin("y", "m3", Rect(1000, 0, 1300, 15_000)),
            Pin("y", "m3", Rect(2000, 5000, 2300, 18_500)),
        ]
        edges: dict[str, Edge] = {"a": "bottom", "y": "top", "z": "top"}
        self.assertEqual(
            pinning.unreached(pins, box, edges),
            [
                "port a's pins don't reach the cell's bottom edge, at y = 0 um, "
                "where the schematic says that a parent joins it: they reach "
                "y = 2 um at least",
                "port y's pins don't reach the cell's top edge, at y = 20 um, where "
                "the schematic says that a parent joins it: they reach y = 18.5 um "
                "at most",
            ],
        )

    def test_a_pin_short_of_its_left_or_right_edge(self) -> None:
        box = Rect(0, 0, 10_000, 20_000)
        pins = [
            Pin("a", "m2", Rect(500, 1000, 10_000, 1300)),
            Pin("y", "m2", Rect(0, 3000, 9_000, 3300)),
            Pin("y", "m2", Rect(2000, 5000, 8_500, 5300)),
        ]
        self.assertEqual(
            pinning.unreached(pins, box, {"a": "left", "y": "right"}),
            [
                "port a's pins don't reach the cell's left edge, at x = 0 um, "
                "where the schematic says that a parent joins it: they reach "
                "x = 0.5 um at least",
                "port y's pins don't reach the cell's right edge, at x = 10 um, "
                "where the schematic says that a parent joins it: they reach "
                "x = 9 um at most",
            ],
        )
        self.assertEqual(pinning.unreached(pins, box, {"a": "right", "y": "left"}), [])

    def test_finish_checks_the_edges_whoever_drew_the_pins(self) -> None:
        """Rows' pins reach the rows' edges; metal drawn above them makes
        the cell taller than y's pin reaches."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        drawn = layout.rows(stack("core", rows=(*_INVERTER,)))
        box = drawn.bbox
        layout.add("m1", Rect(box.x0, box.y1 + 1000, box.x0 + 1000, box.y1 + 2000))
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(
                f"port y's pins don't reach the cell's top edge, at y = "
                f"{(box.y1 + 2000) / 1000:g} um, where the schematic says that a "
                f"parent joins it: they reach y = {box.y1 / 1000:g} um at most"
            ),
        ):
            layout.finish()


class PlannedTest(unittest.TestCase):
    """The rows' pins are what their plan states."""

    def test_pins_reaching_an_edge_from_their_columns(self) -> None:
        """a's pin reaches the bottom from the gates' channel, and y's the
        top from the NMOS drain's channel, below the gates; vdd's and
        vss's span the cell."""
        for name in _PDKS:
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                layout = _layout(pdk)
                plan = layout.plan(stack("core", rows=(*_INVERTER,))).placement
                plan = plan.port("a", reach="bottom").port("y", reach="top")
                drawn = layout.rows(plan)
                cell = layout.finish()
                box = drawn.bbox
                spans = {
                    pin.net: (pin.rect.y0 == box.y0, pin.rect.y1 == box.y1)
                    for pin in cell.pins
                }
                self.assertEqual(
                    spans,
                    {
                        "a": (True, False),
                        "y": (False, True),
                        "vdd": (True, True),
                        "vss": (True, True),
                    },
                )
                tech = Tech(pdk)
                self.assertEqual(
                    pinning.unplanned(tech, cell.pins, cell.shapes, box, plan), []
                )
                # Drawn over the cell's height instead, the pins are no
                # longer what the plan states.
                full = [
                    dataclasses.replace(
                        pin, rect=Rect(pin.rect.x0, box.y0, pin.rect.x1, box.y1)
                    )
                    for pin in cell.pins
                ]
                (a,) = [p.rect for p in cell.pins if p.net == "a"]
                (y,) = [p.rect for p in cell.pins if p.net == "y"]
                self.assertEqual(
                    pinning.unplanned(tech, full, cell.shapes, box, plan),
                    [
                        f"a's pin at x = {a.cx / 1000:g} um, from y = "
                        f"{box.y0 / 1000:g} to {box.y1 / 1000:g} um, runs "
                        f"{(box.y1 - a.y1) / 1000:g} um past where its column ends, "
                        f"at y = {a.y1 / 1000:g} um, by its highest via2 cut, as "
                        'Port("a", reach="bottom") says',
                        f"y's pin at x = {y.cx / 1000:g} um, from y = "
                        f"{box.y0 / 1000:g} to {box.y1 / 1000:g} um, runs "
                        f"{(y.y0 - box.y0) / 1000:g} um past where its column ends, "
                        f"at y = {y.y0 / 1000:g} um, by its lowest via2 cut, as "
                        'Port("y", reach="top") says',
                    ],
                )

    def test_pins_short_of_what_the_plan_states(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        drawn = layout.rows(stack("core", rows=(*_INVERTER,)))
        box = drawn.bbox
        y0 = box.y0 + 1000
        short = [
            dataclasses.replace(pin, rect=Rect(pin.rect.x0, y0, pin.rect.x1, box.y1))
            for pin in drawn.pins
            if pin.net == "vdd"
        ]
        self.assertEqual(
            pinning.unplanned(
                Tech(pdk), short, drawn.shapes, box, drawn.plan.placement
            ),
            [
                f"vdd's pin at x = {pin.rect.cx / 1000:g} um, from y = "
                f"{y0 / 1000:g} to {box.y1 / 1000:g} um, doesn't span the rows' "
                "height, from y = "
                f"{box.y0 / 1000:g} to {box.y1 / 1000:g} um, as "
                'Port("vdd", reach="full") says'
                for pin in short
            ],
        )

    def test_pins_that_dont_reach_their_edge_or_their_columns_end(self) -> None:
        """The inverter's a reaching the bottom and y the top, their pins
        changed: short of their edges; short of where their columns end at
        their last cuts; and without the cuts under them."""
        pdk = pdk_lib.load("sky130A")
        tech = Tech(pdk)
        layout = _layout(pdk)
        plan = layout.plan(stack("core", rows=(*_INVERTER,))).placement
        plan = plan.port("a", reach="bottom").port("y", reach="top")
        drawn = layout.rows(plan)
        box = drawn.bbox
        (a,) = [p for p in drawn.pins if p.net == "a"]
        (y,) = [p for p in drawn.pins if p.net == "y"]
        says_a = 'as Port("a", reach="bottom") says'
        says_y = 'as Port("y", reach="top") says'
        short = [
            _moved(a, a.rect.y0 + 500, a.rect.y1),
            _moved(y, y.rect.y0, y.rect.y1 - 500),
        ]
        self.assertEqual(
            pinning.unplanned(tech, short, drawn.shapes, box, plan),
            [
                f"{_where(short[0])} doesn't reach the rows' bottom edge, at y = "
                f"{_um(box.y0)} um, {says_a}",
                f"{_where(short[1])} doesn't reach the rows' top edge, at y = "
                f"{_um(box.y1)} um, {says_y}",
            ],
        )
        stopping = [
            _moved(a, a.rect.y0, a.rect.y1 - 5),
            _moved(y, y.rect.y0 + 500, y.rect.y1),
        ]
        self.assertEqual(
            pinning.unplanned(tech, stopping, drawn.shapes, box, plan),
            [
                f"{_where(stopping[0])} stops 0.005 um short of where its column "
                f"ends, at y = {_um(a.rect.y1)} um, by its highest via2 cut, "
                f"{says_a}",
                f"{_where(stopping[1])} stops 0.5 um short of where its column "
                f"ends, at y = {_um(y.rect.y0)} um, by its lowest via2 cut, {says_y}",
            ],
        )
        uncut = [s for s in drawn.shapes if s.layer != "via2"]
        self.assertEqual(
            pinning.unplanned(tech, [a, y], uncut, box, plan),
            [
                f"{_where(a)} joins nothing below it, with no via2 cut, {says_a}",
                f"{_where(y)} joins nothing below it, with no via2 cut, {says_y}",
            ],
        )

    def test_a_twin_ports_pin_reaches_its_twins_cuts(self) -> None:
        """u, on M2's gate and M0's, and w, on M1's, would be mirror images
        but for M0, which is its own image, so they are twins. Turned so,
        u's column and w's reach each other's vias, and u's pin, reaching
        the top, starts at w's lowest cut, on the mirrored column, below
        its own. Starting higher, it stops short of that cut; without w's
        cuts, it runs past its own."""
        tech = testing.tech("sky130A")
        devices = testing.nmos(
            tech.pdk,
            ("M0", "q", "u", "s", 2),
            ("M1", "vss", "w", "t", 1),
            ("M2", "vss", "u", "t", 1),
        )
        picture = testing.Picture(tech, "M0 | M0\nM1 | M2\ntap vss", devices, ["u"])
        plan = picture.plan(
            (False, True), twins={"u": "w", "w": "u"}, reaches={"u": "top"}
        )
        drawn = drawing.draw(tech, Plan(placement=plan), devices, ["u"], {"u": "top"})
        box = drawn.bbox
        self.assertEqual(
            pinning.unplanned(tech, drawn.pins, drawn.shapes, box, plan), []
        )
        (u,) = drawn.pins
        says = 'as Port("u", reach="top") says'
        higher = _moved(u, u.rect.y0 + 300, u.rect.y1)
        self.assertEqual(
            pinning.unplanned(tech, [higher], drawn.shapes, box, plan),
            [
                f"{_where(higher)} stops 0.3 um short of where its column ends, at "
                f"y = {_um(u.rect.y0)} um, by its lowest via2 cut, {says}"
            ],
        )
        own = [s for s in drawn.shapes if (s.layer, s.net) != ("via2", "w")]
        (problem,) = pinning.unplanned(tech, drawn.pins, own, box, plan)
        self.assertRegex(
            problem,
            re.escape(f"{_where(u)} runs ")
            + r"[\d.]+ um past where its column ends, at y = [\d.]+ um, by its "
            + re.escape(f"lowest via2 cut, {says}"),
        )

    def test_a_crossing_ports_pins_on_the_sides_it_pins(self) -> None:
        """A latch's outputs: with pins="one", q's on its left and qb's on
        its right; under "both", on both sides of each. Each plan's pins
        given to the other are on the wrong sides."""
        pdk = pdk_lib.load("sky130A")
        tech = Tech(pdk)
        core = pdk.device_class("core")
        n = core.nmos(w=1000, l=core.min_length_nm)
        p = core.pmos(w=2000, l=core.min_length_nm)
        netlist = Netlist()
        netlist.add("M1", n, d="q", g="qb", s="vss", b="vss")
        netlist.add("M2", n, d="qb", g="q", s="vss", b="vss")
        netlist.add("M3", p, d="q", g="qb", s="vdd", b="vdd")
        netlist.add("M4", p, d="qb", g="q", s="vdd", b="vdd")
        netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())
        netlist.add_intents(Symmetric(("M3", "M4")), ParasiticSymmetry())
        block = netlist.build(
            "latch", [out("q"), out("qb"), supply("vdd"), ground("vss")]
        )
        rows = (tap("vdd"), "M3 | M4", "M1 | M2", tap("vss"))
        drawn = {}
        for pins in ("one", "both"):
            layout = Layout(block, pdk)
            plan = layout.plan(stack("core", rows=(*rows,))).placement.crossing(
                "q", pins=pins
            )
            layout.rows(plan)
            cell = layout.finish()
            drawn[pins] = (plan, cell)
            self.assertEqual(
                pinning.unplanned(tech, cell.pins, cell.shapes, cell.bbox, plan), []
            )
        one, both = drawn["one"], drawn["both"]
        crossing = both[0].crossings[0]
        self.assertEqual(
            pinning.unplanned(tech, one[1].pins, one[1].shapes, one[1].bbox, both[0]),
            [
                f"q's pins are at x = {x / 1000:g} um, but {crossing!r} pins both of "
                "its columns"
                for x in [p.rect.cx for p in one[1].pins if p.net == "q"]
            ]
            + [
                f"qb's pins are at x = {x / 1000:g} um, but {crossing!r} pins both "
                "of its columns"
                for x in [p.rect.cx for p in one[1].pins if p.net == "qb"]
            ],
        )
        q = ", ".join(
            f"{p.rect.cx / 1000:g}"
            for p in sorted(both[1].pins, key=lambda p: p.rect.cx)
            if p.net == "q"
        )
        self.assertIn(
            f"q's pins are at x = {q} um, but {one[0].crossings[0]!r} pins its left "
            "column only",
            pinning.unplanned(tech, both[1].pins, both[1].shapes, both[1].bbox, one[0]),
        )


class LayoutTest(unittest.TestCase):
    """`Layout` gives the rows the schematic's edges, which a plan's pins
    must keep."""

    def test_a_plan_whose_pin_breaks_its_ports_edge_is_refused(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        for edges, port, reach, wrong in (
            (
                False,
                "y",
                "top",
                "y's pins reach only the cell's top edge, but the schematic "
                "declares no edge for y",
            ),
            (
                True,
                "y",
                "bottom",
                "y's pins reach only the cell's bottom edge, but the schematic "
                "says that a parent joins y at the top edge",
            ),
        ):
            with self.subTest(edges=edges, port=port, reach=reach):
                layout = _layout(pdk, edges)
                plan = layout.plan(stack("core", rows=(*_INVERTER,))).placement.port(
                    port, reach=reach
                )
                with self.assertRaisesRegex(LayoutError, re.escape(wrong)):
                    layout.rows(plan)
                self.assertEqual(layout.cell.shapes, [])

    def test_finish_checks_the_rows_pins_against_their_plan(self) -> None:
        """A via stack that a block adds under y's pin, below where the
        rows' column ended, which the pin, reaching the top, no longer
        meets. The stack's "m2" and "m3" join y's track and column, so the
        cell connects: only the check of the pins against the plan fails
        it."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        plan = layout.plan(stack("core", rows=(*_INVERTER,))).placement.port(
            "y", reach="top"
        )
        drawn = layout.rows(plan)
        (pin,) = [p for p in drawn.pins if p.net == "y"]
        cut = min(
            (
                s.rect
                for s in drawn.shapes
                if s.layer == "via2"
                and s.net == "y"
                and pin.rect.x0 <= s.rect.x0
                and s.rect.x1 <= pin.rect.x1
            ),
            key=lambda r: r.y0,
        )
        layout.via("y", cut.cx, cut.cy - 500, "m2", "m3", landed=("m2", "m3"))
        for metal in ("m2", "m3"):
            layout.wire("y", metal, (cut.cx, cut.cy - 500), (cut.cx, cut.cy))
        self.assertEqual(connectivity.check(layout.cell.shapes, layout.tech), [])
        with self.assertRaisesRegex(
            LayoutError,
            re.escape(f"{_where(pin)} stops 0.5 um short of where its column ends")
            + r", at y = -?[\d.]+ um, by its "
            + re.escape('lowest via2 cut, as Port("y", reach="top") says'),
        ):
            layout.finish()

    def test_the_rows_refuse_a_port_joined_at_the_left_or_right(self) -> None:
        """Their pins are columns. Completing the rows, drawing them and
        drawing a plan completed for another schematic refuse it alike, as
        a composition of stacks does."""
        pdk = pdk_lib.load("gf180mcuD")

        def refusal(net: str) -> str:
            return re.escape(
                f"the schematic says that a parent joins {net} at the cell's left "
                "edge, but the rows engine reaches the top and bottom edges only: "
                f'its pins are columns; declare edge="top", "bottom" or none on '
                f"{net}, or route the block with a picture or authored routing"
            )

        refused = refusal("a")
        core = stack("core", rows=(*_INVERTER,))
        completed = _layout(pdk, edges=False).plan(core)
        for draw in (
            lambda layout: layout.plan(core),
            lambda layout: layout.rows(core),
            lambda layout: layout.rows(*_INVERTER),
            lambda layout: layout.rows(completed),
        ):
            layout = Layout(sideways(units.um(1), pdk), pdk)
            with self.assertRaisesRegex(LayoutError, refused):
                draw(layout)
            self.assertEqual(layout.cell.shapes, [])
        composed = beside(
            "two",
            stack("s0", rows=(tap("vdd"), "MP0", "MN0", tap("vss"))),
            stack("s1", rows=(tap("vdd"), "MP1", "MN1", tap("vss"))),
        )
        for method in ("plan", "rows"):
            layout = Layout(two(units.um(1), pdk), pdk)
            with self.assertRaisesRegex(LayoutError, refusal("a0")):
                getattr(layout, method)(composed)

    def test_the_generators_plan_keeps_any_edge(self) -> None:
        """Its pins span the cell, which reaches both edges."""
        pdk = pdk_lib.load("gf180mcuD")
        layout = _layout(pdk)
        layout.rows(stack("core", rows=(*_INVERTER,)))
        layout.finish()


if __name__ == "__main__":
    unittest.main()
