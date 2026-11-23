"""Tests floating.py: the floating nodes taken out of a netlist leave the
Schur complement of its capacitance matrix, exactly."""

from __future__ import annotations

import random
import unittest

import numpy as np

from ledare.circuit import external_spice
from ledare.circuit.external_spice import Spice
from ledare.layout import floating


def _netlist(caps: dict[tuple[str, str], float], used: list[str]) -> Spice:
    """A subcircuit whose pins are `used`, with `caps` in femtofarads,
    parsed."""
    lines = [f".subckt t {' '.join(used)}"]
    lines += [
        f"C{k} {a} {b} {c}f" for k, ((a, b), c) in enumerate(sorted(caps.items()))
    ]
    text = "\n".join([*lines, ".ends", ""])
    return external_spice.parse("t", text, external_spice.vocabulary(None))


def _values(spice: Spice) -> dict[tuple[str, ...], float]:
    """The capacitance of each capacitor of `spice`, in femtofarads, by its
    nodes, sorted."""
    return {
        tuple(sorted(card.nodes)): external_spice.number(card.value, -15)
        for card in spice.cards
    }


def _matrix(spice: Spice, nodes: list[str]) -> np.ndarray:
    """The capacitance (Maxwell) matrix of the capacitors in `spice` among
    `nodes`, the first of which is the reference, left out."""
    index = {n: k for k, n in enumerate(nodes)}
    m = np.zeros((len(nodes), len(nodes)))
    for card in spice.cards:
        a, b = (index[node] for node in card.nodes)
        value = external_spice.number(card.value, -15)
        m[a, a] += value
        m[b, b] += value
        m[a, b] -= value
        m[b, a] -= value
    return m[1:, 1:]


class EliminateTest(unittest.TestCase):
    def test_one_floating_node(self) -> None:
        """A node between a and b, with capacitance to the substrate, adds
        C_af·C_bf/ΣC_f between each two of its neighbours."""
        spice = _netlist(
            {("a", "f"): 2.0, ("b", "f"): 2.0, ("f", "vss"): 1.0}, ["a", "b", "vss"]
        )
        out, taken = floating.eliminate(spice)
        self.assertEqual(taken, floating.Taken(1, 3))
        values = _values(out)
        self.assertAlmostEqual(values[("a", "b")], 0.8)
        self.assertAlmostEqual(values[("a", "vss")], 0.4)
        self.assertAlmostEqual(values[("b", "vss")], 0.4)
        self.assertNotIn("f", [node for card in out.cards for node in card.nodes])
        # The added capacitors' cards, after the last capacitor, as written.
        self.assertEqual(
            out.lines()[-4:-1], ["Cf0 a b 0.8f", "Cf1 a vss 0.4f", "Cf2 b vss 0.4f"]
        )

    def test_kept_lines_keep_their_names(self) -> None:
        """A capacitor between kept nodes keeps its line and its name, with
        what the floating node adds to its value."""
        spice = _netlist(
            {("a", "b"): 1.0, ("a", "f"): 1.0, ("b", "f"): 1.0}, ["a", "b"]
        )
        out, _ = floating.eliminate(spice)
        self.assertEqual(out.text(), ".subckt t a b\nC0 a b 1.5f\n.ends\n")

    def test_none_floating(self) -> None:
        spice = _netlist({("a", "b"): 1.0}, ["a", "b"])
        self.assertEqual(floating.eliminate(spice), (spice, floating.Taken(0, 0)))

    def test_kept_names(self) -> None:
        """A node named to keep, as the substrate's where no pin is,
        stays."""
        spice = _netlist({("a", "sub"): 1.0}, ["a"])
        out, taken = floating.eliminate(spice, kept={"sub"})
        self.assertEqual(taken.nodes, 0)
        self.assertEqual(out, spice)

    def test_schur_complement(self) -> None:
        """Random networks, floating nodes coupled to each other too: what
        is left is the Schur complement of the floating nodes, to within
        rounding."""
        rng = random.Random(1)
        for case in range(20):
            with self.subTest(case=case):
                kept = ["vss", *(f"n{k}" for k in range(rng.randint(2, 6)))]
                free = [f"f{k}" for k in range(rng.randint(1, 30))]
                nodes = kept + free
                caps: dict[tuple[str, str], float] = {}
                for k, a in enumerate(nodes):
                    for b in nodes[k + 1 :]:
                        if rng.random() < 0.3:
                            caps[(a, b)] = rng.uniform(0.001, 5.0)
                for f in free:
                    caps[(f, "vss")] = caps.get((f, "vss"), 0.0) + rng.uniform(
                        0.01, 1.0
                    )
                spice = _netlist(caps, kept)
                out, taken = floating.eliminate(spice)
                self.assertEqual(taken.nodes, len(free))
                full = _matrix(spice, nodes)
                k = len(kept) - 1
                a, b = full[:k, :k], full[:k, k:]
                c, d = full[k:, :k], full[k:, k:]
                schur = a - b @ np.linalg.solve(d, c)
                np.testing.assert_allclose(
                    _matrix(out, kept), schur, rtol=1e-6, atol=1e-9
                )


