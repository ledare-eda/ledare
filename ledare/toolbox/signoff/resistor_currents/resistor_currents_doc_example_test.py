# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that the `resistor_currents_config`, `resistor_currents_tool`, and
`ledare_check` Starlark example in `docs/pdks.md` matches the real
Bazel-analyzed and built targets in this package, so attribute renames,
broken tool labels, or wrong target kinds fail immediately."""

from __future__ import annotations

import ast
import os
import re
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.pdk import signoff_pb2

_RUNFILES = runfiles.Create()
_STARLARK_BLOCK = re.compile(
    r"^```starlark\s*\n(.*?)^```\s*$", re.MULTILINE | re.DOTALL
)


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _calls_by_func(source: str, func_name: str) -> list[dict[str, object]]:
    """Top-level `func_name(...)` keyword arguments parsed as Python literals."""
    cleaned = re.sub(r"^\s*\.\.\.\s*$", "", source, flags=re.MULTILINE)
    tree = ast.parse(cleaned)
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


def _validate_doc_example(
    test: unittest.TestCase, doc_text: str, build_text: str
) -> None:
    blocks = _STARLARK_BLOCK.findall(doc_text)
    doc_configs: list[dict[str, object]] = []
    doc_tools: list[dict[str, object]] = []
    doc_checks: list[dict[str, object]] = []
    doc_pdks: list[dict[str, object]] = []
    for block in blocks:
        doc_configs.extend(_calls_by_func(block, "resistor_currents_config"))
        doc_tools.extend(_calls_by_func(block, "resistor_currents_tool"))
        doc_checks.extend(
            c
            for c in _calls_by_func(block, "ledare_check")
            if c.get("name") == "resistor_currents"
        )
        doc_pdks.extend(p for p in _calls_by_func(block, "ledare_pdk") if "checks" in p)

    test.assertEqual(
        len(doc_configs),
        1,
        f"expected 1 resistor_currents_config(...) example in docs/pdks.md, found {len(doc_configs)}",
    )
    test.assertEqual(
        len(doc_tools),
        1,
        f"expected 1 resistor_currents_tool(...) example in docs/pdks.md, found {len(doc_tools)}",
    )
    test.assertEqual(
        len(doc_checks),
        1,
        f"expected 1 ledare_check(name='resistor_currents', ...) in docs/pdks.md, found {len(doc_checks)}",
    )
    test.assertEqual(
        len(doc_pdks),
        1,
        f"expected 1 ledare_pdk(checks=...) in docs/pdks.md, found {len(doc_pdks)}",
    )

    doc_cfg = doc_configs[0]
    doc_tool = doc_tools[0]
    doc_check = doc_checks[0]
    doc_pdk = doc_pdks[0]

    build_configs = [
        c
        for c in _calls_by_func(build_text, "resistor_currents_config")
        if c.get("name") == doc_cfg["name"]
    ]
    test.assertEqual(
        len(build_configs),
        1,
        f"expected 1 resistor_currents_config(name={doc_cfg['name']!r}, ...) in BUILD.bazel",
    )
    real_cfg = {k: v for k, v in build_configs[0].items() if k != "testonly"}

    test.assertEqual(
        set(doc_cfg.keys()),
        set(real_cfg.keys()),
        f"docs/pdks.md resistor_currents_config attributes {sorted(doc_cfg)} != built {sorted(real_cfg)}",
    )
    test.assertEqual(doc_cfg["name"], real_cfg["name"])
    test.assertIsInstance(doc_cfg["src"], str)
    test.assertIsInstance(real_cfg["src"], str)
    assert isinstance(doc_cfg["src"], str)
    assert isinstance(real_cfg["src"], str)
    test.assertEqual(Path(doc_cfg["src"]).name, Path(real_cfg["src"]).name)

    build_tools = _calls_by_func(build_text, "resistor_currents_tool")
    test.assertEqual(len(build_tools), 1)
    real_tool = {k: v for k, v in build_tools[0].items() if k != "testonly"}
    test.assertEqual(set(doc_tool.keys()), set(real_tool.keys()))
    test.assertEqual(doc_tool["name"], real_tool["name"])
    test.assertEqual(doc_tool["config"], real_tool["config"])
    test.assertEqual(doc_tool["config"], [f":{doc_cfg['name']}"])

    build_checks = [
        c
        for c in _calls_by_func(build_text, "ledare_check")
        if c.get("name") == "resistor_currents"
    ]
    test.assertEqual(len(build_checks), 1)
    real_check = {k: v for k, v in build_checks[0].items() if k != "testonly"}
    test.assertEqual(doc_check, real_check)
    test.assertEqual(doc_check["tool"], f":{doc_tool['name']}")

    pdk_checks = doc_pdk["checks"]
    assert isinstance(pdk_checks, list)
    test.assertIn(f":{doc_check['name']}", pdk_checks)


class ResistorCurrentsDocExampleTest(unittest.TestCase):
    def test_pdks_doc_resistor_currents_example_matches_built_target(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("RESISTOR_CURRENTS_BUILD").read_text(encoding="utf-8")
        _validate_doc_example(self, doc_text, build_text)

        built = signoff_pb2.ResistorCurrents.FromString(
            _rlocation("DOC_EXAMPLE_BINPB").read_bytes()
        )
        self.assertEqual(built.source, "Example PDK resistor current limits")
        self.assertEqual(
            [
                (r.device_class, r.at_most.value, r.at_most.unit)
                for r in built.limits.resistors
            ],
            [("poly_high", 1.0, "mA/um")],
        )

    def test_renamed_tool_in_snippet_is_caught(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("RESISTOR_CURRENTS_BUILD").read_text(encoding="utf-8")
        broken = doc_text.replace(
            'resistor_currents_tool(\n    name = "resistor_currents_tool",',
            'resistor_currents_tool(\n    name = "renamed_resistor_currents_tool",',
            1,
        )
        self.assertNotEqual(broken, doc_text)
        with self.assertRaises(AssertionError):
            _validate_doc_example(self, broken, build_text)


if __name__ == "__main__":
    unittest.main()
