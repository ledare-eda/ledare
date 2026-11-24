"""Tests placed_gates.py on a precise pair, matched_pair_case.py's, drawn
as its rows place it and placed by `Cell.place`: by a parent mirrored and
moved, and inside another block placed turned, its group named by its
members' paths, each member's gates where fingers.py finds them in the
parent's finished cell and its nets in the parent's names; the rows'
records taken as they are for the blocks that rows of cells place; and
`techniques.covered_gates` of a statement of the same metal by its
members' paths, which reads the whole finished coverage of their gates,
and G13's keep-off over them (`Layout._kept_off_gates`)."""

from __future__ import annotations

import sys
import unittest
from collections.abc import Callable
from types import MappingProxyType
from typing import Any, cast

from ledare import units
from ledare.layout import fingers as fingers_lib
from ledare.layout import layout as layout_lib
from ledare.layout import matched_pair_case, placed_gates, statements, techniques
from ledare.layout.cell import Cell, Instance, Shape
from ledare.layout.geometry import Rect
from ledare.layout.layout import Layout
from ledare.layout.rows.placed import MatchedGroup, MatchedMember
from ledare.layout.stick.cases import case_drawing, fixture_goldens
from ledare.layout.taps.tap_distance_testing import fixture_pdk
from ledare.pdk import pdk as pdk_lib
from ledare.schematic.intents import minimal_match, precise_match
from ledare.schematic.schematic import Block, Netlist, ground, inout

_PDKS = ("gf180mcuD", "sky130A")

# A parent's own transistor, M5, over its tap, a stick diagram of rows alone
# placed as the drawing step places them (`case_drawing.rows`).
OWN = "placed_gates_own.stk"


def _pair(pdk: pdk_lib.Pdk) -> tuple[Block, Cell]:
    """The pair, a precise group, and its cell: its rows' shapes, as its
    rows place them, finished."""
    layout, native = matched_pair_case.placed(pdk, precise_match, "pair")
    block = layout.schematic
    cell = Cell(block.module.name)
    for shape in native.shapes:
        cell.add(shape.layer, shape.rect, shape.net)
    cell.freeze()
    return block, cell


def _parent(pdk: pdk_lib.Pdk) -> tuple[Block, Cell, Cell]:
    """A parent of the pair, `top`: XC, the pair with its a and b on the
    parent's p and q, mirrored and moved, and X1, a block of the pair
    alone, X3, its a on its port n and its b and x on a net of its own,
    placed turned a half; with the pair's cell and the parent's, unfinished, its
    instances placed."""
    pair, pair_cell = _pair(pdk)
    inner = Netlist()
    inner.add("X3", pair, a="n", b="own", x="own", vss="vss")
    outer = inner.build("outer", [inout("n"), ground("vss")])
    outer_cell = Cell(outer.module.name)
    outer_cell.place("X3", pair_cell).orient(rotation=180).move(30_000, 20_000)
    outer_cell.freeze()
    netlist = Netlist()
    netlist.add("XC", pair, a="p", b="q", x="x", vss="vss")
    netlist.add("X1", outer, n="p", vss="vss")
    top = netlist.build("top", [inout("p"), inout("q"), inout("x"), ground("vss")])
    cell = Cell(top.module.name)
    cell.place("XC", pair_cell).orient(mirror=True).move(5_000, -3_000)
    cell.place("X1", outer_cell).move(0, 40_000)
    return top, pair_cell, cell


