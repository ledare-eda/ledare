"""Tests the checks that the generator runs on a picture and `draw` on a plan
before routing it (`validating`): that every transistor row has a tap of
its bulk net that reaches it, that rows share bulk nets as the substrate
and the wells join them, that every port is on the rows, and that a
channel's straps can be ordered, each with a picture's error."""

from __future__ import annotations

import copy
import re
import unittest
from collections.abc import Mapping

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows import RowsError, building, drawing, testing, validating
from ic.ledare.layout.rows.channels import must_be_below, units
from ic.ledare.layout.rows.dimensions import dimensions
from ic.ledare.layout.rows.plan import (
    RowsPlan,
    Seg,
    Taps,
    Transistors,
    segs,
    tracks,
)
from ic.ledare.layout.tech import Tech
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist


def _transistors(tech: Tech, bulks: Mapping[str, str]) -> dict[str, circuit_pb2.Mosfet]:
    """The inverter's transistors (`testing.inverter`) under each name of
    `bulks`, with their sources on its bulk net: PMOS for the names that
    start with MP, NMOS for the others."""
    inverter = testing.inverter(tech.pdk)
    devices: dict[str, circuit_pb2.Mosfet] = {}
    for name, bulk in bulks.items():
        mosfet = copy.deepcopy(inverter["MP" if name.startswith("MP") else "MN"])
        mosfet.s = mosfet.b = bulk
        devices[name] = mosfet
    return devices


def _check_taps(
    tech: Tech, picture: str, devices: Mapping[str, circuit_pb2.Mosfet]
) -> None:
    """Checks the taps of `picture` as the generator does: its rows
    planned and drawn in their own coordinates."""
    rows, _ = testing.planned(picture, devices)
    validating.check_taps(rows, building.upright(tech, rows))


def _on_sub(pdk: pdk_lib.Pdk) -> dict[str, circuit_pb2.Mosfet]:
    """An NMOS transistor whose bulk, sub, is none of its other nets."""
    core = pdk.device_class("core")
    netlist = Netlist()
    mosfet = core.nmos(w=1000, l=core.min_length_nm)
    netlist.add("MN", mosfet, d="y", g="a", s="vss", b="sub")
    return testing.devices(netlist)


class ReachTest(unittest.TestCase):
    """A tap of each row's bulk net that reaches it, in its well or
    outside wells as the row is."""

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
                    "line 4: no `tap vss` row reaches these NMOS transistors' "
                    "bulk without crossing a well",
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
                tech, {"MP1": "vdd", "MP2": "vdd", "MN": "vss", "MN2": "vss"}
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
                        f"line {line}: no `tap vdd` row reaches these PMOS "
                        "transistors' bulk in their well",
                    ):
                        _check_taps(tech, picture, devices)

    def test_every_transistor_row_needs_a_tap_of_its_bulk(self) -> None:
        tech = testing.tech("sky130A")
        devices = testing.inverter(tech.pdk)
        cases = {
            "MN\nMP\ntap vdd": (
                "line 1: no `tap vss` row reaches these NMOS transistors' bulk "
                "without crossing a well"
            ),
            "MP\nMN\ntap vss": (
                "line 1: no `tap vdd` row reaches these PMOS transistors' bulk in "
                "their well"
            ),
        }
        for picture, message in cases.items():
            with self.subTest(picture):
                with self.assertRaisesRegex(RowsError, message):
                    _check_taps(tech, picture, devices)


class BulksTest(unittest.TestCase):
    """The rows' bulk nets: one for each row, for each run of rows in a
    well, and for all the rows outside wells, on the substrate."""

    def setUp(self) -> None:
        self.tech = testing.tech("sky130A")

    def test_a_rows_transistors_and_their_images_share_a_bulk(self) -> None:
        devices = testing.pair(self.tech.pdk)
        devices["M2"].b = "x"
        with self.assertRaisesRegex(
            RowsError,
            "line 1: the transistors of a row must share a bulk net, not vss, x",
        ):
            _check_taps(self.tech, "M1 | M2\nM0 | M0\ntap vss", devices)

    def test_the_rows_in_a_well_share_a_bulk(self) -> None:
        """Wells apart can be on different nets; in one, the error names the
        highest row whose bulk isn't the top one's."""
        devices = _transistors(
            self.tech, {"MP1": "vdd", "MP2": "s2", "MP3": "s2", "MN": "vss"}
        )
        _check_taps(
            self.tech, "tap vdd\nMP1\ntap vss\nMP2\ntap s2\nMN\ntap vss", devices
        )
        with self.assertRaisesRegex(
            RowsError,
            "line 3: the rows in a well must share a bulk net, not s2, vdd; put a "
            "row that isn't in a well between them",
        ):
            _check_taps(self.tech, "tap vdd\nMP1\nMP2\nMP3\ntap vss\nMN", devices)

    def test_a_well_at_the_bottom_is_a_well_of_its_own(self) -> None:
        """The well of the bottom rows, a well tap and MP, isn't the
        substrate's, though the top row is in a well too: the two wells
        and the substrate between them may each have a bulk net of their
        own."""
        devices = _transistors(self.tech, {"MP": "vdd", "MN": "vss", "MP2": "s2"})
        _check_taps(self.tech, "tap s2\nMP2\nMN\ntap vss\nMP\ntap vdd", devices)

    def test_the_rows_outside_wells_share_a_bulk_across_wells(self) -> None:
        """MN1 and MN2 are both on the substrate, though a well is between
        them."""
        devices = _transistors(self.tech, {"MN1": "vss", "MP": "vdd", "MN2": "s2"})
        with self.assertRaisesRegex(
            RowsError,
            "line 5: the rows outside wells are all on the substrate, so they "
            "must share a bulk net, not s2, vss",
        ):
            _check_taps(self.tech, "tap vss\nMN1\nMP\ntap vdd\nMN2\ntap s2", devices)


