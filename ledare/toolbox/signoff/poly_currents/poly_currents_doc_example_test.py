# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that the `poly_currents_config`, `poly_currents_tool`, and
`ledare_check` Starlark example (and its `load()` entries) in `docs/pdks.md`
match the real Bazel-analyzed and built targets in this package and the
exported symbols of `tools.bzl`, so attribute renames, broken `load()` entries,
broken tool labels, or wrong target kinds fail immediately."""

from __future__ import annotations

import ast
import os
import re
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.poly_currents import poly_currents_config_pb2

_RUNFILES = runfiles.Create()
_STARLARK_BLOCK = re.compile(
    r"^```starlark\s*\n(.*?)^```\s*$", re.MULTILINE | re.DOTALL
)
_EXAMPLE_MARKER = "poly_currents_config("


def _in_example(doc_text: str, old: str, new: str) -> str:
    """`doc_text` with the first `old` replaced by `new` inside the one Starlark
    block that holds `_EXAMPLE_MARKER`, the example that `_validate_doc_example`
    checks, so that a mutation can't land in another snippet of the guide. It
    refuses an `old` that the block doesn't hold, so a reworded example fails
    the test that mutates it rather than passing it."""
    blocks = [b for b in _STARLARK_BLOCK.findall(doc_text) if _EXAMPLE_MARKER in b]
    if len(blocks) != 1:
        raise AssertionError(
            f"expected one Starlark block holding {_EXAMPLE_MARKER!r}, found {len(blocks)}"
        )
    block = blocks[0]
    if old not in block:
        raise AssertionError(f"{old!r} is not in the example block")
    return doc_text.replace(block, block.replace(old, new, 1), 1)


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _parse_starlark(source: str) -> ast.Module:
    cleaned = re.sub(r"^\s*\.\.\.\s*$", "", source, flags=re.MULTILINE)
    return ast.parse(cleaned)


def _calls_by_func(source: str, func_name: str) -> list[dict[str, object]]:
    """Top-level `func_name(...)` keyword arguments parsed as Python literals."""
    tree = _parse_starlark(source)
    found: list[dict[str, object]] = []
    for node in tree.body:
        if (
            isinstance(node, ast.Expr)
            and isinstance(node.value, ast.Call)
            and isinstance(node.value.func, ast.Name)
            and node.value.func.id == func_name
        ):
            kwargs: dict[str, object] = {}
            for kw in node.value.keywords:
                if kw.arg is None:
                    raise AssertionError(f"unexpected **kwargs in {func_name}")
                kwargs[kw.arg] = ast.literal_eval(kw.value)
            found.append(kwargs)
    return found


def _load_entries(source: str) -> list[tuple[str, str, str]]:
    """Every `(module, local_name, exported_symbol)` entry across all `load()` calls."""
    tree = _parse_starlark(source)
    entries: list[tuple[str, str, str]] = []
    for node in tree.body:
        if (
            isinstance(node, ast.Expr)
            and isinstance(node.value, ast.Call)
            and isinstance(node.value.func, ast.Name)
            and node.value.func.id == "load"
            and node.value.args
        ):
            module = ast.literal_eval(node.value.args[0])
            if not isinstance(module, str):
                raise AssertionError(f"non-string load() module: {module!r}")
            for arg in node.value.args[1:]:
                sym = ast.literal_eval(arg)
                if not isinstance(sym, str):
                    raise AssertionError(f"non-string load() symbol: {sym!r}")
                entries.append((module, sym, sym))
            for kw in node.value.keywords:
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


def _validate_doc_example(
    test: unittest.TestCase,
    doc_text: str,
    build_text: str,
    tools_bzl_text: str,
    pdk_bzl_text: str,
) -> None:
    blocks = _STARLARK_BLOCK.findall(doc_text)
    doc_configs: list[dict[str, object]] = []
    doc_tools: list[dict[str, object]] = []
    doc_checks: list[dict[str, object]] = []
    doc_pdks: list[dict[str, object]] = []
    example_blocks: list[str] = []
    for block in blocks:
        block_configs = _calls_by_func(block, "poly_currents_config")
        block_tools = _calls_by_func(block, "poly_currents_tool")
        block_checks = [
            c
            for c in _calls_by_func(block, "ledare_check")
            if c.get("name") == "poly_currents"
        ]
        if block_configs or block_tools or block_checks:
            example_blocks.append(block)
        doc_configs.extend(block_configs)
        doc_tools.extend(block_tools)
        doc_checks.extend(block_checks)
        doc_pdks.extend(p for p in _calls_by_func(block, "ledare_pdk") if "checks" in p)

    test.assertEqual(
        len(doc_configs),
        1,
        f"expected 1 poly_currents_config(...) example in docs/pdks.md, found {len(doc_configs)}",
    )
    test.assertEqual(
        len(doc_tools),
        1,
        f"expected 1 poly_currents_tool(...) example in docs/pdks.md, found {len(doc_tools)}",
    )
    test.assertEqual(
        len(doc_checks),
        1,
        f"expected 1 ledare_check(name='poly_currents', ...) in docs/pdks.md, found {len(doc_checks)}",
    )
    test.assertEqual(
        len(doc_pdks),
        1,
        f"expected 1 ledare_pdk(checks=...) in docs/pdks.md, found {len(doc_pdks)}",
    )
    test.assertEqual(
        len(example_blocks),
        1,
        f"expected poly_currents example in one Starlark block, found {len(example_blocks)}",
    )

    doc_load_entries = _load_entries(example_blocks[0])
    build_loads = _loads_by_module(_load_entries(build_text))

    doc_tools_mod = "@ledare//ledare/toolbox/signoff:tools.bzl"
    doc_pdk_mod = "@ledare//ledare:pdk.bzl"
    build_tools_mod = "//ledare/toolbox/signoff:tools.bzl"
    build_pdk_mod = "//ledare:pdk.bzl"
    exports_by_module = {
        doc_tools_mod: _exported_symbols(tools_bzl_text),
        doc_pdk_mod: _exported_symbols(pdk_bzl_text),
    }
    for mod, local, exported in doc_load_entries:
        test.assertIn(
            mod,
            exports_by_module,
            f"docs/pdks.md loads unexpected module {mod!r}",
        )
        test.assertIn(
            exported,
            exports_by_module[mod],
            f"docs/pdks.md loads unknown symbol {exported!r} (as {local!r}) from {mod}",
        )
    doc_loads = _loads_by_module(doc_load_entries)
    test.assertIn(
        doc_tools_mod, doc_loads, f"docs/pdks.md missing load() of {doc_tools_mod}"
    )
    test.assertIn(
        doc_pdk_mod, doc_loads, f"docs/pdks.md missing load() of {doc_pdk_mod}"
    )
    for sym in ("poly_currents_config", "poly_currents_tool"):
        test.assertEqual(
            doc_loads[doc_tools_mod].get(sym),
            sym,
            f"docs/pdks.md must load {sym!r} from {doc_tools_mod}",
        )
        test.assertEqual(
            build_loads.get(build_tools_mod, {}).get(sym),
            sym,
            f"BUILD.bazel must load {sym!r} from {build_tools_mod}",
        )
    for sym in ("ledare_check", "ledare_pdk"):
        test.assertEqual(
            doc_loads[doc_pdk_mod].get(sym),
            sym,
            f"docs/pdks.md must load {sym!r} from {doc_pdk_mod}",
        )
    test.assertEqual(
        build_loads.get(build_pdk_mod, {}).get("ledare_check"),
        "ledare_check",
        f"BUILD.bazel must load 'ledare_check' from {build_pdk_mod}",
    )

    doc_cfg = doc_configs[0]
    doc_tool = doc_tools[0]
    doc_check = doc_checks[0]
    doc_pdk = doc_pdks[0]

    build_configs = [
        c
        for c in _calls_by_func(build_text, "poly_currents_config")
        if c.get("name") == doc_cfg["name"]
    ]
    test.assertEqual(
        len(build_configs),
        1,
        f"expected 1 poly_currents_config(name={doc_cfg['name']!r}, ...) in BUILD.bazel",
    )
    real_cfg = {k: v for k, v in build_configs[0].items() if k != "testonly"}

    test.assertEqual(
        set(doc_cfg.keys()),
        set(real_cfg.keys()),
        f"docs/pdks.md poly_currents_config attributes {sorted(doc_cfg)} != built {sorted(real_cfg)}",
    )
    test.assertEqual(doc_cfg["name"], real_cfg["name"])
    for attr_name in ("src", "poly_resistance"):
        test.assertIsInstance(doc_cfg[attr_name], str)
        test.assertIsInstance(real_cfg[attr_name], str)
        doc_path = doc_cfg[attr_name]
        real_path = real_cfg[attr_name]
        assert isinstance(doc_path, str)
        assert isinstance(real_path, str)
        test.assertEqual(f"testdata/{doc_path}", real_path)

    build_tools = _calls_by_func(build_text, "poly_currents_tool")
    test.assertEqual(len(build_tools), 1)
    real_tool = {k: v for k, v in build_tools[0].items() if k != "testonly"}
    test.assertEqual(set(doc_tool.keys()), set(real_tool.keys()))
    test.assertEqual(doc_tool["name"], real_tool["name"])
    test.assertEqual(doc_tool["config"], real_tool["config"])
    test.assertEqual(doc_tool["config"], [f":{doc_cfg['name']}"])

    build_checks = [
        c
        for c in _calls_by_func(build_text, "ledare_check")
        if c.get("name") == "poly_currents"
    ]
    test.assertEqual(len(build_checks), 1)
    real_check = {k: v for k, v in build_checks[0].items() if k != "testonly"}
    test.assertEqual(doc_check, real_check)
    test.assertEqual(doc_check["tool"], f":{doc_tool['name']}")

    pdk_checks = doc_pdk["checks"]
    assert isinstance(pdk_checks, list)
    test.assertIn(f":{doc_check['name']}", pdk_checks)


class PolyCurrentsDocExampleTest(unittest.TestCase):
    def test_pdks_doc_poly_currents_example_matches_built_target(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        _validate_doc_example(self, doc_text, build_text, tools_bzl_text, pdk_bzl_text)

        built = poly_currents_config_pb2.PolyCurrentsConfig.FromString(
            _rlocation("DOC_EXAMPLE_BINPB").read_bytes()
        )
        self.assertEqual(built.answers.source, "Example PDK poly current limit")
        self.assertEqual(built.answers.limits.figure.at_most.value, 1.0)
        self.assertEqual(built.answers.limits.figure.at_most.unit, "mA/um")
        self.assertEqual(built.poly_resistance.layer, "poly")
        self.assertEqual(built.poly_resistance.typical.value, 7.3)
        self.assertEqual(built.poly_resistance.high.value, 15.0)
        self.assertEqual(built.poly_resistance.low.value, 1.0)

    def test_renamed_tool_in_snippet_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        broken = doc_text.replace(
            'poly_currents_tool(\n    name = "poly_currents_tool",',
            'poly_currents_tool(\n    name = "renamed_poly_currents_tool",',
            1,
        )
        self.assertNotEqual(broken, doc_text)
        with self.assertRaises(AssertionError):
            _validate_doc_example(
                self, broken, build_text, tools_bzl_text, pdk_bzl_text
            )

    def test_renamed_load_entry_in_snippet_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for old, new in (
            ('"poly_currents_tool",', '"renamed_poly_currents_tool",'),
            ('"poly_currents_config",', '"renamed_poly_currents_config",'),
            ('"ledare_check",', '"renamed_ledare_check",'),
        ):
            with self.subTest(renamed=old):
                broken = doc_text.replace(old, new, 1)
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )

    def test_load_without_at_ledare_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for mod in (
            "@ledare//ledare/toolbox/signoff:tools.bzl",
            "@ledare//ledare:pdk.bzl",
        ):
            with self.subTest(module=mod):
                broken = doc_text.replace(
                    f'"{mod}"', f'"{mod.removeprefix("@ledare")}"', 1
                )
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )

    def test_nonexistent_loaded_symbol_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for old, new in (
            ('"ledare_pdk",\n', '"ledare_pdk",\n    "does_not_exist",\n'),
            (
                '"poly_currents_tool",',
                '"poly_currents_tool",\n    "does_not_exist",',
            ),
        ):
            with self.subTest(mutation=new):
                broken = _in_example(doc_text, old, new)
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )

    def test_overwritten_alias_in_later_load_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        anchor = 'load(\n    "@ledare//ledare:pdk.bzl",'
        for mod, valid_sym in (
            ("@ledare//ledare/toolbox/signoff:tools.bzl", "poly_currents_config"),
            ("@ledare//ledare:pdk.bzl", "ledare_pdk"),
        ):
            with self.subTest(module=mod):
                extra = (
                    f'load("{mod}", ignored = "does_not_exist")\n'
                    f'load("{mod}", ignored = "{valid_sym}")\n'
                )
                broken = _in_example(doc_text, anchor, extra + anchor)
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )

    def test_wrong_source_directory_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("POLY_CURRENTS_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for old, new in (
            (
                'src = "my_pdk_poly_currents.txtpb"',
                'src = "wrong_dir/my_pdk_poly_currents.txtpb"',
            ),
            (
                'src = "my_pdk_poly_currents.txtpb"',
                'src = "testdata/my_pdk_poly_currents.txtpb"',
            ),
            (
                'poly_resistance = "my_pdk_poly_resistance.txtpb"',
                'poly_resistance = "wrong_dir/my_pdk_poly_resistance.txtpb"',
            ),
            (
                'poly_resistance = "my_pdk_poly_resistance.txtpb"',
                'poly_resistance = "testdata/my_pdk_poly_resistance.txtpb"',
            ),
        ):
            with self.subTest(old=old, new=new):
                broken = doc_text.replace(old, new, 1)
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )


if __name__ == "__main__":
    unittest.main()
