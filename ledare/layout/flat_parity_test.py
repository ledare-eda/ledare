"""The flattening's parity with extraction.py's `_flat` on fixtures that gdstk
writes, each a way that a layout places, turns, arrays, labels and fills its
cells; and what the Rust refuses where gdstk read what no layout that Ledare
draws has."""

from __future__ import annotations

import math
import tempfile
import unittest
from collections.abc import Callable
from pathlib import Path

import gdstk

from ledare.layout import flat_parity
from ledare.pdk import pdk as pdk_lib

_PDK = "gf180mcuD"


def _layers() -> tuple[
    tuple[int, int], tuple[int, int], tuple[int, int], tuple[int, int]
]:
    """A pin layer, a drawn conductor, a fill layer that extraction reads as
    a conductor, and a fill mark, of the PDK's."""
    descriptor = pdk_lib.load(_PDK).descriptor
    pin = next(layer for layer in descriptor.layout.layers if layer.HasField("pin"))
    fill = next(f for f in descriptor.verification.fill.layers if f.extracted_as)
    mark = descriptor.verification.fill.marks[0]
    return (
        (pin.pin.layer, pin.pin.datatype),
        (pin.gds.layer, pin.gds.datatype),
        (fill.gds.layer, fill.gds.datatype),
        (mark.gds.layer, mark.gds.datatype),
    )


def _named(reference: gdstk.Reference, name: str) -> gdstk.Reference:
    reference.set_gds_property(61, name)
    return reference


def _net(label: gdstk.Label) -> gdstk.Label:
    label.set_gds_property(1, "net")
    return label


def _block() -> gdstk.Library:
    """A layout as Ledare draws and fills one: blocks placed turned,
    reflected and arrayed, named and not, their pins' shapes and labels and
    their nets' labels, a label turned and magnified, properties on
    polygons, and its own fill cell of squares and marks."""
    (pl, pd), (ml, md), (fl, fd), (kl, kd) = _layers()
    library = gdstk.Library("block", unit=1e-6, precision=1e-9)
    leaf = library.new_cell("leaf")
    leaf.add(gdstk.rectangle((0, 0), (0.4, 0.2), layer=ml, datatype=md))
    leaf.add(gdstk.rectangle((0.1, 0.05), (0.2, 0.15), layer=pl, datatype=pd))
    leaf.add(gdstk.Label("g", (0.15, 0.1), layer=pl))
    leaf.add(_net(gdstk.Label("inner", (0.3, 0.1), layer=ml, rotation=math.pi / 2)))
    shaped = gdstk.Polygon([(0, 0), (0.3, 0), (0.3, 0.1), (0.1, 0.3)], layer=ml)
    shaped.set_gds_property(7, "seven")
    shaped.set_gds_property(3, "odd")
    leaf.add(shaped)
    pair = library.new_cell("pair")
    pair.add(gdstk.rectangle((-0.5, -0.5), (2, 2), layer=ml, datatype=md))
    pair.add(_named(gdstk.Reference(leaf, (0, 0)), "1"))
    pair.add(
        _named(gdstk.Reference(leaf, (1, 0), rotation=math.pi, x_reflection=True), "2")
    )
    pair.add(gdstk.Reference(leaf, (0, 1), columns=3, rows=2, spacing=(0.5, 0.25)))
    regular = gdstk.Reference(leaf, (3, 3), rotation=math.pi / 2)
    regular.repetition = gdstk.Repetition(2, 2, v1=(0, 0.6), v2=(-0.7, 0))
    pair.add(regular)
    # Turned, its steps along its turned axes, so that gdstk writes an
    # array, and its columns' end at y 0 and its rows' at x 0, off its
    # origin: gdstk reads it as regular, each step as written, where it
    # would read an unturned one's steps as none.
    axes = gdstk.Reference(leaf, (0.02, 0.02), rotation=math.pi / 2)
    axes.repetition = gdstk.Repetition(2, 2, v1=(0, -0.01), v2=(-0.01, 0))
    pair.add(axes)
    pair.add(_net(gdstk.Label("mid", (1, 1), layer=ml)))
    pair.add(gdstk.Label("a", (0.15, 0.1), layer=pl))
    top = library.new_cell("top")
    top.add(gdstk.rectangle((0, 0), (10, 10), layer=ml, datatype=md))
    top.add(gdstk.Label("out", (5, 5), layer=pl, magnification=2, rotation=math.pi / 2))
    top.add(_net(gdstk.Label("vdd", (1, 9), layer=ml, x_reflection=True)))
    top.add(_named(gdstk.Reference(pair, (2, 2), rotation=math.pi / 2), "P"))
    top.add(
        _named(
            gdstk.Reference(pair, (6, 2), rotation=1.5 * math.pi, x_reflection=True),
            "Q",
        )
    )
    top.add(_named(gdstk.Reference(leaf, (8, 8)), "L"))
    fill = library.new_cell("top_fill")
    for k in range(4):
        fill.add(gdstk.rectangle((k, 0), (k + 0.5, 0.5), layer=fl, datatype=fd))
    fill.add(gdstk.rectangle((0, 0), (10, 10), layer=kl, datatype=kd))
    top.add(gdstk.Reference(fill))
    return library


