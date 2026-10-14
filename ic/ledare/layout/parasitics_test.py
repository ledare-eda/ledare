from __future__ import annotations

import re
import unittest

from ic.ledare.layout.parasitics import ParasiticsError, spread

# A cell as Magic extracts it with resistance: net "a" is labelled, net "m#"
# is not, so its network replaces it (killnode). The substrate is vss.
_EXT = """\
scale 1000 1 1
node "a" 10 100 0 0 m1 0 0
node "m#" 10 300 10 0 m1 0 0
substrate "vss" 0 0 0 -10 m1 0 0
cap "a" "m#" 40
"""

_RES_EXT = """\
scale 1000 1 1
killnode "m#"
rnode "m.n0" 0 30 10 0 0
rnode "m.t0" 0 10 20 0 0
rnode "a" 0 5 0 0 0
rnode "a.n0" 0 15 5 0 0
resist "a" "a.n0" 12.5
resist "m.n0" "m.t0" 3.0
"""

# Magic's capacitors: "a" has its capacitance to the substrate and its
# coupling spread over its network as well; "m" has lost both.
_SPICE = """\
* NGSPICE file created from cell.ext - technology: sky130A

.subckt cell a vss
X0 m.t0 a.n0 vss vss sky130_fd_pr__nfet_01v8 w=1 l=0.15
R0 a a.n0 12.5
R1 m.n0 m.t0 3.0
C0 a vss 0.105f
C1 m.n0 vss 0.03f ; **FLOATING
C2 m.t0 vss 0.01f ; **FLOATING
C3 a.n0 vss 0.015f
C4 a m.n0 0
.ends
"""


def _capacitors(spice: str) -> dict[frozenset[str], float]:
    """The capacitors of a netlist, by pair of nodes, in attofarads."""
    capacitors: dict[frozenset[str], float] = {}
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("C"):
            match = re.fullmatch(r"([0-9.eE+-]+)f", words[3])
            assert match, line
            pair = frozenset(words[1:3])
            capacitors[pair] = capacitors.get(pair, 0.0) + float(match[1]) * 1000
    return capacitors


def _by_net(capacitors: dict[frozenset[str], float]) -> dict[frozenset[str], float]:
    totals: dict[frozenset[str], float] = {}
    for pair, attofarads in capacitors.items():
        nets = frozenset(node.split(".")[0] for node in pair)
        totals[nets] = totals.get(nets, 0.0) + attofarads
    return totals


class SpreadTest(unittest.TestCase):
    def test_nets_have_their_extracted_capacitance(self) -> None:
        totals = _by_net(_capacitors(spread(_SPICE, _EXT, _RES_EXT)))
        expected = {
            frozenset({"a", "vss"}): 100,
            frozenset({"m", "vss"}): 300,
            frozenset({"a", "m"}): 40,
        }
        self.assertEqual(totals.keys(), expected.keys())
        for nets, attofarads in expected.items():
            self.assertAlmostEqual(totals[nets], attofarads, places=3, msg=nets)

    def test_capacitance_is_spread_by_magics_shares(self) -> None:
        capacitors = _capacitors(spread(_SPICE, _EXT, _RES_EXT))
        # Magic gave a 5 and a.n0 15 of a's coupling, so they get a quarter
        # and three quarters of its capacitance to the substrate.
        self.assertAlmostEqual(capacitors[frozenset({"a", "vss"})], 25, places=3)
        self.assertAlmostEqual(capacitors[frozenset({"a.n0", "vss"})], 75, places=3)
        self.assertAlmostEqual(capacitors[frozenset({"m.n0", "vss"})], 225, places=3)
        self.assertAlmostEqual(capacitors[frozenset({"m.t0", "vss"})], 75, places=3)

    def test_coupling_goes_to_the_nearest_nodes(self) -> None:
        capacitors = _capacitors(spread(_SPICE, _EXT, _RES_EXT))
        # Both nets have two nodes; the 40 is spread over a's (the first by
        # name), each part to m's node nearest to it, m.n0.
        self.assertAlmostEqual(capacitors[frozenset({"a", "m.n0"})], 10, places=3)
        self.assertAlmostEqual(capacitors[frozenset({"a.n0", "m.n0"})], 30, places=3)
        self.assertNotIn(frozenset({"a.n0", "m.t0"}), capacitors)

    def test_other_elements_are_kept(self) -> None:
        lines = spread(_SPICE, _EXT, _RES_EXT).splitlines()
        for line in _SPICE.splitlines():
            if not line.startswith("C"):
                self.assertIn(line, lines)
        self.assertEqual(lines[-1], ".ends")

    def test_net_without_network(self) -> None:
        ext = _EXT + 'node "b" 10 50 30 0 m1 0 0\ncap "b" "m#" 8\n'
        spice = _SPICE.replace("R1 ", "X1 b m.t0 res\nR1 ")
        capacitors = _capacitors(spread(spice, ext, _RES_EXT))
        self.assertAlmostEqual(capacitors[frozenset({"b", "vss"})], 50, places=3)
        self.assertAlmostEqual(_by_net(capacitors)[frozenset({"b", "m"})], 8, places=3)
        # All of it from b, which has one node, to m's node nearest to it.
        self.assertAlmostEqual(capacitors[frozenset({"b", "m.t0"})], 8, places=3)

    def test_network_without_shares_is_spread_evenly(self) -> None:
        # Without coupling, Magic gives the nodes no share of anything.
        ext = _EXT.replace('cap "a" "m#" 40\n', "")
        res_ext = re.sub(r'(rnode "\S+" 0) \d+', r"\1 0", _RES_EXT)
        capacitors = _capacitors(spread(_SPICE, ext, res_ext))
        self.assertAlmostEqual(capacitors[frozenset({"m.n0", "vss"})], 150, places=3)
        self.assertAlmostEqual(capacitors[frozenset({"m.t0", "vss"})], 150, places=3)

    def test_cell_must_be_flat(self) -> None:
        with self.assertRaisesRegex(ParasiticsError, "not flat"):
            spread(_SPICE, _EXT + "use inv inv_0 1 0 0 0 1 0\n", _RES_EXT)

    def test_network_nodes_belong_to_nets(self) -> None:
        with self.assertRaisesRegex(ParasiticsError, "x.n0 belongs to no net"):
            spread(_SPICE, _EXT, _RES_EXT + 'rnode "x.n0" 0 1 0 0 0\n')

    def test_nodes_must_be_in_the_netlist(self) -> None:
        with self.assertRaisesRegex(ParasiticsError, "m.t0 are not in"):
            spread(_SPICE.replace("m.t0", "m.t9"), _EXT, _RES_EXT)

    def test_only_parasitic_capacitors_are_replaced(self) -> None:
        spice = _SPICE.replace("C3 a.n0 vss 0.015f", "C3 a.n0 vss mimcap w=1")
        with self.assertRaisesRegex(ParasiticsError, "not a parasitic capacitor"):
            spread(spice, _EXT, _RES_EXT)


if __name__ == "__main__":
    unittest.main()
