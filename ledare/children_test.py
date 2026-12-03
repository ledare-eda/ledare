# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The children test of a block: every module that another block's code
makes, in the block's schematic and its benches, is one of its children's,
at their parameters; the block's own modules are its own."""

from __future__ import annotations

import contextlib
import io
import tempfile
import unittest
from collections.abc import Callable
from dataclasses import replace
from pathlib import Path

from google.protobuf import text_format

from ledare import children, exceptions_pb2, units
from ledare.child import Child, Other
from ledare.children import benches, cooler, misplaced
from ledare.circuit import circuit_pb2
from ledare.parameters_pb2 import MosfetSize, NoRequirements
from ledare.pdk import testing as pdk_testing
from ledare.pdk.pdk import Pdk
from ledare.requirements_test_pb2 import Use
from ledare.schematic.schematic import (
    GROUND,
    Block,
    Generator,
    Netlist,
    ground,
    inout,
    supply,
)
from ledare.spec.conditions import Condition
from ledare.spec.spec import Activity, Spec, activity, operating_point
from ledare.units_pb2 import Length

_PDK = pdk_testing.load("sky130A")

# The module of a block whose declared generator makes `_STAGE`, and the
# parent's.
_STAGES = "blocks.stage.stage"
_PARENT = "blocks.parent.parent"


def _stage(p: Length, pdk: Pdk) -> Block:
    core = pdk.device_class("core")
    netlist = Netlist()
    nmos = core.nmos(w=core.min_width_nm, l=units.length_nm(p))
    netlist.add("M1", nmos, d="a", g="a", s="b", b="b")
    return netlist.build("stage", [inout("a"), inout("b")])


# Another block's declared generator, which the parent's children name.
_STAGE = Generator("stage", Length, _stage, _STAGES)
# A generator of that block's sources that the block doesn't declare, as
# an array's unit cell.
_UNIT = Generator("unit", Length, _stage, _STAGES)
# A block's declared generator that a shared helper defines, as a factory
# would.
_SHARED = Generator("shared", Length, _stage, "blocks.helpers.factory")

# The blocks that the parent depends on, whose code is another block's.
_OTHERS = [
    Other("//blocks/stage", f"{_STAGES}:stage", _STAGE, frozenset({_STAGES})),
    Other(
        "//blocks/shared",
        "blocks.shared.shared:shared",
        _SHARED,
        frozenset({"blocks.shared.shared"}),
    ),
]


def _cell(p: Length, pdk: Pdk) -> Block:
    """A module of the parent's own code, which places a stage of its
    length, as an array places its unit."""
    netlist = Netlist()
    netlist.add("Y1", _STAGE(p, pdk), a="a", b="b")
    return netlist.build("cell", [inout("a"), inout("b")])


# The parent's own generator of a cell, and of a stage.
_CELL = Generator("cell", Length, _cell, _PARENT)
_LOCAL = Generator("local", Length, _stage, _PARENT)


def _placing(p: Length, pdk: Pdk) -> Block:
    """The parent: a stage of its length."""
    netlist = Netlist()
    netlist.add("X1", _STAGE(p, pdk), a="a", b="b")
    return netlist.build("parent", [inout("a"), inout("b")])


# The parent's generator.
_PARENT_GENERATOR = Generator("parent", Length, _placing, _PARENT)

_SHORT = units.nm(150)
_LONG = units.nm(300)


def _child(field: str, target: str, generator: Generator[Length], p: Length) -> Child:
    return Child(
        field, target, f"{generator.module}:{generator.name}", generator, "", p
    )


# The parent's children: its first stage, at the stage's own length, and
# its second, at another's.
_CHILDREN = [
    _child("first", "//blocks/stage", _STAGE, _SHORT),
    _child("second", "//blocks/parent:stage_long", _STAGE, _LONG),
]


def _parent(*placed: Block) -> Block:
    """The parent's schematic, which places `placed` as X1, X2, ..."""
    netlist = Netlist()
    for index, block in enumerate(placed, 1):
        netlist.add(f"X{index}", block, a="a", b="b")
    return netlist.build("parent", [inout("a"), inout("b")])