class RecognisedTest(unittest.TestCase):
    """A block placed by `Cell.place`, whose groups no row records."""

    def test_the_gates_are_where_fingers_finds_them_in_the_parent(self) -> None:
        for name in _PDKS:
            with self.subTest(pdk=name):
                top, _, cell = _parent(fixture_pdk(name))
                found = placed_gates.placed_groups(cell, top, (), ())
                self.assertEqual(
                    [g.group for g in found.groups], ["X1/X3:M1/M2", "XC:M1/M2"]
                )
                cell.freeze()
                fingers: dict[str, list[Rect]] = {}
                for f in fingers_lib.fingers(cell, top.package):
                    fingers.setdefault(f.name, []).append(f.channel)
                for group in found.groups:
                    self.assertTrue(group.no_unrelated_conductors)
                    self.assertTrue(group.equal_metal_coverage)
                    for member in group.held:
                        self.assertEqual(
                            sorted(member.channels, key=lambda r: (r.y0, r.x0)),
                            sorted(fingers[member.member], key=lambda r: (r.y0, r.x0)),
                        )
                        self.assertEqual(found.fingers[member.member], 2)
                        self.assertEqual(len(member.channels), 2)

    def test_a_block_turned_a_quarter_has_its_gates_where_fingers_finds_them(
        self,
    ) -> None:
        """The pair placed turned a quarter, its gates running across: each
        member's gates are where fingers.py finds them in the parent."""
        for name in _PDKS:
            for rotation in (90, 270):
                with self.subTest(pdk=name, rotation=rotation):
                    top, pair_cell, _ = _parent(fixture_pdk(name))
                    cell = Cell(top.module.name)
                    cell.place("XC", pair_cell).orient(rotation=rotation).move(3_000, 0)
                    found = placed_gates.placed_groups(cell, top, (), ())
                    cell.freeze()
                    fingers: dict[str, list[Rect]] = {}
                    for f in fingers_lib.fingers(cell, top.package):
                        fingers.setdefault(f.name, []).append(f.channel)
                    (group,) = found.groups
                    for member in group.held:
                        self.assertEqual(
                            sorted(member.channels, key=lambda r: (r.y0, r.x0)),
                            sorted(fingers[member.member], key=lambda r: (r.y0, r.x0)),
                        )
                        self.assertEqual(len(member.channels), 2)

    def test_a_cell_that_the_schematic_doesnt_place_holds_no_group(self) -> None:
        """A cell placed beside the blocks that the schematic places, as a
        fill's, is read for no group."""
        top, _, cell = _parent(fixture_pdk("sky130A"))
        fill = Cell("fill")
        fill.add("m1", Rect(0, 0, 100, 100))
        fill.freeze()
        cell.place("FILL", fill)
        found = placed_gates.placed_groups(cell, top, (), ())
        self.assertEqual([g.group for g in found.groups], ["X1/X3:M1/M2", "XC:M1/M2"])

    def test_the_members_nets_are_the_parents_names(self) -> None:
        top, _, cell = _parent(fixture_pdk("sky130A"))
        found = placed_gates.placed_groups(cell, top, (), ())
        nets = {m.member: m.nets for g in found.groups for m in g.held}
        # A port by the net that its instance joins it to, at every depth;
        # any other net by its path.
        self.assertEqual(nets["XC/M1"], ("p", "vss"))
        self.assertEqual(nets["XC/M2"], ("q", "vss"))
        self.assertEqual(nets["X1/X3/M1"], ("p", "vss"))
        self.assertEqual(nets["X1/X3/M2"], ("X1/own", "vss"))
        self.assertEqual(
            {m.member: m.instance for g in found.groups for m in g.held},
            {"XC/M1": "XC", "XC/M2": "XC", "X1/X3/M1": "X1", "X1/X3/M2": "X1"},
        )

    def test_a_cell_drawn_elsewhere_gives_no_group(self) -> None:
        """A block placed by `Cell.place` whose cell is drawn elsewhere, read
        from its GDS, has no shapes of its own drawing's to recognise: it
        gives no group, which a statement of it then can't be checked by."""
        top, pair_cell, _ = _parent(fixture_pdk("sky130A"))
        external = Cell(pair_cell.name)
        external.add("m1", Rect(0, 0, 100, 100), "p")
        external.external = (b"", pair_cell.name)
        external.freeze()
        cell = Cell(top.module.name)
        cell.place("XC", external)
        self.assertEqual(placed_gates.placed_groups(cell, top, (), ()).groups, ())

    def test_a_group_that_asks_for_neither_property_is_none(self) -> None:
        pdk = fixture_pdk("sky130A")
        layout, native = matched_pair_case.placed(pdk, minimal_match, "loose")
        cell = Cell(layout.schematic.module.name)
        for shape in native.shapes:
            cell.add(shape.layer, shape.rect, shape.net)
        cell.freeze()
        netlist = Netlist()
        netlist.add("XC", layout.schematic, a="p", b="q", x="x", vss="vss")
        top = netlist.build("top", [inout("p"), inout("q"), inout("x"), ground("vss")])
        parent = Cell(top.module.name)
        parent.place("XC", cell)
        self.assertEqual(placed_gates.placed_groups(parent, top, (), ()).groups, ())


