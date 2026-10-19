"""Tests validation (`validating`): a plan for each rule, with the whole
message of the PlanError that `draw` raises for it, which `validate`'s
problems make; the order of the stages; and the checks that the generator
runs on a picture, each with a picture's error.

The plans are the inverter's, written as a block writes it, with its
statements' sources set to lines of a block's file, and the generator's
plans of `testing`'s pictures, whose rows' sources are their lines in the
picture and whose other statements have none, changed: by an edit, whose
line here is the source of what it changes, or by `dataclasses.replace`
with statements given a source of their own."""

from __future__ import annotations

import copy
import dataclasses
import functools
import unittest
import unittest.mock
from collections.abc import Mapping, Sequence
from typing import Any, cast

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import techniques
from ic.ledare.layout.rows import (
    PlanError,
    RowsError,
    building,
    drawing,
    generating,
    routing,
    testing,
    validating,
)
from ic.ledare.layout.rows.channels import must_be_below, units
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.drawing import DrawnRows
from ic.ledare.layout.rows.picture import parse
from ic.ledare.layout.rows.plan import (
    Channel,
    Columns,
    Crossing,
    CrossingPlace,
    Edge,
    Group,
    Pins,
    Port,
    Reach,
    Row,
    RowsPlan,
    Sd,
    Seg,
    Style,
    Taps,
    Transistors,
    Twins,
    grouped,
    segs,
    tracks,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist

TECH = testing.tech("sky130A")
PDK = TECH.pdk
INVERTER_PORTS = ["a", "y", "vdd", "vss"]

# The inverter's plan, as a block writes it: each statement with the line
# of the block's code that made it.
INVERTER = RowsPlan(
    rows=(
        Taps("vdd", source="inverter_layout.py:20"),
        Transistors(("MP",), sd="up", source="inverter_layout.py:21"),
        Transistors(("MN",), sd="down", source="inverter_layout.py:22"),
        Taps("vss", source="inverter_layout.py:23"),
    ),
    twins=(),
    crossings=(),
    ports=(
        Port("a", reach="full", source="inverter_layout.py:26"),
        Port("y", reach="full", source="inverter_layout.py:27"),
        Port("vdd", reach="full", source="inverter_layout.py:28"),
        Port("vss", reach="full", source="inverter_layout.py:29"),
    ),
    columns=segs("a vdd vss y"),
    channels=(tracks(), tracks("y"), tracks("a"), tracks("y"), tracks()),
    source="inverter_layout.py:18",
)


@functools.cache
def _generated(picture: str) -> RowsPlan:
    """The generator's plan of `testing`'s picture `picture` on sky130A,
    with its ports."""
    text, devices, ports = testing.pictures(PDK)[picture]
    return generating.generate(TECH, text, devices, ports)


def _devices(picture: str) -> dict[str, circuit_pb2.Mosfet]:
    """The transistors of `testing`'s picture `picture`, on sky130A."""
    return testing.pictures(PDK)[picture][1]


def _ports(picture: str) -> list[str]:
    """The ports that `testing` draws its picture `picture` with."""
    return testing.pictures(PDK)[picture][2]


def _rows(*rows: Row) -> RowsPlan:
    """A plan of `rows`, from the top, each with a line of a block's file
    from 30 on as its source, without twins, crossings, columns or tracks:
    as much of a plan as the rows' checks look at."""
    sourced = tuple(
        dataclasses.replace(row, source=f"block_layout.py:{30 + k}")
        for k, row in enumerate(rows)
    )
    return RowsPlan(
        rows=sourced,
        twins=(),
        crossings=(),
        ports=(),
        columns=(),
        channels=tuple(Channel(source=None) for _ in range(len(rows) + 1)),
        source="block_layout.py:28",
    )


def _transistors(bulks: Mapping[str, str]) -> dict[str, circuit_pb2.Mosfet]:
    """The inverter's transistors (`testing.inverter`) under each name of
    `bulks`, with their sources on its bulk net: PMOS for the names that
    start with MP, NMOS for the others."""
    inverter = testing.inverter(PDK)
    devices: dict[str, circuit_pb2.Mosfet] = {}
    for name, bulk in bulks.items():
        mosfet = copy.deepcopy(inverter["MP" if name.startswith("MP") else "MN"])
        mosfet.s = mosfet.b = bulk
        devices[name] = mosfet
    return devices


def _on_sub(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """An NMOS transistor whose bulk, sub, is none of its other nets."""
    core = pdk.device_class("core")
    netlist = Netlist()
    mosfet = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MN", mosfet, d="y", g="a", s="vss", b="sub")
    return testing.devices(netlist)


class _ValidationTest(unittest.TestCase):
    maxDiff = None

    def assertInvalid(
        self,
        plan: RowsPlan,
        devices: Mapping[str, circuit_pb2.Mosfet],
        ports: Sequence[str],
        *lines: str,
        edges: Mapping[str, Edge] | None = None,
    ) -> None:
        """Checks that `draw` refuses `plan` with a PlanError whose message
        is `lines`, a problem each, then the plan's listing, and whose
        problems are `validate`'s, with `ports`, of which a parent joins
        those in `edges` at the cell's top or bottom edge."""
        problems = validating.validate(TECH, plan, devices, ports, edges)
        with self.assertRaises(PlanError) as raised:
            drawing.draw(TECH, plan, devices, ports, edges)
        self.assertEqual(raised.exception.problems, tuple(problems))
        expected = "\n".join([*lines, "", "Plan:", plan.describe()])
        self.assertEqual(str(raised.exception), expected)

    def assertValid(
        self,
        plan: RowsPlan,
        devices: Mapping[str, circuit_pb2.Mosfet],
        ports: Sequence[str],
        tech: Tech = TECH,
        edges: Mapping[str, Edge] | None = None,
    ) -> DrawnRows:
        """Checks that `plan` validates, and draws it."""
        self.assertEqual(validating.validate(tech, plan, devices, ports, edges), [])
        return drawing.draw(tech, plan, devices, ports, edges)


class RowsTest(_ValidationTest):
    """The rows: their number against the channels', each row's devices and
    turning, the devices' fingers and mirror images, the taps and bulks,
    and the ports."""

    def setUp(self) -> None:
        self.inverter = testing.inverter(PDK)

    def test_the_inverters_plan_is_valid(self) -> None:
        drawn = self.assertValid(INVERTER, self.inverter, INVERTER_PORTS)
        self.assertIs(drawn.plan, INVERTER)

    def test_a_plan_has_a_channel_above_each_row_and_one_below(self) -> None:
        self.assertInvalid(
            dataclasses.replace(INVERTER, channels=INVERTER.channels[:4]),
            self.inverter,
            INVERTER_PORTS,
            "inverter_layout.py:18: RowsPlan(...): 4 channels for 4 rows; a plan "
            "has one above each row and one below the last, 5",
        )

    def test_a_plan_has_a_row_of_transistors(self) -> None:
        plan = dataclasses.replace(
            INVERTER,
            rows=(INVERTER.rows[0], INVERTER.rows[3]),
            channels=INVERTER.channels[:3],
        )
        self.assertInvalid(
            plan,
            self.inverter,
            INVERTER_PORTS,
            "inverter_layout.py:18: RowsPlan(...): no row has transistors; list "
            "the schematic's MOSFETs in rows",
        )

    def test_a_row_names_transistors(self) -> None:
        row = Transistors((), sd="up", source="inverter_layout.py:21")
        plan = dataclasses.replace(
            INVERTER, rows=(INVERTER.rows[0], row, *INVERTER.rows[2:])
        )
        self.assertInvalid(
            plan,
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:21: Transistors((), sd="up"): the row names no '
            "transistors; name at least one, or leave the row out",
        )

    def test_a_mirrored_row_names_as_many_on_each_side(self) -> None:
        """A row with one on its left and none on its right, which
        `right=None` would make a row that isn't mirrored."""
        pair = _generated("pair")
        row = Transistors(("M1",), (), sd="down", source="pair_layout.py:12")
        plan = dataclasses.replace(pair, rows=(row, *pair.rows[1:]))
        self.assertInvalid(
            plan,
            _devices("pair"),
            _ports("pair"),
            'pair_layout.py:12: Transistors(("M1",), (), sd="down"): the row names '
            "1 transistor left of the axis and 0 right of it; a mirrored row names "
            "as many on each side, each the mirror image of the one at the "
            "mirrored place, or right=None for a row that isn't mirrored",
        )

    def test_a_row_is_turned_up_or_down(self) -> None:
        """A choice outside `Sd`, which only code that ty doesn't check can
        make, as it can a crossing's (see CrossingsTest)."""
        row = Transistors(("MP",), sd=cast(Sd, "UP"), source="inverter_layout.py:21")
        plan = dataclasses.replace(
            INVERTER, rows=(INVERTER.rows[0], row, *INVERTER.rows[2:])
        )
        self.assertInvalid(
            plan,
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:21: Transistors(("MP",), sd="UP"): sd is "UP"; a '
            'row\'s sources and drains are "up" or "down"',
        )

    def test_a_rows_dummies_are_a_whole_number_from_0(self) -> None:
        """Dummies that `row` and `with_row` would refuse, which only code
        that ty doesn't check can give, each after the row's line."""
        for wrong, shown in ((-1, "-1"), (1.5, "1.5"), (True, "True")):
            with self.subTest(shown):
                row = Transistors(
                    ("MP",),
                    sd="up",
                    dummies=cast(int, wrong),
                    source="inverter_layout.py:21",
                )
                plan = dataclasses.replace(
                    INVERTER, rows=(INVERTER.rows[0], row, *INVERTER.rows[2:])
                )
                self.assertInvalid(
                    plan,
                    self.inverter,
                    INVERTER_PORTS,
                    f'inverter_layout.py:21: Transistors(("MP",), sd="up", '
                    f"dummies={shown}): dummies is {shown}; a row's dummies are a "
                    "whole number from 0, the dummy fingers at each of its ends; 0 "
                    "for none",
                )

    def test_dummies_at_a_rows_ends_are_valid(self) -> None:
        """At the ends of rows that end on their bulk and of rows that end
        on other nets, and in mirrored rows; their gates on the bulk need
        tracks or a rail where a row ends on another net, which the
        generator's channels list, as validation checks."""
        pictures = testing.pictures(PDK)
        for name in ("inverter", "pair", "mirror", "quad", "mirror_load", "turned"):
            text, devices, ports = pictures[name]
            rows = generating.picture_rows(parse(text))
            with self.subTest(name):
                planned = generating.complete(
                    TECH,
                    tuple(
                        dataclasses.replace(r, dummies=1)
                        if isinstance(r, Transistors)
                        else r
                        for r in rows
                    ),
                    devices,
                    ports,
                )
                drawn = self.assertValid(planned, devices, ports)
                self.assertTrue(drawn.dummies)

    def test_a_rows_names_are_core_mosfets_of_one_polarity(self) -> None:
        """M9 isn't in the schematic, MT is a thick-oxide device, and MP is
        PMOS where MN is NMOS: each a problem of the row."""
        devices = dict(self.inverter)
        devices["MT"] = copy.deepcopy(devices["MN"])
        devices["MT"].device_class = "thick"
        plan = _rows(
            Taps("vdd"), Transistors(("MP", "M9", "MN", "MT"), sd="up"), Taps("vss")
        )
        self.assertInvalid(
            plan,
            devices,
            [],
            'block_layout.py:31: row("MP M9 MN MT", sd="up"): '
            "M9 is not a MOSFET of the schematic; the schematic's MOSFETs are MN, "
            "MP and MT",
            'block_layout.py:31: row("MP M9 MN MT", sd="up"): '
            "MT is a thick device; rows only draw core devices",
            'block_layout.py:31: row("MP M9 MN MT", sd="up"): '
            "MP is PMOS and MN NMOS; a row's transistors are all NMOS or all "
            "PMOS, so give them rows of their own",
        )

    def test_a_devices_fingers_are_split_evenly_between_its_places(self) -> None:
        """MP's one finger can't be split between two places, nor can three
        of the tail's, M0, as its own image in a mirrored row: the problem
        says what would split them."""
        plan = _rows(
            Taps("vdd"),
            Transistors(("MP", "MP"), sd="up"),
            Transistors(("MN",), sd="down"),
            Taps("vss"),
        )
        self.assertInvalid(
            plan,
            self.inverter,
            [],
            'block_layout.py:31: row("MP MP", sd="up"): MP has 1 '
            "finger, which can't be split evenly between its 2 places in the "
            "plan; give it a multiple of 2 fingers, or 1 place",
        )
        devices = _devices("pair")
        devices["M0"] = copy.deepcopy(devices["M0"])
        devices["M0"].fingers = 3
        self.assertInvalid(
            _generated("pair"),
            devices,
            _ports("pair"),
            'line 3: row("M0 | M0", sd="up"): M0 has 3 fingers, '
            "which can't be split evenly between its 2 places in the plan; as its "
            "own image in a mirrored row, it has an even number of places there, "
            "so give it an even number of fingers, or a third place in a row "
            "without an axis",
        )

    def test_mirror_images_are_of_one_size(self) -> None:
        """M2's fingers are half as wide as M1's."""
        self.assertInvalid(
            _generated("pair"),
            testing.pair(PDK, w2=1000),
            _ports("pair"),
            'line 2: row("M1 | M2", sd="down"): M1 and M2 are '
            "mirror images but differ in size (fingers 1 and 0.5 um wide); "
            "mirrored places hold devices of one size, or one device on the axis",
        )

    def test_mirror_images_have_as_many_fingers_per_place(self) -> None:
        """M1 is in a row of its own too, so its two fingers are one per
        place, where M2's are two in one."""
        pair = _generated("pair")
        alone = Transistors(("M1",), sd="up", source="pair_layout.py:13")
        plan = dataclasses.replace(
            pair,
            rows=(pair.rows[0], alone, *pair.rows[1:]),
            channels=(tracks(), *pair.channels),
        )
        self.assertInvalid(
            plan,
            _devices("pair"),
            _ports("pair"),
            'line 2: row("M1 | M2", sd="down"): M1 and M2 are '
            "mirror images but have 2 and 1 places in the plan, so 1 and 2 "
            "fingers per place; give them as many places, so that mirrored "
            "places hold as many fingers",
        )

    def test_a_device_is_mirrored_to_one_other(self) -> None:
        """Each of the pair's three transistors is in two rows, mirrored to
        another in each: each is mirrored to two, found where the second
        row mirrors it."""
        plan = _rows(
            Transistors(("M1",), ("M2",), sd="up"),
            Transistors(("M2",), ("M0",), sd="up"),
            Transistors(("M0",), ("M1",), sd="up"),
            Taps("vss"),
        )
        self.assertInvalid(
            plan,
            _devices("pair"),
            [],
            'block_layout.py:31: row("M2 | M0", sd="up"): M2 is '
            "mirrored to both M1 and M0; a device is mirrored to one other, or to "
            "itself on the axis",
            'block_layout.py:32: row("M0 | M1", sd="up"): M0 is '
            "mirrored to both M2 and M1; a device is mirrored to one other, or to "
            "itself on the axis",
            'block_layout.py:32: row("M0 | M1", sd="up"): M1 is '
            "mirrored to both M2 and M0; a device is mirrored to one other, or to "
            "itself on the axis",
        )

    def test_a_tap_row_is_the_bulk_of_nmos_or_of_pmos_transistors(self) -> None:
        """Of none, vcc; and of both, vss, once MP's bulk is vss too, which
        leaves vdd the bulk of none."""
        plan = dataclasses.replace(
            INVERTER,
            rows=(*INVERTER.rows, Taps("vcc", source="inverter_layout.py:24")),
            channels=(*INVERTER.channels, tracks()),
        )
        self.assertInvalid(
            plan,
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:24: tap("vcc"): vcc is the bulk of no transistor '
            "in the rows; theirs are vdd (PMOS) and vss (NMOS)",
        )
        devices = dict(self.inverter)
        devices["MP"] = copy.deepcopy(devices["MP"])
        devices["MP"].b = "vss"
        self.assertInvalid(
            INVERTER,
            devices,
            INVERTER_PORTS,
            'inverter_layout.py:20: tap("vdd"): vdd is the bulk of no transistor '
            "in the rows; theirs is vss (NMOS and PMOS)",
            'inverter_layout.py:23: tap("vss"): vss is the bulk of both NMOS and '
            "PMOS transistors, so its taps would be both substrate and well taps; "
            "the substrate is NMOS transistors' bulk and a well PMOS "
            "transistors', so give them different bulk nets",
        )

    def test_a_wells_taps_are_in_a_well_with_a_pmos_row(self) -> None:
        """vdd's taps are next to MN, outside MP's well."""
        rows = INVERTER.rows
        plan = dataclasses.replace(INVERTER, rows=(rows[0], rows[2], rows[1], rows[3]))
        self.assertInvalid(
            plan,
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:20: tap("vdd"): vdd is the bulk of PMOS '
            "transistors, so these are a well's taps, but no PMOS row is in "
            "their well; put the row next to a PMOS row, or to a well's taps next "
            "to one",
        )

    def test_a_rows_transistors_share_a_bulk_net(self) -> None:
        devices = _devices("pair")
        devices["M2"] = copy.deepcopy(devices["M2"])
        devices["M2"].b = "x"
        self.assertInvalid(
            _generated("pair"),
            devices,
            _ports("pair"),
            'line 2: row("M1 | M2", sd="down"): M1\'s bulk is vss '
            "and M2's is x; a row's transistors share a bulk net, so give M2 a "
            "row of its own",
        )

    def test_the_rows_of_a_well_share_a_bulk_net(self) -> None:
        """MP2 and MP3 are in MP1's well, under its taps, on another net.
        (That no tap of theirs reaches them is left until they share the
        well's net.)"""
        devices = _transistors({"MP1": "vdd", "MP2": "s2", "MP3": "s2", "MN": "vss"})
        plan = _rows(
            Taps("vdd"),
            Transistors(("MP1",), sd="up"),
            Transistors(("MP2",), sd="up"),
            Transistors(("MP3",), sd="up"),
            Taps("vss"),
            Transistors(("MN",), sd="up"),
        )
        self.assertInvalid(
            plan,
            devices,
            [],
            'block_layout.py:32: row("MP2", sd="up"): the rows in a '
            "well share a bulk net, and this row's is s2 where the others' in its "
            "well are vdd; put a row that isn't in a well between them",
            'block_layout.py:33: row("MP3", sd="up"): the rows in a '
            "well share a bulk net, and this row's is s2 where the others' in its "
            "well are vdd; put a row that isn't in a well between them",
        )

    def test_the_rows_outside_wells_share_the_substrates_net(self) -> None:
        """MN1 and MN2 are both on the substrate, though a well is between
        them, and so are s2's taps."""
        devices = _transistors({"MN1": "vss", "MP": "vdd", "MN2": "s2"})
        plan = _rows(
            Taps("vss"),
            Transistors(("MN1",), sd="up"),
            Transistors(("MP",), sd="up"),
            Taps("vdd"),
            Transistors(("MN2",), sd="up"),
            Taps("s2"),
        )
        self.assertInvalid(
            plan,
            devices,
            [],
            'block_layout.py:34: row("MN2", sd="up"): the rows outside '
            "wells are all on the substrate, so they share a bulk net, and this "
            "row's is s2 where the others' are vss; give its transistors the "
            "others' bulk",
            'block_layout.py:35: tap("s2"): the rows outside wells are all on '
            "the substrate, so they share a bulk net, and this row's is s2 where "
            "the others' are vss; make it a row of the others' taps, or leave it "
            "out",
        )

    def test_a_tap_row_of_its_bulk_reaches_each_row(self) -> None:
        """For NMOS, outside wells: MN without vss's taps; for PMOS, in its
        well: MP, without vdd's."""
        self.assertInvalid(
            dataclasses.replace(
                INVERTER, rows=INVERTER.rows[:3], channels=INVERTER.channels[:4]
            ),
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:22: row("MN", sd="down"): no '
            'tap("vss") row reaches these NMOS transistors\' bulk without '
            'crossing a well; add tap("vss") with no row in a well between it '
            "and this row",
        )
        self.assertInvalid(
            dataclasses.replace(
                INVERTER, rows=INVERTER.rows[1:], channels=INVERTER.channels[1:]
            ),
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:21: row("MP", sd="up"): no tap("vdd") '
            "row reaches these PMOS transistors' bulk in their well; add "
            'tap("vdd") in their well, next to this row or to another in it',
        )

    def test_a_tap_row_beyond_a_well_or_outside_one_reaches_no_row(self) -> None:
        """For NMOS: MN's only vss taps are above MP's well. For PMOS: MP2's
        only vdd taps are in MP1's well, which vss's taps and MN, outside
        wells, part from MP2's."""
        self.assertInvalid(
            _rows(
                Taps("vss"),
                Transistors(("MP",), sd="up"),
                Taps("vdd"),
                Transistors(("MN",), sd="up"),
            ),
            self.inverter,
            [],
            'block_layout.py:33: row("MN", sd="up"): no tap("vss") '
            "row reaches these NMOS transistors' bulk without crossing a well; "
            'add tap("vss") with no row in a well between it and this row',
        )
        self.assertInvalid(
            _rows(
                Taps("vdd"),
                Transistors(("MP1",), sd="up"),
                Taps("vss"),
                Transistors(("MN",), sd="up"),
                Transistors(("MP2",), sd="up"),
            ),
            _transistors({"MP1": "vdd", "MN": "vss", "MP2": "vdd"}),
            [],
            'block_layout.py:34: row("MP2", sd="up"): no tap("vdd") '
            "row reaches these PMOS transistors' bulk in their well; add "
            'tap("vdd") in their well, next to this row or to another in it',
        )

    def test_every_port_is_on_the_rows(self) -> None:
        """q is on none of the inverter's transistors or taps. A port that
        is a bulk net without its tap row is the missing tap's problem, as
        the port is checked only once the taps are as they must be."""
        self.assertInvalid(
            INVERTER,
            self.inverter,
            [*INVERTER_PORTS, "q"],
            "inverter_layout.py:18: RowsPlan(...): port q is not on any transistor "
            "or tap in the rows; a port must be a source, drain or gate of the "
            "rows' transistors, or a tap row's net",
        )
        self.assertInvalid(
            _rows(Transistors(("MN",), sd="up")),
            _on_sub(PDK),
            ["sub"],
            'block_layout.py:30: row("MN", sd="up"): no tap("sub") '
            "row reaches these NMOS transistors' bulk without crossing a well; add "
            'tap("sub") with no row in a well between it and this row',
        )

    def test_every_problem_of_the_rows_is_given(self) -> None:
        """A channel too few, a device that isn't the schematic's and one
        whose fingers can't be split: the problems of different rules, and
        of the plan and of its rows, all at once, in the order of the
        rules."""
        plan = dataclasses.replace(
            _rows(
                Taps("vdd"),
                Transistors(("MP", "MP"), sd="up"),
                Transistors(("M9",), sd="down"),
                Taps("vss"),
            ),
            channels=(tracks(),),
        )
        self.assertInvalid(
            plan,
            self.inverter,
            [],
            "block_layout.py:28: RowsPlan(...): 1 channel for 4 rows; a plan has "
            "one above each row and one below the last, 5",
            'block_layout.py:32: row("M9", sd="down"): M9 is not a '
            "MOSFET of the schematic; the schematic's MOSFETs are MN and MP",
            'block_layout.py:31: row("MP MP", sd="up"): MP has 1 '
            "finger, which can't be split evenly between its 2 places in the "
            "plan; give it a multiple of 2 fingers, or 1 place",
        )

    def test_a_plan_to_draw_has_no_crossings_places(self) -> None:
        """A place among the rows, which only a partial plan has: the only
        problem, as it would make every other rule count it as a row."""
        plan = _generated("quad")
        place = CrossingPlace(
            "i1", rising=None, style=None, pins=None, source="quad_layout.py:30"
        )
        rows = (*plan.rows[:3], cast(Row, place), *plan.rows[3:])
        self.assertInvalid(
            dataclasses.replace(plan, rows=rows),
            _devices("quad"),
            _ports("quad"),
            'quad_layout.py:30: crossing("i1"): a crossing\'s place is a partial '
            "plan's, not a row; layout.plan_rows completes a partial plan, which "
            "makes it a Crossing with its channel, and layout.rows(plan) draws a "
            "complete one",
        )


class TwinsTest(_ValidationTest):
    """Twins are two nets without an image, each in one pair; the library
    accepts any two."""

    def setUp(self) -> None:
        self.plan = _generated("mirror_load")
        self.devices = _devices("mirror_load")
        self.ports = _ports("mirror_load")

    def test_twins_are_nets_without_an_image(self) -> None:
        """inp has one, inn; t is its own; q isn't the rows' at all."""
        plan = dataclasses.replace(
            self.plan,
            twins=(
                Twins("x", "inp", source="ota_layout.py:34"),
                Twins("t", "q", source="ota_layout.py:35"),
            ),
        )
        lost = "the nets without an image here are out and x"
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'ota_layout.py:34: Twins("x", "inp"): inp has an image, inn, so it '
            f"can't be a twin; {lost}",
            'ota_layout.py:35: Twins("t", "q"): t is its own image, so it can\'t '
            f"be a twin; {lost}",
            'ota_layout.py:35: Twins("t", "q"): q is no net of the rows, so it '
            f"can't be a twin; {lost}",
        )

    def test_a_net_in_no_mirrored_row_has_no_twin(self) -> None:
        """With the tail in a row without an axis, its gate, bias, is in no
        mirrored row: it is its own image."""
        picture = testing.MIRROR_LOAD.replace("M5 | M5", "M5")
        plan = generating.generate(TECH, picture, self.devices, self.ports)
        plan = dataclasses.replace(
            plan, twins=(Twins("bias", "x", source="ota_layout.py:34"),)
        )
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'ota_layout.py:34: Twins("bias", "x"): bias is in no mirrored row, so '
            "it can't be a twin; the nets without an image here are out and x",
        )

    def test_a_twin_is_another_net(self) -> None:
        plan = dataclasses.replace(
            self.plan, twins=(Twins("x", "x", source="ota_layout.py:34"),)
        )
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'ota_layout.py:34: Twins("x", "x"): x is paired with itself; a net\'s '
            "twin is another net without an image",
        )

    def test_a_net_has_one_twin(self) -> None:
        plan = dataclasses.replace(
            self.plan,
            twins=(
                Twins("out", "x", source="ota_layout.py:34"),
                Twins("x", "out", source="ota_layout.py:35"),
            ),
        )
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'ota_layout.py:35: Twins("x", "out"): x is in twins[0] too; a net has '
            "one twin at most",
            'ota_layout.py:35: Twins("x", "out"): out is in twins[0] too; a net '
            "has one twin at most",
        )

    def test_any_two_nets_without_an_image_may_be_twins(self) -> None:
        """x would mirror to both y and z, so the generator pairs none of
        the three; a plan may pair any two, and draws them as twins: their
        columns at x and -x."""
        devices = testing.three_lost(PDK)
        ports = ["x", "y", "z"]
        picture = testing.Picture(TECH, testing.THREE_LOST, devices, ports)
        self.assertEqual(picture.twins, {})
        for a, b in (("x", "y"), ("y", "z"), ("x", "z")):
            with self.subTest(a=a, b=b):
                plan = picture.plan(picture.ways[0], twins={a: b, b: a})
                self.assertEqual(plan.twins, (Twins(a, b),))
                drawn = self.assertValid(plan, devices, ports)
                (x,) = drawn.column(a)
                self.assertEqual(drawn.column(b), (-x,))


