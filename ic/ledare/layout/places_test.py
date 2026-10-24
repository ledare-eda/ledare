"""Tests places.py: the places of a drawn pair's fingers, plain and as a
quad, an extracted netlist's devices found in the drawn channels, one
to one, or the errors that say why not, the dummies that a cell reports,
which have no places, and a block under test's places
from its layout generator. Every block's post-layout spec test finds its
extracted devices in its drawn cell too (see ic/ledare/spec/runner.py),
and check_test does on extractions of its own."""

from __future__ import annotations

import unittest
from collections import defaultdict
from collections.abc import Sequence

from ic.ledare.layout import places
from ic.ledare.layout.cell import Cell
from ic.ledare.layout.fingers import fingers
from ic.ledare.layout.layout import Item, Layout, layout, row, tap
from ic.ledare.layout.rows.plan import stack
from ic.ledare.parameters_pb2 import NoParameters
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.pdk.pdk import Pdk
from ic.ledare.schematic.intents import ParasiticSymmetry, Symmetric
from ic.ledare.schematic.schematic import (
    Block,
    Netlist,
    bias,
    generator,
    ground,
    inp,
    out,
)
from ic.ledare.sim.gradient import Place

PDKS = ("gf180mcuD", "sky130A")

QUAD = ("M1 M2 | M1 M2", "M2 M1 | M2 M1", "M0 | M0", tap("vss"))
PLAIN = ("M1 | M2", "M0 | M0", tap("vss"))


@generator(
    parameters=NoParameters,
    ports=[
        inp("inp"),
        inp("inn"),
        out("outn"),
        out("outp"),
        bias("bias"),
        ground("vss"),
    ],
)
def pair(p: NoParameters, pdk: Pdk, netlist: Netlist) -> None:
    """A differential pair, M1 and M2, of 4 fingers each, and its tail M0."""
    core = pdk.device_class("core")
    for name, d, g in (("M1", "outn", "inp"), ("M2", "outp", "inn")):
        nmos = core.nmos(w=4000, l=500, fingers=4)
        netlist.add(name, nmos, d=d, g=g, s="tail", b="vss")
    netlist.add(
        "M0", core.nmos(w=4000, l=500, fingers=4), d="tail", g="bias", s="vss", b="vss"
    )
    netlist.add_intents(Symmetric(("M1", "M2")), ParasiticSymmetry())


@layout(schematic=pair)
def plain_pair(p: NoParameters, layout: Layout) -> None:
    layout.rows(stack("core", rows=(*PLAIN,)))


def _pair(pdk: Pdk) -> Block:
    return pair(NoParameters(), pdk)


def _drawn(block: Block, pdk: Pdk, *items: Item) -> Cell:
    layout = Layout(block, pdk)
    layout.rows(stack("core", rows=(*items,)))
    return layout.finish()


def _centroids(found: Sequence[Place]) -> dict[str, tuple[float, float]]:
    by_device: dict[str, list[Place]] = defaultdict(list)
    for place in found:
        by_device[place.device].append(place)
    return {
        device: (
            sum(p.x for p in group) / len(group),
            sum(p.y for p in group) / len(group),
        )
        for device, group in by_device.items()
    }


def _extracted(
    block: Block, cell: Cell, moved: dict[int, tuple[int, int]] | None = None
) -> str:
    """An extracted netlist of `cell`, as `eda.extract_parasitics` writes
    one: a device per finger, on nodes of its nets' networks, with a point
    of its channel, its lower left corner (or `moved`'s, by finger)."""
    mosfets = {d.name: d.mosfet for d in block.module.netlist.devices}
    mosfets |= {d.name: d.mosfet for d in cell.dummies}
    lines = [f"* ledare: extracted from the GDS with sha256 {'0' * 64}"]
    devices = []
    for index, finger in enumerate(fingers(cell, block.package)):
        x, y = (moved or {}).get(index, (finger.channel.x0, finger.channel.y0))
        lines.append(f"* ledare: device X{index} at {x} {y}")
        m = mosfets[finger.device]
        nodes = " ".join(f"{net}.t{index}" for net in (m.d, m.g, m.s, m.b))
        devices.append(f"X{index} {nodes} {m.cell} w=1 l=0.5")
    ports = " ".join(port.name for port in block.module.ports)
    return "\n".join(
        [*lines, f".subckt {block.name} {ports}", *devices, f".ends {block.name}"]
    )