class LeastTest(unittest.TestCase):
    """A capacitance under 1e-21 F, which Magic's writer writes as 0, the
    reduction writes as 0 too, its card kept: so that its output stays
    within the grammar that reads Magic's, and every node that a card joins
    stays joined."""

    def test_a_long_chain_reduces_and_reads_again(self) -> None:
        # 125 floating nodes in a chain from a to b, 1 fF between each two
        # and 100 fF from each to vss: a's coupling to b through them,
        # about 1e-251 fF, which two digits of exponent can't write, is
        # written 0; what is written reads again as the grammar reads
        # Magic's.
        chain = ["a", *(f"f{k}" for k in range(125)), "b"]
        caps = {(x, y): 1.0 for x, y in zip(chain, chain[1:])}
        caps |= {(f, "vss"): 100.0 for f in chain[1:-1]}
        out, taken = floating.eliminate(_netlist(caps, ["a", "b", "vss"]))
        self.assertEqual(taken, floating.Taken(125, 3))
        again = external_spice.parse("t", out.text(), external_spice.vocabulary(None))
        values = _values(again)
        self.assertEqual(sorted(values), [("a", "b"), ("a", "vss"), ("b", "vss")])
        self.assertEqual(values[("a", "b")], 0.0)
        self.assertGreater(values[("a", "vss")], 0.5)

    def test_two_least_capacitors_in_series(self) -> None:
        # 1e-6 fF from a to a floating node and from it to b, the least
        # that Magic writes: what they leave between a and b, 5e-7 fF, is
        # under it, and written 0, its card kept, so that a and b, the
        # pins, stay joined, as the extraction's check of the pins reads
        # them.
        out, taken = floating.eliminate(
            _netlist({("a", "f"): 0.000001, ("f", "b"): 0.000001}, ["a", "b"])
        )
        self.assertEqual(taken, floating.Taken(1, 1))
        self.assertIn("Cf0 a b 0", out.lines())
        again = external_spice.parse("t", out.text(), external_spice.vocabulary(None))
        self.assertEqual(
            {node for card in again.cards for node in card.nodes}, {"a", "b"}
        )

    def test_the_least_is_kept(self) -> None:
        # One floating node between a and b, 0.001 fF to each, and to vss
        # 0.6666 fF, adds 1.4956e-6 fF between a and b, just above 1e-21 F,
        # which is written; to vss 1.5 fF, 6.66e-7 fF, just under it, which
        # is written 0.
        for shunt, kept in ((0.6666, True), (1.5, False)):
            with self.subTest(shunt=shunt):
                spice = _netlist(
                    {("a", "f"): 0.001, ("b", "f"): 0.001, ("f", "vss"): shunt},
                    ["a", "b", "vss"],
                )
                out, _ = floating.eliminate(spice)
                values = _values(out)
                # To the nine digits that the reduction writes.
                expected = 0.001**2 / (0.002 + shunt) if kept else 0.0
                self.assertAlmostEqual(
                    values[("a", "b")], expected, delta=1e-8 * expected
                )

    def test_magics_zero_stays_zero(self) -> None:
        # A card that Magic wrote as 0, to which less than 1e-21 F is added,
        # is written 0, as Magic wrote it.
        text = ".subckt t a b vss\nC0 a b 0\nC1 a f 0.001f\nC2 b f 0.001f\n"
        text += "C3 f vss 1.5f\n.ends\n"
        spice = external_spice.parse("t", text, external_spice.vocabulary(None))
        out, _ = floating.eliminate(spice)
        self.assertIn("C0 a b 0", out.lines())


if __name__ == "__main__":
    unittest.main()