def _misplaced(schematic: Block, kids: list[Child] = _CHILDREN) -> list[str]:
    return misplaced([("", schematic)], _PARENT_GENERATOR, kids, _OTHERS)


class MisplacedTest(unittest.TestCase):
    def test_children_at_their_parameters_are_the_childrens(self) -> None:
        schematic = _parent(_STAGE(_SHORT, _PDK), _STAGE(_LONG, _PDK))
        self.assertEqual(_misplaced(schematic), [])

    def test_a_childs_generator_at_other_parameters_is_named(self) -> None:
        other = units.nm(200)
        schematic = _parent(
            _STAGE(_SHORT, _PDK), _STAGE(other, _PDK), _STAGE(other, _PDK)
        )
        # It differs from both children in one field; the first is named.
        self.assertEqual(
            _misplaced(schematic),
            [
                f"X2: made by {_STAGES}:stage at parameters that are no child's: "
                "they differ from first (//blocks/stage)'s in nm: 200, not 150 "
                "(and 1 more instance)"
            ],
        )

    def test_the_child_whose_field_holds_the_parameters_is_the_nearest(
        self,
    ) -> None:
        # As a sweep's variant that changes the second child's field places
        # it: 200 nm differs from both children in one field, and the
        # parent's parameters, whose `w` and `l` the children fill in, say
        # which.
        kids = [
            _child("w", "//blocks/stage", _STAGE, _SHORT),
            _child("l", "//blocks/parent:stage_long", _STAGE, _LONG),
        ]
        other = units.nm(200)
        roots = [("", _parent(_STAGE(_SHORT, _PDK), _STAGE(other, _PDK)))]
        (found,) = children.undeclared(
            roots, _PARENT_GENERATOR, kids, _OTHERS, MosfetSize(w=_SHORT, l=other)
        )
        self.assertEqual(
            (found.instance, found.child, found.target, found.differences),
            ("X2", kids[1], "//blocks/parent:stage_long", ("nm: 200, not 300",)),
        )
        # Without them, the first of the children nearest by fields.
        (found,) = children.undeclared(roots, _PARENT_GENERATOR, kids, _OTHERS)
        self.assertEqual(found.child, kids[0])

    def test_another_blocks_module_that_no_child_names_is_named(self) -> None:
        schematic = _parent(_STAGE(_SHORT, _PDK))
        self.assertEqual(
            _misplaced(schematic, []),
            [
                f"X1: made by {_STAGES}:stage, the code of //blocks/stage, which "
                "is no child, as the block names none: name its target in children"
            ],
        )

    def test_another_blocks_undeclared_generator_is_its_code(self) -> None:
        # Defined in the stage block's sources, though not its generator.
        schematic = _parent(_UNIT(_SHORT, _PDK))
        self.assertEqual(
            _misplaced(schematic),
            [
                f"X1: made by {_STAGES}:unit, the code of //blocks/stage, which "
                "is none of the children (first (//blocks/stage), second "
                "(//blocks/parent:stage_long)): name its target in children"
            ],
        )

    def test_a_blocks_declared_generator_is_its_code_wherever_it_is_defined(
        self,
    ) -> None:
        schematic = _parent(_SHARED(_SHORT, _PDK))
        self.assertEqual(
            _misplaced(schematic),
            [
                "X1: made by blocks.shared.shared:shared, the code of "
                "//blocks/shared, which is none of the children (first "
                "(//blocks/stage), second (//blocks/parent:stage_long)): "
                "name its target in children"
            ],
        )

    def test_the_parents_own_modules_are_its_own(self) -> None:
        # The cell, which the parent's own code makes at any length, isn't
        # checked; what it places, a stage at the first child's length, is.
        schematic = _parent(_CELL(units.nm(170), _PDK), _CELL(_SHORT, _PDK))
        self.assertEqual(
            _misplaced(schematic),
            [
                f"X1/Y1: made by {_STAGES}:stage at parameters that are no "
                "child's: they differ from first (//blocks/stage)'s in nm: 170, "
                "not 150"
            ],
        )

    def test_every_path_to_a_misplaced_module_counts(self) -> None:
        # The parent's own cell, placed twice, places a stage at no child's
        # length in each: two instances of the stage, by their paths.
        cell = _CELL(units.nm(170), _PDK)
        self.assertEqual(
            _misplaced(_parent(cell, cell)),
            [
                f"X1/Y1: made by {_STAGES}:stage at parameters that are no "
                "child's: they differ from first (//blocks/stage)'s in nm: 170, "
                "not 150 (and 1 more instance)"
            ],
        )

    def test_a_childs_generator_is_checked_before_the_parents_own(self) -> None:
        # A child whose generator the parent's own sources define, and so
        # no other block's, is still checked against its parameters.
        local = [_child("local", "//blocks/parent:local", _LOCAL, _SHORT)]
        self.assertEqual(_misplaced(_parent(_LOCAL(_SHORT, _PDK)), local), [])
        self.assertEqual(
            _misplaced(_parent(_LOCAL(units.nm(200), _PDK)), local),
            [
                f"X1: made by {_PARENT}:local at parameters that are no child's: "
                "they differ from local (//blocks/parent:local)'s in nm: 200, "
                "not 150"
            ],
        )

    def test_a_parent_whose_generator_is_another_blocks_is_its_own(self) -> None:
        # As the low-offset OTA's generator is the OTA's: the parent under
        # test in a bench is the parent's, though another block declares
        # its generator, and what it places is checked.
        base = Other(
            "//blocks/parent:base",
            f"{_PARENT}:parent",
            _PARENT_GENERATOR,
            frozenset({_PARENT}),
        )
        schematic = _PARENT_GENERATOR(_SHORT, _PDK)
        bench = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        bench.add("DUT", schematic, a="a", b=GROUND)
        roots = [("", schematic), ("bench", bench.build("testbench", [ground(GROUND)]))]
        self.assertEqual(
            misplaced(roots, _PARENT_GENERATOR, _CHILDREN[:1], [base, *_OTHERS]), []
        )
        self.assertEqual(
            misplaced(roots, _PARENT_GENERATOR, _CHILDREN[1:], [base, *_OTHERS]),
            [
                f"X1: made by {_STAGES}:stage at parameters that are no child's: "
                "they differ from second (//blocks/parent:stage_long)'s in nm: "
                "150, not 300"
            ],
        )

    def test_a_difference_names_its_fields_path(self) -> None:
        mine = Length(um=0.2)
        self.assertEqual(
            children.differences(mine, Length(nm=200)),
            ["nm: unset, not 200", "um: 0.2, not unset"],
        )


