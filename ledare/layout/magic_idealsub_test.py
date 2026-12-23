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
_DNWELL_GDS = {"gf180mcuD": (12, 0), "sky130A": (64, 18)}
_PWELL_GDS = {"gf180mcuD": (204, 0)}
_TAP_R_BOUNDS_OHMS = {"gf180mcuD": (0.05, 20.0), "sky130A": (15.0, 200.0)}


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
    extra_cmds: str = "",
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
{idealsub_cmd}{ref_cmd}{heads_cmds}{extra_cmds}extract all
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
            nmos("M1", "core", d = net("d1"), g = net("g1"), s = net("s1"), b = net("vss"), w = 2000, l = 500, fingers = 1)
            nmos("M2", "core", d = net("d2"), g = net("g2"), s = net("s2"), b = net("vss"), w = 2000, l = 500, fingers = 1)
            nmos("M3", "core", d = net("d3"), g = net("g3"), s = net("s3"), b = net("vss"), w = 2000, l = 500, fingers = 1)
            nmos("M4", "core", d = net("d4"), g = net("g4"), s = net("s4"), b = net("vss"), w = 2000, l = 500, fingers = 1)
            """,
            module=__name__,
        )
        block = gen(NoParameters(), self.pdk)
        script = """
def layout():
    nmos = row("nmos", "M1 M2 M3 M4", sd = "down")
    place_rows([nmos, rail("ground", net("vss"))])
    ports = [expose(port("vss"), route_point("vss_pin", source = "ground.rail"))]
    for k in range(1, 5):
        ports.append(expose(port("d%d" % k), contacts(nmos, net("d%d" % k))[0]))
        ports.append(expose(port("s%d" % k), contacts(nmos, net("s%d" % k))[0]))
        ports.append(expose(port("g%d" % k), gate(nmos, net("g%d" % k))[0]))
    return interface(exports = ports)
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
            nmos("MN", "core", d = net("yn"), g = net("an"), s = net("vss"), b = net("vss"), w = 2000, l = 500, fingers = 2)
            pmos("MP", "core", d = net("yp"), g = net("ap"), s = net("vdd"), b = net("vdd"), w = 2000, l = 500, fingers = 2)
            """,
            module=__name__,
        )
        block = gen(NoParameters(), self.pdk)
        script = """