class CrossingsTest(_ValidationTest):
    """A crossing is two nets that cross the axis and are each other's
    image, each in one crossing, with the plan's choices; and every such
    pair crosses."""

    def setUp(self) -> None:
        self.plan = _generated("quad")
        self.devices = _devices("quad")
        self.ports = _ports("quad")

    def test_a_crossing_is_of_mirror_images(self) -> None:
        """o2 isn't i1's image, and so it is in two crossings."""
        wrong = Crossing(
            "i1", "o2", style="four_tracks", pins="one", source="quad_layout.py:40"
        )
        plan = dataclasses.replace(self.plan, crossings=(wrong, self.plan.crossings[1]))
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'quad_layout.py:40: Crossing("i1", "o2", style="four_tracks", '
            "pins=\"one\"): o2 isn't i1's image; i1's image is i2",
            'Crossing("o1", "o2", style="four_tracks", pins="one"): o2 is in '
            "crossings[0] too; a net crosses its image once",
        )

    def test_a_crossing_is_of_nets_that_cross_the_axis(self) -> None:
        """t and b are their own images; the pair's outputs have terminals
        on one side each; the OTA's x has no image; and the inverter has no
        axis."""
        own = Crossing("t", "b", style="four_tracks", pins="one", source=None)
        plan = dataclasses.replace(self.plan, crossings=(*self.plan.crossings, own))
        crossing = "the nets that cross the axis here are i1/i2 and o1/o2"
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            'Crossing("t", "b", style="four_tracks", pins="one"): t is its own '
            f"image, so it doesn't cross the axis; {crossing}",
            'Crossing("t", "b", style="four_tracks", pins="one"): b is its own '
            f"image, so it doesn't cross the axis; {crossing}",
        )
        none = "no net crosses the axis here, so leave the crossing out"
        for picture, crossed, problems in (
            (
                "pair",
                ("o1", "o2"),
                [
                    "o1 has terminals on one side of the axis only, so it doesn't "
                    "cross it",
                    "o2 has terminals on one side of the axis only, so it doesn't "
                    "cross it",
                ],
            ),
            (
                "mirror_load",
                ("x", "out"),
                [
                    "x has no image, so it doesn't cross the axis",
                    "out has no image, so it doesn't cross the axis",
                ],
            ),
            (
                "inverter",
                ("a", "y"),
                [
                    "a doesn't cross the axis, as the rows have none",
                    "y doesn't cross the axis, as the rows have none",
                ],
            ),
        ):
            with self.subTest(picture):
                c = Crossing(*crossed, style="four_tracks", pins="one", source=None)
                plan = dataclasses.replace(_generated(picture), crossings=(c,))
                self.assertInvalid(
                    plan,
                    _devices(picture),
                    _ports(picture),
                    *(f"{c!r}: {problem}; {none}" for problem in problems),
                )

    def test_a_net_whose_image_is_on_one_side_doesnt_cross_it(self) -> None:
        """M3, centred but not mirrored, has a at both ends, but a's image,
        b, is on the right only: a track of a's own joins a's sides (see
        routing_test), and the two don't cross."""
        devices = testing.nmos(
            PDK,
            ("M1", "a", "i1", "t", 1),
            ("M2", "b", "i2", "t", 1),
            ("M3", "vss", "r", "a", 2),
        )
        plan = generating.generate(TECH, "M3\nM1 | M2\ntap vss", devices, [])
        c = Crossing("a", "b", style="four_tracks", pins="one", source=None)
        self.assertInvalid(
            dataclasses.replace(plan, crossings=(c,)),
            devices,
            [],
            f"{c!r}: a's image, b, has terminals on one side of the axis only, so "
            "the two don't cross: a track of its own (a(X)) joins a's sides; no "
            "net crosses the axis here, so leave the crossing out",
            f"{c!r}: b has terminals on one side of the axis only, so it doesn't "
            "cross it; no net crosses the axis here, so leave the crossing out",
        )

    def test_a_crossing_is_named_once(self) -> None:
        again = Crossing("i2", "i1", style="four_tracks", pins="one", source=None)
        plan = dataclasses.replace(self.plan, crossings=(*self.plan.crossings, again))
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            f"{again!r}: i2 is in crossings[0] too; a net crosses its image once",
            f"{again!r}: i1 is in crossings[0] too; a net crosses its image once",
        )

    def test_a_crossings_choices_are_the_plans(self) -> None:
        """Choices outside `Style` and `Pins`, which only code that ty
        doesn't check can make."""
        c = Crossing(
            "i1",
            "i2",
            style=cast(Style, "sideways"),
            pins=cast(Pins, "three"),
            source="quad_layout.py:40",
        )
        plan = dataclasses.replace(self.plan, crossings=(c, self.plan.crossings[1]))
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            f'quad_layout.py:40: {c!r}: style is "sideways"; a crossing\'s style '
            'is "four_tracks" or "two_tracks"',
            f'quad_layout.py:40: {c!r}: pins is "three"; a crossing\'s pins are '
            '"one" or "both"',
        )

    def test_a_crossing_is_in_one_of_the_plans_channels(self) -> None:
        """Past the channel below the bottom row, and below 0, which only
        code that ty doesn't check can give: the plan's other problems are
        found too."""
        last = len(self.plan.rows)
        for channel in (last + 1, -1):
            with self.subTest(channel):
                c = dataclasses.replace(
                    self.plan.crossings[0], channel=channel, source="quad_layout.py:40"
                )
                plan = dataclasses.replace(
                    self.plan, crossings=(c, self.plan.crossings[1])
                )
                self.assertInvalid(
                    plan,
                    self.devices,
                    self.ports,
                    f"quad_layout.py:40: {c!r}: channel is {channel}; the plan has "
                    f"channels 0, above the top row, to {last}, below the bottom "
                    "row",
                )

    def test_crossings_are_listed_from_the_lowest_up(self) -> None:
        """The outputs in channel 3, below the inputs in channel 0, listed
        after them."""
        outputs = dataclasses.replace(self.plan.crossings[1], channel=3)
        plan = dataclasses.replace(
            self.plan, crossings=(self.plan.crossings[0], outputs)
        )
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            f"{outputs!r}: it crosses in channels[3], lower than crossings[0], "
            "i1/i2, in channels[0], which is listed before it; list the crossings "
            "from the lowest up: those of lower channels, which have higher "
            "numbers, first",
        )
        self.assertValid(
            self.plan.crossings_from_bottom("o1", "i1").crossing("o1", channel=3),
            self.devices,
            self.ports,
        )

    def test_crossings_in_any_channel_are_valid(self) -> None:
        """The inputs in each channel, above or below every row or between
        two, as an edit of the generator's plan puts them, without
        changing its tracks: four tracks more there, above the channel's
        others, and four fewer above the rows, which the inputs' columns
        no longer reach; the outputs still cross there."""
        top = self.assertValid(self.plan, self.devices, self.ports)
        for k in range(len(self.plan.rows) + 1):
            with self.subTest(channel=k):
                plan = self.plan.crossing("i2", channel=k)
                self.assertEqual(plan.channels, self.plan.channels)
                drawn = self.assertValid(plan, self.devices, self.ports)
                counts = [len(c) for c in drawn.channels]
                expected = [len(c) for c in top.channels]
                expected[0] -= 4
                expected[k] += 4
                self.assertEqual(counts, expected)

    def test_every_pair_that_crosses_is_named(self) -> None:
        plan = dataclasses.replace(self.plan, crossings=(), source="quad_layout.py:24")
        self.assertInvalid(
            plan,
            self.devices,
            self.ports,
            "quad_layout.py:24: RowsPlan(...): i1 and i2 have terminals on both "
            "sides of the axis, so they cross it, but no crossing names them; add "
            'Crossing("i1", "i2", style="four_tracks", pins="one")',
            "quad_layout.py:24: RowsPlan(...): o1 and o2 have terminals on both "
            "sides of the axis, so they cross it, but no crossing names them; add "
            'Crossing("o1", "o2", style="four_tracks", pins="one")',
        )

    def test_crossings_in_another_order_or_rising_otherwise_are_valid(self) -> None:
        """The outputs below the inputs, and i2 rising: the pins move with
        it, to i2's left column and i1's right one."""
        plan = self.plan.crossings_from_bottom("o1", "i1").crossing("i1", rising="i2")
        drawn = self.assertValid(plan, self.devices, self.ports)
        self.assertIn(Seg("i2", "L"), drawn.full)
        self.assertIn(Seg("i1", "R"), drawn.full)
        self.assertNotIn(Seg("i1", "L"), drawn.full)

    def test_pins_on_both_sides_are_valid(self) -> None:
        """Both columns of each output are pins, and only the inputs'
        rising net's left and falling net's right."""
        drawn = self.assertValid(
            self.plan.crossing("o1", pins="both"), self.devices, self.ports
        )
        pinned = {Seg(n, p) for n in ("o1", "o2") for p in "LR"}
        pinned |= {Seg("i1", "L"), Seg("i2", "R")}
        self.assertEqual({s for s in drawn.full if s.part}, pinned)
        self.assertEqual(
            sorted((p.net, p.rect.cx) for p in drawn.pins if p.net in ("o1", "o2")),
            sorted(
                (s.net, x)
                for s in pinned
                if s.net in ("o1", "o2")
                for x in drawn.columns[s]
            ),
        )


