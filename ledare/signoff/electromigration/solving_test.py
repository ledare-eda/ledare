"""Tests solving.py: the currents that a net's network splits over its
metal, on cells of its own on gf180mcuD, and where they leave; and on
networks of a few nodes, what enters their nodes, their pieces, their
exits, each edge's current and each cross-section's."""

from __future__ import annotations

import dataclasses
import unittest
from fractions import Fraction

import numpy as np
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.signoff.electromigration import _network as _crate
from ledare.signoff.electromigration.network import (
    Cut,
    Exit,
    Network,
    Section,
    networks,
)
from ledare.signoff.electromigration.shapes import ElectromigrationError
from ledare.signoff.electromigration.solving import Feeds, components, exits, factor
from ledare.signoff.electromigration.testing import (
    MA,
    TECH,
    contacted,
    cut_currents,
    flows,
    injection,
    loop,
    pin_exit,
    through,
    wired,
)


def _sections(
    network: Network, flow: np.ndarray, layer: str
) -> list[tuple[Section, float]]:
    """`layer`'s cross-sections and their figures, in mA per um."""
    return [
        (section, abs(float(amperes)) * 1e6 / section.length_nm)
        for section, amperes in zip(network.sections, through(network, flow))
        if section.layer == layer
    ]


def _worst(network: Network, flow: np.ndarray, layer: str) -> float:
    """The worst cross-section's figure of `layer`, in mA per um."""
    return max(figure for _, figure in _sections(network, flow, layer))


def _turned(rect: Rect) -> Rect:
    """`rect` turned a quarter, about the origin."""
    return Rect(-rect.y1, rect.x0, -rect.y0, rect.x1)


def _network(
    nodes: int,
    edges: list[tuple[int, int]],
    cuts: int = 0,
    pins: list[tuple[Exit, Exit, Exit]] | None = None,
    contacts: dict[int, list[tuple[int, float]]] | None = None,
    crossing: list[list[float]] | None = None,
) -> Network:
    """A network of `nodes` joined by `edges`, the first `cuts` of them
    cuts of via1 and the others faces of m1, with `pins`, `contacts` and
    the cross-sections that `crossing` gives, a row each, by the faces'
    signs."""
    faces = len(edges) - cuts
    rows = crossing or []
    return Network(
        "a",
        nodes,
        np.array([a for a, _ in edges], dtype=np.int64),
        np.array([b for _, b in edges], dtype=np.int64),
        [Cut("via1", 1, "m1", "", 0.0, 0.0) for _ in range(cuts)],
        ["m1"],
        np.zeros(faces, dtype=np.int64),
        np.ones(faces),
        [Section("m1", "x", 0.0, 0.0, 1000.0) for _ in rows],
        sparse.csr_matrix(np.array(rows, dtype=float).reshape(len(rows), faces)),
        {},
        pins or [],
        contacts or {},
    )


def _pin(name: str, middle: int, first: int, second: int) -> tuple[Exit, Exit, Exit]:
    return (
        Exit((middle,), f"{name} alone, at its middle"),
        Exit((first,), f"{name} alone, at its left end"),
        Exit((second,), f"{name} alone, at its right end"),
    )