def _two_tops() -> gdstk.Library:
    library = gdstk.Library("two", unit=1e-6, precision=1e-9)
    library.new_cell("one")
    library.new_cell("other")
    return library


def _leaf(library: gdstk.Library, name: str = "leaf") -> gdstk.Cell:
    """A cell of a polygon, a pin and a net, as `_block`'s leaf is."""
    cell = library.new_cell(name)
    cell.add(gdstk.rectangle((0, 0), (0.027, 0.013), layer=1))
    cell.add(gdstk.Label("pin", (0.01, 0.01), layer=1))
    cell.add(_net(gdstk.Label("net", (0.011, 0.012), layer=1, rotation=0.123)))
    return cell


def _drift() -> gdstk.Library:
    """A way down of 4,550 placements, the innermost first: 1,075 of 2,000,000
    µm along x, 2,400 of 0.023 µm, and 1,075 of -2,000,000 µm, whose
    translations gdstk sums in floating point, which their integers' sum
    rounds otherwise (!1490's review)."""
    library = gdstk.Library("drift", unit=1e-6, precision=1e-9)
    cell = _leaf(library)
    for index, pitch in enumerate([2e6] * 1075 + [0.023] * 2400 + [-2e6] * 1075):
        parent = library.new_cell(f"c{index}")
        parent.add(gdstk.Reference(cell, (pitch, 0)))
        cell = parent
    return library


def _placed_otherwise() -> gdstk.Library:
    """Placements that Ledare doesn't write, which gdstk placed by its
    floating point: magnified, turned off the quarters, arrayed at a pitch
    of a fraction of a unit; and a cycle outside the top's tree, which
    neither reads."""
    library = gdstk.Library("otherwise", unit=1e-6, precision=1e-9)
    leaf = _leaf(library)
    top = library.new_cell("top")
    top.add(_named(gdstk.Reference(leaf, (1, 1), magnification=2), "M"))
    top.add(_named(gdstk.Reference(leaf, (2, 2), rotation=0.3, x_reflection=True), "T"))
    top.add(gdstk.Reference(leaf, (3, 3), columns=3, rows=2, spacing=(0.0013333, 0.07)))
    a, b = library.new_cell("a"), library.new_cell("b")
    a.add(gdstk.Reference(b))
    b.add(gdstk.Reference(a))
    return library


def _records(data: bytes) -> list[tuple[int, int, int]]:
    """Each record of the GDS `data`: its offset, its length and its type."""
    found, at = [], 0
    while at + 4 <= len(data):
        length, kind = int.from_bytes(data[at : at + 2], "big"), data[at + 2]
        found.append((at, length, kind))
        if length < 4 or kind == 0x04:
            break
        at += length
    return found


def _patched(data: bytes, kind: int, payload: bytes, after: int | None = None) -> bytes:
    """`data` with the payload of its first record of the type `kind`, after
    the first of the type `after` where it is given, replaced by `payload`,
    of its length."""
    records = _records(data)
    start = 0
    if after is not None:
        start = next(at for at, _, k in records if k == after)
    at, length = next(
        (at, length) for at, length, k in records if k == kind and at > start
    )
    assert length - 4 == len(payload), (length, len(payload))
    return data[: at + 4] + payload + data[at + length :]


def _rectangular(data: bytes) -> bytes:
    """`data`, of `_rectangular_array`, its array's ends where gdstk reads
    an unturned array as rectangular: its columns' end at y 0, its rows' at
    x 0, its origin at (20, 20) nm."""
    ends = (20, 20, 40, 0, 0, 40)
    return _patched(
        data, 0x10, b"".join(v.to_bytes(4, "big", signed=True) for v in ends), 0x0B
    )


def _rectangular_array() -> gdstk.Library:
    library = gdstk.Library("rectangular", unit=1e-6, precision=1e-9)
    leaf = _leaf(library)
    top = library.new_cell("top")
    top.add(
        gdstk.Reference(leaf, (0.02, 0.02), columns=2, rows=2, spacing=(0.01, 0.01))
    )
    return library


def _deep_named(levels: int) -> gdstk.Library:
    """`levels` blocks, each placing the next by an instance's name, each
    with a net's label."""
    library = gdstk.Library("named", unit=1e-6, precision=1e-9)
    cell = _leaf(library)
    for index in range(levels):
        parent = library.new_cell(f"c{index}")
        parent.add(_named(gdstk.Reference(cell, (0.001, 0)), "1"))
        parent.add(_net(gdstk.Label("n", (0, 0), layer=1)))
        cell = parent
    return library