class PinsTest(_ValidationTest):
    """Each port of the rows is in one `Port`, whose reach is the plan's
    choice and keeps the edge where the schematic says that a parent joins
    the port."""

    def setUp(self) -> None:
        self.inverter = testing.inverter(PDK)

    def test_every_port_is_in_one_port(self) -> None:
        """vss left out, y named twice and q, no port of the rows, named."""
        ports = (
            *INVERTER.ports[:3],
            Port("y", reach="full", source="inverter_layout.py:29"),
            Port("q", reach="full", source="inverter_layout.py:30"),
        )
        self.assertInvalid(
            dataclasses.replace(INVERTER, ports=ports),
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:29: Port("y", reach="full"): y is in ports[1] too; '
            "state how far each port's pins reach once",
            'inverter_layout.py:30: Port("q", reach="full"): q is no port of the '
            "rows; the rows' ports are a, y, vdd and vss",
            "inverter_layout.py:18: RowsPlan(...): port vss is in no Port, which "
            'says how far its pins reach; add Port("vss", reach="full")',
        )

    def test_a_reach_is_the_plans(self) -> None:
        """A reach outside `Reach`, which only code that ty doesn't check
        can give."""
        port = Port("a", reach=cast(Reach, "left"), source="inverter_layout.py:26")
        self.assertInvalid(
            dataclasses.replace(INVERTER, ports=(port, *INVERTER.ports[1:])),
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:26: Port("a", reach="left"): reach is "left"; a '
            'port\'s pins reach "full", "top" or "bottom"',
        )

    def test_a_reach_keeps_the_edge_where_a_parent_joins_the_port(self) -> None:
        """y's pin reaching the top only, and a's the bottom only, where
        the schematic declares no edge for y and puts a at the top."""
        ports = (
            Port("a", reach="bottom", source="inverter_layout.py:26"),
            Port("y", reach="top", source="inverter_layout.py:27"),
            *INVERTER.ports[2:],
        )
        self.assertInvalid(
            dataclasses.replace(INVERTER, ports=ports),
            self.inverter,
            INVERTER_PORTS,
            'inverter_layout.py:26: Port("a", reach="bottom"): a\'s pins reach only '
            "the cell's bottom edge, but the schematic says that a parent joins a "
            'at the top edge; give it reach="top" or reach="full"',
            'inverter_layout.py:27: Port("y", reach="top"): y\'s pins reach only the '
            "cell's top "
            "edge, but the schematic declares no edge for y, so a parent may join "
            'it anywhere along the cell\'s height; give it reach="full", or '
            'declare edge="top" on the port in the schematic, if a parent joins it '
            "there",
            edges={"a": "top"},
        )

    def test_reaches_that_keep_the_edges_are_valid(self) -> None:
        """Each pin reaching the edge where a parent joins its port, or
        over the cell's height, whatever the edge."""
        edges: dict[str, Edge] = {"a": "bottom", "y": "top", "vdd": "top"}
        plan = INVERTER.port("a", reach="bottom").port("y", reach="top")
        drawn = self.assertValid(plan, self.inverter, INVERTER_PORTS, edges=edges)
        self.assertEqual(
            drawn.reach,
            {
                Seg("a"): "bottom",
                Seg("y"): "top",
                Seg("vdd"): "full",
                Seg("vss"): "full",
            },
        )
        self.assertEqual(drawn.full, {Seg("vdd"), Seg("vss")})
        box = drawn.bbox
        for pin in drawn.pins:
            with self.subTest(pin.net):
                reach = drawn.reach[Seg(pin.net)]
                self.assertEqual(pin.rect.y0 == box.y0, reach != "top")
                self.assertEqual(pin.rect.y1 == box.y1, reach != "bottom")

    def _load(self, reaches: Mapping[str, Reach]) -> tuple[RowsPlan, list[str]]:
        """The five-transistor OTA's plan, with x, out's twin, a port too,
        and each port's pins reaching as `reaches` says, or over the
        cell's height, each `Port` on a line of a block's file from 30 on;
        and its ports."""
        text, devices, ports = testing.pictures(PDK)["mirror_load"]
        ports = [*ports, "x"]
        plan = generating.generate(TECH, text, devices, ports)
        listed = tuple(
            Port(net, reach=reaches.get(net, "full"), source=f"ota_layout.py:{30 + k}")
            for k, net in enumerate(ports)
        )
        return dataclasses.replace(plan, ports=listed), ports

    def test_mirror_images_and_twins_that_are_ports_reach_alike(self) -> None:
        """inp's pins reach the bottom but its mirror image's, inn's, the
        cell's height; out's the top but its twin's, x's, the cell's
        height. Their edges allow either."""
        plan, ports = self._load({"inp": "bottom", "out": "top"})
        self.assertInvalid(
            plan,
            _devices("mirror_load"),
            ports,
            'ota_layout.py:31: Port("inn", reach="full"): inn\'s mirror image, '
            'inp, is a port whose pins reach "bottom", and mirror images\' '
            'columns are mirror images; give it reach="bottom" too',
            'ota_layout.py:36: Port("x", reach="full"): x\'s twin, out, is a port '
            'whose pins reach "top", and twins\' columns are mirror images; give '
            'it reach="top" too',
            edges={"inp": "bottom", "inn": "bottom", "out": "top", "x": "top"},
        )

    def test_mirror_images_and_twins_that_reach_alike_are_valid(self) -> None:
        """Their pins are mirror images."""
        reaches: dict[str, Reach] = {
            "inp": "bottom",
            "inn": "bottom",
            "out": "top",
            "x": "top",
        }
        plan, ports = self._load(reaches)
        edges: dict[str, Edge] = {
            "inp": "bottom",
            "inn": "bottom",
            "out": "top",
            "x": "top",
        }
        drawn = self.assertValid(plan, _devices("mirror_load"), ports, edges=edges)
        self.assertEqual(
            {s: r for s, r in drawn.reach.items() if r != "full"},
            {Seg(net): reach for net, reach in reaches.items()},
        )
        pins = {pin.net: pin.rect for pin in drawn.pins}
        for a, b in (("inp", "inn"), ("out", "x")):
            with self.subTest(a=a, b=b):
                r = pins[a]
                self.assertEqual(pins[b], dataclasses.replace(r, x0=-r.x1, x1=-r.x0))


