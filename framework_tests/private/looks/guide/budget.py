# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Reads the look `budget`'s tables: how much of the StrongARM's offset
spread each group of devices makes, by isolated groups that cover every
device once, against the matched baseline, paired seed by seed."""

import sys

import numpy as np
import pyarrow.compute as pc

from ledare.spec.look.tables import open_tables

MEASURE, FIELD, FACTOR = "offsets", "offset", 3  # 3 * sigma(offsets.offset)
FULL, BASELINE, GROUPS = "full", "matched", ["input_pair", "latch", "rest"]

tables = open_tables(sys.argv[1])
calls = tables.calls.filter(pc.equal(tables.calls["measure"], MEASURE))
figures = tables.figures.filter(pc.equal(tables.figures["field"], FIELD))
# A failed call has no figures: the left join keeps its row, its value null.
rows = calls.join(figures, keys=["query", "call"], join_type="left outer")

# Each sample's figure by query, then condition index and seed; None where
# the call isn't measured or its field is absent or null.
y: dict[str, dict[tuple[int, int], float | None]] = {}
for row in rows.to_pylist():
    measured = row["status"] == "measured" and row["value"] is not None
    y.setdefault(row["query"], {})[row["index"], row["seed"]] = (
        row["value"] if measured else None
    )


def baseline(index: int, seed: int) -> float | None:
    """The matched figure at a seed, or the one sample that `seeds = [1]` kept."""
    return y[BASELINE].get((index, seed), y[BASELINE].get((index, 1)))


def share(numerator: float, denominator: float) -> str:
    return f"{numerator / denominator:7.1%}" if denominator > 0 else "undefined"


for index in sorted({index for index, _ in y[FULL]}):
    seeds = sorted(seed for i, seed in y[FULL] if i == index)
    missing = {
        query: [s for s in seeds if y[query].get((index, s)) is None]
        for query in [FULL, *GROUPS]
    }
    missing[BASELINE] = [s for s in seeds if baseline(index, s) is None]
    for query, lost in missing.items():
        if lost:
            print(f"{query}: no figure at seeds {lost}")
    # The seeds at which every query has a figure, so that every figure
    # below pairs the same samples.
    kept = [s for s in seeds if not any(s in lost for lost in missing.values())]
    print(f"condition {index}: {len(kept)} paired samples of {len(seeds)}")
    if len(kept) < 2:
        print("  too few for a spread: the budget is undefined")
        continue
    y0 = np.array([baseline(index, s) for s in kept])
    full = np.array([y[FULL][index, s] for s in kept])
    dy = {g: np.array([y[g][index, s] for s in kept]) - y0 for g in GROUPS}
    dy_full = full - y0
    residual = dy_full - sum(dy.values())

    variance = {g: np.var(dy[g], ddof=1) for g in GROUPS}
    cover = sum(variance.values())
    var_full = np.var(dy_full, ddof=1)
    print(f"  full spread {FACTOR} sigma {FACTOR * np.std(full, ddof=1) * 1e3:.2f} mV")
    print("  group        sigma    mean shift  isolated share  projection share")
    for g in GROUPS:
        projection = np.cov(dy[g], dy_full, ddof=1)[0, 1]
        print(
            f"  {g:<10} {np.sqrt(variance[g]) * 1e3:6.2f} mV {dy[g].mean() * 1e3:7.2f} mV"
            f"      {share(variance[g], cover):>9}         {share(projection, var_full):>9}"
        )
    print(
        f"  residual max {np.abs(residual).max() * 1e3:.2f} mV,"
        f" rms {np.sqrt(np.mean(residual**2)) * 1e3:.2f} mV;"
        f" sqrt of the groups' summed variances {np.sqrt(cover) * 1e3:.2f} mV"
        f" against sigma(dy_full) {np.sqrt(var_full) * 1e3:.2f} mV"
    )
