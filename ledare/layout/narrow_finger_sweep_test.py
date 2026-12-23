# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Manual exhaustive 5 nm grid sweep qualification for narrow flared core
transistors on gf180mcuD:

- Ordinary (`butted=False`) 2-finger core NMOS and PMOS across every 5 nm grid
  step from 220 nm through 355 nm inclusive (28 widths x 2 polarities = 56).
- Butted (`butted=True`) 2-finger core NMOS and PMOS across every 5 nm grid
  step from 220 nm through 415 nm inclusive (40 widths x 2 polarities = 80).

Every cell is drawn through production procedural rows (`script_layout` +
`draw` + `finish`) and checked through full sign-off DRC (`drc_check`) and
Magic + Netgen LVS (`lvs_check`).

Usage: narrow_finger_sweep_test.py <pdk> <magic rlocation> <netgen rlocation>
"""

from __future__ import annotations

import os
import shutil
import sys
import tempfile
import unittest
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

from python.runfiles import runfiles

from ledare.layout import gds, placed_rows_testing
from ledare.layout.tech import Tech
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.schematic import Block, Netlist, ground, inout, inp, supply
from ledare.toolbox.drc import drc_check
from ledare.toolbox.lvs import lvs_check
from ledare.toolbox.ngspice.compile.subcircuits import subcircuits

PDK = ""
MAGIC = ""
NETGEN = ""

# Matches `tags = ["manual", "cpu:4"]` on the Bazel target.
_WORKERS = 4
_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")

_ORDINARY_WIDTHS_NM: tuple[int, ...] = tuple(range(220, 356, 5))
_BUTTED_WIDTHS_NM: tuple[int, ...] = tuple(range(220, 416, 5))


@dataclass(frozen=True)
class _Case:
    nmos: bool
    width_nm: int
    butted: bool

    @property
    def tag(self) -> str:
        kind = "n" if self.nmos else "p"
        mode = "butt" if self.butted else "ord"
        return f"sweep_{mode}_{kind}_{self.width_nm}"


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _single_device_block(pdk: pdk_lib.Pdk, case: _Case) -> Block:
    core = pdk.device_class("core")
    make = core.nmos if case.nmos else core.pmos
    device = make(w=case.width_nm * 2, l=core.min_length_nm, fingers=2)
    netlist = Netlist()
    netlist.add("M1", device, d="d", g="g", s="s", b="s")
    rail = ground("s") if case.nmos else supply("s")
    return netlist.build(case.tag, [inout("d"), inp("g"), rail])


def _single_device_script(*, butted: bool) -> str:
    butt = ", butted = True" if butted else ""
    return f"""
def layout():
    nmos = row("nmos", "M1", sd = "down"{butt})
    ground = rail("ground", net("s"))
    place_rows([nmos, ground])
    g_acc = access("nmos.g.gate.access", gate(nmos, net("g"))[0], layer = "m2", side = "up")
    d_acc = access("nmos.d.sd.access", contacts(nmos, net("d"))[0], layer = "m2", side = "down")
    for k, contact in enumerate(contacts(nmos, net("s"))):
        r = route_point("ground.rail.%d" % k, source = "ground.rail")
        name = "nmos.s.sd.strap" if k == 0 else "nmos.s.sd.strap.%d" % (k + 1)
        segment(name, contact, r, layer = "m1", direction = "down")
    g_end = route_point("ground.rail.right.end", source = "ground.rail")
    g_land = via("ground.landing", bottom = "m1", top = "m3")
    via_g = via("via.G.top+2", bottom = "m2", top = "m3")
    via_d = via("via.D.nmos+1", bottom = "m2", top = "m3")
    eg_t = boundary("edge.G.top", layer = "m3", side = "top")
    ed_t = boundary("edge.D.top", layer = "m3", side = "top")
    es_t = boundary("edge.S.top", layer = "m3", side = "top")
    eg_b = boundary("edge.G.bottom", layer = "m3", side = "bottom")
    ed_b = boundary("edge.D.bottom", layer = "m3", side = "bottom")
    es_b = boundary("edge.S.bottom", layer = "m3", side = "bottom")
    segment("rail.ground.right", g_end, g_land, layer = "m1", direction = "right", continues = True)
    segment("wire.top+2.G", via_g, g_acc.landing, layer = "m2", direction = "right")
    segment("wire.nmos+1.D", d_acc.landing, via_d, layer = "m2", direction = "right")
    wg_t = segment("wire.G.top", via_g, eg_t, layer = "m3", direction = "up")
    wd_t = segment("wire.D.top", via_d, ed_t, layer = "m3", direction = "up")
    ws_t = segment("wire.S.top", g_land, es_t, layer = "m3", direction = "up")
    wg_b = segment("wire.G.bot", eg_b, via_g, layer = "m3", direction = "up")
    wd_b = segment("wire.D.bot", ed_b, via_d, layer = "m3", direction = "up")
    ws_b = segment("wire.S.bot", es_b, g_land, layer = "m3", direction = "up")
    top_to_bottom(via_d, bound(ground), name = "order.ground.via_d")
    top_to_bottom(via_g, bound(nmos), name = "order.nmos.via_g")
    top_to_bottom(bound(nmos), via_d, name = "order.via_d.nmos")
    left_to_right(bound(ground), wd_b, name = "order.ground.wd_b")
    left_to_right(bound(nmos), wd_t, name = "order.nmos.wd_t")
    left_to_right(wd_b, g_land, layers = ["m3"], name = "order.wd_b.g_land")
    left_to_right(wd_b, ws_b, layers = ["m3"], name = "order.wd_b.ws_b")
    left_to_right(wd_b, ws_t, layers = ["m3"], name = "order.wd_b.ws_t")
    left_to_right(wd_t, ws_t, layers = ["m3"], name = "order.wd_t.ws_t")
    left_to_right(wg_b, via_d, layers = ["m3"], name = "order.wg_b.via_d")
    left_to_right(wg_b, wd_b, layers = ["m3"], name = "order.wg_b.wd_b")
    left_to_right(wg_b, wd_t, layers = ["m3"], name = "order.wg_b.wd_t")
    left_to_right(wg_t, wd_t, layers = ["m3"], name = "order.wg_t.wd_t")
    return interface(
        exports = [
            expose(port("g"), run(wg_t)),
            expose(port("d"), run(wd_t)),
            expose(port("s"), run(ws_t)),
        ],
    )
