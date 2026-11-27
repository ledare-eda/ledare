"""Tests poly.py: the current in a cell's poly, meshed as metal is, on cells
of its own on gf180mcuD: a resistor's through its heads and the drop along
them, a gate's at a DC state, none and some, an activity's left out, a run
of poly that joins two pieces of a net's metal, which carries what one of
them leads out through the other, and poly beside metal, which shares a
net's current by their resistances, as computed by hand."""

from __future__ import annotations

import dataclasses
import unittest
from typing import Any

import numpy as np

from ledare import units
from ledare.layout.cell import Cell
from ledare.layout.devices import passives
from ledare.layout.geometry import Rect
from ledare.layout.tech import Resistances, Tech, TechError
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.schematic import Block, Netlist, generator, inout
from ledare.signoff.electromigration import _poly
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.entering import Entering, Waveforms
from ledare.signoff.electromigration.inlets import inlets_of
from ledare.signoff.electromigration.poly import measure_poly, measure_poly_entering
from ledare.signoff.electromigration.shapes import ElectromigrationError, Flat
from ledare.signoff.electromigration.testing import (
    GF180,
    MA,
    TECH,
    TT,
    diffusion,
    drawn_inverter,
    split,
    through_inverter,
)

# Poly's resistance per square, gf180mcuD's, as its sign-off file gives it
# (Magic's tech file).
POLY: dict[Resistances, float] = {"typical": 7.3, "high": 15.0, "low": 1.0}

# A DC state at the typical condition.
AT = At("midway", TT)


