# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The resistor-load preamplifier's layout, drawn from its stick diagram
(resistor_preamp.stk): its pins reach the edges that its schematic
declares in the cell that its layout action drew; and, drawn in the
test's process as a tool draws the block
(ledare/layout/drawers/diagram_drawer.py, `DiagramLayout`), each of the
loads' terminals is left on m2 by one landing of two cuts, vdd's strap spans
strap to strap as wide as the parameters state and the outputs' as wide as
the diagram states, a parent reaches every pin from outside the cell that
the build drew (a diagram parent each net's only pin, a procedural script
parent both of each supply's), its `require`s refuse the tail ratio and
finger counts that it isn't written for and parameters without a vdd width,
it draws other sizes, and the rows refuse longer bias devices, as the
written order or the tap distance does. Both parents' extractions put the
placed preamplifier's pins at points of their networks, each a weighted mean
of the netlist's nodes: the supply parent's `vdd`, of two shapes and a stub,
and its passed-through `ibias`, and the diagram parent's `ibias`, on a
junction that the reduction takes out, each held to Magic's own runs
(`PinPointsTest`); and a reading of the supply parent's placed `vdd` and
`ibias`, `DUT/X.vdd`, as the PDK's compile program binds it, is each of
those points' nodes at its weight over the number of points
(proposals/done/names_and_terminals.md, step 5).

What the layout draws is pinned by the block's layout golden. The tests
of Ledare that use the diagram are in framework_tests.

    resistor_preamp_layout_test --cells=<rlocation> --diagram=<rlocation>
        --parent=<rlocation> --supply-parent=<rlocation> --host=<rlocation>
        --descriptors=<rlocation> --stick-declarations=<rlocation>
        --stick-expand=<rlocation> --pdk-descriptors=<rlocation>
        --draw=<rlocation> --magic=<rlocation>
"""

from __future__ import annotations

import argparse
import functools
import os
import sys
import tempfile
import unittest
from pathlib import Path

from google.protobuf import text_format
from python.runfiles import runfiles

from blocks.resistor_preamp.resistor_preamp_pb2 import ResistorPreampParameters
from ledare import block as block_lib
from ledare import units
from ledare.circuit import circuit_pb2, extraction_pb2
from ledare.layout import (
    cell_pb2,
    extracted,
    extraction_check,
    gds,
    physical_interface_pb2,
    pin_points_check,
)
from ledare.layout.cell import Cell, from_library
from ledare.layout.child_cells import ChildCell, ChildCells
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.geometry import Rect
from ledare.layout.stick import diagram
from ledare.layout.tech import Tech
from ledare.pdk import testing as pdk_testing
from ledare.schematic.procedural.testing import schematic_script
from ledare.sim import index_pb2, kernel, simulations_pb2
from ledare.sim.compile import compile_pb2
from ledare.spec.conditions import nominal
from ledare.spec.measurements.framework.protocol import condition_proto, fixture_proto

RESISTOR_PREAMP = block_lib.load("//blocks/resistor_preamp:resistor_preamp")
resistor_preamp = RESISTOR_PREAMP.generator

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
    action drew, and what draws the diagram and its test's parents
    (resistor_preamp_parent.stk, resistor_preamp_supply_parent.stk.star) in
    the test's process."""

    cells: Path
    physical_interface: Path
    interface_identity: Path
    diagram: diagram.Diagram
    parent: diagram.Diagram
    supply_parent: diagram.Diagram
    host: Path
    programs: diagram.Programs
    magic: Path


def params() -> ResistorPreampParameters:
    return RESISTOR_PREAMP.parameters(_PDK, ResistorPreampParameters)


def _layout() -> diagram_drawer.DiagramLayout:
    """What draws the block from its diagram, afresh: a `DiagramLayout`
    keeps each cell that it draws."""
    return diagram_drawer.DiagramLayout(
        resistor_preamp, _Files.diagram, _Files.programs
    )


def _draw(p: ResistorPreampParameters) -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram at `p`."""
    return _layout().draw(p, pdk_testing.load(_PDK))


@functools.cache
def _built_cell() -> Cell:
    """The cell that the layout action drew."""
    return from_library(cell_pb2.Library.FromString(_Files.cells.read_bytes()))


def _built_children() -> ChildCells:
    """The built preamplifier cell bound with its checked physical interface."""
    built = cell_pb2.Library.FromString(_Files.cells.read_bytes())
    iface = physical_interface_pb2.PhysicalInterface.FromString(
        _Files.physical_interface.read_bytes()
    )
    expected = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
        _Files.interface_identity.read_bytes()
    )
    return ChildCells(
        [
            ChildCell.of_library(
                built,
                "the preamplifier's build",
                field="preamp",
                target_label=expected.target_label,
                physical_interface=iface,
                expected_identity=expected,
            )
        ]
    )


@functools.cache
def _drawn() -> diagram_drawer.DrawnLayout:
    """The block drawn from its diagram at its parameters."""
    return _draw(params())


parent = schematic_script(
    "parent",
    """
    ports([
        inp("inp"),
        inp("inn"),
        out("outp"),
        out("outn"),
        bias("ibias"),
        supply("vdd"),
        ground("vss"),
    ])
    instance(
        "X",
        child("preamp"),
        inp = net("inp"),
        inn = net("inn"),
        outp = net("outp"),
        outn = net("outn"),
        ibias = net("ibias"),
        vdd = net("vdd"),
        vss = net("vss"),
    )
    """,
    parameters=ResistorPreampParameters,
    children={"preamp": resistor_preamp},
    module=__name__,
)


class ResistorPreampLayoutTest(unittest.TestCase):
    def test_pins_reach_their_edges(self) -> None:
        # vdd and vss a strap each side over the cell's height; the outputs
        # from the loads to the top edge, where the schematic joins them, the
        # left one of outn and the right one of outp; the inputs and ibias
        # from the rows to the bottom edge, where it joins them, inn's on the
        # left, inp's on the right and ibias's on the axis. All m3.
        cell = _built_cell()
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
        rows = drawn.lowered_rows
        assert rows is not None
        (loads,) = [Rect.of(r.envelope) for r in rows.rows if r.name == "loads"]
        for net, count in (("vdd", 4), ("outn", 2), ("outp", 2)):
            with self.subTest(net=net):
                terminals = Rect.bounding(
                    Rect.of(s.rect)
                    for s in rows.shapes
                    if s.net == net
                    and s.layer == "m1"
                    and Rect.of(s.rect).overlaps(loads)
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
        cell = _built_cell()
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
        drawn = _draw(p)
        non_resistors = {
            d.name
            for d in drawn.schematic.module.netlist.devices
            if not d.HasField("pdk_resistor")
        }
        self.assertEqual(
            {k: v for k, v in drawn.drawn.items() if k not in non_resistors},
            {"R1": 1, "R2": 1},
        )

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
        # parent's port. vdd's and vss's two sites each are forwarded through
        # the wrapper interface (`forward(port("X.vdd"))`, `forward(port("X.vss"))`).
        pdk = pdk_testing.load(_PDK)
        children = _built_children()
        drawn = diagram_drawer.DiagramLayout(
            parent, _Files.parent, _Files.programs
        ).draw(params(), pdk, children)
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
        # the cell's edges: a procedural parent
        # (resistor_preamp_supply_parent.stk.star) places the cell that the
        # build drew, runs each pin on in m3 past an edge, vdd's past the top
        # and vss's past the bottom, and joins the two by m4 beyond the box,
        # a via on each, passing the others' pins through. The child joins
        # each pair inside it, so `finish` would pass with one of them taken:
        # each pin's run and via are asserted.
        pdk = pdk_testing.load(_PDK)
        children = _built_children()
        drawn = script_drawer.ScriptLayout(
            parent,
            _Files.supply_parent,
            _Files.host,
            draw_program=_Files.programs.draw,
        ).draw(params(), pdk, children)
        cell = drawn.cell
        (placed,) = cell.instances
        box = placed.bbox
        cut = Tech(pdk).cut_between("m3", "m4").name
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


def _diagram_parent() -> Cell:
    """The diagram parent (resistor_preamp_parent.stk) drawn around the
    cell that the build drew."""
    children = _built_children()
    return (
        diagram_drawer.DiagramLayout(parent, _Files.parent, _Files.programs)
        .draw(params(), pdk_testing.load(_PDK), children)
        .cell
    )


def _supply_parent() -> Cell:
    """The procedural parent (resistor_preamp_supply_parent.stk.star) that
    joins both pins of each supply, drawn around the cell that the build
    drew."""
    children = _built_children()
    return (
        script_drawer.ScriptLayout(
            parent, _Files.supply_parent, _Files.host, draw_program=_Files.programs.draw
        )
        .draw(params(), pdk_testing.load(_PDK), children)
        .cell
    )


def _extracted(cell: Cell, name: str) -> tuple[extraction_pb2.Extraction, Path]:
    """`cell` extracted as its action extracts a layout, in a working
    directory of its own that the extraction keeps, beside the GDS that it
    read, `<name>.gds`: its typed result, and the working directory."""
    pdk = pdk_testing.load(_PDK)
    directory = Path(tempfile.mkdtemp(prefix=name, dir=os.environ.get("TEST_TMPDIR")))
    path = directory / f"{name}.gds"
    gds.write(cell, Tech(pdk), path)
    workdir = directory / "work"
    written = extraction_check.extract_parasitics(_Files.magic, pdk, path, workdir)
    return extraction_pb2.Extraction.FromString(written.read_bytes()), workdir


@functools.cache
def _diagram_parent_extracted() -> tuple[extraction_pb2.Extraction, Path]:
    """The diagram parent extracted (`_extracted`)."""
    return _extracted(_diagram_parent(), "diagram_parent")


def _points(
    extraction: extraction_pb2.Extraction, pin: str
) -> list[tuple[int, int, int, dict[str, float]]]:
    """The points of the placed preamplifier's pin `pin`: each one's shape,
    its place in nm and the nodes that it reads, by name, with their
    weights."""
    (found,) = [p for p in extraction.pins if p.instance == "X" and p.pin == pin]
    return [
        (point.shape, point.x_nm, point.y_nm, {n.node: n.weight for n in point.nodes})
        for point in found.points
    ]


def _bound(
    extraction: extraction_pb2.Extraction, pin: str
) -> list[tuple[tuple[str, ...] | None, float]]:
    """The nodes that the PDK's compile program binds a reading of the
    placed preamplifier's pin `pin`, `DUT/X.<pin>`, to, each by its name from
    the testbench and with its weight, none of the testbench's ground: of the
    supply parent extracted as `extraction`, placed as `DUT` in a testbench
    of it alone, its ports on nets of their names, as a post-layout pool
    places a block, annotated by its schematic and its placed blocks' pins'
    points (`Annotated.pins`; proposals/done/names_and_terminals.md, step 5)."""
    pdk = pdk_testing.load(_PDK)
    schematic = fixture_proto(parent(params(), pdk)).testbench
    (top,) = [m for m in schematic.modules if m.name == schematic.top]

    def net(port: circuit_pb2.Port) -> str:
        return "gnd" if port.role == circuit_pb2.Port.GROUND else port.name

    dut = circuit_pb2.Module(
        name=extraction.subcircuit,
        kind=circuit_pb2.Module.MANUFACTURABLE,
        ports=list(top.ports),
        cards=extracted.cards_of(extraction),
    )
    bench = circuit_pb2.Module(
        name="readings_bench",
        kind=circuit_pb2.Module.TESTBENCH,
        ports=[
            circuit_pb2.Port(
                name="gnd",
                direction=circuit_pb2.Port.INOUT,
                role=circuit_pb2.Port.GROUND,
            )
        ],
        netlist=circuit_pb2.Netlist(
            nets=sorted({net(port) for port in top.ports}),
            instances=[
                circuit_pb2.Instance(
                    name="DUT",
                    module=dut.name,
                    connections=[
                        circuit_pb2.Connection(port=port.name, net=net(port))
                        for port in top.ports
                    ],
                )
            ],
        ),
    )
    fixture = compile_pb2.Fixture(
        testbench=circuit_pb2.Package(top=bench.name, modules=[bench, dut]),
        annotated=[
            compile_pb2.Annotated(
                module=dut.name,
                schematic=schematic,
                pins=[
                    compile_pb2.PlacedPin.FromString(found.SerializeToString())
                    for found in extraction.pins
                ],
            )
        ],
    )
    (condition,) = nominal.resolve(pdk)
    stage = simulations_pb2.StageSimulations(
        fixtures=[fixture],
        simulations=[
            simulations_pb2.StageSimulation(
                invocation="read/0/pin/0",
                fixture=0,
                condition=condition_proto(condition),
                simulation=compile_pb2.Simulation(
                    analyses=[compile_pb2.Analysis(op=compile_pb2.Op())],
                    readings=[f"DUT/X.{pin}"],
                ),
            )
        ],
    )
    directory = Path(tempfile.mkdtemp(prefix="read", dir=os.environ.get("TEST_TMPDIR")))
    found, _ = kernel.compile_batch(
        stage.SerializeToString(deterministic=True), kernel.simulator(pdk), directory
    )
    index = index_pb2.Compiled.FromString(found.index.read_bytes())
    (bindings,) = index.bindings
    (reading,) = bindings.readings
    return [
        (tuple(term.node.name) if term.HasField("node") else None, term.weight)
        for term in reading.terms
    ]


def _recorded(
    extraction: extraction_pb2.Extraction, pin: str
) -> list[tuple[tuple[str, ...] | None, float]]:
    """What the extraction records of the placed preamplifier's pin `pin`,
    as a reading reads it: each point's nodes, in order, each its weight
    over the number of points, a node that is a port of the parent the
    testbench's net that it is on, the ground's none, and any other the
    parent's own node, inside `DUT`."""
    ports = {p.name: p for p in parent(params(), pdk_testing.load(_PDK)).module.ports}
    (found,) = [p for p in extraction.pins if p.instance == "X" and p.pin == pin]
    count = len(found.points)
    terms: list[tuple[tuple[str, ...] | None, float]] = []
    for point in found.points:
        for node in point.nodes:
            port = ports.get(node.node)
            if port is not None and port.role == circuit_pb2.Port.GROUND:
                named = None
            elif port is not None:
                named = (node.node,)
            else:
                named = ("DUT", node.node)
            terms.append((named, node.weight / count))
    return terms


class PinPointsTest(unittest.TestCase):
    """Where the parents' extractions put the placed preamplifier's pins
    (decisions/signoff.md, "A placed block's pin is read at points of its
    net's network, ..."): each pin's points read the parent's nodes, weighted,
    Magic's files are the same without the points, and each point's reading
    of the reduced network is its own node's voltage in the network as cut,
    at DC, within what Magic's approximate changes allow
    (ledare/layout/pin_points_check.py)."""

    def _held_to_magic(self, workdir: Path) -> None:
        pdk = pdk_testing.load(_PDK)
        self.assertEqual(pin_points_check.unchanged(_Files.magic, pdk, workdir), [])
        reference = pin_points_check.rerun(
            _Files.magic,
            pdk,
            workdir,
            workdir.parent / "reference",
            pin_points_check.as_reference,
        )
        found = pin_points_check.readings(workdir, reference)
        (points,) = workdir.glob("*.res.points")
        given = sum(
            1 for line in points.read_text().splitlines() if line.startswith("point ")
        )
        # Every point is held: each net is driven at two places at least.
        self.assertEqual(len(found), given)
        for reading in found:
            with self.subTest(point=reading.point):
                self.assertLessEqual(
                    abs(reading.reduced - reading.reference), reading.tolerance
                )

    def test_a_supply_parent_reads_its_passed_through_pin_and_a_stub(self) -> None:
        extraction, workdir = _extracted(_supply_parent(), "supply_parent")
        # ibias, which the parent passes through as its own pin, spans two
        # tiles. With port attachment centred on the pin rectangle rather than
        # shorted across every tile (extresist_port_center.patch), the lower
        # tile carrying the centred port reads the port alone, while the upper
        # tile reads a weighted combination of the port and its network.
        ibias = sorted(_points(extraction, "ibias"), key=lambda p: p[2])
        self.assertGreater(len(ibias), 1)
        for _, _, _, weights in ibias:
            self.assertTrue(
                all(n == "ibias" or n.startswith("ibias.") for n in weights), weights
            )
            self.assertTrue(all(w > 0 for w in weights.values()), weights)
            self.assertAlmostEqual(sum(weights.values()), 1.0, places=9)
        self.assertEqual(ibias[0][3], {"ibias": 1.0})
        self.assertIn("ibias", ibias[-1][3])
        self.assertGreater(len(ibias[-1][3]), 1)
        # vdd, a pin of two shapes, has points of both, each on vdd's network.
        vdd = _points(extraction, "vdd")
        self.assertEqual({p[0] for p in vdd}, {0, 1})
        for shape in (0, 1):
            own = sorted((p for p in vdd if p[0] == shape), key=lambda p: p[2])
            self.assertGreater(len(own), 1)
            for _, _, _, weights in own:
                self.assertTrue(
                    all(n == "vdd" or n.startswith("vdd.") for n in weights)
                )
                self.assertAlmostEqual(sum(weights.values()), 1.0, places=9)
            # The lowest tile is a stub that Magic cuts no resistor of, of one
            # breakpoint at its top, where the tile above's point is: both
            # read its node, carried alike through the reduction.
            self.assertEqual(own[0][3], own[1][3])
            self.assertGreater(len(own[0][3]), 1)
        # A reading of each, as the PDK's compile program binds it, is its
        # points' nodes, each at its point's weight over the number of
        # points: vdd's of both shapes, and ibias's, the parent's port, the
        # testbench's net ibias at each.
        for pin in ("vdd", "ibias"):
            with self.subTest(reading=pin):
                bound = _bound(extraction, pin)
                self.assertEqual(bound, _recorded(extraction, pin))
                self.assertAlmostEqual(sum(w for _, w in bound), 1.0, places=12)
        self._held_to_magic(workdir)

    def test_a_diagram_parent_reads_a_junction_that_the_reduction_takes_out(
        self,
    ) -> None:
        extraction, workdir = _diagram_parent_extracted()
        # ibias's points lie on the parent's m3 column, one at the junction
        # of its two tiles, which the reduction takes out in series: each
        # reads the two nodes that the column's resistor runs between, the
        # parent's port and a node of its network, at its share.
        ibias = _points(extraction, "ibias")
        self.assertEqual(len(ibias), 2)
        for _, _, _, weights in ibias:
            self.assertEqual(len(weights), 2)
            self.assertIn("ibias", weights)
            self.assertTrue(all(n.startswith("ibias") for n in weights))
            self.assertTrue(all(0 < w < 1 for w in weights.values()))
        # The higher one, at the junction, is nearer the far node.
        low, high = sorted(ibias, key=lambda p: p[2])
        self.assertGreater(low[3]["ibias"], high[3]["ibias"])
        self._held_to_magic(workdir)

    def test_an_extraction_whose_points_file_magic_cant_write_is_refused(
        self,
    ) -> None:
        # Magic reports a points' file that it can't open, here a directory at
        # its path, and extracts on as without the points, its other files as
        # they are; the extraction refuses the layout without its points.
        _, extracted = _diagram_parent_extracted()
        (res_ext,) = extracted.glob("*.res.ext")
        cell = res_ext.name.removesuffix(".res.ext")
        workdir = extracted.parent / "blocked"
        (workdir / f"{cell}.res.points").mkdir(parents=True)
        with self.assertRaisesRegex(Exception, "wrote no points' file"):
            extraction_check.extract_parasitics(
                _Files.magic,
                pdk_testing.load(_PDK),
                extracted.parent / "diagram_parent.gds",
                workdir,
            )
        log = (workdir / "magic.log").read_text()
        self.assertIn("Couldn't open the points' file", log)
        for name in (res_ext.name, f"{cell}.ext", "extracted.spice"):
            with self.subTest(file=name):
                self.assertEqual(
                    (workdir / name).read_bytes(), (extracted / name).read_bytes()
                )

    def test_a_points_file_of_an_earlier_run_is_never_read(self) -> None:
        # A points' file left in the working directory, read-only and of
        # other weights, which Magic couldn't write over, is taken out before
        # Magic runs: the extraction reads Magic's own, as a fresh run does.
        extraction, extracted = _diagram_parent_extracted()
        (points,) = extracted.glob("*.res.points")
        workdir = extracted.parent / "stale"
        workdir.mkdir()
        stale = workdir / points.name
        stale.write_text(points.read_text().replace(" 0.", " 1."))
        stale.chmod(0o444)
        written = extraction_check.extract_parasitics(
            _Files.magic,
            pdk_testing.load(_PDK),
            extracted.parent / "diagram_parent.gds",
            workdir,
        )
        again = extraction_pb2.Extraction.FromString(written.read_bytes())
        self.assertEqual(list(again.pins), list(extraction.pins))
        self.assertEqual(stale.read_bytes(), points.read_bytes())


def main(argv: list[str]) -> None:
    p = argparse.ArgumentParser()
    p.add_argument("--cells", required=True)
    p.add_argument("--physical-interface", required=True)
    p.add_argument("--interface-identity", required=True)
    p.add_argument("--diagram", required=True)
    p.add_argument("--parent", required=True)
    p.add_argument("--supply-parent", required=True)
    p.add_argument("--host", required=True)
    p.add_argument("--descriptors", required=True)
    p.add_argument("--stick-declarations", required=True)
    p.add_argument("--stick-expand", required=True)
    p.add_argument("--pdk-descriptors", required=True)
    p.add_argument("--draw", required=True)
    p.add_argument("--magic", required=True)
    args, rest = p.parse_known_args(argv[1:])
    _Files.cells = _runfile(args.cells)
    _Files.physical_interface = _runfile(args.physical_interface)
    _Files.interface_identity = _runfile(args.interface_identity)
    _Files.diagram = diagram.Diagram(
        _runfile(args.diagram), _runfile(args.descriptors), (_PDK,), _BLOCK
    )
    _Files.parent = diagram.Diagram(
        _runfile(args.parent),
        _runfile(args.descriptors),
        (_PDK,),
        "//blocks/resistor_preamp:resistor_preamp_layout_test's parent",
    )
    _Files.supply_parent = diagram.Diagram(
        _runfile(args.supply_parent),
        _runfile(args.descriptors),
        (_PDK,),
        "//blocks/resistor_preamp:resistor_preamp_layout_test's supply parent",
        script=True,
    )
    _Files.host = _runfile(args.host)
    _Files.magic = _runfile(args.magic)
    _Files.programs = diagram.Programs(
        _runfile(args.stick_declarations),
        _runfile(args.stick_expand),
        _runfile(args.pdk_descriptors),
        _runfile(args.draw),
    )
    unittest.main(argv=[argv[0], *rest])


if __name__ == "__main__":
    main(sys.argv)