"""


def _check_one(
    case: _Case,
    pdk: pdk_lib.Pdk,
    tech: Tech,
    descriptors: Path,
    magic: Path,
    netgen: Path,
    root: Path,
    outputs: Path | None,
) -> str | None:
    """Runs production draw + finish + sign-off DRC + LVS for `case`.
    Returns an error message on failure, or `None` on clean pass."""
    case_dir = root / case.tag
    case_dir.mkdir(parents=True, exist_ok=True)
    failed = False
    try:
        block = _single_device_block(pdk, case)
        cell, _ = placed_rows_testing.draw_script(
            block,
            pdk,
            _single_device_script(butted=case.butted),
            label=f"//ledare/layout:{case.tag}",
            descriptors=descriptors,
            name=f"{case.tag}.stk.star",
        )
        # Verify the cell actually drew flared contact diffusion at this width.
        min_flared = 420 if case.butted else 360
        flared_heights = [
            s.rect.height
            for s in cell.shapes
            if s.layer == "diff" and s.net != "" and s.rect.height >= min_flared
        ]
        if not flared_heights:
            failed = True
            return (
                f"{case.tag}: expected flared diff height >= {min_flared} nm, "
                "found none"
            )
        gds_path = case_dir / f"{case.tag}.gds"
        gds.write(cell, tech, gds_path)

        drc = drc_check.drc_report(pdk, gds_path, case_dir / "drc")
        if drc.violations != 0:
            failed = True
            return f"{case.tag}: DRC failed with {drc.violations} violations: {drc}"

        reference = case_dir / f"{case.tag}_reference.spice"
        reference.write_text(subcircuits(block.package, pdk))
        lvs = lvs_check.lvs_report(
            magic,
            netgen,
            pdk,
            gds_path,
            reference,
            case_dir / "lvs",
        )
        if not (lvs.netlists_match and lvs.properties_match):
            failed = True
            return (
                f"{case.tag}: LVS failed "
                f"(netlists_match={lvs.netlists_match}, "
                f"properties_match={lvs.properties_match}): {lvs.result}"
            )
        return None
    finally:
        if failed and outputs is not None:
            dest = outputs / case.tag
            if dest.exists():
                shutil.rmtree(dest)
            shutil.copytree(case_dir, dest)
        shutil.rmtree(case_dir, ignore_errors=True)


class NarrowFingerSweepTest(unittest.TestCase):
    def test_exhaustive_5nm_grid_drc_and_lvs(self) -> None:
        pdk = pdk_testing.load(PDK)
        self.assertEqual(pdk.name, "gf180mcuD")
        tech = Tech(pdk)
        descriptors = placed_rows_testing.runfile(_CASES_DESCRIPTORS)
        magic = _runfile(MAGIC)
        netgen = _runfile(NETGEN)
        undeclared = os.environ.get("TEST_UNDECLARED_OUTPUTS_DIR")
        outputs = Path(undeclared) if undeclared else None

        cases = [
            *(_Case(nmos=True, width_nm=w, butted=False) for w in _ORDINARY_WIDTHS_NM),
            *(_Case(nmos=False, width_nm=w, butted=False) for w in _ORDINARY_WIDTHS_NM),
            *(_Case(nmos=True, width_nm=w, butted=True) for w in _BUTTED_WIDTHS_NM),
            *(_Case(nmos=False, width_nm=w, butted=True) for w in _BUTTED_WIDTHS_NM),
        ]
        self.assertEqual(len(cases), 28 * 2 + 40 * 2)

        failures: list[str] = []
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            with ThreadPoolExecutor(max_workers=_WORKERS) as pool:
                futures: list[Future[str | None]] = [
                    pool.submit(
                        _check_one,
                        case,
                        pdk,
                        tech,
                        descriptors,
                        magic,
                        netgen,
                        root,
                        outputs,
                    )
                    for case in cases
                ]
                for future in futures:
                    err = future.result()
                    if err is not None:
                        failures.append(err)

        self.assertEqual(
            failures,
            [],
            f"{len(failures)} / {len(cases)} narrow-finger sweep cells failed:\n"
            + "\n".join(failures),
        )


if __name__ == "__main__":
    PDK, MAGIC, NETGEN = sys.argv[1:4]
    del sys.argv[1:4]
    unittest.main()
