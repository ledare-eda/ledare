"""Tests building cells, their hierarchy, and their data form."""

from __future__ import annotations

import unittest

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, turned
from ledare.layout.cell import (
    Cell,
    CellError,
    Edge,
    EndPadOutcome,
    G13Line,
    G13Outcome,
    GapsAlikeStatement,
    OpenLayersStatement,
    Pin,
    RelaxationStatement,
    Shape,
    TurnedDeviceRecord,
    from_library,
)
from ledare.layout.geometry import Rect, Transform
from ledare.pdk import pdk as pdk_lib


def _leaf(name: str = "leaf", width: int = 100) -> Cell:
    """A finished cell with a shape on "m1" of net a, a well, and a pin."""
    cell = Cell(name)
    cell.add("m1", Rect(0, 0, width, 50), "a")
    cell.add("nwell", Rect(-10, -10, 20, 20))
    cell.pin("a", "m1", Rect(0, 0, 20, 50))
    cell.freeze()
    return cell


def _hierarchy() -> tuple[Cell, Cell, Cell]:
    """top places mid twice, and mid places leaf once."""
    leaf = _leaf()
    mid = Cell("mid")
    mid.add("m2", Rect(0, 0, 10, 10), "b")
    mid.place("X3", leaf).orient(90).move(1000, 0)
    mid.pin("b", "m2", Rect(0, 0, 10, 10))
    mid.freeze()
    top = Cell("top")
    top.add("m3", Rect(5, 5, 15, 15), "c")
    top.place("X1", mid).move(0, 5000)
    top.place("X2", mid).orient(180, mirror=True).move(-300, 0)
    top.pin("c", "m3", Rect(5, 5, 15, 15))
    top.freeze()
    return top, mid, leaf


class BuildingTest(unittest.TestCase):
    def test_a_finished_cell_cant_change(self) -> None:
        cell = Cell("a")
        shape = cell.add("m1", Rect(0, 0, 10, 10), "n")
        self.assertEqual(shape, Shape("m1", Rect(0, 0, 10, 10), "n"))
        instance = cell.place("X1", _leaf())
        self.assertFalse(cell.frozen)
        cell.freeze()
        self.assertTrue(cell.frozen)
        changes = {
            "add": lambda: cell.add("m1", Rect(0, 0, 1, 1)),
            "place": lambda: cell.place("X2", _leaf()),
            "pin": lambda: cell.pin("n", "m1", Rect(0, 0, 1, 1)),
            "move": lambda: instance.move(1, 1),
            "orient": lambda: instance.orient(90),
            "place an instance": lambda: instance.place(left=0),
        }
        for name, change in changes.items():
            with self.subTest(name):
                with self.assertRaisesRegex(
                    CellError, "a is finished and can't change"
                ):
                    change()
        self.assertEqual(len(cell.shapes), 1)
        self.assertEqual(instance.transform, Transform())

    def test_placed_cells_must_be_finished(self) -> None:
        with self.assertRaisesRegex(CellError, "b must be finished before"):
            Cell("a").place("X1", Cell("b"))

    def test_instance_names_are_unique(self) -> None:
        cell = Cell("a")
        cell.place("X1", _leaf())
        with self.assertRaisesRegex(CellError, "a already has an instance X1"):
            cell.place("X1", _leaf("other"))

    def test_an_empty_cell_has_no_bbox(self) -> None:
        with self.assertRaisesRegex(CellError, "e is empty"):
            _ = Cell("e").bbox

    def test_bbox_includes_pins_and_instances(self) -> None:
        cell = Cell("a")
        cell.add("m1", Rect(0, 0, 10, 10), "n")
        cell.pin("n", "m2", Rect(-20, 0, -10, 10))
        self.assertEqual(cell.bbox, Rect(-20, 0, 10, 10))
        # The leaf's box is (-10, -10)-(100, 50).
        cell.place("X1", _leaf()).move(0, 1000)
        self.assertEqual(cell.bbox, Rect(-20, 0, 100, 1050))