class ParityTest(unittest.TestCase):
    def _compare(
        self,
        make: Callable[[], gdstk.Library],
        patch: Callable[[bytes], bytes] = lambda data: data,
    ) -> list[str]:
        with tempfile.TemporaryDirectory() as work:
            gds = Path(work) / "cells.gds"
            make().write_gds(str(gds))
            gds.write_bytes(patch(gds.read_bytes()))
            return flat_parity.compare(gds, _PDK)

    def test_a_filled_block_is_the_same_bytes_both_ways(self) -> None:
        self.assertEqual(self._compare(_block), [])

    def test_translations_sum_as_gdstk_sums_them(self) -> None:
        self.assertEqual(self._compare(_drift), [])

    def test_placements_that_ledare_doesnt_write_are_gdstks(self) -> None:
        self.assertEqual(self._compare(_placed_otherwise), [])

    def test_an_unturned_array_whose_ends_are_on_the_axes_is_rectangular(self) -> None:
        self.assertEqual(self._compare(_rectangular_array, _rectangular), [])

    def test_two_top_cells_are_the_same_tool_error_but_no_parity(self) -> None:
        with tempfile.TemporaryDirectory() as work:
            gds = Path(work) / "cells.gds"
            _two_tops().write_gds(str(gds))
            words = f"ToolError: {gds} must have one top cell, not 2"
            for nets in (False, True):
                self.assertEqual(
                    flat_parity.python_flat(gds, Path(work) / "py", nets, _PDK), words
                )
                self.assertEqual(
                    flat_parity.rust_flat(gds, Path(work) / "rs", nets, _PDK), words
                )
            # Failures alike are a difference: parity is bytes written.
            self.assertEqual(len(flat_parity.compare(gds, _PDK)), 2)

    def test_where_python_recursed_too_deep_the_walk_writes(self) -> None:
        # `_labels_inside` recursed a frame a named level, past Python's
        # limit at 1,200 levels; the walk has no limit of its own.
        with tempfile.TemporaryDirectory() as work:
            gds = Path(work) / "cells.gds"
            _deep_named(1200).write_gds(str(gds))
            with self.assertRaises(RecursionError):
                flat_parity.python_flat(gds, Path(work) / "py", True, _PDK)
            found = flat_parity.rust_flat(gds, Path(work) / "rs", True, _PDK)
            self.assertIsInstance(found, bytes)


class RefusedTest(unittest.TestCase):
    def _refused(
        self,
        top: Callable[[gdstk.Library, gdstk.Cell], object],
        patch: Callable[[bytes], bytes] = lambda data: data,
    ) -> str:
        library = gdstk.Library("refused", unit=1e-6, precision=1e-9)
        cell = library.new_cell("top")
        top(library, cell)
        with tempfile.TemporaryDirectory() as work:
            gds = Path(work) / "cells.gds"
            # Every polygon whole, as gdstk would cut one of more vertices
            # than 199 when it wrote it.
            library.write_gds(str(gds), max_points=0)
            gds.write_bytes(patch(gds.read_bytes()))
            # What gdstk reads, Python flattens.
            self.assertIsInstance(
                flat_parity.python_flat(gds, Path(work) / "py", False, _PDK), bytes
            )
            found = flat_parity.rust_flat(gds, Path(work) / "rs", False, _PDK)
        self.assertIsInstance(found, str)
        assert isinstance(found, str)
        return found

    def test_a_path(self) -> None:
        self.assertIn(
            "holds a path",
            self._refused(
                lambda _, top: top.add(
                    gdstk.FlexPath([(0, 0), (1, 0)], 0.1, layer=1, simple_path=True)
                )
            ),
        )

    def test_a_polygon_that_gdstk_cuts(self) -> None:
        points = [(math.cos(k / 50), math.sin(k / 50)) for k in range(250)]
        self.assertIn(
            "250 vertices",
            self._refused(lambda _, top: top.add(gdstk.Polygon(points, layer=1))),
        )

    def test_a_property_padded_with_two_nuls(self) -> None:
        def top(_: gdstk.Library, cell: gdstk.Cell) -> None:
            polygon = gdstk.rectangle((0, 0), (1, 1), layer=1)
            polygon.set_gds_property(7, "ABCD")
            cell.add(polygon)

        # "AB" and two NULs, which gdstk keeps.
        self.assertIn(
            "padded with more than one NUL",
            self._refused(top, lambda data: _patched(data, 0x2C, b"AB\0\0")),
        )

    def test_an_absolute_angle(self) -> None:
        def top(library: gdstk.Library, cell: gdstk.Cell) -> None:
            cell.add(gdstk.Reference(library.new_cell("a"), rotation=math.pi / 2))

        # Its STRANS's absolute angle's bit, which gdstk warned of.
        self.assertIn(
            "has an absolute magnification or angle",
            self._refused(top, lambda data: _patched(data, 0x1A, b"\x00\x02")),
        )

    def test_a_magnification_that_isnt_a_normalized_real(self) -> None:
        def top(_: gdstk.Library, cell: gdstk.Cell) -> None:
            cell.add(gdstk.Label("n", (0, 0), layer=1, magnification=2))

        self.assertIn(
            "which isn't a normalized real",
            self._refused(top, lambda data: _patched(data, 0x1B, bytes(7) + b"\x01")),
        )


if __name__ == "__main__":
    unittest.main()
