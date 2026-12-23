# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Dual-PDK end-to-end abutment refusal tests for checked physical interfaces:

- Exporting a continued tap-rail terminal under a distinct node name
  (`route_point("vdd_el", source = "vdd.rail", continues = True)`) without VDD
  mating offers fails abutment checks on both left and right edges, identically
  to exporting a terminal named after its source (`"vdd.rail"`).
- Wrapping a child that exports a partial `edge_part(a_pin, "top")` column and
  declaring `abut("top", "bottom")` without offering `"a"` at `"bottom"` still
  refuses the full-height backing column on the unoffered bottom edge.
"""

from __future__ import annotations

import argparse
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare import block as block_lib
from ledare import units
from ledare.layout import cell_pb2, child_cells, physical_interface_pb2
from ledare.layout.drawers import diagram_drawer, script_drawer
from ledare.layout.errors import LayoutError
from ledare.layout.stick import diagram
from ledare.pdk import testing as pdk_testing
from ledare.tests.physical_interface_authoring_test.authoring_pb2 import (
    BufParameters,
    InvParameters,
)

_LEAF_BLOCK = "//ledare/tests/physical_interface_authoring_test:mating_leaf_script"
_WRAPPER_BLOCK = (
    "//ledare/tests/physical_interface_authoring_test:mating_partial_wrapper_stick"
)
_SUBCELL_BLOCK = (
    "//ledare/tests/physical_interface_authoring_test:mating_partial_subcell_stick"
)
_CHILD_LABEL = (
    "//ledare/tests/physical_interface_authoring_test:mating_partial_leaf_stick"
)
_PDKS = ("gf180mcuD", "sky130A")

_INV_PARAMS: dict[str, InvParameters] = {
    "gf180mcuD": InvParameters(
        wn=units.um(1.0),
        wp=units.um(2.5),
        l=units.um(0.28),
    ),
    "sky130A": InvParameters(
        wn=units.um(1.3),
        wp=units.um(2.1),
        l=units.um(0.15),
    ),
}

LEAF = block_lib.load(_LEAF_BLOCK)
WRAPPER = block_lib.load(_WRAPPER_BLOCK)
SUBCELL = block_lib.load(_SUBCELL_BLOCK)


class _Files:
    """Resolved test runfiles and temp copy directory."""

    host: Path
    draw: Path
    programs: diagram.Programs
    leaf_descriptors: Path
    wrapper_descriptors: Path
    subcell_descriptors: Path
    leaf_script: Path
    wrapper_diagram: Path
    subcell_diagram: Path
    child_cells: dict[str, Path]
    child_interfaces: dict[str, Path]
    child_identities: dict[str, Path]
    copies: Path


def _runfile(rlocation: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(rlocation) if files is not None else None
    if located is None or not Path(located).exists():
        raise FileNotFoundError(f"{rlocation} is not in the runfiles")
    return Path(located)


def _write_copy(text: str, name: str) -> Path:
    path = Path(tempfile.mkdtemp(dir=_Files.copies)) / name
    path.write_text(text)
    return path


def _draw_script_refusal(script_path: Path, pdk: str) -> str:
    layout = script_drawer.ScriptLayout(
        LEAF.generator,
        diagram.Diagram(
            script_path, _Files.leaf_descriptors, (pdk,), _LEAF_BLOCK, script=True
        ),
        _Files.host,
        draw_program=_Files.draw,
    )
    try:
        layout.draw(_INV_PARAMS[pdk], pdk_testing.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"expected LayoutError on {pdk} for {script_path.name}")


def _draw_wrapper_refusal(diagram_path: Path, pdk: str) -> str:
    library = cell_pb2.Library.FromString(_Files.child_cells[pdk].read_bytes())
    iface = physical_interface_pb2.PhysicalInterface.FromString(
        _Files.child_interfaces[pdk].read_bytes()
    )
    ident = physical_interface_pb2.ExpectedInterfaceIdentity.FromString(
        _Files.child_identities[pdk].read_bytes()
    )
    children = child_cells.ChildCells(
        [
            child_cells.ChildCell.of_library(
                library,
                _CHILD_LABEL,
                field="inv",
                target_label=ident.target_label,
                physical_interface=iface,
                expected_identity=ident,
            )
        ]
    )
    layout = diagram_drawer.DiagramLayout(
        WRAPPER.generator,
        diagram.Diagram(
            diagram_path, _Files.wrapper_descriptors, (pdk,), _WRAPPER_BLOCK
        ),
        _Files.programs,
    )
    try:
        layout.draw(
            BufParameters(inv=_INV_PARAMS[pdk]), pdk_testing.load(pdk), children
        )
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"expected LayoutError on {pdk} for {diagram_path.name}")


def _draw_subcell_wrapper_refusal(diagram_path: Path, pdk: str) -> str:
    layout = diagram_drawer.DiagramLayout(
        SUBCELL.generator,
        diagram.Diagram(
            diagram_path, _Files.subcell_descriptors, _PDKS, _SUBCELL_BLOCK
        ),
        _Files.programs,
    )
    try:
        layout.draw(_INV_PARAMS[pdk], pdk_testing.load(pdk))
    except LayoutError as error:
        return str(error)
    raise AssertionError(f"expected LayoutError on {pdk} for {diagram_path.name}")


def _continued_vdd_without_offers(base_source: str, terminal_name: str) -> str:
    """Export `route_point(terminal_name, source = "vdd.rail", continues = True)` directly without VDD offers."""
    old_left = (
        "    segment(\n"
        '        "vdd_to_l",\n'
        '        route_point("vdd_el", source = "vdd.rail", continues = True),\n'
        '        boundary("vdd_bl", layer = "m1", side = "left"),\n'
        '        layer = "m1",\n'
        '        direction = "left",\n'
        "    )\n"
    )
    new_left = (
        f'    vdd_left_term = route_point("{terminal_name}", source = "vdd.rail", continues = True)\n'
        "    segment(\n"
        '        "vdd_to_l",\n'
        "        vdd_left_term,\n"
        '        boundary("vdd_bl", layer = "m1", side = "left"),\n'
        '        layer = "m1",\n'
        '        direction = "left",\n'
        "    )\n"
    )
    assert old_left in base_source, "expected vdd_to_l segment in mating_leaf_script"
    edited = base_source.replace(old_left, new_left, 1)
    exported = 'expose(port("vdd"), vdd_rail),'
    assert exported in edited
    edited = edited.replace(exported, 'expose(port("vdd"), vdd_left_term),', 1)
    assert '            continuable(port("vdd")),\n' in edited
    assert '            reaches(port("vdd"), to = ["left", "right"]),\n' in edited
    edited = edited.replace('            continuable(port("vdd")),\n', "", 1)
    edited = edited.replace(
        '            reaches(port("vdd"), to = ["left", "right"]),\n', "", 1
    )
    return edited


class AbutmentRefusalsTest(unittest.TestCase):
    def test_renamed_exported_continued_rail_terminal_fails_both_abutting_edges(
        self,
    ) -> None:
        base_source = _Files.leaf_script.read_text()
        renamed_path = _write_copy(
            _continued_vdd_without_offers(base_source, "vdd_el"),
            "renamed_vdd_terminal.stk.star",
        )
        source_named_path = _write_copy(
            _continued_vdd_without_offers(base_source, "vdd.rail"),
            "source_named_vdd_terminal.stk.star",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                renamed_err = _draw_script_refusal(renamed_path, pdk)
                source_err = _draw_script_refusal(source_named_path, pdk)
                for label, err in (
                    ("renamed", renamed_err),
                    ("source_named", source_err),
                ):
                    self.assertIn("vdd", err, f"{pdk}/{label}: {err}")
                    self.assertIn("left edge", err, f"{pdk}/{label}: {err}")
                    self.assertIn("right edge", err, f"{pdk}/{label}: {err}")
                    self.assertIn("offered mating end", err, f"{pdk}/{label}: {err}")
                # Both variants refuse the exact same set of abutting-edge shapes.
                renamed_lines = [
                    line
                    for line in renamed_err.splitlines()
                    if "abuts its neighbours" in line
                ]
                source_lines = [
                    line
                    for line in source_err.splitlines()
                    if "abuts its neighbours" in line
                ]
                self.assertEqual(
                    renamed_lines,
                    source_lines,
                    f"{pdk}: renamed terminal must fail identically to source-named terminal",
                )

    def test_forwarded_partial_column_still_refuses_unoffered_bottom_abutment(
        self,
    ) -> None:
        base_diagram = _Files.wrapper_diagram.read_text()
        assert 'abut("top"),' in base_diagram
        both_sides = _write_copy(
            base_diagram.replace('abut("top"),', 'abut("top", "bottom"),', 1),
            "partial_wrapper_abut_bottom.stk",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                err = _draw_wrapper_refusal(both_sides, pdk)
                self.assertIn("a", err, f"{pdk}: {err}")
                self.assertIn("bottom edge", err, f"{pdk}: {err}")
                self.assertIn("offered mating end", err, f"{pdk}: {err}")

    def test_forwarded_child_continued_rail_without_offer_fails_abutment(
        self,
    ) -> None:
        base_diagram = _Files.wrapper_diagram.read_text()
        assert 'abut("top"),' in base_diagram
        assert '                body := cell(part("X1")),\n' in base_diagram
        edited = base_diagram.replace(
            'abut("top"),', 'abut("left", "right"),', 1
        ).replace(
            '                body := cell(part("X1")),\n',
            "                body := cell(\n"
            '                    part("X1"),\n'
            "                    above = [\n"
            "                        t_vdd := track(\n"
            "                            wire(\n"
            '                                net("vdd"),\n'
            "                                contacts(body, continues = True),\n"
            '                                layer = "m1",\n'
            '                                to = ["left", "right"],\n'
            "                            ),\n"
            "                        ),\n"
            "                    ],\n"
            "                ),\n",
            1,
        )
        path = _write_copy(edited, "forwarded_child_cont_vdd_no_offer.stk")
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                err = _draw_wrapper_refusal(path, pdk)
                self.assertIn("vdd", err, f"{pdk}: {err}")
                self.assertIn("left edge", err, f"{pdk}: {err}")
                self.assertIn("right edge", err, f"{pdk}: {err}")
                self.assertIn("offered mating end", err, f"{pdk}: {err}")

    def test_private_subcell_forwarded_continued_rail_without_offer_fails_abutment(
        self,
    ) -> None:
        base_diagram = _Files.subcell_diagram.read_text()
        target_abut = '        guarantees = [\n            abut("top"),\n'
        target_body = "                body := cell(leaf_part()),\n"
        assert target_abut in base_diagram
        assert target_body in base_diagram
        edited = base_diagram.replace(
            target_abut,
            '        guarantees = [\n            abut("left", "right"),\n',
            1,
        ).replace(
            target_body,
            "                body := cell(\n"
            "                    leaf_part(),\n"
            "                    above = [\n"
            "                        t_vdd := track(\n"
            "                            wire(\n"
            '                                net("vdd"),\n'
            "                                contacts(body, continues = True),\n"
            '                                layer = "m1",\n'
            '                                to = ["left", "right"],\n'
            "                            ),\n"
            "                        ),\n"
            "                    ],\n"
            "                ),\n",
            1,
        )
        path = _write_copy(edited, "private_subcell_cont_vdd_no_offer.stk")
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                err = _draw_subcell_wrapper_refusal(path, pdk)
                self.assertIn("vdd", err, f"{pdk}: {err}")
                self.assertIn("left edge", err, f"{pdk}: {err}")
                self.assertIn("right edge", err, f"{pdk}: {err}")
                self.assertIn("offered mating end", err, f"{pdk}: {err}")

    def test_procedural_when_keyword_is_refused(self) -> None:
        base_source = _Files.leaf_script.read_text()
        assert "    return interface(\n" in base_source
        with_when = _write_copy(
            base_source.replace(
                "    return interface(\n",
                '    reaches("vdd", to = "top", when = False)\n    return interface(\n',
                1,
            ),
            "reaches_with_when.stk.star",
        )
        for pdk in _PDKS:
            with self.subTest(pdk=pdk):
                err = _draw_script_refusal(with_when, pdk)
                self.assertIn("when", err, f"{pdk}: {err}")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", required=True)
    parser.add_argument("--draw", required=True)
    parser.add_argument("--stick-declarations", required=True)
    parser.add_argument("--stick-expand", required=True)
    parser.add_argument("--pdk-descriptors", required=True)
    parser.add_argument("--leaf-descriptors", required=True)
    parser.add_argument("--wrapper-descriptors", required=True)
    parser.add_argument("--subcell-descriptors", required=True)
    parser.add_argument("--leaf-script", required=True)
    parser.add_argument("--wrapper-diagram", required=True)
    parser.add_argument("--subcell-diagram", required=True)
    for pdk in _PDKS:
        parser.add_argument(f"--child-cells-{pdk}", required=True)
        parser.add_argument(f"--child-interface-{pdk}", required=True)
        parser.add_argument(f"--child-identity-{pdk}", required=True)
    parsed, rest = parser.parse_known_args()
    _Files.host = _runfile(parsed.host)
    _Files.draw = _runfile(parsed.draw)
    _Files.programs = diagram.Programs(
        declarations=_runfile(parsed.stick_declarations),
        expand=_runfile(parsed.stick_expand),
        pdk_descriptors=_runfile(parsed.pdk_descriptors),
        draw=_Files.draw,
    )
    _Files.leaf_descriptors = _runfile(parsed.leaf_descriptors)
    _Files.wrapper_descriptors = _runfile(parsed.wrapper_descriptors)
    _Files.subcell_descriptors = _runfile(parsed.subcell_descriptors)
    _Files.leaf_script = _runfile(parsed.leaf_script)
    _Files.wrapper_diagram = _runfile(parsed.wrapper_diagram)
    _Files.subcell_diagram = _runfile(parsed.subcell_diagram)
    _Files.child_cells = {
        pdk: _runfile(getattr(parsed, f"child_cells_{pdk}")) for pdk in _PDKS
    }
    _Files.child_interfaces = {
        pdk: _runfile(getattr(parsed, f"child_interface_{pdk}")) for pdk in _PDKS
    }
    _Files.child_identities = {
        pdk: _runfile(getattr(parsed, f"child_identity_{pdk}")) for pdk in _PDKS
    }
    with tempfile.TemporaryDirectory() as copies:
        _Files.copies = Path(copies)
        unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
