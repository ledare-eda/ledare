# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Writes lu_references.rs, the references that measuring_tests.rs holds the
crate's LU to as base's solving_test.py held the solve: within 1e-7 of the
largest of SciPy's solution, or no farther from the exact one than SciPy's
is; and within 1e-7 of the largest of the exact one, where it holds. Of a
negative conductance, a chain of conductances alternating 1e-12 and 1e12 S
and a grid whose conductances span 24 decades, SciPy's potentials; of the
grid, its exact potentials, and of grids of 3 and 8 decades, SciPy's and
the exact edge currents: by `fractions`, whose rationals grow past a test's
minute in Rust's, unoptimized. Each is of nodes 1 on, node 0 at 0 V, for an
ampere into each in turn, a column each, as `_base_and_exact` of base's
solving_test.py solved them.

The grids' conductances are the file's own: drawn once, on x86, as base's
test drew them (each constant's doc says how), and read back from the file
each time that this writes it, as NumPy's powers round as its CPU dispatches
them (x86's without AVX-512 drew 28 of the 120 a unit in the last place
apart, and Apple silicon's up to 1.35e-16 of a grid's largest; Sol's review
of commit eb8107bf0). The exact references follow from them, the same on every CPU.
SciPy's solutions are the writing machine's, as an LU's last digits are its
BLAS's (OpenBLAS's Nehalem kernel solved the chain a relative 1.0 apart).
record_lu_references_test.py holds the file to what this writes of its own
conductances and solutions, byte for byte, and each solution but the
chain's near the exact one; measuring_tests.rs, which holds the crate's LU
to the chain's, is that one's guard.

Run it by hand, with Bazel's Python and the lockfile's NumPy and SciPy, whose
versions it writes at the file's head:

    bazel run //ledare/signoff/electromigration:record_lu_references -- \\
        "$PWD/ledare/signoff/electromigration/lu_references.rs"
"""

from __future__ import annotations

import argparse
import ast
import platform
import re
from collections.abc import Mapping, Sequence
from fractions import Fraction
from pathlib import Path

import numpy as np
import scipy
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

# The grid's side, in nodes.
SIDE = 5

# The decades of the grids whose edge currents the file holds, beside the
# grid of 24.
DECADES = (3, 8)

# A network: its nodes, node 0 at 0 V, its edges and their conductances.
Network = tuple[int, Sequence[tuple[int, int]], Sequence[float]]

# Rows of doubles, a column of a solution each.
Rows = list[list[float]]


def grid(side: int) -> list[tuple[int, int]]:
    """The edges of a grid of `side` by `side` nodes, its rows' first, then
    its columns', as base's test listed them."""
    across = [
        (r * side + c, r * side + c + 1) for r in range(side) for c in range(side - 1)
    ]
    down = [
        (r * side + c, (r + 1) * side + c) for r in range(side - 1) for c in range(side)
    ]
    return across + down


def conductances(recorded: str) -> dict[str, list[float]]:
    """The grids' conductances that lu_references.rs's text `recorded`
    holds, by their constants' names."""
    found = constants(recorded)
    return {
        name: row(found[name])
        for name in ["GRID_CONDUCTANCES"]
        + [f"GRID_{decades}_CONDUCTANCES" for decades in DECADES]
    }


def constants(recorded: str) -> dict[str, list[float] | Rows]:
    """Each Rust constant of lu_references.rs's text `recorded`, an array or
    an array of arrays of doubles, by its name."""
    return {
        name: ast.literal_eval(body)
        for name, body in re.findall(r"pub const (\w+):[^=]*= (.*?);\n", recorded, re.S)
    }


def row(values: list[float] | Rows) -> list[float]:
    """`values`, a constant of one row of doubles."""
    found = [v for v in values if isinstance(v, float)]
    assert len(found) == len(values), "a row of doubles"
    return found


def rows(values: list[float] | Rows) -> Rows:
    """`values`, a constant of rows of doubles."""
    found = [v for v in values if isinstance(v, list)]
    assert len(found) == len(values), "rows of doubles"
    return found