def layout():
    pmos = row("pmos", "MP", sd = "up")
    nmos = row("nmos", "MN", sd = "down")
    place_rows([
        rail("supply", net("vdd")),
        pmos,
        nmos,
        rail("ground", net("vss")),
    ])
    for k, contact in enumerate(contacts(nmos, net("vss"))):
        segment("ns.%d" % k, contact, route_point("gr.%d" % k, source = "ground.rail"), layer = "m1", direction = "down")
    for k, contact in enumerate(contacts(pmos, net("vdd"))):
        segment("ps.%d" % k, contact, route_point("sr.%d" % k, source = "supply.rail"), layer = "m1", direction = "up")
    return interface(
        exports = [
            expose(port("vss"), route_point("vss_pin", source = "ground.rail")),
            expose(port("vdd"), route_point("vdd_pin", source = "supply.rail")),
            expose(port("an"), gate(nmos, net("an"))[0]),
            expose(port("ap"), gate(pmos, net("ap"))[0]),
            expose(port("yn"), contacts(nmos, net("yn"))[0]),
            expose(port("yp"), contacts(pmos, net("yp"))[0]),
        ],
    )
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

        # Tap contact resistance is preserved in the expected PDK-specific range
        # (reflecting psc contact resistance, e.g. 600 ohm/cut on sky130A vs
        # 5.2 ohm/cut on gf180mcuD, even on the pinned rail).
        lo_r, hi_r = _TAP_R_BOUNDS_OHMS[PDK]
        self.assertGreater(min(left_r), lo_r, left_r)
        self.assertLess(max(left_r), hi_r, left_r)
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
            diode("D", "ndiode", a = net("a"), c = net("c"), w = 1000, l = 1000)
            """,
            module=__name__,
        )
        diode_cell = _draw(
            diode_gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    d = diodes("d", "D")
    placed = place_rows([d])
    rail_net = placed.contacts["d.rail"].net
    other_net = net("c") if rail_net == net("a") else net("a")
    return interface(
        exports = [
            expose(port(rail_net), route_point("d_rail", source = "d.rail")),
            expose(port(other_net), contacts(d, other_net)[0]),
        ],
    )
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
        # One terminal is on anode net "a" (subnode of "a"), reachable to port "a"
        # through non-zero tap contact resistance.
        a_terms = [n for n in diodes[0][1:] if _net(n) == "a"]
        self.assertEqual(len(a_terms), 1, diodes)
        r_diode = _resistance_between(sp_d, a_terms[0], "a")
        self.assertGreater(r_diode, 0.05, r_diode)
        self.assertLess(r_diode, 1e3, r_diode)

        # 2. poly_high resistor over pwell + poly_high resistor over nwell with
        # one end tied to vss (must NOT pull the nwell resistor's body onto vss!).
        res_pw_gen = schematic_script(
            "sub_res_pw",
            """
            ports([inout("a0"), inout("b0"), ground("vss")])
            resistor("R0", "poly_high", a = net("a0"), b = net("b0"), body = net("vss"), l = 5000)
            """,
            module=__name__,
        )
        res_pw_cell = _draw(
            res_pw_gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    r = resistors("r", "R0", tap = "down")
    place_rows([r])
    return interface(
        exports = [
            expose(port("a0"), contacts(r, net("a0"))[0]),
            expose(port("b0"), contacts(r, net("b0"))[0]),
            expose(port("vss"), route_point("vss_rail", source = "r.rail")),
        ],
    )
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
        r_res = _resistance_between(sp_r, resistors[0][3], "vss")
        self.assertGreater(r_res, 0.05, r_res)
        self.assertLess(r_res, 1e3, r_res)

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
    nmos = row("nmos", "M1", sd = "down", butted = True)
    place_rows([nmos, rail("ground", net("vss"))])
    for k, contact in enumerate(contacts(nmos, net("vss"))):
        segment("s.%d" % k, contact, route_point("gr.%d" % k, source = "ground.rail"), layer = "m1", direction = "down")
    return interface(
        exports = [
            expose(port("vss"), route_point("vss_pin", source = "ground.rail")),
            expose(port("d"), contacts(nmos, net("d"))[0]),
            expose(port("g"), gate(nmos, net("g"))[0]),
        ],
    )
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
        # 3. butted=True NMOS (contacted tap rail + genuinely uncontacted butted tap)
        for _, bulk in b_bulks:
            r_b = _resistance_between(sp_b, bulk, "vss")
            self.assertGreater(r_b, 0.05, r_b)
            self.assertLess(r_b, 200.0, r_b)

        # 3b. Genuinely uncontacted tap (zero psc contacts anywhere in the cell):
        # strip contact/m1/li1/m1.pin from the bottom tap rail of a single-NMOS
        # cell and place the vss port label directly on the tap diffusion so
        # ResIdealSubBeginAttach exercises its uncontacted-tap path.
        uncon_base = self._pair_gds("uncontacted_tap_base")
        ub_lib = gdstk.read_gds(str(uncon_base))
        ub_top = ub_lib.top_level()[0]
        assert isinstance(ub_top, gdstk.Cell)
        ub_layers = {layer.name: layer for layer in self.pdk.descriptor.layout.layers}
        diff_l = ub_layers["diff"].gds
        tap_layer = ub_layers["tap"] if "tap" in ub_layers else ub_layers["diff"]
        tap_gds = tap_layer.gds
        mos_diffs = [
            b
            for p in ub_top.polygons
            if (p.layer, p.datatype) == (diff_l.layer, diff_l.datatype)
            and (b := p.bounding_box()) is not None
        ]
        mos_y0 = max(mos_diffs, key=lambda b: b[1][1])[0][1]
        # Keep only the tap diffusion and pplus on the bottom rail; strip all
        # contacts, li1, m1, and m1.pin below the NMOS.
        keep_rail = {
            (tap_gds.layer, tap_gds.datatype),
            (ub_layers["pplus"].gds.layer, ub_layers["pplus"].gds.datatype),
        }
        tap_boxes: list[tuple[tuple[float, float], tuple[float, float]]] = []
        for p in list(ub_top.polygons):
            pb = p.bounding_box()
            if pb is None or pb[1][1] >= mos_y0 - 0.01:
                continue
            if (p.layer, p.datatype) == (tap_gds.layer, tap_gds.datatype):
                tap_boxes.append(pb)
            if (p.layer, p.datatype) not in keep_rail:
                ub_top.remove(p)
        assert tap_boxes, "expected bottom tap diffusion polygon"
        tb = tap_boxes[0]
        tx = 0.5 * (tb[0][0] + tb[1][0])
        ty = 0.5 * (tb[0][1] + tb[1][1])
        for lab in list(ub_top.labels):
            if lab.text == "vss":
                ub_top.remove(lab)
        ub_path = self.root / "uncontacted_tap.gds"
        ub_lib.write_gds(str(ub_path))
        port_cmd = (
            f"box {tx - 0.05:.3f}um {ty - 0.05:.3f}um {tx + 0.05:.3f}um {ty + 0.05:.3f}um\n"
            "label vss c psd\n"
            "port make\n"
            "extresist debug on\n"
        )
        sp_ub_on, _, log_ub_on = _extract_raw(
            self.magic,
            self.pdk,
            ub_path,
            self.root / "ub_on",
            idealsub=True,
            extra_cmds=port_cmd,
        )
        self._assert_clean_log(log_ub_on)
        self.assertNotIn("Ideal substrate falling back", log_ub_on)
        r_ub_on = sorted(
            _resistance_between(sp_ub_on, b, "vss")
            for _, b in _mosfet_bulks(sp_ub_on, cell_substr="nfet")
        )
        self.assertEqual(len(r_ub_on), 4)
        # With zero psc contacts anywhere in the cell, ResIdealSubBeginAttach
        # falls through to its uncontacted-tap path (attaching each bulk to its
        # nearest clipped point on the psd bar). On gf180mcuD psd is 1 mOhm/sq,
        # so inner fingers see smaller R to the centered port than outer fingers;
        # on sky130A psd is 0 mOhm/sq, so all four bulks reach vss at 0 ohm.
        if self.pdk.name == "gf180mcuD":
            self.assertGreater(min(r_ub_on), 0.001, r_ub_on)
            self.assertLess(max(r_ub_on), 0.05, r_ub_on)
            self.assertLess(r_ub_on[1], r_ub_on[2], r_ub_on)
        else:
            self.assertTrue(all(r == 0.0 for r in r_ub_on), r_ub_on)

    def test_equidistant_taps_deterministic_and_unshorted(self) -> None:
        """A device centered equidistantly between two taps picks one tap
        deterministically across runs and does NOT short the two taps together."""
        gen = schematic_script(
            "equidistant_base",
            """
            ports([inout("d"), inp("g"), inout("s"), ground("vss")])
            nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("vss"), w = 1000, l = 500, fingers = 1)
            """,
            module=__name__,
        )
        base_cell = _draw(
            gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    nmos = row("nmos", "M1", sd = "down")
    place_rows([
        nmos,
        rail("bot_gnd", net("vss")),
    ])
    return interface(
        exports = [
            expose(port("vss"), route_point("vss_bot", source = "bot_gnd.rail")),
            expose(port("d"), contacts(nmos, net("d"))[0]),
            expose(port("g"), gate(nmos, net("g"))[0]),
            expose(port("s"), contacts(nmos, net("s"))[0]),
        ],
    )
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

    def test_isolated_pwell_in_dnwell_preserved(self) -> None:
        """An isolated p-well inside deep n-well (dnwell + nwell ring) keeps
        its full local p-well extraction, while the global substrate in the
        same cell is still idealized."""
        unit_gds = self._pair_gds("iso_unit")
        cmos_gds = self._cmos_gds("iso_nwell_tap")
        unit_lib = gdstk.read_gds(str(unit_gds))
        unit_cell = unit_lib.top_level()[0]
        assert isinstance(unit_cell, gdstk.Cell)
        cmos_lib = gdstk.read_gds(str(cmos_gds))
        cmos_cell = cmos_lib.top_level()[0]
        assert isinstance(cmos_cell, gdstk.Cell)

        ub = unit_cell.bounding_box()
        cb = cmos_cell.bounding_box()
        assert ub is not None and cb is not None
        (ux0, uy0), (ux1, uy1) = ub
        pitch = (ux1 - ux0) + 25.0

        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        nwell_l = layer_by_name["nwell"].gds
        dn_layer, dn_dt = _DNWELL_GDS[PDK]

        top_lib = gdstk.Library(unit=1e-6, precision=1e-9)
        top = top_lib.new_cell("iso_pwell")

        # Left copy: global substrate (vss). Right copy: isolated p-well (vss_iso).
        for idx, dx in enumerate((0.0, pitch)):
            copy = unit_cell.copy(f"iso_c{idx}")
            for p in copy.polygons:
                p.translate(dx, 0.0)
                top.add(p)
            for lab in copy.labels:
                if lab.text == "vss":
                    name = "vss" if idx == 0 else "vss_iso"
                else:
                    name = f"{lab.text}_{idx}"
                top.add(
                    gdstk.Label(
                        name,
                        (lab.origin[0] + dx, lab.origin[1]),
                        layer=lab.layer,
                        texttype=lab.texttype,
                    )
                )

        # Enclose the right copy in DNWELL + an NWELL ring (+ PWELL inside on GF180).
        rx0, ry0, rx1, ry1 = ux0 + pitch, uy0, ux1 + pitch, uy1
        ring_in = 1.5
        ring_out = 3.5
        top.add(
            gdstk.rectangle(
                (rx0 - ring_out, ry0 - ring_out),
                (rx1 + ring_out, ry1 + ring_out),
                layer=dn_layer,
                datatype=dn_dt,
            )
        )
        if PDK in _PWELL_GDS:
            pw_layer, pw_dt = _PWELL_GDS[PDK]
            top.add(
                gdstk.rectangle(
                    (rx0 - ring_in, ry0 - ring_in),
                    (rx1 + ring_in, ry1 + ring_in),
                    layer=pw_layer,
                    datatype=pw_dt,
                )
            )
        # Four sides of the NWELL ring surrounding [rx0-ring_in, rx1+ring_in].
        for rect in (
            ((rx0 - ring_out, ry0 - ring_out), (rx1 + ring_out, ry0 - ring_in)),
            ((rx0 - ring_out, ry1 + ring_in), (rx1 + ring_out, ry1 + ring_out)),
            ((rx0 - ring_out, ry0 - ring_out), (rx0 - ring_in, ry1 + ring_out)),
            ((rx1 + ring_in, ry0 - ring_out), (rx1 + ring_out, ry1 + ring_out)),
        ):
            top.add(
                gdstk.rectangle(
                    rect[0], rect[1], layer=nwell_l.layer, datatype=nwell_l.datatype
                )
            )

        # Borrow the CMOS cell's top vdd n-well tap rail and place it onto the
        # top edge of the nwell ring so nwell/dnwell is cleanly tied to vdd.
        vdd_lab = [lab for lab in cmos_cell.labels if lab.text == "vdd"][0]
        vdd_y = vdd_lab.origin[1]
        vdd_polys = [
            p
            for p in cmos_cell.polygons
            if (pb := p.bounding_box()) is not None
            and pb[0][1] >= vdd_y - 0.8
            and (p.layer, p.datatype) != (nwell_l.layer, nwell_l.datatype)
        ]
        assert vdd_polys
        vp_y_mid = 0.5 * (
            min(
                p.bounding_box()[0][1]
                for p in vdd_polys
                if p.bounding_box() is not None
            )
            + max(
                p.bounding_box()[1][1]
                for p in vdd_polys
                if p.bounding_box() is not None
            )
        )
        vp_x_mid = 0.5 * (
            min(
                p.bounding_box()[0][0]
                for p in vdd_polys
                if p.bounding_box() is not None
            )
            + max(
                p.bounding_box()[1][0]
                for p in vdd_polys
                if p.bounding_box() is not None
            )
        )
        tx = 0.5 * (rx0 + rx1) - vp_x_mid
        ty = ry1 + 0.5 * (ring_in + ring_out) - vp_y_mid
        for p in vdd_polys:
            c = p.copy()
            c.translate(tx, ty)
            top.add(c)
        top.add(
            gdstk.Label(
                "vdd",
                (vdd_lab.origin[0] + tx, vdd_lab.origin[1] + ty),
                layer=vdd_lab.layer,
                texttype=vdd_lab.texttype,
            )
        )

        iso_path = self.root / "iso_pwell.gds"
        top_lib.write_gds(str(iso_path))
        sp_off, ext_off, _ = _extract_raw(
            self.magic, self.pdk, iso_path, self.root / "iso_off", idealsub=False
        )
        sp_on, ext_on, log_on = _extract_raw(
            self.magic, self.pdk, iso_path, self.root / "iso_on", idealsub=True
        )
        self._assert_clean_log(log_on)

        # Isolated p-well (vss_iso) is completely untouched by idealsub on.
        self.assertEqual(
            _vss_res_ext_lines(ext_off, "vss_iso"),
            _vss_res_ext_lines(ext_on, "vss_iso"),
        )
        iso_bulks_off = [
            b
            for _, b in _mosfet_bulks(sp_off, cell_substr="nfet")
            if _net(b) == "vss_iso"
        ]
        iso_bulks_on = [
            b
            for _, b in _mosfet_bulks(sp_on, cell_substr="nfet")
            if _net(b) == "vss_iso"
        ]
        self.assertEqual(len(iso_bulks_on), 4)
        r_iso_off = sorted(
            _resistance_between(sp_off, b, "vss_iso") for b in iso_bulks_off
        )
        r_iso_on = sorted(
            _resistance_between(sp_on, b, "vss_iso") for b in iso_bulks_on
        )
        self.assertEqual(r_iso_off, r_iso_on)
        self.assertGreater(max(r_iso_on), 100.0, r_iso_on)

        # Global substrate (vss) in the same cell IS idealized and invariant to M5 dot.
        glob_bulks_off = [
            b for _, b in _mosfet_bulks(sp_off, cell_substr="nfet") if _net(b) == "vss"
        ]
        glob_bulks_on = [
            b for _, b in _mosfet_bulks(sp_on, cell_substr="nfet") if _net(b) == "vss"
        ]
        self.assertEqual(len(glob_bulks_on), 4)
        r_glob_off = sorted(
            _resistance_between(sp_off, b, "vss") for b in glob_bulks_off
        )
        r_glob_on = sorted(_resistance_between(sp_on, b, "vss") for b in glob_bulks_on)
        self.assertLess(max(r_glob_on), max(r_glob_off) * 0.5, (r_glob_off, r_glob_on))

        wide_iso = self.root / "iso_pwell_wide.gds"
        _add_m5_dot(iso_path, wide_iso, self.pdk, dx_um=40.0)
        sp_wide, _, log_wide = _extract_raw(
            self.magic, self.pdk, wide_iso, self.root / "iso_wide", idealsub=True
        )
        self._assert_clean_log(log_wide)
        r_glob_wide = sorted(
            _resistance_between(sp_wide, b, "vss")
            for _, b in _mosfet_bulks(sp_wide, cell_substr="nfet")
            if _net(b) == "vss"
        )
        self.assertEqual(r_glob_on, r_glob_wide)

    def test_multi_tile_device_shared_source_and_bulk(self) -> None:
        """A multi-tile (L-shaped gate) NMOS whose source and bulk share vss
        retains its full multi-tile bounding box when picking its nearest tap."""
        gen = schematic_script(
            "l_gate_base",
            """
            ports([inout("d"), inp("g"), inout("s"), ground("vss")])
            nmos("M1", "core", d = net("d"), g = net("g"), s = net("s"), b = net("vss"), w = 1000, l = 500, fingers = 1)
            """,
            module=__name__,
        )
        base_cell = _draw(
            gen(NoParameters(), self.pdk),
            self.pdk,
            """
