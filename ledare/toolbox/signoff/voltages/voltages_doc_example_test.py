# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that the `voltages_config` and `voltages_tool` Starlark example in
`docs/pdks.md` matches the real Bazel-analyzed and built targets in this
package, so attribute renames or wrong target kinds fail immediately."""

from __future__ import annotations

import ast
import os
import re
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.signoff.voltages import voltages_config_pb2

_RUNFILES = runfiles.Create()
_STARLARK_BLOCK = re.compile(
    r"^```starlark\s*\n(.*?)^```\s*$", re.MULTILINE | re.DOTALL
)
_EXAMPLE_MARKER = "voltages_config("
_TOOLS_MOD = "@ledare//ledare/toolbox/signoff:tools.bzl"
_PDK_MOD = "@ledare//ledare:pdk.bzl"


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
    # Replace placeholder `...` in doc snippets so the block parses as Starlark/Python.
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
    doc_estimates: dict[str, dict[str, object]] = {}
    example_blocks: list[str] = []
    for block in blocks:
        block_configs = _calls_by_func(block, "voltages_config")
        block_tools = _calls_by_func(block, "voltages_tool")
        if block_configs or block_tools:
            example_blocks.append(block)
        doc_configs.extend(block_configs)
        doc_tools.extend(block_tools)
        for est in _calls_by_func(block, "ledare_estimate"):
            name = est.get("name")
            if isinstance(name, str):
                doc_estimates[f":{name}"] = est

    test.assertEqual(
        len(doc_configs),
        1,
        f"expected 1 voltages_config(...) example in docs/pdks.md, found {len(doc_configs)}",
    )
    test.assertEqual(
        len(doc_tools),
        1,
        f"expected 1 voltages_tool(...) example in docs/pdks.md, found {len(doc_tools)}",
    )
    test.assertEqual(
        len(example_blocks),
        1,
        f"expected voltages example in one Starlark block, found {len(example_blocks)}",
    )

    test.assertIsNone(
        re.search(r"check_config\((?!\s*name\s*=)", doc_text),
        "docs/pdks.md must not call check_config(...) inline without a `name` attribute",
    )

    doc_load_entries = _load_entries(example_blocks[0])
    exports_by_module = {
        _TOOLS_MOD: _exported_symbols(tools_bzl_text),
        _PDK_MOD: _exported_symbols(pdk_bzl_text),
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
    test.assertIn(_TOOLS_MOD, doc_loads, f"docs/pdks.md missing load() of {_TOOLS_MOD}")
    test.assertIn(_PDK_MOD, doc_loads, f"docs/pdks.md missing load() of {_PDK_MOD}")
    for sym in ("voltages_config", "voltages_tool"):
        test.assertEqual(
            doc_loads[_TOOLS_MOD].get(sym),
            sym,
            f"docs/pdks.md must load {sym!r} from {_TOOLS_MOD}",
        )
    for sym in ("ledare_check", "ledare_estimate", "ledare_pdk"):
        test.assertEqual(
            doc_loads[_PDK_MOD].get(sym),
            sym,
            f"docs/pdks.md must load {sym!r} from {_PDK_MOD}",
        )

    doc_cfg = doc_configs[0]
    doc_tool = doc_tools[0]

    build_configs = _calls_by_func(build_text, "voltages_config")
    test.assertEqual(len(build_configs), 1)
    real_cfg = {k: v for k, v in build_configs[0].items() if k != "testonly"}

    # Exact attribute-set and value parity with the real Bazel-built target
    # (only `src` lives under `testdata/` in this package).
    test.assertEqual(
        set(doc_cfg.keys()),
        set(real_cfg.keys()),
        f"docs/pdks.md voltages_config attributes {sorted(doc_cfg)} != built {sorted(real_cfg)}",
    )
    test.assertEqual(doc_cfg["name"], real_cfg["name"])
    test.assertEqual(doc_cfg["pdk"], real_cfg["pdk"])
    test.assertEqual(doc_cfg["estimates"], real_cfg["estimates"])
    test.assertIsInstance(doc_cfg["src"], str)
    test.assertIsInstance(real_cfg["src"], str)
    assert isinstance(doc_cfg["src"], str)
    assert isinstance(real_cfg["src"], str)
    test.assertEqual(f"testdata/{doc_cfg['src']}", real_cfg["src"])

    # Every entry in `estimates` must name a `ledare_estimate` target shown
    # in docs/pdks.md whose full attributes (including `file`) match the
    # real Bazel-built `ledare_estimate` target in BUILD.bazel.
    build_estimates: dict[str, dict[str, object]] = {}
    for est in _calls_by_func(build_text, "ledare_estimate"):
        name = est.get("name")
        if isinstance(name, str):
            build_estimates[f":{name}"] = {
                k: v for k, v in est.items() if k != "testonly"
            }

    estimates = doc_cfg["estimates"]
    assert isinstance(estimates, list)
    test.assertTrue(estimates)
    for label in estimates:
        test.assertIn(
            label,
            doc_estimates,
            f"voltages_config estimate {label!r} is not declared by a ledare_estimate(...) in docs/pdks.md ({sorted(doc_estimates)})",
        )
        test.assertIn(
            label,
            build_estimates,
            f"voltages_config estimate {label!r} is not built by BUILD.bazel ({sorted(build_estimates)})",
        )
        test.assertEqual(
            doc_estimates[label],
            build_estimates[label],
            f"docs/pdks.md ledare_estimate({label}) attributes do not match built target",
        )

    # The built voltages_tool matches the documented attributes and config.
    build_tools = _calls_by_func(build_text, "voltages_tool")
    test.assertEqual(len(build_tools), 1)
    real_tool = {k: v for k, v in build_tools[0].items() if k != "testonly"}
    test.assertEqual(set(doc_tool.keys()), set(real_tool.keys()))
    test.assertEqual(doc_tool["config"], real_tool["config"])


class VoltagesDocExampleTest(unittest.TestCase):
    def test_pdks_doc_voltages_config_example_matches_built_target(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        _validate_doc_example(self, doc_text, build_text, tools_bzl_text, pdk_bzl_text)

        # And the real voltages_config target actually built and filled both figures.
        built = voltages_config_pb2.VoltagesConfig.FromString(
            _rlocation("DOC_EXAMPLE_BINPB").read_bytes()
        )
        self.assertEqual(
            [(f.figure, f.field, f.estimate) for f in built.fills],
            [
                ("core: nmos", "gate_body", "estimated_gate_body_voltage"),
                ("core: pmos", "gate_body", "estimated_gate_body_voltage"),
            ],
        )

    def test_load_without_at_ledare_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for mod in (_TOOLS_MOD, _PDK_MOD):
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
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for old, new in (
            ('"ledare_pdk",\n', '"ledare_pdk",\n    "does_not_exist",\n'),
            ('"voltages_tool",', '"voltages_tool",\n    "does_not_exist",'),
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
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        anchor = 'load(\n    "@ledare//ledare:pdk.bzl",'
        for mod, valid_sym in (
            (_TOOLS_MOD, "voltages_config"),
            (_PDK_MOD, "ledare_pdk"),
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

    def test_inline_check_config_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        broken = doc_text + '\n`check_config(src = ":foo.binpb")`\n'
        with self.assertRaises(AssertionError):
            _validate_doc_example(
                self, broken, build_text, tools_bzl_text, pdk_bzl_text
            )

    def test_wrong_source_directory_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")
        tools_bzl_text = _rlocation("TOOLS_BZL").read_text(encoding="utf-8")
        pdk_bzl_text = _rlocation("PDK_BZL").read_text(encoding="utf-8")
        for replacement in (
            'src = "wrong_dir/my_pdk_voltages.txtpb"',
            'src = "testdata/my_pdk_voltages.txtpb"',
        ):
            with self.subTest(replacement=replacement):
                broken = doc_text.replace(
                    'src = "my_pdk_voltages.txtpb"', replacement, 1
                )
                self.assertNotEqual(broken, doc_text)
                with self.assertRaises(AssertionError):
                    _validate_doc_example(
                        self, broken, build_text, tools_bzl_text, pdk_bzl_text
                    )


if __name__ == "__main__":
    unittest.main()