class SolvingTest(unittest.TestCase):
    """The currents in a net's network, through the cross-sections that the
    check holds to the limits: a wire's current over its width, its metal
    counted once however its shapes were drawn, the same turned a quarter;
    and where the current leaves."""

    def test_a_straight_wire_carries_its_current_over_its_width(self) -> None:
        """1 mA into a contact at one end of a 0.4 um wire, out at a pin at
        the other: every cross-section across it carries 1 mA, 2.5 mA per
        um; past the pin, nothing; a contact's cut carries all of it."""
        cell = Cell("wire")
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        network = networks(cell, TECH)["a"]
        flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network))
        (contact,) = network.cuts
        self.assertEqual(
            (contact.below, contact.implant, contact.cuts), ("diff", "nplus", 1)
        )
        self.assertAlmostEqual(cut_currents(network, flow, "contact")[0], 1.0)
        across = [(s, f) for s, f in _sections(network, flow, "m1") if s.axis == "x"]
        for section, figure in across:
            self.assertEqual(section.length_nm, 400)
            if 400 <= section.at <= 19000:
                self.assertAlmostEqual(figure, 2.5, places=6)
            else:
                self.assertLessEqual(figure, 2.5 + 1e-9)
        self.assertAlmostEqual(_worst(network, flow, "m1"), 2.5, places=6)
        middle = next(s for s, _ in across if 9000 < s.at < 11000)
        self.assertEqual(network.crossed(middle), [Rect(0, 0, 20000, 400)])

    def test_each_distinct_injection_is_solved_once(self) -> None:
        """Currents into a net that repeat an earlier column are solved once,
        and each maps to its column; two that differ by one unit in the
        last place keep a column each."""
        cell = Cell("wire")
        wired(
            cell,
            [Rect(0, 0, 400, 400), Rect(0, 0, 20000, 400)],
            [Rect(19000, 0, 20000, 400)],
        )
        network = networks(cell, TECH)["a"]
        exit = pin_exit(network)
        (component,) = components(network)
        feeds = Feeds.of(network)
        amperes = np.array(
            [[MA, np.nextafter(MA, 1.0), MA, 2 * MA, np.nextafter(MA, 1.0)]]
        )
        factored = factor(
            network, component, exit.nodes, network.conductances(TECH, "typical")
        )
        cuts, sections, kept, inverse = factored.currents(
            feeds.nodes, feeds.shares @ amperes
        )
        self.assertEqual(kept, [0, 1, 3])
        self.assertEqual(list(inverse), [0, 1, 0, 2, 1])
        self.assertEqual(sections.shape[1], 3)
        potentials, _, _ = factored.potentials(feeds.nodes, feeds.shares @ amperes)
        # A column each of the three, solved; the two a unit in the last
        # place apart may solve to the same bits.
        self.assertEqual(potentials.shape[1], 3)
        np.testing.assert_allclose(sections[:, 2], 2 * sections[:, 0], rtol=1e-12)
        np.testing.assert_allclose(cuts[:, 2], 2 * cuts[:, 0], rtol=1e-12)

    def test_the_readout_gives_each_edges_current(self) -> None:
        """The currents through the cuts and the cross-sections that the
        check reads from the nodes' potentials are those that every edge's
        current gives them, within rounding (1e-12 of the 1 mA, where a
        cross-section carries next to nothing), on a loop of m1 and m2
        joined by via1s, at each set of resistances and at each exit."""
        cell = Cell("loop")
        region = loop(cell, 300, 800, "m2")
        network = networks(cell, TECH)["a"]
        feeds = Feeds.of(network)
        (column,) = [k for k, r in enumerate(feeds.regions) if r == region]
        (component,) = [c for c in components(network) if len(c) > 1]
        for corner in ("typical", "high", "low"):
            for exit in exits(network, component):
                with self.subTest(corner=corner, exit=exit.name):
                    edges = flows(network, TECH, corner, {region: MA}, exit)
                    factored = factor(
                        network,
                        component,
                        exit.nodes,
                        network.conductances(TECH, corner),
                    )
                    cuts, sections, _, _ = factored.currents(
                        feeds.nodes, feeds.shares[:, [column]] * MA
                    )
                    np.testing.assert_allclose(
                        cuts[:, 0],
                        edges[: len(network.cuts)],
                        rtol=1e-12,
                        atol=1e-12 * MA,
                    )
                    np.testing.assert_allclose(
                        sections[:, 0],
                        through(network, edges),
                        rtol=1e-12,
                        atol=1e-12 * MA,
                    )
                    self.assertTrue(np.any(np.abs(sections) > 0.1 * MA))

    def test_an_l_bend_and_a_t_junction_carry_their_arms_current(self) -> None:
        """An L of a 0.4 um arm and a 0.8 um one carries each arm's current
        over its width, 2.5 and 1.25 mA per um, and no more at its corner; a
        T, the current from its stem out at both ends of its bar, half of it
        along each arm."""
        cell = Cell("l")
        wired(
            cell,
            [Rect(0, 0, 10000, 400), Rect(9200, 0, 10000, 10000)],
            [Rect(9200, 9000, 10000, 10000)],
        )
        network = networks(cell, TECH)["a"]
        flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network))
        figures = _sections(network, flow, "m1")
        self.assertAlmostEqual(
            max(f for s, f in figures if s.axis == "x" and s.at < 9200), 2.5, places=6
        )
        self.assertAlmostEqual(
            max(f for s, f in figures if s.axis == "y" and 400 < s.at < 9000),
            1.25,
            places=6,
        )
        self.assertAlmostEqual(_worst(network, flow, "m1"), 2.5, places=6)

        cell = Cell("t")
        wired(
            cell,
            [Rect(4800, 400, 5200, 10000), Rect(0, 0, 10000, 400)],
            [Rect(0, 0, 400, 400), Rect(9600, 0, 10000, 400)],
        )
        network = networks(cell, TECH)["a"]
        (component,) = [c for c in components(network) if len(c) > 1]
        joined = exits(network, component)[0]
        self.assertEqual(joined.name, "every pin joined, at its middle")
        flow = flows(network, TECH, "typical", {0: MA}, joined)
        figures = _sections(network, flow, "m1")
        stem = [f for s, f in figures if s.axis == "y" and 1000 < s.at < 5000]
        arms = [
            f
            for s, f in figures
            if s.axis == "x" and (600 < s.at < 4400 or 5600 < s.at < 9400)
        ]
        for figure in stem:
            self.assertAlmostEqual(figure, 2.5, places=6)
        for figure in arms:
            self.assertAlmostEqual(figure, 1.25, places=6)

    def test_offset_overlaps_count_once(self) -> None:
        """Two 0.28 um strips that overlap offset across, neither covering
        the other: where they overlap the metal is 0.38 um wide and carries
        the current over that, not each strip as a parallel wire."""
        cell = Cell("offset")
        wired(
            cell,
            [
                Rect(0, 0, 2000, 280),
                Rect(0, 0, 10000, 280),
                Rect(5000, 100, 15000, 380),
            ],
            [Rect(14600, 100, 15000, 380)],
        )
        network = networks(cell, TECH)["a"]
        flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network))
        figures = [(s, f) for s, f in _sections(network, flow, "m1") if s.axis == "x"]
        overlap = [(s, f) for s, f in figures if 5000 < s.at < 10000]
        self.assertTrue(overlap)
        for section, figure in overlap:
            self.assertEqual(section.length_nm, 380)
            self.assertAlmostEqual(figure, 1 / 0.38, places=6)
        self.assertAlmostEqual(_worst(network, flow, "m1"), 1 / 0.28, places=6)

    def test_a_loop_splits_its_current_by_its_paths_widths(self) -> None:
        """Two paths between pads, 0.3 and 0.8 um wide, carry their shares
        of the current by their widths, 0.3 / 1.1 and 0.8 / 1.1, within the
        pads' spreading: their cells are shaped unlike (0.15 um and 0.2 um
        across), so that only each face's shared edge over the distance
        between its cells' centres, not its inverse, splits it so."""
        cell = Cell("loop")
        region = loop(cell, 300, 800)
        network = networks(cell, TECH)["a"]
        flow = flows(network, TECH, "typical", {region: MA}, pin_exit(network))
        middle = {
            (s.low, s.high): f * s.length_nm / 1000
            for s, f in _sections(network, flow, "m1")
            if s.axis == "x" and 11800 < s.at < 12200
        }
        self.assertEqual(sorted(middle), [(0, 800), (1600, 1900)])
        self.assertAlmostEqual(middle[(1600, 1900)], 0.3 / 1.1, delta=0.01)
        self.assertAlmostEqual(middle[(0, 800)] + middle[(1600, 1900)], 1.0)

    def test_the_same_turned_a_quarter(self) -> None:
        """An L, a T's bar and an offset overlap, turned a quarter: the
        same cross-sections, the same figures."""
        rects = [
            Rect(0, 0, 10000, 400),
            Rect(9200, 0, 10000, 10000),
            Rect(3000, 300, 7000, 900),
            Rect(9100, 5000, 9900, 6000),
        ]
        pins = [Rect(9200, 9000, 10000, 10000)]
        found = []
        for turn in (False, True):
            cell = Cell("turned" if turn else "upright")
            wired(
                cell,
                [_turned(r) for r in rects] if turn else rects,
                [_turned(r) for r in pins] if turn else pins,
            )
            network = networks(cell, TECH)["a"]
            flow = flows(network, TECH, "typical", {0: MA}, pin_exit(network))
            found.append(
                sorted(
                    (round(s.length_nm, 3), round(f, 6))
                    for s, f in _sections(network, flow, "m1")
                )
            )
        self.assertEqual(found[0], found[1])

    def test_where_the_current_leaves(self) -> None:
        """Each pin alone, at its middle and at either end, and with two,
        every pin joined at its middle."""
        cell = Cell("straps")
        contacted(cell, "a", Rect(0, 0, 1000, 1000))
        cell.add("m1", Rect(0, 0, 1000, 20000), "a")
        cell.add("m1", Rect(1000, 0, 30000, 1000), "a")
        cell.add("m1", Rect(29000, 0, 30000, 20000), "a")
        cell.pin("a", "m1", Rect(0, 10000, 1000, 20000))
        cell.pin("a", "m1", Rect(29000, 10000, 30000, 20000))
        network = networks(cell, TECH)["a"]
        (component,) = [c for c in components(network) if len(c) > 1]
        names = [exit.name for exit in exits(network, component)]
        self.assertEqual(
            names,
            [
                "every pin joined, at its middle",
                "pin m1 (0, 10)-(1, 20) um alone, at its middle",
                "pin m1 (0, 10)-(1, 20) um alone, at its lower end",
                "pin m1 (0, 10)-(1, 20) um alone, at its upper end",
                "pin m1 (29, 10)-(30, 20) um alone, at its middle",
                "pin m1 (29, 10)-(30, 20) um alone, at its lower end",
                "pin m1 (29, 10)-(30, 20) um alone, at its upper end",
            ],
        )
        # Out at the far pin alone, the bottom bar carries all of it; with
        # both joined, less than half.
        alone = exits(network, component)[4]
        joined = exits(network, component)[0]

        def bar(flow: np.ndarray) -> float:
            return max(
                f
                for s, f in _sections(network, flow, "m1")
                if s.axis == "x" and 2000 < s.at < 28000
            )

        far = flows(network, TECH, "typical", {0: MA}, alone)
        both = flows(network, TECH, "typical", {0: MA}, joined)
        self.assertAlmostEqual(bar(far), 1.0, places=6)
        self.assertLess(bar(both), 0.5)


