"""The fixture of the records that rows of cells keep of the blocks that they
place (rows/matched.rs; placed.proto's `Rows.matched_groups` and
`Rows.placed_channels`): testdata/matched.txtpb's cells and
matched_circuit.txtpb's modules, and host's rows placed of them, as the
rows' tests and the lowering's request tests read them.

host's rows, from the top down: XP, mirrored and turned a quarter, its
inputs and its drains each on one net of host's; XA, wrap, whose XP stands
one level down; and sub, turned a half, a subcell whose own drawing
flattened its subcell core, which draws XS, its inputs and drains tied as
XP's are, beside sub's own MOSFET MH."""

from __future__ import annotations

from collections.abc import Sequence
from pathlib import Path

from google.protobuf import text_format

from ledare.circuit import circuit_pb2
from ledare.layout import cell_pb2
from ledare.layout.rows import inputs, native, placement_pb2
from ledare.layout.stick.frontend import part_pb2
from ledare.layout.tech import Tech

_TESTDATA = Path(__file__).parent / "testdata"


def library(pdk: str, top: str, names: Sequence[str]) -> cell_pb2.Library:
    """testdata/matched.txtpb's cells ``names``, the Library of ``top``, on
    ``pdk``."""
    found = text_format.Parse(
        (_TESTDATA / "matched.txtpb").read_text(), cell_pb2.Library()
    )
    kept = [c for c in found.cells if c.name in names]
    del found.cells[:]
    found.cells.extend(kept)
    found.pdk, found.top = pdk, top
    return found


def package() -> circuit_pb2.Package:
    """testdata/matched_circuit.txtpb's modules: pair, parallel, wrap and
    host."""
    return text_format.Parse(
        (_TESTDATA / "matched_circuit.txtpb").read_text(), circuit_pb2.Package()
    )


def libraries(pdk: str) -> dict[str, cell_pb2.Library]:
    """The Libraries that the blocks' own layouts drew, on ``pdk``, by the
    module that each lays out: pair's and wrap's."""
    return {
        "pair": library(pdk, "pair", ["pair"]),
        "wrap": library(pdk, "wrap", ["wrap", "pair"]),
    }


def subcell(pdk: str) -> placement_pb2.Subcell:
    """host's subcell sub, which owns MH and XS through its own subcell
    core, and the cells that its own drawing drew, on ``pdk``."""
    return placement_pb2.Subcell(
        part=part_pb2.Part(
            name="sub",
            devices=["MH"],
            instances=["XS"],
            ports=["hd", "hg", "sp", "sx", "vss"],
            subcells=["core"],
        ),
        cells=library(pdk, "host/sub", ["host/sub", "pair"]),
    )


def rows() -> tuple[native.Native, ...]:
    """host's rows of cells, from the top down: r1, r2 and r3."""
    return (
        native.instances("XP", name="r1", mirrored=["XP"], turned={"XP": 90}),
        native.instances("XA", name="r2"),
        native.instances("sub", name="r3", turned={"sub": 180}),
    )


def placed(tech: Tech) -> native.NativeRows:
    """host's rows placed on ``tech``, as `place_rows` places them."""
    modules = package()
    (host,) = [m for m in modules.modules if m.name == "host"]
    return inputs.place(
        tech,
        host,
        (),
        rows=rows(),
        cells=list(libraries(tech.pdk.name).values()),
        children=inputs.modules(modules, host),
        subcells=[subcell(tech.pdk.name)],
    )