class RecordedTest(unittest.TestCase):
    """A block that a row of cells places, whose groups the rows record."""

    def test_the_records_are_taken_for_the_rows_cells(self) -> None:
        top, _, cell = _parent(fixture_pdk("sky130A"))
        recorded = MatchedGroup(
            "XC:M1/M2",
            ("XC/M1", "XC/M2"),
            True,
            False,
            (
                MatchedMember("XC/M1", ("p",), "XC", "upper", (Rect(0, 0, 10, 10),)),
                MatchedMember("XC/M2", ("q",), "XC", "upper", (Rect(20, 0, 30, 10),)),
            ),
        )
        found = placed_gates.placed_groups(cell, top, (recorded,), {"XC"})
        # XC's are the record's, its cell not read; X1's are recognised.
        self.assertEqual([g.group for g in found.groups], ["X1/X3:M1/M2", "XC:M1/M2"])
        self.assertIs(found.groups[1], recorded)
        self.assertEqual(found.gates()["XC/M1"], ((Rect(0, 0, 10, 10),), 1))
        self.assertEqual(
            [m.member for m in found.unrelated()],
            ["X1/X3/M1", "X1/X3/M2", "XC/M1", "XC/M2"],
        )


class CoveredTest(unittest.TestCase):
    """A statement of the same metal by its members' paths, as `finish`
    checks it."""

    def test_the_metal_over_a_placed_members_gate_is_named(self) -> None:
        top, _, cell = _parent(fixture_pdk("sky130A"))
        gates = placed_gates.placed_groups(cell, top, (), ()).gates()
        gate = gates["XC/M1"][0][0]
        statement = layout_lib.same_metal("XC/M1", "XC/M2", coverage="none")
        over = Shape("m4", gate.grown(10), "x")
        self.assertEqual(
            techniques.covered_gates([], [over], [statement], {}, gates),
            [f"{statement}: m4 of x over 50 % of XC/M1's gate area"],
        )
        # The whole finished coverage counts: the pair's own metal, on its
        # own net, as the parent's.
        own = Shape("m1", gate, "p")
        self.assertEqual(
            techniques.covered_gates([], [own], [statement], {}, gates),
            [f"{statement}: m1 of p over 50 % of XC/M1's gate area"],
        )
        self.assertEqual(techniques.covered_gates([], [], [statement], {}, gates), [])
        # Equal coverage: the same share of each member's gates.
        equal = layout_lib.same_metal("XC/M1", "XC/M2", coverage="equal")
        self.assertEqual(
            techniques.covered_gates([], [over], [equal], {}, gates),
            [
                f"{equal}: m4 over 50 % of XC/M1's, 0 % of XC/M2's gate area, 50 % "
                "apart, past 1 %"
            ],
        )
        both = [Shape("m4", r, "x") for m in ("XC/M1", "XC/M2") for r in gates[m][0]]
        self.assertEqual(techniques.covered_gates([], both, [equal], {}, gates), [])

    def test_a_member_whose_gates_no_one_reads_is_refused(self) -> None:
        """A member whose gates neither a record nor its block's cell gives,
        as a block placed by `Cell.place` whose cell is drawn elsewhere: the
        statement can't be checked, at either coverage, which neither passes
        it with no gates nor divides by them."""
        for coverage in ("none", "equal"):
            with self.subTest(coverage=coverage):
                statement = layout_lib.same_metal("XC/M1", "XC/M2", coverage=coverage)
                over = Shape("m4", Rect(0, 0, 10, 10), "x")
                self.assertEqual(
                    techniques.covered_gates([], [over], [statement], {}, {}),
                    [
                        f"{statement}: XC/M1 and XC/M2 have no gates that the layout "
                        "reads: no row of cells records them, and the block's cell "
                        "gives none, as a cell drawn elsewhere, so nothing measures "
                        "the metal over them"
                    ],
                )

    def test_a_member_whose_gates_arent_all_found_is_named(self) -> None:
        statement = layout_lib.same_metal("XC/M1", "XC/M2", coverage="none")
        gates = {"XC/M1": ((Rect(0, 0, 10, 10),), 2), "XC/M2": ((), 2)}
        self.assertEqual(
            techniques.covered_gates([], [], [statement], {}, gates),
            [
                f"{statement}: XC/M1 has 1 of its 2 fingers; XC/M2 has 0 of its 2 "
                "fingers in the cell"
            ],
        )


