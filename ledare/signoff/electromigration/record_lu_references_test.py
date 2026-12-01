# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds lu_references.rs, the references that measuring_tests.rs reads, to
record_lu_references.py, the same on every CPU: the file byte for byte as
the writer writes it of the file's own conductances and SciPy's solutions,
so its head and the exact references, which follow from the conductances by
`fractions`; and SciPy's solutions, the writing machine's, but the
alternating chain's, by what holds of an LU's on any BLAS and NumPy's
dispatch of any CPU: each within `TOLERANCE` of the exact solution, as base
held its solve, and each of potentials of a backward error at most
`BACKWARD`.

No test here holds the chain's figures (Sol's review and re-check of
Commit eb8107bf0). SciPy's solution of it is no solution: of its matrix in doubles,
which is nonsingular, its residual reaches 1.68e7 against a right-hand side
of 1, and it is 2.8e6 of the largest exact potential from the exact
solution, so that a chain of 1e12 everywhere, of a residual of 2, is nearer
both; its backward error, 5e-25, is the 1.7e19 of its figures in the
bound's denominator. Nor does SciPy repeat it: at the pinned SciPy, on x86,
it solves the chain to the recorded bits under the default dispatch and
with NumPy's AVX-512 off, as Apple silicon's did, but OpenBLAS's Nehalem
kernel moves them by 1.0 of their largest. Their guard is measuring_tests.rs,
which holds the crate's LU to them: a chain of 1e12 everywhere fails it."""

from __future__ import annotations

import platform
import sys
import unittest
from collections.abc import Sequence
from fractions import Fraction
from pathlib import Path

from python.runfiles import runfiles

from ledare.runfiles import own_path
from ledare.signoff.electromigration import record_lu_references as lu

# How far a solution of SciPy's may be from the exact one, of the largest
# figure of the exact one, of a network's potentials or of a column of a
# grid's edge currents: Decided 8's 1e-7, which measuring_tests.rs holds the
# crate's LU to too, as base held its solve. The recorded, x86's, are GRID
# 1.25e-08, GRID_8 1.19e-11, GRID_3 9.07e-14 and NEGATIVE 3.27e-16 from it;
# Apple silicon's SciPy solved them, at 23e4042ca, GRID 1.03e-08, GRID_8
# 1.41e-11, GRID_3 7.21e-14 and NEGATIVE 3.66e-16 of their largest from
# x86's.
TOLERANCE = 1e-7

# How large an LU's backward error of a solution of potentials may be,
# |A x - e| of |A| |x| + 1 of the matrix in doubles that SciPy solved, the
# largest of a column's, which an LU keeps near its doubles' rounding
# whatever its BLAS: Decided 8's trial measured each solve's at most 3e-15
# (decisions/verification.md), and the recorded are NEGATIVE 4.04e-17 and
# GRID 2.74e-17. Of the chain's it bounds nothing, as above.
BACKWARD = 1e-14


def _recorded() -> str:
    files = runfiles.Create()
    assert files is not None
    path = files.Rlocation(own_path("ledare/signoff/electromigration/lu_references.rs"))
    assert path is not None
    return Path(path).read_text()


def _off(
    found: Sequence[Sequence[float]], exact: Sequence[Sequence[Fraction]]
) -> float:
    """The largest distance of `found` from `exact`, of the largest figure
    of `exact`, exactly."""
    largest = max(abs(v) for column in exact for v in column)
    most = max(
        abs(Fraction(v) - t)
        for column, truth in zip(found, exact, strict=True)
        for v, t in zip(column, truth, strict=True)
    )
    return float(most / largest)


def _backward(network: lu.Network, solved: lu.Rows) -> float:
    """The largest backward error of a column of `solved`, the potentials
    of an ampere into each node in turn, of the matrix in doubles that
    SciPy solved, exactly."""
    matrix = [[Fraction(v) for v in row] for row in lu.assembled(network)]
    norm = max(sum(abs(v) for v in row) for row in matrix)
    worst = Fraction(0)
    for c, column in enumerate(solved):
        x = [Fraction(v) for v in column]
        residual = max(
            abs(sum(a * v for a, v in zip(row, x, strict=True)) - (1 if i == c else 0))
            for i, row in enumerate(matrix)
        )
        worst = max(worst, residual / (norm * max(abs(v) for v in x) + 1))
    return float(worst)


class RecordedTest(unittest.TestCase):
    def test_the_file_is_what_its_writer_writes_of_it(self) -> None:
        recorded = _recorded()
        found = lu.constants(recorded)
        solved = {
            name: lu.rows(found[name]) for name in found if name.endswith("_SCIPY")
        }
        self.assertEqual(lu.text(lu.conductances(recorded), solved), recorded)

    def test_scipys_solutions_near_the_exact_ones(self) -> None:
        # The exact references as the file holds them, each rounded to its
        # double, which the test above holds to the exact ones; the chain's
        # held by no test here, as the docstring says.
        recorded = _recorded()
        found = lu.constants(recorded)
        given = lu.conductances(recorded)
        networks = lu.potentials(given)
        exact = {
            "NEGATIVE_SCIPY": lu.exact_potentials(networks["NEGATIVE_SCIPY"]),
            "GRID_SCIPY": [
                [Fraction(v) for v in column] for column in lu.rows(found["GRID_EXACT"])
            ],
        }
        self.assertEqual(sorted(networks), sorted([*exact, "CHAIN_SCIPY"]))
        for name, truth in exact.items():
            with self.subTest(name):
                solved = lu.rows(found[name])
                backward = _backward(networks[name], solved)
                off = _off(solved, truth)
                print(
                    f"{name}: backward error {backward:.3g}, {off:.3g} of the exact "
                    f"solution's largest from it, on {platform.machine()}",
                    file=sys.stderr,
                )
                self.assertLessEqual(off, TOLERANCE)
                self.assertLessEqual(backward, BACKWARD)
        for decades in lu.DECADES:
            name = f"GRID_{decades}_SCIPY"
            with self.subTest(name):
                truth = lu.rows(found[f"GRID_{decades}_CURRENTS"])
                off = max(
                    _off([column], [[Fraction(v) for v in exact]])
                    for column, exact in zip(lu.rows(found[name]), truth, strict=True)
                )
                print(
                    f"{name}: {off:.3g} of its column's exact largest from it",
                    file=sys.stderr,
                )
                self.assertLessEqual(off, TOLERANCE)


if __name__ == "__main__":
    unittest.main()