class InstanceTest(unittest.TestCase):
    def setUp(self) -> None:
        self.cell = Cell("a")
        # The leaf's box is (-10, -10)-(100, 50).
        self.instance = self.cell.place("X1", _leaf())

    def test_move_adds_up(self) -> None:
        self.instance.move(10, 20).move(-5, 5)
        self.assertEqual(self.instance.transform, Transform(5, 25))
        self.assertEqual(self.instance.bbox, Rect(-5, 15, 105, 75))

    def test_orient_turns_about_the_cells_origin_and_keeps_the_position(self) -> None:
        self.instance.move(1000, 0).orient(90)
        self.assertEqual(self.instance.transform, Transform(1000, 0, 90))
        self.assertEqual(self.instance.bbox, Rect(950, -10, 1010, 100))
        # Orienting again replaces the orientation.
        self.instance.orient(0, mirror=True)
        self.assertEqual(self.instance.transform, Transform(1000, 0, 0, True))
        self.assertEqual(self.instance.bbox, Rect(990, -50, 1100, 10))

    def test_place_moves_the_bbox_edges(self) -> None:
        self.instance.place(left=0, bottom=0)
        self.assertEqual(self.instance.bbox, Rect(0, 0, 110, 60))
        self.instance.place(right=0, top=-100)
        self.assertEqual(self.instance.bbox, Rect(-110, -160, 0, -100))
        # Left and bottom win over right and top.
        self.instance.place(left=5, right=1000, bottom=5, top=1000)
        self.assertEqual(self.instance.bbox, Rect(5, 5, 115, 65))
        self.instance.orient(270).place(left=0, top=0)
        self.assertEqual(self.instance.bbox, Rect(0, -110, 60, 0))

    def test_pins_are_where_the_instance_is(self) -> None:
        self.instance.orient(180).move(500, 500)
        expected = Pin("a", "m1", Rect(480, 450, 500, 500))
        self.assertEqual(self.instance.pins(), [expected])
        self.assertEqual(self.instance.pins("a"), [expected])
        self.assertEqual(self.instance.pins("b"), [])
        self.assertEqual(self.instance.pin("a"), expected)

    def test_pin_needs_exactly_one(self) -> None:
        with self.assertRaisesRegex(CellError, r"X1 \(leaf\) has 0 pins of 'b'"):
            self.instance.pin("b")
        two = Cell("two")
        two.add("m1", Rect(0, 0, 10, 10), "a")
        two.pin("a", "m1", Rect(0, 0, 5, 5))
        two.pin("a", "m1", Rect(5, 5, 10, 10))
        two.freeze()
        with self.assertRaisesRegex(CellError, r"X2 \(two\) has 2 pins of 'a'"):
            self.cell.place("X2", two).pin("a")


class FlatTest(unittest.TestCase):
    def test_shapes_with_their_paths_two_levels_down(self) -> None:
        top, mid, leaf = _hierarchy()
        flat = list(top.flat())
        self.assertEqual(len(flat), 1 + 2 * (1 + 2))
        by_path: dict[str, list[Shape]] = {}
        for path, shape in flat:
            by_path.setdefault(path, []).append(shape)
        self.assertEqual(sorted(by_path), ["", "X1", "X1/X3", "X2", "X2/X3"])
        self.assertEqual(by_path[""], top.shapes)
        x3 = mid.instances[0].transform
        for name in ("X1", "X2"):
            outer = next(i for i in top.instances if i.name == name).transform
            with self.subTest(name):
                self.assertEqual(
                    by_path[name], [s.transformed(outer) for s in mid.shapes]
                )
                self.assertEqual(
                    by_path[f"{name}/X3"],
                    [s.transformed(x3.then(outer)) for s in leaf.shapes],
                )
        # By hand: the leaf's "m1" (0, 0)-(100, 50) turned 90 degrees and
        # moved to (1000, 0) in mid, then moved up 5000 in X1.
        self.assertIn(Shape("m1", Rect(950, 5000, 1000, 5100), "a"), by_path["X1/X3"])

    def test_the_cells_placed_at_every_level(self) -> None:
        leaf = Cell("leaf")
        leaf.add("m1", Rect(0, 0, 100, 100), "a")
        leaf.freeze()
        middle = Cell("middle")
        middle.place("X3", leaf)
        middle.freeze()
        top = Cell("top")
        top.place("X1", middle)
        top.place("X2", leaf)
        top.freeze()
        self.assertEqual(
            [(path, cell.name) for path, cell in top.walk()],
            [("", "top"), ("X1", "middle"), ("X1/X3", "leaf"), ("X2", "leaf")],
        )

    def test_external_cells_have_no_known_shapes(self) -> None:
        top = Cell("top")
        top.add("m1", Rect(0, 0, 10, 10), "a")
        top.place(
            "X1", Cell.from_gds("ext", b"gds", [Pin("p", "m1", Rect(0, 0, 1, 1))])
        )
        self.assertEqual([path for path, _ in top.flat()], [""])


