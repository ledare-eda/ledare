"""Tests the mirror images of mirrored rows' devices (`images`) and nets
(`mirror_map`)."""

from __future__ import annotations

import re
import unittest
from collections.abc import Mapping

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout.rows import mirroring, testing
from ic.ledare.layout.rows.declarations import RowsError, Transistors
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Netlist


def _mosfets(nets: Mapping[str, str]) -> dict[str, circuit_pb2.Mosfet]:
    """MOSFETs of one size (`testing.mosfet`), by name, each on the nets
    "d g s b" given."""
    found: dict[str, circuit_pb2.Mosfet] = {}
    for name, terminals in nets.items():
        d, g, s, b = terminals.split()
        found[name] = testing.mosfet(s, d, g=g, b=b)
    return found


# A five-transistor OTA: a differential pair with its tail, and a current
# mirror load whose diode, M3, is on the left.
_OTA = _mosfets(
    {
        "M3": "o1 o1 vdd vdd",
        "M4": "o2 o1 vdd vdd",
        "M1": "o1 i1 t vss",
        "M2": "o2 i2 t vss",
        "M0": "t bias vss vss",
    }
)


class ImagesTest(unittest.TestCase):
    def test_mirrored_places_pair_from_the_axis_out(self) -> None:
        """The right side is written left to right, so its last name is the
        image of the left's first."""
        self.assertEqual(
            mirroring.images(testing.rows_of("M3 M5 | M6 M4")),
            {"M3": ("M4", 0), "M4": ("M3", 0), "M5": ("M6", 0), "M6": ("M5", 0)},
        )

    def test_a_device_on_the_axis_is_its_own_image(self) -> None:
        self.assertEqual(
            mirroring.images(testing.rows_of("M1 M0 | M0 M2")),
            {"M0": ("M0", 0), "M1": ("M2", 0), "M2": ("M1", 0)},
        )

    def test_rows_without_an_axis_mirror_nothing(self) -> None:
        self.assertEqual(
            mirroring.images(testing.rows_of("tap vdd\nM1 M2\ntap vss")), {}
        )
        self.assertEqual(
            mirroring.images(testing.rows_of("M5 M1\nM1 | M2")),
            {"M1": ("M2", 1), "M2": ("M1", 1)},
        )

    def test_a_device_keeps_the_first_row_that_mirrors_it(self) -> None:
        """Each device's row is the first mirrored row it is in, from the
        top, on either side of the axis, not the last: its index among the
        rows, not its line in the picture."""
        picture = "\n".join(
            [
                "tap vdd",
                "M3 | M4",
                "",
                "M1 M2 | M1 M2  # a cross-coupled quad",
                "M2 M1 | M2 M1",
                "M4 | M3",
                "M0 | M0",
            ]
        )
        self.assertEqual(
            mirroring.images(testing.rows_of(picture)),
            {
                "M0": ("M0", 5),
                "M1": ("M2", 2),
                "M2": ("M1", 2),
                "M3": ("M4", 1),
                "M4": ("M3", 1),
            },
        )

    def test_a_device_has_one_image(self) -> None:
        """A device mirrored to two others is an error on the row that
        mirrors it to the second, whichever side of the axis it is on, and
        so is a device on the axis mirrored to another. The error starts
        with the row's source, a picture's line."""
        cases = {
            "M1 | M2\n\nM1 | M3": "line 3: M1 is mirrored to both M2 and M3",
            "M1 | M2\n\nM3 | M2": "line 3: M2 is mirrored to both M1 and M3",
            "M0 | M0\n\nM0 | M1": "line 3: M0 is mirrored to both M0 and M1",
            "M1 M1 | M2 M3": "line 1: M1 is mirrored to both M3 and M2",
        }
        for picture, message in cases.items():
            with self.subTest(picture):
                with self.assertRaisesRegex(RowsError, f"^{message}$"):
                    mirroring.images(testing.rows_of(picture))
        row = Transistors(("M1", "M1"), ("M2", "M3"), sd="up", source=None)
        with self.assertRaisesRegex(RowsError, "^M1 is mirrored to both M3 and M2$"):
            mirroring.images([row])

    def test_halves_of_different_lengths_are_refused(self) -> None:
        """Rather than leave names out: only rows declared in code can have
        them (`parse` refuses a picture's), and the error starts with the
        row's source, this file's line, as a picture's starts with its
        line."""
        row = Transistors(("M1", "M3"), ("M2",), sd="up")
        self.assertRegex(str(row.source), r"^mirroring_test\.py:\d+$")
        with self.assertRaisesRegex(
            RowsError,
            f"^{re.escape(str(row.source))}: the two sides of `\\|` must have as "
            r"many names \(2 and 1\)$",
        ):
            mirroring.images([row])


class MirrorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("sky130A")

    def test_images_of_devices_and_nets(self) -> None:
        device_image, net_image = mirroring.mirror_map(
            testing.rows_of(testing.PAIR), testing.pair(self.pdk)
        )
        self.assertEqual(device_image, {"M0": "M0", "M1": "M2", "M2": "M1"})
        self.assertEqual(
            net_image,
            {**testing.PAIR_IMAGE, "t": "t", "bias": "bias", "vss": "vss"},
        )

    def test_each_terminal_mirrors_to_its_images_same_terminal(self) -> None:
        """M1's drain mirrors to M2's drain, its gate to M2's gate, and so
        on, the bulk too."""
        devices = _mosfets({"M1": "d1 g1 s1 b1", "M2": "d2 g2 s2 b2"})
        _, net_image = mirroring.mirror_map(testing.rows_of("M1 | M2"), devices)
        pairs = [("d1", "d2"), ("g1", "g2"), ("s1", "s2"), ("b1", "b2")]
        self.assertEqual(net_image, dict(pairs + [(b, a) for a, b in pairs]))

    def test_images_must_have_one_size(self) -> None:
        with self.assertRaisesRegex(
            RowsError, "M1 and M2 are mirror images but differ in size"
        ):
            mirroring.mirror_map(
                testing.rows_of(testing.PAIR), testing.pair(self.pdk, w2=4000)
            )

    def test_images_differ_in_size_if_any_dimension_or_the_cell_does(self) -> None:
        """Their finger widths, lengths, fingers, multipliers or cells: a
        PMOS isn't the image of an NMOS of its size."""
        for name in testing.PDKS:
            core = pdk_lib.load(name).device_class("core")
            l = core.min_length_nm
            others = {
                "finger width": core.nmos(w=2000, l=l),
                "length": core.nmos(w=1000, l=2 * l),
                "fingers": core.nmos(w=2000, l=l, fingers=2),
                "multiplier": core.nmos(w=1000, l=l, multiplier=2),
                "polarity": core.pmos(w=1000, l=l),
            }
            for what, other in others.items():
                with self.subTest(name, differs=what):
                    netlist = Netlist()
                    netlist.add(
                        "M1", core.nmos(w=1000, l=l), d="o1", g="i1", s="t", b="vss"
                    )
                    netlist.add("M2", other, d="o2", g="i2", s="t", b="vss")
                    with self.assertRaisesRegex(
                        RowsError, "M1 and M2 are mirror images but differ in size"
                    ):
                        mirroring.mirror_map(
                            testing.rows_of("M1 | M2"), testing.devices(netlist)
                        )

    def test_mirrored_names_must_be_mosfets(self) -> None:
        """Every name in a symmetric row, on either side or on the axis,
        is a MOSFET of the schematic."""
        for picture in ("M1 | X1", "X1 | M1", "X1 | X1", "M1 M2 | X1 M1"):
            with self.subTest(picture):
                with self.assertRaisesRegex(
                    RowsError, "^X1 is not a MOSFET of the schematic$"
                ):
                    mirroring.mirror_map(testing.rows_of(picture), _OTA)

    def test_a_device_has_one_image(self) -> None:
        devices = testing.pair(self.pdk)
        with self.assertRaisesRegex(
            RowsError, "line 2: M1 is mirrored to both M2 and M0"
        ):
            mirroring.mirror_map(testing.rows_of("M1 | M2\nM1 | M0"), devices)

    def test_nets_only_in_rows_without_an_axis_are_not_mapped(self) -> None:
        """M0, in a row of its own, isn't mirrored, and its nets are mapped
        only as far as the pair has them: t and vss, but not bias."""
        device_image, net_image = mirroring.mirror_map(
            testing.rows_of("M1 | M2\nM0"), _OTA
        )
        self.assertEqual(device_image, {"M1": "M2", "M2": "M1"})
        self.assertEqual(
            net_image,
            {"o1": "o2", "o2": "o1", "i1": "i2", "i2": "i1", "t": "t", "vss": "vss"},
        )

    def test_nets_without_one_image_have_none(self) -> None:
        """o1 would mirror to both o2 and o3, so it has no image, and o2 and
        o3, which would mirror to it, haven't either."""
        core = self.pdk.device_class("core")
        netlist = Netlist()
        for name, d in (("M1", "o1"), ("M2", "o2"), ("M3", "o1"), ("M4", "o3")):
            netlist.add(name, core.nmos(w=1000, l=150), d=d, g="g", s="s", b="s")
        _, net_image = mirroring.mirror_map(
            testing.rows_of("M1 | M2\nM3 | M4"), testing.devices(netlist)
        )
        self.assertEqual(net_image, {"g": "g", "s": "s"})

    def test_a_current_mirror_load_loses_its_nets(self) -> None:
        """The diode M3 has its drain and gate on o1, and M4 its gate: o1
        would mirror to both o2 (the drains) and itself (the gates), so it
        has no image, nor has o2, though it would mirror to o1 alone. The
        devices are still mirror images, and the pair's other nets keep
        theirs."""
        device_image, net_image = mirroring.mirror_map(
            testing.rows_of("M3 | M4\nM1 | M2\nM0 | M0\ntap vss"), _OTA
        )
        self.assertEqual(
            device_image,
            {"M0": "M0", "M1": "M2", "M2": "M1", "M3": "M4", "M4": "M3"},
        )
        self.assertEqual(
            net_image,
            {
                "i1": "i2",
                "i2": "i1",
                "t": "t",
                "bias": "bias",
                "vss": "vss",
                "vdd": "vdd",
            },
        )


if __name__ == "__main__":
    unittest.main()
