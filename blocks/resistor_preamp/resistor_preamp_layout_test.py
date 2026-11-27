"""The resistor-load preamplifier's layout, drawn from its stick diagram
(resistor_preamp.stk): its pins reach the edges that its schematic
declares in the cell that its layout action drew; and, drawn in the
test's process as a tool draws the block (ledare/layout/stick/diagram.py,
`DiagramLayout`), each of the loads' terminals is left on m2 by one
landing of two cuts, vdd's strap spans strap to strap as wide as the
parameters state and the outputs' as wide as the diagram states, a parent
reaches every pin from outside the cell that the build drew (a diagram
parent each net's only pin, a Python parent both of each supply's), its
`require`s refuse the tail ratio and finger counts that it isn't written
for and parameters without a vdd width, it draws other sizes, and the rows
refuse longer bias devices, as the written order or the tap distance does.

What the layout draws is pinned by the block's layout golden. The tests
of Ledare that use the diagram are in framework_tests.

    resistor_preamp_layout_test --cells=<rlocation> --diagram=<rlocation>
        --parent=<rlocation> --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import sys
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.resistor_preamp import resistor_preamp_parameters
from blocks.resistor_preamp.resistor_preamp import resistor_preamp
from blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ledare import units
from ledare.layout import cell_pb2
from ledare.layout.cell import from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.devices import primitives
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.stick import diagram
from ledare.pdk import pdk as pdks
from ledare.schematic.schematic import (
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
    supply,
)

_PDK = "sky130A"
_BLOCK = "//blocks/resistor_preamp:resistor_preamp"


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


class _Files:
    """The test's files, from its arguments: the cells that the layout
    action drew, and what draws the diagram and its test's parent's
    (resistor_preamp_parent.stk) in the test's process."""

    cells: Path
    diagram: diagram.Diagram
    parent: diagram.Diagram
    programs: diagram.Programs


def params() -> ResistorPreampParameters:
    return resistor_preamp_parameters.parameters(_PDK)


def _layout() -> diagram.DiagramLayout:
    """What draws the block from its diagram, afresh: a `DiagramLayout`
    keeps each cell that it draws."""
    return diagram.DiagramLayout(resistor_preamp, _Files.diagram, _Files.programs)


def _draw(p: ResistorPreampParameters) -> diagram.DrawnLayout:
    """The block drawn from its diagram at `p`."""
    return _layout().draw(p, pdks.load(_PDK))


@functools.cache
def _drawn() -> diagram.DrawnLayout:
    """The block drawn from its diagram at its parameters."""
    return _draw(params())


@generator(
    parameters=ResistorPreampParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ],
)
def parent(p: ResistorPreampParameters, pdk: pdks.Pdk, netlist: Netlist) -> None:
    """A block that places one preamplifier, its ports the preamplifier's."""
    child = resistor_preamp(p, pdk)
    netlist.add("X", child, **{port: port for port in child.pins})


