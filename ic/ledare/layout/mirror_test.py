from __future__ import annotations

import math
import unittest

import numpy as np

from ic.ledare import units
from ic.ledare.layout import check, mirror
from ic.ledare.pdk import pdk as pdk_lib
from ic.ledare.schematic.schematic import Block, Netlist, ground, inp, out, supply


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
        flat = mirror.flat_mirror(block.package)
        nets, devices = flat.nets, flat.devices
        self.assertEqual((nets["a"], nets["ya"], nets["XX1.t"]), ("b", "yb", "XX1.t"))
        self.assertEqual((devices["XX1.M1"], devices["XX1.M0"]), ("XX1.M2", "XX1.M0"))
        self.assertEqual(flat.unmirrored, frozenset())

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
        flat = mirror.flat_mirror(block.package)
        nets, devices = flat.nets, flat.devices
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
        self.assertEqual(mirror.flat_mirror(block.package).nets["a"], "a")

    def test_matched_pairs(self) -> None:
        """Nets without a mirror image are listed, not mapped."""
        ota = _ota(self.pdk)
        self.assertTrue(mirror.symmetric(ota.package))
        flat = mirror.flat_mirror(ota.package)
        self.assertEqual((flat.nets["inp"], flat.nets["tail"]), ("inn", "tail"))
        self.assertEqual(flat.unmirrored, frozenset({"x", "out"}))
        self.assertEqual((flat.devices["M1"], flat.devices["M3"]), ("M2", "M4"))

    def test_a_block_with_matched_pairs_on_the_axis(self) -> None:
        """Inside an instance on the axis, nets and devices map by the
        block's symmetric pairs, of which the OTA has none: its parent maps
        its ports so, and its own test compares its matched pairs."""
        netlist = Netlist()
        netlist.add(
            "X1",
            _ota(self.pdk),
            inp="a",
            inn="b",
            out="y",
            bias="c",
            vdd="vdd",
            vss="vss",
        )
        nmos = self.pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
        netlist.add("M6", nmos, d="p", g="c", s="vss", b="vss")
        netlist.add("M7", nmos, d="q", g="c", s="vss", b="vss")
        netlist.symmetric("M6", "M7")
        block = netlist.build(
            "outer",
            [inp("a"), inp("b"), out("y"), inp("c"), out("p"), out("q")]
            + [supply("vdd"), ground("vss")],
        )
        flat = mirror.flat_mirror(block.package)
        self.assertEqual((flat.nets["p"], flat.nets["a"]), ("q", "a"))
        self.assertEqual(
            (flat.nets["XX1.x"], flat.devices["XX1.M1"]), ("XX1.x", "XX1.M1")
        )
        self.assertEqual(flat.unmirrored, frozenset())


def _ota(pdk: pdk_lib.Pdk) -> Block:
    """A five-transistor OTA: input pair M1, M2 and current-mirror load
    M3, M4 (M3 its diode) matched pairs, on tail M5. x and out have no
    mirror image: the pair maps one to the other, the load's gates x to
    itself."""
    netlist = Netlist()
    core = pdk.device_class("core")
    nmos = core.nmos(w=units.um(1), l=units.um(0.5))
    pmos = core.pmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M1", nmos, d="x", g="inp", s="tail", b="vss")
    netlist.add("M2", nmos, d="out", g="inn", s="tail", b="vss")
    netlist.add("M3", pmos, d="x", g="x", s="vdd", b="vdd")
    netlist.add("M4", pmos, d="out", g="x", s="vdd", b="vdd")
    netlist.add("M5", nmos, d="tail", g="bias", s="vss", b="vss")
    netlist.matched("M1", "M2")
    netlist.matched("M3", "M4")
    return netlist.build(
        "ota",
        [inp("inp"), inp("inn"), out("out"), inp("bias"), supply("vdd"), ground("vss")],
    )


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