class ColumnsTest(_ValidationTest):
    """Each column a segment of the rows, a split net's by its side; each
    segment that needs one placed once, by itself or by its mirror image
    or twin; none for a segment that needs none."""

    def test_a_column_is_a_segment_of_the_rows(self) -> None:
        """q isn't a net of the pair's, t isn't split, and bias is listed
        twice; i1, in the quad, is split, and o1, which crosses its image,
        has no track of its own that joins its sides."""
        pair = dataclasses.replace(
            _generated("pair"), columns=segs("i1 o1 bias vss q t(L) bias")
        )
        self.assertInvalid(
            pair,
            _devices("pair"),
            _ports("pair"),
            "columns[4] q: q is no net of the rows; leave it out",
            "columns[5] t(L): t isn't split at the axis, so it has no sides; name t",
            "columns[6] bias: bias is listed at columns[2] too; list it once",
        )
        quad = _generated("quad").with_columns(
            "i1 i1(L) i1(R) o1(L) o1(R) o1(X) b bias vdd vss t"
        )
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            "columns[0] i1: i1 is split at the axis (it has terminals on both "
            "sides); name i1(L) and i1(R)",
            "columns[5] o1(X): o1 crosses its image on the crossing's own tracks, "
            "so it has no o1(X); o1's columns are o1(L) and o1(R)",
        )

    def test_the_track_that_joins_a_nets_sides_has_no_column(self) -> None:
        """a's image, b, is on one side, so a track of a's own, a(X), joins
        a's sides above the rows (see routing_test)."""
        devices = testing.nmos(
            PDK,
            ("M1", "a", "i1", "t", 1),
            ("M2", "b", "i2", "t", 1),
            ("M3", "vss", "r", "a", 2),
        )
        plan = generating.generate(TECH, "M3\nM1 | M2\ntap vss", devices, [])
        self.assertIn(
            Seg("a", "X"), [s for c in plan.channels for b in c.bands for s in b]
        )
        plan = dataclasses.replace(plan, columns=(*plan.columns, Seg("a", "X")))
        self.assertInvalid(
            plan,
            devices,
            [],
            f"columns[{len(plan.columns) - 1}] a(X): a(X) is the track that joins "
            "a's sides, which has no column of its own; a's columns are a(L) and "
            "a(R)",
        )

    def test_a_segment_in_one_place_needs_no_column(self) -> None:
        """t, the pair's sources, is in one channel, and isn't a port."""
        pair = _generated("pair")
        plan = dataclasses.replace(pair, columns=(*pair.columns, Seg("t")))
        self.assertInvalid(
            plan,
            _devices("pair"),
            _ports("pair"),
            'columns[4] t: t is in one place (the channel below "M1 | M2") and '
            "isn't a port, so it has no column; leave it out",
        )

    def test_twins_in_one_place_each_need_no_column(self) -> None:
        """y and z, paired as twins, are each the drain of one transistor,
        and neither is a port: neither needs a column, though a twin of one
        that needs one would."""
        devices = testing.three_lost(PDK)
        picture = testing.Picture(TECH, testing.THREE_LOST, devices, [])
        plan = picture.plan(picture.ways[0], twins={"y": "z", "z": "y"})
        self.assertValid(plan, devices, [])
        plan = dataclasses.replace(plan, columns=(*plan.columns, Seg("y")))
        row = plan.rows[0]
        assert isinstance(row, Transistors)
        where = "above" if row.sd == "up" else "below"
        self.assertInvalid(
            plan,
            devices,
            [],
            f"columns[{len(plan.columns) - 1}] y: y is in one place (the channel "
            f'{where} "M1 M2 | M3 M4") and isn\'t a port, nor is its twin z in '
            "more than one place or a port, so neither has a column; leave it out",
        )

    def test_a_segment_is_placed_once(self) -> None:
        """Listed, a segment places its mirror image or twin too, so listing
        both is a slip."""
        quad = _generated("quad").with_columns(
            "i1(L) i1(R) i2(R) o1(L) o1(R) b bias vdd vss t"
        )
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            "columns[2] i2(R): i2(R) is placed with its image, i1(L), at "
            "columns[0]; list one of them",
        )
        load = _generated("mirror_load").with_columns("inn out x bias vdd vss t")
        self.assertInvalid(
            load,
            _devices("mirror_load"),
            _ports("mirror_load"),
            "columns[2] x: x is placed with its twin, out, at columns[1]; list one "
            "of them",
        )

    def test_a_segment_that_needs_a_column_has_one(self) -> None:
        """The quad's outputs' sides, which are in three channels each, and
        their images; the OTA's output and its twin; and the inverter's
        input, a port, whose column is its pin."""
        quad = _generated("quad").with_columns("i1(L) i1(R) b bias vdd vss t")
        source = quad.source
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            f'{source}: RowsPlan(...): o1(L) is in the channels above tap("vdd"), '
            'below "M3 | M4" and below "M1 M2 | M1 M2" but has no column, nor has '
            "its image o2(R); add one of them to the columns",
            f'{source}: RowsPlan(...): o1(R) is in the channels above tap("vdd"), '
            'below "M3 | M4" and below "M1 M2 | M1 M2" but has no column, nor has '
            "its image o2(L); add one of them to the columns",
        )
        load = _generated("mirror_load").with_columns("inn bias vdd vss t")
        self.assertInvalid(
            load,
            _devices("mirror_load"),
            _ports("mirror_load"),
            f'{load.source}: RowsPlan(...): out is in the channels below tap("vdd") '
            'and below "M3 | M4" but has no column, nor has its twin x; add one of '
            "them to the columns",
        )
        inverter = dataclasses.replace(INVERTER, columns=segs("vdd vss y"))
        self.assertInvalid(
            inverter,
            testing.inverter(PDK),
            INVERTER_PORTS,
            "inverter_layout.py:18: RowsPlan(...): a is a port, whose column is "
            "its pin, but has no column; add a to the columns",
        )

    def test_columns_in_another_order_or_by_the_other_of_a_pair_are_valid(
        self,
    ) -> None:
        """The quad's columns placed the other way round, its inputs' by
        their images: each segment is placed once, and the inputs' columns
        are still mirror images."""
        plan = _generated("quad").with_columns(
            "t vss vdd bias b o1(R) o1(L) i2(L) i2(R)"
        )
        drawn = self.assertValid(plan, _devices("quad"), _ports("quad"))
        self.assertEqual(
            drawn.column("i1", "L"), tuple(-x for x in drawn.column("i2", "R"))
        )


