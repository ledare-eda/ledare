# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""PDK lowering contract test for third_party/ngspice/klu_refine.patch.

Reads each PDK's compiled `ledare.Pdk` descriptor and its simulator's
configuration (`ledare.Simulation`), instantiates every drawable
cell declared in `device_classes`, `resistor_classes`, `capacitor_classes`
(including `extracted_cell`), and `diode_classes` against Ledare's simulation
model copy (`models_root`), and runs ngspice under `.options klu
klu_refine=apply klu_refine_debug`.

Fails if ngspice's lowering of any drawable PDK cell instantiates a device type
outside `klu_refine.patch`'s examined 14-device allowlist (`scope=off` emitted),
or if the operating point triggers a fallback or aborts.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import pdk as pdk_lib
from ledare.pdk import pdk_pb2, section_files, testing
from ledare.toolbox.ngspice import simulation as simulation_lib
from ledare.toolbox.ngspice import simulation_pb2
from ledare.toolbox.spice import card_format_pb2

_KV_RE = re.compile(r"([a-zA-Z0-9_]+)=([^\s]+)")
_ABORT_RE = re.compile(r"simulation\(s\)\s+aborted", re.IGNORECASE)
_PDK_NAMES: tuple[str, ...] = ("gf180mcuD", "sky130A")


def _parse_klu_refine_lines(stderr: str) -> list[dict[str, str]]:
    records: list[dict[str, str]] = []
    for line in stderr.splitlines():
        stripped = line.strip()
        if not stripped.startswith("klu_refine:"):
            continue
        body = stripped[len("klu_refine:") :].strip()
        records.append({k: v for k, v in _KV_RE.findall(body)})
    return records


def _declared_drawable_cells(descriptor: pdk_pb2.Pdk) -> set[str]:
    cells: set[str] = set()
    for dc in descriptor.device_classes:
        if dc.nmos.cell:
            cells.add(dc.nmos.cell)
        if dc.pmos.cell:
            cells.add(dc.pmos.cell)
    for rc in descriptor.resistor_classes:
        if rc.cell:
            cells.add(rc.cell)
    for cc in descriptor.capacitor_classes:
        if cc.cell:
            cells.add(cc.cell)
        if cc.extracted_cell:
            cells.add(cc.extracted_cell)
    for dd in descriptor.diode_classes:
        if dd.cell:
            cells.add(dd.cell)
    return cells


def _format_length(nm: int, unit_m: float) -> str:
    return f"{(nm * 1e-9) / unit_m:.12g}"


def _build_drawable_cells_deck(
    descriptor: pdk_pb2.Pdk,
    sim: simulation_pb2.Simulation,
    cards: card_format_pb2.CardFormat,
    models_root: Path,
) -> tuple[str, set[str]]:
    unit_m = cards.length_unit_m or 1.0
    lines: list[str] = [
        f"* All drawable cells of {descriptor.name} under klu_refine=apply",
        ".options klu klu_refine=apply klu_refine_debug",
    ]
    for inc in sim.includes:
        lines.append(f'.include "{models_root / inc}"')
    for lib in sim.always:
        lines.append(
            f'.include "{models_root / section_files.section_file(lib.file, lib.section)}"'
        )
    for lib in sim.diodes:
        lines.append(
            f'.include "{models_root / section_files.section_file(lib.file, lib.section)}"'
        )

    tt_corner = next((c for c in sim.corners if c.name == "tt"), None)
    assert tt_corner is not None, f"{descriptor.name}: missing tt corner"
    for lib in tt_corner.libs:
        lines.append(
            f'.include "{models_root / section_files.section_file(lib.file, lib.section)}"'
        )
    tt_passive = next((p for p in tt_corner.passive_corners if p.name == "tt"), None)
    assert tt_passive is not None, f"{descriptor.name}: missing tt passive corner"
    for lib in tt_passive.libs:
        lines.append(
            f'.include "{models_root / section_files.section_file(lib.file, lib.section)}"'
        )

    lines.extend(
        [
            "Vdd vdd 0 1.2",
            "Vgate vg 0 0.6",
        ]
    )

    instantiated: set[str] = set()
    idx = 0
    mos_prefix = (
        "X" if cards.mosfet_form == card_format_pb2.CardFormat.SUBCIRCUIT else "M"
    )
    for dc in descriptor.device_classes:
        for polarity, cell_msg in (("n", dc.nmos), ("p", dc.pmos)):
            if not cell_msg.cell:
                continue
            idx += 1
            w = _format_length(cell_msg.min_finger_width_nm, unit_m)
            l = _format_length(cell_msg.min_length_nm, unit_m)
            d_node = f"nd_{idx}"
            if polarity == "n":
                lines.append(f"Rb_{idx} vdd {d_node} 10k")
                lines.append(
                    f"{mos_prefix}m{idx} {d_node} vg 0 0 {cell_msg.cell} w={w} l={l}"
                )
            else:
                lines.append(f"Rb_{idx} {d_node} 0 10k")
                lines.append(
                    f"{mos_prefix}m{idx} {d_node} vg vdd vdd {cell_msg.cell} w={w} l={l}"
                )
            instantiated.add(cell_msg.cell)

    for rc in descriptor.resistor_classes:
        if not rc.cell:
            continue
        idx += 1
        params: list[str] = []
        if rc.spice.width:
            w_nm = rc.fixed_width_nm or rc.min_width_nm
            params.append(f"{rc.spice.width}={_format_length(w_nm, unit_m)}")
        if rc.spice.length:
            params.append(
                f"{rc.spice.length}={_format_length(rc.min_length_nm, unit_m)}"
            )
        r_node = f"nr_{idx}"
        lines.append(f"Rb_{idx} vdd {r_node} 10k")
        lines.append(f"Xr{idx} {r_node} 0 0 {rc.cell} {' '.join(params)}")
        instantiated.add(rc.cell)

    for cc in descriptor.capacitor_classes:
        for cell_name in (c for c in (cc.cell, cc.extracted_cell) if c):
            idx += 1
            params = []
            if cc.spice.width:
                params.append(
                    f"{cc.spice.width}={_format_length(cc.min_width_nm, unit_m)}"
                )
            if cc.spice.length:
                params.append(
                    f"{cc.spice.length}={_format_length(cc.min_length_nm, unit_m)}"
                )
            c_node = f"nc_{idx}"
            lines.append(f"Rb_{idx} vdd {c_node} 10k")
            lines.append(f"Xc{idx} {c_node} 0 {cell_name} {' '.join(params)}")
            instantiated.add(cell_name)

    for dd in descriptor.diode_classes:
        if not dd.cell:
            continue
        idx += 1
        area_val = (dd.min_width_nm * dd.min_length_nm * 1e-18) / (unit_m * unit_m)
        perim_val = (2 * (dd.min_width_nm + dd.min_length_nm) * 1e-9) / unit_m
        d_prefix = "X" if dd.spice.subcircuit else "D"
        d_node = f"ndio_{idx}"
        lines.append(f"Rb_{idx} vdd {d_node} 10k")
        lines.append(
            f"{d_prefix}d{idx} 0 {d_node} {dd.cell} "
            f"{dd.spice.area}={area_val:.12g} {dd.spice.perimeter}={perim_val:.12g}"
        )
        instantiated.add(dd.cell)

    lines.extend(
        [
            ".control",
            "op",
            "quit",
            ".endc",
            ".end",
            "",
        ]
    )
    return "\n".join(lines), instantiated


