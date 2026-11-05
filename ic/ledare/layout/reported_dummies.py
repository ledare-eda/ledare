"""The dummies that a layout's cells report, read from the binary Library
that the layout's action writes, for the extraction's program (extract.py),
which so carries neither the cells' code nor the netlister that dummies.py,
where the dummies are explained, imports."""

from __future__ import annotations

from ic.ledare.circuit import circuit_pb2
from ic.ledare.layout import cell_pb2


def of_library(library: cell_pb2.Library) -> dict[str, list[circuit_pb2.Device]]:
    """The dummies that the cells of `library` report, by module, as
    `dummies.by_module` gives them."""
    return {
        cell.name: list(cell.geometry.dummies)
        for cell in library.cells
        if cell.HasField("geometry") and cell.geometry.dummies
    }
