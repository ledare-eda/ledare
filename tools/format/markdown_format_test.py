# SPDX-FileCopyrightText: Lumiary AB
# SPDX-License-Identifier: Apache-2.0

"""Exercise Markdown through rules_lint's real check/fix dispatch in Git."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path

from python.runfiles import runfiles


class MarkdownFormatTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.env = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith("GIT_")
        }
        self.env["BUILD_WORKSPACE_DIRECTORY"] = str(self.root)
        self.env["BUILD_WORKING_DIRECTORY"] = str(self.root)
        files = runfiles.Create()
        assert files is not None
        self.formatters: dict[str, str] = {}
        for mode, variable in [
            ("check", "MARKDOWN_CHECK_RUNFILE"),
            ("fix", "MARKDOWN_FORMAT_RUNFILE"),
        ]:
            formatter = files.Rlocation(os.environ[variable])
            assert formatter is not None
            self.formatters[mode] = formatter
        self._git("init", "--quiet")

    def _git(self, *args: str) -> None:
        subprocess.run(
            ["git", *args], cwd=self.root, env=self.env, check=True, capture_output=True
        )

    def _run(self, mode: str, *paths: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            [self.formatters[mode], *paths],
            cwd=self.root,
            env=self.env,
            check=False,
            capture_output=True,
            text=True,
            timeout=30,
        )

    def test_check_fix_and_markdown(self) -> None:
        paragraph = (
            "This paragraph should wrap at eighty columns while keeping its words "
            "and punctuation, including the rest of this sentence that makes the "
            "original line much longer than the chosen width."
        )
        code = "```text\n" + "routing: " + "a---" * 30 + "b\n```\n"
        url = "https://example.com/" + "documentation/" * 8
        inline_code = "`" + "long_argument_" * 8 + "`"
        source = (
            paragraph + "\n\n"
            "- " + paragraph + "\n\n"
            "> " + paragraph + "\n\n"
            "1. First item\n2. Second item\n\n"
            "- [x] Completed task\n\n"
            "A deliberate hard break.  \nContinues on the next line.\n\n"
            f"See [documentation]({url}) and {inline_code}.\n\n"
            "| Key | Value |\n| --- | --- |\n"
            "| long | " + "value " * 20 + "|\n\n" + code
        )
        file = self.root / "with spaces.md"
        file.write_text(source)
        result = self._run("check", file.name)
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn(file.name, result.stdout + result.stderr)
        self.assertEqual(file.read_text(), source)

        result = self._run("fix", file.name)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        formatted = file.read_text()
        self.assertNotEqual(formatted, source)
        for block in formatted.split("\n\n")[:3]:
            self.assertTrue(all(len(line) <= 80 for line in block.splitlines()), block)
        self.assertEqual(" ".join(formatted.split("\n\n", 1)[0].split()), paragraph)
        self.assertIn("2. Second item", formatted)
        self.assertIn("- [x] Completed task", formatted)
        self.assertIn("A deliberate hard break.\\\nContinues", formatted)
        self.assertIn(url, formatted)
        self.assertIn(inline_code, formatted)
        self.assertIn(code, formatted)
        self.assertTrue(
            any(
                line.startswith("| long") and len(line) > 80
                for line in formatted.splitlines()
            )
        )
        # Compact tables: one space around each cell, none to align columns.
        self.assertIn("| Key | Value |\n", formatted)
        self.assertIn("| long | value value", formatted)
        self.assertEqual(self._run("check", file.name).returncode, 0)
        self.assertEqual(self._run("fix", file.name).returncode, 0)
        self.assertEqual(file.read_text(), formatted)

    def test_repository_discovery(self) -> None:
        source = "A paragraph that needs wrapping. " * 8 + "\n"
        for name in ["tracked.md", "untracked.md", "ignored.md", "deleted.md"]:
            (self.root / name).write_text(source)
        child = self.root / "child"
        child.mkdir()
        (child / "nested.md").write_text(source)
        (self.root / ".gitignore").write_text("ignored.md\n")
        (self.root / "untouched.txt").write_text(source)
        self._git("add", "tracked.md", "deleted.md")
        (self.root / "deleted.md").unlink()
        result = self._run("fix")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name in ["tracked.md", "untracked.md", "child/nested.md"]:
            self.assertNotEqual((self.root / name).read_text(), source)
        self.assertEqual((self.root / "ignored.md").read_text(), source)
        self.assertEqual((self.root / "untouched.txt").read_text(), source)
        self.assertFalse((self.root / "deleted.md").exists())
        self.assertEqual(self._run("check").returncode, 0)

    def test_explicit_paths_and_working_directory(self) -> None:
        source = "A paragraph that needs wrapping. " * 8 + "\n"
        child = self.root / "child"
        child.mkdir()
        (child / "example.md").write_text(source)
        (child / "untouched.txt").write_text(source)
        other = self.root / "other.md"
        other.write_text(source)
        self.env["BUILD_WORKING_DIRECTORY"] = str(child)
        result = self._run("fix", ".")
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotEqual((child / "example.md").read_text(), source)
        self.assertEqual((child / "untouched.txt").read_text(), source)
        self.assertEqual(other.read_text(), source)
        self.assertEqual(self._run("check").returncode, 0)
        result = self._run("fix", str(other))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertNotEqual(other.read_text(), source)

    def test_git_attribute_exclusions(self) -> None:
        source = "A paragraph that needs wrapping. " * 8 + "\n"
        (self.root / ".gitattributes").write_text(
            "ignored.md rules-lint-ignored\n"
            "generated.md linguist-generated=true\n"
            "gitlab.md gitlab-generated\n"
            "included.md -rules-lint-ignored\n"
            "third_party/drc/*/coverage.md rules-lint-ignored\n"
            "docs/proposals/done/pdk_rules.md rules-lint-ignored\n"
        )
        names = ["ignored.md", "generated.md", "gitlab.md", "included.md"]
        for name in names:
            (self.root / name).write_text(source)
        coverage = self.root / "third_party/drc/example/coverage.md"
        coverage.parent.mkdir(parents=True)
        coverage.write_text(source)
        inventory = self.root / "docs/proposals/done/pdk_rules.md"
        inventory.parent.mkdir(parents=True)
        inventory.write_text(source)
        result = self._run("fix", *names, str(coverage), str(inventory))
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        for name in names[:-1]:
            self.assertEqual((self.root / name).read_text(), source)
        self.assertNotEqual((self.root / "included.md").read_text(), source)
        self.assertEqual(coverage.read_text(), source)
        self.assertEqual(inventory.read_text(), source)
        self.assertEqual(self._run("check").returncode, 0)


if __name__ == "__main__":
    unittest.main()