def layout():
    nmos = row("nmos", "M1", sd = "down")
    place_rows([nmos, rail("bot_gnd", net("vss"))])
    return interface(
        exports = [
            expose(port("vss"), route_point("vss_bot", source = "bot_gnd.rail")),
            expose(port("d"), contacts(nmos, net("d"))[0]),
            expose(port("g"), gate(nmos, net("g"))[0]),
            expose(port("s"), contacts(nmos, net("s"))[0]),
        ],
    )
""",
            "l_gate_base",
        )
        base_path = self.root / "l_gate_base.gds"
        gds.write(base_cell, self.tech, base_path)

        def build_l_gate(*, tie_source_to_vss: bool, out_name: str) -> Path:
            lib = gdstk.read_gds(str(base_path))
            top = lib.top_level()[0]
            assert isinstance(top, gdstk.Cell)
            layer_by_name = {
                layer.name: layer for layer in self.pdk.descriptor.layout.layers
            }
            diff_l = layer_by_name["diff"].gds
            poly_l = layer_by_name["poly"].gds
            nplus_l = layer_by_name["nplus"].gds
            m1_l = layer_by_name["m1"].gds
            m1_pin_l = layer_by_name["m1"].pin

            diff_boxes = [
                b
                for p in top.polygons
                if (p.layer, p.datatype) == (diff_l.layer, diff_l.datatype)
                and (b := p.bounding_box()) is not None
            ]
            mos_diff = max(diff_boxes, key=lambda b: b[1][1])
            (dx0, dy0), (dx1, dy1) = mos_diff
            poly_boxes = [
                b
                for p in top.polygons
                if (p.layer, p.datatype) == (poly_l.layer, poly_l.datatype)
                and (b := p.bounding_box()) is not None
            ]
            # Channel poly overlaps mos_diff in y.
            chan_poly = [b for b in poly_boxes if b[0][1] < dy1 and b[1][1] > dy0][0]
            gx0, gx1 = chan_poly[0][0], chan_poly[1][0]

            # Push the bottom tap rail down 4.0 um below the lower-left tile of
            # the NMOS, and add an upper-right L-arm of the same gate + diff
            # reaching y = dy1 + 4.0 um, with an unpinned top tap rail only
            # 1.0 um above the upper arm (closer to the full L-gate bbox than
            # the bottom rail is, yet farther from the lower-left tile alone!).
            rail_polys = [
                p
                for p in top.polygons
                if (pb := p.bounding_box()) is not None and pb[1][1] < dy0 - 0.01
            ]
            rail_y1 = max(
                pb[1][1] for p in rail_polys if (pb := p.bounding_box()) is not None
            )
            bot_shift = rail_y1 - (dy0 - 4.0)
            for p in rail_polys:
                p.translate(0.0, -bot_shift)
            vss_lab = [lab for lab in top.labels if lab.text == "vss"][0]
            vss_lab.origin = (vss_lab.origin[0], vss_lab.origin[1] - bot_shift)

            # Build the upper-right L-shaped extension of the MOSFET channel.
            arm_top_y = dy1 + 4.5
            arm_right_x = dx1 + 4.0
            # Keep poly + diff + nplus continuous with the existing gate/active.
            top.add(
                gdstk.rectangle(
                    (gx0, dy0),
                    (gx1, arm_top_y),
                    layer=poly_l.layer,
                    datatype=poly_l.datatype,
                )
            )
            top.add(
                gdstk.rectangle(
                    (gx0, arm_top_y - 0.5),
                    (arm_right_x, arm_top_y),
                    layer=poly_l.layer,
                    datatype=poly_l.datatype,
                )
            )
            top.add(
                gdstk.rectangle(
                    (dx0, dy0),
                    (dx1, arm_top_y + 0.5),
                    layer=diff_l.layer,
                    datatype=diff_l.datatype,
                )
            )
            top.add(
                gdstk.rectangle(
                    (gx0 - 0.4, arm_top_y - 1.0),
                    (arm_right_x + 0.5, arm_top_y + 0.5),
                    layer=diff_l.layer,
                    datatype=diff_l.datatype,
                )
            )
            top.add(
                gdstk.rectangle(
                    (dx0 - 0.5, dy0 - 0.5),
                    (arm_right_x + 1.0, arm_top_y + 1.0),
                    layer=nplus_l.layer,
                    datatype=nplus_l.datatype,
                )
            )

            # Place an unpinned copy of the bottom tap rail 1.0 um above arm_top_y + 0.5.
            rail_bot_y0 = min(
                pb[0][1] for p in rail_polys if (pb := p.bounding_box()) is not None
            )
            top_rail_shift = (arm_top_y + 1.5) - rail_bot_y0
            for p in rail_polys:
                if (p.layer, p.datatype) == (m1_pin_l.layer, m1_pin_l.datatype):
                    continue
                c = p.copy()
                c.translate(0.0, top_rail_shift)
                top.add(c)

            # Connect the unpinned top rail to the bottom rail via a long narrow
            # m1 bridge on the right so picking top_rail yields > 10 ohm higher R.
            w_um = self.tech.width("m1") / 1000.0
            bot_y = vss_lab.origin[1]
            top_y = bot_y + top_rail_shift
            right_x = arm_right_x + 18.0
            sx = vss_lab.origin[0]
            for r in (
                ((sx, bot_y - w_um / 2.0), (right_x, bot_y + w_um / 2.0)),
                ((right_x - w_um, bot_y - w_um / 2.0), (right_x, top_y + w_um / 2.0)),
                ((sx, top_y - w_um / 2.0), (right_x, top_y + w_um / 2.0)),
            ):
                top.add(
                    gdstk.rectangle(
                        r[0], r[1], layer=m1_l.layer, datatype=m1_l.datatype
                    )
                )

            if tie_source_to_vss:
                s_lab = [lab for lab in top.labels if lab.text == "s"][0]
                s_x, s_y = s_lab.origin
                top.remove(s_lab)
                for p in list(top.polygons):
                    if (p.layer, p.datatype) == (m1_pin_l.layer, m1_pin_l.datatype):
                        pb = p.bounding_box()
                        if pb is not None and (
                            pb[0][0] <= s_x <= pb[1][0] and pb[0][1] <= s_y <= pb[1][1]
                        ):
                            top.remove(p)
                # Wire source m1 straight down to the bottom vss rail.
                top.add(
                    gdstk.rectangle(
                        (s_x - w_um / 2.0, bot_y - w_um / 2.0),
                        (s_x + w_um / 2.0, s_y + w_um / 2.0),
                        layer=m1_l.layer,
                        datatype=m1_l.datatype,
                    )
                )

            out = self.root / f"{out_name}.gds"
            lib.write_gds(str(out))
            return out

        sep_path = build_l_gate(tie_source_to_vss=False, out_name="l_gate_sep")
        tied_path = build_l_gate(tie_source_to_vss=True, out_name="l_gate_tied")
        sp_sep, _, log_sep = _extract_raw(
            self.magic, self.pdk, sep_path, self.root / "lg_sep", idealsub=True
        )
        sp_tied, _, log_tied = _extract_raw(
            self.magic, self.pdk, tied_path, self.root / "lg_tied", idealsub=True
        )
        self._assert_clean_log(log_sep)
        self._assert_clean_log(log_tied)
        b_sep = _mosfet_bulks(sp_sep, cell_substr="nfet")
        b_tied = _mosfet_bulks(sp_tied, cell_substr="nfet")
        self.assertEqual(len(b_sep), 1, b_sep)
        self.assertEqual(len(b_tied), 1, b_tied)
        r_sep = _resistance_between(sp_sep, b_sep[0][1], "vss")
        r_tied = _resistance_between(sp_tied, b_tied[0][1], "vss")
        # Both must attach to the unpinned top rail (full L-gate bbox is closer
        # to top_rail than bot_rail), seeing the > 10 ohm bridge IR drop.
        self.assertGreater(r_sep, 10.0, r_sep)
        self.assertGreater(r_tied, 10.0, r_tied)
        self.assertAlmostEqual(r_sep, r_tied, delta=2.0, msg=(r_sep, r_tied))

    def test_rejected_candidate_fallback_and_retry(self) -> None:
        """A net that passes ResIdealSubCandidate (has pwell + taps) but fails
        ResIdealSubCheck (a source terminal is stranded without pwell) cleans
        up its abandoned pass and falls back cleanly to standard extraction."""
        path, _ = self._two_unit_gds(
            "fallback_retry", bridge_um=None, second_vss_pin=False, gap_um=15.0
        )
        lib = gdstk.read_gds(str(path))
        top = lib.top_level()[0]
        assert isinstance(top, gdstk.Cell)
        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        m1_l = layer_by_name["m1"].gds
        m1_pin_l = layer_by_name["m1"].pin
        w_um = self.tech.width("m1") / 1000.0
        # Tie s1_1 (on the right island, whose vss rail has NO exported vss pin
        # and NO metal bridge to the left rail) down to the right vss tap rail.
        s_lab = [lab for lab in top.labels if lab.text == "s1_1"][0]
        vss_y = [lab.origin[1] for lab in top.labels if lab.text == "vss"][0]
        sx, sy = s_lab.origin
        top.remove(s_lab)
        for p in list(top.polygons):
            if (p.layer, p.datatype) == (m1_pin_l.layer, m1_pin_l.datatype):
                pb = p.bounding_box()
                if pb is not None and (
                    pb[0][0] <= sx <= pb[1][0] and pb[0][1] <= sy <= pb[1][1]
                ):
                    top.remove(p)
        top.add(
            gdstk.rectangle(
                (sx - w_um / 2.0, vss_y - w_um / 2.0),
                (sx + w_um / 2.0, sy + w_um / 2.0),
                layer=m1_l.layer,
                datatype=m1_l.datatype,
            )
        )
        fb_path = self.root / "fallback_retry_wired.gds"
        lib.write_gds(str(fb_path))

        sp_off, ext_off, _ = _extract_raw(
            self.magic, self.pdk, fb_path, self.root / "fb_off", idealsub=False
        )
        sp_on, ext_on, log_on = _extract_raw(
            self.magic,
            self.pdk,
            fb_path,
            self.root / "fb_on",
            idealsub=True,
            extra_cmds="extresist debug on\n",
        )
        self._assert_clean_log(log_on)
        self.assertIn(
            "Ideal substrate falling back to standard extraction for vss", log_on
        )
        self.assertEqual(ext_off, ext_on)
        self.assertEqual(sp_off, sp_on)

    def test_extresist_points_secondary_and_stranded_islands(self) -> None:
        """extresist point shapes leave .res.ext and SPICE byte-identical on
        both secondary exported vss islands (idealized) and stranded tap-only
        islands (geometry-driven fallback), and bind every requested point."""
        layer_by_name = {
            layer.name: layer for layer in self.pdk.descriptor.layout.layers
        }
        m1 = layer_by_name["m1"].gds

        # Case A: secondary exported vss island -> stays on ideal substrate
        # with and without points, byte-identical, binding both p0 and p1.
        multi_path, _ = self._two_unit_gds(
            "pts_multi", bridge_um=None, second_vss_pin=True, gap_um=20.0
        )
        mlib = gdstk.read_gds(str(multi_path))
        mtop = mlib.top_level()[0]
        assert isinstance(mtop, gdstk.Cell)
        vss_labs = sorted(
            (lab for lab in mtop.labels if lab.text == "vss"),
            key=lambda lab: lab.origin[0],
        )
        self.assertEqual(len(vss_labs), 2)
        pt_cmds = ""
        for idx, lab in enumerate(vss_labs):
            x_nm = int(round(lab.origin[0] * 1000.0))
            y_nm = int(round(lab.origin[1] * 1000.0))
            pt_cmds += (
                f"extresist point p{idx} {m1.layer} {m1.datatype} "
                f"{x_nm - 50}nm {y_nm - 50}nm {x_nm + 50}nm {y_nm + 50}nm\n"
            )
        sp_a_no, ext_a_no, log_a_no = _extract_raw(
            self.magic,
            self.pdk,
            multi_path,
            self.root / "pts_multi_no",
            idealsub=True,
            extra_cmds="extresist debug on\n",
        )
        wd_a = self.root / "pts_multi_on"
        sp_a_pt, ext_a_pt, log_a = _extract_raw(
            self.magic,
            self.pdk,
            multi_path,
            wd_a,
            idealsub=True,
            extra_cmds=pt_cmds + "extresist debug on\n",
        )
        self._assert_clean_log(log_a_no)
        self._assert_clean_log(log_a)
        self.assertNotIn("Ideal substrate falling back", log_a_no)
        self.assertNotIn("Ideal substrate falling back", log_a)
        self.assertEqual(ext_a_no, ext_a_pt)
        self.assertEqual(sp_a_no, sp_a_pt)
        pts_files_a = list(wd_a.glob("*.res.points"))
        self.assertEqual(len(pts_files_a), 1, pts_files_a)
        pts_a = pts_files_a[0].read_text()
        self.assertNotIn("unbound", pts_a, pts_a)
        self.assertNotIn("missing", pts_a, pts_a)
        self.assertRegex(pts_a, r'point "p0" \S+ \S+ nodes [1-9]')
        self.assertRegex(pts_a, r'point "p1" \S+ \S+ nodes [1-9]')
        self.assertIn("end 2 ", pts_a, pts_a)

        # Case B: right island is unexported (tap-only, reachable only via pwell)
        # -> geometry-only reachability triggers fallback both with and without
        # points, keeping .res.ext and SPICE byte-identical and binding p0, p1.
        stranded_path, _ = self._two_unit_gds(
            "pts_stranded", bridge_um=None, second_vss_pin=False, gap_um=20.0
        )
        sp_b_no, ext_b_no, log_b_no = _extract_raw(
            self.magic,
            self.pdk,
            stranded_path,
            self.root / "pts_stranded_no",
            idealsub=True,
            extra_cmds="extresist debug on\n",
        )
        wd_b = self.root / "pts_stranded_on"
        sp_b_pt, ext_b_pt, log_b = _extract_raw(
            self.magic,
            self.pdk,
            stranded_path,
            wd_b,
            idealsub=True,
            extra_cmds=pt_cmds + "extresist debug on\n",
        )
        self._assert_clean_log(log_b_no)
        self._assert_clean_log(log_b)
        self.assertIn(
            "Ideal substrate falling back to standard extraction for vss", log_b_no
        )
        self.assertIn(
            "Ideal substrate falling back to standard extraction for vss", log_b
        )
        self.assertEqual(ext_b_no, ext_b_pt)
        self.assertEqual(sp_b_no, sp_b_pt)
        pts_files_b = list(wd_b.glob("*.res.points"))
        self.assertEqual(len(pts_files_b), 1, pts_files_b)
        pts_b = pts_files_b[0].read_text()
        self.assertNotIn("unbound", pts_b, pts_b)
        self.assertNotIn("missing", pts_b, pts_b)
        self.assertRegex(pts_b, r'point "p0" \S+ \S+ nodes [1-9]')
        self.assertRegex(pts_b, r'point "p1" \S+ \S+ nodes [1-9]')
        self.assertIn("end 2 ", pts_b, pts_b)

    def test_mixed_contacted_and_uncontacted_taps(self) -> None:
        """When one vss island has contacted psc taps and another has a
        directly pinned uncontacted psd tap, devices near each island attach
        to their own nearest tap rather than ignoring the uncontacted island."""
        mixed_base, _ = self._two_unit_gds(
            "mixed_taps", bridge_um=None, second_vss_pin=True, gap_um=20.0
        )
        lib = gdstk.read_gds(str(mixed_base))
        top = lib.top_level()[0]
        assert isinstance(top, gdstk.Cell)
        layers = {layer.name: layer for layer in self.pdk.descriptor.layout.layers}
        diff_l = layers["diff"].gds
        tap_layer = layers["tap"] if "tap" in layers else layers["diff"]
        tap_gds = tap_layer.gds
        keep_rail = {
            (tap_gds.layer, tap_gds.datatype),
            (layers["pplus"].gds.layer, layers["pplus"].gds.datatype),
        }

        vss_labs = sorted(
            (lab for lab in top.labels if lab.text == "vss"),
            key=lambda lab: lab.origin[0],
        )
        self.assertEqual(len(vss_labs), 2)
        mid_x = 0.5 * (vss_labs[0].origin[0] + vss_labs[1].origin[0])
        mos_diffs = [
            b
            for p in top.polygons
            if (p.layer, p.datatype) == (diff_l.layer, diff_l.datatype)
            and (b := p.bounding_box()) is not None
            and b[0][0] > mid_x
        ]
        mos_y0 = max(mos_diffs, key=lambda b: b[1][1])[0][1]

        # Strip contacts/li1/m1/m1.pin from ONLY the right unit's tap rail,
        # leaving the left unit's contacted psc+m1 tap rail intact.
        right_taps: list[tuple[tuple[float, float], tuple[float, float]]] = []
        for p in list(top.polygons):
            pb = p.bounding_box()
            if pb is None or pb[0][0] <= mid_x or pb[1][1] >= mos_y0 - 0.01:
                continue
            if (p.layer, p.datatype) == (tap_gds.layer, tap_gds.datatype):
                right_taps.append(pb)
            if (p.layer, p.datatype) not in keep_rail:
                top.remove(p)
        assert right_taps, "expected right-island tap diffusion polygon"
        top.remove(vss_labs[1])
        rtb = right_taps[0]
        rtx = 0.5 * (rtb[0][0] + rtb[1][0])
        rty = 0.5 * (rtb[0][1] + rtb[1][1])

        mixed_path = self.root / "mixed_taps_edited.gds"
        lib.write_gds(str(mixed_path))
        extra = (
            f"box {rtx - 0.05:.3f}um {rty - 0.05:.3f}um {rtx + 0.05:.3f}um {rty + 0.05:.3f}um\n"
            "label vss c psd\n"
            "port make\n"
            "extresist debug on\n"
        )
        sp_on, _, log_on = _extract_raw(
            self.magic,
            self.pdk,
            mixed_path,
            self.root / "mixed_on",
            idealsub=True,
            extra_cmds=extra,
        )
        self._assert_clean_log(log_on)
        self.assertNotIn("Ideal substrate falling back", log_on)

        # Partition the 8 MOSFETs into left (suffix _0, contacted tap) and
        # right (suffix _1, directly pinned uncontacted psd tap).
        left_r: list[float] = []
        right_r: list[float] = []
        for line in sp_on.splitlines():
            words = line.split()
            if (
                len(words) >= 6
                and words[0].startswith("X")
                and "nfet" in words[5].lower()
            ):
                r = _resistance_between(sp_on, words[4], "vss")
                if "_0" in words[2]:
                    left_r.append(r)
                elif "_1" in words[2]:
                    right_r.append(r)
        self.assertEqual(len(left_r), 4, left_r)
        self.assertEqual(len(right_r), 4, right_r)
        if self.pdk.name == "gf180mcuD":
            self.assertTrue(all(0.05 < r < 20.0 for r in left_r), left_r)
            self.assertTrue(all(0.001 < r < 0.05 for r in right_r), right_r)
        else:
            self.assertTrue(all(15.0 < r < 200.0 for r in left_r), left_r)
            self.assertTrue(all(r == 0.0 for r in right_r), right_r)

    def test_multi_island_positive_mindelay(self) -> None:
        """Multi-island ideal-substrate nets extract cleanly with positive
        extresist mindelay (calculating TDi and pruning each island from its
        own origin without Missing TDi internal errors)."""
        multi_path, _ = self._two_unit_gds(
            "mindelay_multi", bridge_um=None, second_vss_pin=True, gap_um=20.0
        )
        for tag, delay_ps in (("small", "0.001"), ("large", "1000")):
            sp, _, log = _extract_raw(
                self.magic,
                self.pdk,
                multi_path,
                self.root / f"mindelay_{tag}",
                idealsub=True,
                extra_cmds=f"extresist mindelay {delay_ps}\nextresist debug on\n",
            )
            self._assert_clean_log(log)
            self.assertNotIn("Missing TDi", log, log)
            self.assertNotIn("Internal Error", log, log)
            self.assertNotIn("Ideal substrate falling back", log, log)
            bulks = _mosfet_bulks(sp, cell_substr="nfet")
            self.assertEqual(len(bulks), 8)
            for _, bulk in bulks:
                r = _resistance_between(sp, bulk, "vss")
                self.assertGreaterEqual(r, 0.0)
                self.assertLess(r, 200.0, r)


def main(argv: list[str]) -> int:
    global PDK, MAGIC
    PDK, MAGIC = argv[1], argv[2]
    unittest.main(argv=[argv[0], *argv[3:]])
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
