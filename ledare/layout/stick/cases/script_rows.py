"""A procedural layout of rows alone, placed on a test's layout as the
drawing step's script mode places a block's rows: for the tests of Ledare's
passives, whose rows no diagram states, such as rows of capacitor units and
passive rows turned by a dict. It is a target apart from case_drawing, so that
a test that places only a diagram's rows doesn't carry the procedural
layouts' host."""

from __future__ import annotations

import dataclasses
import tempfile
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout.layout import Layout, NativeRows
from ledare.layout.procedural import script_layout
from ledare.layout.stick import diagram
from ledare.layout.stick.cases import fixture_goldens
from ledare.layout.stick.cases.cases_pb2 import CaseParameters

_HOST = "_main/ledare/layout/procedural/script_layout"


def rows(
    layout: Layout,
    name: str,
    text: str,
    parameters: CaseParameters | None = None,
    label: str | None = None,
) -> NativeRows:
    """The rows that the procedural layout `text`, named `name`, a
    `.stk.star` script of rows alone (`place_rows`, and statements of rows
    such as `exclude_fill`), declares for `layout`'s schematic at
    `parameters`, the cases' own (cases.proto), placed on `layout` as the
    drawing step's script mode places them (`script_layout.placed`), its
    statements stated, and nothing routed or finished, as
    `case_drawing.rows` places a diagram's. The host evaluates the script
    and declares the rows. Its errors name `label`, by default the cases'
    package's."""
    if not name.endswith(".stk.star"):
        raise ValueError(f"{name}: a script's name ends in .stk.star")
    given = parameters if parameters is not None else CaseParameters()
    schematic = layout.schematic
    label = label or f"{fixture_goldens.PACKAGE}:{name.removesuffix('.stk.star')}"
    with tempfile.TemporaryDirectory() as directory:
        work = Path(directory)
        path = work / name
        path.write_text(text)
        script = dataclasses.replace(
            fixture_goldens.stick(name, label, path), script=True
        )
        variant = diagram.variant_files(
            schematic, layout.pdk, given, work, schematic.name
        )
        written = script_layout.evaluated(_host(), script, variant, work).read()
        return script_layout.placed(
            layout, given, written.declarations, written.statements, label
        )


def _host() -> Path:
    """The procedural layouts' host's program, `script_layout`, from the
    runfiles, where this target's data puts it."""
    files = runfiles.Create()
    located = files.Rlocation(_HOST) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{_HOST} is not in the runfiles")
    return Path(located)
