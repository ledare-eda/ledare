# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: GPL-3.0-only

"""Holds that no non-test `.bzl` file in `ledare/` names a PDK, a PDK family,
or a PDK package (`//pdks`, `pdks/`), and that `ledare/pdk/pdks.bzl` is gone."""

from __future__ import annotations

import os
import unittest
from pathlib import Path

from python.runfiles import runfiles

from ledare.lint import pdk_names


def _is_test_bzl(relative: str) -> bool:
    """Whether `relative` (under `ledare/`) is a test, fixture or test helper."""
    if relative.startswith("ledare/tests/"):
        return True
    parts = Path(relative).parts
    if "testing" in parts:
        return True
    name = Path(relative).name
    return (
        name.endswith("_test.bzl")
        or name.endswith("_testing.bzl")
        or name.endswith("_fixture.bzl")
        or name.endswith("_fixtures.bzl")
        or name.startswith("fixture_")
        or name.startswith("check_fixtures")
    )


def _locate(rlocation: str) -> Path:
    files = runfiles.Create()
    if files is None:
        raise AssertionError("runfiles were not supplied")
    found = files.Rlocation(rlocation)
    if found is None:
        raise FileNotFoundError(rlocation)
    return Path(found)


class PdkBzlNamesTest(unittest.TestCase):
    def test_no_production_ledare_bzl_names_a_pdk_or_pdk_package(self) -> None:
        descriptor_rlocations = [
            path for path in os.environ["PDK_DESCRIPTORS"].split() if path
        ]
        descriptors = [_locate(path) for path in descriptor_rlocations]
        pdks = pdk_names.names(descriptors)
        pdk_packages: set[str] = set()
        pdk_root_packages: set[str] = set()
        for rlocation in descriptor_rlocations:
            _, _, relative = rlocation.partition("/")
            parent = str(Path(relative).parent)
            if parent and parent != ".":
                pdk_packages.add(parent)
                pdk_root_packages.add(Path(relative).parts[0])
        all_packages = sorted(pdk_packages | pdk_root_packages)
        specific_packages = sorted(pdk_packages)
        bzl_rlocations = [path for path in os.environ["BZL_SOURCES"].split() if path]
        checked: list[str] = []
        violations: list[str] = []
        for rlocation in sorted(bzl_rlocations):
            _, _, relative = rlocation.partition("/")
            if not relative.startswith("ledare/"):
                continue
            self.assertNotEqual(
                relative,
                "ledare/pdk/pdks.bzl",
                "ledare/pdk/pdks.bzl must be removed",
            )
            if _is_test_bzl(relative):
                continue
            checked.append(relative)
            source = _locate(rlocation).read_text(encoding="utf-8")
            # ledare/internal.bzl is the in-repo visibility allowlist granting
            # `//pdks/...` access to internal PDK-building rules until steps
            # 2-4 move them to the public toolbox; it still may never name a
            # specific PDK or PDK package.
            packages = (
                specific_packages if relative == "ledare/internal.bzl" else all_packages
            )
            for line, term in pdk_names.named(
                source, pdks, packages=packages, allow_doc_kwargs=True
            ):
                violations.append(f"{relative}:{line}: names {term}")
        self.assertGreater(len(checked), 20, f"unexpectedly few .bzl files: {checked}")
        for required in (
            "ledare/ledare.bzl",
            "ledare/listing.bzl",
            "ledare/pdk.bzl",
            "ledare/pdk/answers.bzl",
            "ledare/signoff/heavy.bzl",
        ):
            self.assertIn(required, checked)
        self.assertEqual(violations, [], "\n".join(violations))

    def test_starlark_checker_catches_pdk_names_and_allows_doc_kwargs(self) -> None:
        source = (
            '"""Example referencing sky130A and //pdks/gf180mcuD."""\n'
            'r = rule(doc = "e.g. sky130A in //pdks/sky130A", attrs = {\n'
            '    "pdk": attr.string(doc = "gf180mcuD"),\n'
            "})\n"
            'BAD_PDK = "sky130A"\n'
            'BAD_UPPER = "GF180MCU"\n'
            'BAD_PKG = "//pdks/other:target"\n'
            'BAD_PATH = "pdks/other/file.binpb"\n'
        )
        self.assertEqual(
            pdk_names.named(
                source,
                ("gf180mcu", "gf180mcuD", "sky130", "sky130A"),
                packages=("pdks",),
                allow_doc_kwargs=True,
            ),
            [
                (5, "sky130"),
                (5, "sky130A"),
                (6, "gf180mcu"),
                (7, "//pdks"),
                (7, "pdks/"),
                (8, "pdks/"),
            ],
        )


if __name__ == "__main__":
    unittest.main()
