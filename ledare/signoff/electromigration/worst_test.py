"""Tests worst.py: the worst of each cross-section and cut kept, the first
of those as near, and reported by layer, a wire a straight run of
cross-sections."""

from __future__ import annotations

import math
import unittest
from typing import Any

import numpy as np

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.layout.indexing import Index
from ledare.signoff.electromigration import electromigration_report_pb2, ties
from ledare.signoff.electromigration.at import At
from ledare.signoff.electromigration.network import networks
from ledare.signoff.electromigration.testing import TECH, TT, contacted, wired
from ledare.signoff.electromigration.worst import (
    Names,
    Worst,
    _covered,
    _first_named,
    _first_worst,
    _judged,
    layers,
    record,
    wires,
)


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


def _names(*records: list[list[float]]) -> tuple[Worst, list[int | None]]:
    """What is kept of a row each, over the limit of 2, after `records`, a
    column of each a state, and which state names each row."""
    rows = len(records[0])
    worst = _empty(rows, 0)
    count = 0
    for values in records:
        columns = len(values[0])
        record(
            worst,
            np.array(values),
            np.zeros((0, columns)),
            np.full((rows, 1), 2.0),
            np.zeros((0, 1)),
            _by(*(str(count + c) for c in range(columns))),
        )
        count += columns
    zero = worst.section_names.zero()
    named = [
        worst.section_names.named(
            k, zero, bool(worst.section_limit[k] > 0 and worst.section_key[k] > 1)
        )
        for k in range(rows)
    ]
    return worst, [None if n is None else n.by for n in named]


class TiesTest(unittest.TestCase):
    """What a row's name is, apart from what is judged: the first of its
    figures tied with its most (`ties.TIES`) of its judged verdict, chosen
    once every figure is in, or its first where it carries only its net's
    rounding (`ties.NOISE`)."""

    def test_rounding_names_the_first_and_judges_as_before(self) -> None:
        """A state larger by a solver's rounding, 5e-8 of its figure, names
        no other state than the first, either way; what is judged is as it
        was, the larger beyond 1e-9 of itself."""
        for later in (1.0 + 5e-8, 1.0 - 5e-8):
            worst, named = _names([[1.0, later]])
            self.assertEqual(named, [0], later)
            self.assertEqual(worst.section_by.tolist(), [1 if later > 1 else 0])

    def test_a_gap_of_five_parts_per_million_is_no_tie(self) -> None:
        """A tie is 1e-6 of the larger: 5 ppm apart, the larger names; 0.5
        ppm apart, the first. At a tie of 1e-3 both would be tied."""
        _, named = _names([[0.5, 0.5 * (1 + 5e-6)], [0.5, 0.5 * (1 + 5e-7)]])
        self.assertEqual(named, [1, 0])

    def test_a_row_of_rounding_names_its_first(self) -> None:
        """A row whose figures are all within 1e-7 of its net's largest of
        nought names its first, whichever the rounding makes the larger."""
        _, named = _names([[1.0, 1.0], [3e-15, 9e-15]])
        self.assertEqual(named, [0, 0])
        _, named = _names([[1.0, 1.0], [3e-8, 9e-8]])
        self.assertEqual(named, [0, 0])

    def test_a_figure_above_the_floor_of_rounding_ties_with_none_within_it(
        self,
    ) -> None:
        """On a net whose largest is 10^6, the floor of its rounding is 0.1:
        0.01 and 0.9, real currents 90 times apart, aren't tied, and the
        larger names the row, as does 0.5 after nought; at a floor of 1e-6
        of the largest, 1, they were, and the first named it."""
        _, named = _names([[1e6, 1e6], [0.01, 0.9], [0.0, 0.5], [0.01, 0.09]])
        self.assertEqual(named, [0, 1, 1, 0])

    def test_a_row_is_named_by_a_state_of_its_verdict(self) -> None:
        """A row judged over its limit at 1.00000005 of it is named by that
        state, not by an earlier tied one at 0.99999995, under it; and a row
        judged under it by the earlier, though a later tied one is over it
        within the judgment's 1e-9."""
        worst, named = _names([[2 * (1 - 5e-8), 2 * (1 + 5e-8)]])
        self.assertEqual((worst.section_by.tolist(), named), ([1], [1]))
        worst, named = _names([[2 * (1 - 1e-10), 2 * (1 + 4e-10)]])
        self.assertEqual((worst.section_by.tolist(), named), ([0], [0]))
        worst, named = _names([[2 * (1 + 4e-10), 2 * (1 - 1e-10)]])
        self.assertEqual((worst.section_by.tolist(), named), ([0], [0]))

    def test_the_name_is_chosen_once_every_figure_is_in(self) -> None:
        """A figure tied with a later most names it, though it wasn't tied
        with the most when it came; and one no longer tied with the final
        most doesn't, though it was the first tied with an earlier most."""
        _, named = _names([[1.0]], [[1.0 + 5e-7]], [[1.0 + 1.4e-6]])
        self.assertEqual(named, [1])

    def test_a_named_place_is_of_its_verdict(self) -> None:
        """Of places tied with the judged one, the first of its verdict,
        over its limit or not, names it: an earlier place under the limit
        doesn't name one over it, however near."""
        key = np.array([1.0 - 5e-8, 1.0 + 5e-8, 1.0 + 6e-8])
        limit = np.ones(3)
        judged = _first_worst([0, 1, 2], key, limit)
        self.assertEqual(judged, 2)
        self.assertEqual(_first_named([0, 1, 2], judged, key, key, limit, 0.0), 1)
        under = np.array([0.9, 0.9 + 5e-8, 0.9 + 6e-8])
        judged = _first_worst([0, 1, 2], under, limit)
        self.assertEqual(_first_named([0, 1, 2], judged, under, under, limit, 0.0), 0)

    def test_the_judged_figures_are_given_where_they_differ(self) -> None:
        wire = electromigration_report_pb2.WireCurrent(
            value_ma=1.2, limit_ma=1.0, ratio=1.2
        )
        _judged(wire, 1.2, 1.0)
        self.assertFalse(wire.HasField("judged_value_ma"))
        _judged(wire, 1.2000003, 1.0)
        self.assertEqual(
            (wire.judged_value_ma, wire.judged_limit_ma, wire.judged_ratio),
            (1.2000003, 1.0, 1.2000003),
        )

    def test_the_order_of_places(self) -> None:
        """From the largest down, each next the first by position of those
        tied with the largest left; a figure that isn't finite ties only
        with itself."""
        value = [0.5, 1.0 - 5e-8, 1.0, 0.9, 0.5 + 5e-8, 0.2, float("inf")]
        self.assertEqual(ties.ordered(range(6), value, 0.0), [1, 2, 3, 0, 4, 5])
        self.assertEqual(ties.ordered([6, 2, 1], value, 0.0), [6, 1, 2])
        self.assertEqual(ties.ordered([], value, 0.0), [])
        self.assertTrue(ties.tied(1e-15, 3e-15, 1e-12))
        self.assertFalse(ties.tied(float("nan"), float("nan"), 1.0))

    def test_a_nan_is_ordered_as_base_ordered_it(self) -> None:
        """A NaN, which orders against none, lists as base's sort listed it,
        from the largest down where it can compare, else in the order given:
        no position is left out, where the ties' heap found none tied with
        a NaN."""
        nan = float("nan")
        for value in ([nan, 0.9], [0.9, nan], [0.5, nan, 0.9], [nan, nan]):
            ks = list(range(len(value)))
            with self.subTest(value):
                self.assertEqual(
                    ties.ordered(ks, value, 0.0),
                    sorted(ks, key=lambda k: -value[k]),
                )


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
        found = wires(network, across)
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