class ChannelsTest(_ValidationTest):
    """Each channel lists exactly the segments that have tracks in it, in
    bands that keep together mirror images and twins whose tracks don't
    overlap, in an order that keeps the straps apart."""

    def setUp(self) -> None:
        self.load = _generated("mirror_load")
        self.load_devices = _devices("mirror_load")
        self.load_ports = _ports("mirror_load")

    def test_a_channel_lists_the_segments_with_tracks_in_it(self) -> None:
        plan = self.load.with_tracks(3, "bias inn")
        self.assertInvalid(
            plan,
            self.load_devices,
            self.load_ports,
            f'{plan.channels[3].source}: channels[3] (below "M1 | M2"): inp has '
            "straps here but isn't listed; this channel's tracks are bias, inn, "
            "inp",
        )

    def test_a_channel_lists_each_once_in_bands_that_arent_empty(self) -> None:
        """q has no track here, nor has t, which has tracks in other
        channels; a band is empty; and inp is listed twice."""
        channel = Channel(
            (segs("bias inp inn q t"), (), segs("inp")), source="ota_layout.py:50"
        )
        plan = dataclasses.replace(
            self.load,
            channels=(*self.load.channels[:3], channel, *self.load.channels[4:]),
        )
        tracks = "this channel's tracks are bias, inn, inp"
        self.assertInvalid(
            plan,
            self.load_devices,
            self.load_ports,
            f'ota_layout.py:50: channels[3] (below "M1 | M2"): q has no track '
            f"here; {tracks}",
            f'ota_layout.py:50: channels[3] (below "M1 | M2"): t has no track '
            f"here; {tracks}",
            'ota_layout.py:50: channels[3] (below "M1 | M2"): bands[1] is empty; '
            "a band has a track or more",
            'ota_layout.py:50: channels[3] (below "M1 | M2"): inp is listed twice; '
            "list it once",
        )

    def test_a_channel_lists_a_twins_track_from_its_column(self) -> None:
        """The OTA's output drives a second stage below it: x has no
        terminal in the channel of that gate, but a track all the same, from
        its column, the mirror image of out's (see routing_test)."""
        devices = self.load_devices | testing.nmos(PDK, ("M6", "y", "out", "vss", 1))
        ports = ["inp", "inn", "y", "bias", "vdd", "vss"]
        plan = generating.generate(
            TECH, testing.MIRROR_LOAD + "M6\ntap vss", devices, ports
        )
        self.assertEqual(plan.channels[6], tracks("x out"))
        plan = plan.with_tracks(6, "out")
        self.assertInvalid(
            plan,
            devices,
            ports,
            f'{plan.channels[6].source}: channels[6] (below "M6"): x has a track '
            "here from its column, as its twin out has one, but isn't listed; "
            "this channel's tracks are out, x",
        )

    def test_a_twin_may_be_listed_where_it_gets_no_track(self) -> None:
        """Whether a twin gets a track where only its twin has terminals
        depends on the sizes; here, above the rows, p gets none, as vss's
        track passes over p's column. Listed or not, the plan draws the
        same."""
        tech = testing.tech("gf180mcuD")
        devices = testing.nmos(
            tech.pdk,
            ("M0", "vss", "p", "u", 2),
            ("M1", "vss", "vss", "w", 2),
            ("M2", "q", "r", "r", 2),
        )
        ports = ["r", "vss"]
        plan = generating.generate(tech, "M0 | M1\nM2\ntap vss", devices, ports)
        self.assertEqual(plan.twins, (Twins("p", "vss"),))
        bands = plan.channels[0].bands
        self.assertNotIn(Seg("p"), [s for band in bands for s in band])
        drawn = self.assertValid(plan, devices, ports, tech)
        listed = plan.with_tracks(0, Channel((*bands, (Seg("p"),))))
        again = self.assertValid(listed, devices, ports, tech)
        self.assertEqual(again.shapes, drawn.shapes)

    def test_images_and_twins_whose_tracks_dont_overlap_are_in_one_band(
        self,
    ) -> None:
        """out and x are twins, and the quad's inputs' sides mirror images,
        whose tracks would share an index."""
        plan = self.load.with_tracks(1, "x / out")
        self.assertInvalid(
            plan,
            self.load_devices,
            self.load_ports,
            f'{plan.channels[1].source}: channels[1] (below tap("vdd")): out and x '
            "are twins whose tracks don't overlap here, so they must share an "
            "index, but out is in bands[1] and x in bands[0]; list them in one band",
        )
        quad = _generated("quad").with_tracks(4, "bias i2(L) i1(L) / i2(R) i1(R)")
        where = f'{quad.channels[4].source}: channels[4] (below "M2 M1 | M2 M1")'
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            f"{where}: i1(L) and i2(R) are mirror images whose tracks don't overlap "
            "here, so they must share an index, but i1(L) is in bands[0] and i2(R) "
            "in bands[1]; list them in one band",
            f"{where}: i1(R) and i2(L) are mirror images whose tracks don't overlap "
            "here, so they must share an index, but i1(R) is in bands[1] and i2(L) "
            "in bands[0]; list them in one band",
        )

    def test_a_track_whose_straps_from_below_meet_anothers_is_listed_first(
        self,
    ) -> None:
        """In the quad's channel below the load, listed the other way round,
        o1(R)'s strap from below meets o2(R)'s from above, and t's vdd's."""
        quad = _generated("quad").with_tracks(2, "o2(R) o1(L) o1(R) o2(L) vdd t")
        where = f'{quad.channels[2].source}: channels[2] (below "M3 | M4")'
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            f'{where}: o1(R)\'s strap from "M1 M2 | M1 M2" below, at x = 0.58 um, '
            "meets o2(R)'s from \"M3 | M4\" above, at x = 0.43 um, so o1(R)'s track "
            "must be below o2(R)'s; list o1(R) before o2(R)",
            f'{where}: t\'s strap from "M1 M2 | M1 M2" below, at x = 0 um, meets '
            "vdd's from \"M3 | M4\" above, at x = 0 um, so t's track must be below "
            "vdd's; list t before vdd",
        )

    def test_a_pair_on_one_index_counts_where_the_first_is_listed(self) -> None:
        """o1(L) shares an index with its image, o2(R), listed before it, and
        so does i2(L) with i1(R): the order is theirs."""
        quad = _generated("quad").with_tracks(
            3, "i1(R) i2(L) i2(R) i1(L) o2(R) o1(L) o1(R) o2(L) t"
        )
        where = f'{quad.channels[3].source}: channels[3] (below "M1 M2 | M1 M2")'
        self.assertInvalid(
            quad,
            _devices("quad"),
            _ports("quad"),
            f'{where}: o1(L)\'s strap from "M2 M1 | M2 M1" below, at x = -0.58 um, '
            'meets i2(L)\'s from "M1 M2 | M1 M2" above, at x = -0.58 um, so '
            "o1(L)'s track must be below i2(L)'s; list o1(L) before i2(L) (o1(L) "
            "counts where o2(R) is listed, as they share an index; i2(L) counts "
            "where i1(R) is listed, as they share an index)",
            f'{where}: o1(R)\'s strap from "M2 M1 | M2 M1" below, at x = 1.74 um, '
            'meets i2(R)\'s from "M1 M2 | M1 M2" above, at x = 1.74 um, so '
            "o1(R)'s track must be below i2(R)'s; list o1(R) before i2(R)",
        )

    def test_a_channels_straps_can_be_ordered(self) -> None:
        """`TURNED` turned the way that joins nets in the fewest places, M1
        and M2 down: in the channel between the two rows, d's and f's straps
        cross each other's tracks whichever way they are ordered, which is
        why the generator turns them another way."""
        turned = _generated("turned").with_row(1, sd="down")
        plan = turned.with_tracks(1, "b").with_tracks(2, "a d f")
        self.assertInvalid(
            plan,
            _devices("turned"),
            _ports("turned"),
            f'{plan.channels[2].source}: channels[2] (below "M1 M2"): the straps of '
            "d and f cross each other's tracks whichever way they are ordered; "
            'turn "M1 M2" or "M3 M4" the other way, or reorder the rows',
        )

    def test_tracks_in_another_order_that_keeps_the_straps_apart_are_valid(
        self,
    ) -> None:
        """The OTA's tail and its pair's drains, in two bands rather than
        one: the tail's track is below the others'."""
        plan = self.load.with_tracks(2, "t / x out")
        drawn = self.assertValid(plan, self.load_devices, self.load_ports)
        self.assertLess(drawn.tracks[(2, Seg("t"))], drawn.tracks[(2, Seg("x"))])
        self.assertEqual(drawn.tracks[(2, Seg("x"))], drawn.tracks[(2, Seg("out"))])