class DrawnTest(unittest.TestCase):
    def test_places_are_the_channels_centres_from_the_cells(self) -> None:
        for name in PDKS:
            pdk = pdk_lib.load(name)
            block = _pair(pdk)
            for picture, items in (("plain", PLAIN), ("quad", QUAD)):
                cell = _drawn(block, pdk, *items)
                found = places.drawn(cell, block.package)
                with self.subTest(pdk=name, picture=picture):
                    box = cell.bbox
                    self.assertEqual(
                        sorted((p.device, p.x, p.y) for p in found),
                        sorted(
                            (
                                f.name,
                                (f.channel.x0 + f.channel.x1 - box.x0 - box.x1) / 2,
                                (f.channel.y0 + f.channel.y1 - box.y0 - box.y1) / 2,
                            )
                            for f in fingers(cell, block.package)
                        ),
                    )
                    self.assertEqual(len(found), 12)
                    self.assertEqual({p.polarity for p in found}, {"nmos"})
                    self.assertEqual({p.instance for p in found}, {""})
                    centroids = _centroids(found)
                    # Mirror images about the axis, the cell's centre.
                    self.assertAlmostEqual(
                        centroids["M1"][0], -centroids["M2"][0], delta=1e-9
                    )
                    self.assertAlmostEqual(centroids["M0"][0], 0, delta=1e-9)
                    if picture == "quad":
                        self.assertEqual(centroids["M1"], centroids["M2"])
                    else:
                        self.assertLess(centroids["M1"][0], -1000)


class ExtractedTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = _pair(self.pdk)
        self.cell = _drawn(self.block, self.pdk, *QUAD)
        self.fingers = fingers(self.cell, self.block.package)

    def test_each_device_is_the_finger_whose_channel_holds_it(self) -> None:
        found = places.extracted(
            _extracted(self.block, self.cell), self.cell, self.block.package
        )
        drawn = {
            (p.device, p.x, p.y) for p in places.drawn(self.cell, self.block.package)
        }
        self.assertEqual({(p.device, p.x, p.y) for p in found}, drawn)
        self.assertEqual(
            {p.instance for p in found}, {f"X{i}" for i in range(len(self.fingers))}
        )
        for place in found:
            index = int(place.instance[1:])
            self.assertEqual(place.device, self.fingers[index].name)

    def test_a_device_in_no_channel(self) -> None:
        spice = _extracted(self.block, self.cell, {3: (10**6, 10**6)})
        with self.assertRaisesRegex(
            places.PlacesError, r"X3 \(.*\) at \(1000, 1000\) um is in no channel"
        ):
            places.extracted(spice, self.cell, self.block.package)

    def test_two_devices_in_one_channel(self) -> None:
        first = self.fingers[0].channel
        spice = _extracted(self.block, self.cell, {1: (first.x0 + 5, first.y0 + 5)})
        with self.assertRaises(places.PlacesError) as caught:
            places.extracted(spice, self.cell, self.block.package)
        self.assertTrue(
            any("X1 and X0 are both in" in p for p in caught.exception.problems)
            or any("X0 and X1 are both in" in p for p in caught.exception.problems),
            caught.exception.problems,
        )
        # The finger that X1 left holds none.
        self.assertTrue(
            any("holds no device" in p for p in caught.exception.problems),
            caught.exception.problems,
        )

    def test_a_device_of_other_nets_than_its_channel(self) -> None:
        m1 = next(i for i, f in enumerate(self.fingers) if f.device == "M1")
        m2 = next(i for i, f in enumerate(self.fingers) if f.device == "M2")
        spice = _extracted(
            self.block,
            self.cell,
            {
                m1: (self.fingers[m2].channel.x0, self.fingers[m2].channel.y0),
                m2: (self.fingers[m1].channel.x0, self.fingers[m1].channel.y0),
            },
        )
        with self.assertRaisesRegex(
            places.PlacesError, rf"X{m1} \(.* on outn inp.*\) is in the channel of M2"
        ):
            places.extracted(spice, self.cell, self.block.package)

    def test_a_device_without_a_point(self) -> None:
        spice = "\n".join(
            line
            for line in _extracted(self.block, self.cell).splitlines()
            if not line.startswith("* ledare: device X2 ")
        )
        with self.assertRaises(places.PlacesError) as caught:
            places.extracted(spice, self.cell, self.block.package)
        self.assertIn("X2", caught.exception.problems[0])
        self.assertIn("has no point", caught.exception.problems[0])


