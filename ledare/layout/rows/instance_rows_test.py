"""Rows of cells in native placement (`native.instances`, Stick's `cells`):
what the declaration refuses and writes as its code; the cells that their
blocks' own layouts drew (testdata/cells.txtpb, latch.txtpb and half.txtpb,
of testdata/cells_circuit.txtpb's modules) placed side by side, each
mirrored and turned as the row says, centred on the axis, a lone cell with
an axis of its own on it, and a mirrored row's halves mirror images about
it; rows that a meet joins edge to edge, their pins touching; their pins as
the row's contacts, on the layout's nets, rails where they span their cells
edge to edge; their bound by layer and their shapes on the layers that they
leave open; their placements; their place among the rows, outside wells;
the row read from its message, and a message's meets as given; a
layout's request of them, which carries its children's cells and the
modules below its own (inputs.py); and a subcell of the layout's stick
diagram, alone in its row (testdata/subcell_chain.txtpb and
subcell_core.txtpb), which the request carries and the pairs' check reads
through its part; and the records of the placed blocks' matched groups and
channels (testdata/matched.txtpb, of matched_circuit.txtpb's modules), held
to what the matching test reads of the finished cell."""

from __future__ import annotations

import os
import unittest
from collections.abc import Sequence

from google.protobuf import text_format

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout import fingers as fingers_lib
from ledare.layout.cell import Cell, Nets, from_library
from ledare.layout.geometry import Rect, Transform
from ledare.layout.rows import (
    declarations_pb2,
    from_message,
    inputs,
    matched_fixture,
    native,
    placement_pb2,
    testing,
)
from ledare.layout.rows.declarations import RowsError, row, tap
from ledare.layout.rows.placed import Gap
from ledare.layout.stick.frontend import part_pb2
from ledare.layout.tech import Tech

_TESTDATA = os.path.join(os.path.dirname(__file__), "testdata")


def _text(name: str, message: cell_pb2.Library | circuit_pb2.Package) -> None:
    with open(os.path.join(_TESTDATA, name)) as f:
        text_format.Parse(f.read(), message)


def _libraries(pdk: str) -> list[cell_pb2.Library]:
    """testdata/cells.txtpb's Library, of double, unit and wide, on
    ``pdk``, and unit's and wide's own, each of its cell; and latch.txtpb's
    and half.txtpb's."""
    double = cell_pb2.Library()
    _text("cells.txtpb", double)
    double.pdk = pdk
    found = [double]
    for name in ("unit", "wide"):
        alone = cell_pb2.Library(pdk=pdk, top=name)
        alone.cells.extend(c for c in double.cells if c.name == name)
        found.append(alone)
    for file in ("latch.txtpb", "half.txtpb"):
        library = cell_pb2.Library()
        _text(file, library)
        library.pdk = pdk
        found.append(library)
    return found


def _package() -> circuit_pb2.Package:
    package = circuit_pb2.Package()
    _text("cells_circuit.txtpb", package)
    return package


def _modules() -> dict[str, circuit_pb2.Module]:
    return {m.name: m for m in _package().modules}


def _place(
    tech: Tech,
    rows: Sequence[native.Native],
    cells: Sequence[cell_pb2.Library] | None = None,
    *,
    module: str = "top",
    gaps: Sequence[Gap] = (),
    meets: Sequence[declarations_pb2.Meet] = (),
    fill_groups: Sequence[declarations_pb2.FillGroup] = (),
) -> native.NativeRows:
    """``rows`` placed on ``tech``, ``gaps`` between them, an inverter's
    MOSFETs and testdata/cells_circuit.txtpb's ``module``'s instances among
    them, with ``cells``, the fixtures' where None, ``meets`` and
    ``fill_groups``."""
    modules = _modules()
    return testing.place(
        tech,
        rows,
        testing.inverter(tech.pdk),
        gaps=gaps,
        instances=list(modules[module].netlist.instances),
        cells=_libraries(tech.pdk.name) if cells is None else cells,
        modules=[m for name, m in modules.items() if name != module],
        meets=meets,
        fill_groups=fill_groups,
    )


def _meet(net: str, half: declarations_pb2.PinSet.Half) -> declarations_pb2.Meet:
    """The DAC's meet of ``net``: the comparator's pins of it over the
    arrays' ``half``'s, written at its diagram's line 9."""
    return declarations_pb2.Meet(
        a=declarations_pb2.PinSet(row="comparator", net=net),
        b=declarations_pb2.PinSet(row="arrays", half=half, net=net),
        source="dac.stk:9",
    )


