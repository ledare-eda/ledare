"""Where the capacitor array's unit capacitors go: a common-centroid
assignment of the units to the cells of a grid."""

from __future__ import annotations

import math

# A grid of cells, row 0 at the bottom, each the name of the capacitor whose
# unit is in it, or "" for an empty cell.
Grid = list[list[str]]


def shape(units: int) -> tuple[int, int]:
    """The rows and columns of the grid for `units` unit capacitors: both
    odd, so that a cell is at the centre, as square as that allows with one
    cell more than the units, for the empty mirror image of the dummy's."""
    cells = units + 1
    rows = max(1, int(math.isqrt(cells)))
    rows -= 1 - rows % 2
    columns = -(-cells // rows)
    columns += 1 - columns % 2
    return rows, columns


def common_centroid(bits: int) -> Grid:
    """The units of a binary-weighted array of `bits` bits, capacitors C0
    (one unit), C1 (two), ... and the dummy LSB CD (one), on a grid whose
    every capacitor but the dummy has its centroid at the grid's centre.

    C0 is in the centre cell; the other capacitors have pairs of cells that
    are mirror images through the centre. The pairs are dealt out from the
    centre outwards, each to the capacitor furthest behind its share, so
    that every capacitor has units near the centre and near the edges in
    proportion to its size. The dummy and the empty cells take the corners,
    which are furthest out; the dummy only adds to the total, so its place
    doesn't change the bits' ratios.
    """
    if bits < 1:
        raise ValueError(f"an array needs at least one bit, not {bits}")
    rows, columns = shape(2**bits)
    centre = (rows // 2, columns // 2)
    grid: Grid = [["" for _ in range(columns)] for _ in range(rows)]
    grid[centre[0]][centre[1]] = "C0"

    def mirror(cell: tuple[int, int]) -> tuple[int, int]:
        return rows - 1 - cell[0], columns - 1 - cell[1]

    def order(cell: tuple[int, int]) -> tuple[int, bool, float]:
        """Rings from the centre out (by distance from the nearest edge),
        and round each ring, with the corners last."""
        r, c = cell
        ring = min(r, rows - 1 - r, c, columns - 1 - c)
        corner = r in (0, rows - 1) and c in (0, columns - 1)
        return -ring, corner, math.atan2(r - centre[0], c - centre[1])

    cells = sorted(
        (
            (r, c)
            for r in range(rows)
            for c in range(columns)
            if (r, c) < mirror((r, c))
        ),
        key=order,
    )
    # The pairs of each capacitor but C0, and the dummy's, which the
    # outermost pair holds with an empty cell.
    pairs = {f"C{k}": 2 ** (k - 1) for k in range(1, bits)}
    total = sum(pairs.values())
    dealt = dict.fromkeys(pairs, 0)
    for index, cell in enumerate(cells[:total]):
        name = max(pairs, key=lambda n: (index + 1) * pairs[n] / total - dealt[n])
        dealt[name] += 1
        for r, c in (cell, mirror(cell)):
            grid[r][c] = name
    r, c = cells[-1]
    grid[r][c] = "CD"
    return grid
