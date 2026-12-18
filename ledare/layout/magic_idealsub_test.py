# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Tests for Magic's opt-in ideal global-substrate extraction
(`extresist idealsub on`, third_party/magic/extresist_idealsub.patch).

Covers geometric invariance (bounding-box / M5 dot independence, mirror
symmetry under asymmetric bounding boxes, equidistant taps, child vs. parent
integration) and electrical preservation (metal IR drop between separate vss
rails, tap contact resistance, multi-island exported vss, capacitance
conservation, n-well untouched, ndiode / poly resistor / butted tap
connectivity, determinism, and tap-free fallback) on each PDK.

Usage: magic_idealsub_test.py <pdk> <magic rlocation>
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

import gdstk
import numpy as np
from python.runfiles import runfiles

from ledare import units
from ledare.circuit import cards as cards_lib
from ledare.layout import gds, magic_testing, placed_rows_testing
from ledare.layout.cell import Cell
from ledare.layout.tech import Tech
from ledare.parameters_pb2 import NoParameters
from ledare.pdk import pdk as pdk_lib
from ledare.pdk import testing as pdk_testing
from ledare.runfiles import own_path
from ledare.schematic.procedural.testing import schematic_script
from ledare.schematic.schematic import Block, Netlist, ground, inout, inp

PDK = ""
MAGIC = ""

_CASES_DESCRIPTORS = own_path("ledare/layout/stick/cases/cases_descriptors.binpb")
_M1_SHEET_OHMS = {"gf180mcuD": 0.090, "sky130A": 0.125}
_M1_BIAS_NM = {"gf180mcuD": 0, "sky130A": -39}


def _runfile(path: str) -> Path:
    files = runfiles.Create()
    located = files.Rlocation(path) if files is not None else None
    assert located is not None, path
    return Path(located)


def _net(node: str) -> str:
    """Base net name of an extresist subnode (`vss.t3` -> `vss`)."""
    return node.split(".", 1)[0]


def _capacitances(spice: str) -> dict[frozenset[str], float]:
    """Total capacitances between base nets in an extracted SPICE netlist (fF)."""
    caps: dict[frozenset[str], float] = {}
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("C"):
            ff = cards_lib.number(words[3], -15)
            pair = frozenset(_net(n) for n in words[1:3])
            caps[pair] = caps.get(pair, 0.0) + ff
    return caps


def _resistors(spice: str) -> list[tuple[str, str, float]]:
    """Extracted parasitic resistors `(n1, n2, ohms)` from SPICE."""
    out_r: list[tuple[str, str, float]] = []
    for line in spice.splitlines():
        words = line.split()
        if words and words[0].startswith("R"):
            out_r.append((words[1], words[2], float(words[3])))
    return out_r


def _resistance_between(spice: str, a: str, b: str) -> float:
    """Exact two-port DC resistance between `a` and `b` in their net's network.

    Zero-ohm resistors (as emitted by `extresist reference on` on 0 mOhm/sq
    layers such as SKY130 `psd`) contract their endpoints before solving.
    """
    if a == b:
        return 0.0
    base = _net(a)
    resistors = [
        r for r in _resistors(spice) if _net(r[0]) == base and _net(r[1]) == base
    ]
    parent: dict[str, str] = {}

    def find(x: str) -> str:
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    for p, q, ohms in resistors:
        find(p)
        find(q)
        if ohms == 0.0:
            rp, rq = find(p), find(q)
            if rp != rq:
                parent[rp] = rq

    ra, rb = find(a), find(b)
    if ra == rb:
        return 0.0
    nodes = sorted({find(n) for n in parent})
    assert ra in nodes and rb in nodes, (a, b, nodes)
    index = {node: k for k, node in enumerate(nodes)}
    g = np.zeros((len(nodes), len(nodes)))
    for p, q, ohms in resistors:
        if ohms == 0.0:
            continue
        i, j = index[find(p)], index[find(q)]
        if i == j:
            continue
        g[i, i] += 1.0 / ohms
        g[j, j] += 1.0 / ohms
        g[i, j] -= 1.0 / ohms
        g[j, i] -= 1.0 / ohms
    current = np.zeros(len(nodes))
    current[index[ra]] = 1.0
    keep = [k for k in range(len(nodes)) if k != index[rb]]
    voltages = np.linalg.solve(g[np.ix_(keep, keep)], current[keep])
    return float(voltages[keep.index(index[ra])])


def _mosfet_bulks(spice: str, *, cell_substr: str) -> list[tuple[str, str]]:
    """`(card_name, bulk_node)` for MOSFET cards whose cell name contains `cell_substr`."""
    bulks: list[tuple[str, str]] = []
    for line in spice.splitlines():
        words = line.split()
        if not words or not words[0].startswith("X"):
            continue
        # Xname d g s b cell params...
        if len(words) >= 6 and cell_substr in words[5].lower():
            bulks.append((words[0], words[4]))
    return bulks


def _resistor_bodies(
    spice: str, *, cell_substr: str
) -> list[tuple[str, str, str, str]]:
    """`(card_name, a_node, b_node, body_node)` for 3-terminal resistor cards."""
    found: list[tuple[str, str, str, str]] = []
    for line in spice.splitlines():
        words = line.split()
        if not words or not words[0].startswith("X"):
            continue
        if len(words) >= 5 and cell_substr in words[4].lower():
            found.append((words[0], words[1], words[2], words[3]))
    return found


def _diode_cards(spice: str, *, cell_substr: str) -> list[tuple[str, str, str]]:
    """`(card_name, n1, n2)` for diode cards matching `cell_substr`."""
    found: list[tuple[str, str, str]] = []
    for line in spice.splitlines():
        words = line.split()
        if not words or words[0][0] not in ("X", "D"):
            continue
        if len(words) >= 4 and cell_substr in words[3].lower():
            found.append((words[0], words[1], words[2]))
    return found


