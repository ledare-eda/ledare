"""The lowering's rows of Ledare's cases on Stick (`lowered.rows_of`). The
requests, stated-back and program-path checks (`RequestsTest`,
`StatedBackTest`, `PathsTest`) moved to
`ledare/layout/draw/lowering_cases/stick_requests_tests.rs`;
routing/lowering's requests_test holds the requests on graphs and rows of
its own, with the checks that both share (request_checks.py).

Each case's rows are declared by `stick_declarations` and placed directly
through `rows/inputs.py` (`rows_inputs.place`) without Python `Layout`,
`case_drawing`, or `diagram.place`/`draw`.

Usage: requests_test.py --diagram=<rlocation> ... --descriptors=<rlocation>
    --stick-declarations=<rlocation> --stick-expand=<rlocation>
    --stick-check=<rlocation> --pdk-descriptors=<rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

from ledare.layout.drawers import diagram_drawer
from ledare.layout.routing.lowering import request_checks
from ledare.layout.rows import from_message
from ledare.layout.rows import inputs as rows_inputs
from ledare.layout.rows.declarations_pb2 import Declarations
from ledare.layout.rows.native import NativeRows
from ledare.layout.statements_messages import statement_of_message
from ledare.layout.statements_pb2 import Statements
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.tech import Tech


def _native(family: str, name: str, pdk_name: str) -> NativeRows:
    """The case ``name`` of ``family`` on ``pdk_name`` placed directly
    through `rows/inputs.py` from `stick_declarations`'s declarations and
    statements, matching `diagram_drawer.placed_rows` byte for byte."""
    fixture = fixture_goldens.case(family, name)
    pdk = fixture.pdk(pdk_name)
    parameters = fixture.on(pdk_name)
    block = fixture.block(pdk_name)
    programs = fixture_goldens.programs()
    stick = fixture.stick()
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        variant = diagram.variant_files(
            block, pdk, parameters, work, fixture.schematic.name
        )
        declared_path = work / "declarations.binpb"
        statements_path = work / "statements.binpb"
        diagram.declarations(programs, stick, variant, declared_path, statements_path)
        placed = diagram_drawer.placed_rows(
            stick, variant, declared_path, statements_path, work / "rows.binpb", None
        )
        declared = from_message.declared(
            Declarations.FromString(declared_path.read_bytes())
        )
        statements = Statements.FromString(statements_path.read_bytes())
    stated = [statement_of_message(m) for m in statements.statements]
    tech = rows_inputs.with_least_rows(Tech(pdk), stated)
    native = rows_inputs.place(
        tech,
        block.module,
        stated,
        rows=declared.rows,
        frames=declared.frames,
        gaps=declared.gaps,
        align=declared.align,
        meets=declared.meets,
        fill_groups=declared.fill_groups,
    )
    assert native.placed is not None
    assert native.placed.rows.SerializeToString(
        deterministic=True
    ) == placed.rows.SerializeToString(deterministic=True)
    return native


class RowsOfTest(request_checks.RowsOfChecks):
    """The lowering's rows (`lowered.rows_of`) on the cases' placements: the
    frames' top, the widths' square, the resistors' pair and the
    capacitors' over."""

    def natives(self) -> dict[str, NativeRows]:
        return {
            name: _native(family, case, "gf180mcuD")
            for name, family, case in (
                ("top", "frames", "top gaps=auto"),
                ("square", "widths", "square"),
                ("resistors", "resistors", "pair"),
                ("capacitors", "capacitors", "over"),
            )
        }


if __name__ == "__main__":
    rest = fixture_goldens.configured(sys.argv[1:])
    unittest.main(argv=[sys.argv[0], *rest])