class _StatesSpec(
    Spec[Length, NoRequirements],
    no_activity="a fixture of the children test, whose DC states it checks",
):
    """A spec of the parent without tests, with two DC states, the one
    that isn't typical loaded with a stage that no child names."""

    @operating_point(typical=True)
    def unloaded(self, condition: Condition) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        return netlist.build("unloaded", [ground(GROUND)])

    @operating_point()
    def loaded(self, condition: Condition) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        netlist.add("XL", _STAGE(units.nm(400), _PDK), a="a", b=GROUND)
        return netlist.build("loaded", [ground(GROUND)])


def _loaded(name: str) -> Callable[[Block], Block]:
    """A testbench of the parent named `name`, loaded with a stage that no
    child names."""

    def build(dut: Block) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", dut, a="a", b=GROUND)
        netlist.add("XL", _STAGE(units.nm(400), _PDK), a="a", b=GROUND)
        return netlist.build(name, [ground(GROUND)])

    return build


class _PumpSpec(Spec[Length, NoRequirements]):
    """A spec of the parent without tests that, as a charge pump's, declares
    a DC state and an activity, the activity's testbench loaded with a
    stage that no child names."""

    @operating_point(typical=True)
    def held(self, condition: Condition) -> Block:
        netlist = Netlist(kind=circuit_pb2.Module.TESTBENCH)
        netlist.add("DUT", self.dut, a="a", b=GROUND)
        return netlist.build("held", [ground(GROUND)])

    @activity
    def pumping(self, condition: Condition) -> Activity:
        return Activity(
            _loaded("pumping")(self.dut), step_s=1e-12, stop_s=2e-9, period_s=1e-9
        )


