"""Tests floating.py: the floating nodes taken out of a netlist leave the
Schur complement of its capacitance matrix, exactly."""

from __future__ import annotations

import random
import unittest

import numpy as np

from ic.ledare.circuit import external_spice
from ic.ledare.circuit.external_spice import Spice
from ic.ledare.layout import floating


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


if __name__ == "__main__":
    unittest.main()
