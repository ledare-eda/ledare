"""Writes lu_references.rs, the references that measuring_tests.rs holds the
crate's LU to as base's solving_test.py held the solve: within 1e-7 of the
largest of SciPy's solution, or no farther from the exact one than SciPy's
is; and within 1e-7 of the largest of the exact one, where it holds. Of a
negative conductance, a chain of conductances alternating 1e-12 and 1e12 S
and a grid whose conductances span 24 decades, SciPy's potentials; of the
grid, its exact potentials, and of grids of 3 and 8 decades, SciPy's and
the exact edge currents: by `fractions`, whose rationals grow past a test's
minute in Rust's, unoptimized, with each grid's conductances drawn as base's
test drew them. Each is of nodes 1 on, node 0 at 0 V, for an ampere into
each in turn, a column each, as `_base_and_exact` of base's solving_test.py
solved them; record_lu_references_test.py holds the file to what this
writes, byte for byte.

Run it by hand, with Bazel's Python and the lockfile's NumPy and SciPy, whose
versions it writes at the file's head:

    bazel run //ledare/signoff/electromigration:record_lu_references -- \\
        "$PWD/ledare/signoff/electromigration/lu_references.rs"
"""

from __future__ import annotations

import argparse
import platform
from collections.abc import Sequence
from fractions import Fraction
from pathlib import Path

import numpy as np
import numpy.typing as npt
import scipy
from scipy import sparse
from scipy.sparse import linalg as sparse_linalg

# The grid's side, in nodes.
SIDE = 5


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


def scipy_potentials(
    nodes: int, edges: Sequence[tuple[int, int]], g: npt.NDArray[np.float64]
) -> list[list[float]]:
    """The potentials as base solved them, by SciPy's LU of the dense
    matrix that base assembled, a column each."""
    size = nodes - 1
    dense = np.zeros((size, size))
    for (a, b), conductance in zip(edges, g):
        for i, j in ((a, b), (b, a)):
            if i:
                dense[i - 1, i - 1] += conductance
                if j:
                    dense[i - 1, j - 1] -= conductance
    solved = sparse_linalg.splu(sparse.csc_matrix(dense)).solve(np.eye(size))
    return [[float(solved[r, c]) for r in range(size)] for c in range(size)]


def exact_potentials(
    nodes: int, edges: Sequence[tuple[int, int]], g: npt.NDArray[np.float64]
) -> list[list[Fraction]]:
    """The exact potentials, by Gaussian elimination in `Fraction`s of each
    conductance's exact value, a column each, as base's test found them."""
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


def scipy_currents(
    edges: Sequence[tuple[int, int]],
    g: npt.NDArray[np.float64],
    potentials: Sequence[Sequence[float]],
) -> list[list[float]]:
    """Each edge's current, from a to b, of SciPy's `potentials`, a column
    each, as base's test computed them."""
    found = []
    for column in potentials:
        volts = [0.0, *column]
        found.append(
            [float(g[e] * (volts[a] - volts[b])) for e, (a, b) in enumerate(edges)]
        )
    return found


def written() -> str:
    """lu_references.rs's text."""
    negative_edges = [(0, 1), (1, 2), (2, 3), (1, 3)]
    negative = scipy_potentials(4, negative_edges, np.array([1.0, 2.0, 3.0, -0.5]))

    chain_edges = [(k, k + 1) for k in range(12)]
    chain_g = np.array([1e12 if k % 2 else 1e-12 for k in range(12)])
    chain = scipy_potentials(13, chain_edges, chain_g)

    edges = grid(SIDE)
    rng = np.random.default_rng(5)
    grid_g = 10.0 ** rng.uniform(-12, 12, size=len(edges))
    grid_scipy = scipy_potentials(SIDE * SIDE, edges, grid_g)
    exact = exact_potentials(SIDE * SIDE, edges, grid_g)
    # Each edge's current, from a to b, for each column, of grids of 3 and
    # 8 decades, SciPy's and exact.
    spans = []
    for decades in (3, 8):
        rng = np.random.default_rng(decades)
        g = 10.0 ** rng.uniform(-decades / 2, decades / 2, size=len(edges))
        volts = exact_potentials(SIDE * SIDE, edges, g)
        currents = [
            [
                Fraction(float(g[e]))
                * ((column[a - 1] if a else 0) - (column[b - 1] if b else 0))
                for e, (a, b) in enumerate(edges)
            ]
            for column in volts
        ]
        base = scipy_currents(edges, g, scipy_potentials(SIDE * SIDE, edges, g))
        spans.append((decades, g, base, currents))

    head = (
        "//! The references of measuring_tests.rs's cases of the LU, written by\n"
        "//! record_lu_references.py, whose docstring says what each is and how to\n"
        "//! run it: don't edit it, write it again.\n"
        f"//! Python {platform.python_version()}, NumPy {np.__version__}, SciPy "
        f"{scipy.__version__}.\n"
    )
    return (
        "\n\n".join(
            [
                head.rstrip("\n"),
                rust_const(
                    "NEGATIVE_SCIPY",
                    "The negative conductance's potentials as SciPy's LU solved them.",
                    negative,
                ),
                rust_const(
                    "CHAIN_SCIPY",
                    "The alternating chain's potentials as SciPy's LU solved them.",
                    chain,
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
                    grid_scipy,
                ),
                rust_const(
                    "GRID_EXACT",
                    "The grid's exact potentials, each rounded to its nearest double.",
                    [[float(v) for v in column] for column in exact],
                ),
            ]
            + [
                text
                for decades, g, base, currents in spans
                for text in (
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
                        base,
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


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=Path, help="the file to write")
    parser.parse_args().out.write_text(written())


if __name__ == "__main__":
    main()