def potentials(given: Mapping[str, Sequence[float]]) -> dict[str, Network]:
    """The networks whose potentials the file holds SciPy's of, by their
    constants' names: the negative conductance, the alternating chain and
    the grid of 24 decades, its conductances `given`'s."""
    return {
        "NEGATIVE_SCIPY": (4, [(0, 1), (1, 2), (2, 3), (1, 3)], [1.0, 2.0, 3.0, -0.5]),
        "CHAIN_SCIPY": (
            13,
            [(k, k + 1) for k in range(12)],
            [1e12 if k % 2 else 1e-12 for k in range(12)],
        ),
        "GRID_SCIPY": (SIDE * SIDE, grid(SIDE), given["GRID_CONDUCTANCES"]),
    }


def assembled(network: Network) -> Rows:
    """The dense matrix of `network`, its node 0 left out, as base assembled
    it, of doubles."""
    nodes, edges, g = network
    size = nodes - 1
    dense = [[0.0] * size for _ in range(size)]
    for (a, b), conductance in zip(edges, g):
        for i, j in ((a, b), (b, a)):
            if i:
                dense[i - 1][i - 1] += conductance
                if j:
                    dense[i - 1][j - 1] -= conductance
    return dense


def scipy_potentials(network: Network) -> Rows:
    """The potentials as base solved them, by SciPy's LU of the dense
    matrix that base assembled, a column each."""
    size = network[0] - 1
    dense = np.array(assembled(network))
    solved = sparse_linalg.splu(sparse.csc_matrix(dense)).solve(np.eye(size))
    return [[float(solved[r, c]) for r in range(size)] for c in range(size)]


def exact_potentials(network: Network) -> list[list[Fraction]]:
    """The exact potentials, by Gaussian elimination in `Fraction`s of each
    conductance's exact value, a column each, as base's test found them."""
    nodes, edges, g = network
    size = nodes - 1
    matrix = [[Fraction(0)] * size for _ in range(size)]
    for (a, b), conductance in zip(edges, g):
        for i, j in ((a, b), (b, a)):
            if i:
                matrix[i - 1][i - 1] += Fraction(float(conductance))
                if j:
                    matrix[i - 1][j - 1] -= Fraction(float(conductance))
    columns = []
    for column in range(size):
        rows = [row[:] + [Fraction(int(k == column))] for k, row in enumerate(matrix)]
        for k in range(size):
            pivot = next(r for r in range(k, size) if rows[r][k] != 0)
            rows[k], rows[pivot] = rows[pivot], rows[k]
            for r in range(size):
                if r != k and rows[r][k] != 0:
                    ratio = rows[r][k] / rows[k][k]
                    rows[r] = [x - ratio * y for x, y in zip(rows[r], rows[k])]
        columns.append([rows[r][size] / rows[r][r] for r in range(size)])
    return columns


def scipy_currents(
    edges: Sequence[tuple[int, int]],
    g: Sequence[float],
    solved: Sequence[Sequence[float]],
) -> Rows:
    """Each edge's current, from a to b, of SciPy's potentials `solved`, a
    column each, as base's test computed them."""
    found = []
    for column in solved:
        volts = [0.0, *column]
        found.append(
            [float(g[e] * (volts[a] - volts[b])) for e, (a, b) in enumerate(edges)]
        )
    return found


def exact_currents(
    edges: Sequence[tuple[int, int]],
    g: Sequence[float],
    volts: Sequence[Sequence[Fraction]],
) -> list[list[Fraction]]:
    """Each edge's exact current, from a to b, of the exact potentials
    `volts`, a column each."""
    return [
        [
            Fraction(float(g[e]))
            * ((column[a - 1] if a else 0) - (column[b - 1] if b else 0))
            for e, (a, b) in enumerate(edges)
        ]
        for column in volts
    ]


def solutions(given: Mapping[str, Sequence[float]]) -> dict[str, Rows]:
    """SciPy's solutions, by their constants' names: the potentials of the
    networks of `potentials`, and each edge's current of the grids of
    `DECADES`, of their conductances `given`'s."""
    found = {
        name: scipy_potentials(network) for name, network in potentials(given).items()
    }
    for decades in DECADES:
        g = given[f"GRID_{decades}_CONDUCTANCES"]
        network = (SIDE * SIDE, grid(SIDE), g)
        found[f"GRID_{decades}_SCIPY"] = scipy_currents(
            grid(SIDE), g, scipy_potentials(network)
        )
    return found


def rust_values(values: Sequence[float]) -> str:
    """`values` as Rust's literals, each the shortest that reads back to its
    double (Python's `repr`)."""
    return ", ".join(repr(float(v)) for v in values)


