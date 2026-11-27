"""Tests of what a check's program runs and draws of a block's code beside
its spec's tests (block.py): its cases recorded in the report, but what
says something of the machine, which fails the program, so that Bazel
caches nothing of it (`run_cases`, `TRANSIENT`); and the block's layout,
drawn in process or made from the cells that its layout action drew, when
first asked for and once, also by tests at many conditions at once
(`drawn_cell`, `read_cell`, `layout_size`)."""

from __future__ import annotations

import unittest
from concurrent.futures import ThreadPoolExecutor
from unittest import mock

from ledare.layout import child_cells
from ledare.layout.inverter_case import draw_inverter
from ledare.layout.layout import Cell, Layout
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.quantity.quantity import Quantity
from ledare.schematic.schematic import (
    Generator,
    Netlist,
    generator,
    ground,
    inp,
    out,
    supply,
)
from ledare.spec import spec_report_pb2
from ledare.spec.dut import block


@generator(
    parameters=NoParameters, ports=[inp("a"), out("y"), supply("vdd"), ground("vss")]
)
def inverter(p: NoParameters, pdk: pdk_lib.Pdk, netlist: Netlist) -> None:
    core = pdk.device_class("core")
    length = core.min_length_nm
    netlist.add("MP", core.pmos(w=2000, l=length), d="y", g="a", s="vdd", b="vdd")
    netlist.add("MN", core.nmos(w=1000, l=length), d="y", g="a", s="vss", b="vss")


class _CountingLayout:
    """The inverter's layout, its rows routed from a picture
    (`draw_inverter`), a drawer of the test's own (`child_cells.Drawer`)
    that caches nothing and counts the cells asked of it."""

    def __init__(self) -> None:
        self.calls = 0

    @property
    def name(self) -> str:
        return "counting_layout"

    @property
    def schematic(self) -> Generator[NoParameters]:
        return inverter

    def __call__(
        self,
        parameters: NoParameters,
        pdk: pdk_lib.Pdk,
        children: child_cells.ChildCells | None = None,
    ) -> Cell:
        self.calls += 1
        return self._layout(parameters, pdk, children).cell

    def draw(
        self,
        parameters: NoParameters,
        pdk: pdk_lib.Pdk,
        children: child_cells.ChildCells | None = None,
    ) -> child_cells.Drawing:
        """Never called: the fake draws its cell alone (`__call__`), with the
        Python `Layout`'s own API, as the tests' own fixtures write their
        shapes (proposals/layout_in_rust.md, Decided 5), until step 17."""
        raise NotImplementedError("a fake drawer draws its cell alone")

    def _layout(
        self,
        parameters: NoParameters,
        pdk: pdk_lib.Pdk,
        children: child_cells.ChildCells | None = None,
    ) -> Layout:
        layout = Layout(inverter(parameters, pdk), pdk, children)
        draw_inverter(layout)
        layout.finish()
        return layout


def _raising(error: BaseException) -> block.Case:
    def run() -> None:
        raise error

    return block.Case("Raising", "raising", run)


class RunCasesTest(unittest.TestCase):
    def test_a_case_that_raises_is_its_tests_error(self) -> None:
        report = spec_report_pb2.SpecReport()
        block.run_cases([_raising(ValueError("a deterministic failure"))], report)
        (error,) = report.errors
        self.assertEqual(error.test, "raising")
        self.assertIn("ValueError: a deterministic failure", error.message)

    def test_what_the_machine_runs_out_of_fails_the_program(self) -> None:
        """An OSError or a MemoryError, or what is raised from one, says
        something of the machine, which a rerun may not repeat: it escapes,
        failing the program's action, which Bazel caches nothing of, rather
        than being recorded."""
        cause = OSError(24, "Too many open files")
        wrapped = RuntimeError("measurement preparation failed")
        wrapped.__cause__ = cause
        for error in (cause, MemoryError(), wrapped):
            with self.subTest(error=error):
                report = spec_report_pb2.SpecReport()
                with self.assertRaises(type(error)):
                    block.run_cases([_raising(error)], report)
                self.assertEqual(list(report.errors), [])


class LayoutTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def test_the_layout_is_drawn_when_asked_for_and_once(self) -> None:
        counting = _CountingLayout()
        size = block.layout_size(block.drawn_cell(counting, NoParameters(), self.pdk))
        assert size is not None
        # Nothing asks for it: it isn't drawn.
        self.assertEqual(counting.calls, 0)
        # Nine conditions at once ask for it: it is drawn once.
        with ThreadPoolExecutor(max_workers=9) as workers:
            sizes = list(workers.map(lambda _: size(), range(9)))
        self.assertEqual(counting.calls, 1)
        box = _CountingLayout()(NoParameters(), self.pdk).bbox
        self.assertEqual(
            sizes,
            [
                block.LayoutSize(
                    Quantity(value=box.width / 1e9, unit="m"),
                    Quantity(value=box.height / 1e9, unit="m"),
                )
            ]
            * 9,
        )

    def test_the_cells_read_are_made_when_asked_for_and_once(self) -> None:
        library = _CountingLayout()(NoParameters(), self.pdk).library(self.pdk.name)
        with mock.patch.object(
            block, "from_library", side_effect=block.from_library
        ) as made:
            cell = block.read_cell(library)
            self.assertEqual(made.call_count, 0)
            with ThreadPoolExecutor(max_workers=9) as workers:
                cells = list(workers.map(lambda _: cell(), range(9)))
            self.assertEqual(made.call_count, 1)
        self.assertTrue(all(found is cells[0] for found in cells))

    def test_a_block_without_a_layout_has_no_size(self) -> None:
        self.assertIsNone(block.layout_size(None))


if __name__ == "__main__":
    unittest.main()