@generator(parameters=NoParameters, ports=[inout("a"), inout("b")])
def resistor(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    """A poly resistor of two strips 5 um long between a and b, its body on
    b."""
    poly = pdk.resistor_class("poly_high")
    netlist.add(
        "R1", poly.resistor(l=units.um(5), multiplier=2), a="a", b="b", body="b"
    )


def _resistor() -> tuple[Cell, Block]:
    """The resistor, drawn as the passives draw it, a pin over each end's
    pad."""
    block = resistor(NoParameters(), GF180)
    (device,) = block.module.netlist.devices
    drawing = passives.resistors(TECH, [("R1", device.pdk_resistor)], ())
    cell = Cell(block.name)
    for shape in drawing.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    for terminal in drawing.terminals:
        if terminal.name in ("a", "b"):
            cell.pin(terminal.shape.net, "m1", terminal.shape.rect)
    cell.freeze()
    return cell, block


def _jumper(cell: Cell, x0: int, x1: int, width: int) -> None:
    """A run of poly of net a from `x0` to `x1`, `width` wide, at y 0, with
    a contact and an m1 pad over each end."""
    cell.add("poly", Rect(x0, 0, x1, width), "a")
    for x in (x0, x1 - 400):
        pad = Rect(x, 0, x + 400, max(width, 400))
        cell.add("poly", pad, "a")
        cell.add("contact", Rect.centered(pad.cx, pad.cy, 220, 220), "a")
        cell.add("m1", pad, "a")


def _beside() -> tuple[Cell, dict[At, Entering]]:
    """Poly beside an m1 wire of net a, each 0.4 um wide, joined at both
    ends by one contact, 9.6 um apart, and 1 mA into the wire's diffusion
    at its left end, out of its pin at its right."""
    cell = Cell("beside")
    _jumper(cell, 0, 10000, 400)
    region = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
    cell.add("m1", Rect(-2000, 0, -1000, 1000), "a")
    cell.add("m1", Rect(-2000, 0, 12000, 400), "a")
    cell.pin("a", "m1", Rect(11000, 0, 12000, 400))
    cell.freeze()
    return cell, {AT: Entering({region: MA}, {region: MA})}


class PolyTest(unittest.TestCase):
    """The current in a cell's poly, meshed."""

    def test_tied_states_name_a_run_and_its_judged_figures_hold_it(self) -> None:
        """Two states 4e-7 apart, tied: the run names the first, and gives
        the later's larger current per um and drop as judged, which its
        verdicts read; a run straddling the floor is reported as before."""
        cell = Cell("jumper")
        _jumper(cell, 0, 10000, 180)
        near = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
        far = diffusion(cell, "a", Rect(11000, 0, 12000, 1000))
        cell.add("m1", Rect(-2000, 0, 400, 1000), "a")
        cell.add("m1", Rect(9600, 0, 12000, 1000), "a")
        cell.pin("a", "m1", Rect(11000, 0, 12000, 1000))
        cell.freeze()
        for amperes in (MA, 1e-12):
            states = {
                At(name, TT): Entering(
                    {near: amperes * scale, far: 3e-12},
                    {near: amperes * scale, far: 3e-12},
                )
                for name, scale in (("before", 1 - 2e-7), ("after", 1 + 2e-7))
            }
            runs, problems = measure_poly_entering(cell, TECH, states, POLY)
            self.assertEqual(problems, [])
            (run,) = [r for r in runs if r.narrowest_um < 0.2]
            self.assertEqual(run.at.state, "before")
            judged_ma, judged_drop = run.judged
            self.assertGreater(judged_ma, run.ma_per_um)
            if amperes == MA:
                assert run.drop_at is not None
                self.assertEqual(run.drop_at.state, "before")
                self.assertGreater(judged_drop, run.drop_mv)

    def test_a_resistors_current_runs_through_its_heads(self) -> None:
        """Each strip's half of the resistor's 1 mA runs from where its
        body meets each head of poly to the head's contacts, across the
        head's 1 um: 0.5 mA per um, at the edge; and some of it sideways,
        to the contacts from the head's sides beyond them, across the
        head's 0.61 um length, a run of its own."""
        cell, block = _resistor()
        flat = Flat.of(cell, block.package)
        currents = {"R1": {"a": MA, "b": -MA, "body": 0.0}}
        runs, problems = measure_poly(flat, block.package, TECH, {AT: currents}, POLY)
        self.assertEqual(problems, [])
        along = [r for r in runs if r.width_um == 1.0]
        self.assertEqual(sorted(r.net for r in along), ["a", "a", "b", "b"])
        for run in along:
            self.assertAlmostEqual(run.ma_per_um, 0.5, places=6)
            self.assertAlmostEqual(run.narrowest_um, 1.0)
            self.assertEqual(run.at, AT)
        sideways = [r for r in runs if r.width_um != 1.0]
        self.assertEqual(sorted(r.net for r in sideways), ["a", "a", "b", "b"])
        for run in sideways:
            self.assertAlmostEqual(run.width_um, 0.61)
            self.assertLess(run.ma, 0.25)
        # Along a head, 0.5 mA over the 0.32 um to its contacts, at 15
        # ohms a square, the high: 2.4 mV by hand, which the mesh's cells'
        # centres put a little lower; sideways, across the head's width,
        # far less.
        for run in along:
            self.assertEqual(run.drop_resistances, "high")
            self.assertAlmostEqual(run.drop_mv, 2.4, delta=0.5)
        for run in sideways:
            self.assertLess(run.drop_mv, 0.5 * min(r.drop_mv for r in along))

    def test_a_gate_carries_nothing_at_a_dc_state(self) -> None:
        """At a DC state, the inverter's gate draws nothing, so its poly
        carries nothing; its drains' and sources' currents enter diffusion,
        which no poly carries."""
        cell, package = drawn_inverter()
        runs, problems = measure_poly(
            Flat.of(cell, package), package, TECH, {AT: through_inverter(MA)}, POLY
        )
        self.assertEqual((runs, problems), ([], []))

    def test_a_gates_dc_current_runs_through_its_finger(self) -> None:
        """A DC current into the inverter's NMOS's gate, 1 uA, enters the
        poly over its channel and runs along its finger, 0.28 um wide, its
        least length, to the gate's contact, all of it at the finger's end:
        a run that carries it whole."""
        cell, package = drawn_inverter()
        currents = through_inverter(MA)
        currents["MN"]["g"] = 1e-6
        runs, problems = measure_poly(
            Flat.of(cell, package), package, TECH, {AT: currents}, POLY
        )
        self.assertEqual(problems, [])
        self.assertEqual({r.net for r in runs}, {"a"})
        finger = [r for r in runs if np.isclose(r.narrowest_um, 0.28)]
        self.assertTrue(finger)
        self.assertAlmostEqual(max(r.ma for r in finger), 1e-3, delta=1e-9)

    def test_an_activity_is_left_out(self) -> None:
        """What an activity puts through poly isn't measured, however much:
        the resistor's runs are the DC state's alone, as without it."""
        cell, block = _resistor()
        flat = Flat.of(cell, block.package)
        currents = {"R1": {"a": MA, "b": -MA, "body": 0.0}}
        times = np.array([0.0, 1e-9, 2e-9])
        cycling = Waveforms(
            times, {"R1": {"a": 10 * MA * np.ones(3), "b": -10 * MA * np.ones(3)}}
        )
        alone, _ = measure_poly(flat, block.package, TECH, {AT: currents}, POLY)
        both, _ = measure_poly(
            flat,
            block.package,
            TECH,
            {AT: currents, At("cycling", TT): cycling},
            POLY,
        )
        self.assertEqual(both, alone)
        only, _ = measure_poly(
            flat, block.package, TECH, {At("cycling", TT): cycling}, POLY
        )
        self.assertEqual(only, [])

    def test_a_gates_current_enters_over_its_channel(self) -> None:
        """Where poly is meshed, a gate's current enters a face of poly over
        each finger's channel, rather than the poly's region."""
        cell, package = drawn_inverter()
        flat = Flat.of(cell, package)
        found = inlets_of(flat, package, TECH, poly=True)
        gates = [k for name, terminal, k, _, _ in found.inlets if terminal == "g"]
        self.assertEqual(sorted(gates), sorted(face.key for face in found.faces))
        for face in found.faces:
            self.assertEqual(face.layer, "poly")
            self.assertGreaterEqual(face.key, 2 * len(cell.shapes))
        plain = inlets_of(flat, package, TECH)
        self.assertEqual(plain.faces, ())

    def test_poly_that_joins_two_pieces_of_metal(self) -> None:
        """A run of poly 0.18 um wide, gf180mcuD's least, the one link from
        a piece of net a's metal without a pin, where 1 mA enters at a
        diffusion contact, to one with a pin, carries it all, 5.6 mA per
        um; without the poly meshed, the piece has no way out, as the network
        crate's measuring holds of its metal alone (measuring_tests.rs's
        `metal_that_poly_alone_joins_has_no_way_out`)."""
        cell = Cell("jumper")
        _jumper(cell, 0, 10000, 180)
        region = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
        cell.add("m1", Rect(-2000, 0, 400, 1000), "a")
        cell.add("m1", Rect(9600, 0, 12000, 1000), "a")
        cell.pin("a", "m1", Rect(11000, 0, 12000, 1000))
        cell.freeze()
        state = {AT: Entering({region: MA}, {region: MA})}
        runs, problems = measure_poly_entering(cell, TECH, state, POLY)
        self.assertEqual(problems, [])
        narrow = [r for r in runs if r.narrowest_um < 0.2]
        self.assertTrue(narrow)
        for run in narrow:
            self.assertAlmostEqual(run.narrowest_um, 0.18)
            self.assertAlmostEqual(run.ma, 1.0, places=6)
            self.assertAlmostEqual(run.ma_per_um, 1.0 / 0.18, places=4)
            # 1 mA over 53 squares at 15 ohms: about 0.8 V.
            self.assertEqual(run.drop_resistances, "high")
            self.assertGreater(run.drop_mv, 500)

    def test_what_the_floor_leaves_out_of_a_piece_without_a_pin(self) -> None:
        """What the floor left out is tolerated on a piece of metal and poly
        that no pin leads out of by the piece's share of each region: the
        left piece of `split`, with a run of poly from its m1 to a pad of
        its own, takes half of the diffusion's 2.2 pA and 2.6 pA, 1.1 pA and
        1.3 pA, beside half of the 0.8 pA and 0.4 pA left out of it, 0.4 pA
        and 0.2 pA, so that 1.1 pA could be 0.7 pA with every current and
        balances, and 1.3 pA couldn't be under 1.1 pA and fails."""
        cell = Cell("pinless")
        region = split(cell)
        _jumper(cell, 0, 10000, 180)
        cell.freeze()
        states = {
            At(name, TT): Entering({region: a}, {region: a}, None, {region: q})
            for name, a, q in (("early", 2.2e-12, 8e-13), ("late", 2.6e-12, 4e-13))
        }
        _, problems = measure_poly_entering(cell, TECH, states, POLY)
        self.assertEqual(
            problems,
            [
                f"late at {TT}: 1.3e-06 uA enters a piece of a's metal and poly "
                "that no pin leads out of"
            ],
        )

    def test_poly_beside_metal_shares_its_current(self) -> None:
        """Poly beside an m1 wire of the same net, each 0.4 um wide, joined
        at both ends by one contact, 9.6 um apart, carries a share of the
        wire's 1 mA by their resistances, the most at the low ones, where
        poly's falls the furthest: 24 squares of m1 at 0.076 ohms against
        24 of poly at 1.0 and two contacts at 8.0, 1.824 / 41.824 of it,
        0.0436 mA, by hand. Its drop is the wire's less the contacts', the
        most at the high resistances: 2.496 ohms of m1 carry nearly the
        whole 1 mA, 2.496 mV, of which the poly's 360 ohms against its
        contacts' 30 take 2.30 mV."""
        cell, state = _beside()
        runs, problems = measure_poly_entering(cell, TECH, state, POLY)
        self.assertEqual(problems, [])
        worst = max(runs, key=lambda r: r.ma)
        self.assertEqual(worst.resistances, "low")
        # The lumped figure leaves out how the current crowds into each
        # contact's edge and spreads along the wire past it, which the mesh
        # holds: it gives 0.0405 mA, 7 % below.
        share = 1.824 / (1.824 + 24 + 2 * 8.0)
        self.assertAlmostEqual(worst.ma, share, delta=0.1 * share)
        dropped = max(runs, key=lambda r: r.drop_mv)
        self.assertEqual(dropped.drop_resistances, "high")
        self.assertAlmostEqual(dropped.drop_mv, 2.30, delta=0.15 * 2.30)


class BindingTest(unittest.TestCase):
    """What the crate's binding reads: every argument whole, of exact kinds,
    before it runs any code of theirs; a region's key that names no region
    passed over, as poly.py read each region's alone; and each state named
    by the caller's own strings."""

    def _jumper(self) -> tuple[Cell, int]:
        cell = Cell("jumper")
        _jumper(cell, 0, 4000, 180)
        region = diffusion(cell, "a", Rect(-2000, 0, -1000, 1000))
        cell.add("m1", Rect(-2000, 0, 400, 1000), "a")
        cell.pin("a", "m1", Rect(3600, 0, 4000, 400))
        cell.freeze()
        return cell, region

    def test_the_rules_are_those_that_tech_read(self) -> None:
        """A change to the descriptor after its `Tech` was made reaches no
        run: the binding reads the descriptor's bytes that `Tech` read
        (`Tech.descriptor_bytes`), though every limit is halved, its
        column's label made 135 °C, and every resistance, which splits
        the wire's current with the poly beside it, doubled after
        (measure_test.py's `RulesTest`, whose measuring went with
        measure.py; !1382's review)."""
        descriptor = pdk_pb2.Pdk()
        descriptor.CopyFrom(GF180.descriptor)
        tech = Tech(dataclasses.replace(GF180, descriptor=descriptor))
        cell, state = _beside()
        before = measure_poly_entering(cell, tech, state, POLY)
        self.assertNotEqual(before[0], [])
        rules = descriptor.signoff.electromigration.limits
        tech.limit_column(125).temperature.value = 135
        for column in rules.columns:
            for limit in column.limits:
                limit.unidirectional.value /= 2
        for resistance in rules.resistances:
            for corner in (resistance.typical, resistance.high, resistance.low):
                corner.value *= 2
        self.assertEqual(measure_poly_entering(cell, tech, state, POLY), before)

    def test_no_code_of_an_argument_runs_before_it_is_refused(self) -> None:
        """A sheet that converts itself to a float is refused for its kind,
        its conversion never run, beside a face of a shape that the cell
        doesn't have."""
        ran: list[str] = []

        class Sheet:
            def __float__(self) -> float:
                ran.append("sheet")
                return 1.0

        with self.assertRaises((TypeError, ValueError)):
            _poly.measure(
                [],
                [],
                [(0, 0, "poly", (0, 0, 1, 1))],
                ([], [], [], []),
                [],
                TECH.descriptor_bytes,
                [],
                (Sheet(), 1.0, 1.0),
                1.0,
                3.0,
                ElectromigrationError,
                TechError,
            )
        self.assertEqual(ran, [])

    def test_a_key_that_names_no_region_is_passed_over(self) -> None:
        """A key past 64 bits, which no region has, changes nothing."""
        cell, region = self._jumper()
        alone = {AT: Entering({region: MA}, {region: MA})}
        found = {AT: Entering({region: MA, 2**70: MA}, {region: MA})}
        self.assertEqual(
            measure_poly_entering(cell, TECH, found, POLY),
            measure_poly_entering(cell, TECH, alone, POLY),
        )

    def test_a_key_of_another_kind_is_refused(self) -> None:
        """A region's key that isn't an int, 100.0, which Python's dict
        reads as 100, is refused rather than passed over."""
        cell, region = self._jumper()
        amperes: dict[Any, float] = {float(region): MA}
        found = {AT: Entering(amperes, {region: MA})}
        with self.assertRaisesRegex(TypeError, "a region's key must be an int"):
            measure_poly_entering(cell, TECH, found, POLY)

    def test_a_state_is_named_by_the_caller_s_own_strings(self) -> None:
        """A state whose name isn't text, a lone surrogate, names its runs
        as given."""
        cell, region = self._jumper()
        at = At("\ud800", TT)
        runs, _ = measure_poly_entering(
            cell, TECH, {at: Entering({region: MA}, {region: MA})}, POLY
        )
        self.assertTrue(runs)
        self.assertTrue(all(run.at is at for run in runs))


if __name__ == "__main__":
    unittest.main()
