"""Tests Ledare's shared chain (`//ledare/tests/chain_fixture`), whose stages
are a row of cells joined by tracks over them, plus the three Python-`Layout`
API tests (`Layout.transaction` rollback on refused widening, `Cell.place`
collision with a row of cells, and `place_rows` / `place_declarations` parity)
that stay until Python `Layout` is deleted. The domain cell-row placement,
widening, lowering, MIM, and refusal tests live in
`//ledare/layout/draw:draw_cell_rows_test`."""

from __future__ import annotations

import sys
import unittest
from typing import Any, cast

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, inverter_case, layout_state
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.layout import (
    Layout,
    LayoutError,
    NativeRows,
    single_cuts,
)
from ledare.layout.routing import graph_texts
from ledare.layout.rows import native
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.procedural.testing import schematic_script
from ledare.tests.chain_fixture import testing


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter whose NMOS is `p` wide and its PMOS twice as wide."""
    w = units.length_nm(p)
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = {2 * w}, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = {w}, l = {length})
    """


def inverter_cell(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> Cell:
    """The inverter at `p` on `pdk`, finished, drawn as
    `inverter_case.draw_inverter` drew it: its rows, from the top vdd's
    tap, MP, MN and vss's tap, a stick diagram of rows alone
    (testdata/inverter_rows.stk), on gf180mcuD with vdd's single cuts, and
    routed from the inverter's graph kept as text (`inverter_case.ROUTING`),
    m3 and m4 left open."""
    layout = Layout(inverter(p, pdk), pdk)
    if pdk.name == "gf180mcuD":
        layout.state(
            single_cuts(
                "vdd",
                why=(
                    "the supply's landing and the output's access on the PMOS "
                    "stand too near for the lowering to prove two cuts' pads "
                    "apart on both: with vdd's one cut, y's vias hold two"
                ),
            )
        )
    case_drawing.rows(layout, "inverter_rows.stk")
    layout.leave_open(
        "m3", "m4", why="a parent routes over it on m4 and lands on its pins on m3"
    )
    graph_texts.drawn(layout, inverter_case.ROUTING)
    return layout.finish()


# Two inverters in a chain, the first 1 um wide and the second `p`.
chain = schematic_script(
    "chain",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("first"), a = "a", y = "mid", vdd = "vdd", vss = "vss")
    instance("X2", child("second"), a = "mid", y = "y", vdd = "vdd", vss = "vss")
    """,
    parameters=units_pb2.Length,
    children={"first": lambda _p, pdk: inverter(units.um(1), pdk), "second": inverter},
    module=__name__,
)

# The chain, its output loaded by a resistor R1 to vss.
loaded = schematic_script(
    "loaded",
    """
    ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
    instance("X1", child("first"), a = "a", y = "mid", vdd = "vdd", vss = "vss")
    instance("X2", child("second"), a = "mid", y = "y", vdd = "vdd", vss = "vss")
    resistor("R1", "poly_high", a = "y", b = "vss", body = "vss", l = 2000)
    """,
    parameters=units_pb2.Length,
    children={"first": lambda _p, pdk: inverter(units.um(1), pdk), "second": inverter},
    module=__name__,
)


def _children(pdk: pdk_lib.Pdk, *widths: int) -> ChildCells:
    """The inverter's cells at each of `widths`, in um, on `pdk`, given by
    their module alone (`ChildCell.of_library`)."""
    return ChildCells(
        ChildCell.of_library(
            inverter_cell(units.um(w), pdk).library(pdk.name),
            f"//test:inverter_{w}um's layout",
        )
        for w in widths
    )


def _layout(pdk: pdk_lib.Pdk) -> Layout:
    """A layout of the chain at 2 um, given its inverters' cells."""
    return Layout(chain(units.um(2), pdk), pdk, _children(pdk, 1, 2))


def _loaded(pdk: pdk_lib.Pdk) -> Layout:
    """A layout of the loaded chain at 2 um, given its inverters' cells."""
    return Layout(loaded(units.um(2), pdk), pdk, _children(pdk, 1, 2))


class CellRowsTest(unittest.TestCase):
    def test_rows_placed_again_in_a_transaction(self) -> None:
        """A transaction's copy shares the rows as placed and the messages
        that placed them, and holds its own cell's instances, which it
        moves as it places the rows again: a step that fails leaves the
        layout as it was, its rows the same object; one that commits
        leaves the layout the copy's rows, and the instances that it holds
        its cell's, where they were moved."""
        pdk = pdk_lib.load("sky130A")
        layout = _loaded(pdk)
        rows = case_drawing.rows(layout, "cell_rows_loaded.stk")
        (gap,) = (
            rows.rows[i].envelope.y0 - rows.rows[j].envelope.y1
            for i, j in rows.adjacent
        )
        libraries = layout._row_libraries
        modules = layout._row_modules
        # A dummy, which these rows draw none of, for the copy's order.
        layout._rows.add_dummies([circuit_pb2.Mosfet(fingers=1)])
        # The copy copies the instances, the cells placed and the dummies
        # where it copied the fields that held them, before the fill
        # exclusions, which find them copied (Sol's review of !1266).
        found: list[tuple[bool, bool, bool]] = []

        class Order:
            def __deepcopy__(self, memo: dict[int, object]) -> Order:
                found.append(
                    (
                        all(id(i) in memo for i in layout._row_instances.values()),
                        all(id(c) in memo for c in layout._row_cells),
                        all(id(d) in memo for d in layout._dummies),
                    )
                )
                return Order()

        # A field that holds the rows, beside the state: the copy holds
        # the rows themselves, as `Layout._shared` gives them to the memo
        # first (the re-check of !1266, where copying them raised).
        class Alias:
            def __init__(self, held: NativeRows) -> None:
                self.rows = held

        layout._fill_exclusions.append(cast(Any, Order()))
        layout._fill_exclusions.append(cast(Any, Alias(rows)))
        self.assertTrue(layout._row_instances and layout._row_cells)
        before = layout_state.state(layout)
        moved: list[NativeRows] = []
        with (
            self.assertRaisesRegex(LayoutError, "refused"),
            layout.transaction() as drawing,
        ):
            self.assertIs(drawing._native_rows, rows)
            self.assertTrue(
                all(a is b for a, b in zip(drawing._row_libraries, libraries))
            )
            self.assertTrue(all(a is b for a, b in zip(drawing._row_modules, modules)))
            for name, instance in drawing._row_instances.items():
                self.assertIsNot(instance, layout._row_instances[name])
                self.assertTrue(any(i is instance for i in drawing.cell.instances))
            self.assertIs(cast(Any, drawing._fill_exclusions[-1]).rows, rows)
            moved.append(drawing._widened([gap + 500]))
            self.assertIs(drawing._native_rows, moved[0])
            raise LayoutError("refused")
        self.assertEqual(found, [(True, True, True)])
        self.assertEqual(layout_state.state(layout), before)
        self.assertIs(layout._native_rows, rows)
        self.assertEqual(len(layout._descriptions), 1)
        with layout.transaction() as drawing:
            widened = drawing._widened([gap + 500])
        self.assertIs(layout._native_rows, widened)
        self.assertEqual(layout._descriptions, [widened.description])
        at = {p.name: p.transform for p in widened.row("stages").placements}
        for name, instance in layout._row_instances.items():
            self.assertTrue(any(i is instance for i in layout.cell.instances))
            self.assertEqual(instance.transform, at[name])

    def test_a_layout_of_a_row_of_cells_finishes(self) -> None:
        """Ledare's shared chain, its stages a row of cells, the second
        mirrored, joined by its stick diagram's tracks over them: `finish`
        checks the placed instances."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = testing.draw(pdk_lib.load(name)).cell
                self.assertEqual(
                    sorted(
                        (i.name, i.transform.rotation, i.transform.mirror)
                        for i in cell.instances
                    ),
                    [("X1", 0, False), ("X2", 180, True)],
                )
                # Of each module, the cells given of it are one cell.
                self.assertEqual(len(cell.cells()), 3)

    def test_a_track_lands_where_two_pins_overlap(self) -> None:
        """In the shared chain, as its build drew it, X1's output's pin
        runs from its drain up to its top edge and X2's input's from its
        bottom edge up to its gate, so they overlap over less than either:
        mid's track over the row stands within the overlap, and its vias'
        cuts within the pins, a via on each. Its DRC and LVS are the chain's
        own tests."""
        for name in testing.PDKS:
            with self.subTest(pdk=name):
                cell = from_library(
                    cell_pb2.Library.FromString(
                        testing.built("chain", name).cells.read_bytes()
                    )
                )
                placed = {i.name: i for i in cell.instances}
                output = placed["X1"].pin("y").rect
                into = placed["X2"].pin("a").rect
                low, high = max(output.y0, into.y0), min(output.y1, into.y1)
                self.assertLess(high - low, min(output.height, into.height))
                # Beyond the overlap, each pin runs to its own edge alone.
                self.assertGreater(output.y1, high)
                self.assertLess(into.y0, low)
                cut = Tech(pdk_lib.load(name)).cut_between("m3", "m4").name
                track = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == "m4"
                ]
                cuts = [
                    s.rect for s in cell.shapes if s.net == "mid" and s.layer == cut
                ]
                self.assertTrue(track and cuts)
                for rect in track:
                    self.assertTrue(
                        low <= rect.y0 and rect.y1 <= high, (rect, low, high)
                    )
                # A via on each pin, its cuts within it.
                for pin in (output, into):
                    self.assertTrue([c for c in cuts if pin.contains(c)], (pin, cuts))
                for rect in cuts:
                    self.assertTrue(any(pin.contains(rect) for pin in (output, into)))

    def test_an_instance_is_placed_once(self) -> None:
        # Given with what drew them, as a test's fixture is, the cells are
        # found both ways: by `ChildCells.cell`, which a fixture places by
        # `Cell.place`, and by a row of cells, which refuses an instance
        # placed before it.
        pdk = pdk_lib.load("sky130A")
        children = ChildCells(
            ChildCell(
                inverter,
                units.um(w),
                inverter_cell(units.um(w), pdk).library(pdk.name),
                f"//test:inverter_{w}um's layout",
            )
            for w in (1, 2)
        )
        layout = Layout(chain(units.um(2), pdk), pdk, children)
        layout.cell.place(
            "X1", layout.children.cell("X1", layout.schematic.instance("X1"), pdk)
        )
        with self.assertRaisesRegex(
            LayoutError,
            r"cell_rows_two\.stk:\d+: instances\('X1 X2', name='stages'\): X1 is "
            "placed more than once",
        ):
            case_drawing.rows(layout, "cell_rows_two.stk")

    def test_a_row_from_its_message_places_the_cells_alike(self) -> None:
        """A stick diagram's row of cells, as its declarations' message
        holds it, places the cells as the row written in Python does."""
        pdk = pdk_lib.load("gf180mcuD")
        python = _layout(pdk)
        rows = python.place_rows(
            native.instances("X1 X2", name="stages", turned={"X1": 180})
        )
        message = native.declared(rows=[r.declaration for r in rows.rows])
        again = _layout(pdk)
        again.place_declarations(message.declarations)
        self.assertEqual(
            [(i.name, i.cell.name, i.transform) for i in again.cell.instances],
            [(i.name, i.cell.name, i.transform) for i in python.cell.instances],
        )


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
