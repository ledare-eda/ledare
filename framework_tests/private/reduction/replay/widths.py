# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Check a sizing choice across the reports of a fixed width sweep."""

import math
import sys
from collections import Counter
from collections.abc import Sequence
from itertools import batched, combinations, groupby

from google.protobuf import text_format

from framework_tests.private.reduction.replay import compare
from ledare.spec.measurement_pb2 import Measurement
from ledare.spec.spec_report_pb2 import SpecReport


def _fraction(m: Measurement) -> float:
    """Signed distance to a one-sided limit in units of the review scale."""
    lo, hi = compare._bounds(m)
    assert not math.isnan(lo) and not math.isnan(hi)
    assert math.isfinite(lo) != math.isfinite(hi)
    assert math.isfinite(m.value)
    margin = min(m.value - lo, hi - m.value)
    assert (margin >= 0) == m.passed
    scale = max(abs(v) for v in (m.value, lo, hi) if math.isfinite(v))
    return margin / scale if scale else 0.0


def _order(x: float, y: float) -> int:
    return (x > y) - (x < y)


def _reported(m: Measurement) -> float:
    assert not m.no_relative_margin and math.isfinite(m.relative_margin)
    return m.relative_margin


def _read(name: str, pdk: str, extracted: bool) -> SpecReport:
    report = SpecReport()
    text_format.Parse(compare._path(name).read_text(), report)
    assert report.pdk == pdk and not report.errors
    assert report.netlist == (
        SpecReport.EXTRACTED if extracted else SpecReport.SCHEMATIC
    )
    assert report.HasField("lvs") == extracted
    return report


def _readings(report: SpecReport) -> dict[tuple[str, str, bytes], Measurement]:
    result: dict[tuple[str, str, bytes], Measurement] = {}
    for m in report.measurements:
        key = (m.test, m.label, m.condition.SerializeToString(deterministic=True))
        assert key not in result, key
        result[key] = m
    return result


def _sweep(pdk: str, cases: Sequence[tuple[str, ...]]) -> None:
    print(pdk)
    totals: Counter[str] = Counter()
    grid: list[tuple[int, float, float, float, float]] = []
    blocks: set[str] = set()
    changes: dict[tuple[str, str], float] = {}
    first: dict[str, int] = {}
    for _, size, full, trial, schematic in cases:
        width = int(size)
        assert not grid or width > grid[-1][0]
        ref, reduced = (_read(path, pdk, True) for path in (full, trial))
        before = _read(schematic, pdk, False)
        assert ref.block == reduced.block == before.block
        assert ref.module == reduced.module and ref.lvs == reduced.lvs
        assert ref.block and ref.block not in blocks
        blocks.add(ref.block)
        x, y, z = map(_readings, (ref, reduced, before))
        assert len(x) == 201 and x.keys() == y.keys()
        assert len(z) == 200 and z.keys() == {k for k in x if k[1] != "area"}
        for k, a in x.items():
            b = y[k]
            assert a.unit == b.unit and a.limit == b.limit and a.passed == b.passed, k
            assert a.quantity == b.quantity and a.typed_unit == b.typed_unit, k
            identity = (a.label, a.unit)
            changes[identity] = max(changes.get(identity, 0.0), abs(a.value - b.value))
            totals["checks"] += 1
            totals["failed"] += int(not a.passed)
            totals["close"] += int(abs(_fraction(b)) <= 0.001)
            if k in z:
                c = z[k]
                assert a.unit == c.unit and a.limit == c.limit
                assert a.quantity == c.quantity and a.typed_unit == c.typed_unit
                totals["schematic false pass"] += int(c.passed and not a.passed)
                totals["schematic false fail"] += int(a.passed and not c.passed)
        for label, rows in [("full", x), ("reduced", y), ("schematic", z)]:
            if all(m.passed for m in rows.values()):
                first.setdefault(label, width)
        a, b = (min(rows.values(), key=_fraction) for rows in (x, y))
        u, v = (min(map(_reported, rows.values())) for rows in (x, y))
        grid.append((width, _fraction(a), _fraction(b), u, v))
        print(
            width,
            "nm, worst margins in ppm",
            a.label,
            _fraction(a) * 1e6,
            b.label,
            _fraction(b) * 1e6,
        )
    assert len(grid) == 17 and "full" in first
    assert first["full"] == first["reduced"] and first["full"] != grid[0][0]
    for (i, a1, b1, u1, v1), (j, a2, b2, u2, v2) in combinations(grid, 2):
        assert _order(a1, a2) == _order(b1, b2), (i, j)
        assert _order(u1, u2) == _order(v1, v2), (i, j, "reported margin")
        totals["rankings"] += 1
    for (label, unit), delta in sorted(changes.items()):
        print(label, "maximum absolute error", delta, unit)
    print(dict(totals), "first passing widths in nm", first)


if __name__ == "__main__":
    groups = [
        (pdk, list(g))
        for pdk, g in groupby(batched(sys.argv[1:], 5), key=lambda t: t[0])
    ]
    assert len(groups) == 2 and groups[0][0] != groups[1][0]
    for pdk, cases in groups:
        _sweep(pdk, cases)
