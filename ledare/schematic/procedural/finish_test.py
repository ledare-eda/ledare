"""Tests of the finish: its replay of declarations that the tests write
themselves, the Netlist's own circuit, and each of its errors at the place
of the declaration that made it, or at no place for validation's."""

from __future__ import annotations

import unittest
from fractions import Fraction
from typing import Any

from ledare.circuit import circuit_pb2
from ledare.pdk import pdk as pdk_lib
from ledare.schematic import intents
from ledare.schematic.procedural import declarations_pb2
from ledare.schematic.procedural.finish import ScriptError, _intents, finish, render
from ledare.schematic.schematic import (
    Block,
    Netlist,
    ground,
    inout,
    no_connect,
)

_PATH = "x/finished.star"

# The script whose places the declarations name. Its lines are what the
# errors show; the declarations below state what each line would.
_TEXT = """\
\"\"\"A fixture of the finish's tests.\"\"\"
ports([inout("a"), inout("b"), ground("vss")])
capacitor("C1", "mim", a = "a", b = "b", w = 5000, l = 5000)
def bit(k):
    capacitor("C%d" % k, "mim", a = "a", b = "b", w = 5000, l = 5000, multiplier = k)
bit(2)
instance("XL", child("leaf"), a = "a", b = no_connect(), vss = "vss")
intents([minimal_match(["C1", "C2"])])
"""

_LINES = _TEXT.split("\n")


def _span(line: int) -> declarations_pb2.Span:
    """The span of line `line`'s statement, from its first character that
    isn't a space to its end, as the host gives a call's."""
    text = _LINES[line - 1]
    column = len(text) - len(text.lstrip(" ")) + 1
    return declarations_pb2.Span(
        line=line, column=column, end_line=line, end_column=len(text) + 1
    )


def _at(line: int, *callers: int) -> declarations_pb2.Place:
    return declarations_pb2.Place(
        call=_span(line), callers=[_span(caller) for caller in callers]
    )


def _port(
    name: str, role: circuit_pb2.Port.Role, column: int
) -> declarations_pb2.DeclaredPort:
    return declarations_pb2.DeclaredPort(
        port=circuit_pb2.Port(name=name, direction=circuit_pb2.Port.INOUT, role=role),
        place=declarations_pb2.Place(
            call=declarations_pb2.Span(
                line=2, column=column, end_line=2, end_column=column + 11
            )
        ),
    )


def _capacitor(
    name: str,
    place: declarations_pb2.Place,
    *,
    device_class: str = "mim",
    width: int = 5000,
    multiplier: int = 1,
    b: str = "b",
) -> declarations_pb2.Part:
    return declarations_pb2.Part(
        name=name,
        place=place,
        device=declarations_pb2.Device(
            kind=declarations_pb2.Device.CAPACITOR,
            device_class=device_class,
            pins=[
                declarations_pb2.Pin(pin="a", net="a"),
                declarations_pb2.Pin(pin="b", net=b),
            ],
            width_nm=width,
            length_nm=5000,
            multiplier=multiplier,
        ),
    )


def _declarations(
    parts: list[declarations_pb2.Part] | None = None,
    stated: list[declarations_pb2.DeclaredIntent] | None = None,
) -> declarations_pb2.Declarations:
    """The script's declarations, its parts and intents those given, or by
    default its own."""
    if parts is None:
        parts = [
            _capacitor("C1", _at(3)),
            _capacitor("C2", _at(5, 6), multiplier=2),
            declarations_pb2.Part(
                name="XL",
                place=_at(7),
                instance=declarations_pb2.Instance(
                    child="leaf",
                    pins=[
                        declarations_pb2.Pin(pin="a", net="a"),
                        declarations_pb2.Pin(pin="b", net="XL.b", open=True),
                        declarations_pb2.Pin(pin="vss", net="vss"),
                    ],
                ),
            ),
        ]
    if stated is None:
        stated = [_match("minimal_match", ["C1", "C2"])]
    return declarations_pb2.Declarations(
        module="finished",
        script=_PATH,
        ports=[
            _port("a", circuit_pb2.Port.SIGNAL, 8),
            _port("b", circuit_pb2.Port.SIGNAL, 20),
            _port("vss", circuit_pb2.Port.GROUND, 32),
        ],
        ports_place=_at(2),
        parts=parts,
        intents=stated,
    )


