"""Tests network.py: the network that it builds from a cell's shapes, on
cells of its own on gf180mcuD: its cross-sections, cuts and conductances,
its pins' exits, the contacts and plates where current enters it, who
holds its shapes, and what it refuses."""

from __future__ import annotations

import gc
import unittest
import weakref

import numpy as np

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.signoff.electromigration.network import (
    Cut,
    Section,
    networks,
)
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.testing import (
    MA,
    TECH,
    contacted,
    cut_currents,
    flows,
    pin_exit,
    wired,
)


class NetworkTest(unittest.TestCase):
    """The network's cuts, contacts and exits, who holds its shapes, and what
    it refuses."""

    def test_a_compact_array_shares_its_current(self) -> None:
        """Four via1s where a pad meets a strap, an array no longer than
        they are wide, are one resistor whose cuts share its current; four
        along a wire narrower than them are each their own."""
        cell = Cell("array")
        contacted(cell, "a", Rect(0, 0, 2000, 2000))
        cell.add("m1", Rect(0, 0, 2000, 2000), "a")
        cell.add("m2", Rect(0, 0, 2000, 20000), "a")
        for x in (500, 1020):
            for y in (500, 1020):
                cell.add("via1", Rect(x, y, x + 260, y + 260), "a")
        cell.pin("a", "m2", Rect(0, 18000, 2000, 20000))
        network = networks(cell, TECH)["a"]
        (array,) = [c for c in network.cuts if c.layer == "via1"]
        self.assertEqual(array.cuts, 4)
        self.assertAlmostEqual(array.ohms(TECH, "typical"), 4.5 / 4)
        flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network))
        self.assertEqual(
            [round(i, 9) for i in cut_currents(network, flow, "via1")], [1.0]
        )
        self.assertAlmostEqual(array.per(MA), 0.25)

        cell = Cell("row")
        contacted(cell, "a", Rect(0, 0, 400, 400))
        cell.add("m1", Rect(0, 0, 3000, 400), "a")
        cell.add("m2", Rect(0, 0, 3000, 400), "a")
        for x in range(0, 2080, 520):
            cell.add("via1", Rect(x, 70, x + 260, 330), "a")
        cell.pin("a", "m2", Rect(2600, 0, 3000, 400))
        network = networks(cell, TECH)["a"]
        self.assertEqual(
            [c.cuts for c in network.cuts if c.layer == "via1"], [1, 1, 1, 1]
        )

    def test_a_diffusions_contacts_share_its_current(self) -> None:
        """A finger's row of contacts, each its own: the diffusion joins
        nothing, so each carries its share of what enters it, equally."""
        cell = Cell("finger")
        cell.add("diff", Rect(0, 0, 500, 4000), "s")
        cell.add("pplus", Rect(-200, -200, 700, 4200))
        for y in range(200, 3800, 900):
            cell.add("contact", Rect(140, y, 360, y + 220), "s")
        cell.add("m1", Rect(100, 0, 400, 4000), "s")
        cell.pin("s", "m1", Rect(100, 3600, 400, 4000))
        network = networks(cell, TECH)["s"]
        contacts = [c for c in network.cuts if c.layer == "contact"]
        self.assertEqual(len(contacts), 4)
        self.assertEqual({(c.cuts, c.implant) for c in contacts}, {(1, "pplus")})
        self.assertAlmostEqual(contacts[0].ohms(TECH, "typical"), 5.2)
        flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network, "upper"))
        self.assertEqual(
            [round(i, 12) for i in cut_currents(network, flow, "contact")],
            [0.25] * 4,
        )

    def test_a_contact_on_poly(self) -> None:
        cell = Cell("poly")
        cell.add("poly", Rect(0, 0, 1000, 1000), "g")
        cell.add("contact", Rect(390, 390, 610, 610), "g")
        cell.add("m1", Rect(0, 0, 5000, 1000), "g")
        cell.pin("g", "m1", Rect(4000, 0, 5000, 1000))
        (contact,) = networks(cell, TECH)["g"].cuts
        self.assertEqual((contact.below, contact.implant), ("poly", ""))
        self.assertEqual(contact.ohms(TECH, "typical"), 5.9)

    def test_what_it_refuses(self) -> None:
        cell = Cell("parent")
        child = Cell("child")
        child.add("m1", Rect(0, 0, 1000, 1000), "a")
        child.freeze()
        cell.place("X1", child)
        with self.assertRaisesRegex(
            ElectromigrationError,
            r"parent places other cells \(X1\): measure it flat \(Flat\)",
        ):
            networks(cell, TECH)
        cell = Cell("bare")
        cell.add("m1", Rect(0, 0, 1000, 1000), "a")
        cell.pin("a", "m2", Rect(0, 0, 1000, 1000))
        with self.assertRaisesRegex(
            ElectromigrationError, "the pin m2 .* of a has no m2 of its net under it"
        ):
            networks(cell, TECH)
        # A pin over an L, whose middle is over none of it: joining every
        # cell under the pin instead would short the L's arms.
        cell = Cell("hollow")
        cell.add("m1", Rect(0, 0, 4000, 400), "a")
        cell.add("m1", Rect(3600, 0, 4000, 4000), "a")
        cell.pin("a", "m1", Rect(0, 0, 4000, 4000))
        with self.assertRaisesRegex(
            ElectromigrationError,
            r"the pin m1 \(0, 0\)-\(4, 4\) um of a: its middle, at \(2, 2\) um, "
            "where the check has the current leave it, is over none of its net's m1",
        ):
            networks(cell, TECH)

    def test_a_narrow_corner_overlap_is_refused(self) -> None:
        """Two 1.5 um wires that overlap 0.3 um by 0.3 um at a corner: the
        metal narrows to 0.42 um across the overlap's diagonal, which no
        cross-section crosses, so the check refuses it. Overlapping 1.2 um
        by 1.2 um, the diagonal is wider than either wire; overlapping
        across one's whole width, the union has no such corners."""
        a = Rect(0, 0, 10000, 1500)
        for b, refused in (
            (Rect(9700, 1200, 11200, 11200), True),
            (Rect(8800, 300, 10300, 10300), False),
            (Rect(8500, 0, 10000, 10000), False),
            (Rect(9700, 1200, 10000, 11200), False),
        ):
            with self.subTest(b=str(b)):
                cell = Cell("corner")
                wired(cell, [a, b], [Rect(b.x0, b.y1 - 1000, b.x1, b.y1)])
                if refused:
                    with self.assertRaisesRegex(
                        ElectromigrationError,
                        r"a's m1 shapes \(0, 0\)-\(10, 1.5\) um and "
                        r"\(9.7, 1.2\)-\(11.2, 11.2\) um overlap only at a corner, "
                        r"over \(9.7, 1.2\)-\(10, 1.5\) um, where the metal "
                        r"narrows to 0.424 um",
                    ):
                        networks(cell, TECH)
                else:
                    networks(cell, TECH)

    def test_who_holds_a_cross_section_and_a_cut(self) -> None:
        """A cross-section or a cut whose shapes the cell of one instance
        one level down holds is held by it; one that crosses the cell's own
        shapes too, or a cut of the cell's own, isn't."""
        cell = Cell("held")
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        cell.add("m1", Rect(10000, 0, 20000, 400), "a")
        cell.add("m2", Rect(1000, 0, 2000, 1000), "a")
        cell.add("via1", Rect.centered(1500, 200, 260, 260), "a")
        cell.add("m2", Rect(15000, 0, 16000, 1000), "a")
        cell.add("via1", Rect.centered(15500, 200, 260, 260), "a")
        mine, its = ("X1", "q"), ("", "")
        held = [mine, its, mine, mine, its, its]
        network = networks(cell, TECH, held=held)["a"]
        by_place = {
            (s.axis, s.at): network.holder(s)
            for s in network.sections
            if s.layer == "m1" and s.axis == "x"
        }
        self.assertEqual(by_place[("x", 10000.0)], its)
        self.assertTrue(
            all(h == mine for (axis, at), h in by_place.items() if at < 10000)
        )
        self.assertTrue(
            all(h == its for (axis, at), h in by_place.items() if at >= 10000)
        )
        self.assertEqual(
            sorted((c.x_nm, c.held) for c in network.cuts if c.layer == "via1"),
            [(1500.0, mine), (15500.0, its)],
        )


