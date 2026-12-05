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
_EXAMPLE_MARKER = "hot_carriers_config("
_TOOLS = "@ledare//ledare/toolbox/signoff:tools.bzl"
_PDK = "@ledare//ledare:pdk.bzl"


def _in_example(doc: str, old: str, new: str) -> str:
    """`doc` with the first `old` replaced by `new` inside the one Starlark
    block that holds `_EXAMPLE_MARKER`, the example that `_validate` checks, so
    that a mutation can't land in another snippet of the guide. It refuses an
    `old` that the block doesn't hold, so a reworded example fails the test that
    mutates it rather than passing it."""
    blocks = [b for b in _STARLARK.findall(doc) if _EXAMPLE_MARKER in b]
    if len(blocks) != 1:
        raise AssertionError(
            f"expected one Starlark block holding {_EXAMPLE_MARKER!r}, found {len(blocks)}"
        )
    block = blocks[0]
    if old not in block:
        raise AssertionError(f"{old!r} is not in the example block")
    return doc.replace(block, block.replace(old, new, 1), 1)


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


def _load_entries(source: str) -> list[tuple[str, str, str]]:
    """Every `(module, local_name, exported_symbol)` entry across all `load()` calls."""
    tree = ast.parse(re.sub(r"^\s*\.\.\.\s*$", "", source, flags=re.MULTILINE))
    entries: list[tuple[str, str, str]] = []
    for node in tree.body:
        call = node.value if isinstance(node, ast.Expr) else None
        if (
            isinstance(call, ast.Call)
            and isinstance(call.func, ast.Name)
            and call.func.id == "load"
            and call.args
        ):
            module = ast.literal_eval(call.args[0])
            if not isinstance(module, str):
                raise AssertionError(f"non-string load() module: {module!r}")
            for arg in call.args[1:]:
                sym = ast.literal_eval(arg)
                if not isinstance(sym, str):
                    raise AssertionError(f"non-string load() symbol: {sym!r}")
                entries.append((module, sym, sym))
            for kw in call.keywords:
                if kw.arg is None:
                    raise AssertionError("unexpected **kwargs in load()")
                sym = ast.literal_eval(kw.value)
                if not isinstance(sym, str):
                    raise AssertionError(f"non-string load() alias: {sym!r}")
                entries.append((module, kw.arg, sym))
    return entries


def _loads_by_module(entries: list[tuple[str, str, str]]) -> dict[str, dict[str, str]]:
    """Maps each `load()` module label to `{local_name: exported_symbol}`."""
    found: dict[str, dict[str, str]] = {}
    for module, local, exported in entries:
        found.setdefault(module, {})[local] = exported
    return found


def _exported_symbols(bzl_source: str) -> set[str]:
    """Top-level public functions and assignments exported by a `.bzl` file."""
    tree = ast.parse(bzl_source)
    exported: set[str] = set()
    for node in tree.body:
        if isinstance(node, ast.FunctionDef) and not node.name.startswith("_"):
            exported.add(node.name)
        elif isinstance(node, ast.Assign):
            for target in node.targets:
                if isinstance(target, ast.Name) and not target.id.startswith("_"):
                    exported.add(target.id)
    return exported


def _one(
    test: unittest.TestCase, found: list[dict[str, object]], what: str
) -> dict[str, object]:
    test.assertEqual(len(found), 1, f"expected one {what}, found {len(found)}")
    return found[0]


def _validate(
    test: unittest.TestCase,
    doc: str,
    build: str,
    tools_bzl: str,
    pdk_bzl: str,
) -> None:
    blocks = _STARLARK.findall(doc)
    snippet = next(block for block in blocks if "hot_carriers_config(" in block)
    doc_load_entries = _load_entries(snippet)
    exports_by_module = {
        _TOOLS: _exported_symbols(tools_bzl),
        _PDK: _exported_symbols(pdk_bzl),
    }
    for mod, local, exported in doc_load_entries:
        test.assertIn(
            mod, exports_by_module, f"docs/pdks.md loads unexpected module {mod!r}"
        )
        test.assertIn(
            exported,
            exports_by_module[mod],
            f"docs/pdks.md loads unknown symbol {exported!r} (as {local!r}) from {mod}",
        )
    doc_loads = _loads_by_module(doc_load_entries)
    test.assertIn(_TOOLS, doc_loads)
    test.assertIn(_PDK, doc_loads)
    test.assertEqual(
        doc_loads[_TOOLS].get("hot_carriers_config"), "hot_carriers_config"
    )
    test.assertEqual(doc_loads[_TOOLS].get("hot_carriers_tool"), "hot_carriers_tool")
    test.assertEqual(doc_loads[_PDK].get("ledare_check"), "ledare_check")
    test.assertEqual(doc_loads[_PDK].get("ledare_pdk"), "ledare_pdk")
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
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        _validate(self, doc, build, tools_bzl, pdk_bzl)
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
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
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
                _validate(self, broken, build, tools_bzl, pdk_bzl)

    def test_load_without_at_ledare_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for mod in (_TOOLS, _PDK):
            with self.subTest(module=mod):
                broken = doc.replace(f'"{mod}"', f'"{mod.removeprefix("@ledare")}"', 1)
                self.assertNotEqual(broken, doc)
                with self.assertRaises(AssertionError):
                    _validate(self, broken, build, tools_bzl, pdk_bzl)

    def test_nonexistent_loaded_symbol_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for old, new in (
            ('"ledare_pdk",\n', '"ledare_pdk",\n    "does_not_exist",\n'),
            ('"hot_carriers_tool",', '"hot_carriers_tool",\n    "does_not_exist",'),
        ):
            with self.subTest(mutation=new):
                broken = _in_example(doc, old, new)
                self.assertNotEqual(broken, doc)
                with self.assertRaises(AssertionError):
                    _validate(self, broken, build, tools_bzl, pdk_bzl)

    def test_overwritten_alias_in_later_load_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        anchor = 'load(\n    "@ledare//ledare:pdk.bzl",'
        for mod, valid_sym in (
            (_TOOLS, "hot_carriers_config"),
            (_PDK, "ledare_pdk"),
        ):
            with self.subTest(module=mod):
                extra = (
                    f'load("{mod}", ignored = "does_not_exist")\n'
                    f'load("{mod}", ignored = "{valid_sym}")\n'
                )
                broken = _in_example(doc, anchor, extra + anchor)
                self.assertNotEqual(broken, doc)
                with self.assertRaises(AssertionError):
                    _validate(self, broken, build, tools_bzl, pdk_bzl)

    def test_wrong_source_directory_is_caught(self) -> None:
        doc = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build = _rlocation("HOT_CARRIERS_BUILD").read_text(encoding="utf-8")
        tools_bzl = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl = _rlocation("PDK_BZL").read_text(encoding="utf-8")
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
                    _validate(self, broken, build, tools_bzl, pdk_bzl)


if __name__ == "__main__":
    unittest.main()
