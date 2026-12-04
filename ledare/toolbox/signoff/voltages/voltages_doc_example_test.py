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


def _rlocation(env_var: str) -> Path:
    assert _RUNFILES is not None
    raw = os.environ[env_var]
    located = _RUNFILES.Rlocation(raw)
    assert located is not None, f"missing runfile for {env_var}={raw!r}"
    return Path(located)


def _calls_by_func(source: str, func_name: str) -> list[dict[str, object]]:
    """Top-level `func_name(...)` keyword arguments parsed as Python literals."""
    # Replace placeholder `...` in doc snippets so the block parses as Starlark/Python.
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


class VoltagesDocExampleTest(unittest.TestCase):
    def test_pdks_doc_voltages_config_example_matches_built_target(self) -> None:
        doc_text = _rlocation("PDKS_DOC").read_text(encoding="utf-8")
        build_text = _rlocation("VOLTAGES_BUILD").read_text(encoding="utf-8")

        blocks = _STARLARK_BLOCK.findall(doc_text)
        doc_configs: list[dict[str, object]] = []
        doc_tools: list[dict[str, object]] = []
        doc_estimates: dict[str, dict[str, object]] = {}
        for block in blocks:
            doc_configs.extend(_calls_by_func(block, "voltages_config"))
            doc_tools.extend(_calls_by_func(block, "voltages_tool"))
            for est in _calls_by_func(block, "ledare_estimate"):
                name = est.get("name")
                if isinstance(name, str):
                    doc_estimates[f":{name}"] = est

        self.assertEqual(
            len(doc_configs),
            1,
            f"expected 1 voltages_config(...) example in docs/pdks.md, found {len(doc_configs)}",
        )
        self.assertEqual(
            len(doc_tools),
            1,
            f"expected 1 voltages_tool(...) example in docs/pdks.md, found {len(doc_tools)}",
        )

        doc_cfg = doc_configs[0]
        doc_tool = doc_tools[0]

        build_configs = _calls_by_func(build_text, "voltages_config")
        self.assertEqual(len(build_configs), 1)
        real_cfg = {k: v for k, v in build_configs[0].items() if k != "testonly"}

        # Exact attribute-set and value parity with the real Bazel-built target
        # (only `src` lives under `testdata/` in this package).
        self.assertEqual(
            set(doc_cfg.keys()),
            set(real_cfg.keys()),
            f"docs/pdks.md voltages_config attributes {sorted(doc_cfg)} != built {sorted(real_cfg)}",
        )
        self.assertEqual(doc_cfg["name"], real_cfg["name"])
        self.assertEqual(doc_cfg["pdk"], real_cfg["pdk"])
        self.assertEqual(doc_cfg["estimates"], real_cfg["estimates"])
        self.assertIsInstance(doc_cfg["src"], str)
        self.assertIsInstance(real_cfg["src"], str)
        assert isinstance(doc_cfg["src"], str)
        assert isinstance(real_cfg["src"], str)
        self.assertEqual(Path(doc_cfg["src"]).name, Path(real_cfg["src"]).name)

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
        self.assertTrue(estimates)
        for label in estimates:
            self.assertIn(
                label,
                doc_estimates,
                f"voltages_config estimate {label!r} is not declared by a ledare_estimate(...) in docs/pdks.md ({sorted(doc_estimates)})",
            )
            self.assertIn(
                label,
                build_estimates,
                f"voltages_config estimate {label!r} is not built by BUILD.bazel ({sorted(build_estimates)})",
            )
            self.assertEqual(
                doc_estimates[label],
                build_estimates[label],
                f"docs/pdks.md ledare_estimate({label}) attributes do not match built target",
            )

        # The built voltages_tool matches the documented attributes and config.
        build_tools = _calls_by_func(build_text, "voltages_tool")
        self.assertEqual(len(build_tools), 1)
        real_tool = {k: v for k, v in build_tools[0].items() if k != "testonly"}
        self.assertEqual(set(doc_tool.keys()), set(real_tool.keys()))
        self.assertEqual(doc_tool["config"], real_tool["config"])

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


if __name__ == "__main__":
    unittest.main()