class BenchesTest(unittest.TestCase):
    def test_a_block_that_any_dc_state_places_is_a_use(self) -> None:
        """Every DC state that the spec declares, typical or not, is a
        bench whose blocks the test checks."""
        schematic = _parent(_STAGE(_SHORT, _PDK), _STAGE(_LONG, _PDK))
        roots = [("", schematic)] + benches(_StatesSpec(schematic, _PDK, _SHORT))
        self.assertEqual(
            [name for name, _ in roots],
            ["", "operating point loaded", "operating point unloaded"],
        )
        self.assertEqual(
            misplaced(roots, _PARENT_GENERATOR, _CHILDREN, _OTHERS),
            [
                f"operating point loaded: XL: made by {_STAGES}:stage at "
                "parameters that are no child's: they differ from first "
                "(//blocks/stage)'s in nm: 400, not 150"
            ],
        )

    def test_a_block_that_an_activity_places_is_a_use(self) -> None:
        """A spec may declare DC states and activities both, as a charge
        pump's would; every activity's testbench is a bench whose blocks
        the test checks too."""
        schematic = _parent(_STAGE(_SHORT, _PDK), _STAGE(_LONG, _PDK))
        roots = [("", schematic)] + benches(_PumpSpec(schematic, _PDK, _SHORT))
        self.assertEqual(
            [name for name, _ in roots],
            ["", "operating point held", "activity pumping"],
        )
        self.assertEqual(
            misplaced(roots, _PARENT_GENERATOR, _CHILDREN, _OTHERS),
            [
                f"activity pumping: XL: made by {_STAGES}:stage at "
                "parameters that are no child's: they differ from first "
                "(//blocks/stage)'s in nm: 400, not 150"
            ],
        )


def _powered(p: Length, pdk: Pdk) -> Block:
    """A stage on a supply and a ground."""
    core = pdk.device_class("core")
    netlist = Netlist()
    nmos = core.nmos(w=core.min_width_nm, l=units.length_nm(p))
    netlist.add("M1", nmos, d="vdd", g="vdd", s="vss", b="vss")
    return netlist.build("powered", [supply("vdd"), ground("vss")])


# Another block's declared generator of a stage on a supply.
_POWERED = Generator("powered", Length, _powered, _STAGES)


def _switched(p: Length, pdk: Pdk) -> Block:
    """A parent of two stages: X1 on its supply, vdd, and X2 on vvdd, which
    a switch of its own, M1, gives from vdd, a domain of its own; and a
    cell of its own code, Y, which places a third stage on vdd."""
    core = pdk.device_class("core")
    netlist = Netlist()
    netlist.add("X1", _POWERED(p, pdk), vdd="vdd", vss="vss")
    netlist.add("X2", _POWERED(p, pdk), vdd="vvdd", vss="vss")
    switch = core.pmos(w=core.min_width_nm, l=core.min_length_nm)
    netlist.add("M1", switch, d="vvdd", g="vss", s="vdd", b="vdd")
    netlist.add("Y", _OWN_CELL(p, pdk), top="vdd", bottom="vss")
    return netlist.build("switched", [supply("vdd"), ground("vss")])


def _own_cell(p: Length, pdk: Pdk) -> Block:
    """A cell of the parent's own code that places a stage on its ports."""
    netlist = Netlist()
    netlist.add("Z", _POWERED(p, pdk), vdd="top", vss="bottom")
    return netlist.build("own", [inout("top"), inout("bottom")])


# The parent's own generator of that cell.
_OWN_CELL = Generator("own", Length, _own_cell, _PARENT)


def _lifetime(celsius: float, low: float = 0.9, high: float = 1.1) -> Use:
    """A use's requirements that state its chip's lifetime at `celsius`,
    at supplies from `low` to `high` of the nominal."""
    found = Use()
    found.lifetime.temperature.value = celsius
    found.lifetime.temperature.unit = "degC"
    found.lifetime.supply_scales.extend(sorted({low, 1.0, high}))
    return found


