# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The module check reads registrations, not arbitrary matching strings."""

import tempfile
import unittest
from pathlib import Path

from tools.lint.module_language_versions import main, registered_python_versions

_EXTENSION = (
    'python = use_extension("@rules_python//python/extensions:python.bzl", "python")\n'
)


class ModuleLanguageVersionsTest(unittest.TestCase):
    def test_multiple_toolchains_and_extension_alias(self) -> None:
        source = _EXTENSION + 'python.toolchain(python_version="3.12")\n'
        source += 'python.toolchain(python_version="3.13", is_default=True)\n'
        self.assertEqual(registered_python_versions(source), {"3.12", "3.13"})
        self.assertEqual(
            registered_python_versions(
                source.replace("python =", "py =").replace(
                    "python.toolchain", "py.toolchain"
                )
            ),
            {"3.12", "3.13"},
        )

    def test_comments_strings_and_unrelated_extensions_do_not_count(self) -> None:
        source = _EXTENSION + '# python.toolchain(python_version="3.12")\n'
        source += "'python.toolchain(python_version=\"3.12\")'\n"
        source += 'rust.toolchain(python_version="3.12")\n'
        self.assertEqual(registered_python_versions(source), set())
        self.assertEqual(
            registered_python_versions(
                source.replace(
                    "@rules_python//python/extensions:python.bzl",
                    "//elsewhere:python.bzl",
                )
                + 'python.toolchain(python_version="3.12")\n'
            ),
            set(),
        )

    def test_report_and_mismatched_pin(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            module, report = root / "MODULE.bazel", root / "report"
            module.write_text(_EXTENSION + 'python.toolchain(python_version="3.12")\n')
            main(module, "3.12", report)
            self.assertTrue(report.exists())
            with self.assertRaisesRegex(SystemExit, "must register Python 3.13"):
                main(module, "3.13", root / "missing")
            self.assertFalse((root / "missing").exists())


if __name__ == "__main__":
    unittest.main()