class KluRefineLoweringTest(unittest.TestCase):
    def test_all_drawable_pdk_cells_lower_within_klu_refine_scope(self) -> None:
        rf = runfiles.Create()
        assert rf is not None
        ngspice = rf.Rlocation(os.environ["NGSPICE_RLOCATION"])
        assert ngspice is not None

        for variant in _PDK_NAMES:
            with self.subTest(pdk=variant):
                loaded = testing.load(variant)
                descriptor = loaded.descriptor
                simulation = simulation_lib.simulation_of(loaded)
                models_root = pdk_lib.models_root(loaded)

                deck, instantiated = _build_drawable_cells_deck(
                    descriptor,
                    simulation,
                    simulation_lib.cards_of(loaded),
                    models_root,
                )
                expected_cells = _declared_drawable_cells(descriptor)
                self.assertTrue(expected_cells, f"{variant}: empty drawable cell set")
                self.assertEqual(
                    instantiated,
                    expected_cells,
                    f"{variant}: instantiated cells mismatch descriptor",
                )

                with tempfile.TemporaryDirectory() as temporary:
                    workdir = Path(temporary)
                    if simulation.spiceinit:
                        (workdir / ".spiceinit").write_text(
                            "\n".join(simulation.spiceinit) + "\n"
                        )
                    (workdir / "deck.cir").write_text(deck)
                    ran = subprocess.run(
                        [ngspice, "-b", "deck.cir"],
                        cwd=workdir,
                        env={
                            **rf.EnvVars(),
                            "HOME": str(workdir),
                            "PATH": "/usr/bin:/bin",
                        },
                        capture_output=True,
                        text=True,
                        check=False,
                    )

                self.assertEqual(
                    ran.returncode,
                    0,
                    f"{variant} rc={ran.returncode}:\n{ran.stdout}\n{ran.stderr}",
                )
                self.assertIsNone(
                    _ABORT_RE.search(ran.stdout + ran.stderr),
                    f"{variant} aborted:\n{ran.stdout}\n{ran.stderr}",
                )
                records = _parse_klu_refine_lines(ran.stderr)
                self.assertTrue(
                    records,
                    f"{variant}: expected klu_refine debug line in stderr:\n{ran.stderr}",
                )
                scope_off = [r for r in records if r.get("scope") == "off"]
                self.assertEqual(
                    scope_off,
                    [],
                    f"{variant}: drawable PDK cell lowered to off-list device: {scope_off}\n"
                    f"instantiated={sorted(instantiated)}",
                )
                op_recs = [r for r in records if r.get("mode") == "op"]
                self.assertEqual(len(op_recs), 1, f"{variant}: {ran.stderr}")
                self.assertEqual(op_recs[0].get("status"), "ok", ran.stderr)
                self.assertEqual(op_recs[0].get("kcl"), "off", ran.stderr)
                self.assertEqual(int(op_recs[0]["fb_sing"]), 0, ran.stderr)
                self.assertEqual(int(op_recs[0]["fb_nonfin"]), 0, ran.stderr)


if __name__ == "__main__":
    if len(sys.argv) > 1:
        _PDK_NAMES = tuple(sys.argv[1:])
        sys.argv = [sys.argv[0]]
    unittest.main()