class PartsTest(unittest.TestCase):
    """A network's cross-sections and cuts, and its edges' conductances."""

    def test_a_cross_section(self) -> None:
        """A span along a grid line: its length, its middle, and the shapes
        that it runs over for a stretch, not those that it only touches or
        misses."""
        across = Section("m1", "x", 500.0, 0.0, 200.0)
        self.assertEqual((across.length_nm, across.middle), (200.0, (500.0, 100.0)))
        self.assertTrue(across.crosses(Rect(0, 0, 1000, 200)))
        self.assertTrue(across.crosses(Rect(500, 100, 600, 300)))
        self.assertFalse(across.crosses(Rect(0, 0, 400, 200)))
        self.assertFalse(across.crosses(Rect(0, 200, 1000, 400)))
        along = Section("m1", "y", 100.0, 0.0, 1000.0)
        self.assertEqual(along.middle, (500.0, 100.0))
        self.assertTrue(along.crosses(Rect(0, 0, 1000, 200)))
        self.assertFalse(along.crosses(Rect(0, 200, 1000, 400)))

    def test_a_cut(self) -> None:
        """An array of cuts is a resistor of its cut's resistance over its
        cuts, a contact's by the conductor and the implant below it, and a
        current through it is held per cut, either way."""
        array = Cut("via1", 4, "m1", "", 0.0, 0.0)
        self.assertAlmostEqual(
            array.ohms(TECH, "typical"), TECH.resistance("via1", "typical") / 4
        )
        self.assertGreater(array.ohms(TECH, "high"), array.ohms(TECH, "typical"))
        self.assertEqual((array.per(MA), array.per(-MA)), (0.25, 0.25))
        contact = Cut("contact", 1, "diff", "pplus", 0.0, 0.0)
        self.assertEqual(
            contact.ohms(TECH, "typical"),
            TECH.resistance("contact", "typical", "diff", "pplus"),
        )

    def test_the_edges_conductances(self) -> None:
        """Each cut's conductance, then each face's: its geometry over its
        layer's resistance per square."""
        cell = Cell("wire")
        wired(cell, [Rect(0, 0, 400, 400), Rect(0, 0, 4000, 400)], [])
        network = networks(cell, TECH)["a"]
        for corner in ("typical", "high", "low"):
            with self.subTest(corner=corner):
                found = network.conductances(TECH, corner)
                cuts = len(network.cuts)
                self.assertEqual(len(found), cuts + len(network.face_factor))
                np.testing.assert_allclose(
                    found[:cuts], [1 / c.ohms(TECH, corner) for c in network.cuts]
                )
                np.testing.assert_allclose(
                    found[cuts:],
                    network.face_factor / TECH.resistance("m1", corner),
                )