class KeptOffTest(unittest.TestCase):
    """What G13 keeps its metal off in a layout that places the pair by
    `Cell.place`, beside rows of its own."""

    def test_g13_keeps_off_a_placed_groups_gates(self) -> None:
        pdk = fixture_pdk("sky130A")
        pair, pair_cell = _pair(pdk)
        core = pdk.device_class("core")
        netlist = Netlist()
        netlist.add("XC", pair, a="p", b="q", x="x", vss="vss")
        netlist.add(
            "M5",
            core.nmos(w=units.um(2), l=units.um(1)),
            d="x",
            g="x",
            s="vss",
            b="vss",
        )
        top = netlist.build("top", [inout("p"), inout("q"), inout("x"), ground("vss")])
        layout = Layout(top, pdk)
        case_drawing.rows(layout, OWN)
        layout.cell.place("XC", pair_cell).move(0, 20_000)
        gates = placed_gates.placed_groups(layout.cell, top, (), ()).gates()
        unrelated = layout._kept_off_gates()
        # The group asks for no unrelated conductors: its members' own nets
        # may stand over them.
        self.assertEqual(
            {(k.rect, k.nets) for k in unrelated},
            {
                (r, frozenset(nets))
                for m, nets in (("XC/M1", ("p", "vss")), ("XC/M2", ("q", "vss")))
                for r in gates[m][0]
            },
        )
        # Stated, the same metal keeps every net off them.
        layout.state(layout_lib.same_metal("XC/M1", "XC/M2", coverage="none"))
        kept = layout._kept_off_gates()
        self.assertEqual(
            {k.rect for k in kept if not k.nets},
            {r for m in ("XC/M1", "XC/M2") for r in gates[m][0]},
        )
        # A waiver by path is recorded by its members' paths, and G13 keeps
        # its unrelated metal off the group no longer, as the lowering
        # doesn't keep the layout's own routing off it; the same metal that
        # it states still keeps all metal off.
        layout.state(
            layout_lib.allow_unrelated_conductors(
                "XC/M2", "XC/M1", why="the parent's track crosses"
            )
        )
        self.assertEqual(
            [s.members for s in layout.allowed_unrelated()], [("XC/M1", "XC/M2")]
        )
        waived = layout._kept_off_gates()
        self.assertEqual([k for k in waived if k.nets], [])
        self.assertEqual(
            {k.rect for k in waived},
            {r for m in ("XC/M1", "XC/M2") for r in gates[m][0]},
        )


