# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end tests of the unified interactive layout viewer on real blocks.

Checks passive device ownership (`voltage_divider`, `cdac`), full-viewer vs.
Mask-only child-block net-highlight parity (`dac_comparator`), and derived
stick-source provenance (`dac_comparator`).
"""

import json
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles


def _load_html(rlocation: str) -> str:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    return Path(resolved).read_text(encoding="utf-8")


def _load_scene_json(rlocation: str) -> dict[str, object]:
    html = _load_html(rlocation)
    match = re.search(
        r'<script type="application/json">(.*?)</script>', html, re.DOTALL
    )
    assert match is not None, f"missing embedded scene JSON in {rlocation}"
    parsed: dict[str, object] = json.loads(match.group(1))
    return parsed


class LayoutViewBlocksTest(unittest.TestCase):
    _paths: dict[str, str] = {}

    def test_voltage_divider_resistor_ownership_is_per_device(self) -> None:
        for key in ("vd_view", "vd_gds_view"):
            data = _load_scene_json(self._paths[key])
            devices = data["devices"]
            assert isinstance(devices, list)
            mask_polys = data["maskPolys"]
            assert isinstance(mask_polys, list)
            by_name = {d["name"]: (i, d) for i, d in enumerate(devices)}
            self.assertEqual(set(by_name), {"R0", "R1", "R2"})

            x_spans: list[tuple[float, float]] = []
            for name in ("R0", "R1", "R2"):
                idx, dev = by_name[name]
                p_box = dev["pBox"]
                self.assertGreater(p_box[2], p_box[0], f"{key}: {name} pBox empty")
                self.assertGreater(p_box[3], p_box[1], f"{key}: {name} pBox empty")
                x_spans.append((p_box[0], p_box[2]))
                dev_mask = [p for p in mask_polys if p[3] == idx]
                self.assertGreater(len(dev_mask), 0, f"{key}: {name} missing maskPolys")
                if key == "vd_view":
                    l_box = dev["lBox"]
                    self.assertGreater(l_box[2], l_box[0])
                    l_polys = data["lPolys"]
                    p_polys = data["pPolys"]
                    assert isinstance(l_polys, list)
                    assert isinstance(p_polys, list)
                    self.assertTrue(
                        any(p[3] == idx for p in l_polys),
                        f"{name} missing lPolys",
                    )
                    self.assertTrue(
                        any(p[3] == idx for p in p_polys),
                        f"{name} missing pPolys",
                    )
            # R0, R1, and R2 occupy strictly disjoint x intervals.
            x_spans.sort()
            self.assertLess(x_spans[0][1], x_spans[1][0])
            self.assertLess(x_spans[1][1], x_spans[2][0])

    def test_cdac_capacitor_ownership_matches_binary_weights(self) -> None:
        expected_plates = {
            "C0": 1,
            "C1": 2,
            "C2": 4,
            "C3": 8,
            "C4": 16,
            "CD": 1,
        }
        for key in ("cdac_gds_view", "cdac_view"):
            data = _load_scene_json(self._paths[key])
            devices = data["devices"]
            mask_polys = data["maskPolys"]
            assert isinstance(devices, list)
            assert isinstance(mask_polys, list)
            by_name = {d["name"]: i for i, d in enumerate(devices)}
            for name, count in expected_plates.items():
                self.assertIn(name, by_name, f"{key}: missing {name}")
                idx = by_name[name]
                # Count capm (89/44 on sky130A) loops owned by this capacitor.
                cap_loops = sum(
                    len(p[1])
                    for p in mask_polys
                    if p[3] == idx and len(p) > 5 and p[5] == "89/44"
                )
                self.assertEqual(
                    cap_loops,
                    count,
                    f"{key}: {name} expected {count} capm plates, got {cap_loops}",
                )

    def test_dac_comparator_mask_child_net_parity_and_derived_provenance(
        self,
    ) -> None:
        full = _load_scene_json(self._paths["dc_view"])
        gds_only = _load_scene_json(self._paths["dc_gds_view"])

        full_nets = full["nets"]
        gds_nets = gds_only["nets"]
        full_mask = full["maskPolys"]
        gds_mask = gds_only["maskPolys"]
        assert isinstance(full_nets, list)
        assert isinstance(gds_nets, list)
        assert isinstance(full_mask, list)
        assert isinstance(gds_mask, list)

        for net_name in ("outn", "outp", "clk", "clkb"):
            fi = next(i for i, n in enumerate(full_nets) if n["name"] == net_name)
            gi = next(i for i, n in enumerate(gds_nets) if n["name"] == net_name)
            f_keys = sorted({p[5] for p in full_mask if p[2] == fi and len(p) > 5})
            g_keys = sorted({p[5] for p in gds_mask if p[2] == gi and len(p) > 5})
            self.assertEqual(
                f_keys,
                g_keys,
                f"dac_comparator net {net_name}: full vs gds_view Mask layers differ",
            )
            # Child StrongARM internal layers (diff/poly/licon/li1/mcon/metals)
            # must be present, not only top-level M1.
            self.assertGreaterEqual(
                len(f_keys),
                6,
                f"dac_comparator net {net_name} missing child block Mask layers: {f_keys}",
            )

        # Derived-source provenance: `t_vdd` points to `layout:66` (the derived
        # stick source), never `dac_comparator.stk:8` inside the opening docstring.
        entities = full["entities"]
        assert isinstance(entities, list)
        t_vdd = next(e for e in entities if e["name"] == "t_vdd")
        self.assertEqual(t_vdd["source"], "layout:66")

    def test_dac_comparator_rails_continue_from_both_ends(self) -> None:
        # The comparator's `vdd` and `vss` rail sites continue at both ends.
        # Each end's route leaves its own pin of the run and runs on as the
        # lowering continues it, to the frame's boundary: `vdd` in one piece,
        # and `vss` in two, past the via of the column that joins its run on
        # the way (`vss_left@t_vss`, `vss_right@t_vss`).
        full = _load_scene_json(self._paths["dc_view"])
        boundaries = full["childBoundaries"]
        assert isinstance(boundaries, list)
        comparator = next(cb for cb in boundaries if cb["instance"] == "XC")
        routes = {
            (route["childPort"], route["side"]): route
            for route in comparator["continuedRoutes"]
        }
        self.assertEqual(len(routes), len(comparator["continuedRoutes"]))
        self.assertEqual(
            {
                end: (
                    [piece["segmentName"] for piece in route["pieces"]],
                    route["stoppingTerminal"],
                )
                for end, route in routes.items()
            },
            {
                ("vdd", "left"): (
                    ["supply_run/comparator.XC.vdd.left_end-left"],
                    "boundary `supply_run.left`",
                ),
                ("vdd", "right"): (
                    ["supply_run/comparator.XC.vdd.right_end-right"],
                    "boundary `supply_run.right`",
                ),
                ("vss", "left"): (
                    [
                        "ground_run/comparator.XC.vss.left_end-vss_left",
                        "ground_run/vss_left-left",
                    ],
                    "boundary `ground_run.left`",
                ),
                ("vss", "right"): (
                    [
                        "ground_run/comparator.XC.vss.right_end-vss_right",
                        "ground_run/vss_right-right",
                    ],
                    "boundary `ground_run.right`",
                ),
            },
        )
        for (port, side), route in routes.items():
            for piece in route["pieces"]:
                for key in ("lRect", "pRect"):
                    x0, y0, x1, y1 = piece[key]
                    self.assertTrue(
                        x1 > x0 and y1 > y0,
                        f"XC.{port} {side}: {key} of {piece['segmentName']} is empty: {piece[key]}",
                    )
        for port in ("vdd", "vss"):
            for key in ("lRect", "pRect"):
                left = [piece[key] for piece in routes[(port, "left")]["pieces"]]
                right = [piece[key] for piece in routes[(port, "right")]["pieces"]]
                # A rail's left route stands left of its right route, and
                # each route's pieces follow one another outward from the
                # comparator, in both frames.
                self.assertLess(
                    max(rect[2] for rect in left),
                    min(rect[0] for rect in right),
                    f"XC.{port}: {key}",
                )
                for inner, outer in zip(left, left[1:]):
                    self.assertLessEqual(outer[2], inner[2], f"XC.{port} left: {key}")
                    self.assertLess(outer[0], inner[0], f"XC.{port} left: {key}")
                for inner, outer in zip(right, right[1:]):
                    self.assertGreaterEqual(
                        outer[0], inner[0], f"XC.{port} right: {key}"
                    )
                    self.assertGreater(outer[2], inner[2], f"XC.{port} right: {key}")

    def test_views_emit_package_qualified_probe_groups(self) -> None:
        expected = {
            "vd_view": "//blocks/voltage_divider:voltage_divider@sky130A",
            "vd_gds_view": "//blocks/voltage_divider:voltage_divider@sky130A",
            "cdac_view": "//blocks/cdac:cdac@sky130A",
            "cdac_gds_view": "//blocks/cdac:cdac@sky130A",
            "dc_view": "//blocks/dac_comparator:dac_comparator@sky130A",
            "dc_gds_view": "//blocks/dac_comparator:dac_comparator@sky130A",
        }
        for key, group in expected.items():
            html = _load_html(self._paths[key])
            self.assertIn(
                f'data-probe-group="{group}"',
                html,
                f"{key} missing package-qualified probe group {group}",
            )

    def test_fragment_output_groups_use_full_and_compact_heights(self) -> None:
        full_frag = _load_html(self._paths["vd_view_fragment"])
        gds_frag = _load_html(self._paths["vd_gds_view_fragment"])
        for key, frag in (
            ("vd_view_fragment", full_frag),
            ("vd_gds_view_fragment", gds_frag),
        ):
            self.assertFalse(frag.lstrip().startswith("<!DOCTYPE"), key)
            self.assertNotIn("Alpine has already been initialized", frag, key)
            self.assertIn('class="ledare-view layout-view"', frag, key)
        self.assertIn('style="display:block;height:640px"', full_frag)
        self.assertIn('style="display:block;height:480px"', gds_frag)

    def test_port_groups_emitted_in_declaration_order_for_grouped_and_ungrouped_blocks(
        self,
    ) -> None:
        # CDAC carries the ordered `bottom_plates` port group in both full and GDS views.
        for key in ("cdac_view", "cdac_gds_view"):
            data = _load_scene_json(self._paths[key])
            ports = data["ports"]
            groups = data["portGroups"]
            assert isinstance(ports, list) and isinstance(groups, list)
            self.assertEqual([g["name"] for g in groups], ["bottom_plates"])
            member_names = [ports[i]["name"] for i in groups[0]["ports"]]
            self.assertEqual(member_names, ["b0", "b1", "b2", "b3", "b4", "bd"])
            for i in groups[0]["ports"]:
                self.assertGreater(
                    len(ports[i]["pins"]),
                    0,
                    f"{key}: bottom plate {ports[i]['name']} missing pin geometry",
                )

        # DAC comparator carries `positive` and `negative` in schematic declaration order.
        for key in ("dc_view", "dc_gds_view"):
            data = _load_scene_json(self._paths[key])
            ports = data["ports"]
            groups = data["portGroups"]
            assert isinstance(ports, list) and isinstance(groups, list)
            self.assertEqual([g["name"] for g in groups], ["positive", "negative"])
            pos = [ports[i]["name"] for i in groups[0]["ports"]]
            neg = [ports[i]["name"] for i in groups[1]["ports"]]
            self.assertEqual(pos, ["b0p", "b1p", "b2p", "b3p", "b4p", "bdp"])
            self.assertEqual(neg, ["b0n", "b1n", "b2n", "b3n", "b4n", "bdn"])

        # Ungrouped block (`voltage_divider`) emits flat ports and omits `portGroups`.
        vd = _load_scene_json(self._paths["vd_gds_view"])
        vd_ports = vd["ports"]
        assert isinstance(vd_ports, list)
        self.assertGreater(len(vd_ports), 0)
        self.assertNotIn("portGroups", vd)


if __name__ == "__main__":
    remaining = [sys.argv[0]]
    for arg in sys.argv[1:]:
        if "=" in arg and not arg.startswith("-"):
            k, v = arg.split("=", 1)
            LayoutViewBlocksTest._paths[k] = v
        else:
            remaining.append(arg)
    unittest.main(argv=remaining)