class NetworkCurrentsTest(unittest.TestCase):
    """The currents in networks of a few nodes."""

    def test_the_contacts_of_a_region_share_what_enters_it_by_their_cuts(self) -> None:
        network = _network(3, [(0, 1)], contacts={7: [(0, 3.0), (2, 1.0)]})
        self.assertEqual(injection(network, {7: 4.0, 9: 1.0}).tolist(), [3.0, 0.0, 1.0])
        self.assertEqual(injection(network, {}).tolist(), [0.0, 0.0, 0.0])

    def test_where_each_regions_current_enters(self) -> None:
        """A region's current shared by its contacts' cuts, 3 and 1, and a
        node that two regions' contacts share: what enters each node, by the
        regions' shares, is what `injection` gives it."""
        network = _network(
            3, [(0, 1)], contacts={7: [(0, 3.0), (2, 1.0)], 9: [(2, 2.0)]}
        )
        feeds = Feeds.of(network)
        self.assertEqual((feeds.nodes.tolist(), feeds.regions), ([0, 2], [7, 9]))
        np.testing.assert_allclose(feeds.shares, [[0.75, 0.0], [0.25, 1.0]])
        np.testing.assert_allclose(
            feeds.shares @ np.array([4.0, 1.0]),
            injection(network, {7: 4.0, 9: 1.0})[feeds.nodes],
        )

    def test_the_pieces_of_a_network(self) -> None:
        network = _network(5, [(0, 1), (3, 2)])
        self.assertEqual(components(network), [{0, 1}, {2, 3}, {4}])

    def test_where_the_current_leaves_a_piece(self) -> None:
        """Every pin on the piece joined at its middle, where it has two or
        more, then each alone at its middle and either end; a pin on another
        piece is that piece's; and an end on another piece than its pin's
        middle fails."""
        network = _network(
            4,
            [(0, 1), (2, 3)],
            pins=[_pin("A", 0, 0, 1), _pin("B", 1, 1, 1), _pin("C", 2, 2, 3)],
        )
        found = exits(network, {0, 1})
        self.assertEqual(
            [(e.nodes, e.name) for e in found],
            [
                ((0, 1), "every pin joined, at its middle"),
                ((0,), "A alone, at its middle"),
                ((0,), "A alone, at its left end"),
                ((1,), "A alone, at its right end"),
                ((1,), "B alone, at its middle"),
                ((1,), "B alone, at its left end"),
                ((1,), "B alone, at its right end"),
            ],
        )
        self.assertEqual(
            [e.name for e in exits(network, {2, 3})][0], "C alone, at its middle"
        )
        broken = _network(4, [(0, 1), (2, 3)], pins=[_pin("D", 0, 0, 2)])
        with self.assertRaisesRegex(
            ElectromigrationError,
            "a: its D alone, at its right end isn't on the piece of its metal that "
            "the pin's middle is on",
        ):
            exits(broken, {0, 1})

    def test_each_edges_current_with_the_exit_at_0_v(self) -> None:
        """A chain of 1 S and 2 S from node 0 to node 2, at 0 V, its second
        edge a cut: what enters node 0 flows through both, what enters node
        1 through the second alone, which a cross-section across the first
        reads; an injection that another repeats, or that differs only at
        the exit, is solved once; and the edges of another piece carry
        nothing."""
        network = _network(
            5, [(1, 2), (0, 1), (3, 4)], cuts=1, crossing=[[1.0, 0.0], [0.0, 1.0]]
        )
        factored = factor(network, {0, 1, 2}, [2], np.array([2.0, 1.0, 1.0]))
        cuts, sections, kept, inverse = factored.currents(
            np.array([0, 1, 2], dtype=np.int64),
            np.array([[1.0, 0.0, 1.0], [0.0, 1.0, 0.0], [0.0, 0.0, 5.0]]),
        )
        self.assertEqual((kept, inverse.tolist()), ([0, 1], [0, 1, 0]))
        np.testing.assert_allclose(cuts, [[1, 1]])
        np.testing.assert_allclose(sections, [[1, 0], [0, 0]])
        potentials, _, _ = factored.potentials(
            np.array([0], dtype=np.int64), np.array([[1.0]])
        )
        np.testing.assert_allclose(potentials[:, 0], [1.5, 0.5])

    def test_the_crate_reads_vectors_and_refuses_others(self) -> None:
        """The crate reads a network's edges and conductances as contiguous
        vectors, in place; one of another shape, or a node outside the
        network, is a ValueError, and a piece that reaches no node at 0 V
        a RuntimeError, as SciPy's LU raised on its singular matrix."""
        a = np.array([0, 1, 2], dtype=np.int64)
        b = np.array([1, 2, 3], dtype=np.int64)
        g = np.ones(3)
        solver = _crate.factor(a, b, 4, [0, 1, 2, 3], [0], g)
        assert solver is not None
        self.assertEqual(solver.size, 3)
        right = np.array([[0.0], [0.0], [1.0]])
        solver.solve(right)
        np.testing.assert_allclose(right[:, 0], [1, 2, 3])
        with self.assertRaisesRegex(ValueError, "a of shape"):
            _crate.factor(np.repeat(a, 2)[::2], b, 4, [0, 1, 2, 3], [0], g)
        with self.assertRaisesRegex(ValueError, "node 4 of 4"):
            _crate.factor(a, b, 4, [0, 4], [0], g)
        with self.assertRaisesRegex(RuntimeError, "reaches no node held at 0 V"):
            _crate.factor(a, b, 4, [0, 1, 2, 3], [], g)
        # Another byte order, another type or no axis is a ValueError.
        with self.assertRaisesRegex(ValueError, "big-endian"):
            _crate.factor(a.astype(">i8"), b, 4, [0, 1, 2, 3], [0], g)
        with self.assertRaisesRegex(ValueError, "big-endian"):
            _crate.factor(a, b, 4, [0, 1, 2, 3], [0], g.astype(">f8"))
        with self.assertRaisesRegex(ValueError, "conductances"):
            _crate.factor(a, b, 4, [0, 1, 2, 3], [0], g.astype(np.float32))
        with self.assertRaisesRegex(ValueError, "^a: "):
            _crate.factor(np.int64(0), b, 4, [0, 1, 2, 3], [0], g)

    def test_the_solve_s_refusals_are_the_python_s(self) -> None:
        """A piece joined to the node at 0 V only by an edge of 0 S is
        refused, as SciPy's singular factor was, naming a node of it, not a
        matrix's row; a NaN conductance is a RuntimeError naming its edge;
        and a network too large to hold a MemoryError."""
        zero = _network(3, [(0, 1), (1, 2)])
        with self.assertRaisesRegex(
            RuntimeError, "^Factor is exactly singular: .* holds node 1 "
        ):
            factor(zero, {0, 1, 2}, [0], np.array([0.0, 0.5]))
        island = _network(4, [(0, 1), (2, 3)])
        with self.assertRaisesRegex(RuntimeError, "holds node 2 "):
            factor(island, {0, 1, 2, 3}, [0], np.array([1.0, 1.0]))
        with self.assertRaisesRegex(RuntimeError, "edge 0's conductance"):
            factor(zero, {0, 1, 2}, [0], np.array([np.nan, 0.5]))
        with self.assertRaises(MemoryError):
            _crate.factor(np.array([0]), np.array([1]), 2**62, [0, 1], [0], np.ones(1))

    def test_misaligned_arrays_and_a_loop_solve_as_before(self) -> None:
        """Arrays of a network that aren't aligned in memory solve, copied;
        and an edge from a node to itself carries nothing, as it did."""

        def unaligned(values: np.ndarray) -> np.ndarray:
            raw = np.zeros(values.nbytes + 1, dtype=np.uint8)
            raw[1:] = values.view(np.uint8)
            found = np.frombuffer(
                raw.data, dtype=values.dtype, count=len(values), offset=1
            )
            self.assertFalse(found.flags.aligned)
            return found

        chain = _network(4, [(0, 1), (1, 2), (2, 3)])
        g = np.array([1.0, 2.0, 4.0])
        nodes = np.array([1, 2, 3], dtype=np.int64)
        into = np.array([[0.0], [0.0], [1.0]])
        plain = factor(chain, {0, 1, 2, 3}, [0], g).potentials(nodes, into)[0]
        np.testing.assert_allclose(plain[:, 0], [1, 1.5, 1.75])
        shifted = dataclasses.replace(chain, a=unaligned(chain.a), b=unaligned(chain.b))
        moved = factor(shifted, {0, 1, 2, 3}, [0], unaligned(g)).potentials(
            nodes, into
        )[0]
        np.testing.assert_array_equal(moved, plain)
        looped = _network(4, [(0, 1), (1, 2), (2, 3), (2, 2)])
        with_loop = factor(looped, {0, 1, 2, 3}, [0], np.append(g, 8.0))
        np.testing.assert_array_equal(with_loop.potentials(nodes, into)[0], plain)

    def test_what_base_solved_the_lu_solves(self) -> None:
        """Matrices that a Cholesky refuses and SciPy's LU solved: a negative
        conductance, a chain alternating 1e12 and 1e-12 S, and a grid of 24
        decades. Each potential is within 1e-7 of the largest of its
        solution of base's, SciPy's, or no farther from the exact answer
        than base's is. The grid's edge currents aren't, past 8 decades
        (`test_a_grid_s_edge_currents_within_eight_decades`)."""
        rng = np.random.default_rng(5)
        side = 5
        grid = [
            (r * side + c, r * side + c + 1)
            for r in range(side)
            for c in range(side - 1)
        ] + [
            (r * side + c, (r + 1) * side + c)
            for r in range(side - 1)
            for c in range(side)
        ]
        cases = {
            "a negative conductance": (
                4,
                [(0, 1), (1, 2), (2, 3), (1, 3)],
                np.array([1.0, 2.0, 3.0, -0.5]),
            ),
            "an alternating chain": (
                13,
                [(k, k + 1) for k in range(12)],
                np.array([1e12 if k % 2 else 1e-12 for k in range(12)]),
            ),
            "a grid of 24 decades": (
                side * side,
                grid,
                10.0 ** rng.uniform(-12, 12, size=len(grid)),
            ),
        }
        for name, (nodes, edges, g) in cases.items():
            with self.subTest(name):
                network = _network(nodes, edges)
                factored = factor(network, set(range(nodes)), [0], g)
                into = np.eye(nodes - 1)
                found = factored.potentials(np.arange(1, nodes, dtype=np.int64), into)[
                    0
                ]
                base, exact = _base_and_exact(nodes, edges, g)
                largest = np.abs(base).max()
                for head_v, base_v, exact_v in zip(found.flat, base.flat, exact):
                    near = abs(head_v - base_v) <= 1e-7 * largest
                    better = abs(Fraction(head_v) - exact_v) <= abs(
                        Fraction(base_v) - exact_v
                    )
                    self.assertTrue(
                        near or better, (name, head_v, base_v, float(exact_v))
                    )

    def test_a_grid_s_edge_currents_within_eight_decades(self) -> None:
        """On a grid whose conductances span 3 decades, as buck_stage's
        meshes' span 757 to 1, or 8, each edge's current for an ampere into
        each node is within 1e-7 of the largest of its solution of base's,
        or no farther from the exact answer than base's is. Past 8 they
        miss: the 24 decades above hold their potentials, not their
        currents, a network beyond any block's."""
        side = 5
        grid = [
            (r * side + c, r * side + c + 1)
            for r in range(side)
            for c in range(side - 1)
        ] + [
            (r * side + c, (r + 1) * side + c)
            for r in range(side - 1)
            for c in range(side)
        ]
        nodes, size = side * side, side * side - 1
        for decades in (3, 8):
            rng = np.random.default_rng(decades)
            g = 10.0 ** rng.uniform(-decades / 2, decades / 2, size=len(grid))
            network = dataclasses.replace(
                _network(nodes, grid),
                sections=[Section("m1", "x", 0.0, 0.0, 1000.0)] * len(grid),
                crossing=sparse.identity(len(grid), format="csr"),
            )
            factored = factor(network, set(range(nodes)), [0], g)
            _, found, _, _ = factored.currents(
                np.arange(1, nodes, dtype=np.int64), np.eye(size)
            )
            base, exact = _base_and_exact(nodes, grid, g)
            for column in range(size):
                volts = [0.0, *base[:, column]]
                exact_volts = [Fraction(0), *exact[column::size]]
                base_i = [g[e] * (volts[a] - volts[b]) for e, (a, b) in enumerate(grid)]
                largest = max(abs(i) for i in base_i)
                for e, (a, b) in enumerate(grid):
                    head_i, exact_i = (
                        found[e, column],
                        Fraction(float(g[e])) * (exact_volts[a] - exact_volts[b]),
                    )
                    # The crossing's sign is the face's, from a to b.
                    near = abs(head_i - base_i[e]) <= 1e-7 * largest
                    better = abs(Fraction(head_i) - exact_i) <= abs(
                        Fraction(base_i[e]) - exact_i
                    )
                    self.assertTrue(
                        near or better,
                        (decades, column, e, head_i, base_i[e], float(exact_i)),
                    )

    def test_a_long_chain_s_currents_are_exact(self) -> None:
        """A chain of 20,000 edges, an ampere into its far end: each edge
        carries it, a cross-section each, within 1e-7 A, and the far end's
        potential is the sum of the edges' resistances."""
        count = 20_000
        edges = [(k, k + 1) for k in range(count)]
        network = dataclasses.replace(
            _network(count + 1, edges),
            sections=[Section("m1", "x", 0.0, 0.0, 1000.0)] * count,
            crossing=sparse.identity(count, format="csr"),
        )
        g = 1.0 + (np.arange(count) % 7)
        factored = factor(network, set(range(count + 1)), [0], g)
        cuts, sections, _, _ = factored.currents(
            np.array([count], dtype=np.int64), np.array([[1.0]])
        )
        self.assertEqual((cuts.shape, sections.shape), ((0, 1), (count, 1)))
        self.assertLessEqual(float(np.abs(np.abs(sections[:, 0]) - 1.0).max()), 1e-7)
        potentials, _, _ = factored.potentials(
            np.array([count], dtype=np.int64), np.array([[1.0]])
        )
        exact = float(np.sum(1.0 / g))
        self.assertLessEqual(abs(potentials[-1, 0] - exact), 1e-7 * exact)

    def test_the_current_through_each_cross_section(self) -> None:
        """Each cross-section's current, by its faces' signs, of the edges'
        currents, the cuts first, which no cross-section takes: of a vector,
        or of a matrix of them, a column each."""
        network = _network(
            3, [(0, 1), (1, 2), (0, 2)], cuts=1, crossing=[[1.0, 1.0], [0.0, -1.0]]
        )
        self.assertEqual(
            through(network, np.array([9.0, 2.0, 3.0])).tolist(), [5.0, -3.0]
        )
        np.testing.assert_allclose(
            through(network, np.array([[9.0, 0.0], [2.0, 1.0], [3.0, 1.0]])),
            [[5.0, 2.0], [-3.0, -1.0]],
        )