class StagesTest(_ValidationTest):
    def test_a_stage_is_checked_only_if_those_before_it_have_no_problems(
        self,
    ) -> None:
        """A port off the rows, and a column that isn't a segment of them:
        only the port's problem, of the rows, is given; without it, the
        column's."""
        plan = dataclasses.replace(INVERTER, columns=segs("a vdd vss y q"))
        self.assertInvalid(
            plan,
            testing.inverter(PDK),
            [*INVERTER_PORTS, "b"],
            "inverter_layout.py:18: RowsPlan(...): port b is not on any transistor "
            "or tap in the rows; a port must be a source, drain or gate of the "
            "rows' transistors, or a tap row's net",
        )
        self.assertInvalid(
            plan,
            testing.inverter(PDK),
            INVERTER_PORTS,
            "columns[4] q: q is no net of the rows; leave it out",
        )


# --- A picture's checks -----------------------------------------------------


def _quad_grouped(columns: Columns = "any") -> RowsPlan:
    """The generator's plan of `testing`'s quad on sky130A, its loads and
    its quad in a group, "core", and the quad's rows in one inside it,
    "pair", whose columns are `columns`, each group with a line of a
    block's file as its source."""
    plan = _generated("quad").group_rows("pair", 2, 3, columns=columns)
    plan = plan.group_rows("core", 1, 3)
    core = plan.group("core")
    pair = core.rows[1]
    assert isinstance(pair, Group)
    pair = dataclasses.replace(pair, source="quad_layout.py:24")
    core = dataclasses.replace(
        core, rows=(core.rows[0], pair), source="quad_layout.py:22"
    )
    return dataclasses.replace(
        plan, rows=(plan.rows[0], core, *plan.rows[2:]), source="quad_layout.py:20"
    )