def _ota_netlist(ota: Block, tail_ohms: float = 10) -> str:
    """An extracted netlist of `_ota`: the load's drains, which have no
    mirror image, have different capacitances and resistances; M2's
    source reaches the tail through `tail_ohms`, M1's through 10."""
    devices = {d.name: d.mosfet.cell for d in ota.module.netlist.devices}
    n, p = devices["M1"], devices["M3"]
    return f"""\
.subckt {ota.name} inp inn out bias vdd vss
X0 x.t0 inp tail.t1 vss {n}
X1 out.t0 inn tail.t2 vss {n}
X2 x.t1 x.t2 vdd.t0 vdd {p}
X3 out.t1 x.t3 vdd.t1 vdd {p}
X4 tail.t0 bias vss vss {n}
R0 tail.t0 tail.t1 10
R1 tail.t0 tail.t2 {tail_ohms}
R2 x.t0 x.t1 30
R3 x.t1 x.t2 5
R4 x.t2 x.t3 80
R5 out out.t0 50
R6 out.t0 out.t1 20
R7 vdd vdd.t0 3
R8 vdd vdd.t1 3
C0 inp vss 0.5f
C1 inn vss 0.5f
C2 x vss 2f
C3 out vss 1f
C4 inp x 0.2f
.ends
"""


def _biased(pdk: pdk_lib.Pdk) -> Block:
    """A differential pair M1, M2, a symmetric pair, on tail M6 of a current
    mirror whose diode is M5, a matched pair."""
    netlist = Netlist()
    nmos = pdk.device_class("core").nmos(w=units.um(1), l=units.um(0.5))
    netlist.add("M5", nmos, d="bias", g="bias", s="vss", b="vss")
    netlist.add("M6", nmos, d="t", g="bias", s="vss", b="vss")
    netlist.add("M1", nmos, d="o1", g="i1", s="t", b="vss")
    netlist.add("M2", nmos, d="o2", g="i2", s="t", b="vss")
    netlist.symmetric("M1", "M2")
    netlist.matched("M5", "M6")
    return netlist.build(
        "biased",
        [inp("i1"), inp("i2"), out("o1"), out("o2"), inp("bias"), ground("vss")],
    )


def _biased_netlist(block: Block, tail_ohms: float = 10) -> str:
    """An extracted netlist of `_biased`: M2's source reaches M6's drain
    through `tail_ohms`, M1's through 10, and the bias couples to both
    drains alike."""
    cell = block.module.netlist.devices[0].mosfet.cell
    return f"""\
.subckt {block.name} i1 i2 o1 o2 bias vss
X0 bias.t0 bias.t1 vss vss {cell}
X1 t.t0 bias.t2 vss vss {cell}
X2 o1 i1 t.t1 vss {cell}
X3 o2 i2 t.t2 vss {cell}
R0 t.t0 t.t1 10
R1 t.t0 t.t2 {tail_ohms}
R2 bias.t0 bias.t1 5
R3 bias.t1 bias.t2 30
C0 o1 vss 1f
C1 o2 vss 1f
C2 bias o1 0.3f
C3 bias o2 0.3f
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

    def test_matched_pairs(self) -> None:
        """Only nets with a mirror image are compared: the capacitances of
        the inputs to vss, and the resistances from the input pair's
        sources to the tail's and from the gates to the inputs' pins."""
        ota = _ota(pdk_lib.load("gf180mcuD"))
        comparison = mirror.compare(_ota_netlist(ota), ota.package)
        self.assertEqual(comparison.mismatches, [])
        self.assertEqual(comparison.compared, 3)
        self.assertEqual(comparison.unmirrored, ["out", "x"])
        unbalanced = mirror.compare(_ota_netlist(ota, tail_ohms=20), ota.package)
        (mismatch,) = unbalanced.mismatches
        self.assertEqual(mismatch.quantity, "resistance on tail between M1.s and M5.d")

    def test_symmetric_and_matched_pairs(self) -> None:
        """The matched pairs give the tail no mirror image, as the current
        mirror's diode is on one side; but the symmetric pairs are a
        symmetry with the mirror's transistors their own mirror images,
        through which the tail's resistances from the pair's sources are
        compared, and the bias's capacitances to the drains."""
        block = _biased(pdk_lib.load("gf180mcuD"))
        comparison = mirror.compare(_biased_netlist(block), block.package)
        self.assertEqual(comparison.mismatches, [])
        self.assertEqual(comparison.unmirrored, ["bias", "t"])
        self.assertEqual(comparison.compared, 5)
        unbalanced = mirror.compare(_biased_netlist(block, tail_ohms=20), block.package)
        (mismatch,) = unbalanced.mismatches
        self.assertEqual(mismatch.quantity, "resistance on t between M1.s and M6.d")

    def test_terminals_must_be_connected(self) -> None:
        spice = _netlist(self.pair, (50, 50)).replace("R3 t.t0 t.t2 10\n", "")
        with self.assertRaisesRegex(
            mirror.MirrorError, "t.t2 and t.t0 aren't connected"
        ):
            mirror.compare(spice, self.pair.package)