class BuiltTest(unittest.TestCase):
    """What a network is built of."""

    def test_each_piece_is_meshed_on_its_own_edges(self) -> None:
        """Two pieces of a net's m1, apart, the second's edges level with the
        first's middle: the first is meshed on its own edges, as alone, and
        the second's add no grid line across it."""
        wire = Rect(0, 0, 10000, 400)
        other = [Rect(0, 2000, 10000, 2400), Rect(3010, 2400, 3530, 3000)]

        def sections(rects: list[Rect]) -> list[tuple[str, float, float, float]]:
            cell = Cell("pieces")
            for rect in rects:
                cell.add("m1", rect, "a")
            return sorted(
                (s.axis, s.at, s.low, s.high)
                for s in networks(cell, TECH)["a"].sections
                if wire.y0 <= s.middle[1] <= wire.y1
            )

        alone = sections([wire])
        self.assertEqual(sections([wire, *other]), alone)
        self.assertNotIn(3010, [at for axis, at, _, _ in alone if axis == "x"])

    def test_a_pins_exits(self) -> None:
        """A pin's current leaves at its middle, and alone at either end of
        it, as far in as half its width: each a node of its net's metal."""
        cell = Cell("strap")
        cell.add("m1", Rect(0, 0, 4000, 400), "a")
        cell.pin("a", "m1", Rect(0, 0, 4000, 400))
        cell.add("m1", Rect(10000, 0, 10400, 4000), "b")
        cell.pin("b", "m1", Rect(10000, 0, 10400, 4000))
        built = networks(cell, TECH)
        for net, ends in (("a", ("left", "right")), ("b", ("lower", "upper"))):
            with self.subTest(net=net):
                ((middle, first, second),) = built[net].pins
                where = (
                    "pin m1 (0, 0)-(4, 0.4) um"
                    if net == "a"
                    else "pin m1 (10, 0)-(10.4, 4) um"
                )
                self.assertEqual(
                    [e.name for e in (middle, first, second)],
                    [
                        f"{where} alone, at its middle",
                        f"{where} alone, at its {ends[0]} end",
                        f"{where} alone, at its {ends[1]} end",
                    ],
                )
                nodes = [e.nodes for e in (middle, first, second)]
                self.assertEqual([len(n) for n in nodes], [1, 1, 1])
                self.assertEqual(len(set(nodes)), 3)

    def test_a_capacitors_plates_let_its_current_in_by_area(self) -> None:
        """A capacitor's current enters each plate at the cells of its
        mesh under the top plate, each by its area there, which add up to
        the top plate's."""
        cell = Cell("mim")
        cell.add("m4", Rect(0, 0, 14000, 14000), "b")
        cell.add("capm", Rect(2000, 2000, 12000, 12000), "a")
        built = networks(cell, TECH)
        for net, key in (("a", 1), ("b", len(cell.shapes) + 1)):
            with self.subTest(net=net):
                self.assertEqual(set(built[net].contacts), {key})
                self.assertAlmostEqual(
                    sum(area for _, area in built[net].contacts[key]),
                    10000 * 10000,
                    delta=1,
                )

    def test_a_contact_on_diffusion_of_one_implant(self) -> None:
        for implants, found in (
            ((), "no implant"),
            (("nplus", "pplus"), "nplus and pplus"),
        ):
            with self.subTest(implants=implants):
                cell = Cell("implants")
                cell.add("diff", Rect(0, 0, 1000, 1000), "a")
                for implant in implants:
                    cell.add(implant, Rect(-200, -200, 1200, 1200))
                cell.add("contact", Rect(390, 390, 610, 610), "a")
                cell.add("m1", Rect(0, 0, 1000, 1000), "a")
                with self.assertRaisesRegex(
                    ElectromigrationError,
                    r"the contact of a at \(0.39, 0.39\)-\(0.61, 0.61\) um is on "
                    f"diffusion with {found}, not one",
                ):
                    networks(cell, TECH)


