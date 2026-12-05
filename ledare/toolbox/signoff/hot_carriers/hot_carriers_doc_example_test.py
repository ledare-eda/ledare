# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds the `hot_carriers_config`, `hot_carriers_tool` and `ledare_check`
example of `docs/pdks.md` to the real targets of this package, which the
build analyses and builds, and its `load()` of the toolbox's macros to name
both, so that a renamed attribute, target or macro fails here."""

from __future__ import annotations

import ast
import os
import re
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.hot_carriers import hot_carriers_config_pb2

_RUNFILES = runfiles.Create()
_STARLARK = re.compile(r"^```starlark\s*\n(.*?)^```\s*$", re.MULTILINE | re.DOTALL)
_TOOLS = "@ledare//ledare/toolbox/signoff:tools.bzl"
_PDK = "@ledare//ledare:pdk.bzl"


def _rlocation(variable: str) -> Path:
    assert _RUNFILES is not None
    located = _RUNFILES.Rlocation(os.environ[variable])
    assert located is not None, f"{variable} is not in the runfiles"
    return Path(located)


def _calls(source: str, function: str) -> list[dict[str, object]]:
    """Each top-level `function(...)` of `source`, its keywords' literals."""
    tree = ast.parse(re.sub(r"^\s*\.\.\.\s*$", "", source, flags=re.MULTILINE))
    found: list[dict[str, object]] = []
    for node in tree.body:
        call = node.value if isinstance(node, ast.Expr) else None
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Name)
            and call.func.id == function
        ):
            found.append(
                {kw.arg: ast.literal_eval(kw.value) for kw in call.keywords if kw.arg}
            )
    return found


def _loaded(source: str, bzl: str) -> list[str]:
    """The names that `source`'s top-level `load(bzl, ...)` loads."""
    tree = ast.parse(re.sub(r"^\s*\.\.\.\s*$", "", source, flags=re.MULTILINE))
    for node in tree.body:
        call = node.value if isinstance(node, ast.Expr) else None
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Name)
            and call.func.id == "load"
            and ast.literal_eval(call.args[0]) == bzl
        ):
            return [ast.literal_eval(arg) for arg in call.args[1:]]
    return []


def _one(
    test: unittest.TestCase, found: list[dict[str, object]], what: str
) -> dict[str, object]:
    test.assertEqual(len(found), 1, f"expected one {what}, found {len(found)}")
    return found[0]


def _validate(test: unittest.TestCase, doc: str, build: str) -> None:
    blocks = _STARLARK.findall(doc)
    snippet = next(block for block in blocks if "hot_carriers_config(" in block)
    test.assertIn("hot_carriers_config", _loaded(snippet, _TOOLS))
    test.assertIn("hot_carriers_tool", _loaded(snippet, _TOOLS))
    test.assertIn("ledare_check", _loaded(snippet, _PDK))
    test.assertIn("ledare_pdk", _loaded(snippet, _PDK))
    config = _one(test, _calls(snippet, "hot_carriers_config"), "hot_carriers_config")
    tool = _one(test, _calls(snippet, "hot_carriers_tool"), "hot_carriers_tool")
    check = _one(
        test,
        [c for c in _calls(snippet, "ledare_check") if c.get("name") == "hot_carriers"],
        "ledare_check of hot_carriers",
    )
    pdk = _one(test, _calls(snippet, "ledare_pdk"), "ledare_pdk")

    def real(function: str, name: object) -> dict[str, object]:
        found = [c for c in _calls(build, function) if c.get("name") == name]
        return {
            k: v
            for k, v in _one(test, found, f"{function}({name})").items()
            if k != "testonly"
        }

    built = real("hot_carriers_config", config["name"])
    test.assertEqual(set(config), set(built))
    test.assertIsInstance(config["src"], str)
    test.assertIsInstance(built["src"], str)
    test.assertEqual(f"testdata/{config['src']}", built["src"])
    test.assertEqual(config["estimates"], built["estimates"])
    test.assertEqual(tool, real("hot_carriers_tool", tool["name"]))
    test.assertEqual(tool["config"], [f":{config['name']}"])
    test.assertEqual(check, real("ledare_check", "hot_carriers"))
    test.assertEqual(check["tool"], f":{tool['name']}")
    pdk_checks = pdk["checks"]
    assert isinstance(pdk_checks, list)
    test.assertIn(":hot_carriers", pdk_checks)


class HotCarriersDocExampleTest(unittest.TestCase):
    def test_the_example_is_this_packages_targets(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        _validate(self, doc, build)
        built = hot_carriers_config_pb2.HotCarriersConfig.FromString(
            _rlocation("DOC_EXAMPLE_BINPB").read_bytes()
        )
        self.assertTrue(built.own.limits.drain.HasField("unchecked"))
        self.assertEqual(built.answers.limits.drain.fraction, 0.5)
        self.assertEqual(built.answers.limits.current.per_square.value, 100)
        self.assertEqual(
            [(fill.estimate, fill.field) for fill in built.fills],
            [("estimated_hot_carriers", "drain")],
        )

    def test_a_renamed_tool_or_macro_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        for old, new in (
            (
                'hot_carriers_tool(\n    name = "hot_carriers_tool",',
                'hot_carriers_tool(\n    name = "renamed_tool",',
            ),
            ('    "hot_carriers_config",\n', '    "renamed_config",\n'),
        ):
            broken = doc.replace(old, new, 1)
            self.assertNotEqual(broken, doc)
            with self.subTest(old=old), self.assertRaises(AssertionError):
                _validate(self, broken, build)

    def test_load_without_at_ledare_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        for mod in (_TOOLS, _PDK):
            with self.subTest(module=mod):
                broken = doc.replace(f'"{mod}"', f'"{mod.removeprefix("@ledare")}"', 1)
                self.assertNotEqual(broken, doc)
                with self.assertRaises(AssertionError):
                    _validate(self, broken, build)

    def test_wrong_source_directory_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        for replacement in (
            'src = "wrong_dir/my_pdk_hot_carriers.txtpb"',
            'src = "testdata/my_pdk_hot_carriers.txtpb"',
        ):
            with self.subTest(replacement=replacement):
                broken = doc.replace(
                    'src = "my_pdk_hot_carriers.txtpb"', replacement, 1
                )
                self.assertNotEqual(broken, doc)
                with self.assertRaises(AssertionError):
                    _validate(self, broken, build)


if __name__ == "__main__":
    unittest.main()
