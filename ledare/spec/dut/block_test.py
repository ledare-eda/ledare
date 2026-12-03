# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests of what a check's program runs and draws of a block's code beside
its spec's tests (block.py): its cases recorded in the report, but what
says something of the machine, which fails the program, so that Bazel
caches nothing of it (`run_cases`, `TRANSIENT`); and the block's layout,
drawn in process or made from the cells that its layout action drew, when
first asked for and once, also by tests at many conditions at once
(`drawn_cell`, `read_cell`, `layout_size`)."""

from __future__ import annotations

import threading
import unittest
from collections.abc import Callable
from concurrent.futures import ThreadPoolExecutor
from typing import TypeVar
from unittest import mock

from ledare.layout import cell_pb2, child_cells
from ledare.layout.cell import Cell
from ledare.layout.geometry import Rect
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.quantity.quantity import Quantity
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Generator
from ledare.spec import spec_report_pb2
from ledare.spec.dut import block

T = TypeVar("T")


class _Contended:
    """Holds the first draw or read in flight while all `workers` callers
    enter the cached getter, so an unsynchronized `_once` reliably races."""

    def __init__(self, workers: int) -> None:
        self._start = threading.Barrier(workers)
        self._calling = [threading.Event() for _ in range(workers)]
        self._entered = threading.Event()
        self._raced = threading.Event()
        self._release = threading.Event()
        self._lock = threading.Lock()
        self._in_flight = 0

    def hold(self) -> None:
        """Blocks inside the cached producer until all workers have entered
        the getter and either waited on `_once`'s lock or raced in."""
        with self._lock:
            self._in_flight += 1
            if self._in_flight == 1:
                self._entered.set()
            else:
                self._raced.set()
        self._release.wait(timeout=5)

    def run(self, getter: Callable[[], T]) -> list[T]:
        count = len(self._calling)

        def worker(index: int) -> T:
            self._start.wait(timeout=5)
            self._calling[index].set()
            return getter()

        with ThreadPoolExecutor(max_workers=count) as workers:
            futures = [workers.submit(worker, i) for i in range(count)]
            try:
                assert self._entered.wait(timeout=5), "producer never entered"
                for event in self._calling:
                    assert event.wait(timeout=5), "worker never reached getter"
                # Keep the first producer in flight while the other callers
                # contend on `_once`'s lock; an unsynchronized `_once` lets
                # another caller into `hold` and sets `_raced` at once.
                self._raced.wait(timeout=0.1)
            finally:
                self._release.set()
            return [future.result() for future in futures]


@schematic_script
def inverter(p: NoParameters, pdk: pdk_lib.Pdk) -> str:
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = 2000, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = 1000, l = {length})
    """


class _CountingLayout:
    """A fake drawer (`child_cells.Drawer`) for `inverter` that builds a
    `Cell` directly, caches nothing, and counts the cells asked of it."""

    def __init__(self, gate: _Contended | None = None) -> None:
        self.calls = 0
        self._lock = threading.Lock()
        self._gate = gate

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
        with self._lock:
            self.calls += 1
        if self._gate is not None:
            self._gate.hold()
        cell = Cell(inverter(parameters, pdk).module.name)
        cell.add("m1", Rect(0, 0, 2000, 3000), "y")
        cell.pin("a", "m1", Rect(0, 0, 500, 500))
        cell.pin("y", "m1", Rect(1500, 0, 2000, 500))
        cell.pin("vdd", "m1", Rect(0, 2500, 2000, 3000))
        cell.pin("vss", "m1", Rect(0, 0, 2000, 500))
        cell.freeze()
        return cell

    def draw(
        self,
        parameters: NoParameters,
        pdk: pdk_lib.Pdk,
        children: child_cells.ChildCells | None = None,
    ) -> child_cells.Drawing:
        """Never called: `drawn_cell` and `read_cell` exercise `__call__`
        alone."""
        raise NotImplementedError("a fake drawer draws its cell alone")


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
        self.pdk = pdk_testing.load("sky130A")

    def test_the_layout_is_drawn_when_asked_for_and_once(self) -> None:
        gate = _Contended(9)
        counting = _CountingLayout(gate)
        size = block.layout_size(block.drawn_cell(counting, NoParameters(), self.pdk))
        assert size is not None
        # Nothing asks for it: it isn't drawn.
        self.assertEqual(counting.calls, 0)
        # Nine conditions at once ask for it while the first draw stays in
        # flight: it is drawn once.
        sizes = gate.run(size)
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
        gate = _Contended(9)
        real_from_library = block.from_library

        def held_from_library(given: cell_pb2.Library) -> Cell:
            gate.hold()
            return real_from_library(given)

        with mock.patch.object(
            block, "from_library", side_effect=held_from_library
        ) as made:
            cell = block.read_cell(library)
            self.assertEqual(made.call_count, 0)
            cells = gate.run(cell)
            self.assertEqual(made.call_count, 1)
        self.assertTrue(all(found is cells[0] for found in cells))

    def test_a_block_without_a_layout_has_no_size(self) -> None:
        self.assertIsNone(block.layout_size(None))


if __name__ == "__main__":
    unittest.main()
