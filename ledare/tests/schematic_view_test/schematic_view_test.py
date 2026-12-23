# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""The schematic views that the build writes of latch.schi's blocks and of
ledare/tests/schi_geometry_test's chain (ledare/view/schematic).

That each lists the file's intents in their groups, with their reasons and
places, marks a present intent's parts and nets and no absent one's, keeps
every style rule under its root and loads nothing, and holds Alpine once as
a page and never as a fragment. The script's behaviour is
ledare/view/schematic/schematic_view_test.mjs's.
"""

import argparse
import html
import json
import re
import sys
import unittest
from pathlib import Path

from python.runfiles import Runfiles

# The views' paths in the runfiles, by flag.
_PATHS: dict[str, str] = {}

# A text of Alpine's own, which its build holds once.
_ALPINE = "Alpine has already been initialized"


def _read(flag: str) -> str:
    runfiles = Runfiles.Create()
    assert runfiles is not None
    path = runfiles.Rlocation(_PATHS[flag])
    assert path is not None, _PATHS[flag]
    return Path(path).read_text(encoding="utf-8")


def _model(view: str) -> dict[str, object]:
    found = re.search(r'<script type="application/json">(.*?)</script>', view, re.S)
    assert found is not None, "no model"
    model: dict[str, object] = json.loads(found.group(1))
    return model


def _root_id(view: str) -> str:
    found = re.search(r'<div id="([^"]+)" class="ledare-view schematic-view"', view)
    assert found is not None, "no root"
    return found.group(1)


def _selectors(view: str) -> list[str]:
    """Every selector of every rule of the view's `<style>` elements."""
    selectors: list[str] = []
    for css in re.findall(r"<style>(.*?)</style>", view, re.S):
        for rule in css.split("}"):
            if "{" not in rule:
                continue
            listed = rule.split("{", 1)[0]
            depth, start = 0, 0
            for at, character in enumerate(listed):
                if character == "(":
                    depth += 1
                elif character == ")":
                    depth -= 1
                elif character == "," and depth == 0:
                    selectors.append(listed[start:at].strip())
                    start = at + 1
            selectors.append(listed[start:].strip())
    return [selector for selector in selectors if selector]


def _entry(view: str, kind: str, name: str) -> str:
    """The text of the inspector's entry of `kind` and `name`."""
    found = re.search(
        rf'<div class="entry" data-kind="{kind}" data-name="{re.escape(name)}"[^>]*>(.*?)'
        rf'(?=<div class="entry" |</div><div class="sidebar">)',
        view,
        re.S,
    )
    assert found is not None, (kind, name)
    return html.unescape(re.sub(r"<[^>]+>", " ", found.group(1)))


def _groups(view: str) -> list[tuple[str, list[str]]]:
    """Each group of the intents: its label and its rows' labels."""
    groups = []
    for label, items in re.findall(
        r'<li class="group[^"]*"><div class="label">([^<]*)</div><div class="items">(.*?)</div></li>',
        view,
        re.S,
    ):
        rows = re.findall(r'<span class="main-lbl">([^<]*)</span>', items)
        groups.append((html.unescape(label), [html.unescape(row) for row in rows]))
    return groups