class WaivedTest(unittest.TestCase):
    def test_g13_keeps_no_unrelated_metal_off_a_group_that_the_layout_waives(
        self,
    ) -> None:
        """A layout that waives the placed pair's group by its members'
        paths, and states nothing else of it: G13 keeps nothing off its
        gates, as the layout's lowering keeps nothing of its own routing off
        them; another group, which no waiver names whole, it still keeps
        off."""
        pdk = fixture_pdk("sky130A")
        top, pair_cell, _ = _parent(pdk)
        core = pdk.device_class("core")
        netlist = Netlist()
        netlist.add("XC", top.instance("XC"), a="p", b="q", x="x", vss="vss")
        netlist.add("XD", top.instance("XC"), a="r", b="t", x="x", vss="vss")
        netlist.add(
            "M5",
            core.nmos(w=units.um(2), l=units.um(1)),
            d="x",
            g="x",
            s="vss",
            b="vss",
        )
        parent = netlist.build(
            "waiving",
            [inout("p"), inout("q"), inout("r"), inout("t"), inout("x"), ground("vss")],
        )
        layout = Layout(parent, pdk)
        case_drawing.rows(layout, OWN)
        layout.cell.place("XC", pair_cell).move(0, 20_000)
        layout.cell.place("XD", pair_cell).move(0, 40_000)
        layout.state(
            layout_lib.allow_unrelated_conductors(
                "XC/M1", "XC/M2", why="the parent's track crosses"
            )
        )
        gates = placed_gates.placed_groups(layout.cell, parent, (), ()).gates()
        self.assertEqual(
            {k.rect for k in layout._kept_off_gates()},
            {r for m in ("XD/M1", "XD/M2") for r in gates[m][0]},
        )


class PathTest(unittest.TestCase):
    def test_a_placed_blocks_devices_are_named_by_their_paths(self) -> None:
        self.assertTrue(statements.by_path(("XC/M1", "XC/M2")))
        self.assertTrue(statements.by_path(("XC/M1", "M2")))
        self.assertFalse(statements.by_path(("M1", "M2")))


class Unprintable:
    """A value whose repr raises, as a refusal must not call it."""

    def __repr__(self) -> str:
        raise RuntimeError("no repr")


class SubCell(Cell):
    """A subclass of `Cell`, which the walk refuses."""


class SubInstance(Instance):
    """A subclass of `Instance`, which the walk refuses."""


class SubBlock(Block):
    """A subclass of `Block`, which the walk refuses."""


class SubGroup(MatchedGroup):
    """A subclass of `MatchedGroup`, which the walk refuses."""


class Name(str):
    """A subclass of `str`, whose `__eq__` a key's lookup could call."""


def _placing(pair_cell: Cell, change: Callable[[Cell, Instance], None]) -> Cell:
    """A parent cell that places `pair_cell` as XC, its instance and the
    cell changed by `change`."""
    parent = Cell("top")
    instance = parent.place("XC", pair_cell)
    change(parent, instance)
    return parent


def _drawn_as(pair_cell: Cell, change: Callable[[Cell], None]) -> Cell:
    """A copy of `pair_cell`, finished, then changed by `change`."""
    copied = Cell(pair_cell.name)
    for shape in pair_cell.shapes:
        copied.add(shape.layer, shape.rect, shape.net)
    copied.freeze()
    change(copied)
    return copied


def _set(name: str, value: object) -> Callable[[object], None]:
    return lambda target: setattr(target, name, value)


