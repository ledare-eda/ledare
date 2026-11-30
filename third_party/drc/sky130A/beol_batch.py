# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Spatial batches for the small, independent BEOL deck fixtures only."""

from __future__ import annotations

import datetime
import math
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

import gdstk

from third_party.drc import report_pb2


@dataclass
class Batch:
    owners: dict[str, int]
    size: int

    def counts(self, report: report_pb2.Report) -> Counter[tuple[int, str, str]]:
        """Count markers once, requiring every place to name the same case.

        Deep reports use cell-local coordinates, so their cell identity wins.
        Only markers in the batch top use the separated top-coordinate windows.
        Never guess an owner from the nearest window or silently drop a marker.
        """
        result: Counter[tuple[int, str, str]] = Counter()
        for deck in report.decks:
            for rule in deck.rules:
                for violation in rule.violations:
                    indices = set()
                    for place in violation.places:
                        if place.cell in self.owners:
                            indices.add(self.owners[place.cell])
                        elif place.cell == "fixture" and place.HasField("bounds_nm"):
                            box = place.bounds_nm
                            matches = [
                                index
                                for index in range(self.size)
                                if 100_000 * index - 20_000
                                <= box.x0
                                <= box.x1
                                <= 100_000 * index + 20_000
                                and -20_000 <= box.y0 <= box.y1 <= 20_000
                            ]
                            if len(matches) != 1:
                                raise AssertionError(
                                    f"Unattributed {rule.name}: {place}"
                                )
                            indices.add(matches[0])
                        else:
                            raise AssertionError(f"Unattributed {rule.name}: {place}")
                    if len(indices) != 1:
                        raise AssertionError(
                            f"Cross-case or empty {rule.name} marker: {violation}"
                        )
                    result[(indices.pop(), deck.configuration.id, rule.name)] += 1
        return result


def write(
    path: Path,
    cells: list[gdstk.Cell],
    *,
    rotation: int = 90,
    mirror: bool = True,
) -> Batch:
    """Keep hierarchy and the caller's original fixture orientation.

    Individual fixtures used a 90-degree mirrored reference; the five existing
    spacing groups used untransformed polygons and pass rotation=0, mirror=False.

    Each case occupies +/-20 um about a 100 um pitch, leaving at least 60 um
    between cases, well beyond these fixtures' sub-um corner/huge-metal reaches.
    This is not a physical-library batcher: reject larger cells and active masks.
    No DIFF/TAP means no gate, diode or substrate connection can join antenna
    nodes across cases. Callers retain their original deck configurations.
    """
    if not cells:
        raise ValueError("An empty BEOL batch checks no fixtures")
    library = gdstk.Library(unit=1e-6, precision=1e-9)
    top = library.new_cell("fixture")
    owners = {}
    for index, cell in enumerate(cells):
        originals = [cell]
        for child in sorted(cell.dependencies(True), key=lambda child: child.name):
            if not isinstance(child, gdstk.Cell):
                raise ValueError("BEOL batches require decoded child cells")
            originals.append(child)
        copies = {
            original: original.copy(f"case_{index}_{serial}", deep_copy=True)
            for serial, original in enumerate(originals)
        }
        for copy in copies.values():
            for reference in copy.references:
                reference.cell = copies[reference.cell]
            if any(p.layer == 65 for p in copy.polygons):
                raise ValueError(
                    "BEOL batches exclude active masks and antenna fixtures"
                )
            if copy.paths:
                raise ValueError("BEOL batches require polygon fixtures")
            owners[copy.name] = index
            library.add(copy)
        reference = gdstk.Reference(
            copies[cell], rotation=math.radians(rotation), x_reflection=mirror
        )
        bounds = reference.bounding_box()
        if bounds is None or any(abs(float(v)) > 20 for point in bounds for v in point):
            raise ValueError(
                "BEOL fixture must fit inside +/-20 um after transformation"
            )
        reference.origin = (100 * index, 0)
        top.add(reference)
    library.write_gds(str(path), timestamp=datetime.datetime(2000, 1, 1))
    return Batch(owners, len(cells))