class PortsTest(unittest.TestCase):
    def test_ports_on_any_transistor_or_tap_are_in_the_rows(self) -> None:
        """The pair's sources, drains and gates, on either side of the
        axis (M2's only on the right), and its tap's net; and a bulk net
        that is on no transistor's other terminals, with its tap row."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned(testing.PAIR, testing.pair(tech.pdk))
        validating.check_ports(planned, ["i1", "i2", "o1", "o2", "t", "bias", "vss"])
        planned, _ = testing.planned("MN\ntap sub", _on_sub(tech.pdk))
        validating.check_ports(planned, ["sub"])

    def test_a_port_on_no_transistor_or_tap_is_an_error(self) -> None:
        """Nor is a net that is only a bulk without its tap row."""
        tech = testing.tech("sky130A")
        planned, _ = testing.planned("MN", _on_sub(tech.pdk))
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
        tech = testing.tech("sky130A")
        with self.assertRaisesRegex(
            RowsError, "line 1: no `tap sub` row reaches these NMOS transistors' bulk"
        ):
            testing.draw(tech, "MN", _on_sub(tech.pdk), ["sub"])


class StrapsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.routing = dimensions(testing.tech("sky130A"))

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
        is named by its number from the bottom."""
        with self.assertRaisesRegex(
            RowsError,
            "^channel 2: the straps of a, b cross each other's tracks whichever "
            "way they are ordered$",
        ):
            self._check({"a": [0], "b": [3000]}, {"b": [0], "a": [3000], "c": [0]})


class DrawTest(unittest.TestCase):
    """`draw` checks the taps and the ports of a plan that `generate` didn't
    make, which the routing assumes: the plans here are written in code, as
    the generator would raise the same errors before `draw` ran."""

    def setUp(self) -> None:
        self.tech = testing.tech("sky130A")
        self.devices = testing.inverter(self.tech.pdk)

    def test_a_row_without_a_tap_is_an_error_after_the_rows_source(self) -> None:
        """MN's row, without a substrate tap row, names where it was
        written, this file's line, as a picture's names its line."""
        row = Transistors(("MN",), sd="down")
        plan = RowsPlan(
            rows=(row,),
            twins=(),
            crossings=(),
            columns=(),
            channels=(tracks("a"), tracks("vss y")),
        )
        self.assertRegex(str(row.source), r"^validating_test\.py:\d+$")
        with self.assertRaisesRegex(
            RowsError,
            f"^{re.escape(str(row.source))}: no `tap vss` row reaches these NMOS "
            "transistors' bulk without crossing a well$",
        ):
            drawing.draw(self.tech, plan, self.devices, ["a", "y"])

    def test_a_port_off_the_rows_is_an_error(self) -> None:
        """The inverter's plan draws with its ports, but not with q, which
        is on none of its transistors or taps."""
        plan = RowsPlan(
            rows=(
                Taps("vdd"),
                Transistors(("MP",), sd="up"),
                Transistors(("MN",), sd="down"),
                Taps("vss"),
            ),
            twins=(),
            crossings=(),
            columns=segs("a vdd vss y"),
            channels=(tracks(), tracks("y"), tracks("a"), tracks("y"), tracks()),
        )
        drawing.draw(self.tech, plan, self.devices, ["a", "y", "vdd", "vss"])
        with self.assertRaisesRegex(
            RowsError, "^port q is not on any transistor or tap in the rows$"
        ):
            drawing.draw(self.tech, plan, self.devices, ["a", "q"])


if __name__ == "__main__":
    unittest.main()
