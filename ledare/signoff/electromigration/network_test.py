"""Tests network.py's binding of the crate's networks: their arrays are
NumPy's views of the crate's memory, as the Python's arrays were. The
networks themselves, on cells of their own on gf180mcuD, are the crate's
network_cases_tests.rs's (network_test.py's cases until the network's
second tests-move MR); this goes with the binding."""

from __future__ import annotations

import gc
import unittest
import weakref

import numpy as np

from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.signoff.electromigration.network import networks
from ledare.signoff.electromigration.testing import TECH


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