def _match(
    word: str,
    members: list[str],
    *,
    electrical: list[str] | None = None,
    without: list[str] | None = None,
) -> declarations_pb2.DeclaredIntent:
    preset = declarations_pb2.Preset(members=members, without=without or [])
    if electrical is not None:
        # Set where it names none too: an empty list states no electrical
        # intents, where an unset one states the preset's own.
        preset.electrical.SetInParent()
        preset.electrical.names.extend(electrical)
    # The call of `minimal_match` within line 8's `intents([...])`.
    place = declarations_pb2.Place(
        call=declarations_pb2.Span(line=8, column=10, end_line=8, end_column=37)
    )
    intent = declarations_pb2.DeclaredIntent(place=place)
    getattr(intent, word).CopyFrom(preset)
    return intent


def _intent(**case: Any) -> declarations_pb2.DeclaredIntent:
    """The intent of the one case `case`, at the place of line 8's."""
    return declarations_pb2.DeclaredIntent(
        place=_match("minimal_match", []).place, **case
    )


# Each group property's word, as the host states it, and its declaration.
_GROUPS: dict[str, type[intents.GroupIntent]] = {
    "unit_devices": intents.UnitDevices,
    "gate_direction": intents.GateDirection,
    "proximity": intents.Proximity,
    "same_well": intents.SameWell,
    "same_contact_positions": intents.SameContactPositions,
    "current_direction": intents.CurrentDirection,
    "interdigitation": intents.Interdigitation,
    "end_dummies": intents.EndDummies,
    "equal_diffusion_lengths": intents.EqualDiffusionLengths,
    "equal_metal_coverage": intents.EqualMetalCoverage,
    "no_mim_above": intents.NoMimAbove,
    "non_minimum_size": intents.NonMinimumSize,
    "equal_wiring": intents.EqualWiring,
    "common_centroid": intents.CommonCentroid,
    "equal_second_moments": intents.EqualSecondMoments,
    "compact_placement": intents.CompactPlacement,
    "equal_well_edges": intents.EqualWellEdges,
    "no_unrelated_conductors": intents.NoUnrelatedConductors,
    "wiring_drop_match": intents.WiringDropMatch,
    "equal_coupling_per_unit": intents.EqualCouplingPerUnit,
}


def _leaf() -> Block:
    """The child, a resistor from `a` to `b`."""
    netlist = Netlist()
    pdk = pdk_lib.load("gf180mcuD")
    netlist.add(
        "R1",
        pdk.resistor_class("poly_high").resistor(l=2000),
        a="a",
        b="b",
        body="vss",
    )
    return netlist.build("leaf", [inout("a"), inout("b"), ground("vss")])


class FinishTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.leaf = _leaf()

    def finished(self, declarations: declarations_pb2.Declarations) -> Block:
        return finish(declarations, _TEXT, self.pdk, {"leaf": self.leaf})

    def error(self, declarations: declarations_pb2.Declarations) -> str:
        with self.assertRaises(ScriptError) as raised:
            self.finished(declarations)
        return str(raised.exception)

    def test_the_replay_is_the_netlists_circuit(self) -> None:
        mim = self.pdk.capacitor_class("mim")
        netlist = Netlist()
        netlist.add("C1", mim.capacitor(w=5000, l=5000), a="a", b="b")
        netlist.add("C2", mim.capacitor(w=5000, l=5000, multiplier=2), a="a", b="b")
        netlist.add("XL", self.leaf, a="a", b=no_connect(), vss="vss")
        netlist.add_intents(*intents.minimal_match(("C1", "C2")))
        expected = netlist.build("finished", [inout("a"), inout("b"), ground("vss")])
        block = self.finished(_declarations())
        self.assertEqual(
            block.package.SerializeToString(deterministic=True),
            expected.package.SerializeToString(deterministic=True),
        )
        self.assertEqual(block.describe_intents(), expected.describe_intents())
        self.assertIs(block.instance("XL"), self.leaf)

    def test_a_class_that_the_pdk_lacks_at_its_part(self) -> None:
        line = _LINES[2]
        self.assertEqual(
            self.error(
                _declarations(
                    [_capacitor("C1", _at(3), device_class="mimm")], stated=[]
                )
            ),
            f"{_PATH}:3:1: gf180mcuD has no capacitor class 'mimm' (mim)\n"
            f"{line}\n{'^' * len(line)}",
        )

    def test_a_size_that_the_class_refuses_with_its_callers(self) -> None:
        line = _LINES[4]
        self.assertEqual(
            self.error(
                _declarations([_capacitor("C2", _at(5, 6), width=4000)], stated=[])
            ),
            f"{_PATH}:5:5: cap_mim_2f0fF must be at least 5000 by 5000 nm\n"
            f"{line}\n    {'^' * (len(line) - 4)}\n"
            f"{_PATH}:6:1: called here\nbit(2)\n^^^^^^",
        )

    def test_a_placement_that_the_netlist_refuses(self) -> None:
        message = self.error(
            _declarations(
                [_capacitor("C1", _at(3)), _capacitor("C1", _at(5, 6))], stated=[]
            )
        )
        self.assertTrue(
            message.startswith(f"{_PATH}:5:5: part C1 is placed more than once\n"),
            message,
        )

    def test_a_preset_that_its_helper_refuses(self) -> None:
        message = self.error(
            _declarations(
                stated=[_match("minimal_match", ["C1", "C2"], without=["end_dummies"])]
            )
        )
        self.assertTrue(
            message.startswith(
                f"{_PATH}:8:10: minimal_match: without= names EndDummies, which "
                "isn't one of its geometric intents"
            ),
            message,
        )
        self.assertIn(
            '\nintents([minimal_match(["C1", "C2"])])\n' + " " * 9 + "^" * 27,
            message,
        )

    def test_names_of_no_intent(self) -> None:
        message = self.error(
            _declarations(
                stated=[_match("precise_match", ["C1", "C2"], without=["dummies"])]
            )
        )
        self.assertTrue(
            message.startswith(
                f"{_PATH}:8:10: precise_match: `without` names `dummies`, which is "
                "no geometric intent: they are unit_devices, gate_direction, "
            ),
            message,
        )
        message = self.error(
            _declarations(
                stated=[_match("moderate_match", ["C1", "C2"], electrical=["drop"])]
            )
        )
        self.assertTrue(
            message.startswith(
                f"{_PATH}:8:10: moderate_match: `electrical` names `drop`, which is "
                "no electrical intent: they are wiring_drop_match and "
                "equal_coupling_per_unit\n"
            ),
            message,
        )

    def test_the_presets_electrical_and_without(self) -> None:
        block = self.finished(
            _declarations(
                stated=[
                    _match(
                        "precise_match",
                        ["C1", "C2"],
                        electrical=["equal_coupling_per_unit"],
                        without=["end_dummies", "common_centroid"],
                    ),
                    _match("moderate_match", ["C1", "C2"], electrical=[]),
                ]
            )
        )
        netlist = Netlist()
        netlist.add_intents(
            *intents.precise_match(
                ("C1", "C2"),
                electrical=(intents.EqualCouplingPerUnit(),),
                without=(intents.EndDummies, intents.CommonCentroid),
            ),
            *intents.moderate_match(("C1", "C2"), electrical=()),
        )
        mim = self.pdk.capacitor_class("mim")
        netlist.add("C1", mim.capacitor(w=5000, l=5000), a="a", b="b")
        netlist.add("C2", mim.capacitor(w=5000, l=5000, multiplier=2), a="a", b="b")
        netlist.add("XL", self.leaf, a="a", b=no_connect(), vss="vss")
        expected = netlist.build("finished", [inout("a"), inout("b"), ground("vss")])
        self.assertEqual(block.package, expected.package)
        self.assertEqual(block.describe_intents(), expected.describe_intents())

    def test_each_case_is_its_declaration(self) -> None:
        pair = declarations_pb2.Pair(a="C1", b="C2")
        net = declarations_pb2.Net(net="a")
        cases: list[tuple[declarations_pb2.DeclaredIntent, intents.Intent]] = [
            (_intent(symmetric=pair), intents.Symmetric(("C1", "C2"))),
            (_intent(mirrored=pair), intents.Mirrored(("C1", "C2"))),
            (_intent(sensitive=net), intents.Sensitive("a")),
            (_intent(aggressor=net), intents.Aggressor("a")),
            (_intent(speed_critical=net), intents.SpeedCritical("a")),
            (_intent(resistance_critical=net), intents.ResistanceCritical("a")),
            (
                _intent(
                    forward_biased=declarations_pb2.ForwardBiased(
                        device="M1", terminal="s", why="a swings below vss"
                    )
                ),
                intents.ForwardBiased("M1", "s", "a swings below vss"),
            ),
            (
                _intent(aging_critical=declarations_pb2.AgingCritical(device="M1")),
                intents.AgingCritical("M1"),
            ),
            (
                _intent(
                    dummy_switch=declarations_pb2.DummySwitch(
                        dummy="MD", switch="MS", node="a", numerator=2, denominator=4
                    )
                ),
                intents.DummySwitch("MD", switch="MS", node="a", ratio=Fraction(1, 2)),
            ),
            (
                _intent(
                    parasitic_symmetry=declarations_pb2.ParasiticSymmetry(
                        nets=["a"],
                        capacitance=True,
                        resistance=False,
                        exclude_capacitances=[pair],
                    )
                ),
                intents.ParasiticSymmetry(
                    nets=("a",),
                    resistance=False,
                    exclude_capacitances=(("C1", "C2"),),
                ),
            ),
        ]
        cases += [
            (
                _intent(group=declarations_pb2.Group(kind=word, members=["C1", "C2"])),
                kind(("C1", "C2")),
            )
            for word, kind in _GROUPS.items()
        ]
        for stated, expected in cases:
            with self.subTest(case=stated.WhichOneof("intent")):
                (made,) = _intents(stated)
                self.assertEqual(made, expected)
                self.assertIs(type(made), type(expected))
                self.assertEqual(made.expand(), expected.expand())
        # Every case of the oneof is one of the cases above or a preset's,
        # so the finish knows each that the host states.
        stated_cases = {stated.WhichOneof("intent") for stated, _ in cases}
        presets = {"precise_match", "moderate_match", "minimal_match"}
        descriptor = declarations_pb2.DeclaredIntent.DESCRIPTOR
        assert descriptor is not None
        oneof = descriptor.oneofs_by_name["intent"]
        self.assertEqual(stated_cases | presets, {field.name for field in oneof.fields})
        # Every declaration of intents.py, each concrete subclass of
        # `Intent` but `GroupIntent` itself, is one of the cases above: a
        # declaration added without a word fails here.
        declarations: set[type[intents.Intent]] = set()
        unseen: list[type[intents.Intent]] = [intents.Intent]
        while unseen:
            for kind in unseen.pop().__subclasses__():
                unseen.append(kind)
                declarations.add(kind)
        declarations.discard(intents.GroupIntent)
        self.assertEqual(declarations, {type(expected) for _, expected in cases})
        # The group words are each of intents.py's group properties.
        self.assertEqual(
            set(_GROUPS.values()),
            {*intents.GEOMETRIC, intents.WiringDropMatch, intents.EqualCouplingPerUnit},
        )

    def test_a_group_of_no_property_and_a_ratio_not_positive_at_their_place(
        self,
    ) -> None:
        group = _intent(group=declarations_pb2.Group(kind="centroid", members=["C1"]))
        message = self.error(_declarations(stated=[group]))
        self.assertTrue(
            message.startswith(
                f"{_PATH}:8:10: a group of no property that the finish knows "
                "(centroid); the declarations aren't the host's\n"
            ),
            message,
        )
        dummy = _intent(
            dummy_switch=declarations_pb2.DummySwitch(
                dummy="C1", switch="C2", node="a", numerator=-1, denominator=2
            )
        )
        message = self.error(_declarations(stated=[dummy]))
        self.assertTrue(
            message.startswith(f"{_PATH}:8:10: C1's ratio is -1/2, not positive\n"),
            message,
        )

    def test_intents_merge_as_the_netlists_do(self) -> None:
        """A group property on a preset's members joins its group, and an
        intent stated twice is one, as `Netlist.add_intents` makes them."""
        group = declarations_pb2.Group(kind="common_centroid", members=["C1", "C2"])
        net = declarations_pb2.Net(net="a")
        block = self.finished(
            _declarations(
                stated=[
                    _match("minimal_match", ["C1", "C2"]),
                    _intent(group=group),
                    _intent(sensitive=net),
                    _intent(sensitive=net),
                ]
            )
        )
        mim = self.pdk.capacitor_class("mim")
        netlist = Netlist()
        netlist.add("C1", mim.capacitor(w=5000, l=5000), a="a", b="b")
        netlist.add("C2", mim.capacitor(w=5000, l=5000, multiplier=2), a="a", b="b")
        netlist.add("XL", self.leaf, a="a", b=no_connect(), vss="vss")
        netlist.add_intents(
            *intents.minimal_match(("C1", "C2")),
            intents.CommonCentroid(("C1", "C2")),
            intents.Sensitive("a"),
            intents.Sensitive("a"),
        )
        expected = netlist.build("finished", [inout("a"), inout("b"), ground("vss")])
        self.assertEqual(
            block.package.SerializeToString(deterministic=True),
            expected.package.SerializeToString(deterministic=True),
        )
        self.assertEqual(block.describe_intents(), expected.describe_intents())
        self.assertEqual(len(block.module.netlist.intents), 2)

    def test_validation_at_no_place(self) -> None:
        message = self.error(
            _declarations(stated=[_match("minimal_match", ["C1", "XL"])])
        )
        self.assertTrue(
            message.startswith(f"{_PATH}: invalid circuit:\n  finished_"), message
        )
        self.assertIn("has members of 2 kinds", message)

    def test_the_nets_rule_at_no_place(self) -> None:
        """Declarations that the host didn't check, a net on one pin, fail
        the build's nets' rule, at no place, as validation's errors stand."""
        parts = [*_declarations().parts, _capacitor("C3", _at(3), b="bb")]
        self.assertEqual(
            self.error(_declarations(parts)),
            f"{_PATH}: pin b of C3 is connected to nothing else: its net, bb, is "
            "no port of finished and on no other pin (the nearest net is b); a "
            "pin left open on purpose is on no_connect()",
        )

    def test_a_child_that_the_caller_doesnt_give(self) -> None:
        with self.assertRaises(ValueError) as raised:
            finish(_declarations(), _TEXT, self.pdk, {})
        self.assertNotIsInstance(raised.exception, ScriptError)
        self.assertIn("`leaf`", str(raised.exception))


class RenderTest(unittest.TestCase):
    def test_a_span_over_lines_has_carets_to_its_first_lines_end(self) -> None:
        place = declarations_pb2.Place(
            call=declarations_pb2.Span(line=1, column=3, end_line=2, end_column=2)
        )
        self.assertEqual(
            render("p.star", "ab(cd\nef)\n", place, "it fails"),
            "p.star:1:3: it fails\nab(cd\n  ^^^\n",
        )

    def test_columns_count_characters(self) -> None:
        place = declarations_pb2.Place(
            call=declarations_pb2.Span(line=1, column=5, end_line=1, end_column=7)
        )
        self.assertEqual(
            render("p.star", 'x = "µm"\n', place, "here"),
            'p.star:1:5: here\nx = "µm"\n    ^^\n',
        )

    def test_no_place(self) -> None:
        self.assertEqual(
            render("p.star", "x\n", declarations_pb2.Place(), "it fails"),
            "p.star: it fails\n",
        )


if __name__ == "__main__":
    unittest.main()