class ContractTest(unittest.TestCase):
    """What the worst's crate takes, held before anything is kept: where
    the Python's raise is cheap to give, its; else a ValueError that names
    the crate's contract, never another result."""

    def _record(self, worst: Worst, value: np.ndarray, limits: np.ndarray) -> None:
        record(
            worst,
            value,
            np.zeros((0, value.shape[1])),
            limits,
            np.zeros((0, 1)),
            _by(*(str(c) for c in range(value.shape[1]))),
        )

    def test_kept_figures_that_share_memory_are_refused(self) -> None:
        """Kept vectors that overlap, or figures that are a kept vector's
        view, are refused, unkept: the Python kept them in its order of
        writes, which another order would change."""
        worst = _empty(2, 0)
        backing = np.full(3, -1.0)
        worst.section_key, worst.section_value = backing[1:], backing[:2]
        with self.assertRaisesRegex(ValueError, "share no memory"):
            self._record(worst, np.array([[2.0], [0.0]]), np.ones((2, 1)))
        np.testing.assert_array_equal(backing, [-1.0, -1.0, -1.0])
        worst = _empty(1, 0)
        worst.section_limit[0] = 4.0
        with self.assertRaisesRegex(ValueError, "share no memory"):
            self._record(worst, np.array([[2.0]]), worst.section_limit.reshape(1, 1))
        self.assertEqual(worst.section_key.tolist(), [-1.0])

    def test_figures_of_no_column_and_limits_of_none(self) -> None:
        """A row of figures of no column is NumPy's ValueError, rows of none
        nothing; limits of no column the Python's ZeroDivisionError."""
        worst = _empty(1, 0)
        with self.assertRaisesRegex(
            ValueError,
            "^zero-size array to reduction operation maximum which has no identity$",
        ):
            self._record(worst, np.zeros((1, 0)), np.ones((1, 1)))
        self._record(_empty(0, 0), np.zeros((0, 0)), np.ones((0, 1)))
        with self.assertRaisesRegex(ZeroDivisionError, "modulo by zero"):
            self._record(worst, np.ones((1, 1)), np.zeros((1, 0)))
        self.assertEqual(worst.section_key.tolist(), [-1.0])

    def test_other_kinds_are_refused_unkept(self) -> None:
        """Figures of another type than float64, whose arithmetic NumPy did
        in their own, kept vectors strided, of another type or read-only,
        are refused before anything is kept, as the Python kept the key and
        the value before it met a read-only limit."""
        for change in (
            lambda w: setattr(w, "section_value", np.zeros(4)[::2]),
            lambda w: setattr(w, "section_key", w.section_key.astype(np.float32)),
            lambda w: setattr(w, "section_by", w.section_by.astype(np.int32)),
            lambda w: w.section_limit.setflags(write=False),
        ):
            worst = _empty(2, 0)
            change(worst)
            with (
                self.subTest(change),
                self.assertRaisesRegex(ValueError, "contract|takes"),
            ):
                self._record(worst, np.array([[2.0], [3.0]]), np.ones((2, 1)))
            self.assertEqual(worst.section_key.tolist(), [-1.0, -1.0])
        for kind in (np.float32, np.float16):
            with self.subTest(kind), self.assertRaisesRegex(ValueError, "float64"):
                self._record(
                    _empty(1, 0), np.array([[1.0, 2.0]], kind), np.ones((1, 1), kind)
                )

    def test_rows_of_the_names(self) -> None:
        """A name's rows are int64, each given once, 0 or more: a row past
        the last is NumPy's IndexError; -1, which NumPy read as the last, a
        row given twice, a float or an int32 are refused."""
        figures = np.array([[2.0]])
        names = Names(1)
        with self.assertRaisesRegex(
            IndexError, "^index 1 is out of bounds for axis 0 with size 1$"
        ):
            names.add(np.array([1]), figures, figures, np.zeros((1, 1)), 0)
        # Of kinds that the signature refuses, given anyway.
        wrong: tuple[Any, ...] = (
            np.array([-1]),
            np.array([0.9]),
            np.array([0], np.int32),
        )
        for rows in wrong:
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                names.add(rows, figures, figures, np.zeros((1, 1)), 0)
        twice = np.array([[2.0], [1.0]])
        with self.assertRaisesRegex(ValueError, "once"):
            names.add(np.array([0, 0]), twice, twice, np.zeros((2, 1)), 0)
        self.assertIsNone(names.named(0, 0.0, False))

    def test_names_of_a_size(self) -> None:
        """Negative names are NumPy's ValueError, as are names past its
        bound on an array's bytes; those within it too many to hold its
        MemoryError; each before anything is made."""
        with self.assertRaisesRegex(
            ValueError, "^negative dimensions are not allowed$"
        ):
            Names(-1)
        with self.assertRaisesRegex(ValueError, "^array is too big;"):
            Names(2**62)
        with self.assertRaisesRegex(MemoryError, "^Unable to allocate 8.00 EiB"):
            Names(2**60 - 1)

    def test_columns_past_an_int64(self) -> None:
        """Columns past what an int64 names from the first are refused,
        where NumPy's wrapped and named none."""
        names = Names(1)
        figures = np.array([[np.nan, 1.0]])
        with self.assertRaisesRegex(ValueError, "int64"):
            names.add(np.array([0]), figures, figures, np.zeros((1, 2)), 2**63 - 1)
        self.assertIsNone(names.named(0, 0.0, False))

    def test_both_kinds_are_held_before_either_is_kept(self) -> None:
        """The cross-sections and the cuts are held to the contract whole
        before either is kept or the worst's states extended: an unaligned
        cut vector, names of the cuts of fewer rows, NumPy's IndexError, and
        a cut vector sharing a cross-section's memory."""

        def unaligned(worst: Worst) -> None:
            worst.cut_key = np.frombuffer(bytearray(9), np.float64, count=1, offset=1)

        def fewer(worst: Worst) -> None:
            worst.cut_names = Names(0)

        def shared(worst: Worst) -> None:
            worst.cut_key = worst.section_key

        for change, error, words in (
            (unaligned, ValueError, "aligned"),
            (fewer, IndexError, "^index 0 is out of bounds for axis 0 with size 0$"),
            (shared, ValueError, "share no memory"),
        ):
            worst = _empty(1, 1)
            change(worst)
            with self.subTest(words):
                with self.assertRaisesRegex(error, words):
                    record(
                        worst,
                        np.array([[2.0]]),
                        np.array([[3.0]]),
                        np.ones((1, 1)),
                        np.ones((1, 1)),
                        _by("s"),
                    )
                self.assertEqual(worst.section_key.tolist(), [-1.0])
                self.assertEqual(worst.by, [])

    def test_the_floor_keeps_a_nan_s_payload(self) -> None:
        payload = np.array([0x7FF8000000000042], np.uint64).view(np.float64)
        names = Names(1)
        names.add(
            np.array([0]), np.array([[2.0]]), payload.reshape(1, 1), np.zeros((1, 1)), 0
        )
        self.assertEqual(
            np.array([names.zero()]).view(np.uint64)[0], 0x7FF8000000000042
        )


if __name__ == "__main__":
    unittest.main()