class GroupsTest(_ValidationTest):
    """Groups: a plan's rows in groups validate and draw as the cell's rows
    do; a group's name, rows and choices; and the problems of a row in a
    group, named by its path."""

    def test_rows_in_groups_that_share_are_valid_and_draw_as_without(self) -> None:
        plan = _quad_grouped()
        drawn = self.assertValid(plan, _devices("quad"), _ports("quad"))
        plain = drawing.draw(TECH, _generated("quad"), _devices("quad"), _ports("quad"))
        self.assertEqual(drawn.shapes, plain.shapes)
        self.assertEqual(drawn.pins, plain.pins)

    def test_a_groups_name_is_letters_digits_and_underscores(self) -> None:
        plan = _quad_grouped()
        bad = dataclasses.replace(plan.group("core"), name="the core")
        self.assertInvalid(
            dataclasses.replace(plan, rows=(plan.rows[0], bad, *plan.rows[2:])),
            _devices("quad"),
            _ports("quad"),
            'quad_layout.py:22: group(name="the core", ...): its name is "the '
            'core"; a group\'s name is letters, digits and "_"',
        )

    def test_a_groups_name_is_its_own(self) -> None:
        plan = _quad_grouped().with_group("pair", extent="shared")
        core = plan.group("core")
        twin = dataclasses.replace(
            core,
            rows=(
                core.rows[0],
                dataclasses.replace(
                    plan.group("pair"), name="core", source="quad_layout.py:24"
                ),
            ),
        )
        self.assertInvalid(
            dataclasses.replace(plan, rows=(plan.rows[0], twin, *plan.rows[2:])),
            _devices("quad"),
            _ports("quad"),
            'quad_layout.py:24: rows[1].rows[1]: group(name="core", ...): rows[1] '
            "is named core too; name each group once",
        )

    def test_a_group_holds_a_row_of_transistors(self) -> None:
        """In it or in a group inside it; tap rows alone, or no rows, are
        no group of transistors."""
        plan = _generated("quad").group_rows("pair", 2, 3)
        taps = Group(
            "taps",
            (Taps("vss", source=None),),
            extent="shared",
            columns="any",
            source="quad_layout.py:30",
        )
        empty = Group(
            "empty", (), extent="shared", columns="any", source="quad_layout.py:31"
        )
        rows = (*plan.rows[:-1], taps, empty)
        self.assertInvalid(
            dataclasses.replace(plan, rows=rows),
            _devices("quad"),
            _ports("quad"),
            'quad_layout.py:30: group(name="taps", ...): it holds no row of '
            "transistors; a group holds one, in it or in a group inside it; put the "
            "rows in the groups around it, or leave it out",
            'quad_layout.py:31: group(name="empty", ...): it holds no row of '
            "transistors; a group holds one, in it or in a group inside it; put the "
            "rows in the groups around it, or leave it out",
        )

    def test_a_groups_choices_are_the_plans_and_its_rows_a_tuple(self) -> None:
        """Choices and rows that only code that ty doesn't check can make."""
        plan = _quad_grouped()
        pair = plan.group("pair")
        odd = dataclasses.replace(
            pair,
            extent=cast(Any, "own"),
            columns=cast(Any, "none"),
        )
        listed = dataclasses.replace(pair, rows=cast(Any, list(pair.rows)))
        for wrong, lines in (
            (
                odd,
                [
                    'quad_layout.py:24: rows[1].rows[1]: group(name="pair", ...): '
                    'extent is "own"; a group\'s extent is "shared"',
                    'quad_layout.py:24: rows[1].rows[1]: group(name="pair", ...): '
                    'columns is "none"; a group\'s columns is "any" or "clear"',
                ],
            ),
            (
                listed,
                [
                    'quad_layout.py:24: rows[1].rows[1]: group(name="pair", ...): '
                    "its rows are a list; a group's rows are a tuple",
                ],
            ),
        ):
            with self.subTest(lines[0]):
                core = plan.group("core")
                core = dataclasses.replace(core, rows=(core.rows[0], wrong))
                self.assertInvalid(
                    dataclasses.replace(
                        plan, rows=(plan.rows[0], core, *plan.rows[2:])
                    ),
                    _devices("quad"),
                    _ports("quad"),
                    *lines,
                )

    def test_a_crossings_place_in_a_group_is_a_partial_plans(self) -> None:
        plan = _quad_grouped()
        place = CrossingPlace(
            "i1", rising=None, style=None, pins=None, source="quad_layout.py:26"
        )
        pair = plan.group("pair")
        pair = dataclasses.replace(pair, rows=(pair.rows[0], place, pair.rows[1]))
        core = plan.group("core")
        core = dataclasses.replace(core, rows=(core.rows[0], pair))
        self.assertInvalid(
            dataclasses.replace(plan, rows=(plan.rows[0], core, *plan.rows[2:])),
            _devices("quad"),
            _ports("quad"),
            'quad_layout.py:26: rows[1].rows[1].rows[1]: crossing("i1"): a crossing\'s '
            "place is a partial plan's, not a row; layout.plan_rows completes a "
            "partial plan, which makes it a Crossing with its channel, and "
            "layout.rows(plan) draws a complete one",
        )

    def test_a_rows_problem_in_a_group_names_its_path_and_cell_row(self) -> None:
        """The rules of the cell's rows hold for the rows in groups, and
        their problems name them by their paths among the plan's rows."""
        plan = _quad_grouped()
        pair = plan.group("pair")
        upper = dataclasses.replace(
            pair.rows[0], sd=cast(Sd, "UP"), source="quad_layout.py:25"
        )
        pair = dataclasses.replace(pair, rows=(upper, pair.rows[1]))
        core = plan.group("core")
        core = dataclasses.replace(core, rows=(core.rows[0], pair))
        self.assertInvalid(
            dataclasses.replace(plan, rows=(plan.rows[0], core, *plan.rows[2:])),
            _devices("quad"),
            _ports("quad"),
            "quad_layout.py:25: rows[1].rows[1].rows[0] (the cell's row 2): "
            'Transistors(("M1", "M2"), ("M1", "M2"), sd="UP"): sd is "UP"; a row\'s '
            'sources and drains are "up" or "down"',
        )

    def test_a_clear_groups_rows_keep_other_nets_columns_beside_them(self) -> None:
        """The quad's rows clear, in the generator's plan made for them as
        any: the library keeps the other nets' columns off their diffusion
        (b's, the loads' gates', on the axis without it), and its own may
        cross it."""
        plan = _quad_grouped(columns="clear")
        drawn = self.assertValid(plan, _devices("quad"), _ports("quad"))
        plain = drawing.draw(TECH, _generated("quad"), _devices("quad"), _ports("quad"))
        self.assertEqual(plain.column("b"), (0,))
        valid = validating.checked(TECH, plan, _devices("quad"), _ports("quad"))
        (keep,) = routing.keep_outs(grouped(plan.rows), valid.rows, valid.built)
        self.assertEqual(keep.group, "pair")
        self.assertEqual(keep.nets, {"i1", "i2", "o1", "o2", "t", "vss"})
        half = dimensions(TECH).column // 2
        for s, xs in drawn.columns.items():
            if s.net not in keep.nets:
                for x in xs:
                    self.assertTrue(
                        x + half <= keep.x0 or keep.x1 <= x - half,
                        f"{s} at x = {x}, half a column {half}; the span from "
                        f"x = {keep.x0} to {keep.x1}",
                    )
        self.assertEqual(
            techniques.uncleared(drawn.shapes, drawn.bbox, plan, _devices("quad")), []
        )

    def test_a_column_that_cant_be_kept_off_a_clear_group_is_named(self) -> None:
        """Where the search for its x reaches no x beside the group's rows:
        here, with the search's reach cut to five pitches, b's column, which
        its pin over the cell's height makes cross the quad, and which would
        be on the axis. The problem names the column that places it and the
        group, with its line."""
        plan = _quad_grouped(columns="clear")
        with unittest.mock.patch.object(routing, "_REACH", 5):
            self.assertInvalid(
                plan,
                _devices("quad"),
                _ports("quad"),
                "columns[4] b: b's column can't be kept off the rows of group pair "
                "(rows[1].rows[1], quad_layout.py:24, from x = -2.445 to 2.445 um), "
                "whose columns are clear: no x beside them is free within 5 column "
                'pitches of where it should be; give group pair columns="any", so '
                "that the column may cross the rows",
            )

    def test_channels_are_the_cells_and_name_their_group(self) -> None:
        """A plan's channels are one more than the cell's rows, and a
        channel between two rows of a group says so."""
        plan = _quad_grouped()
        short = dataclasses.replace(plan, channels=plan.channels[:-1])
        self.assertInvalid(
            short,
            _devices("quad"),
            _ports("quad"),
            "quad_layout.py:20: RowsPlan(...): 6 channels for 6 rows; a plan has "
            "one above each row and one below the last, 7",
        )
        edited = plan.with_tracks(3, tracks())
        problems = validating.validate(TECH, edited, _devices("quad"), _ports("quad"))
        self.assertTrue(problems)
        self.assertTrue(all(p.path == "channels[3]" for p in problems), problems)
        with self.assertRaises(PlanError) as raised:
            drawing.draw(TECH, edited, _devices("quad"), _ports("quad"))
        self.assertIn(
            'channels[3] (below "M1 M2 | M1 M2", in pair): ', str(raised.exception)
        )