class ProtoTest(unittest.TestCase):
    def test_cell_as_data(self) -> None:
        top, _, _ = _hierarchy()
        proto = top.proto()
        self.assertEqual(proto.name, "top")
        geometry = proto.geometry
        self.assertEqual(
            list(geometry.shapes),
            [cell_pb2.Shape(layer="m3", net="c", rect=Rect(5, 5, 15, 15).proto())],
        )
        self.assertEqual(
            list(geometry.placements),
            [
                cell_pb2.Placement(name="X1", cell="mid", x=0, y=5000),
                cell_pb2.Placement(
                    name="X2", cell="mid", x=-300, y=0, rotation=180, mirror=True
                ),
            ],
        )
        self.assertEqual(
            list(geometry.pins),
            [cell_pb2.Pin(net="c", layer="m3", rect=Rect(5, 5, 15, 15).proto())],
        )

    def test_an_empty_cell_has_geometry(self) -> None:
        self.assertTrue(Cell("e").proto().HasField("geometry"))

    def test_dummies_as_data(self) -> None:
        """A cell reports the dummy transistors that its shapes draw,
        which its library keeps and gives back, and which its fingerprint
        counts; only a MOSFET can be one."""
        self.assertFalse(_leaf("plain").proto().geometry.dummies)
        cell = Cell("row")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        dummy = circuit_pb2.Device(
            name="dummy1",
            mosfet=circuit_pb2.Mosfet(d="y", g="vss", s="y", b="vss", fingers=2),
        )
        cell.dummy(dummy)
        with self.assertRaisesRegex(CellError, "dummy r1 of row is not a MOSFET"):
            cell.dummy(circuit_pb2.Device(name="r1"))
        cell.freeze()
        with self.assertRaisesRegex(CellError, "row is finished"):
            cell.dummy(dummy)
        self.assertEqual(list(cell.proto().geometry.dummies), [dummy])
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.dummies, [dummy])
        self.assertEqual(made.fingerprint(), cell.fingerprint())
        undummied = Cell("row")
        undummied.add("m1", Rect(0, 0, 10, 10), "y")
        undummied.freeze()
        self.assertNotEqual(undummied.fingerprint(), cell.fingerprint())

    def test_external_cell_as_data(self) -> None:
        pin = Pin("p", "m2", Rect(0, 0, 10, 10))
        proto = Cell.from_gds("ext", b"\x00\x02", [pin]).proto()
        self.assertEqual(proto.WhichOneof("body"), "external_gds")
        self.assertEqual(proto.external_gds.gds, b"\x00\x02")
        self.assertEqual(proto.external_gds.cell, "ext")
        self.assertEqual(
            list(proto.external_gds.pins),
            [cell_pb2.Pin(net="p", layer="m2", rect=pin.rect.proto())],
        )

    def test_library_has_every_cell_once_sorted(self) -> None:
        top, _, _ = _hierarchy()
        library = top.library("sky130A")
        self.assertEqual([c.name for c in library.cells], ["leaf", "mid", "top"])
        self.assertEqual(library.top, "top")
        self.assertEqual(library.pdk, "sky130A")

    def test_from_library_round_trip(self) -> None:
        top, _, _ = _hierarchy()
        external = Cell.from_gds("ext", b"gds", [Pin("p", "m1", Rect(0, 0, 4, 4))])
        outer = Cell("outer")
        outer.place("X1", top).orient(270).move(7, 9)
        outer.place("X2", external).move(-1000, 0)
        outer.freeze()
        library = outer.library("gf180mcuD")
        made = from_library(library)
        self.assertEqual(made.library("gf180mcuD"), library)
        self.assertTrue(made.frozen)
        # The cells are rebuilt once each, and are equal to the originals.
        x1 = made.instances[0]
        self.assertEqual(x1.transform, Transform(7, 9, 270))
        self.assertIs(x1.cell.instances[0].cell, x1.cell.instances[1].cell)
        self.assertEqual(x1.cell.fingerprint(), top.fingerprint())
        self.assertEqual(sorted(made.cells()), ["ext", "leaf", "mid", "outer", "top"])
        self.assertEqual(list(made.flat()), list(outer.flat()))
        ext = made.instances[1].cell
        self.assertEqual(ext.external, (b"gds", "ext"))
        self.assertEqual(ext.pins, external.pins)
        self.assertTrue(ext.frozen)

    def test_g13s_records_round_trip(self) -> None:
        """What G13 records in a cell: its statements, the rows' (the
        `least_spaces` that keep the rows at the least), its added strips,
        its check's findings, its width pass's outcomes and its end pads'."""
        line = Shape("m3", Rect(0, 0, 280, 2000), "clk")
        cut = Shape("via2", Rect(10, 10, 270, 270), "clk")
        cell = Cell("relaxed")
        cell.add(line.layer, line.rect, line.net, cell_pb2.Shape.GENERATED)
        cell.add("m3", Rect(280, 0, 310, 2000), "clk", relaxed_strip=True)
        cell.least_widths = [RelaxationStatement(("clk",), ("m3",), "measured")]
        cell.no_end_pads = [
            RelaxationStatement((), ("m2", "m3"), "coupling"),
            RelaxationStatement(("clk",), ("m3",), "facing ends", ("va", "vb")),
        ]
        cell.least_rows = [RelaxationStatement((), ("diff",), "pinned columns")]
        cell.gaps_alike = [
            GapsAlikeStatement((("a", "b", 600), ("c", "d", 600)), "images")
        ]
        cell.g13_lines = [G13Line(line, 310, 280, "outcome", "its mirror image")]
        cell.g13_outcomes = [G13Outcome(line, "a facing line wants the room")]
        cell.end_pad_outcomes = [
            EndPadOutcome(cut, "m2", False, "same-net notch spacing"),
            EndPadOutcome(cut, "m3", False, "", "coupling"),
        ]
        cell.freeze()
        made = from_library(cell.library("gf180mcuD"))
        self.assertEqual(made.shapes, cell.shapes)
        self.assertTrue(made.shapes[1].relaxed_strip)
        for field in (
            "least_widths",
            "no_end_pads",
            "least_rows",
            "gaps_alike",
            "g13_lines",
            "g13_outcomes",
            "end_pad_outcomes",
        ):
            with self.subTest(field=field):
                self.assertEqual(getattr(made, field), getattr(cell, field))
        self.assertEqual(made.library("gf180mcuD"), cell.library("gf180mcuD"))

    def test_abutting_edges_round_trip(self) -> None:
        """A cell records the edges where it abuts, each once and in the
        order top, bottom, left, right, and its library gives them back;
        a cell that abuts nowhere records none."""
        self.assertFalse(_leaf("plain").proto().geometry.abutting)
        cell = Cell("abutting")
        cell.add("m1", Rect(0, 0, 10, 10), "y")
        cell.abutting = frozenset({"right", "top"})
        cell.freeze()
        self.assertEqual(
            list(cell.proto().geometry.abutting),
            [circuit_pb2.Port.TOP, circuit_pb2.Port.RIGHT],
        )
        made = from_library(cell.library("sky130A"))
        self.assertEqual(made.abutting, {"top", "right"})
        self.assertEqual(made.library("sky130A"), cell.library("sky130A"))

    def test_an_unspecified_abutting_edge_is_refused(self) -> None:
        library = _leaf("leaf").library("sky130A")
        library.cells[0].geometry.abutting.append(circuit_pb2.Port.EDGE_UNSPECIFIED)
        with self.assertRaisesRegex(CellError, "leaf records that it abuts at no"):
            from_library(library)

    def test_from_library_needs_every_cell(self) -> None:
        top, _, _ = _hierarchy()
        library = top.library("sky130A")
        del library.cells[0]  # leaf
        with self.assertRaisesRegex(CellError, "the library has no cell leaf"):
            from_library(library)