class ResistorPreampLayoutTest(unittest.TestCase):
    def test_pins_reach_their_edges(self) -> None:
        # vdd and vss a strap each side over the cell's height; the outputs
        # from the loads to the top edge, where the schematic joins them, the
        # left one of outn and the right one of outp; the inputs and ibias
        # from the rows to the bottom edge, where it joins them, inn's on the
        # left, inp's on the right and ibias's on the axis. All m3.
        cell = from_library(cell_pb2.Library.FromString(_Files.cells.read_bytes()))
        box = cell.bbox
        pins = sorted(
            (pin.net, pin.layer, pin.rect.y0 == box.y0, pin.rect.y1 == box.y1)
            for pin in cell.pins
        )
        self.assertEqual(
            pins,
            sorted(
                [(net, "m3", True, True) for net in ("vdd", "vdd", "vss", "vss")]
                + [(net, "m3", False, True) for net in ("outn", "outp")]
                + [(net, "m3", True, False) for net in ("ibias", "inn", "inp")]
            ),
        )
        x = {pin.net: pin.rect.cx for pin in cell.pins if pin.net[-1] in "np"}
        self.assertLess(x["outn"], 0)
        self.assertLess(x["inn"], 0)
        self.assertEqual(x["outp"], -x["outn"])
        self.assertEqual(x["inp"], -x["inn"])
        (ibias,) = [pin for pin in cell.pins if pin.net == "ibias"]
        self.assertEqual(ibias.rect.cx, 0)

    def test_each_load_terminal_is_left_by_one_landing_on_m2(self) -> None:
        # Where the whole tail runs through one load, as with the inputs
        # held apart (the spec's steered states), a single cut of via1 would
        # carry 1.40 of SKY130's limit: so each of the loads' terminals is
        # left on m2 by one landing of two cuts, which share its current
        # (README.md, "Electromigration"), where the picture landed each
        # twice, which a diagram can't; and the loads' nets have no m1 but
        # their terminals' and the landings' pads. So vdd's two upper
        # terminals hold four cuts of via1, and each output's lower one two.
        drawn = _drawn()
        native = drawn.native_rows
        assert native is not None
        (loads,) = [r.envelope for r in native.rows if r.declaration.name == "loads"]
        for net, count in (("vdd", 4), ("outn", 2), ("outp", 2)):
            with self.subTest(net=net):
                terminals = Rect.bounding(
                    s.rect
                    for s in native.shapes
                    if s.net == net and s.layer == "m1" and s.rect.overlaps(loads)
                )
                near = [
                    s
                    for s in drawn.cell.shapes
                    if s.net == net and s.rect.overlaps(loads)
                ]
                m1 = [s.rect for s in near if s.layer == "m1"]
                self.assertTrue(
                    all(terminals.contains(r) for r in m1), [str(r) for r in m1]
                )
                cuts = [s.rect for s in near if s.layer == "via1"]
                self.assertEqual(len(cuts), count)
                self.assertTrue(all(terminals.contains(r) for r in cuts))

    def test_the_loads_straps_are_as_wide_as_stated(self) -> None:
        # vdd's strap over the loads is one m2 wire from strap to strap,
        # through the upper terminals' landings, as wide as the parameters
        # state (`vdd_width`), so that no strap's current has to pass a
        # landing's cut and the terminal's m1 to reach the far load; and
        # each output's strap from its lower terminal to its column is m2
        # 170 nm wide, the strap's own width, where one strap at m2's least
        # width carried 1.03 of SKY130's limit, steered; the outputs' other
        # m2, their crossing's and the quads' tracks, stays at m2's least
        # width, 140 nm.
        cell = _drawn().cell
        straps = sorted(
            (pin.rect for pin in cell.pins if pin.net == "vdd"), key=lambda r: r.x0
        )
        runs = [
            s.rect
            for s in cell.shapes
            if s.net == "vdd"
            and s.layer == "m2"
            and s.rect.x0 <= straps[0].x0
            and s.rect.x1 >= straps[1].x1
        ]
        self.assertEqual([r.height for r in runs], [300])
        for net in ("outn", "outp"):
            with self.subTest(net=net):
                widths = {
                    min(s.rect.width, s.rect.height)
                    for s in cell.shapes
                    if s.net == net and s.layer == "m2"
                }
                self.assertEqual(min(widths), 140)
                self.assertIn(170, widths)

    def test_vdd_width_sizes_its_wires_from_m2_up(self) -> None:
        # The parameters state vdd's width (`vdd_width`), which sizes the
        # strap over the loads and the straps at the cell's edges, vdd's
        # pins.
        p = params()
        p.vdd_width.CopyFrom(units.um(0.6))
        cell = _draw(p).cell
        straps = {pin.rect.width for pin in cell.pins if pin.net == "vdd"}
        self.assertEqual(straps, {600})

    def test_refuses_parameters_without_a_vdd_width(self) -> None:
        # Unset, each layer's least width would carry 1.08 of the limit; a
        # width is more than 0. The diagram's `require` refuses both, which
        # its front end checks before it declares any row.
        for nm in (None, 0):
            with self.subTest(nm=nm):
                p = params()
                if nm is None:
                    p.ClearField("vdd_width")
                else:
                    p.vdd_width.nm = nm
                with self.assertRaises(diagram.DiagramError) as raised:
                    _draw(p)
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertIn("the parameters give vdd_width", str(raised.exception))

    def test_refuses_what_the_diagram_isnt_written_for(self) -> None:
        # The diagram is written for the parameter file's tail ratio and
        # finger counts: the tail's columns within the replica's row's ends
        # and beside the reference's, the supplies' straps within the tail
        # rows' ends and beside the replica's, which other counts order
        # otherwise. Its `require` refuses them, before any row is declared.
        # A tail ratio of 4 is the proto's default.
        for change in (
            "input { fingers: 8 }",
            "input { fingers: 32 }",
            "tail_ratio: 2",
            "tail_ratio: 4",
            "tail_ratio: 16",
            "bias { fingers: 4 }",
        ):
            with self.subTest(change=change):
                p = params()
                text_format.Merge(change, p)
                with self.assertRaises(diagram.DiagramError) as raised:
                    _draw(p)
                self.assertEqual(raised.exception.stage, "declarations")
                self.assertIn(
                    "the diagram is written for the parameter file's tail ratio",
                    str(raised.exception),
                )

    def test_draws_other_sizes(self) -> None:
        # The pair's width, the loads' length, the bias devices' width and
        # one strip a load move contacts and rows, which the lowering places
        # the routing on; the draw finishes the cell, checking opens, shorts
        # and every device's terminals. The picture refused one strip a
        # load, as it landed each terminal twice, which one strip's head is
        # too narrow to hold.
        for change in (
            {"input.w": 32, "load_length": 2},
            {"input.w": 96, "load_length": 3},
            {"bias.w": 9.6},
        ):
            with self.subTest(change=change):
                p = params()
                for field, value in change.items():
                    *path, last = field.split(".")
                    target = p
                    for name in path:
                        target = getattr(target, name)
                    getattr(target, last).CopyFrom(units.um(value))
                self.assertGreater(_draw(p).cell.bbox.width, 0)
        p = params()
        p.load_multiplier = 1
        native = _draw(p).native_rows
        assert native is not None
        self.assertEqual(native.strips, {"R1": 1, "R2": 1})

    def test_draws_longer_bias_devices_up_to_the_tap_distance(self) -> None:
        # Bias devices 1 um long widen the tail's rows, whose outer tail
        # contacts, which the tail's columns stand over, then fall beyond
        # the replica's and the reference's rows: the columns are unordered
        # against both, so the diagram draws them, where it refused them
        # when it wrote the columns within the replica's ends and beside the
        # reference's. The bias sweep's longer ones, 16/1 um
        # (sweeps/bias.txtpb), set the replica's and the reference's rows so
        # tall that, with the 56 um input pair, the replica's furthest point
        # is 6.862 um from the tap rows either side of them, beyond sky130A's
        # 6 um, which the rows refuse (README.md, "Reproducing comparisons").
        p = params()
        p.bias.w.CopyFrom(units.um(9.6))
        p.bias.l.CopyFrom(units.um(1))
        self.assertTrue(_draw(p).cell.shapes)
        p.bias.w.CopyFrom(units.um(16))
        with self.assertRaises(diagram.DiagramError) as raised:
            _draw(p)
        self.assertEqual(raised.exception.stage, "placement")
        self.assertRegex(
            str(raised.exception), r"is 6\.862 um from .* sky130A allows 6 um"
        )

    def test_a_diagram_parent_reaches_its_single_pins(self) -> None:
        # A diagram parent, resistor_preamp_parent.stk, places the
        # preamplifier as a row of one cell, as its build drew it, which
        # leaves no layer open: it reaches each pin that is its net's only
        # one from outside the cell, an m3 column standing on the pin, out
        # of the edge that the pin reaches, to an m4 track beyond it, the
        # parent's port. vdd's and vss's two pins each, of which a diagram
        # can't pick one, are passed through (`pass_through`).
        pdk = pdks.load(_PDK)
        built = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        children = ChildCells([ChildCell.of_library(built, "the preamplifier's build")])
        drawn = diagram.DiagramLayout(parent, _Files.parent, _Files.programs).draw(
            params(), pdk, children
        )
        joined = ("inp", "inn", "outp", "outn", "ibias")
        own = {s.net for s in drawn.cell.shapes if s.layer == "m4"}
        self.assertEqual(own, set(joined))
        self.assertEqual(
            sorted(pin.net for pin in drawn.cell.pins),
            sorted([*joined, "vdd", "vdd", "vss", "vss"]),
        )

    def test_a_parent_joins_both_pins_of_each_supply(self) -> None:
        # vdd's and vss's two pins each, of which a diagram parent can't pick
        # one (test_a_diagram_parent_reaches_its_single_pins), reach both of
        # the cell's edges: a parent whose shapes the test writes into its
        # cell, then finishes, places the cell that the build drew
        # (`Cell.place`), runs each pin on in m3 past an edge,
        # vdd's past the top and vss's past the bottom, and joins the two by
        # m4 beyond the box, a via on each, the others' pins its own. The
        # child joins each pair inside it, so `finish` would pass with one of
        # them taken: each pin's run and via are asserted.
        pdk = pdks.load(_PDK)
        block = parent(params(), pdk)
        built = cell_pb2.Library.FromString(_Files.cells.read_bytes())
        given = ChildCell(resistor_preamp, params(), built, "the preamplifier's build")
        enclosing = Layout(block, pdk, ChildCells([given]))
        placed = enclosing.cell.place(
            "X", enclosing.children.cell("X", block.instance("X"), pdk)
        )
        # Written into the enclosing cell, then finished, which checks it.
        own = enclosing.cell
        block_shape = cell_pb2.Shape.BLOCK
        generated = cell_pb2.Shape.GENERATED
        for pin in placed.pins():
            if pin.net not in ("vdd", "vss"):
                own.add(pin.layer, pin.rect, pin.net, block_shape)
                own.pin(pin.net, pin.layer, pin.rect)
        tech = enclosing.tech
        box = placed.bbox
        half = tech.width("m4") // 2

        def even(width: int) -> int:
            """`width` rounded up to an even number of grid steps, as a
            wire is drawn, so that it is centred on its points."""
            return -(-width // (2 * tech.grid)) * 2 * tech.grid

        for net, edge, y in (
            ("vdd", box.y1, tech.snap_up(box.y1 + 1000)),
            ("vss", box.y0, tech.snap_down(box.y0 - 1000)),
        ):
            xs = [tech.snap_down(pin.rect.cx) for pin in placed.pins(net)]
            for x, pin in zip(xs, placed.pins(net), strict=True):
                w = even(pin.rect.width) // 2
                run = Rect(x - w, min(edge, y) - w, x + w, max(edge, y) + w)
                own.add("m3", run, net, generated)
                for s in primitives.via(tech, "m3", "m4", x, y, net):
                    own.add(s.layer, s.rect, s.net, generated)
            w = even(tech.width("m4")) // 2
            own.add("m4", Rect(min(xs) - w, y - w, max(xs) + w, y + w), net, generated)
            own.pin(net, "m4", Rect(min(xs) - half, y - half, max(xs) + half, y + half))
        cell = enclosing.finish()
        cut = tech.cut_between("m3", "m4").name
        for net in ("vdd", "vss"):
            pins = placed.pins(net)
            self.assertEqual(len(pins), 2, net)
            for pin in pins:
                with self.subTest(net=net, pin=str(pin.rect)):
                    own = [
                        s
                        for s in cell.shapes
                        if s.net == net
                        and pin.rect.x0 <= s.rect.x0
                        and s.rect.x1 <= pin.rect.x1
                    ]
                    # The pin's run on m3, from on it out of the box.
                    self.assertTrue(
                        [
                            s
                            for s in own
                            if s.layer == "m3"
                            and s.rect.overlaps(pin.rect)
                            and not box.contains(s.rect)
                        ],
                        own,
                    )
                    # A via on the run, beyond the box.
                    self.assertTrue(
                        [s for s in own if s.layer == cut and not box.overlaps(s.rect)],
                        own,
                    )


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", required=True)
    p.add_argument("--diagram", required=True)
    p.add_argument("--parent", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.cells = _runfile(args.cells)
    _Files.diagram = diagram.Diagram(
        _runfile(args.diagram), _runfile(args.descriptors), (_PDK,), _BLOCK
    )
    _Files.parent = diagram.Diagram(
        _runfile(args.parent),
        _runfile(args.descriptors),
        (_PDK,),
        "//blocks/resistor_preamp:resistor_preamp_layout_test's parent",
    )
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
