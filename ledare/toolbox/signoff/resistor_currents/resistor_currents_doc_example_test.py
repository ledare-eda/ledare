# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that the `resistor_currents_config` and `resistor_currents_tool`
Starlark example in `docs/pdks.md` matches the real Bazel-analyzed and built
targets in this package, so attribute renames or wrong target kinds fail
immediately."""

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


class ResistorCurrentsDocExampleTest(unittest.TestCase):
    def test_pdks_doc_resistor_currents_example_matches_built_target(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("RESISTOR_CURRENTS_BUILD").read_text(encoding="utf-8")

        blocks = _STARLARK_BLOCK.findall(doc_text)
        doc_configs: list[dict[str, object]] = []
        doc_tools: list[dict[str, object]] = []
        for block in blocks:
            doc_configs.extend(_calls_by_func(block, "resistor_currents_config"))
            doc_tools.extend(_calls_by_func(block, "resistor_currents_tool"))

        self.assertEqual(
            len(doc_configs),
            1,
            f"expected 1 resistor_currents_config(...) example in docs/pdks.md, found {len(doc_configs)}",
        )
        self.assertEqual(
            len(doc_tools),
            1,
            f"expected 1 resistor_currents_tool(...) example in docs/pdks.md, found {len(doc_tools)}",
        )

        doc_cfg = doc_configs[0]
        doc_tool = doc_tools[0]

        build_configs = _calls_by_func(build_text, "resistor_currents_config")
        self.assertEqual(len(build_configs), 1)
        real_cfg = {k: v for k, v in build_configs[0].items() if k != "testonly"}

        self.assertEqual(
            set(doc_cfg.keys()),
            set(real_cfg.keys()),
            f"docs/pdks.md resistor_currents_config attributes {sorted(doc_cfg)} != built {sorted(real_cfg)}",
        )
        self.assertEqual(doc_cfg["name"], real_cfg["name"])
        self.assertIsInstance(doc_cfg["src"], str)
        self.assertIsInstance(real_cfg["src"], str)
        assert isinstance(doc_cfg["src"], str)
        assert isinstance(real_cfg["src"], str)
        self.assertEqual(Path(doc_cfg["src"]).name, Path(real_cfg["src"]).name)

        build_tools = _calls_by_func(build_text, "resistor_currents_tool")
        self.assertEqual(len(build_tools), 1)
        real_tool = {k: v for k, v in build_tools[0].items() if k != "testonly"}
        self.assertEqual(set(doc_tool.keys()), set(real_tool.keys()))
        self.assertEqual(doc_tool["config"], real_tool["config"])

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


if __name__ == "__main__":
    unittest.main()