def _extract_raw(
    magic: Path,
    pdk: pdk_lib.Pdk,
    gds_path: Path,
    workdir: Path,
    *,
    idealsub: bool | None,
    reference: bool = False,
    lumped: bool = False,
) -> tuple[str, str, str]:
    """Run batch Magic extraction; return `(spice_text, res_ext_text, magic_log)`."""
    netlist = workdir / "out.spice"
    idealsub_cmd = (
        ""
        if idealsub is None
        else f"extresist idealsub {'on' if idealsub else 'off'}\n"
    )
    ref_cmd = "extresist reference on\n" if reference else ""
    heads_cmds = "".join(
        f"extresist modelheads {magic_testing.tcl_string(c.cell)}\n"
        for c in pdk.descriptor.resistor_classes
        if c.heads_in_model
    )
    if lumped:
        script = (
            magic_testing.load_top_cell(gds_path)
            + f"""
extract do capacitance
extract do coupling
extract do resistance
extract all
ext2spice extresist off
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {magic_testing.tcl_string(str(netlist))}
"""
        )
    else:
        script = (
            magic_testing.load_top_cell(gds_path)
            + f"""
extract do capacitance
extract do coupling
extract do resistance
extresist threshold 0
extresist mindelay 0
extresist prune 1e-3
extresist minres 1
{idealsub_cmd}{ref_cmd}{heads_cmds}extract all
ext2spice extresist on
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o {magic_testing.tcl_string(str(netlist))}
"""
        )
    lines = magic_testing.run_magic(magic, pdk, script, workdir, parasitics=True)
    cell = magic_testing.loaded_cell(lines, gds_path)
    res_ext_path = workdir / f"{cell}.res.ext"
    res_ext = res_ext_path.read_text() if res_ext_path.exists() else ""
    log = (workdir / "magic.log").read_text()
    return netlist.read_text(), res_ext, log


def _draw(block: Block, pdk: pdk_lib.Pdk, script: str, name: str) -> Cell:
    cell, _ = placed_rows_testing.draw_script(
        block,
        pdk,
        script,
        label=f"//ledare/layout:magic_idealsub_{name}",
        descriptors=placed_rows_testing.runfile(_CASES_DESCRIPTORS),
        name=f"{name}.stk.star",
    )
    return cell


def _add_m5_dot(src_gds: Path, dst_gds: Path, pdk: pdk_lib.Pdk, dx_um: float) -> None:
    """Copy `src_gds` and add a floating 1x1 um m5 square `dx_um` past top-right."""
    lib = gdstk.read_gds(str(src_gds))
    tops = lib.top_level()
    assert len(tops) == 1 and isinstance(tops[0], gdstk.Cell)
    top = tops[0]
    bbox = top.bounding_box()
    assert bbox is not None
    (_, _), (x1, y1) = bbox
    layers = {layer.name: layer.gds for layer in pdk.descriptor.layout.layers}
    m5 = layers["m5"]
    top.add(
        gdstk.rectangle(
            (x1 + dx_um, y1 + dx_um),
            (x1 + dx_um + 1.0, y1 + dx_um + 1.0),
            layer=m5.layer,
            datatype=m5.datatype,
        )
    )
    lib.write_gds(str(dst_gds))


def _vss_res_ext_lines(res_ext: str, net_name: str) -> list[str]:
    """Filter `.res.ext` records belonging to `net_name`."""
    prefix = f'"{net_name}'
    return [
        line
        for line in res_ext.splitlines()
        if any(tok.startswith(prefix) for tok in line.split())
    ]


