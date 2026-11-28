"""Tests the junctions that a block states forward-biased as its layout
draws them (latchup.py): the marker over the runs of diffusion that hold a
stated device's fingers, a mirrored row's run whole, and no other; the
guard ring that a stated device's row must stand in, which `finish`
refuses without; and, where the PDK gives its figures, the second ring
around that ring, its width, contacts and space, and the tap distance of
the other polarity's diffusion near the marked one, on Ledare's own
fixtures."""

from __future__ import annotations

import tempfile
import unittest
from collections.abc import Callable, Sequence
from dataclasses import replace
from pathlib import Path
from types import MappingProxyType
from typing import Any, cast

from google.protobuf.message import Message

from ledare import units, units_pb2
from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2, latchup, placed_rows_testing
from ledare.layout.cell import Cell, Pin, from_library
from ledare.layout.errors import LayoutError
from ledare.layout.geometry import Rect
from ledare.layout.rows import testing
from ledare.layout.rows.declarations import CellRow, RowsError, ring, row, tap
from ledare.layout.rows.native import NativeRows
from ledare.layout.stick.cases.cases_pb2 import CaseParameters
from ledare.layout.stick.cases.rings import ring_nmos
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist

_STICK_EXPAND = "_main/ledare/layout/stick/expansion/stick_expand"
_DRAW = "_main/ledare/layout/draw/draw"
_DESCRIPTORS = "_main/ledare/layout/stick/cases/cases_descriptors.binpb"
_LATCHUP_UNRINGED = "_main/ledare/layout/testdata/latchup_unringed.stk"
_RINGS_NMOS_DOUBLE = "_main/ledare/layout/stick/cases/rings_nmos_double.stk"
_INVERTER = "_main/ledare/layout/testdata/inverter.stk"
_LATCHUP_CHILDREN = "_main/ledare/layout/testdata/latchup_children.stk"
_LATCHUP_BESIDE = "_main/ledare/layout/testdata/latchup_beside.stk"


def _draw_stick(
    block: Block,
    parameters: Message,
    pdk: pdk_lib.Pdk,
    diagram_rlocation: str,
    *,
    name: str,
    children: Sequence[Cell] = (),
) -> Cell:
    """Draws `block` on `pdk` with `diagram_rlocation` through
    `stick_declarations`, `place_rows`, `stick_expand`, and `draw`."""
    expand_bin = placed_rows_testing.runfile(_STICK_EXPAND)
    draw_bin = placed_rows_testing.runfile(_DRAW)
    descriptors = placed_rows_testing.runfile(_DESCRIPTORS)
    diagram = placed_rows_testing.runfile(diagram_rlocation)

    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        prep = placed_rows_testing.prepare_stick(
            work,
            block,
            pdk,
            label=f"//ledare/layout:{name.removesuffix('.stk')}",
            descriptors=descriptors,
            path=diagram,
            name=name,
            parameters=parameters,
            children=children,
        )
        expanded_path = work / "expanded.binpb"
        cells_path = work / "cells.binpb"
        placed_rows_testing.run(
            [
                str(expand_bin),
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--message={prep.message}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                prep.variant_flag,
                f"--rows={prep.rows}",
                f"--output={expanded_path}",
            ],
            f"stick_expand on {name}",
        )
        placed_rows_testing.run(
            [
                str(draw_bin),
                "draw",
                f"--block={prep.label}",
                f"--variant={prep.variant}",
                f"--pdk={pdk.name}",
                f"--diagram={prep.diagram}",
                f"--descriptors={prep.descriptors}",
                f"--pdks={prep.pdks_arg}",
                f"--pdk-descriptors={prep.pdk_descriptors}",
                f"--parameters-text={prep.parameters_text}",
                f"--parameters={prep.parameters}",
                f"--circuit-in={prep.circuit}",
                f"--images={prep.images}",
                f"--pdk-descriptor={prep.descriptor}",
                f"--declarations={prep.declared}",
                f"--statements={prep.statements}",
                f"--rows={prep.rows}",
                f"--expanded={expanded_path}",
                *prep.draw_child_flags,
                f"--gds={work / 'drawn.gds'}",
                f"--cells={cells_path}",
                f"--drawing={work / 'drawing.binpb'}",
                f"--drawn-circuit={work / 'drawn_circuit.binpb'}",
                f"--circuit={work / 'circuit.binpb'}",
            ],
            f"draw on {name}",
        )
        return from_library(cell_pb2.Library.FromString(cells_path.read_bytes()))