def _use(target: str, requirements: Use | None) -> Child:
    """The stage at the short length as a child, `target`, with its use."""
    return replace(
        _child("stage", target, _POWERED, _SHORT),
        spec=f"{__name__}:_LifetimeSpec",
        requirements=requirements,
    )


def _parent_of(requirements: Use | None) -> children.Parent:
    return children.Parent(
        "//blocks/parent",
        "sky130A",
        _PARENT_GENERATOR,
        _switched(_SHORT, _PDK),
        requirements,
    )


class CoolerTest(unittest.TestCase):
    """A child's use runs no cooler than its parent's, and on no less of
    its supplies' range where it joins them."""

    def test_a_child_as_hot_as_its_parent(self) -> None:
        for celsius in (125, 150):
            self.assertEqual(
                cooler(_parent_of(_lifetime(125)), [_use("//t:x", _lifetime(celsius))]),
                [],
            )

    def test_a_cooler_child(self) -> None:
        (problem,) = cooler(
            _parent_of(_lifetime(125)), [_use("//blocks/stage", _lifetime(85))]
        )
        self.assertEqual(
            problem,
            "stage (//blocks/stage) states a junction temperature of 85 °C, "
            "cooler than //blocks/parent's 125 °C on sky130A: a die has one "
            "temperature, so the child's target would be qualified for a longer "
            "life than it gets there; place a variant of it that states the "
            "parent's",
        )

    def test_supplies_where_a_child_joins_its_parents(self) -> None:
        """X1 on the parent's vdd, and Z in a cell of the parent's own
        code, join its supply; X2, on the switch's vvdd, doesn't, so its
        range isn't the parent's."""
        joined = children.supplied(
            _switched(_SHORT, _PDK), _PARENT_GENERATOR, [_use("//t:x", None)], _OTHERS
        )
        self.assertEqual(
            joined, {"stage": [("X1", "vdd", "vdd"), ("Y/Z", "vdd", "vdd")]}
        )
        (problem,) = cooler(
            _parent_of(_lifetime(125)), [_use("//t:x", _lifetime(125, 0.95, 1.05))]
        )
        self.assertEqual(
            problem,
            "stage (//t:x) states supplies of 0.95 to 1.05 of the nominal, which "
            "don't cover //blocks/parent's 0.9 to 1.1 on sky130A, though X1's "
            "supply port vdd joins the parent's supply vdd (and 1 more "
            "instance): place a variant of it that states the parent's range",
        )
        wider = _use("//t:x", _lifetime(125, 0.8, 1.2))
        self.assertEqual(cooler(_parent_of(_lifetime(125)), [wider]), [])

    def test_uses_without_an_electromigration_check_are_exempt(self) -> None:
        """A child without one, or every child of a parent without one,
        states no lifetime and is exempt."""
        self.assertEqual(cooler(_parent_of(_lifetime(125)), [_use("//t:x", None)]), [])
        self.assertEqual(cooler(_parent_of(None), [_use("//t:x", _lifetime(85))]), [])

    def test_a_use_that_states_no_lifetime(self) -> None:
        (problem,) = cooler(_parent_of(_lifetime(125)), [_use("//t:x", Use())])
        self.assertIn("//t:x on sky130A: its requirements don't set lifetime", problem)
        (problem,) = cooler(_parent_of(Use()), [_use("//t:x", _lifetime(125))])
        self.assertIn("//blocks/parent on sky130A: its requirements don't set", problem)

    def test_a_child_without_its_use(self) -> None:
        """cooler needs each child's use, which only the children test's
        arguments give."""
        with self.assertRaisesRegex(ValueError, "no --child-use gives its use"):
            cooler(_parent_of(_lifetime(125)), _CHILDREN)

    def test_each_childs_use_from_its_own_argument(self) -> None:
        """`--child-use` gives each child's spec and requirements, by its
        field, an empty path for a child that states no lifetime; a use of
        no child, two of one, or a child without one is an error."""
        directory = Path(tempfile.mkdtemp())
        path = directory / "requirements.txtpb"
        path.write_text(text_format.MessageToString(_lifetime(125)))
        spec = f"{__name__}:_LifetimeSpec"
        used = children.with_uses(
            _CHILDREN, [f"first|{spec}|{path}", f"second|{spec}|"]
        )
        self.assertEqual([c.spec for c in used], [spec, spec])
        self.assertEqual(used[0].requirements, _lifetime(125))
        self.assertIsNone(used[1].requirements)
        for uses, error in (
            (
                [f"first|{spec}|", f"second|{spec}|", f"third|{spec}|"],
                "names no child's field: third",
            ),
            ([f"first|{spec}|", f"first|{spec}|"], "gives first's use twice"),
            ([f"first|{spec}|"], "gives no use of second"),
        ):
            with self.subTest(error=error):
                with self.assertRaisesRegex(ValueError, error):
                    children.with_uses(_CHILDREN, uses)


