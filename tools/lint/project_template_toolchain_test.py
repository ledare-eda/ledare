# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Toolchain drift must fail even when unused registrations still look correct."""

import os
import re
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles

from tools.lint.project_template_toolchain import configuration, main


class ProjectTemplateToolchainTest(unittest.TestCase):
    def setUp(self) -> None:
        files = runfiles.Create()
        assert files is not None
        module = files.Rlocation(os.environ["MODULE_RUNFILE"])
        template = files.Rlocation(os.environ["TEMPLATE_RUNFILE"])
        assert module is not None and template is not None
        self.module = Path(module)
        self.template = Path(template)
        self.source = self.template.read_text()

    def test_checked_in_pins_match_and_create_report(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report"
            main(self.module, self.template, report)
            self.assertTrue(report.is_file())

    def test_comments_and_formatting_do_not_matter(self) -> None:
        reformatted = self.source.replace(
            "llvm_versions = {", "# versions follow\n    llvm_versions={", 1
        ).replace('"linux-x86_64"', "'linux-x86_64'")
        self.assertEqual(configuration(self.source), configuration(reformatted))

    def test_drift_in_versions_hashes_sysroot_and_registration_fails(self) -> None:
        mutations = [
            (r'(name = "toolchains_llvm", version = ")[^"]+', r"\g<1>0.0.0"),
            (r'("": ")[^"]+', r"\g<1>0.0.0"),
            (r'("darwin-aarch64": ")[^"]+', r"\g<1>0.0.0"),
            (r'("linux-x86_64": ")[^"]+', r"\g<1>0.0.0"),
            (r'("LLVM-)[^"]+-Linux-X64', r"\g<1>0.0.0-Linux-X64"),
            (r'(-Linux-X64.tar.xz": ")[^"]+', r"\g<1>bad-hash"),
            (r'(-macOS-ARM64.tar.xz": ")[^"]+', r"\g<1>bad-hash"),
            (r'(sha256 = ")[^"]+', r"\g<1>bad-hash"),
            (r'targets = \["linux-x86_64"\]', 'targets = ["linux-aarch64"]'),
            (r'"@llvm_toolchain//:all"', '"@other_toolchain//:all"'),
            (
                r'use_repo\(llvm, "llvm_toolchain"\)',
                'use_repo(llvm, "unused_toolchain")',
            ),
        ]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            template = root / "MODULE.bazel"
            for index, (old, new) in enumerate(mutations):
                with self.subTest(old=old):
                    modified, count = re.subn(old, new, self.source, count=1)
                    self.assertEqual(count, 1)
                    template.write_text(modified)
                    report = root / f"report_{index}"
                    with self.assertRaisesRegex(SystemExit, "toolchain must match"):
                        main(self.module, template, report)
                    self.assertFalse(report.exists())

    def test_missing_duplicate_empty_and_computed_sections_are_rejected(self) -> None:
        for source in [
            self.source.replace("# BEGIN pinned C/C++ toolchain", "# removed"),
            self.source + "\n# END pinned C/C++ toolchain\n",
            "# BEGIN pinned C/C++ toolchain\n# END pinned C/C++ toolchain\n",
            re.sub(r'("linux-x86_64": )"[^"]+"', r"\g<1>LLVM_VERSION", self.source),
            self.source.replace("llvm.toolchain(", "llvm.toolchain(**options,"),
        ]:
            with self.subTest(source=source):
                with self.assertRaises((ValueError, SyntaxError)):
                    configuration(source)


if __name__ == "__main__":
    unittest.main()
