"""Tests worst.py: the worst of each cross-section and cut kept, the first
of those as near, and reported by layer, a wire a straight run of
cross-sections."""

from __future__ import annotations

import math
import unittest

import numpy as np

from ic.ledare.layout.cell import Cell
from ic.ledare.layout.electromigration.entering import At
from ic.ledare.layout.electromigration.network import networks
from ic.ledare.layout.electromigration.shapes import Index
from ic.ledare.layout.electromigration.testing import TECH, TT, contacted, wired
from ic.ledare.layout.electromigration.worst import (
    Worst,
    _covered,
    _wires,
    layers,
    record,
)
from ic.ledare.layout.geometry import Rect


def _empty(sections: int, cuts: int) -> Worst:
    """What is kept of `sections` cross-sections and `cuts` cuts, before
    any is recorded."""
    return Worst(
        np.full(sections, -1.0),
        np.zeros(sections),
        np.zeros(sections),
        np.zeros(sections, dtype=np.int64),
        np.full(cuts, -1.0),
        np.zeros(cuts),
        np.zeros(cuts),
        np.zeros(cuts, dtype=np.int64),
    )


def _by(*states: str, figure: str = "average") -> list[tuple[At, str, str, str]]:
    return [(At(state, TT), "typical", "the pin", figure) for state in states]


class RecordTest(unittest.TestCase):
    """The most of its limit that each cross-section and cut carries, and
    what put it there."""

    def test_the_most_of_its_limit_is_kept(self) -> None:
        """Of each row, the column that puts the most of its limit through
        it, the first of those within rounding, where it is more than what
        was kept beyond rounding and carries any current; a layer without a
        limit by its value."""
        worst = _empty(3, 1)
        record(
            worst,
            np.array([[0.5, 0.6], [0.7, 0.7 * (1 + 1e-10)], [0.0, 0.0]]),
            np.array([[0.1, 0.3]]),
            np.ones((3, 1)),
            np.zeros((1, 1)),
            _by("idle", "loaded"),
        )
        np.testing.assert_allclose(worst.section_key, [0.6, 0.7, -1.0])
        self.assertEqual(worst.section_by.tolist(), [1, 0, 0])
        np.testing.assert_allclose(worst.section_limit, [1.0, 1.0, 0.0])
        self.assertEqual((worst.cut_key.tolist(), worst.cut_by.tolist()), ([0.3], [1]))
        self.assertEqual(worst.cut_limit.tolist(), [0.0])
        # Later: as near within rounding keeps the earlier; more beyond it,
        # and the first current through the third, are kept.
        record(
            worst,
            np.array([[0.6 * (1 + 1e-10)], [0.71], [0.2]]),
            np.array([[0.2]]),
            np.ones((3, 1)),
            np.zeros((1, 1)),
            _by("pulsed"),
        )
        self.assertEqual(worst.section_by.tolist(), [1, 2, 2])
        np.testing.assert_allclose(worst.section_value, [0.6, 0.71, 0.2])
        self.assertEqual(worst.cut_by.tolist(), [1])
        self.assertEqual(
            [at.state for at, *_ in worst.by], ["idle", "loaded", "pulsed"]
        )

    def test_the_limits_of_each_figure(self) -> None:
        """Limits a column for each figure, for each of the states that the
        values have them of; a figure that doesn't apply, NaN, is never
        the worst."""
        worst = _empty(1, 0)
        figures = ("average", "bidirectional", "each direction", "rms")
        by = [
            (At(state, TT), "typical", "the pin", figure)
            for state in ("first", "second")
            for figure in figures
        ]
        record(
            worst,
            np.array([[0.5, 1.8, 9.0, 9.0, 0.6, 0.4, 9.0, 9.0]]),
            np.zeros((0, 8)),
            np.array([[1.0, 2.0, math.nan, math.nan]]),
            np.zeros((0, 4)),
            by,
        )
        self.assertEqual(worst.by[int(worst.section_by[0])][3], "bidirectional")
        self.assertEqual(worst.by[int(worst.section_by[0])][0].state, "first")
        self.assertEqual((worst.section_value[0], worst.section_limit[0]), (1.8, 2.0))
        self.assertAlmostEqual(float(worst.section_key[0]), 0.9)