class _LifetimeSpec(
    Spec[Length, Use],
    no_operating_point="a fixture of the children test, whose uses it reads",
    no_activity="a fixture of the children test, whose uses it reads",
):
    pass


class MainTest(unittest.TestCase):
    """The test's program, as BUILD runs it, on files at absolute paths,
    which the runfiles give as they are."""

    def run_main(
        self, length: int, uses: tuple[float, float] | None = None
    ) -> tuple[int, str]:
        """The test of a parent that places a stage `length` long, its first
        child the stage at the short length; with `uses`, the parent's and
        the child's temperatures, each in its requirements, else neither
        with an electromigration check."""
        directory = Path(tempfile.mkdtemp())
        parent = directory / "parent.txtpb"
        parent.write_text(text_format.MessageToString(units.nm(length)))
        child = directory / "stage.txtpb"
        child.write_text(text_format.MessageToString(_SHORT))
        given: list[str] = ["--no-layout"]
        stated = ""
        if uses is not None:
            files = []
            for name, celsius in zip(("parent", "child"), uses):
                path = directory / f"{name}_requirements.txtpb"
                path.write_text(text_format.MessageToString(_lifetime(celsius)))
                files.append(path)
            given = [
                f"--spec={__name__}:_LifetimeSpec",
                f"--requirements-file={files[0]}",
            ]
            stated = str(files[1])
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            status = children.main(
                [
                    "--block=//blocks/parent",
                    f"--generator={__name__}:_PARENT_GENERATOR",
                    f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
                    f"--parameters-file={parent}",
                    *given,
                    f"--child=first|//blocks/stage|{__name__}:_STAGE|{child}",
                    f"--child-use=first|{__name__}:_LifetimeSpec|{stated}",
                    f"--other=//blocks/stage|{__name__}:_STAGE|{_STAGES}",
                ]
            )
        return status, stdout.getvalue()

    def test_a_child_cooler_than_its_parent_fails(self) -> None:
        self.assertEqual(self.run_main(150, (125, 125))[0], 0)
        status, out = self.run_main(150, (125, 85))
        self.assertEqual(status, 1)
        self.assertEqual(
            out,
            "//blocks/parent on sky130A places children whose uses run cooler "
            "than its own, or on less of its supplies' range, or state no "
            "lifetime:\n"
            "  first (//blocks/stage) states a junction temperature of 85 °C, "
            "cooler than //blocks/parent's 125 °C on sky130A: a die has one "
            "temperature, so the child's target would be qualified for a longer "
            "life than it gets there; place a variant of it that states the "
            "parent's\n",
        )

    def test_listed_unchecked_exempts_parent_or_child(self) -> None:
        directory = Path(tempfile.mkdtemp())
        parent = directory / "parent.txtpb"
        parent.write_text(text_format.MessageToString(units.nm(150)))
        child = directory / "stage.txtpb"
        child.write_text(text_format.MessageToString(_SHORT))
        parent_req = directory / "parent_requirements.txtpb"
        parent_req.write_text(text_format.MessageToString(_lifetime(125)))
        child_req = directory / "child_requirements.txtpb"
        child_req.write_text(text_format.MessageToString(_lifetime(85)))
        child_no_lifetime = directory / "child_no_lifetime.txtpb"
        child_no_lifetime.write_text(text_format.MessageToString(Use()))
        em_unchecked = directory / "em.binpb"
        em_unchecked.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration",
                unchecked_why="no DC state",
            ).SerializeToString()
        )
        em_empty = directory / "em_empty.binpb"
        em_empty.write_bytes(
            exceptions_pb2.CheckExceptions(
                check="electromigration",
            ).SerializeToString()
        )
        base_args = [
            "--block=//blocks/parent",
            f"--generator={__name__}:_PARENT_GENERATOR",
            f"--pdk-manifest={pdk_testing.manifest_path('sky130A')}",
            f"--parameters-file={parent}",
            f"--spec={__name__}:_LifetimeSpec",
            f"--requirements-file={parent_req}",
            f"--child=first|//blocks/stage|{__name__}:_STAGE|{child}",
            f"--other=//blocks/stage|{__name__}:_STAGE|{_STAGES}",
        ]
        # Parent opts out via --listed: skips reading both child exceptions and
        # child requirements (nonexistent paths prove neither is opened).
        missing_child_exc = directory / "missing_child_em.binpb"
        missing_child_req = directory / "missing_child_req.txtpb"
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(
                children.main(
                    [
                        *base_args,
                        f"--child-use=first|{__name__}:_LifetimeSpec|{missing_child_req}",
                        f"--listed=electromigration|{em_unchecked}",
                        f"--listed-child=//blocks/stage|electromigration|{missing_child_exc}",
                    ]
                ),
                0,
            )
        # Migrated child opted out via --listed-child with no Lifetime in its
        # requirements (and even with an unreadable path) passes cooler because
        # its requirements are never read.
        for req_path in (child_no_lifetime, missing_child_req):
            with self.subTest(req_path=req_path.name):
                with contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(
                        children.main(
                            [
                                *base_args,
                                f"--child-use=first|{__name__}:_LifetimeSpec|{req_path}",
                                f"--listed-child=//blocks/stage|electromigration|{em_unchecked}",
                            ]
                        ),
                        0,
                    )
        # Migrated child with empty CheckExceptions (not opted out) still has
        # to pass cooler and fails when cooler than parent.
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            status = children.main(
                [
                    *base_args,
                    f"--child-use=first|{__name__}:_LifetimeSpec|{child_req}",
                    f"--listed-child=//blocks/stage|electromigration|{em_empty}",
                ]
            )
        self.assertEqual(status, 1)
        self.assertIn("cooler than //blocks/parent's 125 °C", stdout.getvalue())
        # --no-layout alone exempts a parent that still has a spec and a
        # cooler child (isolating --no-layout from the missing-spec path).
        with contextlib.redirect_stdout(io.StringIO()):
            status = children.main(
                [
                    *base_args,
                    "--no-layout",
                    f"--child-use=first|{__name__}:_LifetimeSpec|{child_req}",
                ]
            )
        self.assertEqual(status, 0)

    def test_a_parent_that_places_its_child_at_its_parameters_passes(self) -> None:
        status, out = self.run_main(150)
        self.assertEqual(status, 0, out)
        self.assertIn(
            "//blocks/parent on sky130A: every module that another block's code "
            "makes, in the schematic, is a child's at its parameters: first "
            "(//blocks/stage)\n  first: nm: 150\n",
            out,
        )

    def test_a_parent_that_places_its_child_otherwise_fails(self) -> None:
        status, out = self.run_main(200)
        self.assertEqual(status, 1)
        self.assertEqual(
            out,
            "//blocks/parent on sky130A places modules that other blocks' code "
            "makes but that aren't its children's, the targets of its BUILD "
            "file's children at their parameters on the process:\n"
            f"  X1: made by {__name__}:_STAGE at parameters that are no child's: "
            "they differ from first (//blocks/stage)'s in nm: 200, not 150\n",
        )


if __name__ == "__main__":
    unittest.main()
