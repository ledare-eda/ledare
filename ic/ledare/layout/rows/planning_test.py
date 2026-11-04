"""Tests planning a plan's rows (`planning`): rows bottom up, turned as the
plan says, finger groups turned to share diffusion, fingers split between
places, mirrored rows' images, taps' kinds and wells, and the nets of
mirrored rows without an image."""

from __future__ import annotations

import dataclasses
import re
import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos
from ic.ledare.layout.rows import mirroring, planning, testing
from ic.ledare.layout.rows.declarations import RowsError, Taps, Transistors
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist


def _mos_row(row: planning.Row) -> planning.MosRow:
    """`row`, which the test knows is a transistor row."""
    assert isinstance(row, planning.MosRow)
    return row


class FlipsTest(unittest.TestCase):
    def _regions(self, groups: list[mos.Group]) -> list[list[str]]:
        return [g.regions for g in groups]

    def _groups(
        self, *mosfets: circuit_pb2.Mosfet, fingers: int = 1
    ) -> list[mos.Group]:
        return [mos.Group(f"M{i}", m, fingers) for i, m in enumerate(mosfets)]

    def test_neighbours_share_diffusion(self) -> None:
        groups = self._groups(testing.mosfet("x", "y"), testing.mosfet("x", "z"))
        self.assertEqual(
            self._regions(planning._flips(groups, None)), [["y", "x"], ["x", "z"]]
        )
        chain = self._groups(
            testing.mosfet("a", "b"), testing.mosfet("c", "b"), testing.mosfet("c", "e")
        )
        self.assertEqual(
            self._regions(planning._flips(chain, None)),
            [["a", "b"], ["b", "c"], ["c", "e"]],
        )

    def test_groups_stay_unflipped_when_it_makes_no_difference(self) -> None:
        groups = self._groups(testing.mosfet("p", "q"), testing.mosfet("r", "u"))
        self.assertEqual(
            [g.flipped for g in planning._flips(groups, None)], [False, False]
        )

    def test_groups_of_different_widths_dont_share(self) -> None:
        groups = self._groups(
            testing.mosfet("x", "y"), testing.mosfet("x", "z", width=2000)
        )
        self.assertEqual(
            [g.flipped for g in planning._flips(groups, None)], [False, False]
        )

    def test_a_sharing_mark_shares_groups_of_two_widths(self) -> None:
        groups = self._groups(
            testing.mosfet("x", "y"), testing.mosfet("x", "z", width=2000)
        )
        flipped = planning._flips(groups, None, marks=("~",))
        self.assertEqual(self._regions(flipped), [["y", "x"], ["x", "z"]])
        self.assertTrue(mos.shares(flipped[0], flipped[1], "~"))

    def test_a_sharing_mark_pins_the_turnings(self) -> None:
        """A, B of two fingers and C: unmarked, B is left unflipped, its
        ends on b, which A shares; marked between B and C, B turns its ends
        to c, which C shares, and A shares nothing."""
        a, b, c = (
            mos.Group("A", testing.mosfet("a", "b"), 1),
            mos.Group("B", testing.mosfet("b", "c"), 2),
            mos.Group("C", testing.mosfet("c", "d"), 1),
        )
        self.assertEqual(
            self._regions(planning._flips([a, b, c], None)),
            [["a", "b"], ["b", "c", "b"], ["c", "d"]],
        )
        self.assertEqual(
            self._regions(planning._flips([a, b, c], None, marks=("", "~"))),
            [["a", "b"], ["c", "b", "c"], ["c", "d"]],
        )

    def test_a_break_mark_keeps_neighbours_apart(self) -> None:
        groups = self._groups(testing.mosfet("x", "y"), testing.mosfet("x", "z"))
        flipped = planning._flips(groups, None, marks=("/",))
        self.assertEqual([g.flipped for g in flipped], [False, False])
        self.assertFalse(mos.shares(flipped[0], flipped[1], "/"))
        # Turned to face each other on x, they still don't share.
        facing = groups[0].flip()
        self.assertTrue(mos.shares(facing, groups[1]))
        self.assertFalse(mos.shares(facing, groups[1], "/"))

    def test_the_last_group_prefers_the_axis_net_at_its_end(self) -> None:
        (single,) = self._groups(testing.mosfet("s", "d"))
        self.assertEqual(planning._flips([single], "s")[0].regions, ["d", "s"])
        self.assertEqual(planning._flips([single], "d")[0].regions, ["s", "d"])
        (two,) = self._groups(testing.mosfet("s", "d"), fingers=2)
        self.assertEqual(two.regions, ["s", "d", "s"])
        self.assertEqual(planning._flips([two], "d")[0].regions, ["d", "s", "d"])

    def test_two_groups_flip_to_share_diffusion(self) -> None:
        """A series pair drawn with its upper transistor on the left shares
        its middle net m only if both are flipped."""
        pair = self._groups(testing.mosfet("m", "out"), testing.mosfet("vss", "m"))
        self.assertEqual(
            self._regions(planning._flips(pair, None)), [["out", "m"], ["m", "vss"]]
        )

    def test_groups_flip_together_to_share_diffusion_as_often_as_they_can(
        self,
    ) -> None:
        """Unflipped, the row shares diffusion twice; with the three groups
        right of M0 flipped, three times."""
        row = self._groups(
            testing.mosfet("x", "b"),
            testing.mosfet("a", "b"),
            testing.mosfet("b", "a"),
            testing.mosfet("a", "b"),
        )
        self.assertEqual(
            self._regions(planning._flips(row, None)),
            [["x", "b"], ["b", "a"], ["a", "b"], ["b", "a"]],
        )


class PlanTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def _plan(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> list[planning.Row]:
        rows = testing.rows_of(picture)
        device_image, image = mirroring.mirror_map(rows, devices)
        return planning.plan(rows, devices, image, device_image)

    def _four_fingers(self) -> dict[str, circuit_pb2.Mosfet]:
        core = self.pdk.device_class("core")
        netlist = Netlist()
        netlist.add(
            "M1",
            core.nmos(w=2000, l=150, fingers=2, multiplier=2),
            d="d",
            g="g",
            s="vss",
            b="vss",
        )
        return testing.devices(netlist)

    def test_rows_are_bottom_up_and_keep_their_sources(self) -> None:
        planned = self._plan("tap vdd\nMP\nMN\ntap vss", testing.inverter(self.pdk))
        self.assertEqual(
            [
                (row.source, row.net)
                if isinstance(row, planning.TapRow)
                else (row.source, row.groups[0].device)
                for row in planned
            ],
            [("line 4", "vss"), ("line 3", "MN"), ("line 2", "MP"), ("line 1", "vdd")],
        )

    def test_rows_are_turned_as_the_plan_says(self) -> None:
        """Sources and drains up for "up", and down for "down"."""
        devices = testing.inverter(self.pdk)
        rows = (
            Taps("vdd"),
            Transistors(("MP",), sd="up"),
            Transistors(("MN",), sd="down"),
            Taps("vss"),
        )
        _, image = mirroring.mirror_map(rows, devices)
        planned = planning.plan(rows, devices, image, {})
        self.assertEqual(
            [row.up for row in planned if isinstance(row, planning.MosRow)],
            [False, True],
        )

    def test_fingers_are_split_between_places(self) -> None:
        planned = self._plan("M1 M1\ntap vss", self._four_fingers())
        mos_row = planned[1]
        assert isinstance(mos_row, planning.MosRow)
        self.assertEqual([g.fingers for g in mos_row.groups], [2, 2])

    def test_fingers_are_split_across_lines_and_the_axis(self) -> None:
        """M0's places on both sides of the axis and M1's on two lines each
        get their share of its four fingers."""
        devices = {
            "M0": testing.mosfet("vss", "t", fingers=4),
            "M1": testing.mosfet("t", "o", fingers=4),
        }
        planned = self._plan("M1\nM1\nM0 | M0\ntap vss", devices)
        tail = _mos_row(planned[1])
        self.assertEqual([g.fingers for g in tail.groups + tail.images], [2, 2])
        self.assertEqual(
            [g.fingers for row in planned[2:] for g in _mos_row(row).groups], [2, 2]
        )

    def test_a_rows_marks_reach_its_plan(self) -> None:
        devices = {
            "M1": testing.mosfet("a", "y"),
            "M2": testing.mosfet("y", "b", width=2000),
            "M3": testing.mosfet("b", "c"),
        }
        row = _mos_row(self._plan("M1 ~ M2 / M3\ntap vss", devices)[1])
        self.assertEqual(row.marks, ("~", "/"))
        self.assertEqual(
            [g.regions for g in row.groups], [["a", "y"], ["y", "b"], ["b", "c"]]
        )

    def test_a_sharing_mark_that_no_turning_meets(self) -> None:
        """M1 and M2 have no net in common; M3's two fingers end on one
        net either way, which a mark on each side of it can't both share."""
        devices = {
            "M1": testing.mosfet("a", "b"),
            "M2": testing.mosfet("c", "d"),
            "M3": testing.mosfet("b", "c", fingers=2),
        }
        with self.assertRaisesRegex(
            RowsError,
            "^line 1: M1 ~ M2: no way of turning the row's devices puts one net "
            "between M1 and M2, so they can't share diffusion there: M1's ends "
            "are on a and b, M2's on c and d$",
        ):
            self._plan("M1 ~ M2\ntap vss", devices)

    def test_a_sharing_mark_that_the_marks_before_it_rule_out(self) -> None:
        """M3 ~ M2 alone could share c, but M1 ~ M3 puts M3's ends on b, and
        M0 ~ M1 ~ M3 the same: the refusal names the marks that pin it."""
        devices = {
            "M0": testing.mosfet("z", "a"),
            "M1": testing.mosfet("a", "b"),
            "M2": testing.mosfet("c", "d"),
            "M3": testing.mosfet("b", "c", fingers=2),
        }
        for row, chain in (
            ("M1 ~ M3 ~ M2", "M1 ~ M3"),
            ("M0 ~ M1 ~ M3 ~ M2", "M0 ~ M1 ~ M3"),
            ("M0 / M1 ~ M3 ~ M2", "M1 ~ M3"),
        ):
            with (
                self.subTest(row=row),
                self.assertRaisesRegex(
                    RowsError,
                    "^line 1: M3 ~ M2: no way of turning the row's devices puts one "
                    "net between M3 and M2, so they can't share diffusion there: "
                    f"{chain} puts M3's end beside M2 on b, and M2's ends are on c "
                    "and d$",
                ),
            ):
                self._plan(f"{row}\ntap vss", devices)

    def test_a_mirrored_rows_images_that_a_sharing_mark_cant_join(self) -> None:
        """M9's source and drain are the other way round from M8's, its
        image: turned as M7 ~ M8 shares n1, M9 and M10 face each other on t
        and n2, so the right half's mark can't hold."""
        devices = {
            "M7": testing.mosfet("x1", "n1"),
            "M8": testing.mosfet("n1", "t", width=2000),
            "M9": testing.mosfet("t", "n2", width=2000),
            "M10": testing.mosfet("x2", "n2"),
        }
        with self.assertRaisesRegex(
            RowsError,
            "^line 1: M9 ~ M10, the image of M7 ~ M8: turned as M7 and M8 are, "
            "M9's end beside M10 is on t, and M10's beside M9 on n2, so they "
            "can't share diffusion there: M9's source and drain are the other "
            "way round from M8's, or M10's from M7's$",
        ):
            self._plan("M7 ~ M8 | M9 ~ M10\ntap vss", devices)

    def test_marks_that_dont_fit_the_row(self) -> None:
        """A row's marks, which its declaration's parser checks, are
        checked again where planning reads them: one between each two
        neighbours, each a mark."""
        devices = {
            "M1": testing.mosfet("a", "y"),
            "M2": testing.mosfet("y", "b"),
        }
        for marks in (("~", "~"), ("x",)):
            rows = (Transistors(("M1", "M2"), sd=None, marks=marks), Taps("vss"))
            device_image, image = mirroring.mirror_map(rows, devices)
            with (
                self.subTest(marks=marks),
                self.assertRaisesRegex(
                    RowsError,
                    rf"its marks are {re.escape(repr(marks))}; a row has one between "
                    r"each two neighbouring devices of its left half, each one of "
                    r"\('', '~', '/'\), or none$",
                ),
            ):
                planning.plan(rows, devices, image, device_image)

    def test_fingers_must_split_evenly(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            "M1 has 4 fingers, which can't be split evenly between its 3 places in "
            "the rows$",
        ):
            self._plan("M1 M1 M1\ntap vss", self._four_fingers())

    def test_names_must_be_core_mosfets(self) -> None:
        with self.assertRaisesRegex(RowsError, "M9 is not a MOSFET of the schematic"):
            self._plan("M1 M9\ntap vss", self._four_fingers())
        netlist = Netlist()
        thick = self.pdk.device_class("thick_oxide")
        netlist.add("M1", thick.nmos(w=1000, l=500), d="d", g="g", s="s", b="s")
        with self.assertRaisesRegex(
            RowsError, "M1 is a thick_oxide device; rows only draw core devices"
        ):
            self._plan("M1\ntap s", testing.devices(netlist))

    def test_names_right_of_the_axis_must_be_mosfets(self) -> None:
        """Which `mirror_map` would find first, so this plans without it."""
        with self.assertRaisesRegex(RowsError, "M9 is not a MOSFET of the schematic"):
            planning.plan(
                testing.rows_of("M1 | M9\ntap vss"), self._four_fingers(), {}, {}
            )

    def test_a_mirrored_row_holds_its_images_flipped_as_the_left_half(self) -> None:
        """The right half's groups are the left half's images, in the left
        half's order: M4 first, flipped as M3 is to share x1 with M1."""
        devices = {
            "M3": testing.mosfet("x1", "a"),
            "M1": testing.mosfet("x1", "c"),
            "M2": testing.mosfet("x2", "e"),
            "M4": testing.mosfet("x2", "b"),
        }
        row = _mos_row(self._plan("M3 M1 | M2 M4\ntap vss", devices)[1])
        self.assertTrue(row.symmetric)
        self.assertEqual(
            [(g.device, g.fingers, g.flipped) for g in row.groups],
            [("M3", 1, True), ("M1", 1, False)],
        )
        self.assertEqual(
            [(g.device, g.fingers, g.flipped) for g in row.images],
            [("M4", 1, True), ("M2", 1, False)],
        )
        self.assertEqual([g.regions for g in row.images], [["b", "x2"], ["x2", "e"]])

    def test_mirror_images_have_as_many_fingers_per_place(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            "line 1: M1 and M2 are mirror images but have 1 and 2 fingers per place",
        ):
            self._plan("M1 | M2\nM1\ntap vss", testing.pair(self.pdk))

    def test_the_last_group_turns_a_net_that_is_its_own_image_to_the_axis(
        self,
    ) -> None:
        """M1's source t is its own image, so M1 puts it at the axis, where
        it shares diffusion with M2's; a net whose image is another net
        can't share there, so M1 isn't flipped for it, nor is M3, a
        cascoded mirror's diode, for o1, which has no image: o1 would
        mirror to both o2 (the drains) and itself (the gates)."""
        devices = {
            "M1": testing.mosfet("t", "o1", g="i1"),
            "M2": testing.mosfet("t", "o2", g="i2"),
        }
        row = _mos_row(self._plan("M1 | M2\ntap vss", devices)[1])
        self.assertEqual(row.groups[0].regions, ["o1", "t"])
        self.assertEqual(row.images[0].regions, ["o2", "t"])
        devices = {
            "M1": testing.mosfet("t1", "o1", g="i1"),
            "M2": testing.mosfet("t2", "o2", g="i2"),
        }
        row = _mos_row(self._plan("M1 | M2\ntap vss", devices)[1])
        self.assertEqual(row.groups[0].regions, ["t1", "o1"])
        devices = {
            "M3": testing.mosfet("x1", "o1", g="o1", fingers=2),
            "M4": testing.mosfet("x2", "o2", g="o1", fingers=2),
        }
        row = _mos_row(self._plan("M3 | M4\ntap vss", devices)[1])
        self.assertEqual(row.groups[0].regions, ["x1", "o1", "x1"])

    def test_a_row_with_dummies_ends_on_its_bulk_where_it_can(self) -> None:
        """The mirror bank's top row, a finger a place: without dummies the
        last group puts its source, vss, at the axis, and the row ends on
        outd; with them, of the ways that share as often (the axis is
        shared either way, outd being its own image too), the one whose
        outer end is the bulk, which the dummy's terminals are then all on.
        A row that isn't mirrored prefers it at both ends: M5's two
        fingers, flipped, put its drain, vss, at both. And no end is worth
        a share: M6 and M7 share vss between them, rather than end on it
        at both ends of the row."""
        devices = {"M4": testing.mosfet("vss", "outd", g="ibias", fingers=6)}
        rows = (Transistors(("M4", "M4", "M4"), ("M4", "M4", "M4"), sd="up"),)
        device_image, image = mirroring.mirror_map(rows, devices)
        plain = _mos_row(planning.plan(rows, devices, image, device_image)[0])
        self.assertEqual(
            [g.regions for g in plain.groups],
            [["outd", "vss"], ["vss", "outd"], ["outd", "vss"]],
        )
        dummied = (dataclasses.replace(rows[0], dummies=1),)
        row = _mos_row(planning.plan(dummied, devices, image, device_image)[0])
        self.assertEqual(
            [g.regions for g in row.groups],
            [["vss", "outd"], ["outd", "vss"], ["vss", "outd"]],
        )
        self.assertEqual(row.ends(), ["vss", "vss"])
        two = {"M5": testing.mosfet("a", "vss", g="g", fingers=2)}
        for dummies, ends in ((0, ["a", "a"]), (1, ["vss", "vss"])):
            with self.subTest(dummies=dummies):
                single = (Transistors(("M5",), sd="up", dummies=dummies),)
                row = _mos_row(planning.plan(single, two, {}, {})[0])
                self.assertEqual(row.ends(), ends)
        apart = {
            "M6": testing.mosfet("vss", "a", g="g"),
            "M7": testing.mosfet("vss", "b", g="g"),
        }
        both = (Transistors(("M6", "M7"), sd="up", dummies=1),)
        row = _mos_row(planning.plan(both, apart, {}, {})[0])
        self.assertEqual([g.regions for g in row.groups], [["a", "vss"], ["vss", "b"]])

    def test_tap_kinds_come_from_the_bulks(self) -> None:
        planned = self._plan(testing.INVERTER, testing.inverter(self.pdk))
        # Bottom up.
        kinds = [row.kind for row in planned if isinstance(row, planning.TapRow)]
        self.assertEqual(kinds, ["ptap", "ntap"])

    def test_a_tap_is_the_bulk_of_one_polarity(self) -> None:
        devices = testing.inverter(self.pdk)
        with self.assertRaisesRegex(
            RowsError,
            r'line 4: tap\("y"\) must be the bulk of NMOS or of PMOS transistors',
        ):
            self._plan("tap vdd\nMP\nMN\ntap y", devices)
        devices["MP"].b = "vss"
        with self.assertRaisesRegex(
            RowsError, r'line 1: tap\("vss"\) must be the bulk of'
        ):
            self._plan("tap vss\nMP\nMN", devices)

    def test_a_well_tap_needs_a_pmos_row_in_its_well(self) -> None:
        """A well tap's well holds the rows next to it that are in wells:
        its PMOS row can be below or above it, beyond another well tap, as
        the top row or the bottom one, but not beyond a row outside
        wells."""
        devices = testing.inverter(self.pdk)
        for picture in (
            "MP\ntap vdd\ntap vdd\nMN\ntap vss",
            "tap vdd\ntap vdd\nMP\nMN\ntap vss",
            "tap vss\nMN\ntap vdd\nMP",
        ):
            with self.subTest(picture):
                self._plan(picture, devices)
        for picture, line in (
            ("tap vdd\nMN\nMP\ntap vss", 1),
            ("tap vdd\ntap vss\nMP\nMN\ntap vss", 1),
            ("MP\ntap vdd\nMN\ntap vss\ntap vdd", 5),
        ):
            with self.subTest(picture):
                with self.assertRaisesRegex(
                    RowsError,
                    rf'line {line}: tap\("vdd"\) is a '
                    "well's tap, but no PMOS row is in its well: put it next to one",
                ):
                    self._plan(picture, devices)

    def test_wells_hold_pmos_rows_and_their_taps(self) -> None:
        self.assertEqual(
            [k for k in ("nmos", "pmos", "ptap", "ntap") if planning.in_well(k)],
            ["pmos", "ntap"],
        )


if __name__ == "__main__":
    unittest.main()