def _base_and_exact(
    nodes: int, edges: list[tuple[int, int]], g: np.ndarray
) -> tuple[np.ndarray, list[Fraction]]:
    """The potentials of nodes 1 on, node 0 at 0 V, for an ampere into each
    in turn: as base solved them, by SciPy's LU, and exactly, by Gaussian
    elimination in `Fraction`s, each solution after the last."""
    size = nodes - 1
    matrix = [[Fraction(0)] * size for _ in range(size)]
    dense = np.zeros((size, size))
    for (a, b), conductance in zip(edges, g):
        for i, j in ((a, b), (b, a)):
            if i:
                matrix[i - 1][i - 1] += Fraction(float(conductance))
                dense[i - 1, i - 1] += conductance
                if j:
                    matrix[i - 1][j - 1] -= Fraction(float(conductance))
                    dense[i - 1, j - 1] -= conductance
    base = sparse_linalg.splu(sparse.csc_matrix(dense)).solve(np.eye(size))
    exact: list[Fraction] = []
    for column in range(size):
        rows = [row[:] + [Fraction(int(k == column))] for k, row in enumerate(matrix)]
        for k in range(size):
            pivot = next(r for r in range(k, size) if rows[r][k] != 0)
            rows[k], rows[pivot] = rows[pivot], rows[k]
            for r in range(size):
                if r != k and rows[r][k] != 0:
                    ratio = rows[r][k] / rows[k][k]
                    rows[r] = [x - ratio * y for x, y in zip(rows[r], rows[k])]
        exact.extend(rows[r][size] / rows[r][r] for r in range(size))
    order = [exact[c * size + r] for r in range(size) for c in range(size)]
    return base, order


if __name__ == "__main__":
    unittest.main()