class ResistancesTest(unittest.TestCase):
    def test_as_the_pseudo_inverse_gives_them(self) -> None:
        """Random networks, with a piece that the terminals aren't in, and
        resistors in parallel: the effective resistances are those of the
        Laplacian's pseudo-inverse."""
        rng = np.random.default_rng(1)
        for _ in range(20):
            count = int(rng.integers(2, 40))
            names = [f"n.t{i}" for i in range(count)]
            # A random tree joins every node, and more resistors make loops.
            resistors = [
                (names[i], names[int(rng.integers(0, i))], float(rng.uniform(0.1, 100)))
                for i in range(1, count)
            ]
            for _ in range(int(rng.integers(0, count))):
                a, b = rng.choice(count, 2, replace=False)
                resistors.append((names[a], names[b], float(rng.uniform(0.1, 100))))
            resistors += [("n.x0", "n.x1", 5.0)]
            nodes = [names[int(i)] for i in rng.choice(count, 3)]
            index = {n: i for i, n in enumerate(names)}
            laplacian = np.zeros((count, count))
            for a, b, ohms in resistors[:-1]:
                i, j = index[a], index[b]
                laplacian[[i, j], [i, j]] += 1 / ohms
                laplacian[[i, j], [j, i]] -= 1 / ohms
            inverse = np.linalg.pinv(laplacian)
            at = [index[n] for n in nodes]
            diagonal = inverse[at, at]
            expected = (
                diagonal[:, None] + diagonal[None, :] - 2 * inverse[np.ix_(at, at)]
            )
            np.testing.assert_allclose(
                mirror._resistances("n", resistors, nodes), expected, atol=1e-9
            )

    def test_a_large_network(self) -> None:
        """A ladder of 20000 rungs, as large as the networks of an extracted
        net with a resistor per contact: each side's rails are 1 ohm per
        step, and the rungs between them 2 ohms, so from the rails' ends
        the ladder's resistance is known."""
        steps = 20000
        resistors = [(f"n.a{i}", f"n.a{i + 1}", 1.0) for i in range(steps)]
        resistors += [(f"n.b{i}", f"n.b{i + 1}", 1.0) for i in range(steps)]
        resistors += [(f"n.a{i}", f"n.b{i}", 2.0) for i in range(steps + 1)]
        nodes = ["n.a0", f"n.a{steps}", "n.b0"]
        resistances = mirror._resistances("n", resistors, nodes)
        # Between a0 and b0, a rung in parallel with the rest of the
        # ladder through two rail steps: r = 2 || (1 + r + 1), whose root
        # is sqrt(5) - 1 (the far end is too far to matter).
        r = math.sqrt(5) - 1
        self.assertAlmostEqual(resistances[0, 2], r, places=9)
        # Between the ends of one rail: half the current along each rail
        # (N / 2 ohms), and the other half's difference between the rails,
        # which enters and leaves the ladder's ends (r / 2 at each).
        self.assertAlmostEqual(resistances[0, 1], steps / 2 + r / 2, places=6)


class SymmetryReportTest(unittest.TestCase):
    def test_nets_without_a_mirror_image(self) -> None:
        """The report and its summary list the nets that the matched pairs
        give no mirror image."""
        pdk = pdk_lib.load("gf180mcuD")
        ota = _ota(pdk)
        report = check.symmetry_report(
            pdk, _ota_netlist(ota, tail_ohms=20), ota.package
        )
        self.assertEqual(list(report.unmirrored), ["out", "x"])
        self.assertEqual((report.compared, len(report.mismatches)), (3, 1))
        self.assertEqual(
            check.symmetry_summary(report).splitlines(),
            [
                f"Symmetry of {ota.name} on gf180mcuD: 1 of 3 parasitics differ "
                "from their mirror images'",
                "Not compared as mirror images by the matched pairs, which give "
                "them none: out, x",
                "  resistance on tail between M1.s and M5.d: 10 ohm, but resistance "
                "on tail between M2.s and M5.d: 20 ohm",
            ],
        )


if __name__ == "__main__":
    unittest.main()