class FingerprintTest(unittest.TestCase):
    def _cell(self, shapes: list[tuple[str, Rect, str]], child: Cell) -> Cell:
        cell = Cell("parent")
        for layer, rect, net in shapes:
            cell.add(layer, rect, net)
        cell.place("X1", child)
        cell.freeze()
        return cell

    def test_independent_of_the_order_of_shapes(self) -> None:
        shapes = [
            ("m1", Rect(0, 0, 10, 10), "a"),
            ("m2", Rect(0, 0, 10, 10), "a"),
            ("m1", Rect(20, 0, 30, 10), "b"),
        ]
        child = _leaf()
        self.assertEqual(
            self._cell(shapes, child).fingerprint(),
            self._cell(shapes[::-1], child).fingerprint(),
        )

    def test_depends_on_the_shapes_and_placements(self) -> None:
        shapes = [("m1", Rect(0, 0, 10, 10), "a")]
        child = _leaf()
        reference = self._cell(shapes, child).fingerprint()
        changed = [
            [("m1", Rect(0, 0, 10, 10), "b")],
            [("m2", Rect(0, 0, 10, 10), "a")],
            [("m1", Rect(0, 0, 10, 11), "a")],
        ]
        for other in changed:
            with self.subTest(other=other):
                self.assertNotEqual(self._cell(other, child).fingerprint(), reference)
        moved = Cell("parent")
        moved.add("m1", Rect(0, 0, 10, 10), "a")
        moved.place("X1", child).move(0, 5)
        self.assertNotEqual(moved.fingerprint(), reference)

    def test_source_does_not_change_cell_identity(self) -> None:
        first = Cell("same")
        first.add("m1", Rect(0, 0, 10, 10), "a", cell_pb2.Shape.BLOCK)
        second = Cell("same")
        second.add("m1", Rect(0, 0, 10, 10), "a", cell_pb2.Shape.GENERATED)
        self.assertEqual(first.fingerprint(), second.fingerprint())
        first.freeze()
        second.freeze()

        for children in ((first, second), (second, first)):
            top = Cell("top")
            top.place("X1", children[0])
            top.place("X2", children[1])
            top.freeze()
            self.assertEqual(set(top.cells()), {"top", "same"})
            leaf = next(
                cell for cell in top.library("test").cells if cell.name == "same"
            )
            self.assertEqual(leaf.geometry.shapes[0].source, cell_pb2.Shape.BLOCK)

    def test_depends_on_the_cells_placed(self) -> None:
        """Cells of one name with different shapes: the parents differ too,
        although their own data is the same."""
        shapes = [("m1", Rect(0, 0, 10, 10), "a")]
        narrow = self._cell(shapes, _leaf(width=100))
        wide = self._cell(shapes, _leaf(width=200))
        self.assertEqual(narrow.proto(), wide.proto())
        self.assertNotEqual(narrow.fingerprint(), wide.fingerprint())
        self.assertEqual(
            narrow.fingerprint(), self._cell(shapes, _leaf(width=100)).fingerprint()
        )


