# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""The module check reads registrations and dep pins, not arbitrary strings."""

import os
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from tools.lint.module_language_versions import (
    bazel_dep_versions,
    default_python_versions,
    main,
    registered_python_versions,
)

_EXTENSION = (
    'python = use_extension("@rules_python//python/extensions:python.bzl", "python")\n'
)


class ModuleLanguageVersionsTest(unittest.TestCase):
    def test_multiple_toolchains_and_extension_alias(self) -> None:
        source = _EXTENSION + 'python.toolchain(python_version="3.12")\n'
        source += 'python.toolchain(python_version="3.13", is_default=True)\n'
        self.assertEqual(registered_python_versions(source), {"3.12", "3.13"})
        self.assertEqual(default_python_versions(source), {"3.13"})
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
        self.assertEqual(default_python_versions(source), set())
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

    def test_require_default_and_match_deps(self) -> None:
        root_source = (
            'bazel_dep(name = "protobuf", version = "35.0")\n'
            'bazel_dep(name = "rules_python", version = "1.7.0")\n'
        )
        self.assertEqual(
            bazel_dep_versions(root_source),
            {"protobuf": "35.0", "rules_python": "1.7.0"},
        )
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            ledare_module = root / "ledare.MODULE.bazel"
            template_module = root / "template.MODULE.bazel"
            ledare_module.write_text(root_source)

            template_module.write_text(
                root_source + _EXTENSION + 'python.toolchain(python_version = "3.12")\n'
            )
            with self.assertRaisesRegex(SystemExit, "is_default = True"):
                main(
                    template_module,
                    "3.12",
                    root / "missing_default",
                    require_default=True,
                )

            template_module.write_text(
                'bazel_dep(name = "protobuf", version = "34.0")\n'
                'bazel_dep(name = "rules_python", version = "1.7.0")\n'
                + _EXTENSION
                + 'python.toolchain(python_version = "3.12", is_default = True)\n'
            )
            with self.assertRaisesRegex(SystemExit, "must pin bazel_dep 'protobuf'"):
                main(
                    template_module,
                    "3.12",
                    root / "bad_dep",
                    require_default=True,
                    match_module=ledare_module,
                    match_deps=("protobuf", "rules_python"),
                )

            template_module.write_text(
                root_source
                + _EXTENSION
                + 'python.toolchain(python_version = "3.12", is_default = True)\n'
            )
            report = root / "ok"
            main(
                template_module,
                "3.12",
                report,
                require_default=True,
                match_module=ledare_module,
                match_deps=("protobuf", "rules_python"),
            )
            self.assertTrue(report.exists())

    def test_checked_in_template_pins_match(self) -> None:
        files = runfiles.Create()
        assert files is not None
        module = files.Rlocation(os.environ["MODULE_RUNFILE"])
        template = files.Rlocation(os.environ["TEMPLATE_RUNFILE"])
        assert module is not None and template is not None
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report"
            main(
                Path(template),
                "3.12",
                report,
                require_default=True,
                match_module=Path(module),
                match_deps=("protobuf", "rules_python", "rules_rust"),
            )
            self.assertTrue(report.exists())


if __name__ == "__main__":
    unittest.main()