class LayersTest(unittest.TestCase):
    """Each layer's worst, and the wires and cuts over their limits."""

    def test_an_ls_arms_are_two_wires(self) -> None:
        """An L whose every cross-section is at twice its limit: its worst,
        the first of them, and its two arms over the limit, a wire each; its
        contact within its limit, the layer's worst, over none."""
        cell = Cell("l")
        wired(
            cell,
            [Rect(0, 0, 10000, 400), Rect(9600, 0, 10000, 10000)],
            [Rect(9600, 9000, 10000, 10000)],
        )
        network = networks(cell, TECH)["a"]
        sections, cuts = len(network.sections), len(network.cuts)
        worst = Worst.of(network)
        record(
            worst,
            np.full((sections, 1), 2.0),
            np.full((cuts, 1), 0.5),
            np.ones((sections, 1)),
            np.ones((cuts, 1)),
            _by("on"),
        )
        found = layers(network, worst)
        self.assertEqual(set(found), {"m1", "contact"})
        m1 = found["m1"]
        self.assertEqual(
            (m1.layer, m1.worst.ratio, m1.worst.state, m1.worst.exit),
            ("m1", 2, "on", "the pin"),
        )
        self.assertEqual(len(m1.over), 2)
        first = network.sections[0]
        self.assertEqual(
            (m1.worst.x_um, m1.worst.y_um, m1.worst.width_um),
            (first.middle[0] / 1000, first.middle[1] / 1000, first.length_nm / 1000),
        )
        self.assertEqual(m1.worst.shapes, [str(r) for r in network.crossed(first)])
        contact = found["contact"]
        self.assertEqual(
            (contact.worst.value_ma, contact.worst.cuts, contact.worst.below),
            (0.5, 1, "diff"),
        )
        self.assertEqual(list(contact.over), [])

    def test_near_tied_locations_keep_the_first_without_hiding_a_failure(self) -> None:
        cell = Cell("ties")
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        for x in (1000, 9000):
            contacted(cell, "a", Rect.centered(x, 200, 360, 360))
        network = networks(cell, TECH)["a"]
        sections, cuts = len(network.sections), len(network.cuts)
        self.assertGreater(sections, 1)
        self.assertGreater(cuts, 1)
        worst = Worst.of(network)
        record(
            worst,
            np.full((sections, 1), 2.0),
            np.full((cuts, 1), 2.0),
            np.ones((sections, 1)),
            np.ones((cuts, 1)),
            _by("on"),
        )
        initial = layers(network, worst)
        for delta in (1e-10, -1e-10):
            with self.subTest(delta=delta):
                worst.section_key[0] = worst.section_value[0] = 2 * (1 + delta)
                worst.cut_key[0] = worst.cut_value[0] = 2 * (1 + delta)
                found = layers(network, worst)
                for layer in ("m1", "contact"):
                    self.assertEqual(
                        (found[layer].worst.x_um, found[layer].worst.y_um),
                        (initial[layer].worst.x_um, initial[layer].worst.y_um),
                    )
                self.assertEqual(
                    sorted((w.x_um, w.y_um) for w in found["m1"].over),
                    sorted((w.x_um, w.y_um) for w in initial["m1"].over),
                )
        # A near tie straddling the limit must still report the failure.
        worst.section_key[:] = worst.section_value[:] = 1 - 1e-10
        worst.cut_key[:] = worst.cut_value[:] = 1 - 1e-10
        worst.section_key[-1] = worst.section_value[-1] = 1 + 1e-10
        worst.cut_key[-1] = worst.cut_value[-1] = 1 + 1e-10
        found = layers(network, worst)
        for layer in ("m1", "contact"):
            self.assertGreater(found[layer].worst.ratio, 1)
            self.assertEqual(len(found[layer].over), 1)

    def test_a_wire_is_a_straight_run_of_metal(self) -> None:
        """Cross-sections on one axis whose spans overlap with metal between
        them are a wire; two wires side by side are two."""
        cell = Cell("pair")
        cell.add("m1", Rect(0, 0, 10000, 400), "a")
        cell.add("m1", Rect(0, 1000, 10000, 1400), "a")
        network = networks(cell, TECH)["a"]
        across = [k for k, s in enumerate(network.sections) if s.axis == "x"]
        found = _wires(network, across)
        self.assertEqual(len(found), 2)
        spans = sorted(
            sorted({(network.sections[k].low, network.sections[k].high) for k in wire})
            for wire in found
        )
        self.assertEqual(spans, [[(0, 400)], [(1000, 1400)]])

    def test_whether_metal_covers_a_rectangle(self) -> None:
        rects = [Rect(0, 0, 1000, 200), Rect(1000, 0, 2000, 200)]
        index = Index()
        for k, rect in enumerate(rects):
            index.add(k, rect)
        self.assertTrue(_covered(rects, index, "x", 500, 1500, 0, 200))
        self.assertTrue(_covered(rects, index, "y", 0, 200, 500, 1500))
        self.assertFalse(_covered(rects, index, "x", 500, 1500, 0, 300))
        gapped = [Rect(0, 0, 900, 200), Rect(1100, 0, 2000, 200)]
        index = Index()
        for k, rect in enumerate(gapped):
            index.add(k, rect)
        self.assertFalse(_covered(gapped, index, "x", 500, 1500, 0, 200))


if __name__ == "__main__":
    unittest.main()
