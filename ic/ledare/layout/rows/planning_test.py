"""Tests the plan of the rows (`planning`): rows bottom up, finger groups
turned to share diffusion, fingers split between places, mirrored rows'
images, taps' kinds and wells, the nets of mirrored rows without an image
and the twins among them, and the ways to turn the rows."""

from __future__ import annotations

import unittest

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import mos, rows
from ic.ledare.layout.rows import RowsError, mirroring, planning, testing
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
        lines = rows.parse(picture)
        device_image, image = mirroring.mirror_map(lines, devices)
        return planning.plan(lines, devices, image, device_image)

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

    def test_rows_are_bottom_up_and_keep_their_lines(self) -> None:
        planned = self._plan("tap vdd\nMP\nMN\ntap vss", testing.inverter(self.pdk))
        self.assertEqual(
            [
                (row.line.number, row.net)
                if isinstance(row, planning.TapRow)
                else (row.line.number, row.groups[0].device)
                for row in planned
            ],
            [(4, "vss"), (3, "MN"), (2, "MP"), (1, "vdd")],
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

    def test_fingers_must_split_evenly(self) -> None:
        with self.assertRaisesRegex(
            RowsError,
            "M1 has 4 fingers, which can't be split evenly between its 3 places",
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
            planning.plan(rows.parse("M1 | M9\ntap vss"), self._four_fingers(), {}, {})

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

    def test_tap_kinds_come_from_the_bulks(self) -> None:
        planned = self._plan(testing.INVERTER, testing.inverter(self.pdk))
        # Bottom up.
        kinds = [row.kind for row in planned if isinstance(row, planning.TapRow)]
        self.assertEqual(kinds, ["ptap", "ntap"])

    def test_a_tap_is_the_bulk_of_one_polarity(self) -> None:
        devices = testing.inverter(self.pdk)
        with self.assertRaisesRegex(
            RowsError, "line 4: tap y must be the bulk of NMOS or of PMOS transistors"
        ):
            self._plan("tap vdd\nMP\nMN\ntap y", devices)
        devices["MP"].b = "vss"
        with self.assertRaisesRegex(RowsError, "line 1: tap vss must be the bulk of"):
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
                    f"line {line}: tap vdd is a well's tap, but no PMOS row is in "
                    "its well: put it next to one",
                ):
                    self._plan(picture, devices)

    def test_wells_hold_pmos_rows_and_their_taps(self) -> None:
        self.assertEqual(
            [k for k in ("nmos", "pmos", "ptap", "ntap") if planning.in_well(k)],
            ["pmos", "ntap"],
        )

    def test_sides_are_the_nets_of_both_halves(self) -> None:
        """The pair's row has o2 and i2 only right of the axis."""
        planned = self._plan(testing.PAIR, testing.pair(self.pdk))
        self.assertEqual(
            planning.sides(_mos_row(planned[2])), ({"t", "o1", "o2"}, {"i1", "i2"})
        )

    def test_lost_nets_are_those_of_mirrored_rows_without_an_image(self) -> None:
        """The mirror's diode M1 and output M2 are mirror images, so iin
        would mirror to both iin and iout: neither has an image. M3's nets
        have none either, but its row isn't mirrored."""
        devices = {
            "M1": testing.mosfet("vss", "iin", g="iin"),
            "M2": testing.mosfet("vss", "iout", g="iin"),
            "M3": testing.mosfet("vss", "z", g="w"),
        }
        planned, image = testing.planned("M3\nM1 | M2\ntap vss", devices)
        self.assertEqual(planning.lost_nets(planned, image), {"iin", "iout"})

    def _twins(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> tuple[set[str], dict[str, str]]:
        """The lost nets of `picture`, and their twins."""
        planned, image = testing.planned(picture, devices)
        lost = planning.lost_nets(planned, image)
        return lost, planning.twin_nets(planned, lost)

    def test_lost_nets_that_mirror_only_to_each_other_are_twins(self) -> None:
        """A mirrored load's drains map x and out to each other, and its
        gates x to itself, so they are twins; M7's and M8's nets map a to b
        and c to d, and M9's b and d to themselves."""
        lost, twins = self._twins(testing.MIRROR_LOAD, testing.mirror_load(self.pdk))
        self.assertEqual(lost, {"x", "out"})
        self.assertEqual(twins, {"x": "out", "out": "x"})
        devices = testing.nmos(
            self.pdk,
            ("M7", "f", "a", "c", 1),
            ("M8", "e", "b", "d", 1),
            ("M9", "vss", "b", "d", 2),
        )
        lost, twins = self._twins("M7 M9 | M9 M8\ntap vss", devices)
        self.assertEqual(lost, {"a", "b", "c", "d"})
        self.assertEqual(twins, {"a": "b", "b": "a", "c": "d", "d": "c"})

    def test_lost_nets_that_mirror_to_more_than_one_have_no_twin(self) -> None:
        """x would mirror to both y and z, so none of the three has a twin:
        y and z each mirror only to x, but x to both."""
        lost, twins = self._twins(testing.THREE_LOST, testing.three_lost(self.pdk))
        self.assertEqual(lost, {"x", "y", "z"})
        self.assertEqual(twins, {})

    def test_inverter_faces_its_taps(self) -> None:
        """Each transistor's source is on its tap's net, so its sources
        and drains face the tap, and the source reaches the rail directly."""
        planned = self._plan(testing.INVERTER, testing.inverter(self.pdk))
        names = [
            row.groups[0].device for row in planned if isinstance(row, planning.MosRow)
        ]
        ups = dict(zip(names, planning.orientations(planned)[0]))
        self.assertEqual(ups, {"MP": True, "MN": False})


class OrientationsTest(unittest.TestCase):
    def _ways(
        self, picture: str, devices: dict[str, circuit_pb2.Mosfet]
    ) -> list[tuple[bool, ...]]:
        planned, _ = testing.planned(picture, devices)
        return planning.orientations(planned)

    def test_rows_face_each_other_on_the_nets_they_share(self) -> None:
        """Two rows on the same sources and drains turn those to the
        channel between them, and two on the same gate turn their gates to
        it: then each net is in one channel. Bottom up, the lower row's
        sources and drains face up, into the channel above it."""
        same_sides = {
            "MA": testing.mosfet("vss", "y", g="a"),
            "MB": testing.mosfet("vss", "y", g="b"),
        }
        self.assertEqual(self._ways("MB\nMA", same_sides)[0], (True, False))
        same_gate = {
            "MA": testing.mosfet("p", "q", g="a"),
            "MB": testing.mosfet("r", "u", g="a"),
        }
        self.assertEqual(self._ways("MB\nMA", same_gate)[0], (False, True))

    def test_rows_turn_to_join_a_net_at_its_tap(self) -> None:
        """A row's sources in the channel next to a tap of their net join
        its rail there: MN1, above a tap, turns its sources down to it; and
        below one, up to it, while MN2 turns its gate up to MN1's."""
        devices = {
            "MN1": testing.mosfet("vss", "y1", g="a"),
            "MN2": testing.mosfet("vss", "y2", g="a"),
        }
        self.assertEqual(self._ways("MN1\ntap vss", devices)[0], (False,))
        self.assertEqual(self._ways("tap vss\nMN1\nMN2", devices)[0], (False, True))

    def test_ways_that_join_nets_alike_turn_the_lowest_rows_up_first(
        self,
    ) -> None:
        """Rows that share no nets join them in one place each however they
        are turned: the ways are in order, those that turn the bottom row's
        sources and drains up first, then the next row's, and so on, which
        decides how such rows are drawn."""
        devices = {
            "MA": testing.mosfet("p", "q", g="a"),
            "MB": testing.mosfet("r", "u", g="b"),
        }
        self.assertEqual(
            self._ways("MB\nMA", devices),
            [(True, True), (True, False), (False, True), (False, False)],
        )

    def test_at_most_twelve_rows_of_transistors(self) -> None:
        """Every way of turning twelve rows is listed once; tap rows aren't
        turned, so they don't count."""
        devices = {f"M{i}": testing.mosfet("vss", f"d{i}") for i in range(13)}
        twelve = "\n".join(f"M{i}" for i in range(12)) + "\ntap vss"
        ways = self._ways(twelve, devices)
        self.assertEqual(len(ways), 2**12)
        self.assertEqual(len(set(ways)), 2**12)
        self.assertEqual({len(ups) for ups in ways}, {12})
        with self.assertRaisesRegex(RowsError, "at most 12 rows of transistors"):
            self._ways("M12\n" + twelve, devices)


if __name__ == "__main__":
    unittest.main()
