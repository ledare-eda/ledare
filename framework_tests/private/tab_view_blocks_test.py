# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""End-to-end composition of real block view fragments with `ledare/view/tabs`.

Verifies manual CLI composition via `//ledare/view/tabs:tab_view` (including
Schematic, Parameters & Requirements, Layout, Verification, and Signoff) as well as
the built-in `<name>_<pdk>_info_view` target (both standalone page and
composable `fragment` output group) on real blocks.
"""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from python.runfiles import Runfiles


def _path(rlocation: str) -> Path:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    resolved = runfiles.Rlocation(rlocation)
    assert resolved is not None, f"missing runfile {rlocation}"
    return Path(resolved)


class TabViewBlocksTest(unittest.TestCase):
    _paths: dict[str, str] = {}

    def _assert_five_tab_page(self, page: str, title: str, probe_group: str) -> None:
        self.assertTrue(page.startswith("<!DOCTYPE html>"))
        self.assertIn(f"<title>{title}</title>", page)
        self.assertEqual(page.count("Alpine has already been initialized"), 1)
        self.assertIn('class="ledare-view tab-view"', page)
        for index, label in enumerate(
            [
                "Schematic",
                "Parameters &amp; Requirements",
                "Layout",
                "Verification",
                "Signoff",
            ]
        ):
            selected = "true" if index == 0 else "false"
            tabindex = "0" if index == 0 else "-1"
            self.assertIn(
                f'id="tab-{index}" type="button" role="tab" data-tab="{index}" '
                f'aria-selected="{selected}" aria-controls="panel-{index}" '
                f'tabindex="{tabindex}"><span class="tab-label">{label}</span>',
                page,
            )
            self.assertIn(f'id="panel-{index}" role="tabpanel"', page)
            self.assertIn(f'aria-labelledby="tab-{index}"', page)
            self.assertIn(f'<slot name="panel-{index}"></slot>', page)
            self.assertIn(f'slot="panel-{index}" class="tab-pane"', page)
        self.assertIn('class="ledare-view schematic-view"', page)
        self.assertIn('class="ledare-view parameters-view"', page)
        self.assertIn('class="ledare-view layout-view"', page)
        self.assertIn('class="ledare-view bench-view"', page)
        self.assertIn('class="ledare-view signoff-view"', page)
        self.assertIn('style="display:block;height:640px"', page)
        # Every embedded view fragment carries the same probe group (plus the
        # spec and signoff views' embedded Mask layout fragments).
        self.assertGreaterEqual(
            page.count(f'data-probe-group="{probe_group}"'),
            6,
        )
        # Panels live in light DOM after the tab view's shadow template, in
        # tab order, before the single Alpine script.
        tab_view_pos = page.index('class="ledare-view tab-view"')
        tpl_end = page.index("</template>", tab_view_pos)
        schematic_pos = page.index('class="ledare-view schematic-view"')
        parameters_pos = page.index('class="ledare-view parameters-view"')
        layout_pos = page.index('class="ledare-view layout-view"')
        spec_pos = page.index('class="ledare-view bench-view"')
        signoff_pos = page.index('class="ledare-view signoff-view"')
        alpine_pos = page.index("Alpine has already been initialized")
        self.assertLess(tpl_end, schematic_pos)
        self.assertLess(schematic_pos, parameters_pos)
        self.assertLess(parameters_pos, layout_pos)
        self.assertLess(layout_pos, spec_pos)
        self.assertLess(spec_pos, signoff_pos)
        self.assertLess(signoff_pos, alpine_pos)

    def test_composes_real_miller_ota_fragments(self) -> None:
        tab_view = _path(self._paths["tab_view"])
        parameters = _path(self._paths["parameters"])
        schematic = _path(self._paths["schematic"])
        layout = _path(self._paths["layout"])
        spec = _path(self._paths["spec"])
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "miller_ota_tabs.html"
            subprocess.run(
                [
                    str(tab_view),
                    f"--tab=Schematic={schematic}",
                    f"--tab=Parameters & Requirements={parameters}",
                    f"--tab=Layout={layout}",
                    f"--tab=Verification={spec}",
                    "--title=Miller OTA (sky130A)",
                    f"--output={output}",
                ],
                check=True,
            )
            page = output.read_text(encoding="utf-8")

        self.assertTrue(page.startswith("<!DOCTYPE html>"))
        self.assertIn("<title>Miller OTA (sky130A)</title>", page)
        self.assertEqual(page.count("Alpine has already been initialized"), 1)
        self.assertIn('class="ledare-view tab-view"', page)
        self.assertIn("Parameters &amp; Requirements", page)
        self.assertIn('class="ledare-view parameters-view"', page)
        self.assertIn('class="ledare-view schematic-view"', page)
        self.assertIn('class="ledare-view layout-view"', page)
        self.assertIn('class="ledare-view bench-view"', page)
        self.assertIn('style="display:block;height:640px"', page)
        self.assertGreaterEqual(
            page.count('data-probe-group="//blocks/miller_ota:miller_ota@sky130A"'),
            4,
        )

    def test_composes_all_five_real_inverter_fragments_including_signoff(self) -> None:
        tab_view = _path(self._paths["tab_view"])
        with tempfile.TemporaryDirectory() as tmp:
            output = Path(tmp) / "inverter_tabs.html"
            subprocess.run(
                [
                    str(tab_view),
                    f"--tab=Schematic={_path(self._paths['inv_schematic'])}",
                    f"--tab=Parameters & Requirements={_path(self._paths['inv_parameters'])}",
                    f"--tab=Layout={_path(self._paths['inv_layout'])}",
                    f"--tab=Verification={_path(self._paths['inv_spec'])}",
                    f"--tab=Signoff={_path(self._paths['inv_signoff'])}",
                    "--title=Inverter (sky130A)",
                    f"--output={output}",
                ],
                check=True,
            )
            page = output.read_text(encoding="utf-8")

        self._assert_five_tab_page(
            page,
            title="Inverter (sky130A)",
            probe_group="//blocks/inverter:inverter@sky130A",
        )

    def test_builtin_info_view_page_and_fragment_on_inverter(self) -> None:
        page = _path(self._paths["inv_info_view"]).read_text(encoding="utf-8")
        self._assert_five_tab_page(
            page,
            title="inverter (sky130A)",
            probe_group="//blocks/inverter:inverter@sky130A",
        )

        fragment = _path(self._paths["inv_info_view_fragment"]).read_text(
            encoding="utf-8"
        )
        self.assertFalse(fragment.startswith("<!DOCTYPE html>"))
        self.assertEqual(fragment.count("Alpine has already been initialized"), 0)
        self.assertIn('class="ledare-view tab-view"', fragment)
        self.assertIn('class="ledare-view parameters-view"', fragment)
        self.assertIn('class="ledare-view schematic-view"', fragment)
        self.assertIn('class="ledare-view layout-view"', fragment)
        self.assertIn('class="ledare-view bench-view"', fragment)
        self.assertIn('class="ledare-view signoff-view"', fragment)
        self.assertGreaterEqual(
            fragment.count('data-probe-group="//blocks/inverter:inverter@sky130A"'),
            6,
        )


if __name__ == "__main__":
    remaining = [sys.argv[0]]
    for arg in sys.argv[1:]:
        if "=" in arg and not arg.startswith("-"):
            k, v = arg.split("=", 1)
            TabViewBlocksTest._paths[k] = v
        else:
            remaining.append(arg)
    unittest.main(argv=remaining)