class SchematicViewTest(unittest.TestCase):
    def test_a_page_holds_alpine_once_and_a_fragment_none(self) -> None:
        page = _read("latch_page")
        self.assertTrue(page.startswith("<!DOCTYPE html>"))
        self.assertEqual(page.count(_ALPINE), 1)
        self.assertLess(
            page.index('class="ledare-view schematic-view"'), page.index(_ALPINE)
        )
        for flag in ("latch_fragment", "short_fragment", "gf180_fragment"):
            fragment = _read(flag)
            self.assertTrue(fragment.startswith("<div id="), flag)
            self.assertNotIn(_ALPINE, fragment, flag)

    def test_every_rule_is_under_the_root_and_nothing_is_loaded(self) -> None:
        for flag in (
            "latch_page",
            "latch_fragment",
            "chain_page",
            "hier_page",
            "hier_fragment",
        ):
            view = _read(flag)
            _root_id(view)
            # Every fragment `<style>` is encapsulated inside Declarative Shadow DOM.
            tpl_start = view.index('<template shadowrootmode="open">')
            tpl_end = view.rindex("</template>")
            shadow = view[tpl_start:tpl_end]
            outside = view[:tpl_start] + view[tpl_end:]
            shadow_selectors = _selectors(shadow)
            self.assertGreater(len(shadow_selectors), 80, flag)
            # Outside the shadow template, only a standalone page's `:root`/`body`
            # skeleton rules may appear.
            for selector in _selectors(outside):
                self.assertTrue(
                    selector.startswith(":root") or selector == "body",
                    f"{flag}: light-DOM selector `{selector}`",
                )
            # The drawing's rules stay under `svg.schematic`, so none styles
            # the panel's HTML.
            self.assertIn("svg.schematic .wire", shadow_selectors)
            self.assertNotIn(".wire", shadow_selectors)
            # What the view writes, a page's Alpine aside, whose own text
            # names its docs' pages.
            own_text = view
            alpine = view.find(_ALPINE)
            if alpine >= 0:
                start = view.rindex("<script>", 0, alpine)
                own_text = view[:start] + view[view.index("</script>", alpine) :]
            for loads in (" src=", " href=", "@import", "https://"):
                self.assertNotIn(loads, own_text, f"{flag}: {loads}")
            # A `url(` names an element of the fragment's own, an intent's
            # clip path, never a resource.
            self.assertEqual(
                own_text.count("url("), own_text.count("url(#"), f"{flag}: url("
            )

    def test_the_intents_are_grouped_with_their_reasons(self) -> None:
        latch = _read("latch_fragment")
        self.assertEqual(
            _groups(latch),
            [
                ("Mirrored pairs", ["M1 ⇄ M2", "R1 ⇄ R2"]),
                ("Matched, precise", ["M1 M2"]),
                ("Matched, minimal", ["R1 R2"]),
                ("Dummy switches", ["MD for M4"]),
                ("Resistance-critical nets", ["M1.s"]),
                ("Sensitive nets", ["outn"]),
                ("Aging-critical devices", ["M3"]),
            ],
        )
        # The short use's pair is moderate, and it lacks the aging intent.
        short = _read("short_fragment")
        self.assertEqual(
            _groups(short)[1:3],
            [("Matched, moderate", ["M1 M2"]), ("Matched, minimal", ["R1 R2"])],
        )
        self.assertEqual(_groups(short)[-1], ("Not in this variant", ["M3"]))

        # Each intent's entry: its declaration as the file states it, its
        # reason and its place.
        preset = _entry(latch, "intent", "2")
        self.assertIn(
            'preset_match([part("M1"), part("M2")], level = p().input_matching)', preset
        )
        self.assertIn("The pair at the level that its use asks for", preset)
        self.assertIn("latch.schi:83", preset)
        self.assertIn("Its declaration gives no reason.", _entry(latch, "intent", "1"))
        aging = _entry(short, "intent", "7")
        self.assertIn('aging_critical(part("M3"), when = long_life)', aging)
        self.assertIn(
            "This variant lacks it: its  when ,  long_life , is false here.", aging
        )
        self.assertNotIn("This variant lacks it", _entry(latch, "intent", "7"))
        two = _entry(latch, "intent", "5")
        self.assertIn("The tail's drop takes the pair's headroom.", two)
        self.assertIn("A second paragraph, which the view keeps apart.", two)

    def test_the_model_marks_what_a_present_intent_names(self) -> None:
        latch = _model(_read("latch_fragment"))
        short = _model(_read("short_fragment"))
        intents = latch["intents"]
        assert isinstance(intents, list)
        self.assertEqual(
            intents[0], {"parts": ["M1", "M2"], "nets": [], "present": True}
        )
        self.assertEqual(
            intents[4], {"parts": ["MD", "M4"], "nets": ["outp"], "present": True}
        )
        self.assertEqual(intents[5], {"parts": [], "nets": ["M1.s"], "present": True})
        self.assertEqual(intents[7], {"parts": ["M3"], "nets": [], "present": True})
        short_intents = short["intents"]
        assert isinstance(short_intents, list)
        self.assertEqual(short_intents[7], {"parts": [], "nets": [], "present": False})
        parts = latch["parts"]
        nets = latch["nets"]
        assert isinstance(parts, list) and isinstance(nets, list)
        self.assertEqual(
            set(parts), {"M1", "M2", "M3", "M4", "MD", "M6", "R1", "R2", "C1"}
        )
        # The ports first, in their flags' order, then the rest.
        self.assertEqual(nets[:4], ["inp", "inn", "outp", "outn"])
        self.assertIn("M1.s", nets)
        # A mark of each present intent with parts: its boxes and a pair's
        # axis. And one group that the script fills with the drawing's wires,
        # clipped to every such intent's boxes, each shown with its intent.
        view = _read("latch_fragment")
        self.assertRegex(
            view,
            r'<g data-intent="0">(<rect [^>]*></rect>){2}<line [^>]*></line></g>',
        )
        self.assertRegex(
            view,
            r'<clipPath class="inside" id="[^"]+-inside">'
            r'(<rect data-intent="\d+" [^>]*></rect>)+</clipPath>'
            r'<g class="frame-wires" clip-path="url\(#[^"]+-inside\)"></g>',
        )
        self.assertNotIn('<g data-intent="7">', _read("short_fragment"))

    def test_parts_and_nets_have_entries(self) -> None:
        latch = _read("latch_fragment")
        m1 = _entry(latch, "part", "M1")
        for said in (
            "nmos",
            "core",
            "latch.schi:",
            "Terminals",
            "inp",
            "Intents",
            "precise",
        ):
            self.assertIn(said, m1)
        outn = _entry(latch, "net", "outn")
        self.assertIn("output port", outn)
        self.assertIn("Connects", outn)
        self.assertIn("sensitive outn", outn)
        # The badge names the block and its process.
        self.assertIn("latch · gf180mcuD", html.unescape(_read("gf180_fragment")))

    def test_a_child_block_is_a_part_of_its_own(self) -> None:
        chain = _read("chain_page")
        for name in ("X1", "X2"):
            entry = _entry(chain, "part", name)
            self.assertIn("block", entry)
            self.assertIn("Open", entry)
            self.assertIn("vin", entry)
        self.assertIn('class="part instance" data-part="X1"', chain)
        self.assertIn("The schematic states no intents.", chain)
        # Both X1 and X2 instantiate `:stage`: stage is embedded once.
        self.assertEqual(chain.count('<template class="level-tpl"'), 1)

    def test_hierarchy_embeds_distinct_modules_once_and_explains_script_children(
        self,
    ) -> None:
        for flag in ("hier_page", "hier_fragment", "hier_v2_page"):
            view = _read(flag)
            data = _model(view)
            modules = data["modules"]
            assert isinstance(modules, list)
            # Three distinct drawn descendants: sub_mid, sub_leaf (shared), sub_leaf_wide.
            self.assertEqual(len(modules), 3, flag)
            self.assertEqual(view.count('<template class="level-tpl"'), 3, flag)
            titles = [m["title"] for m in modules]
            self.assertEqual(
                set(titles), {"sub_mid", "sub_leaf", "sub_leaf_wide"}, flag
            )
            # Script child `US` is not descendable, states why, and shows its
            # declared port group wired onto parent nets.
            us = _entry(view, "part", "US")
            self.assertIn("script_stub.schi.star", us)
            self.assertNotIn("Open", us)
            self.assertIn("io (2)", us)
            self.assertIn("vin→", us)
            self.assertIn("n2", us)
            self.assertIn("vout→", us)
            # Drawn children U1 and U2 have Open buttons.
            self.assertIn("Open", _entry(view, "part", "U1"))
            self.assertIn("Open", _entry(view, "part", "U2"))

    def test_port_groups_appear_in_ports_tab_inspector_and_json(self) -> None:
        grouped = _read("grouped_fragment")
        data = _model(grouped)
        self.assertEqual(data["portGroups"], {"inputs": ["a", "b"]})
        self.assertIn('data-tab="intents"', grouped)
        self.assertIn('data-tab="ports"', grouped)
        self.assertIn('data-port-group="inputs"', grouped)
        pg = _entry(grouped, "port-group", "inputs")
        self.assertIn("port group", pg)
        self.assertIn("2 ports", pg)
        self.assertIn("grouped.schi:", pg)
        net_a = _entry(grouped, "net", "a")
        self.assertIn("Group", net_a)
        self.assertIn("inputs", net_a)
        self.assertIn("grouped.schi:", net_a)


def main() -> None:
    parser = argparse.ArgumentParser()
    for flag in (
        "latch-page",
        "latch-fragment",
        "short-fragment",
        "gf180-fragment",
        "chain-page",
        "hier-page",
        "hier-fragment",
        "hier-v2-page",
        "grouped-fragment",
    ):
        parser.add_argument(f"--{flag}", required=True)
    arguments, rest = parser.parse_known_args()
    _PATHS.update(vars(arguments))
    unittest.main(argv=[sys.argv[0], *rest])


if __name__ == "__main__":
    main()