class DeclarationTest(unittest.TestCase):
    def test_a_row_names_instances_and_how_each_stands(self) -> None:
        stages = native.instances(
            "X1 X2", name="stages", mirrored=("X1",), turned={"X2": 90}
        )
        self.assertEqual(
            (stages.names, stages.right, stages.mirrored, stages.turned),
            (("X1", "X2"), None, ("X1",), (("X2", 90),)),
        )
        self.assertEqual(
            repr(stages),
            "instances('X1 X2', name='stages', mirrored=('X1',), turned={'X2': 90})",
        )
        self.assertEqual(native.instances("X1 | X2", name="pair").right, ("X2",))

    def test_a_row_that_isnt_one_is_refused_after_its_line(self) -> None:
        for names, mirrored, turned, message in (
            ("", (), {}, "names no instances"),
            ("X1 | X2 | X3", (), {}, "2 axes"),
            ("X1 X1", (), {}, "names X1 more than once"),
            ("X1", ("X2",), {}, "mirrors X2, which it doesn't name"),
            (
                "X1",
                "X1",
                {},
                r"mirrored is 'X1'; it names instances, as mirrored=\('X1',\)",
            ),
            ("X1", (), {"X1": 45}, "turns X1 45 degrees"),
            ("X1", (), {"X2": 90}, "turns X2, which it doesn't name"),
        ):
            with self.subTest(names=names, mirrored=mirrored, turned=turned):
                with self.assertRaisesRegex(
                    RowsError, f"instance_rows_test.py:\\d+: .*{message}"
                ):
                    native.instances(names, name="r", mirrored=mirrored, turned=turned)
        with self.assertRaisesRegex(
            RowsError, "turned is .*it gives instances their turns"
        ):
            native.Instances(("X1",), None, "r", turned=(("X1", True),))

    def test_a_row_comes_from_its_message_as_it_was_written(self) -> None:
        message = declarations_pb2.Declarations()
        frame = message.frames.add()
        cells = frame.rows.add().instances
        cells.left.extend(["X1", "X2"])
        cells.name.str = "stages"
        cells.mirrored.append("X2")
        cells.turned.add(instance="X2", degrees=180)
        cells.source = "buffer.stk:5"
        found = from_message.declared(message)
        assert found.rows is not None
        (stages,) = found.rows
        self.assertEqual(
            stages,
            native.instances(
                "X1 X2", name="stages", mirrored=("X2",), turned={"X2": 180}
            ),
        )
        assert isinstance(stages, native.Instances)
        self.assertEqual(stages.source, "buffer.stk:5")

    def test_a_messages_meets_come_from_it_as_given(self) -> None:
        message = declarations_pb2.Declarations()
        comparator = message.frames.add().rows.add().instances
        comparator.left.append("XC")
        comparator.name.str = "comparator"
        meets = (
            _meet("topp", declarations_pb2.PinSet.LEFT),
            _meet("topn", declarations_pb2.PinSet.RIGHT),
        )
        message.meets.extend(meets)
        group = declarations_pb2.FillGroup(instances=["XP", "XN"])
        message.fill_groups.append(group)
        found = from_message.declared(message)
        self.assertEqual(found.meets, meets)
        self.assertEqual(found.fill_groups, (group,))
        # Copies: what changes the message after changes neither.
        message.fill_groups[0].instances.append("XC")
        self.assertEqual(found.fill_groups, (group,))