class MagicIdealSubTest(unittest.TestCase):
    def setUp(self) -> None:
        self.pdk = pdk_testing.load(PDK)
        self.tech = Tech(self.pdk)
        self.magic = _runfile(MAGIC)
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def _assert_clean_log(self, log: str) -> None:
        for bad in (
            "Error:",
            "Missing substrate connection",
            "Missing terminal connection",
            "Missing gate connection",
            "Orphaned node",
            "not visited",
        ):
            self.assertNotIn(bad, log, log)

    def _pair_gds(self, name: str = "pair") -> Path:
        """Symmetric 4-NMOS row over a single vss tap rail."""
        gen = schematic_script(
            name,
            """
            ports([
                inout("d1"), inout("d2"), inout("d3"), inout("d4"),
                inp("g1"), inp("g2"), inp("g3"), inp("g4"),
                inout("s1"), inout("s2"), inout("s3"), inout("s4"),
                ground("vss"),
            ])
            nmos("M1", "core", d = "d1", g = "g1", s = "s1", b = "vss", w = 2000, l = 500, fingers = 1)
            nmos("M2", "core", d = "d2", g = "g2", s = "s2", b = "vss", w = 2000, l = 500, fingers = 1)
            nmos("M3", "core", d = "d3", g = "g3", s = "s3", b = "vss", w = 2000, l = 500, fingers = 1)
            nmos("M4", "core", d = "d4", g = "g4", s = "s4", b = "vss", w = 2000, l = 500, fingers = 1)
            """,
            module=__name__,
        )
        block = gen(NoParameters(), self.pdk)
        script = """
def layout():
    place_rows([row("nmos", "M1 M2 M3 M4", sd = "down"), rail("ground", "vss")])
    export("vss", terminal("vss_pin", source = "ground.rail"))
    for k in range(1, 5):
        export("d%d" % k, contacts("nmos", "d%d" % k)[0])
        export("s%d" % k, contacts("nmos", "s%d" % k)[0])
        export("g%d" % k, gate("nmos", "g%d" % k)[0])
"""
        cell = _draw(block, self.pdk, script, name)
        path = self.root / f"{name}.gds"
        gds.write(cell, self.tech, path)
        return path

    def _cmos_gds(self, name: str = "cmos") -> Path:
        """CMOS cell with NMOS over pwell (vss) and PMOS over nwell (vdd)."""
        gen = schematic_script(
            name,
            """
            ports([inp("an"), out("yn"), inp("ap"), out("yp"), supply("vdd"), ground("vss")])
            nmos("MN", "core", d = "yn", g = "an", s = "vss", b = "vss", w = 2000, l = 500, fingers = 2)
            pmos("MP", "core", d = "yp", g = "ap", s = "vdd", b = "vdd", w = 2000, l = 500, fingers = 2)
            """,
            module=__name__,
        )
        block = gen(NoParameters(), self.pdk)
        script = """
def layout():
    place_rows([
        rail("supply", "vdd"),
        row("pmos", "MP", sd = "up"),
        row("nmos", "MN", sd = "down"),
        rail("ground", "vss"),
    ])
    for k, pin in enumerate(contacts("nmos", "vss")):
        segment("ns.%d" % k, pin, terminal("gr.%d" % k, source = "ground.rail"), layer = "m1", direction = "down")
    for k, pin in enumerate(contacts("pmos", "vdd")):
        segment("ps.%d" % k, pin, terminal("sr.%d" % k, source = "supply.rail"), layer = "m1", direction = "up")
    export("vss", terminal("vss_pin", source = "ground.rail"))
    export("vdd", terminal("vdd_pin", source = "supply.rail"))
    export("an", gate("nmos", "an")[0])
    export("ap", gate("pmos", "ap")[0])
    export("yn", contacts("nmos", "yn")[0])
    export("yp", contacts("pmos", "yp")[0])
"""
        cell = _draw(block, self.pdk, script, name)
        path = self.root / f"{name}.gds"
        gds.write(cell, self.tech, path)
        return path

    def test_default_off_matches_explicit_off(self) -> None:
        """Default behavior (flag omitted) is byte-identical to `idealsub off`."""
        path = self._cmos_gds("default_off")
        sp_def, ext_def, _ = _extract_raw(
            self.magic, self.pdk, path, self.root / "def", idealsub=None
        )
        sp_off, ext_off, _ = _extract_raw(
            self.magic, self.pdk, path, self.root / "off", idealsub=False
        )
        self.assertEqual(ext_def, ext_off)
        self.assertEqual(sp_def, sp_off)

    def test_bbox_invariance_with_m5_dot(self) -> None:
        """Adding an unrelated M5 dot 40 um away changes body R with idealsub off,
        but leaves every NMOS body resistance identical with idealsub on."""
        base = self._pair_gds("bbox_base")
        wide = self.root / "bbox_wide.gds"
        _add_m5_dot(base, wide, self.pdk, dx_um=40.0)

        sp_off_base, _, _ = _extract_raw(
            self.magic, self.pdk, base, self.root / "off_base", idealsub=False
        )
        sp_off_wide, _, _ = _extract_raw(
            self.magic, self.pdk, wide, self.root / "off_wide", idealsub=False
        )
        sp_on_base, ext_on_base, log_base = _extract_raw(
            self.magic, self.pdk, base, self.root / "on_base", idealsub=True
        )
        sp_on_wide, ext_on_wide, log_wide = _extract_raw(
            self.magic, self.pdk, wide, self.root / "on_wide", idealsub=True
        )
        self._assert_clean_log(log_base)
        self._assert_clean_log(log_wide)

        r_off_base = sorted(
            _resistance_between(sp_off_base, b, "vss")
            for _, b in _mosfet_bulks(sp_off_base, cell_substr="nfet")
        )
        r_off_wide = sorted(
            _resistance_between(sp_off_wide, b, "vss")
            for _, b in _mosfet_bulks(sp_off_wide, cell_substr="nfet")
        )
        r_on_base = sorted(
            _resistance_between(sp_on_base, b, "vss")
            for _, b in _mosfet_bulks(sp_on_base, cell_substr="nfet")
        )
        r_on_wide = sorted(
            _resistance_between(sp_on_wide, b, "vss")
            for _, b in _mosfet_bulks(sp_on_wide, cell_substr="nfet")
        )

        # Sanity: baseline Magic exhibits a cd_bbox artifact (body R shifts
        # when an unrelated M5 shape expands the cell bounding box).
        self.assertGreater(len(r_off_base), 0)
        self.assertNotAlmostEqual(
            max(r_off_base), max(r_off_wide), delta=1.0, msg=(r_off_base, r_off_wide)
        )

        # Ideal substrate is completely invariant to the unrelated M5 dot.
        self.assertEqual(r_on_base, r_on_wide)
        self.assertEqual(
            _vss_res_ext_lines(ext_on_base, "vss"),
            _vss_res_ext_lines(ext_on_wide, "vss"),
        )

    def test_mirror_symmetry_and_parent_integration(self) -> None:
        """Asymmetric surrounding geometry leaves mirrored NMOS bodies equal
        and preserves child body resistances inside a larger parent."""
        child = self._pair_gds("child_pair")
        # Build a parent that places the child inside a much taller/wider bbox
        # with asymmetric parent metal far below and to the right.
        lib = gdstk.read_gds(str(child))
        child_cell = lib.top_level()[0]
        assert isinstance(child_cell, gdstk.Cell)
        parent_cell = lib.new_cell("parent_wrap")
        parent_cell.add(gdstk.Reference(child_cell))
        # Export the child's pins upward by flattening into parent_wrap.
        parent_cell.flatten()
        bbox = parent_cell.bounding_box()
        assert bbox is not None
        (x0, y0), (x1, _) = bbox
        layers = {layer.name: layer.gds for layer in self.pdk.descriptor.layout.layers}
        m4 = layers["m4"]
        parent_cell.add(
            gdstk.rectangle(
                (x0 - 5.0, y0 - 35.0),
                (x1 + 30.0, y0 - 30.0),
                layer=m4.layer,
                datatype=m4.datatype,
            )
        )
        # Keep only the single top cell in the parent GDS.
        parent_lib = gdstk.Library(unit=1e-6, precision=1e-9)
        parent_lib.add(parent_cell)
        parent = self.root / "parent_wrap.gds"
        parent_lib.write_gds(str(parent))

        sp_child, _, log_child = _extract_raw(
            self.magic, self.pdk, child, self.root / "child_on", idealsub=True
        )
        sp_parent, _, log_parent = _extract_raw(
            self.magic, self.pdk, parent, self.root / "parent_on", idealsub=True
        )
        self._assert_clean_log(log_child)
        self._assert_clean_log(log_parent)

        r_child = sorted(
            _resistance_between(sp_child, b, "vss")
            for _, b in _mosfet_bulks(sp_child, cell_substr="nfet")
        )
        r_parent = sorted(
            _resistance_between(sp_parent, b, "vss")
            for _, b in _mosfet_bulks(sp_parent, cell_substr="nfet")
        )
        self.assertEqual(len(r_child), 4)
        self.assertEqual(r_child, r_parent)
        # Mirrored pairs across the symmetric rail keep equal R to vss even
        # inside an asymmetric parent bounding box.
        self.assertAlmostEqual(r_parent[0], r_parent[1], delta=1e-3)
        self.assertAlmostEqual(r_parent[2], r_parent[3], delta=1e-3)

    def _two_unit_gds(
        self,
        name: str,
        *,
        bridge_um: float | None,
        second_vss_pin: bool,
        gap_um: float = 30.0,
    ) -> tuple[Path, float]:
        """Place two copies of a single-NMOS cell `gap_um` apart.
        - `bridge_um` not None: connect the two vss rails with a narrow m1 wire
          of length `bridge_um` (only left rail gets a vss pin if `not second_vss_pin`).
        - `bridge_um` is None and `second_vss_pin`: two completely disconnected
          metal islands, each carrying its own exported vss pin.
        Returns `(gds_path, expected_bridge_ohms)`.
        """
        unit_gds = self._pair_gds(f"{name}_unit")
        src_lib = gdstk.read_gds(str(unit_gds))
        src_cell = src_lib.top_level()[0]
        assert isinstance(src_cell, gdstk.Cell)
        bbox = src_cell.bounding_box()
        assert bbox is not None
        (x0, y0), (x1, y1) = bbox
        pitch = (x1 - x0) + gap_um

        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        m1 = layer_by_name["m1"].gds
        m1_pin = layer_by_name["m1"].pin
        m1_label = layer_by_name["m1"].label

        # Find the vss pin label location in the unit cell.
        vss_labels = [lab for lab in src_cell.labels if lab.text == "vss"]
        assert vss_labels, "unit cell must export vss"
        vss_origin = vss_labels[0].origin

        # Build two flattened copies cleanly with distinct non-vss port names.
        top_lib = gdstk.Library(unit=1e-6, precision=1e-9)
        top = top_lib.new_cell(name)
        for idx, dx in enumerate((0.0, pitch)):
            copy = src_cell.copy(f"{name}_c{idx}")
            for poly in copy.polygons:
                poly.translate(dx, 0.0)
                top.add(poly)
            for lab in copy.labels:
                if lab.text == "vss" and idx == 1 and not second_vss_pin:
                    continue
                new_text = "vss" if lab.text == "vss" else f"{lab.text}_{idx}"
                top.add(
                    gdstk.Label(
                        new_text,
                        (lab.origin[0] + dx, lab.origin[1]),
                        layer=lab.layer,
                        texttype=lab.texttype,
                    )
                )
            # Remove the second copy's vss pin rectangle when not exported so
            # Magic doesn't emit a second vss port from m1.pin.
            if idx == 1 and not second_vss_pin:
                vss_x, vss_y = vss_origin[0] + dx, vss_origin[1]
                for poly in list(top.polygons):
                    if (poly.layer, poly.datatype) == (m1_pin.layer, m1_pin.datatype):
                        pb = poly.bounding_box()
                        if pb is not None and (
                            pb[0][0] <= vss_x <= pb[1][0]
                            and pb[0][1] <= vss_y <= pb[1][1]
                        ):
                            top.remove(poly)

        expected_ohms = 0.0
        if bridge_um is not None:
            # Draw a narrow m1 bridge connecting the left vss rail to the right
            # vss rail at the y coordinate of the vss pin.
            w_nm = self.tech.width("m1")
            w_um = w_nm / 1000.0
            bx0 = vss_origin[0]
            bx1 = vss_origin[0] + pitch
            by0 = vss_origin[1] - w_um / 2.0
            by1 = vss_origin[1] + w_um / 2.0
            top.add(
                gdstk.rectangle(
                    (bx0, by0), (bx1, by1), layer=m1.layer, datatype=m1.datatype
                )
            )
            # Note: actual bridge length between the two rail edges is ~gap_um.
            made_w_nm = w_nm + _M1_BIAS_NM[PDK]
            expected_ohms = _M1_SHEET_OHMS[PDK] * (gap_um * 1000.0) / made_w_nm

        # Sanity: ensure m1_label exists in layers.
        _ = m1_label
        out_path = self.root / f"{name}.gds"
        top_lib.write_gds(str(out_path))
        return out_path, expected_ohms

    def test_separate_rails_keep_metal_ir_drop(self) -> None:
        """Two vss tap rails joined only by a resistive m1 bridge preserve the
        full bridge IR drop (no substrate shorting) and tap contact resistance."""
        path, expected_bridge = self._two_unit_gds(
            "bridged_rails", bridge_um=30.0, second_vss_pin=False, gap_um=40.0
        )
        spice, _, log = _extract_raw(
            self.magic, self.pdk, path, self.root / "bridged_on", idealsub=True
        )
        self._assert_clean_log(log)

        bulks = _mosfet_bulks(spice, cell_substr="nfet")
        self.assertEqual(len(bulks), 8)  # 4 left + 4 right
        resistances = sorted(_resistance_between(spice, b, "vss") for _, b in bulks)
        left_r = resistances[:4]
        right_r = resistances[4:]

        # Tap contact resistance is preserved (non-zero even on the pinned rail).
        self.assertGreater(min(left_r), 0.05)
        # The unpinned rail sees the full metal bridge resistance on top of the
        # pinned rail's resistance (not shorted through pwell!).
        delta = np.mean(right_r) - np.mean(left_r)
        self.assertGreater(expected_bridge, 10.0)
        self.assertAlmostEqual(delta, expected_bridge, delta=0.25 * expected_bridge)

    def test_multi_island_exported_vss(self) -> None:
        """Two completely disconnected vss metal/tap islands, each with its own
        exported vss pin, both extract cleanly (normal and reference mode)."""
        path, _ = self._two_unit_gds(
            "multi_island", bridge_um=None, second_vss_pin=True, gap_um=20.0
        )
        results: dict[str, list[float]] = {}
        for mode, ref in (("simplified", False), ("reference", True)):
            with self.subTest(mode=mode):
                spice, _, log = _extract_raw(
                    self.magic,
                    self.pdk,
                    path,
                    self.root / f"multi_{mode}",
                    idealsub=True,
                    reference=ref,
                )
                self._assert_clean_log(log)
                bulks = _mosfet_bulks(spice, cell_substr="nfet")
                self.assertEqual(len(bulks), 8)
                resistances = sorted(
                    _resistance_between(spice, b, "vss") for _, b in bulks
                )
                results[mode] = resistances
                # Both islands connect cleanly to vss with identical tap contact R.
                self.assertGreater(min(resistances), 0.05)
                self.assertLess(max(resistances), 200.0)
                self.assertAlmostEqual(min(resistances), max(resistances), delta=1e-2)
        # Simplified and reference networks agree closely on bulk-to-vss R.
        for r_s, r_r in zip(results["simplified"], results["reference"], strict=True):
            self.assertAlmostEqual(r_s, r_r, delta=0.05 * r_r + 0.05)

    def test_capacitance_and_nwell_preserved(self) -> None:
        """Total net-pair capacitances match lumped extraction, and n-well
        (vdd) extraction is byte-identical between idealsub off and on."""
        path = self._cmos_gds("cap_and_nwell")
        sp_lump, _, _ = _extract_raw(
            self.magic, self.pdk, path, self.root / "lump", idealsub=None, lumped=True
        )
        sp_off, ext_off, _ = _extract_raw(
            self.magic, self.pdk, path, self.root / "cmos_off", idealsub=False
        )
        sp_on, ext_on, log_on = _extract_raw(
            self.magic, self.pdk, path, self.root / "cmos_on", idealsub=True
        )
        self._assert_clean_log(log_on)

        # n-well (vdd) network is untouched.
        self.assertEqual(
            _vss_res_ext_lines(ext_off, "vdd"),
            _vss_res_ext_lines(ext_on, "vdd"),
        )
        r_pmos_off = sorted(
            _resistance_between(sp_off, b, "vdd")
            for _, b in _mosfet_bulks(sp_off, cell_substr="pfet")
        )
        r_pmos_on = sorted(
            _resistance_between(sp_on, b, "vdd")
            for _, b in _mosfet_bulks(sp_on, cell_substr="pfet")
        )
        self.assertEqual(r_pmos_off, r_pmos_on)

        # Capacitances conserved against lumped extraction.
        caps_on = _capacitances(sp_on)
        caps_lump = _capacitances(sp_lump)
        self.assertEqual(sorted(map(sorted, caps_on)), sorted(map(sorted, caps_lump)))
        for pair, value in caps_lump.items():
            self.assertAlmostEqual(
                caps_on[pair], value, delta=1e-3 * value + 1e-6, msg=sorted(pair)
            )

    def test_diode_resistor_and_butted_tap(self) -> None:
        """ndiode, poly_high resistor over pwell, poly_high resistor over nwell
        with an end tied to vss, and a butted=True NMOS all extract cleanly."""
        # 1. ndiode (anode on pwell/vss)
        diode_gen = schematic_script(
            "sub_diode",
            """
            ports([inout("a"), inout("c")])
            diode("D", "ndiode", a = "a", c = "c", w = 1000, l = 1000)
            """,
            module=__name__,
        )
        diode_cell = _draw(
            diode_gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    placed = place_rows([diodes("d", "D")])
    rail_net = placed.pins["d.rail"].net
    other_net = "c" if rail_net == "a" else "a"
    export(rail_net, terminal("d_rail", source = "d.rail"))
    export(other_net, contacts("d", other_net)[0])
""",
            "diode",
        )
        diode_gds = self.root / "diode.gds"
        gds.write(diode_cell, self.tech, diode_gds)
        sp_d, _, log_d = _extract_raw(
            self.magic, self.pdk, diode_gds, self.root / "diode_on", idealsub=True
        )
        self._assert_clean_log(log_d)
        d_cell = self.pdk.diode_class("ndiode").descriptor.cell.lower()
        diodes = _diode_cards(sp_d, cell_substr=d_cell)
        self.assertEqual(len(diodes), 1)
        # One terminal is on anode net "a" (subnode of "a"), reachable to port "a".
        a_terms = [n for n in diodes[0][1:] if _net(n) == "a"]
        self.assertEqual(len(a_terms), 1, diodes)
        self.assertLess(_resistance_between(sp_d, a_terms[0], "a"), 1e3)

        # 2. poly_high resistor over pwell + poly_high resistor over nwell with
        # one end tied to vss (must NOT pull the nwell resistor's body onto vss!).
        res_pw_gen = schematic_script(
            "sub_res_pw",
            """
            ports([inout("a0"), inout("b0"), ground("vss")])
            resistor("R0", "poly_high", a = "a0", b = "b0", body = "vss", l = 5000)
            """,
            module=__name__,
        )
        res_pw_cell = _draw(
            res_pw_gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    place_rows([resistors("r", "R0", tap = "down")])
    export("a0", contacts("r", "a0")[0])
    export("b0", contacts("r", "b0")[0])
    export("vss", terminal("vss_rail", source = "r.rail"))
""",
            "res_pw",
        )
        res_gds = self.root / "res.gds"
        gds.write(res_pw_cell, self.tech, res_gds)
        sp_r, _, log_r = _extract_raw(
            self.magic, self.pdk, res_gds, self.root / "res_on", idealsub=True
        )
        self._assert_clean_log(log_r)
        r_cell = self.pdk.resistor_class("poly_high").descriptor.cell.lower()
        resistors = _resistor_bodies(sp_r, cell_substr=r_cell)
        self.assertEqual(len(resistors), 1, resistors)
        self.assertEqual(_net(resistors[0][3]), "vss", resistors)
        self.assertLess(_resistance_between(sp_r, resistors[0][3], "vss"), 1e3)

        # Also test a poly_high resistor whose end is tied to vss while sitting
        # over a local nwell (tied to vdd) alongside a pwell tap (vss): verify
        # its body stays on vdd and is NOT pulled onto vss.
        res_nw_lib = gdstk.read_gds(str(res_gds))
        base_res_cell = res_nw_lib.top_level()[0]
        assert isinstance(base_res_cell, gdstk.Cell)
        cmos_gds = self._cmos_gds("res_nw_cmos")
        cmos_lib = gdstk.read_gds(str(cmos_gds))
        cmos_top = cmos_lib.top_level()[0]
        assert isinstance(cmos_top, gdstk.Cell)
        cb = cmos_top.bounding_box()
        rb = base_res_cell.bounding_box()
        assert cb is not None and rb is not None
        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        nwell_l = layer_by_name["nwell"].gds
        poly_l = layer_by_name["poly"].gds
        m1_l = layer_by_name["m1"].gds
        m1_pin_l = layer_by_name["m1"].pin
        # Copy the resistor into a combined cell placed well above the CMOS cell,
        # wrap the resistor body (not its tap) inside an nwell extending to the
        # CMOS cell's nwell/vdd, and wire its b0 pad down to the CMOS vss rail
        # on m1 (around the left edge of the cell so it crosses no other m1).
        comb_lib = gdstk.Library(unit=1e-6, precision=1e-9)
        comb = comb_lib.new_cell("res_over_nwell")
        for poly in cmos_top.polygons:
            comb.add(poly.copy())
        for lab in cmos_top.labels:
            comb.add(lab.copy())
        # Find the CMOS nwell bounding box so we can merge our resistor nwell into it.
        nw_boxes = [
            p.bounding_box()
            for p in cmos_top.polygons
            if (p.layer, p.datatype) == (nwell_l.layer, nwell_l.datatype)
        ]
        assert nw_boxes and nw_boxes[0] is not None
        (nwx0, nwy0), (nwx1, nwy1) = nw_boxes[0]
        # Find the resistor's poly bottom edge; everything strictly below it
        # belongs to the p-tap rail and is omitted when moving over nwell.
        poly_boxes = [
            p.bounding_box()
            for p in base_res_cell.polygons
            if (p.layer, p.datatype) == (poly_l.layer, poly_l.datatype)
        ]
        assert poly_boxes
        poly_y0 = min(b[0][1] for b in poly_boxes if b is not None)
        dx = nwx0 - rb[0][0]
        dy = nwy1 + 3.0 - poly_y0
        b0_lab = [lab for lab in base_res_cell.labels if lab.text == "b0"][0]
        b0_pos = (b0_lab.origin[0] + dx, b0_lab.origin[1] + dy)
        for poly in base_res_cell.polygons:
            pb = poly.bounding_box()
            if pb is None or pb[1][1] < poly_y0 - 0.05:
                continue
            moved = poly.copy()
            moved.translate(dx, dy)
            # Omit the m1.pin rectangle of b0 since b0 is wired internally to vss.
            if (moved.layer, moved.datatype) == (m1_pin_l.layer, m1_pin_l.datatype):
                mpb = moved.bounding_box()
                if mpb is not None and (
                    mpb[0][0] <= b0_pos[0] <= mpb[1][0]
                    and mpb[0][1] <= b0_pos[1] <= mpb[1][1]
                ):
                    continue
            comb.add(moved)
        for lab in base_res_cell.labels:
            if lab.text not in ("vss", "b0"):
                comb.add(
                    gdstk.Label(
                        lab.text,
                        (lab.origin[0] + dx, lab.origin[1] + dy),
                        layer=lab.layer,
                        texttype=lab.texttype,
                    )
                )
        # Wire b0's m1 pad to the CMOS vss rail around the left side of comb.
        vss_lab = [lab for lab in cmos_top.labels if lab.text == "vss"][0]
        comb_bb = comb.bounding_box()
        assert comb_bb is not None
        left_x = comb_bb[0][0] - 2.0
        w_um = self.tech.width("m1") / 1000.0
        # Horizontal from b0 to left_x, vertical down to vss_y, horizontal into vss rail.
        comb.add(
            gdstk.rectangle(
                (left_x, b0_pos[1] - w_um / 2.0),
                (b0_pos[0], b0_pos[1] + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        comb.add(
            gdstk.rectangle(
                (left_x, vss_lab.origin[1] - w_um / 2.0),
                (left_x + w_um, b0_pos[1] + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        comb.add(
            gdstk.rectangle(
                (left_x, vss_lab.origin[1] - w_um / 2.0),
                (vss_lab.origin[0], vss_lab.origin[1] + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        # Cover the moved resistor and connect into the CMOS nwell (vdd).
        comb.add(
            gdstk.rectangle(
                (min(nwx0, rb[0][0] + dx - 1.0), nwy0),
                (max(nwx1, rb[1][0] + dx + 1.0), rb[1][1] + dy + 1.0),
                layer=nwell_l.layer,
                datatype=nwell_l.datatype,
            )
        )
        res_nw_gds = self.root / "res_over_nwell.gds"
        comb_lib.write_gds(str(res_nw_gds))
        sp_rnw, _, log_rnw = _extract_raw(
            self.magic, self.pdk, res_nw_gds, self.root / "res_nw_on", idealsub=True
        )
        self._assert_clean_log(log_rnw)
        nw_res = _resistor_bodies(sp_rnw, cell_substr=r_cell)
        self.assertEqual(len(nw_res), 1, nw_res)
        # End is on vss, body stays on vdd!
        self.assertIn("vss", {_net(nw_res[0][1]), _net(nw_res[0][2])}, nw_res)
        self.assertEqual(_net(nw_res[0][3]), "vdd", nw_res)

        # 3. butted=True NMOS
        core = self.pdk.device_class("core")
        netlist = Netlist()
        dev = core.nmos(w=units.um(2), l=core.min_length_nm, fingers=2)
        netlist.add("M1", dev, d="d", g="g", s="vss", b="vss")
        butted_block = netlist.build(
            "butted_nmos", [inout("d"), inp("g"), ground("vss")]
        )
        butted_cell = _draw(
            butted_block,
            self.pdk,
            """
def layout():
    place_rows([row("nmos", "M1", sd = "down", butted = True), rail("ground", "vss")])
    for k, pin in enumerate(contacts("nmos", "vss")):
        segment("s.%d" % k, pin, terminal("gr.%d" % k, source = "ground.rail"), layer = "m1", direction = "down")
    export("vss", terminal("vss_pin", source = "ground.rail"))
    export("d", contacts("nmos", "d")[0])
    export("g", gate("nmos", "g")[0])
""",
            "butted",
        )
        butted_gds = self.root / "butted.gds"
        gds.write(butted_cell, self.tech, butted_gds)
        sp_b, _, log_b = _extract_raw(
            self.magic, self.pdk, butted_gds, self.root / "butted_on", idealsub=True
        )
        self._assert_clean_log(log_b)
        b_bulks = _mosfet_bulks(sp_b, cell_substr="nfet")
        self.assertEqual(len(b_bulks), 2)
        # 3. butted=True NMOS (on SKY130, 600 ohm/cut psc across ~5 cuts is ~122 ohm)
        for _, bulk in b_bulks:
            self.assertLess(_resistance_between(sp_b, bulk, "vss"), 200.0)

    def test_equidistant_taps_deterministic_and_unshorted(self) -> None:
        """A device centered equidistantly between two taps picks one tap
        deterministically across runs and does NOT short the two taps together."""
        gen = schematic_script(
            "equidistant_base",
            """
            ports([inout("d"), inp("g"), inout("s"), ground("vss")])
            nmos("M1", "core", d = "d", g = "g", s = "s", b = "vss", w = 1000, l = 500, fingers = 1)
            """,
            module=__name__,
        )
        base_cell = _draw(
            gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    place_rows([
        row("nmos", "M1", sd = "down"),
        rail("bot_gnd", "vss"),
    ])
    export("vss", terminal("vss_bot", source = "bot_gnd.rail"))
    export("d", contacts("nmos", "d")[0])
    export("g", gate("nmos", "g")[0])
    export("s", contacts("nmos", "s")[0])
""",
            "equidistant_base",
        )
        base_path = self.root / "equidistant_base.gds"
        gds.write(base_cell, self.tech, base_path)

        # Shift the bottom tap rail down far enough that its mirror across the
        # NMOS active center clears the gate contact above the NMOS, then add
        # the exact mirror so the two rails are mathematically equidistant.
        lib = gdstk.read_gds(str(base_path))
        top = lib.top_level()[0]
        assert isinstance(top, gdstk.Cell)
        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        diff_l = layer_by_name["diff"].gds
        m1_l = layer_by_name["m1"].gds
        m1_pin_l = layer_by_name["m1"].pin
        diff_boxes = [
            b
            for p in top.polygons
            if (p.layer, p.datatype) == (diff_l.layer, diff_l.datatype)
            and (b := p.bounding_box()) is not None
        ]
        assert diff_boxes
        # The NMOS active diff is the highest diff polygon (above the tap rail).
        mos_diff = max(diff_boxes, key=lambda b: b[1][1])
        mos_y0, mos_y1 = mos_diff[0][1], mos_diff[1][1]
        mos_y_mid = 0.5 * (mos_y0 + mos_y1)
        bbox = top.bounding_box()
        assert bbox is not None
        top_y = bbox[1][1]

        rail_polys = [
            p
            for p in top.polygons
            if (pb := p.bounding_box()) is not None and pb[1][1] < mos_y0 - 0.01
        ]
        assert rail_polys
        rail_y1 = max(
            pb[1][1] for p in rail_polys if (pb := p.bounding_box()) is not None
        )
        # Ensure mirrored rail's bottom edge sits at least 2 um above top_y.
        shift = max(0.0, (top_y - mos_y_mid) - (mos_y_mid - rail_y1) + 2.0)
        for p in rail_polys:
            p.translate(0.0, -shift)
            mir = p.copy()
            mir.mirror((0.0, mos_y_mid), (1.0, mos_y_mid))
            top.add(mir)
        for lab in list(top.labels):
            if lab.text == "vss":
                lab.origin = (lab.origin[0], lab.origin[1] - shift)
                top.add(
                    gdstk.Label(
                        "vss",
                        (lab.origin[0], 2.0 * mos_y_mid - lab.origin[1]),
                        layer=lab.layer,
                        texttype=lab.texttype,
                    )
                )
        path = self.root / "equidistant.gds"
        lib.write_gds(str(path))

        sp1, ext1, log1 = _extract_raw(
            self.magic, self.pdk, path, self.root / "eq1", idealsub=True
        )
        sp2, ext2, log2 = _extract_raw(
            self.magic, self.pdk, path, self.root / "eq2", idealsub=True
        )
        self._assert_clean_log(log1)
        self._assert_clean_log(log2)
        self.assertEqual(ext1, ext2)
        self.assertEqual(sp1, sp2)
        bulks = _mosfet_bulks(sp1, cell_substr="nfet")
        self.assertEqual(len(bulks), 1)
        # On SKY130, a narrow 1-finger NMOS rail has 2 parallel 600 ohm psc cuts (~307 ohm).
        self.assertLess(_resistance_between(sp1, bulks[0][1], "vss"), 500.0)

        # Now prove the equidistant device does NOT short the two rails together:
        # remove the top vss pin, connect top and bottom rails only through a
        # long narrow m1 bridge off to the right, and add a second NMOS sitting
        # right next to the top rail. The top NMOS must still see the full
        # bridge IR drop to the bottom vss pin!
        vss_bot_lab = min(
            (lab for lab in top.labels if lab.text == "vss"),
            key=lambda lab: lab.origin[1],
        )
        vss_top_lab = max(
            (lab for lab in top.labels if lab.text == "vss"),
            key=lambda lab: lab.origin[1],
        )
        top.remove(vss_top_lab)
        for p in list(top.polygons):
            if (p.layer, p.datatype) == (m1_pin_l.layer, m1_pin_l.datatype):
                pb = p.bounding_box()
                if pb is not None and pb[0][1] > mos_y_mid:
                    top.remove(p)
        # Copy the NMOS shapes (above bottom rail, below top rail) slightly above
        # the top rail so its nearest tap is unambiguously the top rail.
        top_rail_y1 = max(
            pb[1][1] for p in top.polygons if (pb := p.bounding_box()) is not None
        )
        mos_shift_y = (top_rail_y1 + 0.8) - mos_y0
        for p in list(top.polygons):
            pb = p.bounding_box()
            if pb is not None and mos_y0 - 0.5 <= pb[0][1] and pb[1][1] <= top_y + 0.1:
                c = p.copy()
                c.translate(0.0, mos_shift_y)
                top.add(c)
        for lab in list(top.labels):
            if lab.text != "vss":
                top.add(
                    gdstk.Label(
                        f"{lab.text}_top",
                        (lab.origin[0], lab.origin[1] + mos_shift_y),
                        layer=lab.layer,
                        texttype=lab.texttype,
                    )
                )
        # Route a U-shaped resistive m1 bridge (~40 um long) joining bottom and
        # top rails on the right side.
        w_nm = self.tech.width("m1")
        w_um = w_nm / 1000.0
        bot_y = vss_bot_lab.origin[1]
        top_r_y = vss_top_lab.origin[1]
        top_bb = top.bounding_box()
        assert top_bb is not None
        right_x = top_bb[1][0] + 15.0
        start_x = vss_bot_lab.origin[0]
        top.add(
            gdstk.rectangle(
                (start_x, bot_y - w_um / 2.0),
                (right_x, bot_y + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        top.add(
            gdstk.rectangle(
                (right_x - w_um, bot_y - w_um / 2.0),
                (right_x, top_r_y + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        top.add(
            gdstk.rectangle(
                (start_x, top_r_y - w_um / 2.0),
                (right_x, top_r_y + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        bridged_path = self.root / "equidistant_bridged.gds"
        lib.write_gds(str(bridged_path))
        sp_br, _, log_br = _extract_raw(
            self.magic, self.pdk, bridged_path, self.root / "eq_br", idealsub=True
        )
        self._assert_clean_log(log_br)
        br_bulks = _mosfet_bulks(sp_br, cell_substr="nfet")
        self.assertEqual(len(br_bulks), 2)
        br_r = sorted(_resistance_between(sp_br, b, "vss") for _, b in br_bulks)
        # The equidistant NMOS picks the bottom rail (smaller y tie-break),
        # while the top NMOS sits on the unpinned top rail and sees the full
        # ~30+ um m1 bridge resistance (> 10 ohm) with zero shorting!
        self.assertGreater(br_r[1] - br_r[0], 10.0, br_r)

    def test_no_tap_falls_back_cleanly(self) -> None:
        """A cell whose global substrate has no taps at all falls back cleanly
        without error or missing bulk connections."""
        base = self._pair_gds("notap_base")
        lib = gdstk.read_gds(str(base))
        top = lib.top_level()[0]
        assert isinstance(top, gdstk.Cell)
        vss_y = [lab.origin[1] for lab in top.labels if lab.text == "vss"][0]
        # Strip the entire bottom tap rail so no p-tap remains.
        cut_y = vss_y + 0.5
        for poly in list(top.polygons):
            pb = poly.bounding_box()
            if pb is not None and pb[1][1] <= cut_y:
                top.remove(poly)
        for lab in list(top.labels):
            if lab.text == "vss":
                top.remove(lab)
        path = self.root / "notap.gds"
        lib.write_gds(str(path))

        sp_off, ext_off, _ = _extract_raw(
            self.magic, self.pdk, path, self.root / "notap_off", idealsub=False
        )
        sp_on, ext_on, log_on = _extract_raw(
            self.magic, self.pdk, path, self.root / "notap_on", idealsub=True
        )
        self._assert_clean_log(log_on)
        self.assertEqual(ext_off, ext_on)
        self.assertEqual(sp_off, sp_on)


def main(argv: list[str]) -> int:
    global PDK, MAGIC
    PDK, MAGIC = argv[1], argv[2]
    unittest.main(argv=[argv[0], *argv[3:]])
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