class BoundaryTest(unittest.TestCase):
    """`placed_groups` takes exactly the types that it states, each refused
    otherwise with a TypeError that names its type, never its repr; reads
    `by_rows` whole first, of a set, a frozenset, a dict, a list or a
    tuple of strs, as membership in them runs no caller's code; and
    refuses a channel moved past 64 bits as `Transform` does."""

    def test_each_value_of_another_type_is_refused(self) -> None:
        top, pair_cell, cell = _parent(fixture_pdk("sky130A"))
        recorded = MatchedGroup("XC:M1/M2", ("XC/M1", "XC/M2"), True, False, ())
        member = MatchedMember("XC/M1", ("p",), "XC", "upper", ())

        def placed(changed: Cell) -> Callable[[], object]:
            return lambda: placed_gates.placed_groups(
                _placing(changed, lambda *_: None), top, (), ()
            )

        def instance(name: str, value: object) -> Callable[[], object]:
            parent = _placing(pair_cell, lambda _, i: setattr(i, name, value))
            return lambda: placed_gates.placed_groups(parent, top, (), ())

        sub_instance = Cell("top")
        sub_instance.instances.append(SubInstance("XC", pair_cell, sub_instance))
        held = MatchedGroup("g", (), True, False, cast(Any, Unprintable()))
        unnamed = MatchedGroup(cast(Any, 1), (), True, False, ())
        refused: list[tuple[str, Callable[[], object]]] = [
            (
                "cell must be a Cell, not Block",
                lambda: placed_gates.placed_groups(cast(Any, top), top, (), ()),
            ),
            (
                "cell must be a Cell, not SubCell",
                lambda: placed_gates.placed_groups(SubCell("top"), top, (), ()),
            ),
            (
                "block must be a Block, not Cell",
                lambda: placed_gates.placed_groups(cell, cast(Any, cell), (), ()),
            ),
            (
                "block must be a Block, not SubBlock",
                lambda: placed_gates.placed_groups(cell, SubBlock(top.package), (), ()),
            ),
            (
                "recorded must be a list or a tuple, not generator",
                lambda: placed_gates.placed_groups(
                    cell, top, cast(Any, (g for g in [recorded])), ()
                ),
            ),
            (
                "recorded must be MatchedGroups, not str",
                lambda: placed_gates.placed_groups(cell, top, cast(Any, ["XC"]), ()),
            ),
            (
                "recorded must be MatchedGroups, not SubGroup",
                lambda: placed_gates.placed_groups(
                    cell, top, (SubGroup("g", (), True, False, ()),), ()
                ),
            ),
            (
                "a MatchedGroup's held must be a list or a tuple, not Unprintable",
                lambda: placed_gates.placed_groups(cell, top, (held,), ()),
            ),
            (
                "a MatchedGroup's held must be MatchedMembers, not str",
                lambda: placed_gates.placed_groups(
                    cell,
                    top,
                    (MatchedGroup("g", (), True, False, cast(Any, ("m",))),),
                    (),
                ),
            ),
            (
                "a MatchedMember's member must be a str, not Unprintable",
                lambda: placed_gates.placed_groups(
                    cell,
                    top,
                    (
                        MatchedGroup(
                            "g",
                            (),
                            True,
                            False,
                            (
                                MatchedMember(
                                    cast(Any, Unprintable()), (), "XC", "", ()
                                ),
                            ),
                        ),
                    ),
                    (),
                ),
            ),
            (
                "a MatchedMember's channels must be a list or a tuple, not Unprintable",
                lambda: placed_gates.placed_groups(
                    cell,
                    top,
                    (
                        MatchedGroup(
                            "g",
                            (),
                            True,
                            False,
                            (
                                MatchedMember(
                                    "XC/M1", (), "XC", "", cast(Any, Unprintable())
                                ),
                            ),
                        ),
                    ),
                    (),
                ),
            ),
            (
                "a MatchedGroup's group must be a str, not int",
                lambda: placed_gates.placed_groups(cell, top, (unnamed,), ()),
            ),
            (
                "by_rows must be a set, a frozenset, a dict, a list or a tuple of strs, "
                "not dict_keys",
                lambda: placed_gates.placed_groups(
                    cell, top, (), cast(Any, {"XC": 1}.keys())
                ),
            ),
            (
                "a name of by_rows must be a str, not Unprintable",
                lambda: placed_gates.placed_groups(
                    cell, top, (), cast(Any, [Unprintable()])
                ),
            ),
            (
                "a Cell's instances must be a list or a tuple, not Unprintable",
                lambda: placed_gates.placed_groups(
                    _placing(
                        pair_cell, lambda c, _: setattr(c, "instances", Unprintable())
                    ),
                    top,
                    (),
                    (),
                ),
            ),
            (
                "a Cell's instances must be Instances, not str",
                lambda: placed_gates.placed_groups(
                    _placing(pair_cell, lambda c, _: setattr(c, "instances", ["XC"])),
                    top,
                    (),
                    (),
                ),
            ),
            (
                "a Cell's instances must be Instances, not SubInstance",
                lambda: placed_gates.placed_groups(sub_instance, top, (), ()),
            ),
            (
                "an Instance's name must be a str, not Unprintable",
                instance("name", Unprintable()),
            ),
            (
                "an Instance's transform must be a Transform, not Unprintable",
                instance("transform", Unprintable()),
            ),
            (
                "an Instance's cell must be a Cell, not Unprintable",
                instance("cell", Unprintable()),
            ),
            (
                "a Cell's subcell must be a bool, not int",
                placed(_drawn_as(pair_cell, _set("subcell", 1))),
            ),
            (
                "a Cell's shapes must be a list or a tuple, not Unprintable",
                placed(_drawn_as(pair_cell, _set("shapes", Unprintable()))),
            ),
            (
                "a Cell's shapes must be Shapes, not MatchedMember",
                placed(_drawn_as(pair_cell, _set("shapes", [member]))),
            ),
            (
                "a Cell's dummies must be a list or a tuple, not Unprintable",
                placed(_drawn_as(pair_cell, _set("dummies", Unprintable()))),
            ),
            (
                "a Cell's dummies must be Devices, not str",
                placed(_drawn_as(pair_cell, _set("dummies", ["M1"]))),
            ),
            (
                "a Block's instance must be a Block, not str",
                lambda: placed_gates.placed_groups(
                    _placing(pair_cell, lambda *_: None),
                    Block(top.package, _blocks=cast(Any, {"XC": "XC"})),
                    (),
                    (),
                ),
            ),
        ]
        # A block's own blocks and package, which `Block.blocks`,
        # `instance` and `module` read.
        refused += [
            (
                "a Block's _blocks must be a dict of strs, not mappingproxy",
                lambda: placed_gates.placed_groups(
                    cell,
                    Block(top.package, _blocks=MappingProxyType(dict(top.blocks))),
                    (),
                    (),
                ),
            ),
            (
                "a Block's _blocks must be a dict of strs, not one with a key of type "
                "Name",
                lambda: placed_gates.placed_groups(
                    cell, Block(top.package, _blocks={Name("XC"): top}), (), ()
                ),
            ),
            (
                "a Block's package must be a Package, not Unprintable",
                lambda: placed_gates.placed_groups(
                    cell, Block(cast(Any, Unprintable())), (), ()
                ),
            ),
        ]
        for words, call in refused:
            with self.subTest(words=words):
                with self.assertRaises(TypeError) as raised:
                    call()
                self.assertEqual(str(raised.exception), words)

    def test_a_hierarchy_that_places_itself_is_a_recursion_error(self) -> None:
        """Two cells that place each other, of two blocks that place each
        other: a RecursionError, as the Python's recursion raised."""
        top, _, _ = _parent(fixture_pdk("sky130A"))
        a, b = Cell("a"), Cell("b")
        a.freeze()
        b.freeze()
        a.instances.append(Instance("X", b, a))
        b.instances.append(Instance("X", a, b))
        first: dict[str, Block] = {}
        second = Block(top.package, _blocks=first)
        first["X"] = Block(top.package, _blocks={"X": second})
        with self.assertRaisesRegex(RecursionError, "maximum recursion depth exceeded"):
            placed_gates.placed_groups(a, second, (), ())

    def test_by_rows_is_any_of_its_containers_of_strs(self) -> None:
        top, _, cell = _parent(fixture_pdk("sky130A"))
        for by_rows in ({"XC"}, frozenset({"XC"}), {"XC": None}, ["XC"], ("XC",)):
            with self.subTest(by_rows=type(by_rows).__name__):
                found = placed_gates.placed_groups(cell, top, (), cast(Any, by_rows))
                self.assertEqual([g.group for g in found.groups], ["X1/X3:M1/M2"])

    def test_a_channel_moved_past_64_bits_is_refused(self) -> None:
        top, pair_cell, _ = _parent(fixture_pdk("sky130A"))
        cell = Cell(top.module.name)
        cell.place("XC", pair_cell).move(2**63 - 1000, 0)
        with self.assertRaisesRegex(
            OverflowError,
            "a coordinate past the 64 bits that a Rect or a Transform holds",
        ):
            placed_gates.placed_groups(cell, top, (), ())


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