class PlacementTest(unittest.TestCase):
    def test_cells_stand_side_by_side_centred_their_pins_the_rows_contacts(
        self,
    ) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                tech = testing.tech(pdk)
                stages = native.instances("X1 X2", name="stages")
                found = _place(tech, (stages,))
                placed = found.row(stages)
                self.assertEqual(found.shapes, ())
                self.assertIsNone(placed.rail)
                self.assertEqual(
                    sorted((c.name, c.kind, c.shape.net) for c in placed.contacts),
                    [
                        ("stages.X1.a", "terminal", "in"),
                        ("stages.X1.vdd", "rail", "vdd"),
                        ("stages.X1.vss", "rail", "vss"),
                        ("stages.X1.y", "terminal", "mid"),
                        ("stages.X2.a", "terminal", "mid"),
                        ("stages.X2.vdd", "rail", "vdd"),
                        ("stages.X2.vss", "rail", "vss"),
                        ("stages.X2.y", "terminal", "out"),
                    ],
                )
                for contact in placed.contacts:
                    self.assertEqual(found.pins[contact.name], contact.shape)
                    self.assertEqual(found.objects[contact.obstacle], contact.region)
                # Each cell a unit, 2000 nm wide, the second right of the
                # first, their boxes' bottoms level and the row centred.
                first, second = placed.placements
                self.assertEqual((first.name, first.cell), ("X1", "unit"))
                self.assertEqual((second.name, second.cell), ("X2", "unit"))
                self.assertEqual(first.transform.y, second.transform.y)
                self.assertGreaterEqual(second.transform.x - first.transform.x, 2000)
                box = placed.envelope
                self.assertLess(abs(box.x0 + box.x1), 2 * tech.grid)
                self.assertEqual(found.objects[placed.obstacle], box)
                # Its bound gives its cells, left to right, each with its box
                # and the layers that it doesn't leave open, which the
                # lowering keeps the routing off where their fill may stand
                # (placed.proto's `Object.cells`): two units, 2000 nm wide,
                # apart by what the seam asks, whose box is the bound, each
                # filling m2 and leaving m3 open.
                cells = found.object_cells[placed.obstacle]
                self.assertEqual([i for i, _, _ in cells], ["X1", "X2"])
                boxes = [r for _, r, _ in cells]
                self.assertEqual([r.width for r in boxes], [2000, 2000])
                self.assertLessEqual(boxes[0].x1, boxes[1].x0)
                self.assertEqual(Rect.bounding(boxes), box)
                for _, _, layers in cells:
                    self.assertIn("m2", layers)
                    self.assertNotIn("m3", layers)
                # Its bound stands for what its cells fill, not for m3 and m4,
                # which they leave open, where their own shapes are objects of
                # their layer and the layout's nets.
                layers = found.object_layers[placed.obstacle]
                self.assertIn("m2", layers)
                self.assertNotIn("m3", layers)
                self.assertNotIn("m4", layers)
                self.assertEqual(
                    [
                        (name, found.object_layers[name], net)
                        for name, net in placed.metal
                    ],
                    [
                        ("metal.stages.X1.0", ("m3",), "X1/n"),
                        ("metal.stages.X1.1", ("m3",), "mid"),
                        ("metal.stages.X2.0", ("m3",), "X2/n"),
                        ("metal.stages.X2.1", ("m3",), "out"),
                    ],
                )

    def test_a_cell_stands_mirrored_and_turned_as_the_row_says(self) -> None:
        tech = testing.tech("sky130A")
        for mirrored, turn, rotation in (
            ((), 0, 0),
            (("X1",), 0, 180),
            ((), 90, 90),
            (("X1",), 90, 270),
            ((), 180, 180),
            (("X1",), 180, 0),
            ((), 270, 270),
            (("X1",), 270, 90),
        ):
            with self.subTest(mirrored=mirrored, turn=turn):
                turned = {"X1": turn} if turn else {}
                stage = native.instances(
                    "X1", name="stage", mirrored=mirrored, turned=turned
                )
                placed = _place(tech, (stage,)).row(stage)
                (placement,) = placed.placements
                transform = placement.transform
                self.assertEqual(
                    (transform.rotation, transform.mirror), (rotation, bool(mirrored))
                )
                # Its pins where its placement puts its cell's, the y pin's
                # m3 at the unit's top right.
                (y,) = [c for c in placed.contacts if c.name == "stage.X1.y"]
                self.assertEqual(
                    y.shape.rect, transform.rect(Rect(1500, 1800, 1800, 2100))
                )
                # A quarter turn stands its rails upright, from the cell's
                # bottom to its top.
                (vss,) = [c for c in placed.contacts if c.name == "stage.X1.vss"]
                self.assertEqual(vss.kind, "rail")
                # Which its contact says, as the placement knows from the
                # turn (`upright`), whatever the metal's shape.
                self.assertEqual(vss.upright, turn in (90, 270))
                self.assertFalse(y.upright)
                box = placed.envelope
                if turn in (90, 270):
                    self.assertEqual(
                        (vss.shape.rect.y0, vss.shape.rect.y1), (box.y0, box.y1)
                    )
                else:
                    self.assertEqual(
                        (vss.shape.rect.x0, vss.shape.rect.x1), (box.x0, box.x1)
                    )

    def test_a_row_of_cells_stacks_among_the_rows_outside_wells(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                stages = native.instances("X1 X3", name="stages")
                found = _place(
                    testing.tech(pdk),
                    (
                        tap("vdd", name="top"),
                        row("MP", name="pmos", sd="down"),
                        stages,
                        row("MN", name="nmos", sd="up"),
                        tap("vss", name="ground"),
                    ),
                )
                placed = found.row(stages)
                self.assertGreaterEqual(
                    found.row("pmos").envelope.y0, placed.envelope.y1
                )
                self.assertGreaterEqual(
                    placed.envelope.y0, found.row("nmos").envelope.y1
                )
                for placement in placed.placements:
                    self.assertEqual(placement.transform.y, placed.offset)
                for well in (s for s in found.shapes if s.layer == "nwell"):
                    self.assertFalse(well.rect.overlaps(placed.envelope), well.rect)
                self.assertEqual(
                    placed.placements[1],
                    native.NativePlacement(
                        "X3",
                        "double",
                        Transform(
                            placed.placements[1].transform.x,
                            placed.offset,
                            0,
                            False,
                        ),
                    ),
                )

    def test_several_pins_of_a_port_and_the_shapes_on_open_layers(self) -> None:
        # wide's two pins of a, at one place on m2 and m3, are two contacts
        # in its cell's order; its m3 plate, 4 um wide, keeps the wide-metal
        # rule's space of its own, and its via3, between the layers that it
        # leaves open, is an object of that layer.
        tech = testing.tech("sky130A")
        stages = native.instances("X4", name="stages")
        found = _place(tech, (stages,))
        placed = found.row(stages)
        self.assertEqual(
            [(c.name, c.shape.layer, c.shape.net) for c in placed.contacts],
            [
                ("stages.X4.a.0", "m2", "in"),
                ("stages.X4.a.1", "m3", "in"),
                ("stages.X4.y", "m4", "out"),
            ],
        )
        self.assertEqual(len(found.pins), 3)
        m3 = tech.layer("m3")
        self.assertEqual(
            [
                (
                    name,
                    net,
                    found.object_layers[name],
                    dict(found.object_spaces.get(name, {})),
                )
                for name, net in placed.metal
            ],
            [
                ("metal.stages.X4.0", "out", ("m3",), {"m3": m3.wide_space_nm}),
                ("metal.stages.X4.1", "out", ("via3",), {}),
                (
                    "metal.stages.X4.2",
                    "out",
                    ("m4",),
                    {"m4": tech.layer("m4").min_space_nm},
                ),
                ("metal.stages.X4.3", "in", ("m3",), {"m3": m3.min_space_nm}),
            ],
        )
        self.assertEqual(found.no_layers, frozenset())

    def test_a_pin_refuses_the_cuts_that_a_shape_of_its_cell_stands_too_near(
        self,
    ) -> None:
        # wide's cell given a MIM top plate, capm, 0.1 um right of its pin y
        # on m4: a via at the pin draws its cut within the pin's metal, and
        # sky130A's decks ask via3 0.4 um from a top plate and via2 0.14 um
        # (capm.8), which the rules' spaces between the layers don't, so
        # the pin's contact refuses both, each with why
        # (`NativeContact.no_cuts`, rows/instances.rs's `no_cuts`); its
        # other pins, 1.4 um and more from the plate, refuse none.
        tech = testing.tech("sky130A")
        cells = _libraries(tech.pdk.name)
        (wide,) = cells[2].cells
        wide.geometry.shapes.add(
            layer="capm", net="y", rect=cell_pb2.Rect(x0=1400, y0=900, x1=2400, y1=1900)
        )
        stages = native.instances("X4", name="stages")
        placed = _place(tech, (stages,), cells).row(stages)
        self.assertEqual(
            [(c.name, [cut for cut, _ in c.no_cuts]) for c in placed.contacts],
            [
                ("stages.X4.a.0", []),
                ("stages.X4.a.1", []),
                ("stages.X4.y", ["via2", "via3"]),
            ],
        )
        self.assertEqual(
            placed.contacts[2].no_cuts[1][1],
            "X4's capm stands 0.1 um from its metal, where capm asks 0.4 um of via3 "
            "(rows/seams.rs)",
        )

    def test_a_bound_of_cells_that_leave_every_layer_open_stands_for_none(self) -> None:
        # unit leaves every layer that the PDK draws open: the row's bound
        # stays, its box its cells', and stands for no layer, which its
        # empty layers can't say alone.
        tech = testing.tech("gf180mcuD")
        cells = _libraries(tech.pdk.name)
        (unit,) = cells[1].cells
        opened = unit.geometry.open_layers[0].layers
        del opened[:]
        opened.extend(layer.name for layer in tech.pdk.descriptor.layout.layers)
        stages = native.instances("X1", name="stages")
        found = _place(tech, (stages,), cells)
        self.assertEqual(found.no_layers, frozenset({"row.stages"}))
        self.assertEqual(found.object_layers.get("row.stages", ()), ())
        self.assertEqual(found.objects["row.stages"], found.row(stages).envelope)

    def test_each_cell_of_a_row_gives_the_layers_that_it_fills_alone(self) -> None:
        # unit given m3 to fill, wide leaving it open: the row's bound stands
        # for m3, as one of its cells fills it, but each cell gives the
        # layers that it fills alone, so that the lowering holds the routing
        # off m3 over unit and not over wide.
        tech = testing.tech("sky130A")
        cells = _libraries(tech.pdk.name)
        (unit,) = cells[1].cells
        opened = unit.geometry.open_layers[0].layers
        kept = [layer for layer in opened if layer != "m3"]
        del opened[:]
        opened.extend(kept)
        stages = native.instances("X1 X4", name="stages")
        found = _place(tech, (stages,), cells)
        self.assertIn("m3", found.object_layers["row.stages"])
        by_instance = {i: layers for i, _, layers in found.object_cells["row.stages"]}
        self.assertIn("m3", by_instance["X1"])
        self.assertNotIn("m3", by_instance["X4"])

    def test_a_mirrored_rows_halves_are_mirror_images_about_the_axis(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                arrays = native.instances(
                    "XP | XN",
                    name="arrays",
                    mirrored=("XP",),
                    turned={"XP": 270, "XN": 90},
                )
                placed = _place(testing.tech(pdk), (arrays,), module="dac").row(arrays)
                xp, xn = placed.placements
                self.assertEqual((xp.name, xn.name), ("XP", "XN"))
                self.assertEqual(
                    (xp.transform.mirror, xp.transform.rotation), (True, 90)
                )
                self.assertEqual(
                    (xn.transform.mirror, xn.transform.rotation), (False, 90)
                )
                self.assertEqual(xp.transform.x, -xn.transform.x)
                self.assertGreater(xn.transform.x, 0)
                box = placed.envelope
                self.assertEqual(box.x0, -box.x1)

    def test_cells_of_an_exclude_fill_group_keep_no_fill_markers_space(self) -> None:
        # gf180mcuD: each array's cell under NDMY, its fill exclusion, which
        # keeps 20 um from another's (DE.4), its box stated fill-sensitive
        # (PMNDMY). The halves of a mirrored row keep it at the axis, as
        # cells that no statement groups; grouped, as a diagram's
        # `exclude_fill(arrays)` groups them, whose drawing merges their NDMY
        # over the box of their stated areas, they keep none, and stand as
        # the rules between their other shapes allow.
        tech = testing.tech("gf180mcuD")
        arrays = native.instances("XP | XN", name="arrays", mirrored=("XP",))

        def apart(
            stated: cell_pb2.Rect, groups: Sequence[declarations_pb2.FillGroup]
        ) -> int:
            cells = _libraries("gf180mcuD")
            (half,) = (c for c in cells if c.top == "half")
            shapes = half.cells[0].geometry.shapes
            shapes.add(layer="ndmy", rect=cell_pb2.Rect(x0=0, y0=0, x1=1600, y1=1200))
            shapes.add(layer="pmndmy", rect=stated)
            found = _place(tech, (arrays,), cells, module="dac", fill_groups=groups)
            xp, xn = found.row(arrays).placements
            return xn.transform.x - xp.transform.x

        whole = cell_pb2.Rect(x0=0, y0=0, x1=1600, y1=1200)
        group = declarations_pb2.FillGroup(instances=["XP", "XN"])
        self.assertEqual(apart(whole, ()), 20000)
        self.assertLess(apart(whole, (group,)), 2000)
        # A group of other instances keeps it.
        other = declarations_pb2.FillGroup(instances=["XC"])
        self.assertEqual(apart(whole, (other,)), 20000)
        # The stated area away from the axis, the NDMY at it beyond the
        # area, as a MIM capacitor's own beyond its cell's stated area:
        # nothing draws NDMY over it, which keeps its space.
        back = cell_pb2.Rect(x0=800, y0=0, x1=1600, y1=1200)
        self.assertEqual(apart(back, (group,)), 20000)

    def test_a_lone_cell_with_an_axis_of_its_own_stands_on_it(self) -> None:
        tech = testing.tech("sky130A")
        comparator = native.instances("XC", name="comparator")
        placed = _place(tech, (comparator,), module="dac").row(comparator)
        (placement,) = placed.placements
        # Its x = 0 on the axis, its box not centred.
        self.assertEqual(placement.transform.x, 0)
        self.assertEqual((placed.envelope.x0, placed.envelope.x1), (-1500, 2000))

    def test_rows_that_meet_stand_edge_to_edge_their_pins_touching(self) -> None:
        for pdk in testing.PDKS:
            with self.subTest(pdk=pdk):
                comparator = native.instances("XC", name="comparator")
                arrays = native.instances("XP | XN", name="arrays", mirrored=("XP",))
                found = _place(
                    testing.tech(pdk),
                    (comparator, arrays),
                    module="dac",
                    gaps=(0,),
                    meets=(
                        _meet("topp", declarations_pb2.PinSet.LEFT),
                        _meet("topn", declarations_pb2.PinSet.RIGHT),
                    ),
                )
                above, below = found.row(comparator), found.row(arrays)
                self.assertEqual(below.envelope.y1, above.envelope.y0)
                contacts = {
                    c.name: c.shape.rect for c in above.contacts + below.contacts
                }
                for pin, top in (
                    ("comparator.XC.inp", "arrays.XP.top"),
                    ("comparator.XC.inn", "arrays.XN.top"),
                ):
                    a, b = contacts[pin], contacts[top]
                    self.assertEqual((a.y0, a.x0 + a.x1), (b.y1, b.x0 + b.x1))
                # Across a gap that a lowering may widen, refused.
                with self.assertRaisesRegex(
                    RowsError,
                    "dac.stk:9: meet.*: the gap between rows comparator and arrays is "
                    "auto, which a lowering may widen",
                ):
                    _place(
                        testing.tech(pdk),
                        (comparator, arrays),
                        module="dac",
                        meets=(_meet("topp", declarations_pb2.PinSet.LEFT),),
                    )

    def test_what_it_cant_place_is_refused(self) -> None:
        tech = testing.tech("sky130A")
        for rows, message in (
            (
                (native.instances("X1 X9", name="stages"),),
                r"instances\('X1 X9', name='stages'\): X9 is no instance of the "
                "schematic",
            ),
            (
                (native.instances("X1 | X2", name="stages"),),
                "X1 and X2 stand at mirrored places, but neither is mirrored",
            ),
            (
                (
                    native.instances("X1", name="a"),
                    native.instances("X2 X1", name="b"),
                ),
                "place_rows places X1 in two rows of cells; an instance is placed once",
            ),
        ):
            with self.subTest(rows=rows), self.assertRaisesRegex(RowsError, message):
                _place(tech, rows)


class LayoutsRequestTest(unittest.TestCase):
    """What `Layout` asks of the placement (rows/inputs.py): the request
    that the crate derives of a layout's schematic, with its children's
    cells and the modules below its own, as `place_rows` fills it."""

    def test_the_modules_below_the_layouts_each_once_by_name(self) -> None:
        package = _package()
        top = _modules()["top"]
        self.assertEqual(
            [m.name for m in inputs.modules(package, top)], ["double", "unit", "wide"]
        )
        self.assertEqual(inputs.modules(package, _modules()["unit"]), ())

    def test_a_layouts_placement_places_its_cells_as_given(self) -> None:
        tech = testing.tech("sky130A")
        stages = native.instances("X1 X3", name="stages", turned={"X3": 270})
        package = _package()
        top = _modules()["top"]
        found = inputs.place(
            tech,
            top,
            (),
            rows=(stages,),
            cells=_libraries(tech.pdk.name),
            children=inputs.modules(package, top),
        )
        self.assertEqual(found.rows, _place(tech, (stages,)).rows)
        with self.assertRaisesRegex(
            RowsError, "no cells are given of X1's module, unit"
        ):
            inputs.place(tech, top, (), rows=(stages,))

    def test_only_the_modules_that_the_rows_place_are_looked_up(self) -> None:
        # `Layout` sends the Libraries of the modules that its rows place,
        # and `place_rows` every child's: a Library of a module that no row
        # places, given once or twice and different, changes nothing of
        # the rows placed, byte for byte; two different of a module that a
        # row places are refused.
        tech = testing.tech("sky130A")
        stages = native.instances("X1 X2", name="stages")
        package = _package()
        top = _modules()["top"]
        double, unit, wide = _libraries(tech.pdk.name)[:3]
        other = cell_pb2.Library()
        other.CopyFrom(wide)
        other.cells[0].geometry.shapes.pop()

        def placed(cells: Sequence[cell_pb2.Library]) -> native.NativeRows:
            return inputs.place(
                tech,
                top,
                (),
                rows=(stages,),
                cells=cells,
                children=inputs.modules(package, top),
            )

        alone = placed([unit]).placed
        assert alone is not None
        for cells in ([double, unit, wide], [wide, unit, other, double]):
            with self.subTest(cells=[c.top for c in cells]):
                found = placed(cells).placed
                assert found is not None
                self.assertEqual(
                    found.SerializeToString(deterministic=True),
                    alone.SerializeToString(deterministic=True),
                )
        changed = cell_pb2.Library()
        changed.CopyFrom(unit)
        changed.cells[0].geometry.shapes.pop()
        with self.assertRaisesRegex(
            RowsError,
            "two different Libraries of X1's module, unit, .*two different cells "
            "are named unit",
        ):
            placed([unit, changed])


def _subcell(
    file: str, part: part_pb2.Part, pdk: str = "sky130A"
) -> placement_pb2.Subcell:
    """The subcell of ``part``, its cells testdata's ``file``, on ``pdk``."""
    library = cell_pb2.Library()
    _text(file, library)
    library.pdk = pdk
    return placement_pb2.Subcell(part=part, cells=library)


def _chain() -> placement_pb2.Subcell:
    """top's subcell chain, which owns X1 and X2, mid inside its cut."""
    return _subcell(
        "subcell_chain.txtpb",
        part_pb2.Part(
            name="chain", instances=["X1", "X2"], ports=["in", "out", "vdd", "vss"]
        ),
    )


def _core(axis: bool) -> placement_pb2.Subcell:
    """latch's subcell core, which owns its pair, with an axis where
    ``axis``."""
    return _subcell(
        "subcell_core.txtpb",
        part_pb2.Part(
            name="core", devices=["M1", "M2"], ports=["inn", "inp", "vss"], axis=axis
        ),
    )


class SubcellTest(unittest.TestCase):
    """A row of cells that places a subcell (stick_format.md, "Subcells"),
    through a layout's request (rows/inputs.py) as `place_rows` fills it:
    the request carries its part and cells, and the pairs' check reads its
    part."""

    def test_a_layouts_request_carries_its_subcells(self) -> None:
        # chain above X4, placed as its cell, its pins the row's contacts on
        # the layout's nets; without it in the request, the row names no
        # instance of the schematic.
        tech = testing.tech("sky130A")
        rows = (
            native.instances("chain", name="cells"),
            native.instances("X4", name="wide"),
        )
        package = _package()
        top = _modules()["top"]

        def placed(subcells: Sequence[placement_pb2.Subcell]) -> native.NativeRows:
            return inputs.place(
                tech,
                top,
                (),
                rows=rows,
                cells=_libraries(tech.pdk.name),
                children=inputs.modules(package, top),
                subcells=subcells,
            )

        found = placed([_chain()])
        assert found.placed is not None
        (placement, *_) = found.placed.placed_rows[0].placements
        self.assertEqual((placement.name, placement.cell), ("chain", "top/chain"))
        self.assertLessEqual(
            {"cells.chain.in", "cells.chain.out"}, {p for p in found.pins}
        )
        self.assertEqual(found.pins["cells.chain.in"].net, "in")
        # A subcell's box is no block's, so its row's bound gives the blocks
        # that it places, X1 and X2, where X4's row gives X4.
        self.assertEqual(
            [i for i, _, _ in found.object_cells["row.cells"]], ["X1", "X2"]
        )
        self.assertEqual([i for i, _, _ in found.object_cells["row.wide"]], ["X4"])
        with self.assertRaisesRegex(RowsError, "chain is no instance of the schematic"):
            placed([])

    def _reserved(
        self,
        subcell: placement_pb2.Subcell,
        mirrored: Sequence[str] = (),
        turned: dict[str, int] | None = None,
    ) -> tuple[native.NativeRows, Transform]:
        """``subcell`` placed alone in a row of cells of top, mirrored and
        turned as given: the rows, and the transform that stands its cell."""
        tech = testing.tech("sky130A")
        top = _modules()["top"]
        name = subcell.part.name
        found = inputs.place(
            tech,
            top,
            (),
            rows=(
                native.instances(
                    name, name="cells", mirrored=list(mirrored), turned=turned or {}
                ),
            ),
            cells=_libraries(tech.pdk.name),
            children=inputs.modules(_package(), top),
            subcells=[subcell],
        )
        assert found.placed is not None
        (placement,) = found.placed.placed_rows[0].placements
        self.assertEqual(placement.name, name)
        return found, Transform(
            placement.x, placement.y, placement.rotation, placement.mirror
        )

    def test_a_subcells_row_reserves_the_blocks_that_it_places_where_they_stand(
        self,
    ) -> None:
        # chain, of X1 at its origin and X2 2500 nm to its right, each a
        # unit, 2000 by 2400 nm, that fills m1 and m2 and leaves m3 and m4
        # open: upright, mirrored and turned 180, its row's bound gives X1
        # and X2, each its unit's box at its placement composed with
        # chain's, and its unit's layers; not chain's box, whose seam
        # between them, 500 nm, and its own m4 wire over both reserve
        # nothing, so that a route there stays open to the lowering, as
        # `finish` reads the blocks alone over the assembled cell.
        unit = Rect(0, 0, 2000, 2400)
        for mirrored, turned in (((), {}), (("chain",), {}), ((), {"chain": 180})):
            with self.subTest(mirrored=mirrored, turned=turned):
                found, t = self._reserved(_chain(), mirrored, turned)
                cells = found.object_cells["row.cells"]
                self.assertEqual([i for i, _, _ in cells], ["X1", "X2"])
                boxes = {i: r for i, r, _ in cells}
                self.assertEqual(boxes["X1"], t.rect(unit))
                self.assertEqual(boxes["X2"], t.rect(unit.moved(2500, 0)))
                bound = found.objects["row.cells"]
                left, right = sorted(boxes.values(), key=lambda r: r.x0)
                self.assertEqual(right.x0 - left.x1, 500)
                self.assertTrue(
                    bound.x0 <= left.x0 and right.x1 <= bound.x1, (bound, boxes)
                )
                for _, _, layers in cells:
                    self.assertIn("m2", layers)
                    self.assertNotIn("m3", layers)
                    self.assertNotIn("m4", layers)
                if mirrored or turned:
                    self.assertGreater(boxes["X1"].x0, boxes["X2"].x0)

    def test_a_subcells_subcell_reserves_its_blocks_at_their_composed_place(
        self,
    ) -> None:
        # outer, of level 1, whose own drawing flattened chain into its cell,
        # X1 and X2 placed at chain's composed transform, turned 180 there:
        # its row's bound gives X1 and X2 where they stand in the block,
        # through both transforms, upright and mirrored.
        outer = _chain()
        outer.part.name = "outer"
        outer.part.subcells[:] = ["chain"]
        (cell,) = [c for c in outer.cells.cells if c.name == "top/chain"]
        cell.name = "top/outer"
        outer.cells.top = "top/outer"
        inner = Transform(4500, 2800, 180)
        for p in cell.geometry.placements:
            moved = inner.rect(Rect(p.x, p.y, p.x + 2000, p.y + 2400))
            p.x, p.y, p.rotation = moved.x1, moved.y1, 180
        unit = Rect(0, 0, 2000, 2400)
        for mirrored in ((), ("outer",)):
            with self.subTest(mirrored=mirrored):
                found, t = self._reserved(outer, mirrored)
                boxes = {i: r for i, r, _ in found.object_cells["row.cells"]}
                self.assertEqual(
                    boxes,
                    {
                        "X1": inner.then(t).rect(unit),
                        "X2": inner.then(t).rect(unit.moved(2500, 0)),
                    },
                )

    def test_each_block_of_a_subcell_reserves_the_layers_that_it_fills_alone(
        self,
    ) -> None:
        # chain's X2 a unit that leaves m2 open too, X1 one that fills it:
        # its row's bound gives X1 m2 and X2 none, as each block reads its
        # own cell's open layers, as `finish`'s `open_over_blocks` does.
        chain = _chain()
        (unit,) = [c for c in chain.cells.cells if c.name == "unit"]
        opened = chain.cells.cells.add()
        opened.CopyFrom(unit)
        opened.name = "unit_open"
        opened.geometry.open_layers[0].layers.append("m2")
        (cell,) = [c for c in chain.cells.cells if c.name == "top/chain"]
        (x2,) = [p for p in cell.geometry.placements if p.name == "X2"]
        x2.cell = "unit_open"
        found, _ = self._reserved(chain)
        layers = {i: ls for i, _, ls in found.object_cells["row.cells"]}
        self.assertIn("m2", layers["X1"])
        self.assertNotIn("m2", layers["X2"])
        self.assertIn("m1", layers["X2"])

    def test_a_subcells_pairs_are_checked_through_its_part(self) -> None:
        # latch's pair drawn by core, alone in its row: with an axis, its
        # pairs mirrored; without, refused, as a row of them without one is.
        package = _package()
        latch = _modules()["latch"]
        rows = [native.instances("core", name="pair")]
        inputs.check_pairs(package, latch, rows, [_core(True)])
        with self.assertRaisesRegex(
            RowsError, "M1 is in the subcell core, which has no axis"
        ):
            inputs.check_pairs(package, latch, rows, [_core(False)])


class MatchedRecordsTest(unittest.TestCase):
    """The records of the blocks that rows of cells place (rows/matched.rs,
    placed.proto's `Rows.matched_groups` and `Rows.placed_channels`), on
    matched_fixture.py's host, held to what the matching test reads of the
    finished cell: each member's gates where fingers.py finds them in the
    parent's flat cell, and its nets as `Nets` names them."""

    def test_each_members_gates_and_nets_are_the_matching_tests(self) -> None:
        # host's XP, mirrored and turned a quarter, its inputs and drains
        # each on one net; XA's XP, one level down, mirrored and turned
        # there; and XS, which sub's subcell core draws beside sub's MH, sub
        # turned a half: the cell assembled as `finish` assembles it, the
        # subcell flattened, its shapes and its blocks the layout's.
        pdk = "gf180mcuD"
        package = matched_fixture.package()
        modules = {m.name: m for m in package.modules}
        sub = matched_fixture.subcell(pdk)
        libraries = matched_fixture.libraries(pdk)
        found = matched_fixture.placed(testing.tech(pdk))
        cell = Cell("host")
        for placed_row in found.rows:
            for p in placed_row.placements:
                if p.name == "sub":
                    drawn = from_library(sub.cells)
                    for shape in drawn.shapes:
                        cell.add(shape.layer, p.transform.rect(shape.rect), shape.net)
                    for inner in drawn.instances:
                        placed = cell.place(inner.name, inner.cell)
                        placed.transform = inner.transform.then(p.transform)
                else:
                    placed = cell.place(p.name, from_library(libraries[p.cell]))
                    placed.transform = p.transform
        fingers = fingers_lib.fingers(cell, package)
        nets = Nets(cell, package)
        cells = dict(cell.walk())

        def bottom_left(rects: list[Rect]) -> tuple[Rect, ...]:
            return tuple(sorted(rects, key=lambda r: (r.y0, r.x0, r.y1, r.x1)))

        self.assertEqual(
            [g.group for g in found.matched_groups],
            ["XA/XP:M1/M2", "XP:M1/M2", "XS:M1/M2"],
        )
        for group in found.matched_groups:
            self.assertEqual(len(group.held), 2, group)
            for member in group.held:
                with self.subTest(member=member.member):
                    path, _, device = member.member.rpartition("/")
                    self.assertEqual(
                        member.channels,
                        bottom_left(
                            [
                                f.channel
                                for f in fingers
                                if (f.path, f.device) == (path, device)
                            ]
                        ),
                    )
                    (mosfet,) = [
                        d.mosfet
                        for d in modules[cells[path].name].netlist.devices
                        if d.name == device
                    ]
                    self.assertEqual(
                        member.nets,
                        tuple(
                            sorted(
                                {
                                    nets.net(path, n)
                                    for n in (mosfet.d, mosfet.g, mosfet.s, mosfet.b)
                                }
                            )
                        ),
                    )
        # Each cell's channels: every diffusion shape of no net of the blocks
        # that it holds, its dummy's among them; none of MH, the layout's.
        self.assertEqual(
            [(c.instance, c.row) for c in found.placed_channels],
            [("XA", "r2"), ("XP", "r1"), ("XS", "r3")],
        )
        for c in found.placed_channels:
            with self.subTest(cell=c.instance):
                self.assertEqual(
                    c.channels,
                    bottom_left(
                        [
                            s.rect
                            for path, s in cell.flat()
                            if s.layer == "diff"
                            and not s.net
                            and (
                                path == c.instance or path.startswith(c.instance + "/")
                            )
                        ]
                    ),
                )
                self.assertEqual(len(c.channels), 5)


if __name__ == "__main__":
    unittest.main()