class CellsTest(unittest.TestCase):
    def test_equal_cells_of_one_name_are_one(self) -> None:
        top = Cell("top")
        first = top.place("X1", _leaf()).cell
        top.place("X2", _leaf())
        top.freeze()
        cells = top.cells()
        self.assertEqual(sorted(cells), ["leaf", "top"])
        self.assertIs(cells["leaf"], first)

    def test_different_cells_of_one_name_are_an_error(self) -> None:
        top = Cell("top")
        top.place("X1", _leaf(width=100))
        top.place("X2", _leaf(width=200))
        top.freeze()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.cells()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.library("sky130A")

    def test_cells_of_one_name_that_abut_differently_are_an_error(self) -> None:
        """A parent reads where a child abuts in its library, so two cells
        of one name and drawing that abut at different edges (at its top
        and nowhere, or at its top and at its bottom) are two cells,
        whichever the parent places first."""

        def leaf(abutting: frozenset[Edge]) -> Cell:
            cell = Cell("leaf")
            cell.add("m1", Rect(0, 0, 100, 50), "a")
            cell.abutting = abutting
            cell.freeze()
            return cell

        nowhere: frozenset[Edge] = frozenset()
        at_top: frozenset[Edge] = frozenset({"top"})
        at_bottom: frozenset[Edge] = frozenset({"bottom"})
        for first, second in (
            (nowhere, at_top),
            (at_top, nowhere),
            (at_top, at_bottom),
            (at_bottom, at_top),
        ):
            with self.subTest(first=sorted(first), second=sorted(second)):
                top = Cell("top")
                top.place("X1", leaf(first))
                top.place("X2", leaf(second))
                top.freeze()
                with self.assertRaisesRegex(
                    CellError, "two different cells are named leaf"
                ):
                    top.cells()
        self.assertEqual(leaf(at_top).fingerprint(), leaf(at_top).fingerprint())

    def test_cells_of_one_name_filled_differently_are_an_error(self) -> None:
        """Fill reads a placed cell's open layers and whether it is drawn
        top to bottom in its library, so two cells of one name and drawing
        that differ in either are two cells, whichever the parent places
        first; the reasons for leaving layers open aren't fill's, and two
        cells that differ only in them are one."""

        def leaf(
            open_layers: tuple[OpenLayersStatement, ...] = (),
            top_to_bottom: bool = False,
        ) -> Cell:
            cell = Cell("leaf")
            cell.add("m1", Rect(0, 0, 100, 50), "a")
            cell.open_layers = list(open_layers)
            cell.top_to_bottom = top_to_bottom
            cell.freeze()
            return cell

        m3 = OpenLayersStatement(("m3",), "a parent routes over it")
        m4 = OpenLayersStatement(("m4",), "a parent routes over it")
        pairs = {
            "open layers": (leaf(), leaf((m3,))),
            "other open layers": (leaf((m3,)), leaf((m4,))),
            "top to bottom": (leaf(), leaf(top_to_bottom=True)),
        }
        for what, (one, other) in pairs.items():
            for first, second in ((one, other), (other, one)):
                with self.subTest(what, first=first is one):
                    top = Cell("top")
                    top.place("X1", first)
                    top.place("X2", second)
                    top.freeze()
                    with self.assertRaisesRegex(
                        CellError, "two different cells are named leaf"
                    ):
                        top.cells()
        reworded = OpenLayersStatement(("m3",), "the strap's room")
        self.assertEqual(leaf((m3,)).fingerprint(), leaf((reworded,)).fingerprint())
        # A layer that two statements leave open is open once.
        self.assertEqual(leaf((m3,)).fingerprint(), leaf((m3, reworded)).fingerprint())
        self.assertEqual(
            leaf((m3, m4)).fingerprint(),
            leaf((OpenLayersStatement(("m4", "m3"), "both"),)).fingerprint(),
        )

    def test_cells_of_one_name_that_turn_devices_differently_are_an_error(
        self,
    ) -> None:
        """LVS's reference and the flat extraction read a placed cell's
        turned devices in its library, so two cells of one name and drawing
        that differ only in them, a device turned or not, turned the other
        way, or another of its units turned, are two cells, whichever the
        parent places first; two that record the same are one."""
        plates = (Rect(0, 0, 8000, 5000), Rect(0, 6000, 8000, 11000))

        def leaf(*records: TurnedDeviceRecord) -> Cell:
            cell = Cell("leaf")
            for plate in plates:
                cell.add("capm", plate, "a")
            cell.turned = list(records)
            cell.freeze()
            return cell

        c1 = TurnedDeviceRecord("C1", 90, False, plates)
        pairs = {
            "turned or not": (leaf(), leaf(c1)),
            "the other way": (
                leaf(c1),
                leaf(TurnedDeviceRecord("C1", 270, False, plates)),
            ),
            "mirrored": (leaf(c1), leaf(TurnedDeviceRecord("C1", 90, True, plates))),
            "another unit": (
                leaf(TurnedDeviceRecord("C1", 90, False, plates[:1])),
                leaf(TurnedDeviceRecord("C1", 90, False, plates[1:])),
            ),
        }
        for what, (one, other) in pairs.items():
            for first, second in ((one, other), (other, one)):
                with self.subTest(what, first=first is one):
                    top = Cell("top")
                    top.place("X1", first)
                    top.place("X2", second)
                    top.freeze()
                    with self.assertRaisesRegex(
                        CellError, "two different cells are named leaf"
                    ):
                        top.cells()
        self.assertEqual(leaf(c1).fingerprint(), leaf(c1).fingerprint())

    def test_a_parent_composes_a_reloaded_leafs_turn(self) -> None:
        """A leaf that turns its capacitor C1 a quarter, read back from its
        library, keeps its record whole; a parent that places it turned
        another quarter stands C1 upright, its own turn and the placement's
        composed, and C2, which the leaf doesn't turn, turned, which the
        parent's library says to the extraction (`turned.standing`) and its
        reference, which compares the leaf in its own frame, doesn't."""
        pdk = pdk_lib.load("gf180mcuD").descriptor
        plate = pdk.layout.capacitors[0].plate
        c1, c2 = Rect(0, 0, 8000, 5000), Rect(10_000, 0, 15_000, 8000)
        leaf = Cell("leaf")
        leaf.add(plate, c1, "a")
        leaf.add(plate, c2, "a")
        record = TurnedDeviceRecord("C1", 90, True, (c1,))
        leaf.turned = [record]
        leaf.freeze()
        reloaded = from_library(leaf.library("gf180mcuD"))
        self.assertEqual(reloaded.turned, [record])
        self.assertEqual(reloaded.fingerprint(), leaf.fingerprint())
        parent = Cell("parent")
        parent.place("X1", reloaded).orient(90).move(1000, 0)
        parent.freeze()
        library = parent.library("gf180mcuD")
        self.assertEqual(turned.by_module(library), {"leaf": {"C1"}})
        # C2 turned (x, y) to (-y, x), then moved 1 um along x.
        self.assertEqual(turned.standing(library, pdk), [(-7000, 10_000, 1000, 15_000)])
        self.assertEqual(
            turned.standing(leaf.library("gf180mcuD"), pdk), [(0, 0, 8000, 5000)]
        )

    def test_different_cells_of_one_name_deeper_down(self) -> None:
        mid = Cell("mid")
        mid.place("X1", _leaf(width=100))
        mid.freeze()
        top = Cell("top")
        top.place("X1", mid)
        top.place("X2", _leaf(width=200))
        top.freeze()
        with self.assertRaisesRegex(CellError, "two different cells are named leaf"):
            top.cells()


if __name__ == "__main__":
    unittest.main()