class ArraysTest(unittest.TestCase):
    """A network's arrays are NumPy's, as the Python made them: of their
    dtypes, 1-D and C-contiguous, writable, and alive for as long as a view
    of them, whatever was dropped before."""

    def test_the_arrays_are_ordinary_writable_views_that_outlive_their_network(
        self,
    ) -> None:
        cell = Cell("strap")
        cell.add("m1", Rect(0, 0, 4000, 400), "a")
        cell.pin("a", "m1", Rect(0, 0, 4000, 400))
        network = networks(cell, TECH)["a"]
        arrays = {
            "a": (network.a, np.int64),
            "b": (network.b, np.int64),
            "face_layer": (network.face_layer, np.int64),
            "face_factor": (network.face_factor, np.float64),
        }
        for name, (array, dtype) in arrays.items():
            with self.subTest(array=name):
                self.assertEqual(array.dtype, dtype)
                self.assertEqual(array.ndim, 1)
                self.assertTrue(array.flags.c_contiguous)
                self.assertTrue(array.flags.writeable)
                self.assertTrue(array.flags.aligned)
        expected = {name: array.copy() for name, (array, _) in arrays.items()}
        kept = {name: array for name, (array, _) in arrays.items()}
        held = weakref.ref(network)
        del network, arrays
        gc.collect()
        # The views hold their memory: the network is gone, its buffer not.
        self.assertIsNone(held())
        for name, array in kept.items():
            np.testing.assert_array_equal(array, expected[name])
        # Each array is its own: a write into one moves no other.
        kept["a"][0] = 7
        self.assertEqual(int(kept["a"][0]), 7)
        for name in ("b", "face_layer", "face_factor"):
            np.testing.assert_array_equal(kept[name], expected[name])

    def test_an_empty_network_s_arrays_are_the_python_s(self) -> None:
        """A network of no edge has arrays of its own, as network.py made
        them, `np.array([], dtype)`: their strides and `resize` as theirs."""
        cell = Cell("dot")
        cell.add("m1", Rect(0, 0, 100, 100), "a")
        network = networks(cell, TECH)["a"]
        for array, dtype in (
            (network.a, np.int64),
            (network.b, np.int64),
            (network.face_layer, np.int64),
            (network.face_factor, np.float64),
        ):
            base = np.array([], dtype=dtype)
            self.assertEqual(array.dtype, dtype)
            self.assertEqual(array.shape, (0,))
            self.assertEqual(array.strides, base.strides)
            self.assertTrue(array.flags.owndata)
            array.resize(0)


if __name__ == "__main__":
    unittest.main()