def rust_const(name: str, doc: str, rows: Sequence[Sequence[float]]) -> str:
    """A Rust constant `name`, an array of `rows`, or of one row's values
    where `rows` holds one, documented by `doc`."""
    lines = [f"/// {line}" for line in doc.splitlines()]
    lines.append("#[rustfmt::skip]")
    if len(rows) == 1:
        lines.append(
            f"pub const {name}: [f64; {len(rows[0])}] = [{rust_values(rows[0])}];"
        )
    else:
        lines.append(f"pub const {name}: [[f64; {len(rows[0])}]; {len(rows)}] = [")
        lines.extend(f"    [{rust_values(row)}]," for row in rows)
        lines.append("];")
    return "\n".join(lines)


def head() -> str:
    """The file's head, which names the versions that wrote it."""
    return (
        "// SPDX-FileCopyrightText: Lumiary AB\n"
        "// SPDX-License-Identifier: GPL-3.0-only\n\n"
        "//! The references of measuring_tests.rs's cases of the LU, written by\n"
        "//! record_lu_references.py, whose docstring says what each is and how to\n"
        "//! run it: don't edit it, write it again.\n"
        f"//! Python {platform.python_version()}, NumPy {np.__version__}, SciPy "
        f"{scipy.__version__}.\n"
    )


def text(given: Mapping[str, Sequence[float]], solved: Mapping[str, Rows]) -> str:
    """lu_references.rs's text, of the grids' conductances `given` and
    SciPy's solutions `solved`, and the exact references of `given`."""
    grid_g = given["GRID_CONDUCTANCES"]
    exact = exact_potentials((SIDE * SIDE, grid(SIDE), grid_g))
    spans = []
    for decades in DECADES:
        g = given[f"GRID_{decades}_CONDUCTANCES"]
        volts = exact_potentials((SIDE * SIDE, grid(SIDE), g))
        spans.append((decades, g, exact_currents(grid(SIDE), g, volts)))
    return (
        "\n\n".join(
            [
                head().rstrip("\n"),
                rust_const(
                    "NEGATIVE_SCIPY",
                    "The negative conductance's potentials as SciPy's LU solved them.",
                    solved["NEGATIVE_SCIPY"],
                ),
                rust_const(
                    "CHAIN_SCIPY",
                    "The alternating chain's potentials as SciPy's LU solved them.",
                    solved["CHAIN_SCIPY"],
                ),
                rust_const(
                    "GRID_CONDUCTANCES",
                    "The grid's conductances, in siemens: NumPy's `default_rng(5)`'s,\n"
                    "10 to a power uniform from -12 to 12, as base's test drew them.",
                    [list(grid_g)],
                ),
                rust_const(
                    "GRID_SCIPY",
                    "The grid's potentials as SciPy's LU solved them.",
                    solved["GRID_SCIPY"],
                ),
                rust_const(
                    "GRID_EXACT",
                    "The grid's exact potentials, each rounded to its nearest double.",
                    [[float(v) for v in column] for column in exact],
                ),
            ]
            + [
                const
                for decades, g, currents in spans
                for const in (
                    rust_const(
                        f"GRID_{decades}_CONDUCTANCES",
                        f"The conductances of a grid of {decades} decades, in siemens:\n"
                        f"NumPy's `default_rng({decades})`'s, 10 to a power uniform from\n"
                        f"-{decades / 2:g} to {decades / 2:g}, as base's test drew them.",
                        [list(g)],
                    ),
                    rust_const(
                        f"GRID_{decades}_SCIPY",
                        "Its edges' currents, from a to b, of SciPy's potentials, as\n"
                        "base's test computed them.",
                        solved[f"GRID_{decades}_SCIPY"],
                    ),
                    rust_const(
                        f"GRID_{decades}_CURRENTS",
                        "Its edges' exact currents, from a to b, each rounded to its\n"
                        "nearest double.",
                        [[float(i) for i in column] for column in currents],
                    ),
                )
            ]
        )
        + "\n"
    )


def written(recorded: str) -> str:
    """lu_references.rs's text, of the grids' conductances that its text
    `recorded` holds, solved by SciPy here."""
    given = conductances(recorded)
    return text(given, solutions(given))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "out", type=Path, help="the file to write, whose conductances it keeps"
    )
    out = parser.parse_args().out
    out.write_text(written(out.read_text()))


if __name__ == "__main__":
    main()