def _check_taps(
    tech: Tech, picture: str, devices: Mapping[str, circuit_pb2.Mosfet]
) -> None:
    """Checks the taps of `picture` as the generator does: its rows
    planned and drawn in their own coordinates."""
    rows, _ = testing.planned(picture, devices)
    validating.check_taps(rows, building.upright(tech, rows))


class ReachTest(unittest.TestCase):
    """A picture's tap of each row's bulk net that reaches it, in its well
    or outside wells as the row is."""

    def test_a_tap_doesnt_reach_across_a_well(self) -> None:
        """MN's substrate tap above the PMOS row's well doesn't reach it,
        but one below MN does."""
        for name in testing.PDKS:
            with self.subTest(name):
                tech = testing.tech(name)
                devices = testing.inverter(tech.pdk)
                picture = "tap vss\nMP\ntap vdd\nMN"
                _check_taps(tech, picture + "\ntap vss", devices)
                with self.assertRaisesRegex(
                    RowsError,
                    r'line 4: no `tap\("vss"\)` row reaches these NMOS '
                    "transistors' bulk without crossing a well",
                ):
                    _check_taps(tech, picture, devices)

    def test_a_well_tap_reaches_only_through_its_well(self) -> None:
        """MP2 reaches the well tap above MP1 in their well, and MN the
        substrate tap below MN2; but a substrate tap between MP1 and MP2
        puts them in wells of their own, and MP2's has no tap, whether the
        well tap is above the rows or below them."""
        for name in testing.PDKS:
            tech = testing.tech(name)
            devices = _transistors(
                {"MP1": "vdd", "MP2": "vdd", "MN": "vss", "MN2": "vss"}
            )
            with self.subTest(name):
                _check_taps(tech, "tap vdd\nMP1\nMP2\nMN\nMN2\ntap vss", devices)
            for picture, line in (
                ("tap vdd\nMP1\ntap vss\nMP2\nMN\ntap vss", 4),
                ("tap vss\nMN\nMP2\ntap vss\nMP1\ntap vdd", 3),
            ):
                with self.subTest(name, picture=picture):
                    with self.assertRaisesRegex(
                        RowsError,
                        rf'line {line}: no `tap\("vdd"\)` row reaches these PMOS '
                        "transistors' bulk in their well",
                    ):
                        _check_taps(tech, picture, devices)

    def test_every_transistor_row_needs_a_tap_of_its_bulk(self) -> None:
        devices = testing.inverter(PDK)
        cases = {
            "MN\nMP\ntap vdd": (
                r'line 1: no `tap\("vss"\)` row reaches these NMOS '
                "transistors' bulk without crossing a well"
            ),
            "MP\nMN\ntap vss": (
                r'line 1: no `tap\("vdd"\)` row reaches these PMOS '
                "transistors' bulk in their well"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture):
                with self.assertRaisesRegex(RowsError, message):
                    _check_taps(TECH, picture, devices)


class BulksTest(unittest.TestCase):
    """A picture's bulk nets: one for each row, for each run of rows in a
    well, and for all the rows outside wells, on the substrate."""

    def test_a_rows_transistors_and_their_images_share_a_bulk(self) -> None:
        devices = testing.pair(PDK)
        devices["M2"].b = "x"
        with self.assertRaisesRegex(
            RowsError,
            "line 1: the transistors of a row must share a bulk net, not vss, x",
        ):
            _check_taps(TECH, "M1 | M2\nM0 | M0\ntap vss", devices)

    def test_the_rows_in_a_well_share_a_bulk(self) -> None:
        """Wells apart can be on different nets; in one, the error names the
        highest row whose bulk isn't the top one's."""
        devices = _transistors({"MP1": "vdd", "MP2": "s2", "MP3": "s2", "MN": "vss"})
        _check_taps(TECH, "tap vdd\nMP1\ntap vss\nMP2\ntap s2\nMN\ntap vss", devices)
        with self.assertRaisesRegex(
            RowsError,
            "line 3: the rows in a well must share a bulk net, not s2, vdd; put a "
            "row that isn't in a well between them",
        ):
            _check_taps(TECH, "tap vdd\nMP1\nMP2\nMP3\ntap vss\nMN", devices)

    def test_a_well_at_the_bottom_is_a_well_of_its_own(self) -> None:
        """The well of the bottom rows, a well tap and MP, isn't the
        substrate's, though the top row is in a well too: the two wells
        and the substrate between them may each have a bulk net of their
        own."""
        devices = _transistors({"MP": "vdd", "MN": "vss", "MP2": "s2"})
        _check_taps(TECH, "tap s2\nMP2\nMN\ntap vss\nMP\ntap vdd", devices)

    def test_the_rows_outside_wells_share_a_bulk_across_wells(self) -> None:
        """MN1 and MN2 are both on the substrate, though a well is between
        them."""
        devices = _transistors({"MN1": "vss", "MP": "vdd", "MN2": "s2"})
        with self.assertRaisesRegex(
            RowsError,
            "line 5: the rows outside wells are all on the substrate, so they "
            "must share a bulk net, not s2, vss",
        ):
            _check_taps(TECH, "tap vss\nMN1\nMP\ntap vdd\nMN2\ntap s2", devices)


class PortsTest(unittest.TestCase):
    def test_ports_on_any_transistor_or_tap_are_in_the_rows(self) -> None:
        """The pair's sources, drains and gates, on either side of the
        axis (M2's only on the right), and its tap's net; and a bulk net
        that is on no transistor's other terminals, with its tap row."""
        planned, _ = testing.planned(testing.PAIR, testing.pair(PDK))
        validating.check_ports(planned, ["i1", "i2", "o1", "o2", "t", "bias", "vss"])
        planned, _ = testing.planned("MN\ntap sub", _on_sub(PDK))
        validating.check_ports(planned, ["sub"])

    def test_a_port_on_no_transistor_or_tap_is_an_error(self) -> None:
        """Nor is a net that is only a bulk without its tap row."""
        planned, _ = testing.planned("MN", _on_sub(PDK))
        for port in ("q", "sub"):
            with self.subTest(port):
                with self.assertRaisesRegex(
                    RowsError,
                    f"^port {port} is not on any transistor or tap in the rows$",
                ):
                    validating.check_ports(planned, ["a", port])

    def test_a_missing_tap_is_named_before_a_port_on_its_bulk(self) -> None:
        """A port that is only the bulk of transistors without their tap
        row is in no row either: the error names the tap that is missing.
        (The generator decides which check comes first, so this draws.)"""
        with self.assertRaisesRegex(
            RowsError,
            r'line 1: no `tap\("sub"\)` row reaches these NMOS '
            "transistors' bulk",
        ):
            testing.draw(TECH, "MN", _on_sub(PDK), ["sub"])


class StrapsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.routing = dimensions(TECH)

    def _check(
        self,
        lower: Mapping[str, list[int]],
        upper: Mapping[str, list[int]],
        image: Mapping[str, str] | None = None,
    ) -> None:
        """Checks the straps of a channel of whole nets' tracks, each from
        0 to 5 um, mirror images by `image`."""
        nets = {*lower, *upper}
        spans = {Seg(net): (0, 5000) for net in nets}
        mated = {Seg(a): Seg(b) for a, b in (image or {}).items()}
        listed = units(spans, mated, self.routing)
        below = must_be_below(
            listed,
            {Seg(net): xs for net, xs in lower.items()},
            {Seg(net): xs for net, xs in upper.items()},
            self.routing,
        )
        validating.check_straps(2, listed, below)

    def test_straps_that_can_be_ordered_pass(self) -> None:
        self._check({"a": [0]}, {"b": [0]})

    def test_the_error_names_only_the_tracks_whose_straps_cross(self) -> None:
        """a's and b's straps cross each other's tracks; c's straps from
        above meet a's from below, which only puts c above a. The channel
        is named by its number from the top."""
        with self.assertRaisesRegex(
            RowsError,
            r"^channels\[2\]: the straps of a, b cross each other's tracks whichever "
            "way they are ordered$",
        ):
            self._check({"a": [0], "b": [3000]}, {"b": [0], "a": [3000], "c": [0]})


if __name__ == "__main__":
    unittest.main()
