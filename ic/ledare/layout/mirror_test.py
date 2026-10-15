from __future__ import annotations

import unittest

from ic.ledare import units
from ic.ledare.layout import mirror
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out


def _pair(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair: M1 and M2 mirror images, M0 on the axis."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M0", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", nmos, d="o2", g="i2", s="t", b="vss")
    netlist.symmetric("M1", "M2")
    return netlist.build(
        "pair",
        [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("bias"), ground("vss")],
    )


class FlatMirrorTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_lib.load("gf180mcuD")

    def test_a_block_on_the_axis_mirrors_inside(self) -> None:
        netlist = Netlist()
        netlist.add(
            "X1", _pair(self.pdk), i1="a", i2="b", o1="ya", o2="yb", bias="c", vss="vss"
        )
        # Loads, which make the parent symmetric too.
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M3", nmos, d="ya", g="c", s="vss", b="vss")
        netlist.add("M4", nmos, d="yb", g="c", s="vss", b="vss")
        netlist.symmetric("M3", "M4")
        block = netlist.build(
            "outer", [inp("a"), inp("b"), out("ya"), out("yb"), inp("c"), ground("vss")]
        )
        nets, devices = mirror.flat_mirror(block.package)
        self.assertEqual((nets["a"], nets["ya"], nets["XX1.t"]), ("b", "yb", "XX1.t"))
        self.assertEqual((devices["XX1.M1"], devices["XX1.M0"]), ("XX1.M2", "XX1.M0"))

    def test_paired_blocks_mirror_each_other(self) -> None:
        netlist = Netlist()
        pair = _pair(self.pdk)
        for k in (1, 2):
            netlist.add(
                f"X{k}",
                pair,
                i1=f"a{k}",
                i2=f"b{k}",
                o1=f"ya{k}",
                o2=f"yb{k}",
                bias="c",
                vss="vss",
            )
        netlist.symmetric("X1", "X2")
        block = netlist.build(
            "outer",
            [
                *(inp(f"{n}{k}") for n in "ab" for k in (1, 2)),
                *(out(f"y{n}{k}") for n in "ab" for k in (1, 2)),
                inp("c"),
                ground("vss"),
            ],
        )
        nets, devices = mirror.flat_mirror(block.package)
        # Inside X1, each net and device is the same one of X2.
        self.assertEqual((nets["XX1.t"], nets["a1"]), ("XX2.t", "a2"))
        self.assertEqual(devices["XX1.M1"], "XX2.M1")

    def test_a_block_used_asymmetrically(self) -> None:
        """A parent without pairs needn't use a symmetric block symmetrically,
        and has nothing to compare."""
        netlist = Netlist()
        netlist.add(
            "X1",
            _pair(self.pdk),
            i1="a",
            i2="ref",
            o1="y",
            o2="vss",
            bias="c",
            vss="vss",
        )
        block = netlist.build(
            "outer", [inp("a"), inp("ref"), out("y"), inp("c"), ground("vss")]
        )
        self.assertFalse(mirror.symmetric(block.package))
        nets, _ = mirror.flat_mirror(block.package)
        self.assertEqual(nets["a"], "a")


def _netlist(pair: Block, drain_ohms: tuple[float, float]) -> str:
    """An extracted netlist of `_pair` as Magic writes it: M1's and M2's drains
    reach their pins through `drain_ohms`, and their sources meet M0's drain
    through 10 ohms each."""
    cell = pair.module.netlist.devices[0].mosfet.cell
    r1, r2 = drain_ohms
    return f"""\
.subckt {pair.name} i1 i2 o1 o2 bias vss
X0 t.t0 bias vss vss {cell}
X1 o1.t0 i1 t.t1 vss {cell}
X2 o2.t0 i2 t.t2 vss {cell}
R0 o1 o1.t0 {r1}
R1 o2 o2.t0 {r2}
R2 t.t0 t.t1 10
R3 t.t0 t.t2 10
C0 o1 vss 1f
C1 o2 vss 1f
.ends
"""


class CompareTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pair = _pair(pdk_lib.load("gf180mcuD"))

    def test_mirror_images_match(self) -> None:
        comparison = mirror.compare(_netlist(self.pair, (50, 50)), self.pair.package)
        self.assertEqual(comparison.mismatches, [])
        # o1's capacitance with o2's, and resistances: from the drains and
        # the gates to their pins, and from the tail to the sources.
        self.assertEqual(comparison.compared, 4)

    def test_a_resistance_that_differs(self) -> None:
        comparison = mirror.compare(_netlist(self.pair, (50, 60)), self.pair.package)
        (mismatch,) = comparison.mismatches
        self.assertEqual(mismatch.quantity, "resistance on o1 between M1.d and the pin")
        self.assertAlmostEqual(mismatch.value, 50)
        self.assertAlmostEqual(mismatch.mirror_value, 60)

    def test_ends_either_way_round(self) -> None:
        """A switch between the sides is its own mirror image, with its
        source and drain swapped, and Magic writes the ends of resistors
        either way round."""
        pdk = pdk_lib.load("gf180mcuD")
        netlist = Netlist()
        nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        resistor = pdk.resistor_class("poly_high").resistor(l=units.um(5))
        netlist.add("M1", nmos, d="o1", g="i1", s="vss", b="vss")
        netlist.add("M2", nmos, d="o2", g="i2", s="vss", b="vss")
        netlist.add("M3", nmos, d="o1", g="eq", s="o2", b="vss")
        netlist.add("R1", resistor, a="vdd", b="o1", body="vss")
        netlist.add("R2", resistor, a="vdd", b="o2", body="vss")
        netlist.symmetric("M1", "M2")
        netlist.symmetric("R1", "R2")
        block = netlist.build(
            "equalised",
            [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("eq"), ground("vss")]
            + [inp("vdd")],
        )
        mos = block.module.netlist.devices[0].mosfet.cell
        res = block.module.netlist.devices[3].pdk_resistor.cell
        spice = f"""\
.subckt equalised i1 i2 o1 o2 eq vss vdd
X0 o1.t0 i1 vss vss {mos}
X1 o2.t0 i2 vss vss {mos}
X2 o1.t1 eq o2.t1 vss {mos}
X3 vdd.t0 o1.t2 vss {res}
X4 o2.t2 vdd.t1 vss {res}
R0 o1 o1.t0 50
R1 o2 o2.t0 50
R2 o1.t0 o1.t1 5
R3 o2.t0 o2.t1 5
R4 o1.t0 o1.t2 7
R5 o2.t0 o2.t2 7
R6 vdd vdd.t0 3
R7 vdd vdd.t1 3
.ends
"""
        comparison = mirror.compare(spice, block.package)
        self.assertEqual(comparison.mismatches, [])
        unbalanced = mirror.compare(
            spice.replace("R5 o2.t0 o2.t2 7", "R5 o2.t0 o2.t2 9"), block.package
        )
        self.assertIn(
            "resistance on o1 between M3.d and R1.b",
            {m.quantity for m in unbalanced.mismatches},
        )

    def test_terminals_must_be_connected(self) -> None:
        spice = _netlist(self.pair, (50, 50)).replace("R3 t.t0 t.t2 10\n", "")
        with self.assertRaisesRegex(
            mirror.MirrorError, "t.t2 and t.t0 aren't connected"
        ):
            mirror.compare(spice, self.pair.package)


if __name__ == "__main__":
    unittest.main()