def _devices(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """A mirrored pair, M1 and M2, of one finger each, sharing their source
    on vss at the axis, and M3 of two fingers, all NMOS 1 um wide."""
    core = pdk.device_class("core")
    netlist = Netlist()
    one = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("M1", one, d="a", g="g1", s="vss", b="vss")
    netlist.add("M2", one, d="b", g="g2", s="vss", b="vss")
    netlist.add(
        "M3",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="c",
        g="g3",
        s="vss",
        b="vss",
    )
    return testing.devices(netlist)


class MarksTest(unittest.TestCase):
    def test_a_stated_device_s_run_is_marked_whole(self) -> None:
        """M1 stated: the mirrored row's run, which M2 shares at the axis,
        is marked at zero overlap, M3's row not."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = _devices(tech.pdk)
                placed = testing.place(
                    tech,
                    (
                        *ring(
                            tap("vss", name="top"),
                            row("M1 | M2", name="pair", sd="up"),
                            tap("vss", name="middle"),
                            name="guard",
                        ),
                        row("M3", name="other", sd="down"),
                        tap("vss", name="bottom"),
                    ),
                    devices,
                )
                found = latchup.marks(placed.shapes, devices, {"M1"}, "latchup_mk")
                pair = next(r for r in placed.rows if r.declaration.name == "pair")
                other = next(r for r in placed.rows if r.declaration.name == "other")
                runs = sorted(
                    s.rect
                    for s in placed.shapes
                    if s.layer == "diff" and s.rect.overlaps(pair.active)
                )
                self.assertEqual(sorted(m.rect for m in found), runs)
                self.assertEqual({m.layer for m in found}, {"latchup_mk"})
                self.assertFalse(any(m.rect.overlaps(other.active) for m in found))
                self.assertEqual(
                    latchup.marks(placed.shapes, devices, set(), "latchup_mk"), []
                )
                self.assertEqual(latchup.unringed(placed, {"M1", "M2"}), [])
                (problem,) = latchup.unringed(placed, {"M3"})
                self.assertIn("M3 is stated forward-biased", problem)
                self.assertIn("'other' stands in no guard ring", problem)


class FinishTest(unittest.TestCase):
    maxDiff = None

    def test_finish_refuses_a_stated_device_without_a_ring(self) -> None:
        """The rings' NMOS, its drain stated forward-biased, drawn from its
        ring's diagram with its tap rows unjoined: `finish` refuses it."""
        params = CaseParameters(marked=True)
        expected = {
            "gf180mcuD": (
                "draw on latchup_unringed.stk exited 1: The layout of "
                "//ledare/layout:latchup_unringed on gf180mcuD can't be drawn "
                "from its stick diagram, latchup_unringed.stk (step draw): "
                "nothing that reads the layout can be built until it can.\n"
                "marked_nmos_489d837b81b7:\n"
                "  M1 is stated forward-biased (ForwardBiased), and its row "
                "'row' stands in no guard ring, which GF180MCU's I/O latch-up "
                "rules ask of a forward-biased diffusion (IO.1 a1, IO.3 a1): "
                "state ring(...) around it\n\n"
                "Rows:\n"
                "Native rows (top to bottom):\n"
                'tap("vss", name="ringtop"): active y = 3.805 to 4.165 um\n'
                'row("M1", sd="down", name="row"): active y = 1.315 to 2.315 '
                "um; furthest point (-0.972344, 2.08453) um, tap distance "
                "1.802 um, limit 20 um, held by tap rows bottom and ringtop\n"
                'tap("vss", name="bottom"): active y = 0 to 0.36 um\n'
                "gaps (nm): (1010, 725), stated as (auto, auto)"
            ),
            "sky130A": (
                "draw on latchup_unringed.stk exited 1: The layout of "
                "//ledare/layout:latchup_unringed on sky130A can't be drawn "
                "from its stick diagram, latchup_unringed.stk (step draw): "
                "nothing that reads the layout can be built until it can.\n"
                "marked_nmos_4ea6190c4f79:\n"
                "  M1 is stated forward-biased (ForwardBiased), and its row "
                "'row' stands in no guard ring, which GF180MCU's I/O latch-up "
                "rules ask of a forward-biased diffusion (IO.1 a1, IO.3 a1): "
                "state ring(...) around it\n\n"
                "Rows:\n"
                "Native rows (top to bottom):\n"
                'tap("vss", name="ringtop"): active y = 2.95 to 3.12 um\n'
                'row("M1", sd="down", name="row"): active y = 0.94 to 1.94 '
                "um; furthest point (-0.550664, 1.56109) um, tap distance "
                "1.399 um, limit 6 um, held by tap rows bottom and ringtop\n"
                'tap("vss", name="bottom"): active y = 0 to 0.17 um\n'
                "gaps (nm): (140, 565), stated as (auto, auto)"
            ),
        }
        for name, message in expected.items():
            with self.subTest(name):
                pdk = pdk_lib.load(name)
                with self.assertRaises(LayoutError) as raised:
                    _draw_stick(
                        ring_nmos(params, pdk),
                        params,
                        pdk,
                        _LATCHUP_UNRINGED,
                        name="latchup_unringed.stk",
                    )
                self.assertEqual(str(raised.exception).strip(), message)


def _beside(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """M1, an NMOS of two fingers 1 um wide, whose junctions the tests
    state, and MP, a PMOS of one finger 2 um wide, from b to vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add(
        "M1",
        core.nmos(w=2000, l=core.min_length_nm, fingers=2),
        d="a",
        g="g",
        s="vss",
        b="vss",
    )
    netlist.add(
        "MP", core.pmos(w=2000, l=core.min_length_nm), d="b", g="g", s="vdd", b="vdd"
    )
    return testing.devices(netlist)


def _double(*above: CellRow) -> tuple[CellRow, ...]:
    """`above` over M1's ring in a second ring, of n-well taps on vdd."""
    return (
        *above,
        *ring(
            tap("vdd", name="otop"),
            *ring(
                tap("vss", name="ringtop"),
                row("M1", name="row", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            ),
            tap("vdd", name="obot"),
            name="second",
        ),
    )


class SecondRingTest(unittest.TestCase):
    """On gf180mcuD, whose descriptor gives the second ring's figures."""

    def setUp(self) -> None:
        self.tech = testing.tech("gf180mcuD")
        self.figures = self.tech.rules.second_ring
        self.devices = _beside(self.tech.pdk)

    def _placed(self, *rows: CellRow) -> NativeRows:
        return testing.place(self.tech, rows, self.devices)

    def _found(self, placed: NativeRows, figures: pdk_pb2.SecondRing) -> list[str]:
        return latchup.second_rings(
            placed.shapes, placed, self.devices, {"M1"}, figures
        )

    def test_the_rows_draw_it_at_the_pdk_s_width(self) -> None:
        """The second ring's taps and columns at 2 um, as many rows of
        contacts in them as fit, more than 5 % of its area, its space from
        the marked run well within 15 um: no problem."""
        placed = self._placed(*_double())
        second = next(r for r in placed.rings if r.name == "second")
        self.assertEqual(second.around, "guard")
        self.assertEqual({c.width for c in second.columns}, {2000})
        rows = {r.declaration.name: r for r in placed.rows}
        self.assertEqual({rows[n].active.height for n in second.taps}, {2000})
        self.assertEqual(self._found(placed, self.figures), [])

    def test_its_figures_are_held_on_the_finished_cell(self) -> None:
        """Figures that the drawn ring falls short of: each says so."""
        placed = self._placed(*_double())
        figures = pdk_pb2.SecondRing()
        figures.CopyFrom(self.figures)
        figures.width_nm = 2500
        figures.contact_ratio = 0.9
        figures.space_nm = 500
        found = self._found(placed, figures)
        self.assertEqual(len(found), 3, found)
        self.assertIn("is 2 um wide on a side, where", found[0])
        self.assertIn("its contacts are", found[1])
        self.assertIn("ask more than 90 %", found[1])
        self.assertIn("M1's marked diffusion in row 'row' stands", found[2])

    def test_a_ring_in_no_second_ring_is_refused(self) -> None:
        placed = self._placed(
            *ring(
                tap("vss", name="ringtop"),
                row("M1", name="row", sd="down"),
                tap("vss", name="bottom"),
                name="guard",
            )
        )
        (found,) = self._found(placed, self.figures)
        self.assertIn(
            "the ring 'guard' around its row 'row' stands in no second", found
        )

    def test_a_pmos_near_the_marked_nmos_needs_taps_on_both_sides(self) -> None:
        """MP, 2 um wide, above the second ring, whose top tap is its only
        tap: its far edge is more than 2 um from the n-well's taps (IO.1 b),
        and the message says to tap both sides; with a tap above it too,
        within."""
        one = self._near(self._placed(*_double(row("MP", name="p", sd="up"))))
        self.assertEqual(len(one), 1, one)
        self.assertIn("within 15 um of a marked NMOS's diffusion", one[0])
        self.assertIn("a tap on each side of its fingers", one[0])
        both = self._placed(
            *_double(tap("vdd", name="ptop"), row("MP", name="p", sd="up"))
        )
        self.assertEqual(self._near(both), [])

    def _near(self, placed: NativeRows) -> list[str]:
        """`near_taps` of `placed`, M1's runs marked as `finish` marks them."""
        layer = self.tech.rules.latchup_mark
        marked = latchup.marks(placed.shapes, self.devices, {"M1"}, layer)
        return latchup.near_taps([*placed.shapes, *marked], layer, self.figures)

    def test_an_annulus_is_refused_where_the_deck_allows_no_hole(self) -> None:
        """sky130A's deck allows no hole in an n-well but over a deep
        n-well (nwell.6): the n-well's ring around the substrate's is
        refused, naming it; the substrate's around a well's is drawn."""
        tech = testing.tech("sky130A")
        devices = _beside(tech.pdk)
        with self.assertRaises(RowsError) as raised:
            testing.place(tech, _double(), devices)
        self.assertIn("(nwell.6)", str(raised.exception))
        placed = testing.place(
            tech,
            ring(
                tap("vss", name="otop"),
                *ring(
                    tap("vdd", name="ringtop"),
                    row("MP", name="row", sd="down"),
                    tap("vdd", name="bottom"),
                    name="guard",
                ),
                tap("vss", name="obot"),
                name="second",
            ),
            devices,
        )
        self.assertEqual(
            [(r.name, r.kind, r.around) for r in placed.rings],
            [("guard", "ntap", ""), ("second", "ptap", "guard")],
        )


class SplitTest(unittest.TestCase):
    def test_every_row_that_holds_a_stated_device_is_held(self) -> None:
        """M1's two fingers in two rows, each in a ring of its own, the
        first in a second ring and the second in none: the second's is
        named, its marked run held to no other row's rings."""
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(
            tech,
            (
                *_double(),
                *ring(
                    tap("vss", name="top2"),
                    row("M1", name="row2", sd="down"),
                    tap("vss", name="bottom2"),
                    name="guard2",
                ),
            ),
            devices,
        )
        found = latchup.second_rings(
            placed.shapes, placed, devices, {"M1"}, tech.rules.second_ring
        )
        self.assertEqual(len(found), 1, found)
        self.assertIn("the ring 'guard2' around its row 'row2' stands in no", found[0])
        alone = testing.place(
            tech,
            (*_double(), row("M1", name="row2", sd="down"), tap("vss", name="bottom2")),
            devices,
        )
        (unringed,) = latchup.unringed(alone, {"M1"})
        self.assertIn("its row 'row2' stands in no guard ring", unringed)


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class BoundaryTest(unittest.TestCase):
    """The checks take exactly the types that they state, read whole before
    they run, each refused otherwise with a TypeError that names its type,
    never its repr; a ring's tap row that no row names is the Python's
    KeyError of it."""

    def test_each_value_of_another_type_is_refused(self) -> None:
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(tech, _double(), devices)
        shapes = list(placed.shapes)
        ring_ = placed.rings[0]
        row_ = placed.rows[0]
        pin = Pin("a", "m1", Rect(0, 0, 10, 10))
        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "shapes must be a list or a tuple of Shapes, not generator",
                lambda: latchup.marks(
                    cast(Any, (s for s in shapes)), devices, {"M1"}, "mk"
                ),
            ),
            (
                "shapes must be Shapes, not Pin",
                lambda: latchup.marks(cast(Any, [pin]), devices, {"M1"}, "mk"),
            ),
            (
                "mosfets must be a dict of str to Mosfets, not mappingproxy",
                lambda: latchup.marks(
                    shapes, cast(Any, MappingProxyType(devices)), {"M1"}, "mk"
                ),
            ),
            (
                "a name of mosfets must be a str, not int",
                lambda: latchup.marks(
                    shapes, cast(Any, {1: devices["M1"]}), {"M1"}, "mk"
                ),
            ),
            (
                "mosfets' values must be Mosfets, not Unprintable",
                lambda: latchup.marks(
                    shapes, cast(Any, {"M1": Unprintable()}), {"M1"}, "mk"
                ),
            ),
            (
                "stated must be a set, a frozenset, a dict, a list or a tuple of strs, "
                "not generator",
                lambda: latchup.marks(
                    shapes, devices, cast(Any, (d for d in ["M1"])), "mk"
                ),
            ),
            (
                "a name of stated must be a str, not Unprintable",
                lambda: latchup.marks(
                    shapes, devices, cast(Any, [Unprintable()]), "mk"
                ),
            ),
            (
                "layer must be a str, not int",
                lambda: latchup.marks(shapes, devices, {"M1"}, cast(Any, 1)),
            ),
            (
                "native must be None or a NativeRows, not str",
                lambda: latchup.unringed(cast(Any, "rows"), {"M1"}),
            ),
            (
                "a NativeRows' rows must be a list or a tuple, not Unprintable",
                lambda: latchup.unringed(
                    replace(placed, rows=cast(Any, Unprintable())), {"M1"}
                ),
            ),
            (
                "a NativeRow's declaration must be a row's declaration, not str",
                lambda: latchup.unringed(
                    replace(placed, rows=(replace(row_, declaration=cast(Any, "x")),)),
                    {"M1"},
                ),
            ),
            (
                "a NativeRow's active must be a Rect, not tuple",
                lambda: latchup.unringed(
                    replace(
                        placed, rows=(replace(row_, active=cast(Any, (0, 0, 1, 1))),)
                    ),
                    {"M1"},
                ),
            ),
            (
                "a NativeRing's name must be a str, not int",
                lambda: latchup.unringed(
                    replace(placed, rings=(replace(ring_, name=cast(Any, 1)),)), {"M1"}
                ),
            ),
            (
                "a NativeRing's columns must be Rects, not Unprintable",
                lambda: latchup.unringed(
                    replace(
                        placed,
                        rings=(replace(ring_, columns=cast(Any, (Unprintable(),))),),
                    ),
                    {"M1"},
                ),
            ),
            (
                "figures must be a SecondRing, not LayoutRules",
                lambda: latchup.second_rings(
                    shapes, placed, devices, {"M1"}, cast(Any, tech.rules)
                ),
            ),
            (
                "figures must be a SecondRing, not Unprintable",
                lambda: latchup.near_taps(shapes, "mk", cast(Any, Unprintable())),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)

    def test_a_list_s_names_count_as_often_as_they_stand(self) -> None:
        """A list or a tuple of stated names, as the Python's sorted loops
        read it: a name there twice is met twice, its diagnostics given
        twice; a set's once."""
        unringed = latchup.unringed(None, ["M1", "M1"])
        self.assertEqual(len(unringed), 2)
        self.assertEqual(unringed[0], unringed[1])
        self.assertEqual(len(latchup.unringed(None, {"M1"})), 1)
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(tech, _double(), devices)
        short = pdk_pb2.SecondRing()
        short.CopyFrom(tech.rules.second_ring)
        short.width_nm = 2500
        short.contact_ratio = 0.9
        short.space_nm = 500
        once = latchup.second_rings(placed.shapes, placed, devices, {"M1"}, short)
        twice = latchup.second_rings(
            placed.shapes, placed, devices, ("M1", "M1"), short
        )
        # The ring's width and contacts once, the run's space for each.
        self.assertEqual(twice, [*once, once[-1]])

    def test_a_second_ring_of_nothing_is_a_value_error(self) -> None:
        """A second ring of neither columns nor tap rows, whose bound is of
        nothing: `Rect.bounding`'s ValueError, as the Python raised it."""
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(tech, _double(), devices)
        second = next(r for r in placed.rings if r.name == "second")
        rings = tuple(
            replace(r, columns=(), taps=()) if r is second else r for r in placed.rings
        )
        with self.assertRaisesRegex(ValueError, "^no rectangles to bound$"):
            latchup.second_rings(
                placed.shapes,
                replace(placed, rings=cast(Any, rings)),
                devices,
                {"M1"},
                tech.rules.second_ring,
            )

    def test_a_ring_s_tap_row_that_no_row_names_is_a_key_error(self) -> None:
        tech = testing.tech("gf180mcuD")
        devices = _beside(tech.pdk)
        placed = testing.place(tech, _double(), devices)
        second = next(r for r in placed.rings if r.name == "second")
        renamed = replace(second, taps=("nowhere", second.taps[1]))
        rings = tuple(renamed if r is second else r for r in placed.rings)
        with self.assertRaises(KeyError) as raised:
            latchup.second_rings(
                placed.shapes,
                replace(placed, rings=rings),
                devices,
                {"M1"},
                tech.rules.second_ring,
            )
        self.assertEqual(raised.exception.args, ("nowhere",))


@schematic_script(parameters=units_pb2.Length)
def marked(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The rings' NMOS, doubly ringed: an NMOS of two fingers 1 um
    wide, its drain on vdd stated forward-biased."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([supply("vdd"), inout("g"), ground("vss")])
        nmos("M1", "core", d = "vdd", g = "g", s = "vss", b = "vss", w = 2000, l = {length}, fingers = 2)
        intents([forward_biased("M1", "d", why = "a test's")])
    """


def _marked_cell(pdk: pdk_lib.Pdk) -> Cell:
    """`marked` in its two rings, drawn through the Rust stick pipeline
    (ledare/layout/stick/cases/rings_nmos_double.stk)."""
    params = units.um(1)
    return _draw_stick(
        marked(params, pdk),
        params,
        pdk,
        _RINGS_NMOS_DOUBLE,
        name="rings_nmos_double.stk",
    )


@schematic_script(parameters=units_pb2.Length)
def inverter(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """An inverter, its PMOS of one finger 1.46 um wide, its tap row above it
    alone: as the inverter's diagram draws it, the PMOS's furthest point
    stands 2.471 um from its tap, as inverter_case's PMOS of 2 um did, past
    IO.1 (b)'s 2 um by as much."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([inp("a"), out("y"), supply("vdd"), ground("vss")])
        pmos("MP", "core", d = "y", g = "a", s = "vdd", b = "vdd", w = 1460, l = {length})
        nmos("MN", "core", d = "y", g = "a", s = "vss", b = "vss", w = 1000, l = {length})
    """


def _inverter_cell(pdk: pdk_lib.Pdk) -> Cell:
    """`inverter` routed by testdata/inverter.stk through the Rust stick
    pipeline."""
    params = units.um(1)
    return _draw_stick(
        inverter(params, pdk), params, pdk, _INVERTER, name="inverter.stk"
    )


# The marked NMOS and the inverter, each a child.
children = schematic_script(
    "children",
    """
    ports([supply("vdd"), inout("g"), ground("vss"), inp("a"), out("y")])
    instance("X1", child("marked"), vdd = "vdd", g = "g", vss = "vss")
    instance("X2", child("inv"), a = "a", y = "y", vdd = "vdd", vss = "vss")
    """,
    parameters=units_pb2.Length,
    children={"marked": marked, "inv": inverter},
    module=__name__,
)


@schematic_script(parameters=units_pb2.Length, children={"inv": inverter})
def beside(p: units_pb2.Length, pdk: pdk_lib.Pdk) -> str:
    """The marked NMOS the parent's own, the inverter its child."""
    del p
    length = pdk.device_class("core").min_length_nm
    return f"""
        ports([supply("vdd"), inout("g"), ground("vss"), inp("a"), out("y")])
        nmos("M1", "core", d = "vdd", g = "g", s = "vss", b = "vss", w = 2000, l = {length}, fingers = 2)
        instance("X2", child("inv"), a = "a", y = "y", vdd = "vdd", vss = "vss")
        intents([forward_biased("M1", "d", why = "a test's")])
    """


class HierarchyTest(unittest.TestCase):
    """The tap distance near a marked diffusion on the assembled cell, on
    gf180mcuD: the inverter's PMOS, tapped above alone, beside a marked
    NMOS, a child's or the parent's own, falls short of IO.1 (b)'s 2 um,
    which neither child finds alone."""

    maxDiff = None

    def test_each_child_passes_alone(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        self.assertTrue(_marked_cell(pdk).frozen)
        self.assertTrue(_inverter_cell(pdk).frozen)

    def test_a_marked_child_beside_another_child(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        params = units.um(1)
        with self.assertRaises(LayoutError) as raised:
            _draw_stick(
                children(params, pdk),
                params,
                pdk,
                _LATCHUP_CHILDREN,
                name="latchup_children.stk",
                children=(_marked_cell(pdk), _inverter_cell(pdk)),
            )
        self.assertEqual(
            str(raised.exception).strip(),
            "draw on latchup_children.stk exited 1: The layout of "
            "//ledare/layout:latchup_children on gf180mcuD can't be drawn "
            "from its stick diagram, latchup_children.stk (step draw): "
            "nothing that reads the layout can be built until it can.\n"
            "children_0ae5e19f8011:\n"
            "  the diffusion on vdd, y from (3.98, 4.575) to (5.14, 6.035) "
            "um, within 15 um of a marked NMOS's diffusion, is 2.4712 um at "
            "its furthest point from the contacts of its n-well's nearest "
            "tap, where GF180MCU design manual, the I/O latch-up rules "
            "(IO.1 to IO.4) ask at most 2 um: draw its row between two tap "
            "rows of its n-well's taps, a tap on each side of its fingers, "
            "or its fingers narrower\n"
            "  port vdd, g, vss, a, y has no pin\n\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            "instances('X1 X2', name='children'): active y = 0 to 9.075 um\n"
            "minimum gaps (nm): ()",
        )

    def test_a_parent_s_marked_row_beside_a_child(self) -> None:
        pdk = pdk_lib.load("gf180mcuD")
        params = units.um(1)
        with self.assertRaises(LayoutError) as raised:
            _draw_stick(
                beside(params, pdk),
                params,
                pdk,
                _LATCHUP_BESIDE,
                name="latchup_beside.stk",
                children=(_inverter_cell(pdk),),
            )
        self.assertEqual(
            str(raised.exception).strip(),
            "draw on latchup_beside.stk exited 1: The layout of "
            "//ledare/layout:latchup_beside on gf180mcuD can't be drawn from "
            "its stick diagram, latchup_beside.stk (step draw): nothing that "
            "reads the layout can be built until it can.\n"
            "beside_d3d5e35f1ea3:\n"
            "  the diffusion on vdd, y from (-0.58, 4.575) to (0.58, 6.035) "
            "um, within 15 um of a marked NMOS's diffusion, is 2.4712 um at "
            "its furthest point from the contacts of its n-well's nearest "
            "tap, where GF180MCU design manual, the I/O latch-up rules "
            "(IO.1 to IO.4) ask at most 2 um: draw its row between two tap "
            "rows of its n-well's taps, a tap on each side of its fingers, "
            "or its fingers narrower\n"
            "  port a, y has no pin\n\n"
            "Rows:\n"
            "Native rows (top to bottom):\n"
            'tap("vdd", name="otop", ring="otop", around="ringtop"): active '
            "y = 15.72 to 17.72 um\n"
            'tap("vss", name="ringtop", ring="ringtop"): active y = 15.04 to '
            "15.4 um\n"
            'row("M1", sd="down", name="m1"): active y = 12.575 to 13.575 '
            "um; furthest point (-0.704375, 13.3406) um, tap distance 1.775 "
            "um, limit 20 um, held by tap rows bottom and ringtop\n"
            'tap("vss", name="bottom", ring="ringtop"): active y = 11.285 to '
            "11.645 um\n"
            'tap("vdd", name="obot", ring="otop", around="ringtop"): active '
            "y = 8.965 to 10.965 um\n"
            "instances('X2', name='child'): active y = 0 to 7.485 um\n"
            "gaps (nm): (310, 985, 700, 310, 1480), stated as (auto, auto, "
            "auto, auto, auto)",
        )


if __name__ == "__main__":
    unittest.main()