class DummiesTest(unittest.TestCase):
    """The rows' dummies, which the cell reports and the schematic doesn't
    have: no places before layout, and after it, a device in a dummy's
    channel is that dummy, with no place."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")
        self.block = _pair(self.pdk)
        dummied = (
            row("M1 | M2", dummies=1),
            row("M0 | M0", dummies=1),
            tap("vss"),
        )
        self.cell = _drawn(self.block, self.pdk, *dummied)
        self.fingers = fingers(self.cell, self.block.package)

    def test_dummies_have_no_places(self) -> None:
        self.assertEqual(sum(f.dummy for f in self.fingers), 4)
        drawn = places.drawn(self.cell, self.block.package)
        self.assertEqual(len(drawn), 12)
        found = places.extracted(
            _extracted(self.block, self.cell), self.cell, self.block.package
        )
        self.assertEqual(
            {(p.device, p.x, p.y) for p in found},
            {(p.device, p.x, p.y) for p in drawn},
        )

    def test_a_device_in_a_dummys_channel_is_that_dummy(self) -> None:
        dummy = next(i for i, f in enumerate(self.fingers) if f.dummy)
        m1 = next(i for i, f in enumerate(self.fingers) if f.device == "M1")
        moved = {
            dummy: (self.fingers[m1].channel.x0, self.fingers[m1].channel.y0),
            m1: (self.fingers[dummy].channel.x0, self.fingers[dummy].channel.y0),
        }
        with self.assertRaisesRegex(
            places.PlacesError,
            rf"X{m1} \(.* on outn inp.*\) is in the channel of dummy\d",
        ):
            places.extracted(
                _extracted(self.block, self.cell, moved),
                self.cell,
                self.block.package,
            )


class AttachTest(unittest.TestCase):
    """A block under test gets its places from its layout generator, when
    a simulation first asks for them."""

    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_the_places_of_the_drawn_cell(self) -> None:
        block = places.attach(_pair(self.pdk), plain_pair, NoParameters(), self.pdk)
        assert block.places is not None
        self.assertEqual(
            list(block.places()),
            places.drawn(plain_pair(NoParameters(), self.pdk), block.package),
        )

    def test_a_block_that_the_layout_generator_doesnt_lay_out(self) -> None:
        netlist = Netlist()
        netlist.add(
            "M1",
            self.pdk.device_class("core").nmos(w=4000, l=500),
            d="d",
            g="g",
            s="vss",
            b="vss",
        )
        other = netlist.build("other", [inp("g"), out("d"), ground("vss")])
        block = places.attach(other, plain_pair, NoParameters(), self.pdk)
        assert block.places is not None
        with self.assertRaisesRegex(
            ValueError, r"other_\w+ isn't the block that plain_pair lays out, pair_"
        ):
            block.places()


if __name__ == "__main__":
    unittest.main()
