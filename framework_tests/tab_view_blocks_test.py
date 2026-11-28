"""End-to-end composition of real block view fragments with `ledare/view/tabs`.

Composes the Miller OTA's schematic, layout, and spec view fragments using the
`//ledare/view/tabs:tab_view` CLI and checks that the resulting standalone HTML
page supplies Alpine once after the fragment, keeps all three views in
light-DOM tab panels under the same probe group, and preserves the full layout
view height.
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
                    f"--tab=Parameters={parameters}",
                    f"--tab=Schematic={schematic}",
                    f"--tab=Layout={layout}",
                    f"--tab=Spec={spec}",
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
        self.assertIn('id="tab-0"', page)
        self.assertIn('aria-controls="panel-0"', page)
        self.assertIn('id="panel-0" role="tabpanel"', page)
        self.assertIn('aria-labelledby="tab-0"', page)
        self.assertIn('<slot name="panel-0"></slot>', page)
        self.assertIn('slot="panel-0" class="tab-pane"', page)
        self.assertIn('class="ledare-view parameters-view"', page)
        self.assertIn('class="ledare-view schematic-view"', page)
        self.assertIn('class="ledare-view layout-view"', page)
        self.assertIn('class="ledare-view bench-view"', page)
        self.assertIn('style="display:block;height:640px"', page)
        # Every embedded view fragment carries the same probe group so
        # cross-probing works across tabs (plus the spec view's embedded GDS).
        self.assertGreaterEqual(
            page.count('data-probe-group="//blocks/miller_ota:miller_ota@sky130A"'),
            4,
        )
        # Panels live in light DOM after the tab view's shadow template.
        tab_view_pos = page.index('class="ledare-view tab-view"')
        tpl_end = page.index("</template>", tab_view_pos)
        parameters_pos = page.index('class="ledare-view parameters-view"')
        schematic_pos = page.index('class="ledare-view schematic-view"')
        layout_pos = page.index('class="ledare-view layout-view"')
        spec_pos = page.index('class="ledare-view bench-view"')
        alpine_pos = page.index("Alpine has already been initialized")
        self.assertLess(tpl_end, parameters_pos)
        self.assertLess(parameters_pos, schematic_pos)
        self.assertLess(schematic_pos, layout_pos)
        self.assertLess(layout_pos, spec_pos)
        self.assertLess(spec_pos, alpine_pos)


if __name__ == "__main__":
    remaining = [sys.argv[0]]
    for arg in sys.argv[1:]:
        if "=" in arg and not arg.startswith("-"):
            k, v = arg.split("=", 1)
            TabViewBlocksTest._paths[k] = v
        else:
            remaining.append(arg)
    unittest.main(argv=remaining)
